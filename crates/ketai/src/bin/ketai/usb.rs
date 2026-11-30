//! `ketai sync --usb`: pide `sync.plan` al daemon y copia la seleccion a la
//! carpeta `ketai/` del telefono con adb.
//!
//! Solo se mandan las canciones que el telefono no tiene (por hash, segun el
//! manifiesto que quedo de la vez anterior). Las letras y las playlists son
//! chicas y se mandan siempre. El manifiesto se escribe al final: si la copia
//! se corta, la proxima vez se vuelve a mandar lo que falto.
//!
//! Una playlist que ya esta en el telefono no se pisa: se une con la de la
//! PC sin repetir canciones. `[sync] playlist_priority` de config.toml dice
//! cual manda el orden: "phone" (por defecto, el telefono se usa mas) o
//! "pc". Lo que solo esta en el otro lado se agrega al final.

use std::{
  collections::{HashMap, HashSet},
  fs,
  io::{self, BufRead, BufReader, Write},
  os::unix::net::UnixStream,
  path::{Path, PathBuf},
  process::{Command, Output},
};

use ketai_core::sync::{LYRICS_DIR, MANIFEST_PATH, MUSIC_DIR, Manifest, PLAYLISTS_DIR, lyrics_path};
use serde_json::{Value, json};

/// Carpeta compartida en el telefono (al nivel de Music y Download).
pub const REMOTE_ROOT: &str = "/sdcard/ketai";

type Result<T> = std::result::Result<T, String>;

/// Lo que hay que hacer en el telefono.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Ops {
  /// Canciones que ya estan pero cambiaron de nombre: (viejo, nuevo).
  pub renames: Vec<(String, String)>,
  /// Hashes de las canciones que faltan, en el orden del manifiesto.
  pub push: Vec<String>,
  /// Playlists que mando ketai antes y ya no estan elegidas.
  pub stale_playlists: Vec<String>,
}

/// Compara el manifiesto nuevo con el que quedo en el telefono. `present`
/// son los nombres de archivo que hay hoy en `music/`.
pub fn plan_ops(old: Option<&Manifest>, present: &HashSet<String>, new: &Manifest) -> Ops {
  let old_file: HashMap<&str, &str> = old
    .map(|m| m.tracks.iter().filter(|t| present.contains(&t.file)).map(|t| (t.hash.as_str(), t.file.as_str())).collect())
    .unwrap_or_default();
  let mut ops = Ops::default();
  for t in &new.tracks {
    match old_file.get(t.hash.as_str()) {
      Some(&f) if f == t.file => {}
      Some(&f) => ops.renames.push((f.to_string(), t.file.clone())),
      None => ops.push.push(t.hash.clone()),
    }
  }
  let new_names: HashSet<String> = new.playlists.iter().map(|p| playlist_file(&p.name)).collect();
  if let Some(old) = old {
    ops.stale_playlists = old.playlists.iter().map(|p| playlist_file(&p.name)).filter(|f| !new_names.contains(f)).collect();
  }
  ops
}

/// Que lado manda cuando la playlist esta en los dos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Priority {
  Phone,
  Pc,
}

/// `[sync] playlist_priority` del texto de config.toml (sin archivo o sin
/// la clave: el telefono).
pub fn priority_from(config: Option<&str>) -> std::result::Result<Priority, String> {
  let bad = || "config.toml: sync.playlist_priority must be \"phone\" or \"pc\"".to_string();
  let Some(text) = config else { return Ok(Priority::Phone) };
  let table: toml::Table = text.parse().map_err(|e: toml::de::Error| format!("config.toml: {}", e.message()))?;
  match table.get("sync").and_then(|s| s.get("playlist_priority")) {
    None => Ok(Priority::Phone),
    Some(v) => match v.as_str() {
      Some("phone") => Ok(Priority::Phone),
      Some("pc") => Ok(Priority::Pc),
      _ => Err(bad()),
    },
  }
}

/// Une la playlist del telefono (si existe) con la de la PC: primero las
/// entradas del lado que manda, despues las que solo tiene el otro.
pub fn merge_playlist(phone: Option<&str>, pc: &str, priority: Priority) -> String {
  let Some(phone) = phone else { return pc.to_string() };
  let entries = |t: &str| t.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(str::to_string).collect::<Vec<_>>();
  let (first, second) = match priority {
    Priority::Phone => (entries(phone), entries(pc)),
    Priority::Pc => (entries(pc), entries(phone)),
  };
  let mut seen = HashSet::new();
  let mut out = String::from("#EXTM3U\n");
  for e in first.into_iter().chain(second) {
    if seen.insert(e.clone()) {
      out.push_str(&e);
      out.push('\n');
    }
  }
  out
}

