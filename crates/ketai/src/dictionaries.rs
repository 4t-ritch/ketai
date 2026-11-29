//! Diccionarios para romanizar japones (UniDic) y los metodos `dict.*`.
//!
//! Ninguno viene en el binario: se descargan con ketai (solo cuando el
//! usuario lo pide) o el usuario deja el zip oficial en la carpeta del
//! diccionario. Cada version vive en `~/ketai/dictionaries/ja/<id>/`:
//!
//! - `<id>.zip.part`: descarga en curso o pausada (se verifica el SHA-256
//!   mientras llega y solo se renombra a `<id>.zip` si coincide). Si queda
//!   de otra ejecucion del daemon se muestra `paused` y se reanuda con
//!   `Range` desde su tamano.
//! - `<id>.zip` (o el nombre oficial del zip): zip completo, se verifica
//!   igual antes de compilar.
//! - `system.dic` + `meta.json`: diccionario compilado. Despues de compilar
//!   se borra el zip. `meta.json` guarda la version de vibrato: si cambia,
//!   el diccionario queda roto y hay que volver a instalarlo.
//! - `broken`: marca que deja el thread de letras si `system.dic` no carga.
//!
//! Nunca conviven un diccionario instalado y un `.part` del mismo id: volver
//! a instalar uno instalado (o roto) primero lo borra. Antes de borrar se
//! espera a que el thread de letras lo suelte de memoria (estado
//! `unloading`); mientras tanto no se carga de nuevo.
//!
//! Descargar y compilar tarda: lo hace un thread propio, nunca el loop
//! central ni el de letras. `dict.list` se responde al instante desde el
//! estado compartido. Cada cambio de estado (y el progreso, como mucho cada
//! 250 ms) llega al loop central para el evento `dict.changed`.

use std::{
  collections::HashMap,
  fs::{self, File, OpenOptions},
  io::{self, BufReader, Read, Write},
  path::{Path, PathBuf},
  sync::{
    Arc, Mutex,
    Condvar,
    atomic::{AtomicU8, Ordering},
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
/// Pausar o reanudar algo que no se esta descargando.
const NOT_DOWNLOADING: i64 = 1012;
/// `dict.install_local` sin un zip en la carpeta del diccionario.
const NO_LOCAL_ZIP: i64 = 1013;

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
  Some(dict_dir(&base, &active_id(&base)?))
}

/// Version del diccionario japones en uso (ver `installed_japanese`).
pub fn active_id(base: &Path) -> Option<String> {
  let installed: Vec<&str> =
    CATALOG.iter().map(|s| s.id).filter(|id| !draining(id) && disk_status(&dict_dir(base, id)).0 == "installed").collect();
  let pick = preferred_from_config()
    .filter(|p| installed.contains(&p.as_str()))
    .or_else(|| installed.iter().find(|id| **id == PREFERRED).map(|s| s.to_string()))
    .or_else(|| installed.first().map(|s| s.to_string()))?;
  Some(pick)
}

/// Uso en memoria de cada diccionario: cuantos analizadores cargados hay y
/// si se esta por borrar (entonces no se carga de nuevo).
struct Usage {
  in_use: [usize; CATALOG.len()],
  draining: [bool; CATALOG.len()],
}

static USAGE: Mutex<Usage> = Mutex::new(Usage { in_use: [0; CATALOG.len()], draining: [false; CATALOG.len()] });
static RELEASED: Condvar = Condvar::new();

fn usage() -> std::sync::MutexGuard<'static, Usage> {
  USAGE.lock().unwrap_or_else(|e| e.into_inner())
}

fn draining(id: &str) -> bool {
  usage().draining[index(id)]
}

/// Un diccionario cargado en memoria. Se suelta al soltar este valor (despues
/// de soltar el analizador y devolver la memoria).
pub struct InUse(usize);

impl InUse {
  /// Alguien espera para borrar este diccionario: hay que soltarlo ya.
  pub fn wanted_gone(&self) -> bool {
    usage().draining[self.0]
  }
}

