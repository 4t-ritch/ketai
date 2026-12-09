//! Respaldo portable de los datos del usuario (playlists, letras e
//! historial) en un zip que se lee igual en la PC y en el telefono.
//!
//! La musica no entra. Las playlists guardan el nombre de archivo de cada
//! cancion (no la ruta): la PC tiene subcarpetas y el telefono no, y el
//! nombre es lo que las dos conocen. Quien importa lo resuelve a su ruta.

use std::collections::BTreeMap;
use std::io::{Cursor, Read, Write};

use serde::{Deserialize, Serialize};

/// Datos del respaldo (formato, version, dispositivo y fecha).
pub const INFO: &str = "backup.json";
const FORMAT: &str = "ketai-backup";
/// Version del formato. Un zip de una version mas nueva no se importa.
pub const VERSION: u32 = 1;
const PLAYLISTS: &str = "playlists/";
const LYRICS: &str = "lyrics/";
const HISTORY: &str = "history.json";
const EXTRAS: &str = "extras/";
/// Carpeta de los respaldos dentro de la carpeta ketai.
pub const DIR: &str = "backups";

#[derive(Debug, thiserror::Error)]
pub enum BackupError {
  #[error("not a ketai backup")]
  NotABackup,
  #[error("backup format version {0} is newer than this app supports")]
  NewerVersion(u32),
  #[error("{0}")]
  Io(#[from] std::io::Error),
}

#[derive(Serialize, Deserialize)]
struct Info {
  format: String,
  version: u32,
  device: String,
  created_ms: i64,
}

/// Lo que va en el zip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Backup {
  /// Quien lo hizo ("pc" o el id del telefono).
  pub device: String,
  /// Cuando, en milisegundos desde 1970.
  pub created_ms: i64,
  /// Nombre de playlist -> nombres de archivo de sus canciones, en orden.
  pub playlists: BTreeMap<String, Vec<String>>,
  /// Nombre del `.ttml` (el de la cancion con otra extension) -> contenido.
  pub lyrics: BTreeMap<String, Vec<u8>>,
  /// Reproducciones en JSON (lista de `history::Play`), tal cual.
  pub history: Option<String>,
  /// Otros archivos de la carpeta ketai que guarda solo algun cliente
  /// (por ejemplo `eq/rock.json` en el telefono): ruta `carpeta/archivo` ->
  /// contenido. Quien no los conoce los ignora al importar.
  pub extras: BTreeMap<String, Vec<u8>>,
}

impl Backup {
  pub fn new(device: String, created_ms: i64) -> Self {
    Self { device, created_ms, playlists: BTreeMap::new(), lyrics: BTreeMap::new(), history: None, extras: BTreeMap::new() }
  }

  pub fn to_zip(&self) -> Result<Vec<u8>, BackupError> {
    let mut out = Vec::new();
    let mut w = zip::ZipWriter::new(Cursor::new(&mut out));
    let opts = zip::write::SimpleFileOptions::default();
    let info = Info { format: FORMAT.into(), version: VERSION, device: self.device.clone(), created_ms: self.created_ms };
    w.start_file(INFO, opts).map_err(zip_err)?;
    w.write_all(serde_json::to_string(&info).map_err(std::io::Error::other)?.as_bytes())?;
    for (name, items) in &self.playlists {
      if !safe(name) {
        continue;
      }
      w.start_file(format!("{PLAYLISTS}{name}.m3u8"), opts).map_err(zip_err)?;
      w.write_all(crate::playlist::render(items).as_bytes())?;
    }
    for (name, bytes) in &self.lyrics {
      if !safe(name) {
        continue;
      }
      w.start_file(format!("{LYRICS}{name}"), opts).map_err(zip_err)?;
      w.write_all(bytes)?;
    }
    for (path, bytes) in &self.extras {
      if !extra(path) {
        continue;
      }
      w.start_file(format!("{EXTRAS}{path}"), opts).map_err(zip_err)?;
      w.write_all(bytes)?;
    }
    if let Some(h) = &self.history {
      w.start_file(HISTORY, opts).map_err(zip_err)?;
      w.write_all(h.as_bytes())?;
    }
    w.finish().map_err(zip_err)?;
    Ok(out)
  }

  pub fn from_zip(bytes: &[u8]) -> Result<Self, BackupError> {
    let mut z = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| BackupError::NotABackup)?;
    let info: Info = {
      let mut f = z.by_name(INFO).map_err(|_| BackupError::NotABackup)?;
      let mut s = String::new();
      f.read_to_string(&mut s)?;
      serde_json::from_str(&s).map_err(|_| BackupError::NotABackup)?
    };
    if info.format != FORMAT {
      return Err(BackupError::NotABackup);
    }
    if info.version > VERSION {
      return Err(BackupError::NewerVersion(info.version));
    }
    let mut b = Backup::new(info.device, info.created_ms);
    for i in 0..z.len() {
      let mut f = z.by_index(i).map_err(zip_err)?;
      let path = f.name().to_string();
      let mut data = Vec::new();
      f.read_to_end(&mut data)?;
      if let Some(name) = path.strip_prefix(PLAYLISTS).and_then(|n| n.strip_suffix(".m3u8")) {
        if safe(name) {
          let text = String::from_utf8_lossy(&data);
          let items = text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(String::from).collect();
          b.playlists.insert(name.to_string(), items);
        }
      } else if let Some(name) = path.strip_prefix(LYRICS) {
        if safe(name) {
          b.lyrics.insert(name.to_string(), data);
        }
      } else if let Some(rel) = path.strip_prefix(EXTRAS) {
        if extra(rel) {
          b.extras.insert(rel.to_string(), data);
        }
      } else if path == HISTORY {
        b.history = Some(String::from_utf8_lossy(&data).into_owned());
      }
    }
    Ok(b)
  }
}

