//! Metodos `sync.selection`, `sync.select`, `sync.plan`, `sync.pair`,
//! `sync.pairing` y `sync.unpair` (ventana de emparejamiento por HTTP, ver
//! `sync_http`). La ventana es del daemon, no del cliente que la abre: todos
//! la ven y la pueden cerrar, y reciben `sync.changed` (topic `sync`).
//!
//! El usuario elige en la PC que carpetas y playlists manda al telefono; la
//! eleccion se guarda en la base (`store`). `sync.plan` arma el manifiesto
//! (ver `ketai_core::sync`) con esas canciones y dice de donde sale cada
//! archivo en la PC: el audio y su TTML canonico. Hashear es lento, por eso
//! corre en su propio thread y los hashes quedan guardados.

use std::{
  collections::{HashMap, HashSet},
  net::{IpAddr, Ipv4Addr, SocketAddr},
  path::{Path, PathBuf},
  sync::{Arc, Mutex},
  time::Duration,
  sync::mpsc::{self, Sender},
  thread,
};

use ketai_core::sync::{Manifest, Priority, Source, hash_file};
use ketai_core::sync_meta::{Kind, Meta, MetaGroup, MetaPlaylist, Tomb};
use ketai_protocol::{ErrorReply, Request, codes};
use serde_json::{Map, Value, json};

use crate::{
  server::{ClientId, Message},
  store::Store,
  sync_http::{self, Pairing, Snapshot},
  sync_upload,
};

struct Job {
  client: ClientId,
  request_id: u64,
  method: String,
  params: Map<String, Value>,
}

/// Resultado de una operacion, para el loop central.
pub struct Done {
  pub client: ClientId,
  pub request_id: u64,
  pub result: Result<Value, ErrorReply>,
}

pub struct SyncService {
  jobs: Sender<Job>,
}

impl SyncService {
  pub fn new(tx: Sender<Message>, gate: crate::playlists::MetaGate, history: crate::history::HistoryGate) -> Self {
    let (jobs, rx) = mpsc::channel::<Job>();
    thread::Builder::new()
      .name("ketai-sync".into())
      .spawn(move || {
        let mut store = crate::store::open_default();
        // La ventana es del daemon: cualquier cliente la ve y la cierra, y
        // todos reciben `sync.changed`.
        let events = tx.clone();
        let received = tx.clone();
        let mut windows = Windows::new(Arc::new(move |status| {
          let _ = events.send(Message::SyncChanged(status));
        }))
        .on_received(Arc::new(move || {
          let _ = received.send(Message::SyncReceived);
        }));
        windows.gate = Some(gate);
        windows.history = Some(history);
        for job in rx {
          let result = run(&mut store, &job, lyrics_base().as_deref(), &mut windows);
          if tx.send(Message::Sync(Done { client: job.client, request_id: job.request_id, result })).is_err() {
            return;
          }
        }
      })
      .expect("spawn sync thread");
    Self { jobs }
  }

  pub fn handles(method: &str) -> bool {
    method.starts_with("sync.")
  }

  /// Encola la operacion; la respuesta llega como `Message::Sync`.
  pub fn submit(&self, client: ClientId, req: &Request) {
    let _ = self.jobs.send(Job { client, request_id: req.id, method: req.method.clone(), params: req.params.clone() });
  }
}

/// La ventana de emparejamiento abierta (una a la vez) y a quien avisar.
pub struct Windows {
  current: Arc<Mutex<Option<Window>>>,
  next_id: u64,
  events: Arc<dyn Fn(Value) + Send + Sync>,
  /// Llego una cancion del telefono (el daemon la indexa).
  received: Arc<dyn Fn() + Send + Sync>,
  /// Para unir playlists y grupos con los del telefono (`POST /meta`).
  gate: Option<crate::playlists::MetaGate>,
  /// Para unir el historial de reproducciones con el del telefono (`POST /plays`).
  history: Option<crate::history::HistoryGate>,
  /// Texto de config.toml (las pruebas no leen el del usuario).
  config: fn() -> Option<String>,
}

struct Window {
  id: u64,
  host: IpAddr,
  pairing: Pairing,
  /// El puerto recomendado estaba ocupado y se uso otro.
  fallback: bool,
}

impl Windows {
  pub fn new(events: Arc<dyn Fn(Value) + Send + Sync>) -> Self {
    Self { current: Arc::new(Mutex::new(None)), next_id: 0, events, received: Arc::new(|| {}), gate: None, history: None, config: config_text }
  }

  /// A quien avisar cuando llega completa una cancion del telefono.
  pub fn on_received(mut self, received: Arc<dyn Fn() + Send + Sync>) -> Self {
    self.received = received;
    self
  }

  fn lock(current: &Mutex<Option<Window>>) -> std::sync::MutexGuard<'_, Option<Window>> {
    current.lock().unwrap_or_else(|e| e.into_inner())
  }

  fn status(&self) -> Value {
    status_json(Self::lock(&self.current).as_ref())
  }
}

/// Estado de la ventana para `sync.pairing` y `sync.changed`.
fn status_json(window: Option<&Window>) -> Value {
  match window {
    Some(w) if w.pairing.is_open() => {
      let served = w.pairing.served();
      json!({
        "open": true,
        "id": w.id,
        "uri": format!("ketai-sync://{}?token={}", SocketAddr::new(w.host, w.pairing.port), w.pairing.token),
        "host": w.host.to_string(),
        "port": w.pairing.port,
        "port_fallback": w.fallback,
        "token": w.pairing.token,
        "expires_in_s": w.pairing.expires_in().as_secs(),
        "peer": served.peer.map(|p| p.to_string()),
        "served": {"files": served.files, "bytes": served.bytes},
        "received": {"files": served.received, "bytes": served.received_bytes},
      })
    }
    Some(w) => json!({"open": false, "id": w.id}),
    None => json!({"open": false}),
  }
}

