//! Sincronizacion de ketai de PC con ketai movil: modelo puro, sin red.
//!
//! Cada cancion se identifica por el hash de su contenido. El manifiesto
//! tiene una entrada por cada archivo de la PC (hash y ruta relativa
//! `<carpeta>/<archivo>`), asi el telefono guarda cada archivo en la misma
//! ruta dentro de `music/`; la misma cancion en dos carpetas son dos entradas
//! con el mismo hash y comparten la letra. Lo que no es identico byte a byte
//! se guarda aparte, asi no se pierde ninguna. Las carpetas de origen no se
//! convierten en playlists: las playlists son solo las del usuario.
//!
//! Estructura en el telefono (relativa a la carpeta `ketai/`):
//! `music/<carpeta>/<archivo>`, `lyrics/<hash>.ttml`,
//! `playlists/<nombre>.m3u8` y `.ketai/manifest.json`.

use std::{
  collections::{HashMap, HashSet},
  fs::File,
  io::{self, Read},
  path::Path,
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const MANIFEST_VERSION: u32 = 2;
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

/// Clave del audio: igual para dos copias de la misma cancion aunque el
/// archivo difiera en bytes que no son audio. En un Ogg se ignoran el numero
/// de serie y el CRC de cada pagina (cambian al volver a empaquetar la misma
/// cancion); el resto de los formatos usa el hash del archivo. Solo sirve
/// para no mandar dos veces la misma cancion: la identidad sigue siendo
/// `hash_file`.
pub fn audio_key(path: &Path) -> io::Result<String> {
  match ogg_key(path)? {
    Some(key) => Ok(key),
    None => hash_file(path),
  }
}

/// Clave de un Ogg bien formado; None si no es Ogg o esta cortado.
fn ogg_key(path: &Path) -> io::Result<Option<String>> {
  let mut file = io::BufReader::new(File::open(path)?);
  let mut hasher = Sha256::new();
  let mut head = [0u8; 27];
  let mut page = Vec::new();
  let mut pages = 0;
  loop {
    // Fin limpio entre paginas; cualquier otra cosa a medias no es Ogg.
    let n = file.read(&mut head[..1])?;
    if n == 0 {
      break;
    }
    if file.read_exact(&mut head[1..]).is_err() || &head[..4] != b"OggS" {
      return Ok(None);
    }
    // Encabezado de pagina: serie en 14..18 y CRC en 22..26.
    head[14..18].fill(0);
    head[22..26].fill(0);
    hasher.update(head);
    let mut table = vec![0u8; head[26] as usize];
    if file.read_exact(&mut table).is_err() {
      return Ok(None);
    }
    hasher.update(&table);
    page.resize(table.iter().map(|&b| b as usize).sum(), 0);
    if file.read_exact(&mut page).is_err() {
      return Ok(None);
    }
    hasher.update(&page);
    pages += 1;
  }
  Ok((pages > 0).then(|| format!("ogg:{}", hasher.finalize().iter().map(|b| format!("{b:02x}")).collect::<String>())))
}

/// Hash de unos bytes (el mismo que `hash_file`).
pub fn hash_bytes(bytes: &[u8]) -> String {
  Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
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
  /// Identidad del audio (`identity::audio_id`), si se calculo.
  pub audio_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
  pub hash: String,
  /// Ruta relativa dentro de `music/` (`carpeta/cancion.ogg`, con `/`).
  pub file: String,
  pub size: u64,
  /// Carpeta de origen de este archivo (solo esa, por compatibilidad).
  pub folders: Vec<String>,
  pub lyrics: bool,
  /// Identidad del audio (no cambia al editar tags). Sin el campo: una PC
  /// de antes; la cancion se reconoce solo por `hash`.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub audio_id: Option<String>,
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
  /// Que lado manda al unir una playlist que ya esta en el telefono
  /// (`[sync] playlist_priority` de la PC). Sin el campo: el telefono.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub playlist_priority: Option<Priority>,
  /// Grupos, datos de cada playlist (grupo, imagen por hash) y lo borrado.
  /// Sin el campo: una PC de antes de los grupos.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub meta: Option<crate::sync_meta::Meta>,
}

impl Manifest {
  /// Arma el manifiesto: una entrada por archivo de origen (hash y ruta
  /// `<carpeta>/<archivo>`) y una ruta unica para cada una. Las copias con el
  /// mismo hash y la misma ruta se unen. Las playlists se reciben como
  /// (nombre, hashes); los hashes que no estan entre las canciones se
  /// descartan.
  pub fn build(sources: &[Source], playlists: &[(String, Vec<String>)]) -> Manifest {
    let mut tracks: Vec<Entry> = Vec::new();
    let mut by_path: HashMap<(&str, String), usize> = HashMap::new();
    for s in sources {
      let folder = safe_folder(&s.folder);
      let name = clean_segment(&s.file_name);
      let file = if folder.is_empty() { name } else { format!("{folder}/{name}") };
      match by_path.get(&(s.hash.as_str(), file.clone())) {
        Some(&i) => tracks[i].lyrics |= s.lyrics,
        None => {
          by_path.insert((&s.hash, file.clone()), tracks.len());
          tracks.push(Entry {
            hash: s.hash.clone(),
            file,
            size: s.size,
            folders: vec![s.folder.clone()],
            lyrics: s.lyrics,
            audio_id: s.audio_id.clone(),
          });
        }
      }
    }
    // La letra viaja por hash: si alguna copia la tiene, todas las entradas.
    let with_lyrics: HashSet<String> = tracks.iter().filter(|t| t.lyrics).map(|t| t.hash.clone()).collect();
    for t in tracks.iter_mut().filter(|t| with_lyrics.contains(&t.hash)) {
      t.lyrics = true;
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
    Manifest { version: MANIFEST_VERSION, tracks, playlists, playlist_priority: None, meta: None }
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
    // Un hash con varias rutas usa la primera del manifiesto.
    let mut files: HashMap<&str, &str> = HashMap::new();
    for t in &self.tracks {
      files.entry(t.hash.as_str()).or_insert(t.file.as_str());
    }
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

/// Lo que hay que hacer en el telefono.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Ops {
  /// Canciones que ya estan pero cambiaron de nombre: (viejo, nuevo).
  pub renames: Vec<(String, String)>,
  /// Hashes de las canciones que faltan, en el orden del manifiesto (uno por
  /// cada ruta que falta: un hash puede repetirse).
  pub push: Vec<String>,
  /// Lo mismo que `push` con la ruta destino: (hash, ruta dentro de `music/`).
  pub downloads: Vec<(String, String)>,
  /// Canciones que ya estan (mismo audio) pero con otros tags en la PC:
  /// hashes nuevos. Basta con copiar los tags, no el audio. Si el manifiesto
  /// viejo no tenia `audio_id` (una PC de antes) se toma el mismo nombre de
  /// archivo: el telefono debe verificar el audio y bajarla si no coincide.
  pub retag: Vec<String>,
  /// Playlists que mando ketai antes y ya no estan elegidas.
  pub stale_playlists: Vec<String>,
}

/// Compara el manifiesto nuevo con el que quedo en el telefono. `present`
/// son las rutas relativas que hay hoy en `music/`. Todo se decide por ruta:
/// un hash que esta en la ruta A y se pide en A y B conserva A y baja B.
pub fn plan_ops(old: Option<&Manifest>, present: &HashSet<String>, new: &Manifest) -> Ops {
  let old_tracks: Vec<&Entry> = old.map(|m| m.tracks.iter().filter(|t| present.contains(&t.file)).collect()).unwrap_or_default();
  // Rutas ya presentes con el mismo hash: se quedan como estan.
  let old_pairs: HashSet<(&str, &str)> = old_tracks.iter().map(|t| (t.hash.as_str(), t.file.as_str())).collect();
  let kept: HashSet<&str> = new.tracks.iter().filter(|t| old_pairs.contains(&(t.hash.as_str(), t.file.as_str()))).map(|t| t.file.as_str()).collect();
  // Rutas que el manifiesto nuevo pide para cada hash.
  let mut wanted: HashMap<&str, HashSet<&str>> = HashMap::new();
  for t in &new.tracks {
    wanted.entry(t.hash.as_str()).or_default().insert(t.file.as_str());
  }
  // Manifiesto viejo sin identidad de audio: se reconoce por el nombre.
  let old_named: HashSet<&str> = old_tracks.iter().filter(|t| t.audio_id.is_none()).map(|t| t.file.as_str()).collect();
  let mut taken: HashSet<&str> = HashSet::new();
  let mut ops = Ops::default();
  for t in &new.tracks {
    if kept.contains(t.file.as_str()) && old_pairs.contains(&(t.hash.as_str(), t.file.as_str())) {
      continue;
    }
    let free = |f: &&str| !kept.contains(f) && !taken.contains(f);
    // El mismo hash en otra ruta que el manifiesto nuevo ya no pide: se mueve.
    let moved = old_tracks
      .iter()
      .filter(|o| o.hash == t.hash)
      .map(|o| o.file.as_str())
      .find(|f| free(f) && !wanted.get(t.hash.as_str()).is_some_and(|w| w.contains(f)));
    if let Some(f) = moved {
      taken.insert(f);
      ops.renames.push((f.to_string(), t.file.clone()));
      continue;
    }
    // El mismo audio con otro hash: solo cambiaron los tags en la PC.
    let same_audio = t.audio_id.as_deref().and_then(|a| {
      let mut cands = old_tracks.iter().filter(|o| o.audio_id.as_deref() == Some(a)).map(|o| o.file.as_str()).filter(free);
      let first = cands.next()?;
      // Si una de las copias ya esta en la ruta pedida se usa esa.
      Some(if free(&t.file.as_str()) && old_tracks.iter().any(|o| o.file == t.file && o.audio_id.as_deref() == Some(a)) { t.file.as_str() } else { first })
    });
    if let Some(f) = same_audio {
      taken.insert(f);
      if f != t.file {
        ops.renames.push((f.to_string(), t.file.clone()));
      }
      ops.retag.push(t.hash.clone());
    } else if t.audio_id.is_some() && old_named.contains(t.file.as_str()) {
      ops.retag.push(t.hash.clone());
    } else {
      ops.push.push(t.hash.clone());
      ops.downloads.push((t.hash.clone(), t.file.clone()));
    }
  }
  let new_names: HashSet<String> = new.playlists.iter().map(|p| playlist_file(&p.name)).collect();
  if let Some(old) = old {
    ops.stale_playlists = old.playlists.iter().map(|p| playlist_file(&p.name)).filter(|f| !new_names.contains(f)).collect();
  }
  ops
}

/// Que lado manda cuando la playlist esta en los dos.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Priority {
  Phone,
  Pc,
}

impl Priority {
  /// `"phone"` o `"pc"` (como en `[sync] playlist_priority`).
  pub fn from_name(name: &str) -> Option<Priority> {
    match name {
      "phone" => Some(Priority::Phone),
      "pc" => Some(Priority::Pc),
      _ => None,
    }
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

/// Carpeta segura para el telefono: sin segmentos vacios, `.` ni `..`, con
/// los caracteres que Android/FAT no admite cambiados por `_`. Nunca es una
/// ruta absoluta.
fn safe_folder(folder: &str) -> String {
  let parts: Vec<String> = folder.split('/').filter(|s| !s.is_empty() && *s != "." && *s != "..").map(clean_segment).collect();
  parts.join("/")
}

/// Un tramo de ruta valido en el telefono: sin caracteres que Android o FAT
/// rechazan (ni `/`) y sin punto inicial (el telefono oculta esos archivos).
pub fn clean_segment(seg: &str) -> String {
  let mut out: String = seg.chars().map(|c| if c.is_control() || "\\/:*?\"<>|".contains(c) { '_' } else { c }).collect();
  if out.starts_with('.') {
    out.replace_range(0..1, "_");
  }
  out
}

/// Dos archivos distintos con la misma ruta (misma carpeta y mismo nombre,
/// sin distinguir mayusculas): a partir del segundo se agrega el inicio del
/// hash (`cancion (1a2b3c4d).ogg`). El orden de entrada decide quien
/// conserva el nombre. El mismo nombre en carpetas distintas no choca.
fn unique_file_names(tracks: &mut [Entry]) {
  let mut used: HashSet<String> = HashSet::new();
  for t in tracks.iter_mut() {
    let lower = t.file.to_lowercase();
    if used.insert(lower) {
      continue;
    }
    let (dir, name) = match t.file.rsplit_once('/') {
      Some((d, n)) => (format!("{d}/"), n.to_string()),
      None => (String::new(), t.file.clone()),
    };
    let (stem, ext) = match name.rsplit_once('.') {
      Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
      _ => (name.clone(), String::new()),
    };
    let short = &t.hash[..t.hash.len().min(8)];
    t.file = format!("{dir}{stem} ({short}){ext}");
    used.insert(t.file.to_lowercase());
  }
}

#[cfg(test)]
mod tests {
  #[test]
  fn audio_key_ignores_ogg_serial_and_crc_only() {
    let dir = std::env::temp_dir().join(format!("ketai-audio-key-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let page = |serial: u8, crc: u8, body: &[u8]| {
      let mut p = b"OggS\0\x02".to_vec();
      p.extend_from_slice(&[0; 8]);
      p.extend_from_slice(&[serial, 0, 0, 0, 0, 0, 0, 0, crc, 0, 0, 0, 1, body.len() as u8]);
      p.extend_from_slice(body);
      p
    };
    let w = |n: &str, b: &[u8]| {
      let p = dir.join(n);
      std::fs::write(&p, b).unwrap();
      audio_key(&p).unwrap()
    };
    let a = w("a.ogg", &[page(1, 7, b"AUDIO"), page(1, 8, b"MORE")].concat());
    let b = w("b.ogg", &[page(9, 3, b"AUDIO"), page(9, 4, b"MORE")].concat());
    let c = w("c.ogg", &[page(1, 7, b"AUDIO"), page(1, 8, b"MORX")].concat());
    assert_eq!(a, b, "repackaged: same key");
    assert_ne!(a, c, "different audio");
    // Lo que no es Ogg usa el hash del archivo.
    assert_eq!(w("x.mp3", b"ID3data"), hash_bytes(b"ID3data"));
    // Un Ogg cortado tampoco falla: se usa el hash entero.
    let cut = [page(1, 7, b"AUDIO"), b"OggS\0".to_vec()].concat();
    assert_eq!(w("cut.ogg", &cut), hash_bytes(&cut));
    let _ = std::fs::remove_dir_all(dir);
  }

  use super::*;

  fn manifest(tracks: &[(&str, &str)], playlists: &[&str]) -> Manifest {
    let sources: Vec<Source> = tracks
      .iter()
      .map(|(h, f)| Source { hash: h.to_string(), size: 1, file_name: f.to_string(), folder: "x".into(), lyrics: false, audio_id: None })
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
    assert_eq!(plan_ops(Some(&old), &names(&["x/a.ogg"]), &new).push, ["bb"]);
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
    let ops = plan_ops(Some(&old), &names(&["x/song.ogg"]), &new);
    assert_eq!(ops.renames, [("x/song.ogg".to_string(), "x/song (aa11).ogg".to_string())]);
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


  fn src(hash: &str, file: &str, folder: &str) -> Source {
    Source { hash: hash.into(), size: 10, file_name: file.into(), folder: folder.into(), lyrics: false, audio_id: None }
  }

  #[test]
  fn identical_songs_in_several_folders_keep_one_entry_per_folder() {
    let m = Manifest::build(
      &[src("aa", "song.ogg", "kpop"), src("aa", "song.ogg", "gym"), src("bb", "other.ogg", "gym")],
      &[],
    );
    assert_eq!(m.tracks.len(), 3);
    assert_eq!(m.tracks[0].folders, ["kpop"]);
    assert_eq!(m.tracks[1].folders, ["gym"]);
    assert_eq!(m.tracks[2].folders, ["gym"]);
  }

  #[test]
  fn different_files_with_the_same_name_are_all_kept() {
    let m = Manifest::build(
      &[src("aa11223344", "song.ogg", "a"), src("bb55667788", "song.ogg", "a"), src("cc99", "Song.OGG", "a")],
      &[],
    );
    let files: Vec<&str> = m.tracks.iter().map(|t| t.file.as_str()).collect();
    assert_eq!(files, ["a/song.ogg", "a/song (bb556677).ogg", "a/Song (cc99).OGG"]);
  }

  #[test]
  fn lyrics_flag_is_kept_if_any_copy_has_lyrics() {
    let mut with_b = src("aa", "s.ogg", "a");
    with_b.lyrics = true;
    let m = Manifest::build(&[src("aa", "s.ogg", "a"), with_b], &[]);
    assert!(m.tracks[0].lyrics);
    // Lo mismo en otra carpeta: la letra es del hash.
    let other = Manifest::build(&[src("aa", "s.ogg", "a"), src("aa", "s.ogg", "b"), { let mut l = src("aa", "s.ogg", "c"); l.lyrics = true; l }], &[]);
    assert!(other.tracks.iter().all(|t| t.lyrics));
  }

  #[test]
  fn playlists_keep_order_and_drop_unknown_tracks() {
    let m = Manifest::build(
      &[src("aa", "a.ogg", "x"), src("bb", "b.ogg", "x")],
      &[("mix".into(), vec!["bb".into(), "zz".into(), "aa".into()])],
    );
    assert_eq!(m.playlists[0].tracks, ["bb", "aa"]);
    assert_eq!(m.render_playlist(&m.playlists[0]), "#EXTM3U\n../music/x/b.ogg\n../music/x/a.ogg\n");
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
  fn the_same_song_in_two_folders_is_two_entries_with_their_paths() {
    let m = Manifest::build(&[src("aa", "song.ogg", "kpop/ballads"), src("aa", "song.ogg", "gym"), src("aa", "song.ogg", "gym")], &[]);
    let files: Vec<(&str, &str, Vec<&str>)> =
      m.tracks.iter().map(|t| (t.hash.as_str(), t.file.as_str(), t.folders.iter().map(String::as_str).collect())).collect();
    // La copia repetida (mismo hash y misma ruta) se une con la primera.
    assert_eq!(files, [("aa", "kpop/ballads/song.ogg", vec!["kpop/ballads"]), ("aa", "gym/song.ogg", vec!["gym"])]);
  }

  #[test]
  fn same_name_in_two_folders_has_no_suffix_but_a_clash_in_one_folder_does() {
    let m = Manifest::build(
      &[src("aa11223344", "x.ogg", "a"), src("bb55667788", "x.ogg", "b"), src("cc99aabbcc", "X.OGG", "a")],
      &[],
    );
    let files: Vec<&str> = m.tracks.iter().map(|t| t.file.as_str()).collect();
    assert_eq!(files, ["a/x.ogg", "b/x.ogg", "a/X (cc99aabb).OGG"]);
  }

  #[test]
  fn unsafe_folder_segments_are_sanitized() {
    let m = Manifest::build(
      &[
        src("aa", "s.ogg", "../etc//./pop"),
        src("bb", "s.ogg", "/abs/olute"),
        src("cc", "s.ogg", "a:b/c*d?\"e\"<f>|g\\h\u{1}"),
        src("dd", "s.ogg", "../.."),
      ],
      &[],
    );
    let files: Vec<&str> = m.tracks.iter().map(|t| t.file.as_str()).collect();
    assert_eq!(files, ["etc/pop/s.ogg", "abs/olute/s.ogg", "a_b/c_d__e__f__g_h_/s.ogg", "s.ogg"]);
  }

  #[test]
  fn unsafe_file_names_are_sanitized_and_never_hidden() {
    let m = Manifest::build(
      &[src("aa", "a:b?c*.ogg", "pop"), src("bb", ".hidden.ogg", "pop"), src("cc", "ok \u{1}<x>|\"y\".ogg", "pop")],
      &[],
    );
    let files: Vec<&str> = m.tracks.iter().map(|t| t.file.as_str()).collect();
    assert_eq!(files, ["pop/a_b_c_.ogg", "pop/_hidden.ogg", "pop/ok __x___y_.ogg"]);
  }

  #[test]
  fn only_manifest_version_2_is_accepted() {
    assert_eq!(MANIFEST_VERSION, 2);
    assert!(Manifest::from_json(r#"{"version":2,"tracks":[],"playlists":[]}"#).is_some());
    assert_eq!(Manifest::from_json(r#"{"version":1,"tracks":[],"playlists":[]}"#), None);
  }

  #[test]
  fn a_playlist_renders_the_first_path_of_a_duplicated_hash() {
    let m = Manifest::build(
      &[src("aa", "a.ogg", "one"), src("aa", "a.ogg", "two"), src("bb", "b.ogg", "two")],
      &[("mix".into(), vec!["bb".into(), "aa".into()])],
    );
    assert_eq!(m.render_playlist(&m.playlists[0]), "#EXTM3U\n../music/two/b.ogg\n../music/one/a.ogg\n");
  }

  #[test]
  fn a_hash_present_at_one_path_and_required_at_two_keeps_one_and_downloads_the_other() {
    let old = Manifest::build(&[src("aa", "a.ogg", "one")], &[]);
    let new = Manifest::build(&[src("aa", "a.ogg", "one"), src("aa", "a.ogg", "two")], &[]);
    let ops = plan_ops(Some(&old), &names(&["one/a.ogg"]), &new);
    assert!(ops.renames.is_empty());
    assert!(ops.retag.is_empty());
    assert_eq!(ops.push, ["aa"]);
    assert_eq!(ops.downloads, [("aa".to_string(), "two/a.ogg".to_string())]);
  }

  #[test]
  fn a_hash_that_moved_to_another_folder_is_renamed() {
    let old = Manifest::build(&[src("aa", "a.ogg", "one")], &[]);
    let new = Manifest::build(&[src("aa", "a.ogg", "two")], &[]);
    let ops = plan_ops(Some(&old), &names(&["one/a.ogg"]), &new);
    assert_eq!(ops.renames, [("one/a.ogg".to_string(), "two/a.ogg".to_string())]);
    assert!(ops.push.is_empty());
  }

  #[test]
  fn lyrics_live_by_hash() {
    assert_eq!(lyrics_path("abc"), "lyrics/abc.ttml");
  }

  #[test]
  fn the_same_audio_with_new_tags_is_a_retag_not_a_download() {
    let entry = |hash: &str, file: &str| Entry { hash: hash.into(), file: file.into(), size: 1, folders: vec![], lyrics: false, audio_id: Some(format!("a-{file}")) };
    let old = Manifest { version: MANIFEST_VERSION, tracks: vec![entry("h1", "a.ogg"), entry("h2", "b.ogg")], playlists: vec![], playlist_priority: None, meta: None };
    let mut new = old.clone();
    new.tracks[0].hash = "h1b".into();
    new.tracks[1].audio_id = None;
    new.tracks[1].hash = "h2b".into();
    let present: HashSet<String> = ["a.ogg".to_string(), "b.ogg".to_string()].into();
    let ops = plan_ops(Some(&old), &present, &new);
    assert_eq!(ops.retag, vec!["h1b".to_string()]);
    // Sin identidad de audio (PC vieja) se baja entera, como antes.
    assert_eq!(ops.push, vec!["h2b".to_string()]);
    assert!(ops.renames.is_empty());
  }

  #[test]
  fn an_old_manifest_without_audio_ids_retags_by_name_once() {
    let entry = |hash: &str, file: &str, audio: Option<&str>| Entry { hash: hash.into(), file: file.into(), size: 1, folders: vec![], lyrics: false, audio_id: audio.map(str::to_string) };
    let old = Manifest { version: MANIFEST_VERSION, tracks: vec![entry("h1", "a.ogg", None), entry("h2", "gone.ogg", None)], playlists: vec![], playlist_priority: None, meta: None };
    let new = Manifest { tracks: vec![entry("h1b", "a.ogg", Some("x")), entry("h2b", "gone.ogg", Some("y")), entry("h3", "new.ogg", Some("z"))], ..old.clone() };
    // gone.ogg ya no esta en el telefono: se baja.
    let present: HashSet<String> = ["a.ogg".to_string()].into();
    let ops = plan_ops(Some(&old), &present, &new);
    assert_eq!(ops.retag, vec!["h1b".to_string()]);
    assert_eq!(ops.push, vec!["h2b".to_string(), "h3".to_string()]);
  }
}