/// Nombre de archivo de una playlist (sin `/`, que no puede ir en un nombre).
pub fn playlist_file(name: &str) -> String {
  format!("{}.m3u8", name.replace('/', "_"))
}

/// Comillas para `adb shell` (el telefono lo pasa por sh).
fn quote(s: &str) -> String {
  format!("'{}'", s.replace('\'', r"'\''"))
}

pub fn run(serial: Option<&str>) -> Result<()> {
  let config = ketai_tui::config::path().and_then(|p| fs::read_to_string(p).ok());
  let priority = priority_from(config.as_deref())?;
  let plan = daemon_plan()?;
  let manifest: Manifest = serde_json::from_value(plan["manifest"].clone()).map_err(|e| format!("bad sync.plan reply: {e}"))?;
  if manifest.tracks.is_empty() && manifest.playlists.is_empty() {
    return Err("nothing selected: choose folders or playlists to sync first".into());
  }
  // Por hash: ruta del audio y de la letra en la PC.
  let mut local: HashMap<String, (PathBuf, Option<PathBuf>)> = HashMap::new();
  for f in plan["files"].as_array().into_iter().flatten() {
    let (Some(hash), Some(path)) = (f["hash"].as_str(), f["path"].as_str()) else { continue };
    local.insert(hash.to_string(), (PathBuf::from(path), f["lyrics"].as_str().map(PathBuf::from)));
  }

  let adb = Adb { serial: serial.map(str::to_string) };
  adb.check()?;
  let music = format!("{REMOTE_ROOT}/{MUSIC_DIR}");
  adb.shell(&format!("mkdir -p {} {} {} {}", quote(&music), quote(&format!("{REMOTE_ROOT}/{LYRICS_DIR}")), quote(&format!("{REMOTE_ROOT}/{PLAYLISTS_DIR}")), quote(&format!("{REMOTE_ROOT}/.ketai"))))?;
  let old = adb.read(&format!("{REMOTE_ROOT}/{MANIFEST_PATH}")).and_then(|t| Manifest::from_json(&t));
  let present: HashSet<String> = adb.shell(&format!("ls -1 {}", quote(&music))).unwrap_or_default().lines().map(str::to_string).collect();
  let ops = plan_ops(old.as_ref(), &present, &manifest);

  // Renombres en dos pasos, por si un nombre nuevo es el viejo de otra.
  for (i, (from, _)) in ops.renames.iter().enumerate() {
    adb.shell(&format!("mv {} {}", quote(&format!("{music}/{from}")), quote(&format!("{music}/.ketai-rename-{i}"))))?;
  }
  for (i, (_, to)) in ops.renames.iter().enumerate() {
    adb.shell(&format!("mv {} {}", quote(&format!("{music}/.ketai-rename-{i}")), quote(&format!("{music}/{to}"))))?;
  }

  let files: HashMap<&str, &str> = manifest.tracks.iter().map(|t| (t.hash.as_str(), t.file.as_str())).collect();
  let total = ops.push.len();
  for (i, hash) in ops.push.iter().enumerate() {
    let (Some((path, _)), Some(file)) = (local.get(hash), files.get(hash.as_str())) else { continue };
    println!("[{}/{total}] {file}", i + 1);
    adb.push(&[path.as_path()], &format!("{music}/{file}"))?;
  }

  // Letras, playlists y manifiesto: se arman en una carpeta temporal.
  let stage = Stage::new()?;
  for t in manifest.tracks.iter().filter(|t| t.lyrics) {
    if let Some((_, Some(ttml))) = local.get(&t.hash) {
      stage.copy(ttml, &lyrics_path(&t.hash))?;
    }
  }
  for p in &manifest.playlists {
    let file = playlist_file(&p.name);
    let on_phone = adb.read(&format!("{REMOTE_ROOT}/{PLAYLISTS_DIR}/{file}"));
    let text = merge_playlist(on_phone.as_deref(), &manifest.render_playlist(p), priority);
    stage.write(&format!("{PLAYLISTS_DIR}/{file}"), &text)?;
  }
  for dir in [LYRICS_DIR, PLAYLISTS_DIR] {
    let from = stage.0.join(dir);
    if from.is_dir() && fs::read_dir(&from).map(|mut d| d.next().is_some()).unwrap_or(false) {
      adb.push(&[from.as_path()], &format!("{REMOTE_ROOT}/"))?;
    }
  }
  for f in &ops.stale_playlists {
    adb.shell(&format!("rm -f {}", quote(&format!("{REMOTE_ROOT}/{PLAYLISTS_DIR}/{f}"))))?;
  }
  stage.write(MANIFEST_PATH, &manifest.to_json())?;
  adb.push(&[stage.0.join(MANIFEST_PATH).as_path()], &format!("{REMOTE_ROOT}/{MANIFEST_PATH}"))?;

  // Para que la galeria de musica del telefono vea los archivos nuevos. Si
  // el telefono no lo soporta, ketai movil igual los lee de la carpeta.
  let _ = adb.shell("content call --uri content://media/ --method scan_volume --arg external_primary");
  println!(
    "synced {} songs ({} sent, {} renamed), {} playlists to {REMOTE_ROOT}",
    manifest.tracks.len(),
    total,
    ops.renames.len(),
    manifest.playlists.len()
  );
  Ok(())
}

