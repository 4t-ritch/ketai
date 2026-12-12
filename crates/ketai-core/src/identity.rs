//! Identidad de una cancion que sobrevive a editar sus tags.
//!
//! - `audio_id`: hash solo del audio. Los tags (y en Ogg el empaquetado en
//!   paginas) quedan fuera, asi editar titulo o portada en la PC o en el
//!   telefono no cambia la identidad.
//! - `Tags` y `Tags::fingerprint`: los valores de los tags normalizados y su
//!   hash. Los mismos datos dan el mismo hash aunque cada programa los
//!   escriba con otros bytes.
//!
//! Todo se lee en bloques (sin cargar el archivo entero) para que en el
//! telefono no pese.

use std::{
  fs::File,
  io::{self, BufReader, Read, Seek, SeekFrom},
  path::Path,
};

use lofty::{
  config::WriteOptions,
  file::TaggedFileExt,
  picture::{MimeType, Picture, PictureType},
  prelude::{Accessor, ItemKey, TagExt},
  tag::Tag,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Version del calculo; va en el prefijo para poder cambiarlo sin mezclar.
const ID_VERSION: &str = "a1";
const BUF: usize = 256 * 1024;

fn hex(d: impl AsRef<[u8]>) -> String {
  d.as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

/// Hash del audio de `path`, sin los tags. Formatos: Ogg (Vorbis, Opus,
/// FLAC en Ogg), MP3, FLAC, MP4/M4A y WAV; cualquier otro usa el archivo
/// entero (igual que `sync::hash_file`).
pub fn audio_id(path: &Path) -> io::Result<String> {
  let mut f = BufReader::with_capacity(BUF, File::open(path)?);
  let mut magic = [0u8; 12];
  let n = read_up_to(&mut f, &mut magic)?;
  f.seek(SeekFrom::Start(0))?;
  let m = &magic[..n];
  let mut h = Sha256::new();
  let kind = if m.starts_with(b"OggS") {
    match ogg(&mut f, &mut h)? {
      true => "ogg",
      false => return whole(path),
    }
  } else if m.starts_with(b"fLaC") {
    flac(&mut f, &mut h)?;
    "flac"
  } else if m.len() >= 8 && &m[4..8] == b"ftyp" {
    mp4(&mut f, &mut h)?;
    "mp4"
  } else if m.starts_with(b"RIFF") && m.len() >= 12 && &m[8..12] == b"WAVE" {
    wav(&mut f, &mut h)?;
    "wav"
  } else if m.starts_with(b"ID3") || (m.len() >= 2 && m[0] == 0xFF && m[1] & 0xE0 == 0xE0) {
    mp3(&mut f, &mut h)?;
    "mp3"
  } else {
    return whole(path);
  };
  Ok(format!("{ID_VERSION}:{kind}:{}", hex(h.finalize())))
}

fn whole(path: &Path) -> io::Result<String> {
  Ok(format!("{ID_VERSION}:file:{}", crate::sync::hash_file(path)?))
}

fn read_up_to(r: &mut impl Read, buf: &mut [u8]) -> io::Result<usize> {
  let mut n = 0;
  while n < buf.len() {
    match r.read(&mut buf[n..])? {
      0 => break,
      k => n += k,
    }
  }
  Ok(n)
}

/// Copia `len` bytes de `r` al hash.
fn feed(r: &mut impl Read, h: &mut Sha256, mut len: u64) -> io::Result<()> {
  let mut buf = vec![0u8; BUF.min(len as usize).max(1)];
  while len > 0 {
    let k = r.read(&mut buf[..BUF.min(len as usize)])?;
    if k == 0 {
      break;
    }
    h.update(&buf[..k]);
    len -= k as u64;
  }
  Ok(())
}

/// Ogg: rearma los paquetes de cada flujo y deja fuera el de comentarios
/// (el segundo en Vorbis y Opus; en FLAC dentro de Ogg los bloques de
/// metadata despues del primero). Asi no importa como se repartieron en
/// paginas. Devuelve false si no es un Ogg valido.
fn ogg(f: &mut impl Read, h: &mut Sha256) -> io::Result<bool> {
  use std::collections::HashMap;
  // Por flujo: paquete a medias y cuantos paquetes completos lleva.
  let mut streams: HashMap<u32, (Vec<u8>, u64, bool)> = HashMap::new();
  let mut head = [0u8; 27];
  loop {
    match read_up_to(f, &mut head)? {
      0 => break,
      27 => {}
      _ => return Ok(false),
    }
    if &head[..4] != b"OggS" {
      return Ok(false);
    }
    let serial = u32::from_le_bytes([head[14], head[15], head[16], head[17]]);
    let mut table = vec![0u8; head[26] as usize];
    if read_up_to(f, &mut table)? != table.len() {
      return Ok(false);
    }
    let (partial, count, flac) = streams.entry(serial).or_insert((Vec::new(), 0, false));
    for &lace in &table {
      let start = partial.len();
      partial.resize(start + lace as usize, 0);
      if read_up_to(f, &mut partial[start..])? != lace as usize {
        return Ok(false);
      }
      if lace < 255 {
        // Paquete completo.
        if *count == 0 && partial.starts_with(b"\x7FFLAC") {
          *flac = true;
        }
        // Vorbis/Opus: el segundo paquete son los comentarios. FLAC en Ogg:
        // despues del primero, todo lo que no es trama de audio es metadata.
        let skip = if *flac { *count >= 1 && !is_flac_frame(partial) } else { *count == 1 };
        if !skip {
          h.update((partial.len() as u64).to_le_bytes());
          h.update(&partial[..]);
        }
        *count += 1;
        partial.clear();
      }
    }
  }
  Ok(!streams.is_empty())
}

/// En FLAC dentro de Ogg, los paquetes de audio empiezan con el sync 0xFFF8/9.
fn is_flac_frame(p: &[u8]) -> bool {
  p.len() >= 2 && p[0] == 0xFF && p[1] & 0xFE == 0xF8
}

/// FLAC: STREAMINFO (formato y MD5 del audio) y las tramas; el resto de los
/// bloques de metadata (comentarios, imagenes, relleno) quedan fuera.
fn flac(f: &mut (impl Read + Seek), h: &mut Sha256) -> io::Result<()> {
  f.seek(SeekFrom::Start(4))?;
  loop {
    let mut bh = [0u8; 4];
    f.read_exact(&mut bh)?;
    let last = bh[0] & 0x80 != 0;
    let kind = bh[0] & 0x7F;
    let len = u32::from_be_bytes([0, bh[1], bh[2], bh[3]]) as u64;
    if kind == 0 {
      feed(f, h, len)?;
    } else {
      f.seek(SeekFrom::Current(len as i64))?;
    }
    if last {
      break;
    }
  }
  feed(f, h, u64::MAX)
}

/// MP4/M4A: solo el contenido de las cajas `mdat` (el audio); los tags van
/// en `moov/udta` y editarlos puede mover el resto del archivo.
fn mp4(f: &mut (impl Read + Seek), h: &mut Sha256) -> io::Result<()> {
  let end = f.seek(SeekFrom::End(0))?;
  let mut at = 0u64;
  while at + 8 <= end {
    f.seek(SeekFrom::Start(at))?;
    let mut bh = [0u8; 8];
    f.read_exact(&mut bh)?;
    let mut size = u32::from_be_bytes([bh[0], bh[1], bh[2], bh[3]]) as u64;
    let mut header = 8;
    if size == 1 {
      let mut big = [0u8; 8];
      f.read_exact(&mut big)?;
      size = u64::from_be_bytes(big);
      header = 16;
    } else if size == 0 {
      size = end - at;
    }
    if size < header {
      break;
    }
    if &bh[4..8] == b"mdat" {
      feed(f, h, size - header)?;
    }
    at += size;
  }
  Ok(())
}

/// WAV: el formato (`fmt `) y los datos (`data`); sin LIST/id3.
fn wav(f: &mut (impl Read + Seek), h: &mut Sha256) -> io::Result<()> {
  f.seek(SeekFrom::Start(12))?;
  loop {
    let mut ch = [0u8; 8];
    if read_up_to(f, &mut ch)? < 8 {
      break;
    }
    let len = u32::from_le_bytes([ch[4], ch[5], ch[6], ch[7]]) as u64;
    if &ch[..4] == b"fmt " || &ch[..4] == b"data" {
      feed(f, h, len)?;
    } else {
      f.seek(SeekFrom::Current(len as i64))?;
    }
    if len % 2 == 1 {
      f.seek(SeekFrom::Current(1))?;
    }
  }
  Ok(())
}

/// MP3: lo que queda entre el ID3v2 del principio y los tags del final
/// (APEv2, Lyrics3 e ID3v1).
fn mp3(f: &mut (impl Read + Seek), h: &mut Sha256) -> io::Result<()> {
  let end = f.seek(SeekFrom::End(0))?;
  // Inicio: saltar uno o mas ID3v2.
  let mut start = 0u64;
  loop {
    f.seek(SeekFrom::Start(start))?;
    let mut id3 = [0u8; 10];
    if read_up_to(f, &mut id3)? < 10 || &id3[..3] != b"ID3" {
      break;
    }
    let size = id3[6..10].iter().fold(0u64, |a, b| (a << 7) | (*b as u64 & 0x7F));
    let footer = if id3[5] & 0x10 != 0 { 10 } else { 0 };
    start += 10 + size + footer;
  }
  // Final: ID3v1, Lyrics3v2 y APEv2, en ese orden desde el final.
  let mut stop = end;
  if tail(f, start, stop, 128)?.starts_with(b"TAG") {
    stop -= 128;
  }
  let l3 = tail(f, start, stop, 15)?;
  if l3.len() == 15
    && &l3[6..] == b"LYRICS200"
    && let Ok(n) = std::str::from_utf8(&l3[..6]).unwrap_or("").parse::<u64>()
  {
    stop = stop.saturating_sub(n + 15);
  }
  let ape = tail(f, start, stop, 32)?;
  if ape.starts_with(b"APETAGEX") {
    let size = u32::from_le_bytes([ape[12], ape[13], ape[14], ape[15]]) as u64;
    let has_header = ape[23] & 0x80 != 0;
    stop = stop.saturating_sub(size + if has_header { 32 } else { 0 });
  }
  f.seek(SeekFrom::Start(start))?;
  feed(f, h, stop.saturating_sub(start))
}

/// Los `n` bytes que terminan en `from` (vacio si no caben despues de `start`).
fn tail(f: &mut (impl Read + Seek), start: u64, from: u64, n: u64) -> io::Result<Vec<u8>> {
  if from < n + start {
    return Ok(Vec::new());
  }
  f.seek(SeekFrom::Start(from - n))?;
  let mut b = vec![0u8; n as usize];
  f.read_exact(&mut b)?;
  Ok(b)
}

/// Tags editables de una cancion. `cover` es la imagen de portada (JPEG o
/// PNG); en la huella entra su hash, no los bytes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tags {
  pub title: Option<String>,
  pub artist: Option<String>,
  pub album: Option<String>,
  pub album_artist: Option<String>,
  pub genre: Option<String>,
  pub year: Option<u32>,
  pub track: Option<u32>,
  /// En JSON va en base64.
  #[serde(default, with = "cover_b64", skip_serializing_if = "Option::is_none")]
  pub cover: Option<Vec<u8>>,
}

mod cover_b64 {
  use base64::{Engine, engine::general_purpose::STANDARD};
  use serde::{Deserialize, Deserializer, Serializer};

  pub fn serialize<S: Serializer>(v: &Option<Vec<u8>>, s: S) -> Result<S::Ok, S::Error> {
    match v {
      Some(b) => s.serialize_str(&STANDARD.encode(b)),
      None => s.serialize_none(),
    }
  }

  pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Vec<u8>>, D::Error> {
    let t: Option<String> = Option::deserialize(d)?;
    t.map(|t| STANDARD.decode(t).map_err(serde::de::Error::custom)).transpose()
  }
}

/// Edicion de tags hecha en un lado (por ejemplo el telefono) para aplicar
/// en el otro. `hash` es el hash del archivo que tenia el otro lado cuando
/// se edito (el del manifiesto); `base` los tags antes de editar y `tags` los
/// nuevos; `at` en milisegundos desde 1970.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TagEdit {
  pub hash: String,
  pub audio_id: String,
  pub base: Tags,
  pub tags: Tags,
  pub at: i64,
}