/// Puerto recomendado: fijo, asi se permite una sola vez en el firewall.
pub const DEFAULT_PORT: u16 = 47800;

/// Que puerto abrir.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Port {
  /// Sin `[sync] port`: el recomendado y, si esta ocupado, uno libre.
  Default,
  /// `port = N`: ese, y si esta ocupado es un error.
  Fixed(u16),
  /// `port = 0`: uno libre al azar.
  Any,
}

/// `[sync] port` de config.toml.
fn configured_port(text: Option<&str>) -> Result<Port, String> {
  let bad = || "config.toml: sync.port must be a number between 1 and 65535 (or 0 for any free port)".to_string();
  let Some(text) = text else { return Ok(Port::Default) };
  let Ok(table) = text.parse::<toml::Table>() else { return Ok(Port::Default) };
  match table.get("sync").and_then(|s| s.get("port")) {
    None => Ok(Port::Default),
    Some(v) => match v.as_integer().and_then(|p| u16::try_from(p).ok()).ok_or_else(bad)? {
      0 => Ok(Port::Any),
      p => Ok(Port::Fixed(p)),
    },
  }
}

/// Toma el puerto. Uno fijo lo puede estar soltando la ventana anterior (en
/// unos 100 ms): se reintenta hasta 2 s antes de decir que esta ocupado.
fn bind_retrying(port: u16) -> std::io::Result<std::net::TcpListener> {
  let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), port);
  let tries = if port == 0 { 1 } else { 20 };
  let mut attempt = 0;
  loop {
    attempt += 1;
    match sync_http::bind(addr) {
      Err(e) if e.kind() == std::io::ErrorKind::AddrInUse && attempt < tries => std::thread::sleep(Duration::from_millis(100)),
      other => return other,
    }
  }
}

/// `[sync] playlist_priority` de config.toml (sin la clave: el telefono).
fn configured_priority(text: Option<&str>) -> Result<Priority, String> {
  let bad = || "config.toml: sync.playlist_priority must be \"phone\" or \"pc\"".to_string();
  let Some(Ok(table)) = text.map(str::parse::<toml::Table>) else { return Ok(Priority::Phone) };
  match table.get("sync").and_then(|s| s.get("playlist_priority")) {
    None => Ok(Priority::Phone),
    Some(v) => v.as_str().and_then(Priority::from_name).ok_or_else(bad),
  }
}

fn config_text() -> Option<String> {
  std::fs::read_to_string(crate::playlists::config_dir()?.join("ketai").join("config.toml")).ok()
}
/// Minutos que queda abierta la ventana si no se pide otra cosa, y el maximo.
const PAIR_MINUTES: u64 = 10;
const PAIR_MAX_MINUTES: u64 = 60;

/// Carpeta de las letras canonicas: la de config.toml o la default.
fn lyrics_base() -> Option<PathBuf> {
  crate::lyrics_dir::configured_from_config().or_else(crate::lyrics_dir::default_dir)
}