/// Pide `sync.plan` al daemon y espera la respuesta (los eventos se saltan).
fn daemon_plan() -> Result<Value> {
  let path = ketai_tui::client::socket_path().ok_or("XDG_RUNTIME_DIR is not set")?;
  let mut stream = UnixStream::connect(&path).map_err(|e| format!("ketaid is not running ({}): {e}", path.display()))?;
  let mut line = json!({"id": 1, "method": "sync.plan", "params": {}}).to_string();
  line.push('\n');
  stream.write_all(line.as_bytes()).map_err(|e| e.to_string())?;
  for line in BufReader::new(stream).lines() {
    let line = line.map_err(|e| e.to_string())?;
    let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
    if v.get("id").and_then(Value::as_u64) != Some(1) {
      continue;
    }
    if let Some(e) = v.get("error") {
      return Err(e["message"].as_str().unwrap_or("sync.plan failed").to_string());
    }
    return Ok(v.get("result").cloned().unwrap_or(Value::Null));
  }
  Err("ketaid closed the connection".into())
}

struct Adb {
  serial: Option<String>,
}

impl Adb {
  fn cmd(&self, args: &[&str]) -> io::Result<Output> {
    let mut c = Command::new("adb");
    if let Some(s) = &self.serial {
      c.args(["-s", s]);
    }
    c.args(args).output()
  }

