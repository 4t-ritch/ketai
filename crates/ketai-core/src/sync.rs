//! Sincronizacion de ketai de PC con ketai movil: modelo puro, sin red.
//!
//! Cada cancion se identifica por el hash de su contenido. Las copias
//! identicas (la misma cancion en varias carpetas) se guardan una sola vez en
//! el telefono y comparten la letra; lo que no es identico byte a byte se
//! guarda aparte, asi no se pierde ninguna. Las carpetas de origen viajan en
//! el manifiesto (para navegar por carpeta) y no se convierten en playlists:
//! las playlists son solo las del usuario.
//!
//! Estructura en el telefono (relativa a la carpeta `ketai/`):
//! `music/<archivo>`, `lyrics/<hash>.ttml`, `playlists/<nombre>.m3u8` y
//! `.ketai/manifest.json`.

use std::{
  collections::{HashMap, HashSet},
  fs::File,
  io::{self, Read},
  path::Path,
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const MANIFEST_VERSION: u32 = 1;
pub const MUSIC_DIR: &str = "music";
pub const LYRICS_DIR: &str = "lyrics";
pub const PLAYLISTS_DIR: &str = "playlists";
pub const MANIFEST_PATH: &str = ".ketai/manifest.json";

/// Hash del contenido de un archivo (SHA-256 en hexadecimal).
pub fn hash_file(path: &Path) -> io::Result<String> {
  let mut file = File::open(path)?;
  let mut hasher = Sha256::new();
  let mut buf = vec![0u8; 256 * 1024];
  loop {
    let n = file.read(&mut buf)?;
    if n == 0 {
      break;
    }
    hasher.update(&buf[..n]);
  }
  Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Una cancion elegida en la PC, ya con su hash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
  pub hash: String,
  pub size: u64,
  /// Nombre del archivo en la PC (`cancion.ogg`).
  pub file_name: String,
  /// Carpeta de origen tal como se muestra (por ejemplo `kiss_of_life`).
  pub folder: String,
  /// Tiene letra canonica para mandar.
  pub lyrics: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
  pub hash: String,
  /// Archivo dentro de `music/`.
  pub file: String,
  pub size: u64,
  /// Todas las carpetas de origen donde estaba esta cancion.
  pub folders: Vec<String>,
  pub lyrics: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaylistEntry {
  pub name: String,
  /// Hashes en el orden de la playlist.
  pub tracks: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
  pub version: u32,
  pub tracks: Vec<Entry>,
  pub playlists: Vec<PlaylistEntry>,
}

impl Manifest {
  /// Arma el manifiesto: una entrada por hash (con todas sus carpetas) y un
  /// nombre de archivo unico para cada una. Las playlists se reciben como
  /// (nombre, hashes); los hashes que no estan entre las canciones se
  /// descartan.
  pub fn build(sources: &[Source], playlists: &[(String, Vec<String>)]) -> Manifest {
    let mut tracks: Vec<Entry> = Vec::new();
    let mut by_hash: HashMap<&str, usize> = HashMap::new();
    for s in sources {
      match by_hash.get(s.hash.as_str()) {
        Some(&i) => {
          let e = &mut tracks[i];
          if !e.folders.contains(&s.folder) {
            e.folders.push(s.folder.clone());
          }
          e.lyrics |= s.lyrics;
        }
        None => {
          by_hash.insert(&s.hash, tracks.len());
          tracks.push(Entry {
            hash: s.hash.clone(),
            file: s.file_name.clone(),
            size: s.size,
            folders: vec![s.folder.clone()],
            lyrics: s.lyrics,
          });
        }
      }
    }
    unique_file_names(&mut tracks);
    let known: HashSet<&str> = tracks.iter().map(|t| t.hash.as_str()).collect();
    let playlists = playlists
      .iter()
      .map(|(name, hashes)| PlaylistEntry {
        name: name.clone(),
        tracks: hashes.iter().filter(|h| known.contains(h.as_str())).cloned().collect(),
      })
      .collect();
    Manifest { version: MANIFEST_VERSION, tracks, playlists }
  }

  pub fn to_json(&self) -> String {
    serde_json::to_string_pretty(self).expect("manifest serializes")
  }

  /// None si el texto no es un manifiesto de esta version.
  pub fn from_json(text: &str) -> Option<Manifest> {
    serde_json::from_str::<Manifest>(text).ok().filter(|m| m.version == MANIFEST_VERSION)
  }

  /// Canciones que el telefono no tiene (por hash), en el orden del
  /// manifiesto. `have` son los hashes ya presentes en el telefono.
  pub fn missing<'a>(&'a self, have: &HashSet<String>) -> Vec<&'a Entry> {
    self.tracks.iter().filter(|t| !have.contains(&t.hash)).collect()
  }

  /// Contenido `.m3u8` de una playlist, con rutas relativas a
  /// `playlists/` (`../music/<archivo>`), asi la carpeta `ketai/` se puede
  /// mover entera.
  pub fn render_playlist(&self, playlist: &PlaylistEntry) -> String {
    let files: HashMap<&str, &str> = self.tracks.iter().map(|t| (t.hash.as_str(), t.file.as_str())).collect();
    let mut out = String::from("#EXTM3U\n");
    for h in &playlist.tracks {
      if let Some(file) = files.get(h.as_str()) {
        out.push_str(&format!("../{MUSIC_DIR}/{file}\n"));
      }
    }
    out
  }
}

