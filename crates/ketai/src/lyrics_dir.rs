//! Carpeta donde ketaid guarda las letras generadas (TTML romanizado).
//!
//! La carpeta por defecto es `~/ketai/lyrics`; `[lyrics] dir` en config.toml
//! la cambia. Se recuerda la ultima carpeta usada en un fichero de estado
//! para mover los ficheros desde donde realmente estan.
// El cableado con el protocolo llega en otra tarea.

use std::{
  fs, io,
  os::unix::fs::MetadataExt,
  path::{Path, PathBuf},
};

use serde_json::{json, Value};

/// Error al usar la carpeta configurada (o la default).
#[derive(Debug, Clone, PartialEq)]
pub struct DirError {
  pub code: &'static str,
  pub configured: Option<PathBuf>,
  pub using: Option<PathBuf>,
}

/// Estado de la carpeta de letras, para el protocolo.
#[derive(Debug, Clone, PartialEq)]
pub struct DirStatus {
  pub configured: Option<PathBuf>,
  pub using: Option<PathBuf>,
  pub error: Option<DirError>,
}

fn path_json(p: &Option<PathBuf>) -> Value {
  p.as_ref().map_or(Value::Null, |p| Value::String(p.to_string_lossy().into_owned()))
}

impl DirStatus {
  pub fn to_json(&self) -> Value {
    let error = self.error.as_ref().map_or(Value::Null, |e| {
      json!({ "code": e.code, "configured": path_json(&e.configured), "using": path_json(&e.using) })
    });
    json!({ "configured": path_json(&self.configured), "using": path_json(&self.using), "error": error })
  }
}

/// `~/ketai/lyrics`, fija e independiente de la carpeta de musica.
pub fn default_dir() -> Option<PathBuf> {
  crate::playlists::home().map(|h| h.join("ketai").join("lyrics"))
}

/// `$XDG_STATE_HOME/ketai/lyrics-dir.json`.
pub fn state_file() -> Option<PathBuf> {
  crate::session::path().map(|p| p.with_file_name("lyrics-dir.json"))
}

/// Carpeta de `[lyrics] dir`, si config.toml la define y es absoluta (o
/// empieza con `~`). Se relee en cada llamada.
pub fn configured_from_config() -> Option<PathBuf> {
  let value = lyrics_config()?.get("dir")?.as_str()?.to_string();
  let value = value.as_str();
  let dir = crate::playlists::expand(value).filter(|p| p.is_absolute());
  if dir.is_none() {
    eprintln!("ketaid: config.toml: lyrics.dir must be an absolute path or start with ~; using the default folder");
  }
  dir
}

/// Tabla `[lyrics]` de config.toml, releida en cada llamada.
fn lyrics_config() -> Option<toml::Table> {
  let path = crate::playlists::config_dir()?.join("ketai").join("config.toml");
  let table: toml::Table = fs::read_to_string(path).ok()?.parse().ok()?;
  table.get("lyrics")?.as_table().cloned()
}

/// `[lyrics] romanize_library` (true por defecto): romanizar en segundo
/// plano toda la biblioteca, no solo la cancion que se abre.
pub fn romanize_library_from_config() -> bool {
  lyrics_config().and_then(|t| t.get("romanize_library")?.as_bool()).unwrap_or(true)
}

/// `[lyrics] delete_original` (false por defecto): borrar los archivos de
/// letra del usuario despues de convertirlos a TTML en la carpeta de letras.
pub fn delete_original_from_config() -> bool {
  lyrics_config().and_then(|t| t.get("delete_original")?.as_bool()).unwrap_or(false)
}

/// Estado guardado: carpeta en uso y carpetas que aun tienen ficheros.
#[derive(Default)]
struct State {
  dir: Option<PathBuf>,
  pending: Vec<PathBuf>,
}