/// Resultado de aplicar una edicion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Applied {
  /// Se escribio el archivo.
  Written,
  /// Ya decia lo mismo.
  Same,
  /// El audio no es el de la edicion: no se toco nada.
  OtherAudio,
}

/// Une por campo: lo que cambio un solo lado contra `base` gana; si los dos
/// cambiaron el mismo campo gana el mas nuevo (`mine_newer`).
pub fn merge(base: &Tags, mine: &Tags, theirs: &Tags, mine_newer: bool) -> Tags {
  fn pick<T: Clone + PartialEq>(b: &T, m: &T, t: &T, mine_newer: bool) -> T {
    match (m != b, t != b) {
      (true, false) => m.clone(),
      (false, _) => t.clone(),
      (true, true) => if mine_newer { m.clone() } else { t.clone() },
    }
  }
  // Se comparan los valores normalizados: espacios de mas no son un cambio.
  let n = |t: &Tags| Tags {
    title: norm(&t.title),
    artist: norm(&t.artist),
    album: norm(&t.album),
    album_artist: norm(&t.album_artist),
    genre: norm(&t.genre),
    ..t.clone()
  };
  let (b, m, t) = (n(base), n(mine), n(theirs));
  Tags {
    title: pick(&b.title, &m.title, &t.title, mine_newer),
    artist: pick(&b.artist, &m.artist, &t.artist, mine_newer),
    album: pick(&b.album, &m.album, &t.album, mine_newer),
    album_artist: pick(&b.album_artist, &m.album_artist, &t.album_artist, mine_newer),
    genre: pick(&b.genre, &m.genre, &t.genre, mine_newer),
    year: pick(&b.year, &m.year, &t.year, mine_newer),
    track: pick(&b.track, &m.track, &t.track, mine_newer),
    cover: pick(&b.cover, &m.cover, &t.cover, mine_newer),
  }
}

