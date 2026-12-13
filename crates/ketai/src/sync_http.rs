//! Servidor HTTP de emparejamiento: mientras la ventana esta abierta, el
//! telefono baja por la red local el manifiesto, la musica y las letras de la
//! seleccion (`sync.pair`).
//!
//! Se baja solo lo elegido: una foto del plan tomada al abrir la ventana, por
//! hash; nunca una ruta pedida por el cliente. Lo unico que se escribe son las
//! canciones que manda el telefono, dentro de la carpeta de recibidos (ver
//! `sync_upload`). Cada pedido
//! necesita el token de la ventana (`Authorization: Bearer <token>`) y solo
//! se atienden direcciones de red local; la primera IP que usa el token se
//! queda con la ventana y otra IP ya no entra, aunque lo tenga. La ventana se cierra al vencer, con
//! `sync.unpair` o cuando se desconecta el cliente que la abrio.

use crate::sync_upload::{self, Outcome, Upload, UploadError};
use std::{
  collections::HashMap,
  fs::File,
  io::{self, BufRead, BufReader, Read, Seek, Write},
  net::{IpAddr, SocketAddr, TcpListener, TcpStream, UdpSocket},
  path::PathBuf,
  cell::Cell,
  rc::Rc,
  sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicUsize, Ordering},
  },
  thread,
  time::{Duration, Instant},
};

/// Conexiones atendidas a la vez (las de mas se cierran).
const MAX_CONNECTIONS: usize = 8;
/// Tiempo total para mandar el encabezado de cada pedido (y para esperar el
/// siguiente en una conexion abierta): quien manda un byte cada tanto no
/// ocupa un lugar para siempre.
const HEAD_TIMEOUT: Duration = Duration::from_secs(10);
/// Tiempo maximo para leer el pedido o escribir un bloque.
const IO_TIMEOUT: Duration = Duration::from_secs(30);
/// Encabezados mas largos que esto se rechazan.
const MAX_HEAD: usize = 8 * 1024;

/// El manifiesto y, por hash, los archivos que nombra.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Catalog {
  pub manifest_json: String,
  /// Por hash: el audio y, si hay, el TTML.
  pub files: HashMap<String, (PathBuf, Option<PathBuf>)>,
  /// Por hash: la imagen de una playlist.
  pub images: HashMap<String, PathBuf>,
}

/// Vuelve a armar el catalogo con la biblioteca de ahora; None si falla.
pub type Refresh = Box<dyn Fn() -> Option<Catalog> + Send + Sync>;

/// Lo que se puede bajar en esta ventana.
pub struct Snapshot {
  pub catalog: std::sync::RwLock<Catalog>,
  /// Si esta, cada `GET /manifest` rearma el catalogo: lo que se edito en la
  /// PC con la ventana abierta viaja en esa misma sincronizacion.
  pub refresh: Option<Refresh>,
  /// Donde quedan las canciones que manda el telefono; None: no se reciben.
  pub upload: Option<Upload>,
  /// Union de playlists y grupos (`POST /meta`); None: no se recibe.
  pub meta: Option<crate::playlists::MetaGate>,
  /// Historial de reproducciones (`POST /plays`); None: no se recibe.
  pub plays: Option<crate::history::HistoryGate>,
  /// Carpeta de imagenes de playlists (las del telefono van a `received/`).
  pub images_in: Option<PathBuf>,
}

impl Snapshot {
  /// Ventana con este catalogo fijo (sin rearmar) y sin recibir nada.
  pub fn new(catalog: Catalog) -> Snapshot {
    Snapshot { catalog: std::sync::RwLock::new(catalog), refresh: None, upload: None, meta: None, plays: None, images_in: None }
  }

  fn catalog(&self) -> std::sync::RwLockReadGuard<'_, Catalog> {
    self.catalog.read().unwrap_or_else(|e| e.into_inner())
  }

  /// El audio y el TTML de un hash del catalogo actual.
  fn file(&self, hash: &str) -> Option<(PathBuf, Option<PathBuf>)> {
    self.catalog().files.get(hash).cloned()
  }

  /// Manifiesto al dia: rearma el catalogo si se puede (si falla, queda el
  /// anterior).
  fn manifest(&self) -> String {
    if let Some(fresh) = self.refresh.as_ref().and_then(|r| r()) {
      *self.catalog.write().unwrap_or_else(|e| e.into_inner()) = fresh;
    }
    self.catalog().manifest_json.clone()
  }
}

/// Cuerpo maximo de `POST /meta`.
const MAX_META_BODY: u64 = 8 * 1024 * 1024;
/// Cuerpo maximo de `POST /plays`.
const MAX_PLAYS_BODY: u64 = 8 * 1024 * 1024;
/// Cuerpo maximo de `POST /tags` (ediciones con portada).
const MAX_TAGS_BODY: u64 = 32 * 1024 * 1024;
/// Imagen maxima que se recibe (`PUT /image/<hash>`).
const MAX_IMAGE_BODY: u64 = 10 * 1024 * 1024;

/// Cuerpo maximo de `POST /upload/check` (unos 60 000 hashes).
const MAX_CHECK_BODY: u64 = 4 * 1024 * 1024;

/// Lo que paso en la ventana, para avisar a los clientes del daemon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
  /// Se conecto el telefono (la primera IP con el token).
  Peer,
  /// Avanzo una descarga o termino un archivo.
  Progress,
  /// La ventana se cerro (vencio o se pidio cerrarla).
  Closed,
  /// Llego completa una cancion del telefono.
  Received,
}

/// Quien avisa los cambios (lo llaman los threads del servidor).
pub type Notify = Arc<dyn Fn(Change) + Send + Sync>;

/// Lo servido hasta ahora.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Served {
  pub peer: Option<IpAddr>,
  /// Canciones bajadas completas.
  pub files: u64,
  /// Bytes mandados (musica y letras).
  pub bytes: u64,
  /// Canciones recibidas del telefono, completas.
  pub received: u64,
  /// Bytes recibidos del telefono.
  pub received_bytes: u64,
}

/// Una ventana abierta. Se cierra al soltarla o cuando pasa `ttl` sin
/// pedidos con el token (nunca mientras se manda un archivo).
pub struct Pairing {
  pub port: u16,
  pub token: String,
  ttl: Duration,
  stop: Arc<AtomicBool>,
  served: Arc<Mutex<Served>>,
  activity: Arc<Activity>,
}

/// Ultimo pedido con el token y archivos mandandose ahora.
struct Activity {
  last: Mutex<Instant>,
  busy: AtomicUsize,
}

impl Activity {
  fn touch(&self) {
    *self.last.lock().unwrap_or_else(|e| e.into_inner()) = Instant::now();
  }

  fn idle(&self) -> Duration {
    if self.busy.load(Ordering::SeqCst) > 0 {
      return Duration::ZERO;
    }
    self.last.lock().unwrap_or_else(|e| e.into_inner()).elapsed()
  }
}

impl Drop for Pairing {
  fn drop(&mut self) {
    self.stop.store(true, Ordering::SeqCst);
  }
}

impl Pairing {
  pub fn is_open(&self) -> bool {
    !self.stop.load(Ordering::SeqCst) && self.activity.idle() < self.ttl
  }

