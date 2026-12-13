//! Canciones que manda el telefono a la PC durante la ventana de
//! emparejamiento (`PUT /upload/<hash>`).
//!
//! Solo se escribe dentro de la carpeta de recibidos (`~/ketai/mobile`): el
//! nombre que manda el telefono se reduce a un nombre de archivo de audio, sin
//! carpetas. Cada cancion se arma en `.uploads/<hash>.part` (asi un corte se
//! retoma desde el byte que ya llego) y solo pasa a la carpeta cuando esta
//! completa y su contenido da el hash anunciado. Nunca se pisa ni se borra un
//! archivo que ya estaba: una cancion que la PC ya tiene no se recibe.

use std::{
  collections::{HashMap, HashSet},
  fs::{self, OpenOptions},
  io::{self, Read, Write},
  path::{Path, PathBuf},
  sync::Mutex,
};

use ketai_core::{
  library::EXTENSIONS,
  identity::audio_id as audio_key,
  sync::{clean_segment, hash_file},
};

/// Tamano maximo de una cancion recibida.
pub const MAX_SIZE: u64 = 2 * 1024 * 1024 * 1024;
/// Una parte sin tocar por mas que esto se borra al abrir otra ventana.
const PART_MAX_AGE: std::time::Duration = std::time::Duration::from_secs(7 * 24 * 3600);
/// Carpeta (dentro de la de recibidos) de las canciones a medio llegar.
const PARTS: &str = ".uploads";

/// La carpeta de recibidos y lo que la PC ya tiene (por hash).
pub struct Upload {
  dir: PathBuf,
  known: Mutex<HashSet<String>>,
  /// Claves de audio (`audio_key`) de lo que la PC ya tiene: la misma
  /// cancion con otro empaquetado tampoco se guarda dos veces.
  known_audio: Mutex<HashSet<String>>,
  /// Archivos de la biblioteca por tamano: una cancion que la PC tiene pero
  /// nunca calculo su hash (nunca se sincronizo) se reconoce comparando solo
  /// con los archivos del mismo tamano.
  by_size: HashMap<u64, Vec<PathBuf>>,
  /// Hashes recibiendose ahora: dos pedidos a la vez no escriben el mismo.
  writing: Mutex<HashSet<String>>,
}

/// Como quedo una parte recibida.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
  /// Falta: ya hay estos bytes.
  Partial(u64),
  /// Completa y verificada: nombre con que quedo en la carpeta.
  Done(String),
}

#[derive(Debug)]
pub enum UploadError {
  /// La PC ya tiene esa cancion.
  Have,
  /// El telefono no sigue desde donde quedo: hay estos bytes (o otro pedido
  /// esta mandando la misma cancion).
  Offset(u64),
  /// Mas grande que `MAX_SIZE` o que el tamano anunciado.
  TooBig,
  /// Nombre que no es un archivo de audio.
  BadName,
  /// Carpeta absoluta, con `..`, `.`, tramos vacios o barras invertidas.
  BadDir,
  /// Completa pero el contenido no da el hash: se descarta.
  Mismatch,
  Io(io::Error),
}

impl From<io::Error> for UploadError {
  fn from(e: io::Error) -> Self {
    UploadError::Io(e)
  }
}

/// Saca el hash de `writing` al terminar, tambien si hay un error.
struct Writing<'a>(&'a Mutex<HashSet<String>>, String);