fn run(store: &mut Store, job: &Job, lyrics: Option<&Path>, windows: &mut Windows) -> Result<Value, ErrorReply> {
  let id = job.request_id;
  let invalid = |msg: &str| ErrorReply::new(Some(id), codes::INVALID_PARAMS, msg.to_string());
  let db = |e: rusqlite::Error| ErrorReply::new(Some(id), codes::INTERNAL_ERROR, format!("library database: {e}"));
  match job.method.as_str() {
    "sync.options" => {
      // Lo que se puede elegir: cada carpeta con canciones y cada playlist.
      let groups = store.groups("folder").expect("folder is a known group").map_err(db)?;
      let folders: Vec<Value> = groups.into_iter().filter_map(|(name, n)| Some(json!({"path": name?, "tracks": n}))).collect();
      let playlists: Vec<Value> = store.playlists().map_err(db)?.into_iter().map(|p| json!({"name": p.name, "tracks": p.count})).collect();
      Ok(json!({"folders": folders, "playlists": playlists}))
    }
    "sync.selection" => {
      let (folders, playlists) = store.sync_selection().map_err(db)?;
      Ok(json!({"folders": folders, "playlists": playlists}))
    }
    "sync.select" => {
      let list = |key: &str| -> Result<Vec<String>, ErrorReply> {
        match job.params.get(key) {
          None | Some(Value::Null) => Ok(Vec::new()),
          Some(Value::Array(items)) => items
            .iter()
            .map(|v| v.as_str().map(str::to_string))
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| invalid(&format!("{key} must be a list of strings"))),
          Some(_) => Err(invalid(&format!("{key} must be a list of strings"))),
        }
      };
      let (folders, playlists) = (list("folders")?, list("playlists")?);
      if folders.iter().any(|f| !Path::new(f).is_absolute()) {
        return Err(invalid("folders must be absolute paths"));
      }
      let known: HashSet<String> = store.playlists().map_err(db)?.into_iter().map(|p| p.name).collect();
      if let Some(unknown) = playlists.iter().find(|p| !known.contains(*p)) {
        return Err(invalid(&format!("unknown playlist: {unknown}")));
      }
      store.set_sync_selection(&folders, &playlists).map_err(db)?;
      Ok(json!({}))
    }
    "sync.plan" => plan(store, lyrics, crate::playlists::images_dir().as_deref()).map_err(|e| ErrorReply::new(Some(id), codes::INTERNAL_ERROR, e)),
    "sync.pair" => {
      let minutes = match job.params.get("minutes") {
        None | Some(Value::Null) => PAIR_MINUTES,
        Some(v) => v
          .as_u64()
          .filter(|m| (1..=PAIR_MAX_MINUTES).contains(m))
          .ok_or_else(|| invalid(&format!("minutes must be between 1 and {PAIR_MAX_MINUTES}")))?,
      };
      let internal = |e: String| ErrorReply::new(Some(id), codes::INTERNAL_ERROR, e);
      let planned = plan(store, lyrics, crate::playlists::images_dir().as_deref()).map_err(internal)?;
      if planned["manifest"]["tracks"].as_array().is_none_or(|t| t.is_empty())
        && planned["manifest"]["playlists"].as_array().is_none_or(|p| p.is_empty())
      {
        return Err(invalid("nothing selected: choose folders or playlists to sync first"));
      }
      let config = (windows.config)();
      let port = configured_port(config.as_deref()).map_err(internal)?;
      // El telefono une las playlists con la prioridad que se eligio en la PC.
      let priority = configured_priority(config.as_deref()).map_err(internal)?;
      let mut planned = planned;
      planned["manifest"]["playlist_priority"] = json!(priority);
      let host = sync_http::lan_ip().ok_or_else(|| internal("no local network address: connect this PC to Wi-Fi or Ethernet".into()))?;
      // Una sola ventana a la vez: abrir otra cierra la anterior (antes de
      // abrir, asi un puerto fijo queda libre).
      Windows::lock(&windows.current).take();
      windows.next_id += 1;
      let own = windows.next_id;
      let (current, events, received) = (Arc::downgrade(&windows.current), windows.events.clone(), windows.received.clone());
      let notify: sync_http::Notify = Arc::new(move |change| {
        if change == sync_http::Change::Received {
          received();
        }
        let Some(current) = current.upgrade() else { return };
        let status = {
          let w = Windows::lock(&current);
          match w.as_ref() {
            Some(w) if w.id == own => status_json(Some(w)),
            // Una ventana vieja que termina de cerrarse.
            _ if change == sync_http::Change::Closed => json!({"open": false, "id": own}),
            _ => return,
          }
        };
        events(status);
      });
      let upload = receiver(store, &planned);
      let mut snap = Snapshot::new(catalog(&planned));
      snap.upload = upload;
      // Cada vez que el telefono pide el manifiesto se rearma con la
      // biblioteca de ese momento (los hashes salen del cache: barato).
      let (lyrics_dir, images) = (lyrics.map(Path::to_path_buf), crate::playlists::images_dir());
      snap.refresh = Some(Box::new(move || {
        let store = crate::store::open_default();
        let mut fresh = plan(&store, lyrics_dir.as_deref(), images.as_deref()).ok()?;
        fresh["manifest"]["playlist_priority"] = json!(priority);
        Some(catalog(&fresh))
      }));
      snap.meta = windows.gate.clone();
      snap.plays = windows.history.clone();
      snap.images_in = crate::playlists::images_dir();
      let ttl = Duration::from_secs(minutes * 60);
      let wanted = match port {
        Port::Default => DEFAULT_PORT,
        Port::Fixed(p) => p,
        Port::Any => 0,
      };
      let mut fallback = false;
      let listener = match bind_retrying(wanted) {
        // El recomendado esta ocupado por otro programa: uno libre, avisando.
        Err(e) if e.kind() == std::io::ErrorKind::AddrInUse && port == Port::Default => {
          fallback = true;
          bind_retrying(0)
        }
        other => other,
      }
      .map_err(|e| match e.kind() {
        std::io::ErrorKind::AddrInUse => internal(format!("port {wanted} is in use: change [sync] port in config.toml")),
        _ => internal(format!("could not open the sync server: {e}")),
      })?;
      let opened = sync_http::start_on(listener, snap, ttl, notify).map_err(|e| internal(format!("could not open the sync server: {e}")))?;
      *Windows::lock(&windows.current) = Some(Window { id: own, host, pairing: opened, fallback });
      let status = windows.status();
      (windows.events)(status.clone());
      Ok(status)
    }
    "sync.pairing" => Ok(windows.status()),
    "sync.unpair" => {
      // Cualquier cliente puede cerrarla; el aviso llega cuando el servidor
      // termina de cerrar.
      let was_open = Windows::lock(&windows.current).take().is_some_and(|w| w.pairing.is_open());
      Ok(json!({"closed": was_open}))
    }
    _ => Err(ErrorReply::new(Some(id), codes::METHOD_NOT_FOUND, "method not found")),
  }
}

/// Donde quedan las canciones del telefono (`~/ketai/mobile`) y lo que la
/// PC ya tiene: lo elegido, todo lo que ya se calculo alguna vez y lo que
/// llego antes del telefono. None si no hay carpeta de recibidos.
fn receiver(store: &Store, planned: &Value) -> Option<sync_upload::Upload> {
  let dir = crate::library::own_folders().into_iter().nth(1)?;
  std::fs::create_dir_all(&dir).ok()?;
  let mut known = store.known_hashes().unwrap_or_default();
  known.extend(planned["files"].as_array().into_iter().flatten().filter_map(|f| f["hash"].as_str().map(str::to_string)));
  // Lo que ya llego del telefono, con su clave de audio.
  for entry in std::fs::read_dir(&dir).ok()?.flatten() {
    if let Some((hash, _)) = hash_cached(store, &entry.path()) {
      known.insert(hash);
      audio_cached(store, &entry.path());
    }
  }
  let audio = store.known_audio().unwrap_or_default();
  // Toda la biblioteca, por tamano: lo que nunca se sincronizo tambien cuenta.
  let mut library = Vec::new();
  for folder in store.folders().unwrap_or_default() {
    library.extend(store.paths_under(&folder).unwrap_or_default());
  }
  Some(sync_upload::Upload::new(dir, known).with_audio(audio).with_library(library))
}

