//! Diccionarios para romanizar japones (UniDic) y los metodos `dict.*`.
//!
//! Ninguno viene en el binario: se descargan con ketai (solo cuando el
//! usuario lo pide) o el usuario deja el zip oficial en la carpeta del
//! diccionario. Cada version vive en `~/ketai/dictionaries/ja/<id>/`:
//!
//! - `<id>.zip.part`: descarga en curso (se verifica el SHA-256 mientras
//!   llega y solo se renombra a `<id>.zip` si coincide).
//! - `<id>.zip` (o el nombre oficial del zip): zip completo, se verifica
//!   igual antes de compilar.
//! - `system.dic` + `meta.json`: diccionario compilado. Despues de compilar
//!   se borra el zip. `meta.json` guarda la version de vibrato: si cambia,
//!   el diccionario queda roto y hay que volver a instalarlo.
//! - `broken`: marca que deja el thread de letras si `system.dic` no carga.
//!
//! Descargar y compilar tarda: lo hace un thread propio, nunca el loop
//! central ni el de letras. `dict.list` se responde al instante desde el
//! estado compartido. Cada cambio de estado (y el progreso, como mucho cada
//! 250 ms) llega al loop central para el evento `dict.changed`.

use std::{
  collections::HashMap,
  fs::{self, File},
  io::{self, BufReader, BufWriter, Read, Write},
  path::{Path, PathBuf},
  sync::{
    Arc, Mutex,
    mpsc::{self, Sender},
  },
  thread,
  time::{Duration, Instant},
};

use ketai_protocol::{ErrorReply, Request, codes};
use ketai_romanize::japanese::{SYSTEM_DIC, VIBRATO_VERSION};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::server::Message;

const UNKNOWN_DICTIONARY: i64 = 1010;
const DICTIONARY_BUSY: i64 = 1011;

const OFFICIAL_BASE: &str = "https://clrd.ninjal.ac.jp/unidic_archive";

/// Una version de UniDic que ketai sabe instalar.
pub struct Spec {
  pub id: &'static str,
  /// Ruta del zip debajo de la base de descarga.
  pub path: &'static str,
  pub download_bytes: u64,
  pub sha256: &'static str,
  /// Medidos al compilar y cargar con vibrato 0.5.3.
  pub disk_bytes: u64,
  pub ram_bytes: u64,
}

pub const CATALOG: [Spec; 2] = [
  Spec {
    id: "unidic-2.1.2",
    path: "cwj/2.1.2/unidic-mecab-2.1.2_src.zip",
    download_bytes: 140_517_811,
    sha256: "6cce98269214ce7de6159f61a25ffc5b436375c098cc86d6aa98c0605cbf90d4",
    disk_bytes: 199_000_000,
    ram_bytes: 220_000_000,
  },
  Spec {
    id: "unidic-3.1.1",
    path: "cwj/3.1.1/unidic-cwj-3.1.1.zip",
    download_bytes: 551_323_689,
    sha256: "6f547a3e715639a3e0178a22df94223a147d95aceb112a590f2d684c644ad310",
    disk_bytes: 717_000_000,
    ram_bytes: 730_000_000,
  },
];

/// Version preferida si hay mas de una instalada y la configuracion no dice
/// otra.
const PREFERRED: &str = "unidic-3.1.1";

fn spec(id: &str) -> Option<&'static Spec> {
  CATALOG.iter().find(|s| s.id == id)
}

/// Variable de entorno solo para tests. En una build de release (la que se
/// instala) se ignora: nadie puede cambiar de donde se descarga ni el hash
/// esperado desde el entorno del daemon.
fn test_env(name: &str) -> Option<String> {
  if cfg!(debug_assertions) { std::env::var(name).ok() } else { None }
}

/// Base de descarga. `KETAI_DICT_BASE_URL` la cambia (solo en builds de
/// desarrollo, para los tests: apunta a un `file://` local).
fn base_url() -> String {
  test_env("KETAI_DICT_BASE_URL").unwrap_or_else(|| OFFICIAL_BASE.to_string())
}

/// SHA-256 esperado. `KETAI_DICT_TEST_SHA256` (`id=hex,id=hex`) lo cambia
/// para que los tests usen zips chicos (solo en builds de desarrollo).
fn expected_sha(s: &Spec) -> String {
  test_env("KETAI_DICT_TEST_SHA256")
    .and_then(|v| v.split(',').find_map(|kv| kv.split_once('=').filter(|(k, _)| *k == s.id).map(|(_, h)| h.trim().to_lowercase())))
    .unwrap_or_else(|| s.sha256.to_string())
}