impl Drop for Writing<'_> {
  fn drop(&mut self) {
    lock(self.0).remove(&self.1);
  }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
  m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Upload {
  pub fn new(dir: PathBuf, known: HashSet<String>) -> Self {
    drop_stale_parts(&dir.join(PARTS), PART_MAX_AGE);
    Self { dir, known: Mutex::new(known), known_audio: Mutex::new(HashSet::new()), by_size: HashMap::new(), writing: Mutex::new(HashSet::new()) }
  }

  /// Archivos de la biblioteca (para reconocer por tamano y hash).
  pub fn with_library(mut self, files: impl IntoIterator<Item = PathBuf>) -> Self {
    for p in files {
      if let Ok(m) = fs::metadata(&p) {
        self.by_size.entry(m.len()).or_default().push(p);
      }
    }
    self
  }

  /// Si la PC tiene un archivo de ese tamano con ese hash (y lo recuerda).
  fn in_library(&self, hash: &str, size: u64) -> bool {
    let found = self.by_size.get(&size).into_iter().flatten().any(|p| hash_file(p).is_ok_and(|h| h == hash));
    if found {
      lock(&self.known).insert(hash.to_string());
    }
    found
  }

  /// Agrega las claves de audio que la PC ya tiene.
  pub fn with_audio(self, audio: HashSet<String>) -> Self {
    lock(&self.known_audio).extend(audio);
    self
  }

  pub fn has(&self, hash: &str) -> bool {
    lock(&self.known).contains(hash)
  }

  /// De `hashes`, los que la PC no tiene (en el mismo orden, sin repetir).
  /// `sizes`: tamano de cada hash, si el telefono lo manda (para buscar en
  /// la biblioteca lo que nunca se sincronizo).
  pub fn missing(&self, hashes: &[String], sizes: &HashMap<String, u64>) -> Vec<String> {
    let mut seen = HashSet::new();
    let unknown: Vec<String> = {
      let known = lock(&self.known);
      hashes.iter().filter(|h| !known.contains(*h) && seen.insert(h.as_str())).cloned().collect()
    };
    unknown.into_iter().filter(|h| !sizes.get(h).is_some_and(|&s| self.in_library(h, s))).collect()
  }

  fn part(&self, hash: &str) -> PathBuf {
    self.dir.join(PARTS).join(format!("{hash}.part"))
  }

  /// Bytes que ya llegaron de esa cancion.
  pub fn offset(&self, hash: &str) -> u64 {
    fs::metadata(self.part(hash)).map(|m| m.len()).unwrap_or(0)
  }

  /// Recibe `len` bytes de `body` a partir de `offset` para la cancion `hash`
  /// de `size` bytes que se llama `name`. `on_bytes` se llama con cada bloque
  /// escrito (avance). Si se corta a mitad, lo que llego queda para retomar.
  #[cfg(test)]
  #[allow(clippy::too_many_arguments)]
  pub fn receive(
    &self,
    hash: &str,
    name: &str,
    size: u64,
    offset: u64,
    len: u64,
    body: &mut impl Read,
    on_bytes: impl FnMut(u64),
  ) -> Result<Outcome, UploadError> {
    self.receive_in(None, hash, name, size, offset, len, body, on_bytes)
  }

  /// Igual que `receive`, pero la cancion queda en la subcarpeta `dir` (ruta
  /// relativa que manda el telefono, con `/`) dentro de la carpeta de
  /// recibidos. Cada tramo se limpia con `clean_segment`; `..`, rutas
  /// absolutas y barras invertidas se rechazan. `Done` trae la ruta relativa.
  #[allow(clippy::too_many_arguments)]
  pub fn receive_in(
    &self,
    dir: Option<&str>,
    hash: &str,
    name: &str,
    size: u64,
    offset: u64,
    len: u64,
    body: &mut impl Read,
    mut on_bytes: impl FnMut(u64),
  ) -> Result<Outcome, UploadError> {
    if self.has(hash) || (offset == 0 && self.in_library(hash, size)) {
      return Err(UploadError::Have);
    }
    let name = safe_name(name).ok_or(UploadError::BadName)?;
    let sub = match dir {
      Some(d) => safe_upload_dir(d).ok_or(UploadError::BadDir)?,
      None => String::new(),
    };
    if size == 0 || size > MAX_SIZE || offset.checked_add(len).is_none_or(|end| end > size) {
      return Err(UploadError::TooBig);
    }
    if !lock(&self.writing).insert(hash.to_string()) {
      return Err(UploadError::Offset(self.offset(hash)));
    }
    let _writing = Writing(&self.writing, hash.to_string());
    let have = self.offset(hash);
    if have != offset {
      return Err(UploadError::Offset(have));
    }
    let part = self.part(hash);
    fs::create_dir_all(part.parent().unwrap_or(&self.dir))?;
    let mut file = OpenOptions::new().create(true).append(true).open(&part)?;
    let mut left = len;
    let mut buf = vec![0u8; 64 * 1024];
    while left > 0 {
      let want = left.min(buf.len() as u64) as usize;
      let n = body.read(&mut buf[..want])?;
      if n == 0 {
        file.flush()?;
        return Err(UploadError::Io(io::Error::new(io::ErrorKind::UnexpectedEof, "upload cut")));
      }
      file.write_all(&buf[..n])?;
      left -= n as u64;
      on_bytes(n as u64);
    }
    file.flush()?;
    drop(file);
    let now = offset + len;
    if now < size {
      return Ok(Outcome::Partial(now));
    }
    // Completa: se queda solo si el contenido es el anunciado.
    if hash_file(&part)? != hash {
      let _ = fs::remove_file(&part);
      return Err(UploadError::Mismatch);
    }
    // El mismo audio que ya esta con otro empaquetado: no se guarda.
    let audio = audio_key(&part)?;
    if !lock(&self.known_audio).insert(audio.clone()) {
      let _ = fs::remove_file(&part);
      lock(&self.known).insert(hash.to_string());
      return Err(UploadError::Have);
    }
    let folder = if sub.is_empty() { self.dir.clone() } else { self.dir.join(&sub) };
    fs::create_dir_all(&folder)?;
    let target = match free_name(&folder, &name, hash) {
      Some(t) => t,
      None => {
        lock(&self.known_audio).remove(&audio);
        return Err(UploadError::Have);
      }
    };
    place(&part, &folder.join(&target), |a, b| fs::hard_link(a, b))?;
    let _ = fs::remove_file(&part);
    lock(&self.known).insert(hash.to_string());
    Ok(Outcome::Done(if sub.is_empty() { target } else { format!("{sub}/{target}") }))
  }
}