fn read_state(file: &Path) -> State {
  let Some(v) = fs::read(file).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) else {
    return State::default();
  };
  let dir = v.get("dir").and_then(Value::as_str).map(PathBuf::from).filter(|p| p.is_absolute());
  let pending = v
    .get("pending")
    .and_then(Value::as_array)
    .map(|a| a.iter().filter_map(Value::as_str).map(PathBuf::from).filter(|p| p.is_absolute()).collect())
    .unwrap_or_default();
  State { dir, pending }
}

fn write_state(file: &Path, state: &State) {
  let v = json!({
    "dir": state.dir.as_ref().map(|p| p.to_string_lossy().into_owned()),
    "pending": state.pending.iter().map(|p| p.to_string_lossy().into_owned()).collect::<Vec<_>>(),
  });
  if let Err(e) = crate::session::write_atomic(file, v.to_string().as_bytes()) {
    eprintln!("ketaid: cannot save lyrics folder state: {e}");
  }
}

/// Crea la carpeta, prueba a escribir y comprueba el espacio libre.
fn check(dir: &Path, bytes_needed: u64) -> Result<(), &'static str> {
  if let Err(e) = fs::create_dir_all(dir) {
    return Err(match e.kind() {
      io::ErrorKind::NotFound | io::ErrorKind::NotADirectory => "not_found",
      _ => "not_writable",
    });
  }
  if !dir.is_dir() {
    return Err("not_found");
  }
  // Los bits de permisos no bastan (ACL, montajes de solo lectura): se crea
  // y borra un fichero de prueba.
  let probe = dir.join(format!(".ketai-probe-{}", std::process::id()));
  if fs::write(&probe, b"").is_err() {
    return Err("not_writable");
  }
  let _ = fs::remove_file(&probe);
  if bytes_needed > 0 && free_bytes(dir).is_some_and(|free| free < bytes_needed) {
    return Err("no_space");
  }
  Ok(())
}

fn free_bytes(dir: &Path) -> Option<u64> {
  use std::os::unix::ffi::OsStrExt;
  let c = std::ffi::CString::new(dir.as_os_str().as_bytes()).ok()?;
  let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
  // SAFETY: `c` es una cadena C valida y `st` es memoria propia.
  if unsafe { libc::statvfs(c.as_ptr(), &mut st) } != 0 {
    return None;
  }
  #[allow(clippy::unnecessary_cast)]
  Some((st.f_bavail as u64).saturating_mul(st.f_frsize as u64))
}

/// Ficheros bajo `root` (recursivo), sin entrar en `skip`.
fn files(root: &Path, skip: &Path, out: &mut Vec<PathBuf>) {
  let Ok(entries) = fs::read_dir(root) else { return };
  for entry in entries.flatten() {
    let p = entry.path();
    if p == skip {
      continue;
    }
    match entry.file_type() {
      Ok(t) if t.is_dir() => files(&p, skip, out),
      Ok(t) if t.is_file() => out.push(p),
      _ => {}
    }
  }
}

/// Bytes que hay que copiar si `src` esta en otro dispositivo que `dst`.
fn bytes_to_copy(src: &Path, dst: &Path) -> u64 {
  let same = match (fs::metadata(src), fs::metadata(dst).or_else(|_| fs::metadata(dst.parent().unwrap_or(dst)))) {
    (Ok(a), Ok(b)) => a.dev() == b.dev(),
    _ => false,
  };
  if same {
    return 0;
  }
  let mut list = Vec::new();
  files(src, dst, &mut list);
  list.iter().filter_map(|f| fs::metadata(f).ok()).map(|m| m.len()).sum()
}

/// Mueve un fichero; entre dispositivos copia, verifica y borra el origen.
fn move_file(src: &Path, dst: &Path) -> io::Result<()> {
  match fs::rename(src, dst) {
    Err(e) if e.raw_os_error() == Some(libc::EXDEV) => {
      // Copia a un nombre temporal para que una copia a medias nunca
      // parezca un conflicto al reanudar.
      let mut name = dst.file_name().unwrap_or_default().to_os_string();
      name.push(".ketai-part");
      let part = dst.with_file_name(name);
      fs::copy(src, &part)?;
      if fs::read(src)? != fs::read(&part)? {
        let _ = fs::remove_file(&part);
        return Err(io::Error::other("copy verification failed"));
      }
      fs::rename(&part, dst)?;
      fs::remove_file(src)
    }
    other => other,
  }
}

