//! `backup.export` y `backup.import`: respaldo portable de playlists, letras
//! e historial en `~/ketai/backups/` (formato en `ketai_core::backup`, el
//! mismo que usa el telefono).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use ketai_core::backup::{self, Backup};
use ketai_core::history::Play;
use ketai_core::playlist;
use ketai_core::uri::{file_uri_to_path, path_to_file_uri};
use serde_json::{Value, json};

use crate::history::{Exchange, HistoryGate};

/// Dispositivo con el que el respaldo pide el historial (no es de nadie, asi
/// que vuelven todas las reproducciones).
const DEVICE: &str = "backup";
/// Reproducciones por pedido al historial.
const PAGE: u32 = 500;

/// `~/ketai/backups`.
pub fn dir() -> Option<PathBuf> {
  crate::playlists::home().map(|h| h.join("ketai").join(backup::DIR))
}

fn now_ms() -> i64 {
  std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// Nombre de archivo de una entrada de playlist (`file://` o ruta).
fn entry_name(uri: &str) -> Option<String> {
  let path = file_uri_to_path(uri).unwrap_or_else(|| PathBuf::from(uri));
  path.file_name().map(|n| n.to_string_lossy().into_owned())
}

/// Archivos de `dir` y sus subcarpetas, por nombre (el primero gana).
fn by_name(dir: &Path, ext: Option<&str>) -> HashMap<String, PathBuf> {
  let mut out = HashMap::new();
  let mut stack = vec![dir.to_path_buf()];
  while let Some(d) = stack.pop() {
    let Ok(read) = std::fs::read_dir(&d) else {
      continue;
    };
    for e in read.flatten() {
      let p = e.path();
      if p.is_dir() {
        stack.push(p);
      } else if ext.is_none_or(|x| p.extension().is_some_and(|pe| pe == x))
        && let Some(n) = p.file_name()
      {
        out.entry(n.to_string_lossy().into_owned()).or_insert(p);
      }
    }
  }
  out
}

/// Arma el respaldo con las playlists de `playlists_dir`, las letras de
/// `lyrics_dir` y el historial `history` (JSON de una lista de plays).
pub fn build(playlists_dir: &Path, lyrics_dir: Option<&Path>, history: Option<String>, created_ms: i64) -> Backup {
  let mut b = Backup::new("pc".into(), created_ms);
  for e in std::fs::read_dir(playlists_dir).into_iter().flatten().flatten() {
    let p = e.path();
    if p.extension().is_none_or(|x| x != "m3u8") {
      continue;
    }
    let (Some(name), Ok(text)) = (p.file_stem(), std::fs::read_to_string(&p)) else {
      continue;
    };
    let items = playlist::parse(&text, playlists_dir).iter().filter_map(|u| entry_name(u)).collect();
    b.playlists.insert(name.to_string_lossy().into_owned(), items);
  }
  if let Some(dir) = lyrics_dir {
    for (name, path) in by_name(dir, Some("ttml")) {
      if let Ok(bytes) = std::fs::read(&path) {
        b.lyrics.insert(name, bytes);
      }
    }
  }
  b.history = history;
  b
}

/// Lo que hizo una importacion.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Applied {
  /// Playlists creadas o con canciones nuevas.
  pub playlists: u32,
  /// Canciones de playlists que no estan en esta biblioteca (no se agregan).
  pub missing: u32,
  /// Letras (TTML) copiadas; las que ya habia no se tocan.
  pub lyrics: u32,
}

/// Une el respaldo con lo que hay: suma a cada playlist las canciones que
/// le faltan (las que estan en `music_dir`) y copia las letras que no hay.
/// Nunca borra ni reordena.
pub fn apply(b: &Backup, playlists_dir: &Path, lyrics_dir: Option<&Path>, music_dir: &Path) -> std::io::Result<Applied> {
  let mut done = Applied::default();
  let songs = by_name(music_dir, None);
  std::fs::create_dir_all(playlists_dir)?;
  for (name, items) in &b.playlists {
    if !playlist::valid_name(name) {
      continue;
    }
    let mut incoming = Vec::new();
    for item in items {
      match songs.get(item) {
        Some(p) => incoming.push(path_to_file_uri(p)),
        None => done.missing += 1,
      }
    }
    let file = playlists_dir.join(format!("{name}.m3u8"));
    let existing = std::fs::read_to_string(&file).ok().map(|t| playlist::parse(&t, playlists_dir));
    let have = existing.clone().unwrap_or_default();
    let merged = backup::merge_items(&have, &incoming);
    if existing.is_none() || merged.len() != have.len() {
      std::fs::write(&file, playlist::render(&merged))?;
      done.playlists += 1;
    }
  }
  // La letra va donde el daemon la buscaria para la cancion de igual
  // nombre en esta biblioteca; sin esa cancion no se copia.
  if let Some(dir) = lyrics_dir {
    let by_stem: HashMap<String, &PathBuf> =
      songs.values().filter_map(|p| Some((p.file_stem()?.to_string_lossy().into_owned(), p))).collect();
    for (name, bytes) in &b.lyrics {
      let Some(audio) = name.strip_suffix(".ttml").and_then(|stem| by_stem.get(stem)) else { continue };
      let dest = crate::lyrics_dir::track_path(dir, audio, std::slice::from_ref(&music_dir.to_path_buf()));
      if dest.exists() {
        continue;
      }
      if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
      }
      std::fs::write(&dest, bytes)?;
      done.lyrics += 1;
    }
  }
  Ok(done)
}