impl TagEdit {
  /// Aplica la edicion al archivo `path` uniendo con lo que tenga hoy. Si
  /// el archivo tambien cambio el mismo campo, gana la edicion mas nueva
  /// (la fecha del archivo cuenta como la de su ultimo cambio).
  pub fn apply(&self, path: &Path) -> io::Result<Applied> {
    if audio_id(path)? != self.audio_id {
      return Ok(Applied::OtherAudio);
    }
    let current = Tags::read(path)?;
    let modified = std::fs::metadata(path)?
      .modified()
      .ok()
      .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
      .map_or(0, |d| d.as_millis() as i64);
    let merged = merge(&self.base, &self.tags, &current, self.at >= modified);
    if merged.fingerprint() == current.fingerprint() {
      return Ok(Applied::Same);
    }
    merged.write(path)?;
    Ok(Applied::Written)
  }
}

/// Texto normalizado: sin espacios de mas; vacio cuenta como ausente.
fn norm(s: &Option<String>) -> Option<String> {
  let t = s.as_deref()?.split_whitespace().collect::<Vec<_>>().join(" ");
  (!t.is_empty()).then_some(t)
}

impl Tags {
  /// Hash de los valores (no de los bytes del archivo): igual en la PC y el
  /// telefono si los tags dicen lo mismo.
  pub fn fingerprint(&self) -> String {
    let v = serde_json::json!({
      "title": norm(&self.title),
      "artist": norm(&self.artist),
      "album": norm(&self.album),
      "album_artist": norm(&self.album_artist),
      "genre": norm(&self.genre),
      "year": self.year,
      "track": self.track,
      "cover": self.cover.as_ref().map(|c| hex(Sha256::digest(c))),
    });
    format!("t1:{}", hex(Sha256::digest(v.to_string().as_bytes())))
  }