/// Se esta compilando un diccionario: mientras tanto no se carga ninguno
/// (compilar y cargar a la vez sumaria cientos de MB).
static BUILDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn building() -> bool {
  BUILDING.load(std::sync::atomic::Ordering::SeqCst)
}

/// Marca la compilacion en curso mientras vive.
struct Building;

impl Building {
  fn start() -> Self {
    BUILDING.store(true, std::sync::atomic::Ordering::SeqCst);
    Building
  }
}

impl Drop for Building {
  fn drop(&mut self) {
    BUILDING.store(false, std::sync::atomic::Ordering::SeqCst);
  }
}

impl Drop for InUse {
  fn drop(&mut self) {
    let mut u = usage();
    u.in_use[self.0] = u.in_use[self.0].saturating_sub(1);
    RELEASED.notify_all();
  }
}

/// Marca `id` en uso si no se esta por borrar.
fn acquire(id: &str) -> Option<InUse> {
  let i = index(id);
  let mut u = usage();
  if u.draining[i] {
    return None;
  }
  u.in_use[i] += 1;
  Some(InUse(i))
}

/// Diccionario japones a usar (ver `installed_japanese`) ya marcado en uso:
/// mientras viva el `InUse` nadie lo borra.
pub fn acquire_japanese() -> Option<(PathBuf, InUse)> {
  let base = base_dir()?;
  let id = active_id(&base)?;
  let guard = acquire(&id)?;
  Some((dict_dir(&base, &id), guard))
}

/// Mientras vive, `id` no se puede cargar. Al soltarlo se puede de nuevo.
struct Drain(usize);

impl Drop for Drain {
  fn drop(&mut self) {
    usage().draining[self.0] = false;
  }
}

/// Marca `id` para borrar solo si nadie lo esta usando.
fn try_drain(id: &str) -> Option<Drain> {
  let i = index(id);
  let mut u = usage();
  if u.in_use[i] > 0 {
    return None;
  }
  u.draining[i] = true;
  Some(Drain(i))
}

/// Marca `id` para borrar y espera hasta que nadie lo use (solo desde el
/// thread de diccionarios).
fn drain(id: &str) -> Drain {
  let i = index(id);
  let mut u = usage();
  u.draining[i] = true;
  while u.in_use[i] > 0 {
    u = RELEASED.wait(u).unwrap_or_else(|e| e.into_inner());
  }
  Drain(i)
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

/// Control de una descarga: lo cambian `dict.pause` / `dict.cancel` /
/// `dict.resume` y el thread de descarga lo mira entre bloques.
const RUN: u8 = 0;
const PAUSE: u8 = 1;
const CANCEL: u8 = 2;

/// Reintentos automaticos tras perder la conexion (espera antes de cada uno).
const RETRY_BACKOFF_MS: [u64; 3] = [2_000, 5_000, 15_000];
/// Ninguna lectura bloquea mas que esto: asi una pausa o cancelacion se
/// atiende aunque el servidor se haya quedado callado.
const READ_TIMEOUT_MS: u64 = 5_000;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);

fn env_ms(name: &str) -> Option<u64> {
  test_env(name).and_then(|v| v.trim().parse().ok())
}

/// `KETAI_DICT_TEST_READ_TIMEOUT_MS` lo acorta en los tests.
fn read_timeout() -> Duration {
  Duration::from_millis(env_ms("KETAI_DICT_TEST_READ_TIMEOUT_MS").unwrap_or(READ_TIMEOUT_MS))
}

/// `KETAI_DICT_TEST_BACKOFF_MS` lo acorta en los tests.
fn backoff(attempt: usize) -> Duration {
  Duration::from_millis(env_ms("KETAI_DICT_TEST_BACKOFF_MS").unwrap_or(RETRY_BACKOFF_MS[attempt.min(RETRY_BACKOFF_MS.len() - 1)]))
}

fn index(id: &str) -> usize {
  CATALOG.iter().position(|s| s.id == id).unwrap_or(0)
}

fn part_path(dir: &Path, id: &str) -> PathBuf {
  dir.join(format!("{id}.zip.part"))
}