/// Borra las subcarpetas vacias de `dir` (y `dir` si queda vacia).
fn prune(dir: &Path) {
  if let Ok(entries) = fs::read_dir(dir) {
    for entry in entries.flatten() {
      if entry.file_type().is_ok_and(|t| t.is_dir()) {
        prune(&entry.path());
      }
    }
  }
  let _ = fs::remove_dir(dir);
}

/// Mueve todo `src` a `dst` con rutas relativas. Devuelve true si quedo
/// algun fichero sin mover (conflicto o error).
fn move_tree(src: &Path, dst: &Path) -> bool {
  let mut list = Vec::new();
  files(src, dst, &mut list);
  let mut left = false;
  for file in list {
    let Ok(rel) = file.strip_prefix(src) else { continue };
    let target = dst.join(rel);
    // Nunca se sobrescribe un fichero existente.
    if target.symlink_metadata().is_ok() {
      left = true;
      continue;
    }
    let ok = target.parent().is_none_or(|p| fs::create_dir_all(p).is_ok()) && move_file(&file, &target).is_ok();
    if !ok {
      left = true;
    }
  }
  if !dst.starts_with(src) {
    prune(src);
  }
  left
}

/// Comprueba la carpeta a usar, mueve los ficheros desde donde estan y
/// actualiza el fichero de estado.
pub fn resolve(configured: Option<&Path>, default: &Path, state_file: &Path) -> DirStatus {
  let mut state = read_state(state_file);
  let configured_buf = configured.map(Path::to_path_buf);
  let target = configured.unwrap_or(default);

  // Origenes: la ultima carpeta usada y las que quedaron con ficheros.
  let mut sources: Vec<PathBuf> = Vec::new();
  for s in state.dir.iter().chain(state.pending.iter()) {
    if s != target && s.exists() && !sources.contains(s) {
      sources.push(s.clone());
    }
  }
  let needed: u64 = sources.iter().map(|s| bytes_to_copy(s, target)).sum();

  match check(target, needed) {
    Ok(()) => {
      let mut pending = Vec::new();
      for s in &sources {
        if move_tree(s, target) {
          pending.push(s.clone());
        }
      }
      let error = (!pending.is_empty()).then(|| DirError {
        code: "move_conflict",
        configured: configured_buf.clone(),
        using: Some(target.to_path_buf()),
      });
      state = State { dir: Some(target.to_path_buf()), pending };
      write_state(state_file, &state);
      DirStatus { configured: configured_buf, using: Some(target.to_path_buf()), error }
    }
    Err(code) if configured.is_some() => {
      // La carpeta configurada no sirve: no se mueve nada y se usa la default.
      if check(default, 0).is_ok() {
        let mut pending = state.pending.clone();
        if let Some(d) = state.dir.take().filter(|d| d != default && !pending.contains(d)) {
          pending.push(d);
        }
        pending.retain(|p| p != default);
        state = State { dir: Some(default.to_path_buf()), pending };
        write_state(state_file, &state);
        let using = Some(default.to_path_buf());
        DirStatus { configured: configured_buf.clone(), using: using.clone(), error: Some(DirError { code, configured: configured_buf, using }) }
      } else {
        default_failed(configured_buf)
      }
    }
    Err(_) => default_failed(None),
  }
}

/// Ni la configurada ni la default sirven: la romanizacion queda en memoria.
fn default_failed(configured: Option<PathBuf>) -> DirStatus {
  DirStatus {
    configured: configured.clone(),
    using: None,
    error: Some(DirError { code: "default_not_writable", configured, using: None }),
  }
}