  fn ok(&self, args: &[&str]) -> Result<String> {
    let out = self.cmd(args).map_err(|e| format!("adb: {e} (is Android platform-tools installed?)"))?;
    if !out.status.success() {
      let err = String::from_utf8_lossy(&out.stderr);
      return Err(format!("adb {}: {}", args.first().unwrap_or(&""), err.trim()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
  }

  /// Hay exactamente un telefono (o el elegido con --serial) listo.
  fn check(&self) -> Result<()> {
    let state = self.ok(&["get-state"]).map_err(|e| format!("{e}\nconnect the phone with USB debugging on, or pass --serial"))?;
    if state.trim() != "device" {
      return Err(format!("phone is {}: unlock it and accept USB debugging", state.trim()));
    }
    Ok(())
  }

  fn shell(&self, script: &str) -> Result<String> {
    self.ok(&["shell", script])
  }

  /// Contenido de un archivo del telefono, None si no existe.
  fn read(&self, remote: &str) -> Option<String> {
    let out = self.cmd(&["exec-out", "cat", remote]).ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
  }

  fn push(&self, from: &[&Path], to: &str) -> Result<()> {
    let mut args: Vec<String> = vec!["push".into()];
    args.extend(from.iter().map(|p| p.to_string_lossy().into_owned()));
    args.push(to.into());
    self.ok(&args.iter().map(String::as_str).collect::<Vec<_>>()).map(|_| ())
  }
}

/// Carpeta temporal con la misma estructura que `ketai/`; se borra al final.
struct Stage(PathBuf);

impl Stage {
  fn new() -> Result<Stage> {
    let p = std::env::temp_dir().join(format!("ketai-sync-{}", std::process::id()));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).map_err(|e| format!("{}: {e}", p.display()))?;
    Ok(Stage(p))
  }

  fn write(&self, rel: &str, text: &str) -> Result<()> {
    let p = self.0.join(rel);
    fs::create_dir_all(p.parent().unwrap_or(&self.0)).map_err(|e| e.to_string())?;
    fs::write(&p, text).map_err(|e| format!("{}: {e}", p.display()))
  }

  fn copy(&self, from: &Path, rel: &str) -> Result<()> {
    let p = self.0.join(rel);
    fs::create_dir_all(p.parent().unwrap_or(&self.0)).map_err(|e| e.to_string())?;
    fs::copy(from, &p).map(|_| ()).map_err(|e| format!("{}: {e}", from.display()))
  }
}

impl Drop for Stage {
  fn drop(&mut self) {
    let _ = fs::remove_dir_all(&self.0);
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use ketai_core::sync::Source;

  fn manifest(tracks: &[(&str, &str)], playlists: &[&str]) -> Manifest {
    let sources: Vec<Source> = tracks
      .iter()
      .map(|(h, f)| Source { hash: h.to_string(), size: 1, file_name: f.to_string(), folder: "x".into(), lyrics: false })
      .collect();
    let lists: Vec<(String, Vec<String>)> = playlists.iter().map(|p| (p.to_string(), vec![])).collect();
    Manifest::build(&sources, &lists)
  }

  fn names(items: &[&str]) -> HashSet<String> {
    items.iter().map(|s| s.to_string()).collect()
  }

  #[test]
  fn first_sync_pushes_everything() {
    let new = manifest(&[("aa", "a.ogg"), ("bb", "b.ogg")], &[]);
    let ops = plan_ops(None, &HashSet::new(), &new);
    assert_eq!(ops.push, ["aa", "bb"]);
    assert!(ops.renames.is_empty());
  }

  #[test]
  fn only_missing_songs_are_pushed() {
    let old = manifest(&[("aa", "a.ogg")], &[]);
    let new = manifest(&[("aa", "a.ogg"), ("bb", "b.ogg")], &[]);
    assert_eq!(plan_ops(Some(&old), &names(&["a.ogg"]), &new).push, ["bb"]);
  }

  #[test]
  fn song_listed_but_deleted_on_the_phone_is_pushed_again() {
    let old = manifest(&[("aa", "a.ogg")], &[]);
    let new = manifest(&[("aa", "a.ogg")], &[]);
    assert_eq!(plan_ops(Some(&old), &HashSet::new(), &new).push, ["aa"]);
  }

  #[test]
  fn song_with_a_new_name_is_renamed_not_sent() {
    let old = manifest(&[("aa11", "song.ogg")], &[]);
    // Ahora otra cancion se queda con "song.ogg".
    let new = manifest(&[("bb22", "song.ogg"), ("aa11", "song.ogg")], &[]);
    let ops = plan_ops(Some(&old), &names(&["song.ogg"]), &new);
    assert_eq!(ops.renames, [("song.ogg".to_string(), "song (aa11).ogg".to_string())]);
    assert_eq!(ops.push, ["bb22"]);
  }

  #[test]
  fn deselected_playlists_sent_before_are_removed() {
    let old = manifest(&[], &["gym", "rock/pop"]);
    let new = manifest(&[], &["gym"]);
    assert_eq!(plan_ops(Some(&old), &HashSet::new(), &new).stale_playlists, ["rock_pop.m3u8"]);
  }

  #[test]
  fn phone_priority_keeps_the_phone_order_and_adds_new_pc_songs() {
    let phone = "#EXTM3U\ncontent://media/9\n../music/b.ogg\n";
    let pc = "#EXTM3U\n../music/a.ogg\n../music/b.ogg\n";
    assert_eq!(merge_playlist(Some(phone), pc, Priority::Phone), "#EXTM3U\ncontent://media/9\n../music/b.ogg\n../music/a.ogg\n");
  }

  #[test]
  fn pc_priority_keeps_the_pc_order_and_the_songs_added_on_the_phone() {
    let phone = "#EXTM3U\ncontent://media/9\n../music/b.ogg\n";
    let pc = "#EXTM3U\n../music/a.ogg\n../music/b.ogg\n";
    assert_eq!(merge_playlist(Some(phone), pc, Priority::Pc), "#EXTM3U\n../music/a.ogg\n../music/b.ogg\ncontent://media/9\n");
  }

  #[test]
  fn playlist_new_on_the_phone_is_the_pc_one() {
    let pc = "#EXTM3U\n../music/a.ogg\n";
    assert_eq!(merge_playlist(None, pc, Priority::Phone), pc);
  }

  #[test]
  fn priority_comes_from_config_and_defaults_to_the_phone() {
    assert_eq!(priority_from(None), Ok(Priority::Phone));
    assert_eq!(priority_from(Some("[ui]\nlanguage = \"es\"\n")), Ok(Priority::Phone));
    assert_eq!(priority_from(Some("[sync]\nplaylist_priority = \"pc\"\n")), Ok(Priority::Pc));
    assert_eq!(priority_from(Some("[sync]\nplaylist_priority = \"phone\"\n")), Ok(Priority::Phone));
    assert_eq!(
      priority_from(Some("[sync]\nplaylist_priority = \"both\"\n")),
      Err("config.toml: sync.playlist_priority must be \"phone\" or \"pc\"".to_string())
    );
  }

  #[test]
  fn quote_survives_single_quotes_and_spaces() {
    assert_eq!(quote("it's a song.ogg"), r"'it'\''s a song.ogg'");
  }
}