/// Lo que esta pasando ahora con un diccionario (en memoria).
#[derive(Clone, Default)]
struct Live {
  /// `preparing`, `downloading`, `resuming`, `cancelling`, `downloaded` o
  /// `building`. None: el estado sale del disco.
  activity: Option<&'static str>,
  done: u64,
  total: u64,
  bytes_per_sec: u64,
  /// Ultimo error (se borra al volver a instalar).
  error: Option<String>,
}

#[derive(Default)]
struct Shared {
  live: HashMap<&'static str, Live>,
}

/// Actividades durante las que se puede pausar o cancelar.
fn stoppable(activity: &str) -> bool {
  matches!(activity, "preparing" | "downloading" | "resuming")
}

fn list_json(base: Option<&Path>, shared: &Shared) -> Value {
  let active = base.and_then(active_id);
  let dicts: Vec<Value> = CATALOG
    .iter()
    .map(|s| {
      let dir = base.map(|b| dict_dir(b, s.id));
      let (disk, disk_err) = dir.as_deref().map(disk_status).unwrap_or(("missing", None));
      let part = dir.as_deref().and_then(|d| fs::metadata(part_path(d, s.id)).ok()).map(|m| m.len());
      let live = shared.live.get(s.id).cloned().unwrap_or_default();
      let progress = |done: u64, total: u64, bps: u64| json!({"done": done, "total": total, "bytes_per_sec": bps});
      let (status, progress) = match live.activity {
        Some(a @ ("downloading" | "resuming" | "cancelling")) => (a, progress(live.done, live.total, live.bytes_per_sec)),
        Some(a) => (a, Value::Null),
        // Descarga a medias (pausada, sin red o de otra ejecucion del
        // daemon): se puede reanudar o cancelar. Gana siempre sobre lo
        // instalado.
        None if part.is_some() => ("paused", progress(part.unwrap_or(0), s.download_bytes.max(live.total), 0)),
        None if disk != "missing" => (disk, Value::Null),
        None if live.error.is_some() => ("failed", Value::Null),
        None => ("missing", Value::Null),
      };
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
        "path": dir.as_ref().map(|d| d.display().to_string()),
        "active": active.as_deref() == Some(s.id),
        "local_zip": dir.as_deref().and_then(|d| local_zip(d, s)).is_some(),
      })
    })
    .collect();
  json!({"dir": base.map(|b| b.display().to_string()), "active": active, "dictionaries": dicts})
}

/// Aviso del thread de diccionarios al loop central.
pub struct DictEvent {
  /// Estado completo para `dict.changed`.
  pub list: Value,
  /// Un diccionario quedo instalado: hay que reintentar la romanizacion.
  pub installed: bool,
}

type Controls = Arc<[AtomicU8; CATALOG.len()]>;