/// `~/ketai/dictionaries`.
pub fn base_dir() -> Option<PathBuf> {
  crate::playlists::home().map(|h| h.join("ketai").join("dictionaries"))
}

fn dict_dir(base: &Path, id: &str) -> PathBuf {
  base.join("ja").join(id)
}

/// Version elegida en `[lyrics] japanese_dictionary`, si es una conocida.
fn preferred_from_config() -> Option<String> {
  let path = crate::playlists::config_dir()?.join("ketai").join("config.toml");
  let table: toml::Table = fs::read_to_string(path).ok()?.parse().ok()?;
  let value = table.get("lyrics")?.get("japanese_dictionary")?.as_str()?;
  if spec(value).is_none() {
    eprintln!("ketaid: config.toml: unknown lyrics.japanese_dictionary {value:?}");
    return None;
  }
  Some(value.to_string())
}

/// Carpeta del diccionario japones a usar: la elegida en la configuracion si
/// esta instalada; si no, la preferida; si no, cualquiera instalada.
pub fn installed_japanese() -> Option<PathBuf> {
  let base = base_dir()?;
  let installed: Vec<&str> = CATALOG.iter().map(|s| s.id).filter(|id| disk_status(&dict_dir(&base, id)).0 == "installed").collect();
  let pick = preferred_from_config()
    .filter(|p| installed.contains(&p.as_str()))
    .or_else(|| installed.iter().find(|id| **id == PREFERRED).map(|s| s.to_string()))
    .or_else(|| installed.first().map(|s| s.to_string()))?;
  Some(dict_dir(&base, &pick))
}

/// El thread de letras no pudo cargar el diccionario: queda roto.
pub fn mark_broken(dir: &Path) {
  let _ = fs::write(dir.join("broken"), b"");
}

/// Estado segun lo que hay en disco: (estado, error).
fn disk_status(dir: &Path) -> (&'static str, Option<&'static str>) {
  let dic = dir.join(SYSTEM_DIC);
  if !dic.is_file() {
    return ("missing", None);
  }
  if dir.join("broken").exists() {
    return ("broken", Some("load_failed"));
  }
  let meta = fs::read(dir.join("meta.json")).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok());
  match meta.as_ref().and_then(|m| m.get("vibrato")).and_then(Value::as_str) {
    Some(v) if v == VIBRATO_VERSION => ("installed", None),
    Some(_) => ("broken", Some("outdated")),
    None => ("broken", Some("load_failed")),
  }
}

/// Zip completo que dejo el usuario (o una descarga terminada), si hay.
fn local_zip(dir: &Path, s: &Spec) -> Option<PathBuf> {
  let official = s.path.rsplit('/').next().unwrap_or_default();
  [format!("{}.zip", s.id), official.to_string()].into_iter().map(|n| dir.join(n)).find(|p| p.is_file())
}

/// Lo que esta pasando ahora con un diccionario (en memoria).
#[derive(Clone, Default)]
struct Live {
  /// `downloading` o `building`.
  activity: Option<&'static str>,
  done: u64,
  total: u64,
  /// Ultimo error (se borra al volver a instalar).
  error: Option<String>,
}

#[derive(Default)]
struct Shared {
  live: HashMap<&'static str, Live>,
}

fn list_json(base: Option<&Path>, shared: &Shared) -> Value {
  let dicts: Vec<Value> = CATALOG
    .iter()
    .map(|s| {
      let dir = base.map(|b| dict_dir(b, s.id));
      let (disk, disk_err) = dir.as_deref().map(disk_status).unwrap_or(("missing", None));
      let live = shared.live.get(s.id).cloned().unwrap_or_default();
      let status = live.activity.unwrap_or(disk);
      let progress = live.activity.map(|_| json!({"done": live.done, "total": live.total}));
      let error = live.error.clone().or(disk_err.map(str::to_string));
      json!({
        "id": s.id,
        "language": "ja",
        "download_bytes": s.download_bytes,
        "disk_bytes": s.disk_bytes,
        "ram_bytes": s.ram_bytes,
        "url": format!("{}/{}", base_url(), s.path),
        "status": status,
        "progress": progress,
        "error": error,
        "path": dir.map(|d| d.display().to_string()),
      })
    })
    .collect();
  json!({"dir": base.map(|b| b.display().to_string()), "dictionaries": dicts})
}

/// Aviso del thread de diccionarios al loop central.
pub struct DictEvent {
  /// Estado completo para `dict.changed`.
  pub list: Value,
  /// Un diccionario quedo instalado: hay que reintentar la romanizacion.
  pub installed: bool,
}