/// Pone la parte completa en `target` sin pisar nada: primero con un enlace
/// (`hard_link` falla si `target` existe, a diferencia de rename); si el
/// sistema de archivos no tiene enlaces (exFAT, FAT, algunos montajes de red),
/// copiando a un archivo nuevo (`create_new` tambien falla si existe). Una
/// copia cortada se borra: nunca queda media cancion en la carpeta.
fn place(part: &Path, target: &Path, link: impl Fn(&Path, &Path) -> io::Result<()>) -> io::Result<()> {
  match link(part, target) {
    Ok(()) => return Ok(()),
    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Err(e),
    Err(_) => {}
  }
  let mut out = OpenOptions::new().write(true).create_new(true).open(target)?;
  let copied = io::copy(&mut fs::File::open(part)?, &mut out).and_then(|_| out.sync_all());
  if let Err(e) = copied {
    drop(out);
    let _ = fs::remove_file(target);
    return Err(e);
  }
  Ok(())
}

/// Borra las partes `.part` sin cambios hace mas de `max_age` (subidas que
/// nunca se retomaron), asi no llenan el disco.
fn drop_stale_parts(parts: &Path, max_age: std::time::Duration) {
  let Ok(entries) = fs::read_dir(parts) else { return };
  for e in entries.flatten() {
    let old = e.metadata().ok().and_then(|m| m.modified().ok()).and_then(|t| t.elapsed().ok()).is_some_and(|age| age > max_age);
    if old && e.path().extension().is_some_and(|x| x == "part") {
      let _ = fs::remove_file(e.path());
    }
  }
}

/// Nombre de archivo de audio seguro: sin carpetas ni `..`, sin caracteres
/// de control, que no empiece con punto, con una extension de audio y no mas
/// largo que 255 bytes. None si no se puede usar.
pub fn safe_name(name: &str) -> Option<String> {
  let bad = name.is_empty()
    || name.len() > 255
    || name.starts_with('.')
    || name.contains(['/', '\\'])
    || name.chars().any(char::is_control);
  if bad {
    return None;
  }
  let ext = Path::new(name).extension()?.to_str()?.to_ascii_lowercase();
  EXTENSIONS.contains(&ext.as_str()).then(|| name.to_string())
}