/// Lo que sirve la ventana: el manifiesto y, por hash, los archivos del plan.
fn catalog(planned: &Value) -> sync_http::Catalog {
  let files = planned["files"]
    .as_array()
    .into_iter()
    .flatten()
    .filter_map(|f| {
      let hash = f["hash"].as_str()?.to_string();
      let audio = PathBuf::from(f["path"].as_str()?);
      Some((hash, (audio, f["lyrics"].as_str().map(PathBuf::from))))
    })
    .collect();
  let images = planned["images"]
    .as_array()
    .into_iter()
    .flatten()
    .filter_map(|i| Some((i["hash"].as_str()?.to_string(), PathBuf::from(i["path"].as_str()?))))
    .collect();
  sync_http::Catalog { manifest_json: planned["manifest"].to_string(), files, images }
}

/// Manifiesto de lo elegido y, por hash, el audio y la letra en la PC.
fn plan(store: &Store, lyrics: Option<&Path>, images_dir: Option<&Path>) -> Result<Value, String> {
  let db = |e: rusqlite::Error| format!("library database: {e}");
  let (folders, playlists) = store.sync_selection().map_err(db)?;
  let roots = store.folders().map_err(db)?;

  // Canciones: las de las carpetas elegidas y las de las playlists elegidas.
  let mut paths: Vec<PathBuf> = Vec::new();
  for f in &folders {
    paths.extend(store.paths_under(Path::new(f)).map_err(db)?);
  }
  let mut lists: Vec<(String, Vec<PathBuf>)> = Vec::new();
  for name in &playlists {
    let uris = store.items(name).map_err(db)?.unwrap_or_default();
    let files: Vec<PathBuf> = uris.iter().filter_map(|u| ketai_core::uri::file_uri_to_path(u)).collect();
    paths.extend(files.iter().cloned());
    lists.push((name.clone(), files));
  }

  let mut seen = HashSet::new();
  let mut sources = Vec::new();
  let mut files = Vec::new();
  let mut hash_of = std::collections::HashMap::new();
  let mut file_of: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
  // Copias de la misma cancion con otro empaquetado: se manda una.
  let alias = {
    let mut unique = HashSet::new();
    let list: Vec<PathBuf> = paths.iter().filter(|p| unique.insert((*p).clone())).cloned().collect();
    same_audio(store, &list)
  };
  for path in paths {
    if !seen.insert(path.clone()) {
      continue;
    }
    // Otra copia de la misma cancion: cuenta como la elegida (mismo hash y
    // nombre), pero en su carpeta.
    let kept = alias.get(&path).cloned().unwrap_or_else(|| path.clone());
    // Un archivo que ya no esta o no se puede leer no se manda.
    let Some((hash, size)) = hash_cached(store, &kept) else { continue };
    let ttml = lyrics.map(|base| crate::lyrics_dir::track_path(base, &path, &roots)).filter(|t| t.is_file());
    sources.push(Source {
      hash: hash.clone(),
      size,
      file_name: kept.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
      folder: folder_label(&path, &roots),
      lyrics: ttml.is_some(),
      audio_id: audio_cached(store, &kept),
    });
    // Una entrada por hash; la letra puede venir de cualquier copia.
    match file_of.get(&hash) {
      Some(&i) => {
        let f: &mut Value = &mut files[i];
        if f["lyrics"].is_null() && ttml.is_some() {
          f["lyrics"] = json!(ttml);
        }
      }
      None => {
        file_of.insert(hash.clone(), files.len());
        files.push(json!({"hash": hash, "path": kept, "lyrics": ttml}));
      }
    }
    hash_of.insert(path, hash);
  }
  let mut lists: Vec<(String, Vec<String>)> =
    lists.into_iter().map(|(name, ps)| (name, ps.iter().filter_map(|p| hash_of.get(p).cloned()).collect())).collect();
  // Los favoritos viajan siempre, aunque no se hayan marcado, pero solo con
  // las canciones que ya se mandan (no suman canciones de otras carpetas).
  let fav = ketai_core::playlist::FAVORITES;
  if !playlists.iter().any(|n| n == fav) {
    let uris = store.items(fav).map_err(db)?.unwrap_or_default();
    let hashes: Vec<String> =
      uris.iter().filter_map(|u| ketai_core::uri::file_uri_to_path(u)).filter_map(|p| hash_of.get(&p).cloned()).collect();
    if !hashes.is_empty() {
      lists.push((fav.to_string(), hashes));
    }
  }
  let mut manifest = Manifest::build(&sources, &lists);
  // Grupos (todos, para armar el arbol), las playlists elegidas con su grupo
  // e imagen, y lo borrado.
  let chosen: std::collections::HashSet<&str> = manifest.playlists.iter().map(|p| p.name.as_str()).collect();
  let mut images = Vec::new();
  let mut meta_playlists = Vec::new();
  for p in store.playlists().map_err(db)? {
    // Los favoritos son de la PC: viajan como playlist pero sin datos para
    // unir (el telefono no puede renombrarlos ni moverlos).
    if !chosen.contains(p.name.as_str()) || p.kind != "user" {
      continue;
    }
    let image = p.image.as_ref().and_then(|f| images_dir.map(|d| d.join(f))).and_then(|path| {
      let hash = hash_file(&path).ok()?;
      images.push(json!({"hash": hash, "path": path}));
      Some(hash)
    });
    meta_playlists.push(MetaPlaylist { uid: p.uid, name: p.name, group: p.group, image, changed_at: p.changed_at });
  }
  let groups = store
    .playlist_groups()
    .map_err(db)?
    .into_iter()
    .map(|g| MetaGroup { uid: g.uid, name: g.name, parent: g.parent, changed_at: g.changed_at })
    .collect();
  let tombstones = store
    .tombstones()
    .map_err(db)?
    .into_iter()
    .filter_map(|t| {
      let kind = match t.kind.as_str() {
        "playlist" => Kind::Playlist,
        "group" => Kind::Group,
        _ => return None,
      };
      Some(Tomb { kind, uid: t.uid, deleted_at: t.deleted_at })
    })
    .collect();
  manifest.meta = Some(Meta { playlists: meta_playlists, groups, tombstones });
  Ok(json!({"manifest": manifest, "files": files, "images": images}))
}