pub struct DictService {
  jobs: Sender<&'static str>,
  shared: Arc<Mutex<Shared>>,
  events: Vec<DictEvent>,
}

impl DictService {
  pub fn new(tx: Sender<Message>) -> Self {
    let (jobs, rx) = mpsc::channel::<&'static str>();
    let shared = Arc::new(Mutex::new(Shared::default()));
    let (own, out) = (shared.clone(), tx);
    thread::Builder::new()
      .name("ketai-dict".into())
      .spawn(move || {
        for id in rx {
          let Some(s) = spec(id) else { continue };
          let ok = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| install(s, &own, &out))).unwrap_or_else(|_| {
            set(&own, s.id, |l| *l = Live { error: Some("build_failed".into()), ..Live::default() });
            false
          });
          let list = list_json(base_dir().as_deref(), &lock(&own));
          if out.send(Message::Dict(DictEvent { list, installed: ok })).is_err() {
            return;
          }
        }
      })
      .expect("spawn dictionaries thread");
    Self { jobs, shared, events: Vec::new() }
  }

  pub fn handles(method: &str) -> bool {
    method.starts_with("dict.")
  }

  pub fn handle(&mut self, req: &Request) -> Result<Value, ErrorReply> {
    let base = base_dir();
    if req.method == "dict.list" {
      return Ok(list_json(base.as_deref(), &lock(&self.shared)));
    }
    let id = req.params.get("id").and_then(Value::as_str).unwrap_or_default();
    let Some(s) = spec(id) else {
      return Err(ErrorReply::new(Some(req.id), UNKNOWN_DICTIONARY, format!("unknown dictionary: {id}")));
    };
    let busy = lock(&self.shared).live.get(s.id).is_some_and(|l| l.activity.is_some());
    match req.method.as_str() {
      "dict.install" => {
        if busy {
          return Err(ErrorReply::new(Some(req.id), DICTIONARY_BUSY, "dictionary is already being installed"));
        }
        set(&self.shared, s.id, |l| *l = Live { activity: Some("downloading"), total: s.download_bytes, ..Live::default() });
        let _ = self.jobs.send(s.id);
        self.note_change(false);
        Ok(json!({}))
      }
      "dict.remove" => {
        if busy {
          return Err(ErrorReply::new(Some(req.id), DICTIONARY_BUSY, "dictionary is being installed"));
        }
        if let Some(dir) = base.as_deref().map(|b| dict_dir(b, s.id))
          && let Err(e) = fs::remove_dir_all(&dir)
          && e.kind() != io::ErrorKind::NotFound
        {
          return Err(ErrorReply::new(Some(req.id), codes::INTERNAL_ERROR, format!("could not remove {}: {e}", dir.display())));
        }
        set(&self.shared, s.id, |l| *l = Live::default());
        self.note_change(false);
        Ok(json!({}))
      }
      _ => Err(ErrorReply::new(Some(req.id), codes::METHOD_NOT_FOUND, "method not found")),
    }
  }

  fn note_change(&mut self, installed: bool) {
    self.events.push(DictEvent { list: list_json(base_dir().as_deref(), &lock(&self.shared)), installed });
  }

  pub fn note(&mut self, event: DictEvent) {
    self.events.push(event);
  }

  pub fn take_events(&mut self) -> Vec<DictEvent> {
    std::mem::take(&mut self.events)
  }
}

fn lock(shared: &Mutex<Shared>) -> std::sync::MutexGuard<'_, Shared> {
  shared.lock().unwrap_or_else(|e| e.into_inner())
}

fn set(shared: &Mutex<Shared>, id: &'static str, f: impl FnOnce(&mut Live)) {
  f(lock(shared).live.entry(id).or_default());
}

/// Codigo de error para un fallo de disco.
fn io_code(e: &io::Error) -> &'static str {
  if e.raw_os_error() == Some(libc::ENOSPC) {
    "no_space"
  } else if matches!(e.kind(), io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem) {
    "not_writable"
  } else {
    "io"
  }
}