  /// Cuanto falta para que se cierre si nadie pide nada.
  pub fn expires_in(&self) -> Duration {
    self.ttl.saturating_sub(self.activity.idle())
  }

  pub fn served(&self) -> Served {
    self.served.lock().unwrap_or_else(|e| e.into_inner()).clone()
  }
}

/// Token nuevo: 32 bytes del sistema en hexadecimal.
pub fn new_token() -> io::Result<String> {
  let mut bytes = [0u8; 32];
  File::open("/dev/urandom")?.read_exact(&mut bytes)?;
  Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// IP de esta PC en la red local (la de la ruta por defecto). No manda nada:
/// conectar un socket UDP solo elige la interfaz.
pub fn lan_ip() -> Option<IpAddr> {
  let s = UdpSocket::bind("0.0.0.0:0").ok()?;
  s.connect("192.0.2.1:9").ok()?;
  let ip = s.local_addr().ok()?.ip();
  (!ip.is_unspecified() && !ip.is_loopback()).then_some(ip)
}

/// Direccion de red local: privada, de enlace local o la propia PC.
pub fn is_lan(ip: IpAddr) -> bool {
  match ip {
    IpAddr::V4(v4) => v4.is_private() || v4.is_link_local() || v4.is_loopback(),
    IpAddr::V6(v6) => {
      if let Some(v4) = v6.to_ipv4_mapped() {
        return is_lan(IpAddr::V4(v4));
      }
      let first = v6.segments()[0];
      // fc00::/7 (unica local) y fe80::/10 (enlace local).
      v6.is_loopback() || (first & 0xfe00) == 0xfc00 || (first & 0xffc0) == 0xfe80
    }
  }
}

/// Abre la ventana en `bind` (puerto 0: el sistema elige) por `ttl`.
#[cfg(test)]
pub fn start(bind_to: SocketAddr, snapshot: Snapshot, ttl: Duration, notify: Notify) -> io::Result<Pairing> {
  start_on(bind(bind_to)?, snapshot, ttl, notify)
}

/// Toma el puerto (separado de `start_on` para poder reintentar).
pub fn bind(addr: SocketAddr) -> io::Result<TcpListener> {
  TcpListener::bind(addr)
}

/// Abre la ventana sobre un puerto ya tomado.
pub fn start_on(listener: TcpListener, snapshot: Snapshot, ttl: Duration, notify: Notify) -> io::Result<Pairing> {
  listener.set_nonblocking(true)?;
  let port = listener.local_addr()?.port();
  let token = new_token()?;
  let activity = Arc::new(Activity { last: Mutex::new(Instant::now()), busy: AtomicUsize::new(0) });
  let activity_loop = activity.clone();
  let stop = Arc::new(AtomicBool::new(false));
  let (snapshot, auth) = (Arc::new(snapshot), Arc::new(token.clone()));
  let active = Arc::new(AtomicUsize::new(0));
  // La ventana queda atada a la primera IP que se autentica.
  let served: Arc<Mutex<Served>> = Arc::new(Mutex::new(Served::default()));
  let stop_loop = stop.clone();
  let served_loop = served.clone();
  thread::Builder::new().name("ketai-sync-http".into()).spawn(move || {
    // Vence por inactividad: mientras el telefono pide o baja, sigue.
    while !stop_loop.load(Ordering::SeqCst) && activity_loop.idle() < ttl {
      match listener.accept() {
        Ok((stream, peer)) => {
          if !is_lan(peer.ip()) || active.load(Ordering::SeqCst) >= MAX_CONNECTIONS {
            continue;
          }
          let slot = Slot::take(&active);
          let conn = Conn {
            peer: peer.ip(),
            snapshot: snapshot.clone(),
            token: auth.clone(),
            stop: stop_loop.clone(),
            served: served_loop.clone(),
            notify: notify.clone(),
            activity: activity_loop.clone(),
          };
          // Si el thread no arranca, el lugar se libera al soltar `slot`.
          let _ = thread::Builder::new().name("ketai-sync-conn".into()).spawn(move || {
            let _slot = slot;
            let _ = serve(stream, &conn);
          });
        }
        Err(e) if e.kind() == io::ErrorKind::WouldBlock => thread::sleep(Duration::from_millis(100)),
        Err(_) => thread::sleep(Duration::from_millis(100)),
      }
    }
    // Cerrar: el listener se suelta aca y el puerto deja de aceptar.
    stop_loop.store(true, Ordering::SeqCst);
    drop(listener);
    notify(Change::Closed);
  })?;
  Ok(Pairing { port, token, ttl, stop, served, activity })
}

/// Un lugar ocupado entre las conexiones; se libera al soltarlo (tambien si
/// el thread entra en panic).
struct Slot(Arc<AtomicUsize>);

impl Slot {
  fn take(active: &Arc<AtomicUsize>) -> Slot {
    active.fetch_add(1, Ordering::SeqCst);
    Slot(active.clone())
  }
}

impl Drop for Slot {
  fn drop(&mut self) {
    self.0.fetch_sub(1, Ordering::SeqCst);
  }
}

/// Una conexion y lo que comparte con la ventana.
struct Conn {
  peer: IpAddr,
  snapshot: Arc<Snapshot>,
  token: Arc<String>,
  stop: Arc<AtomicBool>,
  served: Arc<Mutex<Served>>,
  notify: Notify,
  activity: Arc<Activity>,
}

/// Archivo mandandose: la ventana no vence mientras exista.
struct Busy<'a>(&'a Activity);

impl<'a> Busy<'a> {
  fn new(a: &'a Activity) -> Self {
    a.busy.fetch_add(1, Ordering::SeqCst);
    Busy(a)
  }
}

impl Drop for Busy<'_> {
  fn drop(&mut self) {
    self.0.touch();
    self.0.busy.fetch_sub(1, Ordering::SeqCst);
  }
}

/// `Range: bytes=N-` (desde N hasta el final); None si no hay o no es de
/// esa forma.
fn range_start(headers: &[(String, String)]) -> Option<u64> {
  let v = headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("range"))?.1.trim();
  v.strip_prefix("bytes=")?.strip_suffix('-')?.parse().ok()
}

/// La primera IP con el token se queda con la ventana. Devuelve si `peer`
/// es esa IP y si recien se quedo con ella.
fn admit(served: &Mutex<Served>, peer: IpAddr) -> (bool, bool) {
  let mut s = served.lock().unwrap_or_else(|e| e.into_inner());
  match s.peer {
    None => {
      s.peer = Some(peer);
      (true, true)
    }
    Some(ip) => (ip == peer, false),
  }
}

/// Cada cuanto se avisa el avance de un archivo grande.
const PROGRESS_EVERY: Duration = Duration::from_secs(1);

/// Lectura con un plazo total: cada lectura espera solo lo que queda.
struct Deadline {
  stream: TcpStream,
  until: Rc<Cell<Instant>>,
}

impl Read for Deadline {
  fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
    let left = self.until.get().saturating_duration_since(Instant::now());
    if left.is_zero() {
      return Err(io::Error::new(io::ErrorKind::TimedOut, "request head took too long"));
    }
    self.stream.set_read_timeout(Some(left))?;
    self.stream.read(buf)
  }
}