  /// Lee los tags de `path` (el tag principal del formato).
  pub fn read(path: &Path) -> io::Result<Tags> {
    Tags::read_from(File::open(path)?)
  }

  /// Lee los tags de un archivo ya abierto (en Android, el que entrega el
  /// sistema sin copiar la cancion). El formato se reconoce por el
  /// contenido, no por la extension. Solo se leen los encabezados.
  pub fn read_from(file: File) -> io::Result<Tags> {
    let file = lofty::probe::Probe::new(BufReader::new(file))
      .guess_file_type()
      .map_err(io::Error::other)?
      .read()
      .map_err(io::Error::other)?;
    let Some(tag) = file.primary_tag().or_else(|| file.first_tag()) else { return Ok(Tags::default()) };
    Ok(Tags {
      title: tag.title().map(|s| s.into_owned()),
      artist: tag.artist().map(|s| s.into_owned()),
      album: tag.album().map(|s| s.into_owned()),
      album_artist: tag.get_string(ItemKey::AlbumArtist).map(str::to_string),
      genre: tag.genre().map(|s| s.into_owned()),
      year: tag.get_string(ItemKey::RecordingDate).and_then(|d| d.get(..4)).and_then(|y| y.parse().ok()),
      track: tag.track(),
      cover: tag.pictures().iter().find(|p| p.pic_type() == PictureType::CoverFront).or_else(|| tag.pictures().first()).map(|p| p.data().to_vec()),
    })
  }