/// Hash y tamano del archivo, del cache si no cambio.
pub(crate) fn hash_cached(store: &Store, path: &Path) -> Option<(String, u64)> {
  let meta = std::fs::metadata(path).ok().filter(|m| m.is_file())?;
  let size = meta.len();
  let mtime = meta
    .modified()
    .ok()
    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
    .map(|d| d.as_nanos() as i64)
    .unwrap_or(0);
  if let Ok(Some(h)) = store.cached_hash(path, size, mtime) {
    return Some((h, size));
  }
  let hash = hash_file(path).ok()?;
  let _ = store.save_hash(path, size, mtime, &hash);
  Some((hash, size))
}

/// Identidad del audio (`identity::audio_id`), guardada junto al hash. Una
/// clave guardada con el calculo de antes (sin prefijo `a1:`) se recalcula.
pub(crate) fn audio_cached(store: &Store, path: &Path) -> Option<String> {
  let meta = std::fs::metadata(path).ok().filter(|m| m.is_file())?;
  let mtime = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_nanos() as i64).unwrap_or(0);
  hash_cached(store, path)?;
  if let Ok(Some(a)) = store.cached_audio(path, meta.len(), mtime)
    && a.starts_with("a1:")
  {
    return Some(a);
  }
  let audio = ketai_core::identity::audio_id(path).ok()?;
  let _ = store.save_audio(path, &audio);
  Some(audio)
}

/// De las copias de una misma cancion (misma clave de audio) se manda una
/// sola: la de nombre mas largo (suele traer artista y titulo). Devuelve, por
/// cada copia que no se manda, la que la reemplaza.
fn same_audio(store: &Store, paths: &[PathBuf]) -> HashMap<PathBuf, PathBuf> {
  let mut best: HashMap<String, PathBuf> = HashMap::new();
  let mut key_of = Vec::new();
  let len = |p: &Path| p.file_name().map_or(0, |n| n.len());
  for p in paths {
    let Some(key) = audio_cached(store, p) else { continue };
    match best.get_mut(&key) {
      Some(b) if (len(p), p.as_path()) > (len(b), b.as_path()) => *b = p.clone(),
      Some(_) => {}
      None => {
        best.insert(key.clone(), p.clone());
      }
    }
    key_of.push((p.clone(), key));
  }
  key_of.into_iter().filter_map(|(p, k)| best.get(&k).filter(|b| **b != p).map(|b| (p, b.clone()))).collect()
}