/// Ruta de la letra de una cancion dentro de `ketai/`.
pub fn lyrics_path(hash: &str) -> String {
  format!("{LYRICS_DIR}/{hash}.ttml")
}

/// Dos canciones distintas con el mismo nombre de archivo: a partir de la
/// segunda se agrega el inicio del hash (`cancion (1a2b3c4d).ogg`). El orden
/// de entrada decide quien conserva el nombre.
fn unique_file_names(tracks: &mut [Entry]) {
  let mut used: HashSet<String> = HashSet::new();
  for t in tracks.iter_mut() {
    let lower = t.file.to_lowercase();
    if used.insert(lower) {
      continue;
    }
    let (stem, ext) = match t.file.rsplit_once('.') {
      Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
      _ => (t.file.clone(), String::new()),
    };
    let short = &t.hash[..t.hash.len().min(8)];
    t.file = format!("{stem} ({short}){ext}");
    used.insert(t.file.to_lowercase());
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn src(hash: &str, file: &str, folder: &str) -> Source {
    Source { hash: hash.into(), size: 10, file_name: file.into(), folder: folder.into(), lyrics: false }
  }

  #[test]
  fn identical_songs_in_several_folders_are_stored_once() {
    let m = Manifest::build(
      &[src("aa", "song.ogg", "kpop"), src("aa", "song.ogg", "gym"), src("bb", "other.ogg", "gym")],
      &[],
    );
    assert_eq!(m.tracks.len(), 2);
    assert_eq!(m.tracks[0].folders, ["kpop", "gym"]);
    assert_eq!(m.tracks[1].folders, ["gym"]);
  }

  #[test]
  fn different_files_with_the_same_name_are_all_kept() {
    let m = Manifest::build(
      &[src("aa11223344", "song.ogg", "a"), src("bb55667788", "song.ogg", "b"), src("cc99", "Song.OGG", "c")],
      &[],
    );
    let files: Vec<&str> = m.tracks.iter().map(|t| t.file.as_str()).collect();
    assert_eq!(files, ["song.ogg", "song (bb556677).ogg", "Song (cc99).OGG"]);
  }

  #[test]
  fn lyrics_flag_is_kept_if_any_copy_has_lyrics() {
    let mut with = src("aa", "s.ogg", "b");
    with.lyrics = true;
    let m = Manifest::build(&[src("aa", "s.ogg", "a"), with], &[]);
    assert!(m.tracks[0].lyrics);
  }

  #[test]
  fn playlists_keep_order_and_drop_unknown_tracks() {
    let m = Manifest::build(
      &[src("aa", "a.ogg", "x"), src("bb", "b.ogg", "x")],
      &[("mix".into(), vec!["bb".into(), "zz".into(), "aa".into()])],
    );
    assert_eq!(m.playlists[0].tracks, ["bb", "aa"]);
    assert_eq!(m.render_playlist(&m.playlists[0]), "#EXTM3U\n../music/b.ogg\n../music/a.ogg\n");
  }

  #[test]
  fn missing_lists_only_what_the_phone_lacks() {
    let m = Manifest::build(&[src("aa", "a.ogg", "x"), src("bb", "b.ogg", "x")], &[]);
    let have: HashSet<String> = ["aa".to_string()].into();
    let missing: Vec<&str> = m.missing(&have).iter().map(|e| e.hash.as_str()).collect();
    assert_eq!(missing, ["bb"]);
  }

  #[test]
  fn manifest_round_trips_through_json() {
    let m = Manifest::build(&[src("aa", "a.ogg", "x")], &[("p".into(), vec!["aa".into()])]);
    assert_eq!(Manifest::from_json(&m.to_json()), Some(m));
    assert_eq!(Manifest::from_json(r#"{"version":99,"tracks":[],"playlists":[]}"#), None);
    assert_eq!(Manifest::from_json("not json"), None);
  }

  #[test]
  fn hash_depends_only_on_content() {
    let dir = std::env::temp_dir().join(format!("ketai-sync-hash-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a"), b"same").unwrap();
    std::fs::write(dir.join("b"), b"same").unwrap();
    std::fs::write(dir.join("c"), b"diff").unwrap();
    let h = |n: &str| hash_file(&dir.join(n)).unwrap();
    assert_eq!(h("a"), h("b"));
    assert_ne!(h("a"), h("c"));
    assert_eq!(h("a").len(), 64);
    let _ = std::fs::remove_dir_all(&dir);
  }

  #[test]
  fn lyrics_live_by_hash() {
    assert_eq!(lyrics_path("abc"), "lyrics/abc.ttml");
  }
}