/// Carpeta relativa que manda el telefono, ya limpia (`""` si no trae
/// carpeta). None si es absoluta o tiene `..`, `.`, tramos vacios, barras
/// invertidas o un tramo de mas de 255 bytes.
fn safe_upload_dir(dir: &str) -> Option<String> {
  if dir.is_empty() {
    return Some(String::new());
  }
  if dir.contains('\\') {
    return None;
  }
  let mut out = Vec::new();
  for seg in dir.split('/') {
    if seg.is_empty() || seg == "." || seg == ".." || seg.len() > 255 {
      return None;
    }
    out.push(clean_segment(seg));
  }
  Some(out.join("/"))
}

/// `name` si esta libre en `dir`; si no, `nombre (hash8).ext`. None si los
/// dos estan ocupados.
fn free_name(dir: &Path, name: &str, hash: &str) -> Option<String> {
  if !dir.join(name).exists() {
    return Some(name.to_string());
  }
  let p = Path::new(name);
  let stem = p.file_stem()?.to_str()?;
  let ext = p.extension()?.to_str()?;
  let other = format!("{stem} ({}).{ext}", &hash[..hash.len().min(8)]);
  (!dir.join(&other).exists()).then_some(other)
}

/// Decodifica `%XX` de un parametro de la URL (UTF-8). None si esta mal.
pub fn percent_decode(s: &str) -> Option<String> {
  let bytes = s.as_bytes();
  let mut out = Vec::with_capacity(bytes.len());
  let mut i = 0;
  while i < bytes.len() {
    match bytes[i] {
      b'%' => {
        let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
        out.push(u8::from_str_radix(hex, 16).ok()?);
        i += 3;
      }
      b => {
        out.push(b);
        i += 1;
      }
    }
  }
  String::from_utf8(out).ok()
}

/// Valor de `key` en la parte `?a=1&b=2` de la URL, decodificado.
pub fn query_param(target: &str, key: &str) -> Option<String> {
  let query = target.split_once('?')?.1;
  query.split('&').find_map(|kv| {
    let (k, v) = kv.split_once('=')?;
    (k == key).then(|| percent_decode(v)).flatten()
  })
}

/// Lee un cuerpo JSON chico (`POST /upload/check`).
pub fn read_small(body: &mut impl Read, len: u64, max: u64) -> io::Result<Vec<u8>> {
  if len > max {
    return Err(io::Error::new(io::ErrorKind::InvalidData, "body too large"));
  }
  let mut out = vec![0u8; len as usize];
  body.read_exact(&mut out)?;
  Ok(out)
}

#[cfg(test)]
mod tests {
  use super::*;
  use ketai_core::sync::hash_bytes;