/// Respuesta ya decidida para un pedido.
#[derive(Debug, PartialEq, Eq)]
pub enum Reply {
  Text { status: u16, content_type: &'static str, body: String },
  File { path: PathBuf, content_type: &'static str },
  /// `POST /upload/check`: leer `len` bytes de JSON con los hashes.
  Check { len: u64 },
  /// `POST /meta`: leer `len` bytes con lo del telefono y unirlo.
  Meta { len: u64 },
  /// `POST /plays`: leer `len` bytes con las reproducciones del telefono.
  Plays { len: u64 },
  /// `POST /tags`: leer `len` bytes con ediciones de tags del telefono.
  Tags { len: u64 },
  /// `PUT /image/<hash>`: recibir una imagen de playlist entera.
  PutImage { hash: String, len: u64 },
  /// `PUT /upload/<hash>`: recibir `len` bytes desde `offset`.
  Put { hash: String, name: String, dir: Option<String>, size: u64, offset: u64, len: u64 },
}

fn status_text(status: u16) -> &'static str {
  match status {
    200 => "OK",
    400 => "Bad Request",
    201 => "Created",
    401 => "Unauthorized",
    404 => "Not Found",
    405 => "Method Not Allowed",
    409 => "Conflict",
    411 => "Length Required",
    413 => "Payload Too Large",
    422 => "Unprocessable Entity",
    _ => "Error",
  }
}

fn plain(status: u16) -> Reply {
  Reply::Text { status, content_type: "text/plain", body: format!("{}\n", status_text(status)) }
}

fn json_reply(status: u16, body: serde_json::Value) -> Reply {
  Reply::Text { status, content_type: "application/json", body: body.to_string() }
}

fn header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
  headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
}

/// `Content-Length` como numero; None si falta o no es un numero.
fn content_length(headers: &[(String, String)]) -> Option<u64> {
  header(headers, "content-length")?.trim().parse().ok()
}