/// Carpeta de la cancion como se muestra: relativa a la carpeta de la
/// biblioteca que la contiene; si esta en la raiz, el nombre de la raiz.
fn folder_label(path: &Path, roots: &[PathBuf]) -> String {
  let parent = path.parent().unwrap_or(Path::new(""));
  let name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
  match roots.iter().filter(|r| parent.starts_with(r)).max_by_key(|r| r.components().count()) {
    Some(root) => match parent.strip_prefix(root) {
      // Ruta relativa con `/` en cualquier sistema (el telefono la usa tal cual).
      Ok(rel) if !rel.as_os_str().is_empty() => {
        rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/")
      }
      _ => name(root),
    },
    None => name(parent),
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use std::time::Instant;
  use ketai_core::{library::Entry, metadata::TrackInfo};
  use std::fs;

  struct Tmp(PathBuf);
  impl Tmp {
    fn new(name: &str) -> Tmp {
      let p = std::env::temp_dir().join(format!("ketai-sync-{}-{name}", std::process::id()));
      let _ = fs::remove_dir_all(&p);
      fs::create_dir_all(&p).unwrap();
      Tmp(p)
    }
  }
  impl Drop for Tmp {
    fn drop(&mut self) {
      let _ = fs::remove_dir_all(&self.0);
    }
  }

  fn job(method: &str, params: Value) -> Job {
    Job { client: ClientId::default(), request_id: 1, method: method.into(), params: params.as_object().cloned().unwrap_or_default() }
  }

  fn write(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
  }

  /// Biblioteca: /music con kpop/a.ogg, gym/a.ogg (identica), gym/b.ogg y
  /// rock/c.ogg; letra canonica solo para kpop/a.ogg.
  fn library(t: &Tmp) -> (Store, PathBuf, PathBuf) {
    let music = t.0.join("music");
    let lyrics = t.0.join("lyrics");
    let files = [("kpop/a.ogg", b"AAA" as &[u8]), ("gym/a.ogg", b"AAA"), ("gym/b.ogg", b"BBB"), ("rock/c.ogg", b"CCC")];
    let mut store = Store::open(&t.0.join("library.db")).unwrap();
    store.add_folder(&music).unwrap();
    let entries: Vec<Entry> = files
      .iter()
      .map(|(rel, bytes)| {
        write(&music.join(rel), bytes);
        Entry { path: music.join(rel), info: TrackInfo::default() }
      })
      .collect();
    store.save_batch(&entries).unwrap();
    write(&lyrics.join("kpop/a.ttml"), b"<tt/>");
    (store, music, lyrics)
  }

  #[test]
  fn options_list_every_folder_with_songs_and_every_playlist() {
    let t = Tmp::new("options");
    let (mut store, music, _) = library(&t);
    store
      .update::<_, rusqlite::Error>(&["mix"], |l| {
        l[0] = Some(vec![]);
        Ok(())
      })
      .unwrap()
      .unwrap();
    let r = run(&mut store, &job("sync.options", json!({})), None, &mut quiet()).unwrap();
    let folders: Vec<(String, u64)> =
      r["folders"].as_array().unwrap().iter().map(|f| (f["path"].as_str().unwrap().to_string(), f["tracks"].as_u64().unwrap())).collect();
    let p = |rel: &str| music.join(rel).to_string_lossy().into_owned();
    assert_eq!(folders, [(p("gym"), 2), (p("kpop"), 1), (p("rock"), 1)]);
    assert_eq!(r["playlists"], json!([{"name": "mix", "tracks": 0}]));
  }

  #[test]
  fn selection_is_remembered() {
    let t = Tmp::new("remember");
    let (mut store, music, _) = library(&t);
    let gym = music.join("gym").to_string_lossy().into_owned();
    let r = run(&mut store, &job("sync.select", json!({"folders": [gym]})), None, &mut quiet()).unwrap();
    assert_eq!(r, json!({}));
    let r = run(&mut store, &job("sync.selection", json!({})), None, &mut quiet()).unwrap();
    assert_eq!(r, json!({"folders": [gym], "playlists": []}));
  }

  #[test]
  fn select_rejects_bad_input() {
    let t = Tmp::new("reject");
    let (mut store, _, _) = library(&t);
    for (params, msg) in [
      (json!({"folders": ["relative"]}), "folders must be absolute paths"),
      (json!({"folders": "x"}), "folders must be a list of strings"),
      (json!({"playlists": ["nope"]}), "unknown playlist: nope"),
    ] {
      let e = run(&mut store, &job("sync.select", params), None, &mut quiet()).unwrap_err();
      assert_eq!(e.code, codes::INVALID_PARAMS);
      assert_eq!(e.message, msg);
    }
    // La seleccion anterior no cambio.
    let r = run(&mut store, &job("sync.selection", json!({})), None, &mut quiet()).unwrap();
    assert_eq!(r, json!({"folders": [], "playlists": []}));
  }

  #[test]
  fn plan_dedups_copies_keeps_folders_and_points_to_lyrics() {
    let t = Tmp::new("plan");
    let (mut store, music, lyrics) = library(&t);
    let folders = json!([music.join("kpop"), music.join("gym")]);
    run(&mut store, &job("sync.select", json!({"folders": folders})), None, &mut quiet()).unwrap();
    let r = run(&mut store, &job("sync.plan", json!({})), Some(&lyrics), &mut quiet()).unwrap();
    let m: Manifest = serde_json::from_value(r["manifest"].clone()).unwrap();
    // gym/a.ogg es identica a kpop/a.ogg: una entrada por ruta, con la misma letra.
    let names: Vec<(&str, Vec<&str>, bool)> =
      m.tracks.iter().map(|e| (e.file.as_str(), e.folders.iter().map(String::as_str).collect(), e.lyrics)).collect();
    assert_eq!(names, [("gym/a.ogg", vec!["gym"], true), ("gym/b.ogg", vec!["gym"], false), ("kpop/a.ogg", vec!["kpop"], true)]);
    let a = &m.tracks[0];
    let file = r["files"].as_array().unwrap().iter().find(|f| f["hash"] == a.hash.as_str()).unwrap();
    assert_eq!(file["lyrics"], json!(lyrics.join("kpop/a.ttml")));
    assert_eq!(r["files"].as_array().unwrap().len(), 2);
    // rock no estaba elegida.
    assert!(m.tracks.iter().all(|e| e.file != "rock/c.ogg"));
  }

  /// Un Ogg minimo con ese numero de serie: cabecera, comentarios (distintos
  /// en cada copia, como tags) y el resto del audio.
  fn ogg(serial: u32, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let tags = format!("tags-{serial}");
    for (i, part) in [&payload[..1], tags.as_bytes(), &payload[1..]].iter().enumerate() {
      out.extend_from_slice(b"OggS\0");
      out.push(match i {
        0 => 2,
        2 => 4,
        _ => 0,
      });
      out.extend_from_slice(&(i as u64).to_le_bytes());
      out.extend_from_slice(&serial.to_le_bytes());
      out.extend_from_slice(&(i as u32).to_le_bytes());
      out.extend_from_slice(&(serial ^ 0xdead).to_le_bytes());
      out.push(1);
      out.push(part.len() as u8);
      out.extend_from_slice(part);
    }
    out
  }

  #[test]
  fn the_same_song_repackaged_is_sent_once_with_the_longer_name() {
    let t = Tmp::new("repack");
    let (mut store, music, _) = library(&t);
    let dir = music.join("baby");
    write(&dir.join("Clublights.ogg"), &ogg(1, b"AUDIO"));
    write(&dir.join("Baby Jane - Clublights.ogg"), &ogg(2, b"AUDIO"));
    write(&dir.join("Other.ogg"), &ogg(3, b"OTHER"));
    // Otro audio con el mismo tamano: no es la misma cancion.
    write(&dir.join("Same size.ogg"), &ogg(4, b"AUDIX"));
    let entries: Vec<Entry> = ["Clublights.ogg", "Baby Jane - Clublights.ogg", "Other.ogg", "Same size.ogg"]
      .iter()
      .map(|n| Entry { path: dir.join(n), info: TrackInfo::default() })
      .collect();
    store.save_batch(&entries).unwrap();
    run(&mut store, &job("sync.select", json!({"folders": [dir]})), None, &mut quiet()).unwrap();
    let r = run(&mut store, &job("sync.plan", json!({})), None, &mut quiet()).unwrap();
    let m: Manifest = serde_json::from_value(r["manifest"].clone()).unwrap();
    let mut names: Vec<&str> = m.tracks.iter().map(|e| e.file.as_str()).collect();
    names.sort();
    assert_eq!(names, ["baby/Baby Jane - Clublights.ogg", "baby/Other.ogg", "baby/Same size.ogg"]);
    assert_eq!(r["files"].as_array().unwrap().len(), 3);
  }

  #[test]
  fn plan_includes_selected_playlists_in_order() {
    let t = Tmp::new("playlists");
    let (mut store, music, _) = library(&t);
    let uri = |rel: &str| format!("file://{}", music.join(rel).display());
    store
      .update::<_, rusqlite::Error>(&["mix"], |l| {
        l[0] = Some(vec![uri("rock/c.ogg"), uri("gym/b.ogg")]);
        Ok(())
      })
      .unwrap()
      .unwrap();
    run(&mut store, &job("sync.select", json!({"playlists": ["mix"]})), None, &mut quiet()).unwrap();
    let r = run(&mut store, &job("sync.plan", json!({})), None, &mut quiet()).unwrap();
    let m: Manifest = serde_json::from_value(r["manifest"].clone()).unwrap();
    assert_eq!(m.render_playlist(&m.playlists[0]), "#EXTM3U\n../music/rock/c.ogg\n../music/gym/b.ogg\n");
  }

  #[test]
  fn plan_always_sends_the_favorites_of_the_songs_it_sends() {
    let t = Tmp::new("favs");
    let (mut store, music, _) = library(&t);
    let uri = |rel: &str| format!("file://{}", music.join(rel).display());
    let fav = ketai_core::playlist::FAVORITES;
    store
      .update::<_, rusqlite::Error>(&[fav], |l| {
        l[0] = Some(vec![uri("gym/b.ogg"), uri("rock/c.ogg")]);
        Ok(())
      })
      .unwrap()
      .unwrap();
    let rock = music.join("rock").display().to_string();
    run(&mut store, &job("sync.select", json!({"folders": [rock]})), None, &mut quiet()).unwrap();
    let r = run(&mut store, &job("sync.plan", json!({})), None, &mut quiet()).unwrap();
    let m: Manifest = serde_json::from_value(r["manifest"].clone()).unwrap();
    // Sin marcarla, igual viaja; solo con lo que ya se manda (gym no).
    let p = m.playlists.iter().find(|p| p.name == fav).expect("favorites sent");
    assert_eq!(m.render_playlist(p), "#EXTM3U\n../music/rock/c.ogg\n");
    assert!(!m.tracks.iter().any(|t| t.file == "gym/b.ogg"));
  }

  #[test]
  fn plan_carries_groups_images_and_deletions() {
    let t = Tmp::new("meta");
    let (mut store, music, _) = library(&t);
    let uri = |rel: &str| format!("file://{}", music.join(rel).display());
    for name in ["mix", "old"] {
      store
        .update::<_, rusqlite::Error>(&[name], |l| {
          l[0] = Some(vec![uri("rock/c.ogg")]);
          Ok(())
        })
        .unwrap()
        .unwrap();
    }
    let gym = store.create_group("Gym", None).unwrap();
    store.set_playlist_group("mix", Some(&gym)).unwrap();
    let images = t.0.join("images");
    write(&images.join("cover.jpg"), b"JPEG");
    store.set_playlist_image("mix", Some("cover.jpg")).unwrap();
    store.update::<_, rusqlite::Error>(&["old"], |l| {
      l[0] = None;
      Ok(())
    })
    .unwrap()
    .unwrap();
    run(&mut store, &job("sync.select", json!({"playlists": ["mix"]})), None, &mut quiet()).unwrap();
    let r = plan(&store, None, Some(&images)).unwrap();
    let m: Manifest = serde_json::from_value(r["manifest"].clone()).unwrap();
    let meta = m.meta.unwrap();
    assert_eq!(meta.groups.len(), 1);
    assert_eq!(meta.groups[0].name, "Gym");
    let mix = &meta.playlists[0];
    assert_eq!((mix.name.as_str(), mix.group.as_deref()), ("mix", Some(gym.as_str())));
    let hash = mix.image.clone().expect("image hash");
    assert_eq!(meta.tombstones.len(), 1);
    // El snapshot sirve la imagen por su hash.
    assert_eq!(catalog(&r).images.get(&hash), Some(&images.join("cover.jpg")));
  }

  fn quiet() -> Windows {
    isolated(Windows::new(Arc::new(|_| {})))
  }

  /// Sin el config.toml del usuario (su `[sync] port` haria fallar la
  /// prueba si su daemon tiene ese puerto).
  fn isolated(mut w: Windows) -> Windows {
    w.config = || None;
    w
  }

  #[test]
  fn pair_checks_minutes_and_needs_a_selection() {
    let t = Tmp::new("pair-bad");
    let (mut store, _, _) = library(&t);
    let mut w = quiet();
    let e = run(&mut store, &job("sync.pair", json!({"minutes": 0})), None, &mut w).unwrap_err();
    assert_eq!(e.message, "minutes must be between 1 and 60");
    let e = run(&mut store, &job("sync.pair", json!({})), None, &mut w).unwrap_err();
    assert_eq!(e.message, "nothing selected: choose folders or playlists to sync first");
    assert_eq!(run(&mut store, &job("sync.pairing", json!({})), None, &mut w).unwrap(), json!({"open": false}));
    assert_eq!(run(&mut store, &job("sync.unpair", json!({})), None, &mut w).unwrap(), json!({"closed": false}));
  }

  #[test]
  fn the_window_belongs_to_the_daemon_and_every_client_hears_about_it() {
    let t = Tmp::new("pair");
    let (mut store, music, _) = library(&t);
    run(&mut store, &job("sync.select", json!({"folders": [music.join("gym")]})), None, &mut quiet()).unwrap();
    let (tx, rx) = mpsc::channel();
    let mut w = isolated(Windows::new(Arc::new(move |v| {
      let _ = tx.send(v);
    })));
    // Sin red local (por ejemplo en un sandbox) no hay a donde apuntar el QR.
    let Ok(r) = run(&mut store, &job("sync.pair", json!({"minutes": 1})), None, &mut w) else {
      assert!(sync_http::lan_ip().is_none());
      return;
    };
    let token = r["token"].as_str().unwrap();
    assert_eq!(token.len(), 64);
    assert_eq!(r["uri"], json!(format!("ketai-sync://{}:{}?token={token}", r["host"].as_str().unwrap(), r["port"])));
    assert_eq!((r["open"].clone(), r["id"].clone(), r["peer"].clone()), (json!(true), json!(1), Value::Null));
    assert!(r["expires_in_s"].as_u64().is_some_and(|s| (59..=60).contains(&s)));
    // Al abrir se avisa a todos; otro cliente la ve con sync.pairing.
    assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap()["open"], json!(true));
    let mut other = job("sync.pairing", json!({}));
    other.client = 99;
    assert_eq!(run(&mut store, &other, None, &mut w).unwrap()["token"], json!(token));
    // Y la puede cerrar: llega el aviso de cerrada.
    let mut close = job("sync.unpair", json!({}));
    close.client = 99;
    assert_eq!(run(&mut store, &close, None, &mut w).unwrap(), json!({"closed": true}));
    assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), json!({"open": false, "id": 1}));
  }

  #[test]
  fn a_busy_fixed_port_is_retried_then_reported() {
    // Puerto ocupado por otro programa: despues de los reintentos, error.
    let busy = std::net::TcpListener::bind("0.0.0.0:0").unwrap();
    let port = busy.local_addr().unwrap().port();
    let started = Instant::now();
    assert_eq!(bind_retrying(port).unwrap_err().kind(), std::io::ErrorKind::AddrInUse);
    assert!(started.elapsed() >= Duration::from_millis(1800));
    // Se libera a mitad de los reintentos: se toma.
    let freed = std::thread::spawn(move || {
      std::thread::sleep(Duration::from_millis(300));
      drop(busy);
    });
    assert!(bind_retrying(port).is_ok());
    freed.join().unwrap();
  }

  #[test]
  fn priority_for_the_phone_comes_from_config() {
    assert_eq!(configured_priority(None), Ok(Priority::Phone));
    assert_eq!(configured_priority(Some("[sync]\nplaylist_priority = \"pc\"\n")), Ok(Priority::Pc));
    assert!(configured_priority(Some("[sync]\nplaylist_priority = 3\n")).is_err());
  }

  #[test]
  fn port_comes_from_config() {
    assert_eq!(configured_port(None), Ok(Port::Default));
    assert_eq!(configured_port(Some("[ui]\nlanguage = \"es\"\n")), Ok(Port::Default));
    assert_eq!(configured_port(Some("[sync]\nport = 47900\n")), Ok(Port::Fixed(47900)));
    assert_eq!(configured_port(Some("[sync]\nport = 0\n")), Ok(Port::Any));
    let bad = "config.toml: sync.port must be a number between 1 and 65535 (or 0 for any free port)".to_string();
    assert_eq!(configured_port(Some("[sync]\nport = 70000\n")), Err(bad.clone()));
    assert_eq!(configured_port(Some("[sync]\nport = \"x\"\n")), Err(bad));
  }

  #[test]
  fn snapshot_maps_each_hash_to_its_files() {
    let planned = json!({"manifest": {"version": 1}, "files": [{"hash": "aa", "path": "/m/a.ogg", "lyrics": "/l/a.ttml"}, {"hash": "bb", "path": "/m/b.ogg", "lyrics": null}]});
    let s = catalog(&planned);
    assert_eq!(s.manifest_json, "{\"version\":1}");
    assert_eq!(s.files["aa"], (PathBuf::from("/m/a.ogg"), Some(PathBuf::from("/l/a.ttml"))));
    assert_eq!(s.files["bb"], (PathBuf::from("/m/b.ogg"), None));
  }

  #[test]
  fn changed_file_is_hashed_again() {
    let t = Tmp::new("rehash");
    let (store, music, _) = library(&t);
    let p = music.join("gym/b.ogg");
    let (first, _) = hash_cached(&store, &p).unwrap();
    write(&p, b"DIFFERENT");
    let (second, size) = hash_cached(&store, &p).unwrap();
    assert_ne!(first, second);
    assert_eq!(size, 9);
  }
}