/// Trabajo para el thread de diccionarios.
#[derive(Clone, Copy)]
enum Job {
  /// Descargar de la URL oficial.
  Download(&'static str),
  /// Instalar desde el zip puesto a mano en la carpeta.
  Local(&'static str),
  /// Borrar cuando se deje de usar.
  Remove(&'static str),
}

impl Job {
  fn id(self) -> &'static str {
    match self {
      Job::Download(id) | Job::Local(id) | Job::Remove(id) => id,
    }
  }
}

pub struct DictService {
  jobs: Sender<Job>,
  shared: Arc<Mutex<Shared>>,
  controls: Controls,
  events: Vec<DictEvent>,
  /// Usos simulados por los tests (`dict.debug_acquire`).
  held: Vec<InUse>,
}

impl DictService {
  pub fn new(tx: Sender<Message>) -> Self {
    let (jobs, rx) = mpsc::channel::<Job>();
    let shared = Arc::new(Mutex::new(Shared::default()));
    let controls: Controls = Arc::new(std::array::from_fn(|_| AtomicU8::new(RUN)));
    let (own, out, ctls, again) = (shared.clone(), tx, controls.clone(), jobs.clone());
    // Un solo thread: las instalaciones pedidas mientras otra corre esperan
    // en la cola (estado `preparing`).
    thread::Builder::new()
      .name("ketai-dict".into())
      .spawn(move || {
        for job in rx {
          let Some(s) = spec(job.id()) else { continue };
          let ctl = &ctls[index(s.id)];
          let run = || match job {
            Job::Remove(_) => {
              remove(s, &own);
              false
            }
            Job::Download(_) => install(s, false, ctl, &own, &out, &again),
            Job::Local(_) => install(s, true, ctl, &own, &out, &again),
          };
          let ok = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)).unwrap_or_else(|_| {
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
    Self { jobs, shared, controls, events: Vec::new(), held: Vec::new() }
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
    let ctl = &self.controls[index(s.id)];
    let activity = lock(&self.shared).live.get(s.id).and_then(|l| l.activity);
    let part = base.as_deref().map(|b| part_path(&dict_dir(b, s.id), s.id)).filter(|p| p.is_file());
    let busy = |msg: &str| Err(ErrorReply::new(Some(req.id), DICTIONARY_BUSY, msg.to_string()));
    let idle = |msg: &str| Err(ErrorReply::new(Some(req.id), NOT_DOWNLOADING, msg.to_string()));
    match req.method.as_str() {
      // Solo para los tests (build de desarrollo y KETAI_DICT_TEST_HOOKS):
      // simulan que el thread de letras tiene el diccionario cargado.
      "dict.debug_acquire" | "dict.debug_release" if test_env("KETAI_DICT_TEST_HOOKS").is_some() => {
        if req.method == "dict.debug_acquire" {
          self.held.extend(acquire(s.id));
        } else if let Some(i) = self.held.iter().position(|g| g.0 == index(s.id)) {
          self.held.remove(i);
        }
        Ok(json!({}))
      }
      "dict.install" | "dict.install_local" | "dict.resume" => {
        let resume = req.method == "dict.resume";
        let local = req.method == "dict.install_local";
        match activity {
          // Pausa pedida pero aun no aplicada: se deshace.
          Some(a) if resume && stoppable(a) => {
            ctl.store(RUN, Ordering::SeqCst);
            return Ok(json!({}));
          }
          Some(_) => return busy("dictionary is already being installed"),
          None if resume && part.is_none() => return idle("there is no paused download"),
          None => {}
        }
        if local && base.as_deref().and_then(|b| local_zip(&dict_dir(b, s.id), s)).is_none() {
          return Err(ErrorReply::new(Some(req.id), NO_LOCAL_ZIP, "no_local_zip: there is no zip in the dictionary folder"));
        }
        ctl.store(RUN, Ordering::SeqCst);
        set(&self.shared, s.id, |l| *l = Live { activity: Some("preparing"), total: s.download_bytes, ..Live::default() });
        let _ = self.jobs.send(if local { Job::Local(s.id) } else { Job::Download(s.id) });
        self.note_change(false);
        Ok(json!({}))
      }
      "dict.pause" => match activity {
        Some(a) if stoppable(a) => {
          ctl.store(PAUSE, Ordering::SeqCst);
          Ok(json!({}))
        }
        Some(_) => busy("only a download can be paused"),
        None if part.is_some() => Ok(json!({})),
        None => idle("dictionary is not downloading"),
      },
      "dict.cancel" => match activity {
        Some(a) if stoppable(a) => {
          ctl.store(CANCEL, Ordering::SeqCst);
          set(&self.shared, s.id, |l| l.activity = Some("cancelling"));
          self.note_change(false);
          Ok(json!({}))
        }
        Some("cancelling") => Ok(json!({})),
        Some(_) => busy("a dictionary cannot be cancelled while it is being built"),
        // Nada en curso: borra la descarga pausada (si hay) y el error.
        None => {
          if let Some(p) = part
            && let Err(e) = fs::remove_file(&p)
            && e.kind() != io::ErrorKind::NotFound
          {
            return Err(ErrorReply::new(Some(req.id), codes::INTERNAL_ERROR, format!("could not remove {}: {e}", p.display())));
          }
          set(&self.shared, s.id, |l| *l = Live::default());
          self.note_change(false);
          Ok(json!({}))
        }
      },
      "dict.remove" => {
        if activity.is_some() {
          return busy("dictionary is being installed");
        }
        // En uso por el thread de letras: se borra en el thread de
        // diccionarios cuando lo suelte (estado `unloading`).
        let Some(_drain) = try_drain(s.id) else {
          set(&self.shared, s.id, |l| *l = Live { activity: Some("unloading"), ..Live::default() });
          let _ = self.jobs.send(Job::Remove(s.id));
          self.note_change(false);
          return Ok(json!({}));
        };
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

/// Cambia la actividad y avisa, salvo que ya se este cancelando (ese estado
/// lo puso `dict.cancel` y se mantiene hasta que el thread termina).
fn activity(shared: &Mutex<Shared>, ctl: &AtomicU8, out: &Sender<Message>, id: &'static str, a: &'static str) {
  if ctl.load(Ordering::SeqCst) == CANCEL {
    return;
  }
  set(shared, id, |l| l.activity = Some(a));
  notify(shared, out);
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

/// Por que se corto una descarga.
enum Stop {
  Paused,
  Cancelled,
  /// Error con su codigo. `network` deja el `.part` para reanudar.
  Failed(&'static str),
}

fn stop_requested(ctl: &AtomicU8) -> Option<Stop> {
  match ctl.load(Ordering::SeqCst) {
    PAUSE => Some(Stop::Paused),
    CANCEL => Some(Stop::Cancelled),
    _ => None,
  }
}

/// Descarga (o toma el zip local), verifica, compila y limpia. true si quedo
/// instalado. Los errores quedan en el estado compartido.
fn install(s: &'static Spec, local: bool, ctl: &AtomicU8, shared: &Mutex<Shared>, out: &Sender<Message>, again: &Sender<Job>) -> bool {
  let fail = |code: &str| {
    set(shared, s.id, |l| *l = Live { error: Some(code.to_string()), ..Live::default() });
    false
  };
  let Some(base) = base_dir() else { return fail("not_writable") };
  let dir = dict_dir(&base, s.id);
  let part = part_path(&dir, s.id);
  // Pausada o cancelada mientras esperaba en la cola.
  match stop_requested(ctl) {
    Some(Stop::Cancelled) => {
      let _ = fs::remove_file(&part);
      set(shared, s.id, |l| *l = Live::default());
      return false;
    }
    Some(_) => {
      set(shared, s.id, |l| *l = Live::default());
      return false;
    }
    None => {}
  }
  if let Err(e) = fs::create_dir_all(&dir) {
    return fail(io_code(&e));
  }
  // Instalado (o roto): se borra antes de volver a instalar, esperando a que
  // se suelte de memoria. Asi nunca hay dos copias en disco.
  if disk_status(&dir).0 != "missing" {
    activity(shared, ctl, out, s.id, "unloading");
    let _drain = drain(s.id);
    for f in [SYSTEM_DIC, "meta.json", "broken"] {
      if let Err(e) = fs::remove_file(dir.join(f))
        && e.kind() != io::ErrorKind::NotFound
      {
        return fail(io_code(&e));
      }
    }
    activity(shared, ctl, out, s.id, "preparing");
  }
  let want = expected_sha(s);
  let zip = match local.then(|| local_zip(&dir, s)) {
    Some(None) => return fail("no_local_zip"),
    // Zip puesto a mano: se verifica igual.
    Some(Some(zip)) => match sha256_file(&zip) {
      Ok(h) if h == want => zip,
      Ok(_) => {
        let _ = fs::remove_file(&zip);
        return fail("hash_mismatch");
      }
      Err(e) => return fail(io_code(&e)),
    },
    None => match download(s, &dir, &want, ctl, shared, out) {
      Ok(zip) => zip,
      Err(Stop::Cancelled) => {
        let _ = fs::remove_file(&part);
        set(shared, s.id, |l| *l = Live::default());
        return false;
      }
      Err(Stop::Paused) => {
        let mut g = lock(shared);
        // `dict.resume` llego justo mientras se detenia: vuelve a la cola.
        if ctl.load(Ordering::SeqCst) == RUN && again.send(Job::Download(s.id)).is_ok() {
          *g.live.entry(s.id).or_default() = Live { activity: Some("preparing"), total: s.download_bytes, ..Live::default() };
        } else {
          *g.live.entry(s.id).or_default() = Live::default();
        }
        return false;
      }
      // Sin red tras los reintentos: el `.part` queda y se ve `paused`.
      Err(Stop::Failed("network")) => return fail("network"),
      Err(Stop::Failed(code)) => {
        let _ = fs::remove_file(&part);
        return fail(code);
      }
    },
  };
  set(shared, s.id, |l| *l = Live { activity: Some("downloaded"), ..Live::default() });
  notify(shared, out);
  set(shared, s.id, |l| l.activity = Some("building"));
  notify(shared, out);
  let _ = fs::remove_file(dir.join("broken"));
  let _ = fs::remove_file(dir.join("meta.json"));
  let building = Building::start();
  let built = ketai_romanize::japanese::build_from_zip(&zip, &dir);
  drop(building);
  if let Err(e) = built {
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

/// `dict.remove` de un diccionario en uso: espera a que se suelte y lo borra.
fn remove(s: &'static Spec, shared: &Mutex<Shared>) {
  let _drain = drain(s.id);
  let error = base_dir()
    .map(|b| dict_dir(&b, s.id))
    .and_then(|dir| fs::remove_dir_all(&dir).err().filter(|e| e.kind() != io::ErrorKind::NotFound))
    .map(|e| io_code(&e).to_string());
  set(shared, s.id, |l| *l = Live { error, ..Live::default() });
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
/// solo si coincide se renombra a `<id>.zip`. Si se corta la conexion
/// reintenta con `Range` desde lo que ya hay, con esperas crecientes.
fn download(s: &'static Spec, dir: &Path, want: &str, ctl: &AtomicU8, shared: &Mutex<Shared>, out: &Sender<Message>) -> Result<PathBuf, Stop> {
  let part = part_path(dir, s.id);
  let mut retries = 0usize;
  loop {
    if let Some(stop) = stop_requested(ctl) {
      return Err(stop);
    }
    let have = fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
    activity(shared, ctl, out, s.id, if have > 0 || retries > 0 { "resuming" } else { "downloading" });
    match attempt(s, &part, want, ctl, shared, out) {
      Ok(()) => break,
      Err(Attempt::Stop(stop)) => return Err(stop),
      Err(Attempt::Network { progressed }) => {
        // Si llegaron bytes la conexion servia: se vuelve a contar desde cero.
        if progressed {
          retries = 0;
        }
        if retries >= RETRY_BACKOFF_MS.len() {
          return Err(Stop::Failed("network"));
        }
        activity(shared, ctl, out, s.id, "resuming");
        let until = Instant::now() + backoff(retries);
        retries += 1;
        while Instant::now() < until {
          if let Some(stop) = stop_requested(ctl) {
            return Err(stop);
          }
          thread::sleep(Duration::from_millis(50));
        }
      }
    }
  }
  let zip = dir.join(format!("{}.zip", s.id));
  fs::rename(&part, &zip).map_err(|e| Stop::Failed(io_code(&e)))?;
  Ok(zip)
}

/// Resultado de un intento de descarga.
enum Attempt {
  Stop(Stop),
  /// Conexion fallida o cortada: se puede reintentar.
  Network { progressed: bool },
}

impl From<&'static str> for Attempt {
  fn from(code: &'static str) -> Self {
    Attempt::Stop(Stop::Failed(code))
  }
}

/// Abre la fuente desde el byte `from`: (cuerpo, si continua desde `from`,
/// tamano total).
fn open_source(s: &Spec, from: u64) -> Result<(Box<dyn Read>, bool, u64), Attempt> {
  let url = format!("{}/{}", base_url(), s.path);
  if let Some(path) = url.strip_prefix("file://") {
    let mut f = File::open(path).map_err(|_| Attempt::from("network"))?;
    let len = f.metadata().map(|m| m.len()).unwrap_or(s.download_bytes);
    io::Seek::seek(&mut f, io::SeekFrom::Start(from.min(len))).map_err(|_| Attempt::from("network"))?;
    return Ok((Box::new(f), true, len));
  }
  let agent = ureq::AgentBuilder::new().timeout_connect(CONNECT_TIMEOUT).timeout_read(read_timeout()).build();
  let mut req = agent.get(&url);
  if from > 0 {
    req = req.set("Range", &format!("bytes={from}-"));
  }
  let resp = match req.call() {
    Ok(r) => r,
    Err(ureq::Error::Status(416, _)) => return Ok((Box::new(io::empty()), false, 0)),
    Err(ureq::Error::Status(code, _)) => {
      eprintln!("ketaid: could not download {url}: HTTP {code}");
      return Err("network".into());
    }
    Err(e) => {
      eprintln!("ketaid: could not download {url}: {e}");
      return Err(Attempt::Network { progressed: false });
    }
  };
  let len: Option<u64> = resp.header("Content-Length").and_then(|v| v.parse().ok());
  if resp.status() == 206 {
    let total = resp.header("Content-Range").and_then(|v| v.rsplit('/').next()).and_then(|v| v.parse().ok()).or(len.map(|l| from + l));
    Ok((Box::new(resp.into_reader()), true, total.unwrap_or(s.download_bytes)))
  } else {
    Ok((Box::new(resp.into_reader()), false, len.unwrap_or(s.download_bytes)))
  }
}

/// Un intento: vuelve a calcular el hash de lo que ya hay en el `.part`,
/// pide el resto y lo agrega. Mira el control entre bloques.
fn attempt(s: &'static Spec, part: &Path, want: &str, ctl: &AtomicU8, shared: &Mutex<Shared>, out: &Sender<Message>) -> Result<(), Attempt> {
  let disk = |e: io::Error| Attempt::from(io_code(&e));
  let mut have = fs::metadata(part).map(|m| m.len()).unwrap_or(0);
  // El `.part` existe desde el primer intento: una pausa antes del primer
  // byte tambien queda como descarga pausada.
  OpenOptions::new().create(true).append(true).open(part).map_err(disk)?;
  let (mut body, continues, total) = open_source(s, have)?;
  let mut h = Sha256::new();
  let mut file = if continues && have > 0 {
    io::copy(&mut File::open(part).map_err(disk)?, &mut h).map_err(disk)?;
    OpenOptions::new().append(true).open(part).map_err(disk)?
  } else {
    // El servidor no acepto el rango (200 o 416): se empieza de cero.
    have = 0;
    File::create(part).map_err(disk)?
  };
  if total == 0 {
    return Err(Attempt::Network { progressed: false });
  }
  let mut buf = vec![0u8; 64 * 1024];
  let mut done = have;
  let (mut last, mut window) = (Instant::now(), 0u64);
  let publish = |done: u64, bps: Option<u64>| {
    set(shared, s.id, |l| {
      l.done = done;
      l.total = total;
      if let Some(bps) = bps {
        l.bytes_per_sec = bps;
      }
    });
    notify(shared, out);
  };
  publish(done, Some(0));
  let mut downloading = false;
  loop {
    if let Some(stop) = stop_requested(ctl) {
      return Err(Attempt::Stop(stop));
    }
    let n = match body.read(&mut buf) {
      Ok(0) => break,
      Ok(n) => n,
      Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
      // Corte o servidor callado mas que el tiempo de lectura.
      Err(_) => return Err(Attempt::Network { progressed: done > have }),
    };
    h.update(&buf[..n]);
    file.write_all(&buf[..n]).map_err(disk)?;
    done += n as u64;
    window += n as u64;
    if !downloading {
      downloading = true;
      activity(shared, ctl, out, s.id, "downloading");
    }
    let elapsed = last.elapsed();
    if elapsed >= Duration::from_millis(250) {
      publish(done, Some((window as f64 / elapsed.as_secs_f64()) as u64));
      last = Instant::now();
      window = 0;
    }
  }
  file.flush().map_err(disk)?;
  publish(done, None);
  // El servidor cerro antes de tiempo.
  if done < total {
    return Err(Attempt::Network { progressed: done > have });
  }
  if hex(&h.finalize()) != want {
    return Err("hash_mismatch".into());
  }
  Ok(())
}