/// Compara sin cortar en el primer byte distinto.
fn same_token(a: &str, b: &str) -> bool {
  a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Decide la respuesta a partir de la linea del pedido y los encabezados.
pub fn route(request_line: &str, headers: &[(String, String)], snapshot: &Snapshot, token: &str) -> Reply {
  let mut parts = request_line.split_whitespace();
  let (Some(method), Some(target)) = (parts.next(), parts.next()) else { return plain(400) };
  let authorized = headers
    .iter()
    .find(|(k, _)| k.eq_ignore_ascii_case("authorization"))
    .and_then(|(_, v)| v.strip_prefix("Bearer "))
    .is_some_and(|t| same_token(t.trim(), token));
  if !authorized {
    return plain(401);
  }
  let path = target.split('?').next().unwrap_or("");
  let hash_ok = |h: &str| !h.is_empty() && h.len() <= 128 && h.bytes().all(|b| b.is_ascii_hexdigit());
  let parts = path.split('/').collect::<Vec<_>>();
  if let ["", "upload", rest] = parts.as_slice() {
    let Some(upload) = &snapshot.upload else { return plain(404) };
    return match (method, *rest) {
      ("POST", "check") => match content_length(headers) {
        Some(len) if len <= MAX_CHECK_BODY => Reply::Check { len },
        Some(_) => plain(413),
        None => plain(411),
      },
      // Los hashes guardados estan en minusculas.
      ("GET", h) if hash_ok(h) && h.bytes().all(|b| !b.is_ascii_uppercase()) => json_reply(200, serde_json::json!({"have": upload.has(h), "offset": upload.offset(h)})),
      ("PUT", h) if hash_ok(h) && h.bytes().all(|b| !b.is_ascii_uppercase()) => {
        let number = |v: Option<&str>| v.and_then(|v| v.trim().parse::<u64>().ok());
        let (Some(name), Some(size)) = (sync_upload::query_param(target, "name"), number(sync_upload::query_param(target, "size").as_deref())) else {
          return plain(400);
        };
        let Some(len) = content_length(headers) else { return plain(411) };
        let offset = number(header(headers, "upload-offset")).unwrap_or(0);
        Reply::Put { hash: h.to_string(), name, dir: sync_upload::query_param(target, "dir"), size, offset, len }
      }
      (_, "check") => plain(405),
      (_, h) if hash_ok(h) => plain(405),
      _ => plain(404),
    };
  }
  let lower_hex = |h: &str| hash_ok(h) && h.bytes().all(|b| !b.is_ascii_uppercase());
  match (method, parts.as_slice()) {
    ("POST", ["", "meta"]) => {
      return match (&snapshot.meta, content_length(headers)) {
        (None, _) => plain(404),
        (_, None) => plain(411),
        (_, Some(len)) if len > MAX_META_BODY => plain(413),
        (_, Some(len)) => Reply::Meta { len },
      };
    }
    ("POST", ["", "plays"]) => {
      return match (&snapshot.plays, content_length(headers)) {
        (None, _) => plain(404),
        (_, None) => plain(411),
        (_, Some(len)) if len > MAX_PLAYS_BODY => plain(413),
        (_, Some(len)) => Reply::Plays { len },
      };
    }
    ("POST", ["", "tags"]) => {
      return match content_length(headers) {
        None => plain(411),
        Some(len) if len > MAX_TAGS_BODY => plain(413),
        Some(len) => Reply::Tags { len },
      };
    }
    ("PUT", ["", "image", h]) if lower_hex(h) => {
      return match (&snapshot.images_in, content_length(headers)) {
        (None, _) => plain(404),
        (_, None) => plain(411),
        (_, Some(len)) if len > MAX_IMAGE_BODY => plain(413),
        (_, Some(len)) => Reply::PutImage { hash: h.to_string(), len },
      };
    }
    _ => {}
  }
  if method != "GET" {
    return plain(405);
  }
  match parts.as_slice() {
    ["", "manifest"] => Reply::Text { status: 200, content_type: "application/json", body: snapshot.manifest() },
    ["", "music", h] if hash_ok(h) => match snapshot.file(h) {
      Some((audio, _)) => Reply::File { path: audio, content_type: "application/octet-stream" },
      None => plain(404),
    },
    // Tags actuales del archivo (se leen en el momento: incluyen lo que
    // acaba de llegar por `POST /tags`).
    ["", "tags", h] if hash_ok(h) => match snapshot.file(h).and_then(|(audio, _)| ketai_core::identity::Tags::read(&audio).ok()) {
      Some(tags) => json_reply(200, serde_json::json!(tags)),
      None => plain(404),
    },
    ["", "image", h] if hash_ok(h) => match snapshot.catalog().images.get(*h).cloned() {
      Some(image) => Reply::File { path: image, content_type: "image/jpeg" },
      None => plain(404),
    },
    ["", "lyrics", h] if hash_ok(h) => match snapshot.file(h).and_then(|(_, t)| t) {
      Some(ttml) => Reply::File { path: ttml, content_type: "application/ttml+xml" },
      None => plain(404),
    },
    _ => plain(404),
  }
}

/// Aplica las ediciones de tags del telefono a los archivos de la PC (por el
/// hash que tenia la PC cuando el telefono edito). Devuelve los hashes
/// aplicados y los que no se encontraron.
fn apply_tags(snapshot: &Snapshot, edits: &[ketai_core::identity::TagEdit]) -> serde_json::Value {
  use ketai_core::identity::Applied;
  let (mut done, mut missing) = (Vec::new(), Vec::new());
  for e in edits {
    match snapshot.file(&e.hash).map(|(audio, _)| e.apply(&audio)) {
      Some(Ok(Applied::Written | Applied::Same)) => done.push(e.hash.clone()),
      _ => missing.push(e.hash.clone()),
    }
  }
  serde_json::json!({"applied": done, "missing": missing})
}

/// Atiende pedidos de una conexion (keep-alive) hasta que se cierre.
fn serve(stream: TcpStream, conn: &Conn) -> io::Result<()> {
  let (snapshot, token, stop) = (&*conn.snapshot, conn.token.as_str(), &*conn.stop);
  stream.set_nonblocking(false)?;
  stream.set_write_timeout(Some(IO_TIMEOUT))?;
  let until = Rc::new(Cell::new(Instant::now() + HEAD_TIMEOUT));
  let mut reader = BufReader::new(Deadline { stream: stream.try_clone()?, until: until.clone() });
  let mut out = stream;
  loop {
    if stop.load(Ordering::SeqCst) {
      return Ok(());
    }
    until.set(Instant::now() + HEAD_TIMEOUT);
    let Some((line, headers)) = read_head(&mut reader)? else { return Ok(()) };
    let close = headers.iter().any(|(k, v)| k.eq_ignore_ascii_case("connection") && v.eq_ignore_ascii_case("close"));
    let mut reply = route(&line, &headers, snapshot, token);
    // Con el token correcto pero desde otra IP que la que ya se quedo con la
    // ventana: no autorizado.
    if !matches!(reply, Reply::Text { status: 401 | 400, .. }) {
      match admit(&conn.served, conn.peer) {
        (false, _) => reply = plain(401),
        (true, true) => (conn.notify)(Change::Peer),
        (true, false) => {}
      }
    }
    let is_music = matches!(&reply, Reply::File { content_type: "application/octet-stream", .. });
    if !matches!(reply, Reply::Text { status: 401 | 400, .. }) {
      conn.activity.touch();
    }
    // Un pedido con cuerpo que no se leyo entero deja la conexion en un
    // estado desconocido: se cierra despues de contestar.
    let mut close = close;
    let reply = match reply {
      Reply::Check { len } => {
        until.set(Instant::now() + IO_TIMEOUT);
        let body = sync_upload::read_small(&mut reader, len, MAX_CHECK_BODY)?;
        match (serde_json::from_slice::<serde_json::Value>(&body), &snapshot.upload) {
          (Ok(v), Some(upload)) => {
            let hashes: Vec<String> = v["hashes"].as_array().into_iter().flatten().filter_map(|h| h.as_str().map(str::to_string)).collect();
            let sizes: HashMap<String, u64> =
              v["sizes"].as_object().into_iter().flatten().filter_map(|(h, s)| Some((h.clone(), s.as_u64()?))).collect();
            json_reply(200, serde_json::json!({"missing": upload.missing(&hashes, &sizes)}))
          }
          _ => plain(400),
        }
      }
      Reply::Put { hash, name, dir, size, offset, len } => {
        let Some(upload) = &snapshot.upload else { return Ok(()) };
        let _busy = Busy::new(&conn.activity);
        let mut last = Instant::now();
        // El cuerpo no tiene el plazo del encabezado: cada bloque tiene
        // `IO_TIMEOUT` para llegar.
        until.set(Instant::now() + IO_TIMEOUT);
        let bump = until.clone();
        let result = upload.receive_in(dir.as_deref(), &hash, &name, size, offset, len, &mut (&mut reader).take(len), |n| {
          bump.set(Instant::now() + IO_TIMEOUT);
          conn.activity.touch();
          conn.served.lock().unwrap_or_else(|e| e.into_inner()).received_bytes += n;
          if last.elapsed() >= PROGRESS_EVERY {
            (conn.notify)(Change::Progress);
            last = Instant::now();
          }
        });
        if result.is_err() {
          close = true;
        }
        match result {
          Ok(Outcome::Partial(at)) => json_reply(200, serde_json::json!({"offset": at})),
          Ok(Outcome::Done(file)) => {
            conn.served.lock().unwrap_or_else(|e| e.into_inner()).received += 1;
            (conn.notify)(Change::Received);
            json_reply(201, serde_json::json!({"file": file}))
          }
          Err(UploadError::Have) => json_reply(409, serde_json::json!({"have": true})),
          Err(UploadError::Offset(at)) => json_reply(409, serde_json::json!({"offset": at})),
          Err(UploadError::TooBig) => plain(413),
          Err(UploadError::BadName | UploadError::BadDir) => plain(400),
          Err(UploadError::Mismatch) => plain(422),
          // Corte a mitad: lo que llego queda para retomar.
          Err(UploadError::Io(e)) => return Err(e),
        }
      }
      Reply::Meta { len } => {
        until.set(Instant::now() + IO_TIMEOUT);
        let body = sync_upload::read_small(&mut reader, len, MAX_META_BODY)?;
        match (serde_json::from_slice::<serde_json::Value>(&body), &snapshot.meta) {
          (Ok(serde_json::Value::Object(params)), Some(gate)) => match gate.call(params) {
            Ok(v) => json_reply(200, v),
            Err(e) => json_reply(422, serde_json::json!({"error": e})),
          },
          _ => plain(400),
        }
      }
      Reply::Plays { len } => {
        until.set(Instant::now() + IO_TIMEOUT);
        let body = sync_upload::read_small(&mut reader, len, MAX_PLAYS_BODY)?;
        match (crate::history::Exchange::parse(&body), &snapshot.plays) {
          (Some(req), Some(gate)) => match gate.exchange(req) {
            Ok(v) => json_reply(200, v),
            Err(e) => json_reply(422, serde_json::json!({"error": e})),
          },
          _ => plain(400),
        }
      }
      Reply::Tags { len } => {
        until.set(Instant::now() + IO_TIMEOUT);
        let body = sync_upload::read_small(&mut reader, len, MAX_TAGS_BODY)?;
        match serde_json::from_slice::<Vec<ketai_core::identity::TagEdit>>(&body) {
          Ok(edits) => json_reply(200, apply_tags(snapshot, &edits)),
          Err(_) => plain(400),
        }
      }
      Reply::PutImage { hash, len } => {
        until.set(Instant::now() + IO_TIMEOUT);
        let body = sync_upload::read_small(&mut reader, len, MAX_IMAGE_BODY)?;
        match &snapshot.images_in {
          Some(dir) if ketai_core::sync::hash_bytes(&body) == hash && image::load_from_memory(&body).is_ok() => {
            match save_image(dir, &hash, &body) {
              Ok(()) => json_reply(201, serde_json::json!({})),
              Err(e) => return Err(e),
            }
          }
          _ => {
            close = true;
            plain(422)
          }
        }
      }
      other => other,
    };
    match reply {
      Reply::Check { .. } | Reply::Put { .. } | Reply::Meta { .. } | Reply::Plays { .. } | Reply::Tags { .. } | Reply::PutImage { .. } => unreachable!("handled above"),
      Reply::Text { status, content_type, body } => {
        write!(
          out,
          "HTTP/1.1 {status} {}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n\r\n",
          status_text(status),
          body.len()
        )?;
        out.write_all(body.as_bytes())?;
        if status == 401 || status == 400 {
          out.flush()?;
          return Ok(());
        }
      }
      Reply::File { path, content_type } => match File::open(&path).and_then(|f| Ok((f.metadata()?.len(), f))) {
        Ok((len, mut file)) => {
          let _busy = Busy::new(&conn.activity);
          match range_start(&headers) {
            // Retomar una descarga cortada desde el byte que ya tiene.
            Some(from) if from >= len => {
              write!(out, "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{len}\r\nContent-Length: 0\r\n\r\n")?;
              out.flush()?;
              continue;
            }
            Some(from) => {
              file.seek(io::SeekFrom::Start(from))?;
              write!(
                out,
                "HTTP/1.1 206 Partial Content\r\nContent-Type: {content_type}\r\nContent-Range: bytes {from}-{}/{len}\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\n\r\n",
                len - 1,
                len - from
              )?;
            }
            None => write!(out, "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {len}\r\nAccept-Ranges: bytes\r\n\r\n")?,
          }
          // Se corta si se cierra la ventana a mitad de un archivo.
          let mut buf = vec![0u8; 64 * 1024];
          let mut last = Instant::now();
          loop {
            if stop.load(Ordering::SeqCst) {
              return Ok(());
            }
            let n = file.read(&mut buf)?;
            if n == 0 {
              break;
            }
            out.write_all(&buf[..n])?;
            conn.activity.touch();
            conn.served.lock().unwrap_or_else(|e| e.into_inner()).bytes += n as u64;
            if last.elapsed() >= PROGRESS_EVERY {
              (conn.notify)(Change::Progress);
              last = Instant::now();
            }
          }
          if is_music {
            conn.served.lock().unwrap_or_else(|e| e.into_inner()).files += 1;
          }
          (conn.notify)(Change::Progress);
        }
        Err(_) => {
          let body = "Not Found\n";
          write!(out, "HTTP/1.1 404 Not Found\r\nContent-Type: text/plain\r\nContent-Length: {}\r\n\r\n{body}", body.len())?;
        }
      },
    }
    out.flush()?;
    if close {
      return Ok(());
    }
  }
}

/// Guarda una imagen recibida (ya verificada) sin dejarla a medias.
fn save_image(dir: &std::path::Path, hash: &str, body: &[u8]) -> io::Result<()> {
  let target = crate::playlists::received_image(dir, hash);
  if let Some(parent) = target.parent() {
    std::fs::create_dir_all(parent)?;
  }
  let tmp = target.with_extension("part");
  std::fs::write(&tmp, body)?;
  std::fs::rename(&tmp, &target)
}

/// Linea del pedido y encabezados.
type Head = (String, Vec<(String, String)>);

/// Lee el encabezado de un pedido; None si la conexion se cerro.
fn read_head(reader: &mut impl BufRead) -> io::Result<Option<Head>> {
  let mut total = 0;
  let mut next = |reader: &mut dyn BufRead| -> io::Result<Option<String>> {
    let mut line = String::new();
    let n = reader.take((MAX_HEAD - total.min(MAX_HEAD)) as u64 + 1).read_line(&mut line)?;
    total += n;
    if total > MAX_HEAD {
      return Err(io::Error::new(io::ErrorKind::InvalidData, "request head too long"));
    }
    Ok((n > 0).then(|| line.trim_end_matches(['\r', '\n']).to_string()))
  };
  let Some(request) = next(reader)? else { return Ok(None) };
  let mut headers = Vec::new();
  while let Some(line) = next(reader)? {
    if line.is_empty() {
      return Ok(Some((request, headers)));
    }
    if let Some((k, v)) = line.split_once(':') {
      headers.push((k.trim().to_string(), v.trim().to_string()));
    }
  }
  Ok(None)
}

#[cfg(test)]
mod tests {
  use super::*;
  use std::net::{Ipv4Addr, Ipv6Addr};

  const TOKEN: &str = "ab12";

  fn snapshot(dir: &std::path::Path) -> Snapshot {
    let audio = dir.join("a.ogg");
    std::fs::write(&audio, b"AUDIO").unwrap();
    let mut files = HashMap::new();
    files.insert("aa11".to_string(), (audio, None));
    let images = HashMap::from([("cc22".to_string(), dir.join("cover.jpg"))]);
    Snapshot::new(Catalog { manifest_json: "{\"version\":1}".into(), files, images })
  }

  fn auth() -> Vec<(String, String)> {
    vec![("Authorization".into(), format!("Bearer {TOKEN}"))]
  }

  fn tmp(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("ketai-sync-http-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
  }

  #[test]
  fn a_phone_tag_edit_is_applied_to_the_pc_file_and_read_back() {
    use ketai_core::identity::{TagEdit, Tags, audio_id};
    let d = tmp("tags");
    let song = d.join("s.mp3");
    std::fs::copy(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ketai-core/tests/fixtures/tagged_cover.mp3"), &song).unwrap();
    let mut s = snapshot(&d);
    s.catalog.get_mut().unwrap().files.insert("bb33".into(), (song.clone(), None));
    let len = |n: u64| [auth(), vec![("Content-Length".into(), n.to_string())]].concat();
    assert_eq!(route("POST /tags HTTP/1.1", &len(9), &s, TOKEN), Reply::Tags { len: 9 });
    assert_eq!(route("POST /tags HTTP/1.1", &len(MAX_TAGS_BODY + 1), &s, TOKEN), plain(413));
    let base = Tags::read(&song).unwrap();
    let edit = TagEdit { hash: "bb33".into(), audio_id: audio_id(&song).unwrap(), base: base.clone(), tags: Tags { title: Some("From phone".into()), ..base }, at: i64::MAX };
    let other = TagEdit { hash: "ff00".into(), ..edit.clone() };
    let out = apply_tags(&s, &[edit, other]);
    assert_eq!(out, serde_json::json!({"applied": ["bb33"], "missing": ["ff00"]}));
    let Reply::Text { body, .. } = route("GET /tags/bb33 HTTP/1.1", &auth(), &s, TOKEN) else { panic!("tags reply") };
    assert_eq!(serde_json::from_str::<Tags>(&body).unwrap().title.as_deref(), Some("From phone"));
    let _ = std::fs::remove_dir_all(d);
  }

  #[test]
  fn every_request_needs_the_token() {
    let d = tmp("token");
    let s = snapshot(&d);
    assert_eq!(route("GET /manifest HTTP/1.1", &[], &s, TOKEN), plain(401));
    let wrong = vec![("authorization".to_string(), "Bearer ab13".to_string())];
    assert_eq!(route("GET /manifest HTTP/1.1", &wrong, &s, TOKEN), plain(401));
    let _ = std::fs::remove_dir_all(d);
  }

  #[test]
  fn each_manifest_request_sees_edits_made_with_the_window_open() {
    let d = tmp("refresh");
    let mut s = snapshot(&d);
    // La cancion se edito en la PC despues de abrir la ventana: otro hash.
    let edited = d.join("a.ogg");
    s.refresh = Some(Box::new(move || {
      Some(Catalog { manifest_json: "{\"version\":2}".into(), files: HashMap::from([("dd44".to_string(), (edited.clone(), None))]), images: HashMap::new() })
    }));
    match route("GET /manifest HTTP/1.1", &auth(), &s, TOKEN) {
      Reply::Text { body, .. } => assert_eq!(body, "{\"version\":2}"),
      other => panic!("{other:?}"),
    }
    // Los archivos se sirven por el hash nuevo, ya no por el viejo.
    assert_eq!(route("GET /music/dd44 HTTP/1.1", &auth(), &s, TOKEN), Reply::File { path: d.join("a.ogg"), content_type: "application/octet-stream" });
    assert_eq!(route("GET /music/aa11 HTTP/1.1", &auth(), &s, TOKEN), plain(404));
  }

  #[test]
  fn a_failed_refresh_keeps_the_last_manifest() {
    let d = tmp("refresh-fail");
    let mut s = snapshot(&d);
    s.refresh = Some(Box::new(|| None));
    match route("GET /manifest HTTP/1.1", &auth(), &s, TOKEN) {
      Reply::Text { body, .. } => assert_eq!(body, "{\"version\":1}"),
      other => panic!("{other:?}"),
    }
    assert!(matches!(route("GET /music/aa11 HTTP/1.1", &auth(), &s, TOKEN), Reply::File { .. }));
  }

  #[test]
  fn serves_manifest_and_files_by_hash_only() {
    let d = tmp("routes");
    let s = snapshot(&d);
    assert!(matches!(route("GET /manifest HTTP/1.1", &auth(), &s, TOKEN), Reply::Text { status: 200, .. }));
    assert_eq!(
      route("GET /music/aa11 HTTP/1.1", &auth(), &s, TOKEN),
      Reply::File { path: d.join("a.ogg"), content_type: "application/octet-stream" }
    );
    assert_eq!(route("GET /image/cc22 HTTP/1.1", &auth(), &s, TOKEN), Reply::File { path: d.join("cover.jpg"), content_type: "image/jpeg" });
    // Hash desconocido, sin letra, rutas inventadas o con ../: nada.
    for target in ["/image/ff00", "/image/../x", "/music/ff00", "/lyrics/aa11", "/music/../../etc/passwd", "/music/aa11/x", "/etc/passwd", "/"] {
      assert_eq!(route(&format!("GET {target} HTTP/1.1"), &auth(), &s, TOKEN), plain(404), "{target}");
    }
    assert_eq!(route("POST /manifest HTTP/1.1", &auth(), &s, TOKEN), plain(405));
    let _ = std::fs::remove_dir_all(d);
  }

  #[test]
  fn only_local_network_addresses_are_served() {
    for ip in ["192.168.1.5", "10.0.0.2", "172.16.4.1", "169.254.1.1", "127.0.0.1"] {
      assert!(is_lan(ip.parse().unwrap()), "{ip}");
    }
    for ip in ["8.8.8.8", "100.64.0.1", "2001:db8::1"] {
      assert!(!is_lan(ip.parse().unwrap()), "{ip}");
    }
    assert!(is_lan(IpAddr::V6(Ipv6Addr::LOCALHOST)));
    assert!(is_lan(IpAddr::V6(Ipv4Addr::new(192, 168, 0, 9).to_ipv6_mapped())));
    assert!(is_lan("fe80::1".parse().unwrap()));
  }

  #[test]
  fn end_to_end_download_and_close() {
    let d = tmp("e2e");
    let (tx, rx) = std::sync::mpsc::channel();
    let notify: Notify = Arc::new(move |c| {
      let _ = tx.send(c);
    });
    let pairing = start("127.0.0.1:0".parse().unwrap(), snapshot(&d), Duration::from_secs(30), notify).unwrap();
    let get = |path: &str, token: &str| -> String {
      let mut s = TcpStream::connect(("127.0.0.1", pairing.port)).unwrap();
      write!(s, "GET {path} HTTP/1.1\r\nAuthorization: Bearer {token}\r\nConnection: close\r\n\r\n").unwrap();
      let mut out = String::new();
      s.read_to_string(&mut out).unwrap();
      out
    };
    let ok = get("/music/aa11", &pairing.token);
    assert!(ok.starts_with("HTTP/1.1 200 OK\r\n"), "{ok}");
    assert!(ok.ends_with("\r\n\r\nAUDIO"), "{ok}");
    assert!(get("/manifest", "nope").starts_with("HTTP/1.1 401"));
    assert_eq!(pairing.served(), Served { peer: Some("127.0.0.1".parse().unwrap()), files: 1, bytes: 5, ..Served::default() });
    let port = pairing.port;
    drop(pairing);
    // Cerrada: el puerto deja de aceptar y se avisa.
    thread::sleep(Duration::from_millis(400));
    assert!(TcpStream::connect(("127.0.0.1", port)).is_err());
    let changes: Vec<Change> = rx.try_iter().collect();
    assert_eq!(changes, [Change::Peer, Change::Progress, Change::Closed]);
    let _ = std::fs::remove_dir_all(d);
  }

  /// Pedido GET con el token; devuelve la respuesta entera.
  fn get_with(port: u16, path: &str, token: &str, extra: &str) -> Vec<u8> {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(s, "GET {path} HTTP/1.1\r\nAuthorization: Bearer {token}\r\n{extra}Connection: close\r\n\r\n").unwrap();
    let mut out = Vec::new();
    s.read_to_end(&mut out).unwrap();
    out
  }

  #[test]
  fn the_window_stays_open_while_the_phone_keeps_asking() {
    let d = tmp("idle");
    let pairing = start("127.0.0.1:0".parse().unwrap(), snapshot(&d), Duration::from_millis(800), Arc::new(|_| {})).unwrap();
    // Pidiendo cada 300 ms durante 2 s (mas que el plazo): sigue abierta.
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(2) {
      assert!(String::from_utf8_lossy(&get_with(pairing.port, "/manifest", &pairing.token, "")).starts_with("HTTP/1.1 200"));
      thread::sleep(Duration::from_millis(300));
    }
    assert!(pairing.is_open());
    // Sin pedidos durante el plazo: se cierra.
    thread::sleep(Duration::from_millis(1500));
    assert!(!pairing.is_open());
    assert!(TcpStream::connect(("127.0.0.1", pairing.port)).is_err());
    let _ = std::fs::remove_dir_all(d);
  }

  #[test]
  fn a_cut_song_resumes_from_its_byte_offset() {
    let d = tmp("range");
    let pairing = start("127.0.0.1:0".parse().unwrap(), snapshot(&d), Duration::from_secs(30), Arc::new(|_| {})).unwrap();
    let out = get_with(pairing.port, "/music/aa11", &pairing.token, "Range: bytes=2-\r\n");
    let text = String::from_utf8_lossy(&out);
    assert!(text.starts_with("HTTP/1.1 206 Partial Content\r\n"), "{text}");
    assert!(text.contains("Content-Range: bytes 2-4/5\r\n"), "{text}");
    assert!(text.contains("Content-Length: 3\r\n"), "{text}");
    assert!(text.ends_with("\r\n\r\nDIO"), "{text}");
    // Desde el final o mas alla: 416.
    let past = get_with(pairing.port, "/music/aa11", &pairing.token, "Range: bytes=5-\r\n");
    assert!(String::from_utf8_lossy(&past).starts_with("HTTP/1.1 416"), "{}", String::from_utf8_lossy(&past));
    // Sin Range: el archivo entero, como siempre.
    assert!(String::from_utf8_lossy(&get_with(pairing.port, "/music/aa11", &pairing.token, "")).ends_with("AUDIO"));
    let _ = std::fs::remove_dir_all(d);
  }

  #[test]
  fn the_first_ip_with_the_token_keeps_the_window() {
    let served = Mutex::new(Served::default());
    let (phone, other): (IpAddr, IpAddr) = ("192.168.1.7".parse().unwrap(), "192.168.1.8".parse().unwrap());
    assert_eq!(admit(&served, phone), (true, true));
    assert_eq!(admit(&served, phone), (true, false));
    assert_eq!(admit(&served, other), (false, false));
  }

  #[test]
  fn a_slow_request_head_is_cut() {
    let d = tmp("slow");
    let pairing = start("127.0.0.1:0".parse().unwrap(), snapshot(&d), Duration::from_secs(60), Arc::new(|_| {})).unwrap();
    let mut s = TcpStream::connect(("127.0.0.1", pairing.port)).unwrap();
    let started = Instant::now();
    // Un byte cada 2 s nunca completa el encabezado: se corta a los 10 s.
    let mut closed = false;
    while started.elapsed() < Duration::from_secs(16) {
      if s.write_all(b"G").is_err() {
        closed = true;
        break;
      }
      thread::sleep(Duration::from_secs(2));
    }
    assert!(closed, "the connection should be closed after HEAD_TIMEOUT");
    assert!(started.elapsed() >= HEAD_TIMEOUT);
    let _ = std::fs::remove_dir_all(d);
  }

  #[test]
  fn a_failed_connection_frees_its_slot() {
    let active = Arc::new(AtomicUsize::new(0));
    let slot = Slot::take(&active);
    assert_eq!(active.load(Ordering::SeqCst), 1);
    let _ = thread::spawn(move || {
      let _slot = slot;
      panic!("connection thread failed");
    })
    .join();
    assert_eq!(active.load(Ordering::SeqCst), 0);
  }

  #[test]
  fn the_phone_uploads_a_song_over_http() {
    let d = tmp("upload");
    let inbox = d.join("mobile");
    std::fs::create_dir_all(&inbox).unwrap();
    let mut snap = snapshot(&d);
    let hash = ketai_core::sync::hash_bytes(b"PHONE");
    snap.upload = Some(Upload::new(inbox.clone(), std::collections::HashSet::from(["aa11".to_string()])));
    let pairing = start("127.0.0.1:0".parse().unwrap(), snap, Duration::from_secs(30), Arc::new(|_| {})).unwrap();
    let send = |req: String, body: &[u8]| -> String {
      let mut s = TcpStream::connect(("127.0.0.1", pairing.port)).unwrap();
      s.write_all(req.as_bytes()).unwrap();
      s.write_all(body).unwrap();
      let mut out = String::new();
      s.read_to_string(&mut out).unwrap();
      out
    };
    let t = &pairing.token;
    let check = format!("{{\"hashes\":[\"aa11\",\"{hash}\"]}}");
    let out = send(format!("POST /upload/check HTTP/1.1\r\nAuthorization: Bearer {t}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", check.len()), check.as_bytes());
    assert!(out.ends_with(&format!("{{\"missing\":[\"{hash}\"]}}")), "{out}");
    let put = |off: u64, body: &[u8]| send(format!("PUT /upload/{hash}?name=Mi%20cancion.ogg&size=5 HTTP/1.1\r\nAuthorization: Bearer {t}\r\nUpload-Offset: {off}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()), body);
    assert!(put(0, b"PH").contains("{\"offset\":2}"));
    assert!(send(format!("GET /upload/{hash} HTTP/1.1\r\nAuthorization: Bearer {t}\r\nConnection: close\r\n\r\n"), b"").contains("\"offset\":2"));
    let done = put(2, b"ONE");
    assert!(done.starts_with("HTTP/1.1 201"), "{done}");
    assert_eq!(std::fs::read(inbox.join("Mi cancion.ogg")).unwrap(), b"PHONE");
    assert!(put(0, b"PHONE").starts_with("HTTP/1.1 409"));
    // Sin token no se escribe nada.
    assert!(send(format!("PUT /upload/{hash}?name=x.ogg&size=5 HTTP/1.1\r\nContent-Length: 5\r\n\r\n"), b"PHONE").starts_with("HTTP/1.1 401"));
    assert_eq!(pairing.served().received, 1);
    let _ = std::fs::remove_dir_all(d);
  }

  #[test]
  fn the_phone_uploads_into_a_folder_over_http() {
    let d = tmp("upload-dir");
    let inbox = d.join("mobile");
    std::fs::create_dir_all(&inbox).unwrap();
    let mut snap = snapshot(&d);
    snap.upload = Some(Upload::new(inbox.clone(), std::collections::HashSet::new()));
    let pairing = start("127.0.0.1:0".parse().unwrap(), snap, Duration::from_secs(30), Arc::new(|_| {})).unwrap();
    let send = |req: String, body: &[u8]| -> String {
      let mut s = TcpStream::connect(("127.0.0.1", pairing.port)).unwrap();
      s.write_all(req.as_bytes()).unwrap();
      s.write_all(body).unwrap();
      let mut out = String::new();
      s.read_to_string(&mut out).unwrap();
      out
    };
    let t = &pairing.token;
    let hash = ketai_core::sync::hash_bytes(b"PHONE");
    let put = |query: &str| send(format!("PUT /upload/{hash}?name=a.ogg&size=5{query} HTTP/1.1\r\nAuthorization: Bearer {t}\r\nUpload-Offset: 0\r\nContent-Length: 5\r\nConnection: close\r\n\r\n"), b"PHONE");
    // `..` en la carpeta: 400 y nada escrito.
    assert!(put("&dir=..%2Fx").starts_with("HTTP/1.1 400"));
    assert!(!d.join("x").exists());
    let done = put("&dir=kpop%2FJapanese");
    assert!(done.starts_with("HTTP/1.1 201") && done.contains("kpop/Japanese/a.ogg"), "{done}");
    assert_eq!(std::fs::read(inbox.join("kpop/Japanese/a.ogg")).unwrap(), b"PHONE");
    let _ = std::fs::remove_dir_all(d);
  }

  #[test]
  fn meta_and_images_are_only_received_when_enabled_and_bounded() {
    let d = tmp("meta-routes");
    let mut s = snapshot(&d);
    let len = |n: u64| vec![("Authorization".to_string(), format!("Bearer {TOKEN}")), ("Content-Length".to_string(), n.to_string())];
    // Sin destino (ventana sin playlists o sin carpeta de imagenes): 404.
    assert_eq!(route("POST /meta HTTP/1.1", &len(2), &s, TOKEN), plain(404));
    assert_eq!(route("PUT /image/ab12 HTTP/1.1", &len(2), &s, TOKEN), plain(404));
    s.images_in = Some(d.clone());
    assert_eq!(route("PUT /image/ab12 HTTP/1.1", &len(3), &s, TOKEN), Reply::PutImage { hash: "ab12".into(), len: 3 });
    assert_eq!(route("PUT /image/AB12 HTTP/1.1", &len(3), &s, TOKEN), plain(405), "upper-case hashes are refused");
    assert_eq!(route("PUT /image/ab12 HTTP/1.1", &len(MAX_IMAGE_BODY + 1), &s, TOKEN), plain(413));
    assert_eq!(route("PUT /image/ab12 HTTP/1.1", &auth(), &s, TOKEN), plain(411));
    assert_eq!(route("PUT /image/ab12 HTTP/1.1", &[], &s, TOKEN), plain(401));
    let _ = std::fs::remove_dir_all(d);
  }

  #[test]
  fn a_playlist_image_is_kept_only_if_it_is_an_image_with_that_hash() {
    let d = tmp("image-up");
    let mut snap = snapshot(&d);
    snap.images_in = Some(d.clone());
    let pairing = start("127.0.0.1:0".parse().unwrap(), snap, Duration::from_secs(30), Arc::new(|_| {})).unwrap();
    let mut png = Vec::new();
    image::RgbImage::new(2, 2).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    let put = |hash: &str, body: &[u8]| {
      let mut s = TcpStream::connect(("127.0.0.1", pairing.port)).unwrap();
      write!(s, "PUT /image/{hash} HTTP/1.1\r\nAuthorization: Bearer {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", pairing.token, body.len()).unwrap();
      s.write_all(body).unwrap();
      let mut out = String::new();
      s.read_to_string(&mut out).unwrap();
      out
    };
    let h = ketai_core::sync::hash_bytes(&png);
    assert!(put(&h, &png).starts_with("HTTP/1.1 201"));
    assert_eq!(std::fs::read(crate::playlists::received_image(&d, &h)).unwrap(), png);
    let text = b"not an image";
    let th = ketai_core::sync::hash_bytes(text);
    assert!(put(&th, text).starts_with("HTTP/1.1 422"));
    assert!(put(&ketai_core::sync::hash_bytes(b"x"), &png).starts_with("HTTP/1.1 422"), "wrong hash");
    assert!(!crate::playlists::received_image(&d, &th).exists());
    let _ = std::fs::remove_dir_all(d);
  }

  #[test]
  fn plays_are_only_received_when_enabled_and_bounded() {
    let d = tmp("plays-routes");
    let mut s = snapshot(&d);
    let len = |n: u64| vec![("Authorization".to_string(), format!("Bearer {TOKEN}")), ("Content-Length".to_string(), n.to_string())];
    assert_eq!(route("POST /plays HTTP/1.1", &len(2), &s, TOKEN), plain(404));
    s.plays = Some(crate::history::spawn_with(None, || crate::store::Store::open(std::path::Path::new(":memory:")).unwrap()));
    assert_eq!(route("POST /plays HTTP/1.1", &len(2), &s, TOKEN), Reply::Plays { len: 2 });
    assert_eq!(route("POST /plays HTTP/1.1", &len(MAX_PLAYS_BODY + 1), &s, TOKEN), plain(413));
    assert_eq!(route("POST /plays HTTP/1.1", &auth(), &s, TOKEN), plain(411));
    assert_eq!(route("POST /plays HTTP/1.1", &[], &s, TOKEN), plain(401));
    assert_eq!(route("GET /plays HTTP/1.1", &auth(), &s, TOKEN), plain(404));
    // Lo de siempre no cambia.
    assert!(matches!(route("GET /manifest HTTP/1.1", &auth(), &s, TOKEN), Reply::Text { status: 200, .. }));
    assert_eq!(route("POST /meta HTTP/1.1", &len(2), &s, TOKEN), plain(404));
    let _ = std::fs::remove_dir_all(d);
  }

  #[test]
  fn post_plays_merges_the_phones_and_answers_with_the_pcs_by_pages() {
    let d = tmp("plays-e2e");
    let mut snap = snapshot(&d);
    let gate = crate::history::spawn_with(Some(d.join("history.db")), || crate::store::Store::open(std::path::Path::new(":memory:")).unwrap());
    let pc = |name: &str| ketai_core::history::NewPlay {
      song_hash: None,
      file_name: name.into(),
      title: None,
      artist: None,
      started_at: 5,
      tz_offset_min: Some(-180),
      listened_ms: 1000,
      duration_ms: Some(2000),
      ending: ketai_core::history::Ending::Skipped,
      context_kind: None,
      context_id: None,
    };
    for n in ["one.ogg", "two.ogg", "three.ogg"] {
      gate.record(None, pc(n));
    }
    snap.plays = Some(gate);
    let pairing = start("127.0.0.1:0".parse().unwrap(), snap, Duration::from_secs(30), Arc::new(|_| {})).unwrap();
    let call = |method: &str, path: &str, token: &str, body: &str| -> (String, String) {
      let mut s = TcpStream::connect(("127.0.0.1", pairing.port)).unwrap();
      write!(s, "{method} {path} HTTP/1.1\r\nAuthorization: Bearer {token}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
      let mut out = String::new();
      s.read_to_string(&mut out).unwrap();
      let (head, body) = out.split_once("\r\n\r\n").unwrap();
      (head.lines().next().unwrap().to_string(), body.to_string())
    };
    let phone_play = serde_json::json!({"id": "phone:1", "device": "phone", "song_hash": "ab", "file_name": "p.ogg", "title": "P", "artist": null,
      "started_at": 9, "tz_offset_min": 60, "listened_ms": 30, "duration_ms": 100, "ending": "completed", "context_kind": null, "context_id": null});
    let body = serde_json::json!({"device": "phone", "after": 0, "limit": 2, "plays": [phone_play]}).to_string();
    let (status, text) = call("POST", "/plays", &pairing.token, &body);
    assert_eq!(status, "HTTP/1.1 200 OK");
    let first: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!((first["merged"].as_u64(), first["more"].as_bool()), (Some(1), Some(true)));
    let names = |v: &serde_json::Value| v["plays"].as_array().unwrap().iter().map(|p| p["file_name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(names(&first), ["one.ogg", "two.ogg"]);
    assert_eq!(first["plays"][0]["tz_offset_min"], -180);
    assert_eq!(first["plays"][0]["ending"], "skipped");
    let body = serde_json::json!({"device": "phone", "after": first["cursor"], "limit": 2, "plays": [phone_play]}).to_string();
    let (_, text) = call("POST", "/plays", &pairing.token, &body);
    let second: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!((names(&second), second["merged"].as_u64(), second["more"].as_bool()), (vec!["three.ogg".to_string()], Some(0), Some(false)));
    // Cuerpo mal formado, sin permiso, y lo de siempre sigue igual.
    assert_eq!(call("POST", "/plays", &pairing.token, "{\"device\":1}").0, "HTTP/1.1 400 Bad Request");
    assert_eq!(call("POST", "/plays", &pairing.token, "not json").0, "HTTP/1.1 400 Bad Request");
    assert_eq!(call("POST", "/plays", "wrong", &body).0, "HTTP/1.1 401 Unauthorized");
    let (status, manifest) = call("GET", "/manifest", &pairing.token, "");
    assert_eq!((status.as_str(), manifest.as_str()), ("HTTP/1.1 200 OK", "{\"version\":1}"));
    let _ = std::fs::remove_dir_all(d);
  }

  #[test]
  fn tokens_are_long_and_different() {
    let (a, b) = (new_token().unwrap(), new_token().unwrap());
    assert_eq!(a.len(), 64);
    assert_ne!(a, b);
  }
}