/// Hash FNV-1a corto y estable de la ruta.
fn short_hash(path: &Path) -> String {
  use std::os::unix::ffi::OsStrExt;
  let mut h: u64 = 0xcbf2_9ce4_8422_2325;
  for b in path.as_os_str().as_bytes() {
    h ^= u64::from(*b);
    h = h.wrapping_mul(0x0100_0000_01b3);
  }
  format!("{:08x}", h as u32)
}

/// Ruta del TTML generado para una pista.
pub fn track_path(using: &Path, audio: &Path, library_folders: &[PathBuf]) -> PathBuf {
  let rel = library_folders
    .iter()
    .filter_map(|f| audio.strip_prefix(f).ok())
    .filter(|r| !r.as_os_str().is_empty())
    .min_by_key(|r| r.components().count());
  match rel {
    Some(rel) => using.join(rel).with_extension("ttml"),
    None => {
      let stem = audio.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
      using.join("_other").join(format!("{stem}-{}.ttml", short_hash(audio)))
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use std::os::unix::fs::PermissionsExt;

  /// Carpeta temporal unica por proceso y prueba; se borra al soltarla.
  struct Tmp(PathBuf);
  impl Tmp {
    fn new(name: &str) -> Tmp {
      let p = std::env::temp_dir().join(format!("ketai-lyrics-dir-{}-{name}", std::process::id()));
      let _ = fs::remove_dir_all(&p);
      fs::create_dir_all(&p).unwrap();
      Tmp(p)
    }
  }
  impl Drop for Tmp {
    fn drop(&mut self) {
      chmod_all(&self.0);
      let _ = fs::remove_dir_all(&self.0);
    }
  }
  fn chmod_all(p: &Path) {
    let _ = fs::set_permissions(p, fs::Permissions::from_mode(0o755));
    if let Ok(e) = fs::read_dir(p) {
      for e in e.flatten() {
        if e.file_type().is_ok_and(|t| t.is_dir()) {
          chmod_all(&e.path());
        }
      }
    }
  }
  fn is_root() -> bool {
    unsafe { libc::geteuid() == 0 }
  }
  fn put(p: &Path, text: &str) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
  }

  #[test]
  fn default_used_when_not_configured() {
    let t = Tmp::new("default");
    let def = t.0.join("def");
    let s = resolve(None, &def, &t.0.join("state.json"));
    assert_eq!(s, DirStatus { configured: None, using: Some(def.clone()), error: None });
    assert!(def.is_dir());
    assert_eq!(s.to_json(), json!({ "configured": null, "using": def.to_str(), "error": null }));
  }

  #[test]
  fn configured_moves_files_and_back() {
    let t = Tmp::new("move");
    let (def, cfg, st) = (t.0.join("def"), t.0.join("cfg"), t.0.join("state.json"));
    resolve(None, &def, &st);
    put(&def.join("a/b/song.ttml"), "x");
    put(&def.join("top.ttml"), "y");

    let s = resolve(Some(&cfg), &def, &st);
    assert_eq!(s.using.as_deref(), Some(cfg.as_path()));
    assert!(s.error.is_none());
    assert_eq!(fs::read_to_string(cfg.join("a/b/song.ttml")).unwrap(), "x");
    assert_eq!(fs::read_to_string(cfg.join("top.ttml")).unwrap(), "y");
    assert!(!def.exists(), "emptied source folders are removed");

    // Volver a la default mueve otra vez desde la ultima usada.
    let s = resolve(None, &def, &st);
    assert_eq!(s.using.as_deref(), Some(def.as_path()));
    assert!(def.join("a/b/song.ttml").is_file());
    assert!(!cfg.exists());
  }

  #[test]
  fn conflict_keeps_source() {
    let t = Tmp::new("conflict");
    let (def, cfg, st) = (t.0.join("def"), t.0.join("cfg"), t.0.join("state.json"));
    resolve(None, &def, &st);
    put(&def.join("a.ttml"), "old");
    put(&def.join("b.ttml"), "b");
    put(&cfg.join("a.ttml"), "new");
    let s = resolve(Some(&cfg), &def, &st);
    let e = s.error.unwrap();
    assert_eq!(e.code, "move_conflict");
    assert_eq!(e.using.as_deref(), Some(cfg.as_path()));
    assert_eq!(fs::read_to_string(def.join("a.ttml")).unwrap(), "old");
    assert_eq!(fs::read_to_string(cfg.join("a.ttml")).unwrap(), "new");
    assert!(cfg.join("b.ttml").is_file());

    // Resuelto el conflicto, el siguiente resolve termina el movimiento.
    fs::remove_file(cfg.join("a.ttml")).unwrap();
    let s = resolve(Some(&cfg), &def, &st);
    assert!(s.error.is_none());
    assert_eq!(fs::read_to_string(cfg.join("a.ttml")).unwrap(), "old");
    assert!(!def.exists());
  }

  #[test]
  fn not_writable_uses_default_then_recovers() {
    if is_root() {
      return;
    }
    let t = Tmp::new("ro");
    let (def, cfg, st) = (t.0.join("def"), t.0.join("cfg"), t.0.join("state.json"));
    resolve(None, &def, &st);
    put(&def.join("s.ttml"), "s");
    fs::create_dir_all(&cfg).unwrap();
    fs::set_permissions(&cfg, fs::Permissions::from_mode(0o555)).unwrap();

    let s = resolve(Some(&cfg), &def, &st);
    assert_eq!(s.using.as_deref(), Some(def.as_path()));
    let e = s.error.clone().unwrap();
    assert_eq!((e.code, e.configured.as_deref(), e.using.as_deref()), ("not_writable", Some(cfg.as_path()), Some(def.as_path())));
    assert!(def.join("s.ttml").is_file(), "nothing is moved");
    assert_eq!(s.to_json()["error"]["code"], "not_writable");

    fs::set_permissions(&cfg, fs::Permissions::from_mode(0o755)).unwrap();
    let s = resolve(Some(&cfg), &def, &st);
    assert!(s.error.is_none());
    assert_eq!(s.using.as_deref(), Some(cfg.as_path()));
    assert!(cfg.join("s.ttml").is_file());
  }

  #[test]
  fn missing_parent_is_not_found() {
    let t = Tmp::new("nf");
    let (def, st) = (t.0.join("def"), t.0.join("state.json"));
    put(&t.0.join("file"), "");
    let cfg = t.0.join("file/sub");
    let s = resolve(Some(&cfg), &def, &st);
    assert_eq!(s.error.unwrap().code, "not_found");
    assert_eq!(s.using.as_deref(), Some(def.as_path()));
  }

  #[test]
  fn default_not_writable() {
    let t = Tmp::new("defro");
    put(&t.0.join("file"), "");
    let def = t.0.join("file/def");
    let s = resolve(Some(&t.0.join("file/cfg")), &def, &t.0.join("state.json"));
    assert_eq!(s.using, None);
    let e = s.error.unwrap();
    assert_eq!((e.code, e.using), ("default_not_writable", None));
    let s = resolve(None, &def, &t.0.join("state.json"));
    assert_eq!(s.error.unwrap().code, "default_not_writable");
  }

  #[test]
  fn track_path_inside_and_outside_library() {
    let using = Path::new("/l");
    let libs = vec![PathBuf::from("/music"), PathBuf::from("/music/jp")];
    assert_eq!(track_path(using, Path::new("/music/jp/a/b.flac"), &libs), PathBuf::from("/l/a/b.ttml"));
    assert_eq!(track_path(using, Path::new("/music/x.mp3"), &libs), PathBuf::from("/l/x.ttml"));
    let other = track_path(using, Path::new("/tmp/z/song.mp3"), &libs);
    assert_eq!(other, track_path(using, Path::new("/tmp/z/song.mp3"), &libs));
    assert!(other.starts_with("/l/_other"));
    let name = other.file_name().unwrap().to_str().unwrap();
    assert!(name.starts_with("song-") && name.ends_with(".ttml") && name.len() == "song-".len() + 8 + 5);
  }
}