/// Descarga (o toma el zip local), verifica, compila y limpia. true si quedo
/// instalado. Los errores quedan en el estado compartido.
fn install(s: &'static Spec, shared: &Mutex<Shared>, out: &Sender<Message>) -> bool {
  let fail = |code: &str| {
    set(shared, s.id, |l| *l = Live { error: Some(code.to_string()), ..Live::default() });
    false
  };
  let Some(base) = base_dir() else { return fail("not_writable") };
  let dir = dict_dir(&base, s.id);
  if let Err(e) = fs::create_dir_all(&dir) {
    return fail(io_code(&e));
  }
  let want = expected_sha(s);
  let zip = match local_zip(&dir, s) {
    // Zip puesto a mano (o descarga anterior): se verifica igual.
    Some(zip) => {
      set(shared, s.id, |l| *l = Live { activity: Some("building"), ..Live::default() });
      notify(shared, out);
      match sha256_file(&zip) {
        Ok(h) if h == want => zip,
        Ok(_) => {
          let _ = fs::remove_file(&zip);
          return fail("hash_mismatch");
        }
        Err(e) => return fail(io_code(&e)),
      }
    }
    None => match download(s, &dir, &want, shared, out) {
      Ok(zip) => zip,
      Err(code) => return fail(code),
    },
  };
  set(shared, s.id, |l| *l = Live { activity: Some("building"), ..Live::default() });
  notify(shared, out);
  let _ = fs::remove_file(dir.join("broken"));
  let _ = fs::remove_file(dir.join("meta.json"));
  if let Err(e) = ketai_romanize::japanese::build_from_zip(&zip, &dir) {
    eprintln!("ketaid: could not build dictionary {}: {e}", s.id);
    let code = if e.kind() == io::ErrorKind::InvalidData { "build_failed" } else { io_code(&e) };
    let code = if code == "io" { "build_failed" } else { code };
    return fail(code);
  }
  let meta = json!({"id": s.id, "vibrato": VIBRATO_VERSION, "zip_sha256": want});
  if let Err(e) = crate::session::write_atomic(&dir.join("meta.json"), meta.to_string().as_bytes()) {
    return fail(io_code(&e));
  }
  // Solo queda el diccionario compilado: el zip ocupa mucho.
  let _ = fs::remove_file(&zip);
  set(shared, s.id, |l| *l = Live::default());
  true
}

fn notify(shared: &Mutex<Shared>, out: &Sender<Message>) {
  let list = list_json(base_dir().as_deref(), &lock(shared));
  let _ = out.send(Message::Dict(DictEvent { list, installed: false }));
}

fn sha256_file(path: &Path) -> io::Result<String> {
  let mut r = BufReader::new(File::open(path)?);
  let mut h = Sha256::new();
  io::copy(&mut r, &mut h)?;
  Ok(hex(&h.finalize()))
}

fn hex(bytes: &[u8]) -> String {
  bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Descarga el zip a `<id>.zip.part` calculando el SHA-256 mientras llega;
/// solo si coincide se renombra a `<id>.zip`.
fn download(s: &Spec, dir: &Path, want: &str, shared: &Mutex<Shared>, out: &Sender<Message>) -> Result<PathBuf, &'static str> {
  let url = format!("{}/{}", base_url(), s.path);
  let (mut body, total): (Box<dyn Read>, u64) = match url.strip_prefix("file://") {
    Some(path) => {
      let f = File::open(path).map_err(|_| "network")?;
      let len = f.metadata().map(|m| m.len()).unwrap_or(s.download_bytes);
      (Box::new(f), len)
    }
    None => {
      let agent = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(20)).timeout_read(Duration::from_secs(60)).build();
      let resp = agent.get(&url).call().map_err(|e| {
        eprintln!("ketaid: could not download {url}: {e}");
        "network"
      })?;
      let len = resp.header("Content-Length").and_then(|v| v.parse().ok()).unwrap_or(s.download_bytes);
      (Box::new(resp.into_reader()), len)
    }
  };
  let part = dir.join(format!("{}.zip.part", s.id));
  let result = (|| {
    let mut w = BufWriter::new(File::create(&part).map_err(|e| io_code(&e))?);
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    let (mut done, mut last) = (0u64, Instant::now());
    loop {
      let n = match body.read(&mut buf) {
        Ok(0) => break,
        Ok(n) => n,
        Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
        Err(_) => return Err("network"),
      };
      h.update(&buf[..n]);
      w.write_all(&buf[..n]).map_err(|e| io_code(&e))?;
      done += n as u64;
      if last.elapsed() >= Duration::from_millis(250) {
        last = Instant::now();
        set(shared, s.id, |l| {
          l.done = done;
          l.total = total;
        });
        notify(shared, out);
      }
    }
    w.flush().map_err(|e| io_code(&e))?;
    if hex(&h.finalize()) != want {
      return Err("hash_mismatch");
    }
    Ok(())
  })();
  if let Err(code) = result {
    let _ = fs::remove_file(&part);
    return Err(code);
  }
  let zip = dir.join(format!("{}.zip", s.id));
  fs::rename(&part, &zip).map_err(|e| io_code(&e))?;
  Ok(zip)
}