fn zip_err(e: zip::result::ZipError) -> BackupError {
  BackupError::Io(std::io::Error::other(e))
}

/// `carpeta/archivo`, los dos nombres seguros (un solo nivel).
fn extra(path: &str) -> bool {
  path.split_once('/').is_some_and(|(dir, file)| safe(dir) && safe(file))
}

/// Un nombre de archivo sin carpetas (nada de `..` ni `/`).
fn safe(name: &str) -> bool {
  !name.is_empty() && !name.contains(['/', '\\']) && name != "." && name != ".."
}

/// Las entradas de `incoming` que faltan en `existing`, agregadas al final
/// (sin repetir): importar nunca quita ni reordena lo que ya habia.
pub fn merge_items(existing: &[String], incoming: &[String]) -> Vec<String> {
  let mut out = existing.to_vec();
  for item in incoming {
    if !out.contains(item) {
      out.push(item.clone());
    }
  }
  out
}

/// Nombre del zip: ordena por fecha al ordenar por nombre.
pub fn file_name(created_ms: i64) -> String {
  format!("ketai-backup-{created_ms:013}.zip")
}

/// Los respaldos de `names` que sobran para quedarse con los `keep` mas
/// nuevos (los demas archivos no se tocan).
pub fn to_prune(names: &[String], keep: usize) -> Vec<String> {
  let mut ours: Vec<&String> = names.iter().filter(|n| n.starts_with("ketai-backup-") && n.ends_with(".zip")).collect();
  ours.sort();
  let extra = ours.len().saturating_sub(keep);
  ours.into_iter().take(extra).cloned().collect()
}

#[cfg(test)]
mod tests {
  use super::*;

  fn sample() -> Backup {
    let mut b = Backup::new("pc".into(), 1_700_000_000_000);
    b.playlists.insert("Favoritos".into(), vec!["a.ogg".into(), "b.mp3".into()]);
    b.playlists.insert("road".into(), vec!["c.opus".into()]);
    b.lyrics.insert("a.lrc".into(), b"[00:01.00]hola".to_vec());
    b.history = Some(r#"[{"id":"pc:1"}]"#.into());
    b.extras.insert("eq/rock.json".into(), br#"{"bands":5}"#.to_vec());
    b
  }

  #[test]
  fn extras_outside_one_safe_folder_level_are_not_written() {
    let mut b = Backup::new("pc".into(), 1);
    for p in ["eq/../x", "rock.json", "a/b/c", "/eq", "eq/"] {
      b.extras.insert(p.into(), vec![1]);
    }
    assert!(Backup::from_zip(&b.to_zip().unwrap()).unwrap().extras.is_empty());
  }

  #[test]
  fn zip_round_trip_keeps_everything() {
    let b = sample();
    let back = Backup::from_zip(&b.to_zip().unwrap()).unwrap();
    assert_eq!(back, b);
  }

  #[test]
  fn not_a_backup_is_rejected() {
    assert!(matches!(Backup::from_zip(b"nope"), Err(BackupError::NotABackup)));
  }

  #[test]
  fn newer_format_is_rejected() {
    let mut z = Vec::new();
    {
      let mut w = zip::ZipWriter::new(std::io::Cursor::new(&mut z));
      w.start_file(INFO, zip::write::SimpleFileOptions::default()).unwrap();
      use std::io::Write;
      w.write_all(br#"{"format":"ketai-backup","version":99,"device":"x","created_ms":0}"#).unwrap();
      w.finish().unwrap();
    }
    assert!(matches!(Backup::from_zip(&z), Err(BackupError::NewerVersion(99))));
  }

  #[test]
  fn unsafe_names_are_skipped() {
    let mut b = sample();
    b.lyrics.insert("../evil.lrc".into(), vec![1]);
    b.playlists.insert("../evil".into(), vec![]);
    let back = Backup::from_zip(&b.to_zip().unwrap()).unwrap();
    assert!(!back.lyrics.contains_key("../evil.lrc"));
    assert!(!back.playlists.contains_key("../evil"));
  }

  #[test]
  fn merge_items_appends_only_new_ones() {
    let have = vec!["a".to_string(), "b".to_string()];
    let got = vec!["b".to_string(), "c".to_string(), "c".to_string()];
    assert_eq!(merge_items(&have, &got), ["a", "b", "c"]);
  }

  #[test]
  fn file_name_sorts_by_date_and_prune_keeps_the_newest() {
    assert_eq!(file_name(1_700_000_000_000), "ketai-backup-1700000000000.zip");
    let names = vec![file_name(3), "notes.txt".into(), file_name(1), file_name(2)];
    assert_eq!(to_prune(&names, 2), [file_name(1)]);
    assert!(to_prune(&names, 5).is_empty());
  }
}