  fn tmp(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("ketai-upload-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).unwrap();
    p
  }

  #[test]
  fn names_are_plain_audio_files_only() {
    for ok in ["song.ogg", "Cancion de Ana.FLAC", "a b (1).mp3", "歌.opus"] {
      assert_eq!(safe_name(ok).as_deref(), Some(ok), "{ok}");
    }
    for bad in ["", ".hidden.ogg", "../x.ogg", "a/b.ogg", "a\\b.ogg", "x.txt", "noext", "x.ogg\n", &format!("{}.ogg", "a".repeat(260))] {
      assert_eq!(safe_name(bad), None, "{bad:?}");
    }
  }

  #[test]
  fn a_song_arrives_in_parts_and_is_kept_only_when_its_hash_matches() {
    let d = tmp("parts");
    let audio = b"0123456789";
    let hash = hash_bytes(audio);
    let up = Upload::new(d.clone(), HashSet::new());
    let mut seen = 0;
    assert_eq!(up.receive(&hash, "song.ogg", 10, 0, 4, &mut &audio[..4], |n| seen += n).unwrap(), Outcome::Partial(4));
    assert_eq!(up.offset(&hash), 4);
    assert!(!d.join("song.ogg").exists(), "no half files in the folder");
    // Retomar desde otro byte que el que hay: se avisa donde quedo.
    assert!(matches!(up.receive(&hash, "song.ogg", 10, 2, 2, &mut &audio[2..4], |_| {}), Err(UploadError::Offset(4))));
    assert_eq!(up.receive(&hash, "song.ogg", 10, 4, 6, &mut &audio[4..], |n| seen += n).unwrap(), Outcome::Done("song.ogg".into()));
    assert_eq!(seen, 10);
    assert_eq!(fs::read(d.join("song.ogg")).unwrap(), audio);
    assert!(!d.join(".uploads").join(format!("{hash}.part")).exists());
    // Ya la tiene: no se recibe de nuevo.
    assert!(up.has(&hash));
    assert!(matches!(up.receive(&hash, "song.ogg", 10, 0, 10, &mut &audio[..], |_| {}), Err(UploadError::Have)));
    let _ = fs::remove_dir_all(d);
  }

  #[test]
  fn a_wrong_hash_is_discarded_and_nothing_is_overwritten() {
    let d = tmp("hash");
    let up = Upload::new(d.clone(), HashSet::new());
    let lie = hash_bytes(b"other");
    assert!(matches!(up.receive(&lie, "x.ogg", 5, 0, 5, &mut &b"AUDIO"[..], |_| {}), Err(UploadError::Mismatch)));
    assert!(!d.join("x.ogg").exists());
    assert_eq!(up.offset(&lie), 0, "the bad part is deleted");
    // Un archivo con el mismo nombre que ya estaba queda intacto.
    fs::write(d.join("x.ogg"), b"MINE").unwrap();
    let hash = hash_bytes(b"AUDIO");
    assert_eq!(up.receive(&hash, "x.ogg", 5, 0, 5, &mut &b"AUDIO"[..], |_| {}).unwrap(), Outcome::Done(format!("x ({}).ogg", &hash[..8])));
    assert_eq!(fs::read(d.join("x.ogg")).unwrap(), b"MINE");
    let _ = fs::remove_dir_all(d);
  }

  #[test]
  fn sizes_names_and_known_songs_are_checked_before_writing() {
    let d = tmp("checks");
    let have = hash_bytes(b"HAVE");
    let up = Upload::new(d.clone(), HashSet::from([have.clone()]));
    let h = hash_bytes(b"AUDIO");
    assert!(matches!(up.receive(&h, "x.ogg", MAX_SIZE + 1, 0, 1, &mut &b"A"[..], |_| {}), Err(UploadError::TooBig)));
    assert!(matches!(up.receive(&h, "x.ogg", 5, 0, 6, &mut &b"AUDIOX"[..], |_| {}), Err(UploadError::TooBig)));
    assert!(matches!(up.receive(&h, "../x.ogg", 5, 0, 5, &mut &b"AUDIO"[..], |_| {}), Err(UploadError::BadName)));
    assert!(matches!(up.receive(&have, "x.ogg", 4, 0, 4, &mut &b"HAVE"[..], |_| {}), Err(UploadError::Have)));
    assert_eq!(up.missing(&[have, h.clone(), h.clone()], &HashMap::new()).as_slice(), std::slice::from_ref(&h));
    // Un corte a mitad deja lo que llego para retomar.
    assert!(matches!(up.receive(&h, "x.ogg", 5, 0, 5, &mut &b"AU"[..], |_| {}), Err(UploadError::Io(_))));
    assert_eq!(up.offset(&h), 2);
    assert_eq!(fs::read_dir(&d).unwrap().filter_map(Result::ok).filter(|e| e.file_name() != ".uploads").count(), 0);
    let _ = fs::remove_dir_all(d);
  }

  #[test]
  fn without_hard_links_the_song_is_copied_and_nothing_is_overwritten() {
    let d = tmp("nolink");
    let part = d.join("a.part");
    fs::write(&part, b"AUDIO").unwrap();
    let no_links = |_: &Path, _: &Path| Err(io::Error::new(io::ErrorKind::Unsupported, "no hard links"));
    place(&part, &d.join("song.ogg"), no_links).unwrap();
    assert_eq!(fs::read(d.join("song.ogg")).unwrap(), b"AUDIO");
    // Si ya existe, ni el enlace ni la copia lo pisan.
    fs::write(d.join("mine.ogg"), b"MINE").unwrap();
    assert!(place(&part, &d.join("mine.ogg"), no_links).is_err());
    assert!(place(&part, &d.join("mine.ogg"), |a, b| fs::hard_link(a, b)).is_err());
    assert_eq!(fs::read(d.join("mine.ogg")).unwrap(), b"MINE");
    let _ = fs::remove_dir_all(d);
  }

  #[test]
  fn a_repackaged_copy_of_a_known_song_is_not_kept() {
    let d = tmp("repack");
    let ogg = |serial: u8| {
      let mut p = b"OggS\0\x02".to_vec();
      p.extend_from_slice(&[0; 8]);
      p.extend_from_slice(&[serial, 0, 0, 0, 0, 0, 0, 0, serial, 0, 0, 0, 1, 5]);
      p.extend_from_slice(b"AUDIO");
      p
    };
    let (mine, theirs) = (ogg(1), ogg(2));
    let have = d.join("have.ogg");
    fs::write(&have, &mine).unwrap();
    let up = Upload::new(d.clone(), HashSet::new()).with_audio(HashSet::from([audio_key(&have).unwrap()]));
    let h = hash_bytes(&theirs);
    let n = theirs.len() as u64;
    assert!(matches!(up.receive(&h, "copy.ogg", n, 0, n, &mut &theirs[..], |_| {}), Err(UploadError::Have)));
    assert!(!d.join("copy.ogg").exists());
    assert_eq!(up.offset(&h), 0, "the part is deleted");
    assert!(up.has(&h), "asking again says the PC has it");
    let _ = fs::remove_dir_all(d);
  }

  #[test]
  fn a_song_in_the_library_that_was_never_synced_is_recognized() {
    let d = tmp("library");
    let lib = d.join("lib");
    fs::create_dir_all(&lib).unwrap();
    fs::write(lib.join("Armageddon.ogg"), b"AESPA").unwrap();
    fs::write(lib.join("other.ogg"), b"OTHER").unwrap();
    let inbox = d.join("mobile");
    let up = Upload::new(inbox.clone(), HashSet::new()).with_library([lib.join("Armageddon.ogg"), lib.join("other.ogg")]);
    let (h, new) = (hash_bytes(b"AESPA"), hash_bytes(b"NEW!!"));
    let sizes = HashMap::from([(h.clone(), 5), (new.clone(), 5)]);
    assert_eq!(up.missing(&[h.clone(), new.clone()], &sizes), vec![new]);
    // Sin tamanos (una app vieja), igual se reconoce al subirla.
    let up = Upload::new(inbox.clone(), HashSet::new()).with_library([lib.join("Armageddon.ogg")]);
    assert_eq!(up.missing(std::slice::from_ref(&h), &HashMap::new()), vec![h.clone()]);
    assert!(matches!(up.receive(&h, "Armageddon.ogg", 5, 0, 5, &mut &b"AESPA"[..], |_| {}), Err(UploadError::Have)));
    assert!(!inbox.join("Armageddon.ogg").exists());
    let _ = fs::remove_dir_all(d);
  }

  #[test]
  fn a_song_with_a_folder_lands_in_the_sanitized_subfolder() {
    let d = tmp("dir");
    let up = Upload::new(d.clone(), HashSet::new());
    let hash = hash_bytes(b"AUDIO");
    // Cada tramo se limpia con la misma regla que las carpetas de la PC.
    let out = up.receive_in(Some("kpop/Ja:pa*nese/.hid"), &hash, "x.ogg", 5, 0, 5, &mut &b"AUDIO"[..], |_| {}).unwrap();
    assert_eq!(out, Outcome::Done("kpop/Ja_pa_nese/_hid/x.ogg".into()));
    assert_eq!(fs::read(d.join("kpop/Ja_pa_nese/_hid/x.ogg")).unwrap(), b"AUDIO");
    // `free_name` corre dentro de esa carpeta: el mismo nombre en otra carpeta no choca.
    let other = hash_bytes(b"OTHER");
    assert_eq!(up.receive_in(Some("kpop/Ja_pa_nese/_hid"), &other, "x.ogg", 5, 0, 5, &mut &b"OTHER"[..], |_| {}).unwrap(), Outcome::Done(format!("kpop/Ja_pa_nese/_hid/x ({}).ogg", &other[..8])));
    let third = hash_bytes(b"THIRD");
    assert_eq!(up.receive_in(Some("b"), &third, "x.ogg", 5, 0, 5, &mut &b"THIRD"[..], |_| {}).unwrap(), Outcome::Done("b/x.ogg".into()));
    let _ = fs::remove_dir_all(d);
  }

  #[test]
  fn without_a_folder_the_song_lands_in_the_upload_root_as_before() {
    let d = tmp("nodir");
    let up = Upload::new(d.clone(), HashSet::new());
    let hash = hash_bytes(b"AUDIO");
    assert_eq!(up.receive(&hash, "x.ogg", 5, 0, 5, &mut &b"AUDIO"[..], |_| {}).unwrap(), Outcome::Done("x.ogg".into()));
    // Una carpeta vacia es lo mismo que ninguna.
    let h2 = hash_bytes(b"OTHER");
    assert_eq!(up.receive_in(Some(""), &h2, "y.ogg", 5, 0, 5, &mut &b"OTHER"[..], |_| {}).unwrap(), Outcome::Done("y.ogg".into()));
    assert!(d.join("x.ogg").exists() && d.join("y.ogg").exists());
    let _ = fs::remove_dir_all(d);
  }

  #[test]
  fn a_folder_that_climbs_or_is_absolute_is_rejected_and_nothing_is_written() {
    let d = tmp("baddir");
    let up = Upload::new(d.join("in"), HashSet::new());
    let hash = hash_bytes(b"AUDIO");
    for bad in ["..", "../x", "a/../../x", "/etc", "a/./b", "a//b", "a\\..\\b", "..\\x", "C:\\x"] {
      assert!(matches!(up.receive_in(Some(bad), &hash, "x.ogg", 5, 0, 5, &mut &b"AUDIO"[..], |_| {}), Err(UploadError::BadDir)), "{bad}");
    }
    assert!(!d.join("x").exists() && !d.join("etc").exists());
    assert_eq!(up.offset(&hash), 0);
    let _ = fs::remove_dir_all(d);
  }

  #[test]
  fn stale_parts_are_dropped() {
    let d = tmp("stale");
    let parts = d.join(PARTS);
    fs::create_dir_all(&parts).unwrap();
    fs::write(parts.join("ab.part"), b"x").unwrap();
    fs::write(parts.join("keep.txt"), b"x").unwrap();
    drop_stale_parts(&parts, std::time::Duration::from_secs(3600));
    assert!(parts.join("ab.part").exists(), "fresh parts stay");
    std::thread::sleep(std::time::Duration::from_millis(20));
    drop_stale_parts(&parts, std::time::Duration::from_millis(1));
    assert!(!parts.join("ab.part").exists());
    assert!(parts.join("keep.txt").exists());
    let _ = fs::remove_dir_all(d);
  }

  #[test]
  fn url_params_are_decoded() {
    assert_eq!(query_param("/upload/ab?name=Canci%C3%B3n%20A.ogg&size=10", "name").as_deref(), Some("Canción A.ogg"));
    assert_eq!(query_param("/upload/ab?name=x&size=10", "size").as_deref(), Some("10"));
    assert_eq!(query_param("/upload/ab?name=%zz", "name"), None);
    assert_eq!(query_param("/upload/ab", "name"), None);
  }
}