  /// Escribe estos tags en `path` (reemplaza los campos; `None` los borra).
  /// No toca el audio: `audio_id` sigue igual.
  pub fn write(&self, path: &Path) -> io::Result<()> {
    let mut file = lofty::read_from_path(path).map_err(io::Error::other)?;
    let kind = file.primary_tag_type();
    if file.tag(kind).is_none() {
      file.insert_tag(Tag::new(kind));
    }
    let tag = file.tag_mut(kind).expect("tag inserted");
    set(tag, norm(&self.title), |t, v| t.set_title(v), |t| t.remove_title());
    set(tag, norm(&self.artist), |t, v| t.set_artist(v), |t| t.remove_artist());
    set(tag, norm(&self.album), |t, v| t.set_album(v), |t| t.remove_album());
    set(tag, norm(&self.genre), |t, v| t.set_genre(v), |t| t.remove_genre());
    match norm(&self.album_artist) {
      Some(v) => {
        tag.insert_text(ItemKey::AlbumArtist, v);
      }
      None => tag.remove_key(ItemKey::AlbumArtist),
    }
    match self.year {
      Some(y) => {
        tag.insert_text(ItemKey::RecordingDate, y.to_string());
      }
      None => tag.remove_key(ItemKey::RecordingDate),
    }
    match self.track {
      Some(n) => tag.set_track(n),
      None => tag.remove_track(),
    }
    tag.remove_picture_type(PictureType::CoverFront);
    if let Some(c) = &self.cover {
      let mime = if c.starts_with(b"\x89PNG") { MimeType::Png } else { MimeType::Jpeg };
      tag.push_picture(Picture::unchecked(c.clone()).pic_type(PictureType::CoverFront).mime_type(mime).build());
    }
    tag.save_to_path(path, WriteOptions::default()).map_err(io::Error::other)
  }
}