/// Todas las reproducciones del historial, pagina por pagina.
fn all_plays(history: &HistoryGate) -> Result<Vec<Value>, String> {
  let mut out = Vec::new();
  let mut after = 0;
  loop {
    let page = history.exchange(Exchange { device: DEVICE.into(), after, limit: PAGE, plays: Vec::new(), ..Default::default() })?;
    out.extend(page["plays"].as_array().cloned().unwrap_or_default());
    after = page["cursor"].as_i64().unwrap_or(after);
    if page["more"] != Value::Bool(true) {
      return Ok(out);
    }
  }
}

fn lyrics_dir() -> Option<PathBuf> {
  crate::lyrics_dir::configured_from_config().or_else(crate::lyrics_dir::default_dir)
}

/// `backup.export`: escribe el zip en `~/ketai/backups/` y devuelve su ruta.
pub fn export(history: &HistoryGate) -> Result<Value, String> {
  let playlists_dir = crate::playlists::dir().ok_or("no playlists folder")?;
  let out_dir = dir().ok_or("no home folder")?;
  let plays = all_plays(history)?;
  let b = build(&playlists_dir, lyrics_dir().as_deref(), Some(Value::Array(plays).to_string()), now_ms());
  let bytes = b.to_zip().map_err(|e| e.to_string())?;
  std::fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
  let path = out_dir.join(backup::file_name(b.created_ms));
  std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
  Ok(json!({"path": path.to_string_lossy(), "playlists": b.playlists.len(), "lyrics": b.lyrics.len()}))
}

/// `backup.import {path}`: une el respaldo con los datos de la PC.
pub fn import(history: &HistoryGate, path: &str) -> Result<Value, String> {
  let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
  let b = Backup::from_zip(&bytes).map_err(|e| e.to_string())?;
  let playlists_dir = crate::playlists::dir().ok_or("no playlists folder")?;
  let music_dir = crate::playlists::music_dir().ok_or("no music folder")?;
  let done = apply(&b, &playlists_dir, lyrics_dir().as_deref(), &music_dir).map_err(|e| e.to_string())?;
  let plays: Vec<Play> = b.history.as_deref().and_then(|h| serde_json::from_str(h).ok()).unwrap_or_default();
  let mut merged = 0;
  for chunk in plays.chunks(PAGE as usize) {
    let r = history.exchange(Exchange { device: DEVICE.into(), after: i64::MAX, limit: 1, plays: chunk.to_vec(), ..Default::default() })?;
    merged += r["merged"].as_u64().unwrap_or(0);
  }
  Ok(json!({"playlists": done.playlists, "missing": done.missing, "lyrics": done.lyrics, "plays": merged}))
}

#[cfg(test)]
mod tests {
  use super::*;

  fn temp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("ketaid-backup-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
  }

  #[test]
  fn build_keeps_file_names_and_apply_resolves_them_in_another_library() {
    let src = temp("src");
    let (music, pls, lyr) = (src.join("music"), src.join("playlists"), src.join("lyrics"));
    std::fs::create_dir_all(music.join("band")).unwrap();
    std::fs::create_dir_all(&pls).unwrap();
    std::fs::create_dir_all(lyr.join("band")).unwrap();
    std::fs::write(music.join("band/a.ogg"), b"").unwrap();
    std::fs::write(pls.join("road.m3u8"), format!("#EXTM3U\n{}\n../music/gone.mp3\n", music.join("band/a.ogg").display())).unwrap();
    std::fs::write(lyr.join("band/a.ttml"), b"<tt/>").unwrap();

    let b = build(&pls, Some(&lyr), None, 5);
    assert_eq!(b.playlists["road"], ["a.ogg", "gone.mp3"]);
    assert_eq!(b.lyrics["a.ttml"], b"<tt/>");

    // Otra PC: la cancion esta en otra carpeta y road ya tiene otra.
    let dst = temp("dst");
    let (music2, pls2, lyr2) = (dst.join("m"), dst.join("p"), dst.join("l"));
    std::fs::create_dir_all(music2.join("x")).unwrap();
    std::fs::create_dir_all(&pls2).unwrap();
    std::fs::write(music2.join("x/a.ogg"), b"").unwrap();
    std::fs::write(music2.join("z.ogg"), b"").unwrap();
    std::fs::write(pls2.join("road.m3u8"), format!("#EXTM3U\n{}\n", music2.join("z.ogg").display())).unwrap();

    let done = apply(&b, &pls2, Some(&lyr2), &music2).unwrap();
    assert_eq!(done, Applied { playlists: 1, missing: 1, lyrics: 1 });
    let text = std::fs::read_to_string(pls2.join("road.m3u8")).unwrap();
    assert_eq!(text, format!("#EXTM3U\n{}\n{}\n", music2.join("z.ogg").display(), music2.join("x/a.ogg").display()));
    // Junto a la ruta de su cancion en esta PC, como las genera el daemon.
    assert_eq!(std::fs::read(lyr2.join("x/a.ttml")).unwrap(), b"<tt/>");

    // Importar dos veces no repite nada.
    assert_eq!(apply(&b, &pls2, Some(&lyr2), &music2).unwrap(), Applied { playlists: 0, missing: 1, lyrics: 0 });
  }
}