fn set(tag: &mut Tag, v: Option<String>, put: impl FnOnce(&mut Tag, String), del: impl FnOnce(&mut Tag)) {
  match v {
    Some(v) => put(tag, v),
    None => del(tag),
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn fixture(name: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
  }

  /// Carpeta temporal propia del test (se borra al empezar).
  fn scratch(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("ketai-identity-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
  }

  /// Copia el fixture a un temporal, le cambia los tags y compara.
  fn survives_retag(name: &str) {
    let dir = scratch(name);
    let copy = dir.join(name);
    std::fs::copy(fixture(name), &copy).unwrap();
    let before = audio_id(&copy).unwrap();
    let bytes_before = crate::sync::hash_file(&copy).unwrap();
    let mut t = Tags::read(&copy).unwrap();
    t.title = Some("A completely different and much longer title".into());
    t.artist = Some("Someone Else".into());
    t.genre = None;
    t.write(&copy).unwrap();
    assert_ne!(crate::sync::hash_file(&copy).unwrap(), bytes_before, "{name}: the file did change");
    assert_eq!(audio_id(&copy).unwrap(), before, "{name}: audio id must not change");
    assert_eq!(Tags::read(&copy).unwrap().title.as_deref(), Some("A completely different and much longer title"));
  }

  #[test]
  fn editing_tags_keeps_the_audio_id_in_every_format() {
    // opus.ogg es un fixture minimo que lofty no lee; las canciones Opus reales
    // se prueban igual que Vorbis (mismo camino Ogg en audio_id).
    for f in ["vorbis.ogg", "full_tags.ogg", "tagged_cover.mp3", "aac_lc.m4a"] {
      survives_retag(f);
    }
  }

  #[test]
  fn different_audio_gives_a_different_id_and_same_audio_the_same() {
    let vorbis = audio_id(&fixture("vorbis.ogg")).unwrap();
    let opus = audio_id(&fixture("opus.ogg")).unwrap();
    assert!(vorbis.starts_with("a1:ogg:"));
    assert_ne!(vorbis, opus);
    // vorbis_lyrics.ogg es el mismo audio con otros tags.
    assert_eq!(audio_id(&fixture("vorbis_lyrics.ogg")).unwrap(), vorbis);
  }

  #[test]
  fn the_same_tag_values_give_the_same_fingerprint() {
    let a = Tags { title: Some(" Song  Name ".into()), artist: Some("X".into()), ..Default::default() };
    let b = Tags { title: Some("Song Name".into()), artist: Some("X".into()), album: Some("".into()), ..Default::default() };
    assert_eq!(a.fingerprint(), b.fingerprint());
    let c = Tags { title: Some("Song Name 2".into()), ..a.clone() };
    assert_ne!(a.fingerprint(), c.fingerprint());
  }

  #[test]
  fn merge_keeps_each_sides_changes_and_the_newest_on_the_same_field() {
    let base = Tags { title: Some("A".into()), artist: Some("X".into()), genre: Some("Pop".into()), ..Default::default() };
    let mine = Tags { title: Some("A2".into()), genre: Some("Rock".into()), ..base.clone() };
    let theirs = Tags { artist: Some("Y".into()), genre: Some("Jazz".into()), ..base.clone() };
    let m = merge(&base, &mine, &theirs, true);
    assert_eq!((m.title.as_deref(), m.artist.as_deref(), m.genre.as_deref()), (Some("A2"), Some("Y"), Some("Rock")));
    assert_eq!(merge(&base, &mine, &theirs, false).genre.as_deref(), Some("Jazz"));
  }

  #[test]
  fn an_edit_applies_to_the_same_audio_and_never_to_other_audio() {
    let dir = scratch("edit");
    let file = dir.join("s.mp3");
    std::fs::copy(fixture("tagged_cover.mp3"), &file).unwrap();
    let base = Tags::read(&file).unwrap();
    let edit = TagEdit { hash: String::new(), audio_id: audio_id(&file).unwrap(), base: base.clone(), tags: Tags { title: Some("New".into()), ..base.clone() }, at: i64::MAX };
    assert_eq!(edit.apply(&file).unwrap(), Applied::Written);
    assert_eq!(Tags::read(&file).unwrap().title.as_deref(), Some("New"));
    assert_eq!(edit.apply(&file).unwrap(), Applied::Same);
    let other = dir.join("o.ogg");
    std::fs::copy(fixture("vorbis.ogg"), &other).unwrap();
    assert_eq!(edit.apply(&other).unwrap(), Applied::OtherAudio);
    // La portada viaja en base64 y vuelve igual.
    let json = serde_json::to_string(&edit).unwrap();
    assert_eq!(serde_json::from_str::<TagEdit>(&json).unwrap(), edit);
  }

  #[test]
  fn tags_are_read_from_a_path_without_extension() {
    let dir = scratch("noext");
    for f in ["vorbis.ogg", "tagged_cover.mp3", "aac_lc.m4a"] {
      let p = dir.join(f.replace('.', "_"));
      std::fs::copy(fixture(f), &p).unwrap();
      assert_eq!(Tags::read(&p).unwrap(), Tags::read(&fixture(f)).unwrap(), "{f}");
    }
  }

  #[test]
  fn an_unknown_format_falls_back_to_the_whole_file() {
    let p = scratch("bin").join("x.bin");
    std::fs::write(&p, b"hello").unwrap();
    assert!(audio_id(&p).unwrap().starts_with("a1:file:"));
  }
}
