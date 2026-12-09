//! Metodos `playlist.*` y el evento `playlist.changed`.
//!
//! Metodos `favorites.set` y `track.playlists`.
//!
//! Las playlists viven en la base (`store`), que manda. En la carpeta de
//! playlists (ver `dir`) ketai escribe una copia `.m3u8` de cada una, para
//! usarlas con otros reproductores. Un archivo nuevo en la carpeta se
//! importa; uno conocido que se edita a mano se reescribe desde la base.
//! Todo lo hace un unico thread, que procesa las operaciones en el orden en
//! que llegan; el loop central solo recibe el resultado.

use std::{
  collections::{HashMap, HashSet},
  fs,
  io,
  path::{Path, PathBuf},
  sync::mpsc::{self, Sender},
  thread,
};

use ketai_core::{
  collage, metadata, playlist,
  queue::Track,
  sync::{hash_bytes, hash_file},
  sync_meta::{Kind, Meta, MetaGroup, MetaPlaylist, Side, Tomb, merge},
};
use ketai_protocol::{ErrorReply, Request, codes};
use serde_json::{Map, Value, json};

use crate::{
  player::{self, TrackIds},
  server::{ClientId, Message},
  session,
  store::{FAVORITES, GroupError, Store},
};

const PLAYLIST_NOT_FOUND: i64 = 1005;
const PLAYLIST_EXISTS: i64 = 1008;
const GROUP_NOT_FOUND: i64 = 1014;
const ALREADY_IN_PLAYLIST: i64 = 1009;
const INDEX_OUT_OF_RANGE: i64 = 1002;

/// Carpeta de playlists: `[playlists] dir` de config.toml o, si no esta,
/// `XDG_MUSIC_DIR/playlists`. Se resuelve en cada operacion, asi un cambio en
/// config.toml se aplica sin reiniciar el daemon.
pub fn dir() -> Option<PathBuf> {
  configured().or_else(|| music_dir().map(|m| m.join("playlists")))
}

pub(crate) fn home() -> Option<PathBuf> {
  std::env::var_os("HOME").filter(|h| !h.is_empty()).map(PathBuf::from)
}

/// `~` al principio es la carpeta del usuario.
pub(crate) fn expand(path: &str) -> Option<PathBuf> {
  match path.strip_prefix('~') {
    Some(rest) => Some(home()?.join(rest.trim_start_matches('/'))),
    None => Some(PathBuf::from(path)),
  }
}

pub(crate) fn config_dir() -> Option<PathBuf> {
  std::env::var_os("XDG_CONFIG_HOME")
    .map(PathBuf::from)
    .filter(|p| p.is_absolute())
    .or_else(|| home().map(|h| h.join(".config")))
}

/// Ultimo problema con config.toml que se registro (para no repetirlo en
/// cada operacion).
static CONFIG_PROBLEM: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

fn report(problem: Option<String>) {
  let mut last = CONFIG_PROBLEM.lock().unwrap_or_else(|e| e.into_inner());
  if *last != problem {
    if let Some(p) = &problem {
      eprintln!("ketaid: config.toml: {p}; playlists use the default folder");
    }
    *last = problem;
  }
}

/// Carpeta de `[playlists] dir`, si config.toml la define y es valida.
fn configured() -> Option<PathBuf> {
  let path = config_dir()?.join("ketai").join("config.toml");
  let text = std::fs::read_to_string(path).ok()?;
  let table: toml::Table = match text.parse() {
    Ok(t) => t,
    Err(e) => {
      report(Some(e.to_string().lines().next().unwrap_or("invalid toml").to_string()));
      return None;
    }
  };
  let Some(value) = table.get("playlists").and_then(|p| p.get("dir")) else {
    report(None);
    return None;
  };
  let dir = value.as_str().and_then(expand).filter(|p| p.is_absolute());
  report(if dir.is_none() { Some("playlists.dir must be an absolute path or start with ~".into()) } else { None });
  dir
}

/// `XDG_MUSIC_DIR` del entorno, de `user-dirs.dirs` o `~/music`.
pub(crate) fn music_dir() -> Option<PathBuf> {
  if let Some(m) = std::env::var_os("XDG_MUSIC_DIR").map(PathBuf::from).filter(|p| p.is_absolute()) {
    return Some(m);
  }
  let from_user_dirs = config_dir().and_then(|c| std::fs::read_to_string(c.join("user-dirs.dirs")).ok()).and_then(|text| {
    let line = text.lines().find(|l| l.trim_start().starts_with("XDG_MUSIC_DIR="))?;
    let value = line.split_once('=')?.1.trim().trim_matches('"');
    let value = match value.strip_prefix("$HOME") {
      Some(rest) => home()?.join(rest.trim_start_matches('/')),
      None => PathBuf::from(value),
    };
    value.is_absolute().then_some(value)
  });
  from_user_dirs.or_else(|| home().map(|h| h.join("music")))
}

struct Job {
  client: ClientId,
  request_id: u64,
  method: String,
  params: Map<String, Value>,
  /// URIs de la cola en el momento de la peticion (para `playlist.save`).
  queue_uris: Vec<String>,
  /// Respuesta directa (pedidos de `MetaGate`).
  reply: Option<Sender<Result<Value, String>>>,
}

/// Resultado de una operacion, para el loop central.
pub struct Done {
  pub client: ClientId,
  pub request_id: u64,
  pub result: Result<Value, ErrorReply>,
  /// Playlists modificadas, en orden (para `playlist.changed`).
  pub changed: Vec<String>,
  /// Pistas para la cola si fue un `playlist.load`, y si reemplaza.
  pub load: Option<(Vec<Track>, bool)>,
}

/// Cliente que no existe: los pedidos de la ventana de sync (la respuesta va
/// por su propio canal, no a un cliente).
const GATE_CLIENT: ClientId = ClientId::MAX;

/// Llega a los playlists desde la ventana de sync (otro thread) y espera la
/// respuesta.
#[derive(Clone)]
pub struct MetaGate {
  jobs: Sender<Job>,
}

impl MetaGate {
  /// `sync.meta` con estos parametros; error con el mensaje si falla.
  pub fn call(&self, params: Map<String, Value>) -> Result<Value, String> {
    let (tx, rx) = mpsc::channel();
    let job = Job { client: GATE_CLIENT, request_id: 0, method: "sync.meta".into(), params, queue_uris: Vec::new(), reply: Some(tx) };
    self.jobs.send(job).map_err(|_| "playlists are not available".to_string())?;
    rx.recv_timeout(std::time::Duration::from_secs(60)).map_err(|_| "playlists did not answer".to_string())?
  }
}

pub struct PlaylistService {
  jobs: Sender<Job>,
  /// Nombres para `playlist.changed` pendientes de publicar.
  changed: Vec<String>,
}

impl PlaylistService {
  pub fn new(tx: Sender<Message>, ids: TrackIds) -> Self {
    let (jobs, rx) = mpsc::channel::<Job>();
    thread::Builder::new()
      .name("ketai-playlists".into())
      .spawn(move || {
        let mut worker = Worker { ids, store: crate::store::open_default() };
        for job in rx {
          let reply = job.reply.clone();
          let done = worker.run(job);
          if let Some(reply) = reply {
            let _ = reply.send(done.result.clone().map_err(|e| e.message));
          }
          if tx.send(Message::Playlist(done)).is_err() {
            return;
          }
        }
      })
      .expect("spawn playlists thread");
    Self { jobs, changed: Vec::new() }
  }

  pub fn handles(method: &str) -> bool {
    method.starts_with("playlist.") || method.starts_with("group.") || method == "favorites.set" || method == "track.playlists"
  }

  /// Encola la operacion; la respuesta llega como `Message::Playlist`.
  pub fn submit(&self, client: ClientId, req: &Request, queue_uris: Vec<String>) {
    let _ = self.jobs.send(Job {
      client,
      request_id: req.id,
      method: req.method.clone(),
      params: req.params.clone(),
      queue_uris,
      reply: None,
    });
  }

  pub fn gate(&self) -> MetaGate {
    MetaGate { jobs: self.jobs.clone() }
  }

  pub fn note_changed(&mut self, names: Vec<String>) {
    self.changed.extend(names);
  }

  pub fn take_changed(&mut self) -> Vec<String> {
    std::mem::take(&mut self.changed)
  }
}

struct Worker {
  ids: TrackIds,
  /// Playlists y favoritos (`library.db`). Manda sobre los archivos.
  store: Store,
}

/// Error interno de una operacion.
type OpResult<T> = Result<T, ErrorReply>;

impl Worker {
  fn run(&mut self, job: Job) -> Done {
    let id = job.request_id;
    let mut changed = Vec::new();
    let mut load = None;
    let result = (|| -> OpResult<Value> {
      let dir = dir().ok_or_else(|| other(id, "no playlists folder: set HOME or [playlists] dir"))?;
      // La carpeta se crea si no existe.
      std::fs::create_dir_all(&dir).map_err(|e| other(id, format!("{}: {e}", dir.display())))?;
      let dir = dir.as_path();
      self.sync(id, dir)?;
      let p = Params { id, map: &job.params };
      match job.method.as_str() {
        "playlist.list" => {
          let items: Vec<Value> = self
            .store
            .playlists()
            .map_err(|e| other(id, e))?
            .into_iter()
            .map(|pl| {
              let mut v = json!({"name": pl.name, "count": pl.count, "uid": pl.uid, "group": pl.group, "changed_at": pl.changed_at});
              if pl.kind != "user" {
                v["kind"] = json!(pl.kind);
              }
              if let Some(image) = pl.image.and_then(|f| images_dir().map(|d| d.join(f))) {
                v["image"] = json!(image);
              }
              v
            })
            .collect();
          let groups: Vec<Value> = self
            .store
            .playlist_groups()
            .map_err(|e| other(id, e))?
            .into_iter()
            .map(|g| json!({"uid": g.uid, "name": g.name, "parent": g.parent}))
            .collect();
          Ok(json!({"playlists": items, "groups": groups}))
        }
        "group.list" => {
          let groups: Vec<Value> = self
            .store
            .playlist_groups()
            .map_err(|e| other(id, e))?
            .into_iter()
            .map(|g| json!({"uid": g.uid, "name": g.name, "parent": g.parent}))
            .collect();
          Ok(json!({"groups": groups}))
        }
        "group.create" => {
          let name = p.text("name")?;
          let parent = p.opt_text("parent")?;
          let uid = self.store.create_group(&name, parent.as_deref()).map_err(|e| group_error(id, e))?;
          changed.push(String::new());
          Ok(json!({"uid": uid}))
        }
        "group.rename" => {
          let uid = p.text("uid")?;
          let name = p.text("name")?;
          if !self.store.rename_group(&uid, &name).map_err(|e| other(id, e))? {
            return Err(group_error(id, GroupError::NotFound));
          }
          changed.push(String::new());
          Ok(json!({}))
        }
        "group.move" => {
          let uid = p.text("uid")?;
          let parent = p.opt_text("parent")?;
          self.store.move_group(&uid, parent.as_deref()).map_err(|e| group_error(id, e))?;
          changed.push(String::new());
          Ok(json!({}))
        }
        "group.delete" => {
          let uid = p.text("uid")?;
          self.store.delete_group(&uid).map_err(|e| group_error(id, e))?;
          changed.push(String::new());
          Ok(json!({}))
        }
        "playlist.set_group" => {
          let name = p.name("name")?;
          let group = p.opt_text("group")?;
          if !self.store.set_playlist_group(&name, group.as_deref()).map_err(|e| group_error(id, e))? {
            return Err(not_found(id));
          }
          changed.push(name);
          changed.push(String::new());
          Ok(json!({}))
        }
        "playlist.set_image" => {
          let name = p.name("name")?;
          let info = self.store.playlists().map_err(|e| other(id, e))?.into_iter().find(|pl| pl.name == name).ok_or_else(|| not_found(id))?;
          let old = info.image.clone();
          let new = match p.opt_text("path")? {
            None => None,
            Some(path) => Some(store_image(id, &info.uid, &path, p.crop()?)?),
          };
          self.store.set_playlist_image(&name, new.as_deref()).map_err(|e| other(id, e))?;
          // La imagen anterior ya no se usa.
          if let (Some(old), Some(dir)) = (old, images_dir())
            && Some(&old) != new.as_ref()
          {
            let _ = std::fs::remove_file(dir.join(old));
          }
          changed.push(name);
          Ok(json!({"image": new.and_then(|f| images_dir().map(|d| d.join(f)))}))
        }
        "playlist.get" => {
          let name = p.name("name")?;
          let uris = self.store.items(&name).map_err(|e| other(id, e))?.ok_or_else(|| not_found(id))?;
          let tracks = self.lenient(&uris);
          Ok(json!({"name": name, "path": file(dir, &name), "tracks": tracks.iter().map(player::track_json).collect::<Vec<_>>()}))
        }
        "playlist.cover" => {
          let name = p.name("name")?;
          let uris = self.store.items(&name).map_err(|e| other(id, e))?.ok_or_else(|| not_found(id))?;
          let path = collage_for(&uris).map_err(|e| other(id, e))?;
          Ok(json!({"path": path}))
        }
        "playlist.save" => {
          let name = p.name("name")?;
          let from_queue = p.bool("from_queue")?;
          let uris = if from_queue { job.queue_uris.clone() } else { Vec::new() };
          self.update(id, &[&name], |l| {
            l[0] = Some(uris);
            Ok(())
          })?;
          changed.push(name);
          Ok(json!({}))
        }
        "playlist.delete" => {
          let name = p.name("name")?;
          self.update(id, &[&name], |l| l[0].take().map(|_| ()).ok_or_else(|| not_found(id)))?;
          changed.push(name);
          Ok(json!({}))
        }
        "playlist.rename" => {
          let name = p.name("name")?;
          let new_name = p.name("new_name")?;
          if self.store.items(&name).map_err(|e| other(id, e))?.is_none() {
            return Err(not_found(id));
          }
          if self.store.items(&new_name).map_err(|e| other(id, e))?.is_some() {
            return Err(ErrorReply::new(Some(id), PLAYLIST_EXISTS, "playlist already exists"));
          }
          self.store.rename(&name, &new_name).map_err(|e| other(id, e))?;
          changed.push(name);
          changed.push(new_name);
          Ok(json!({}))
        }
        "playlist.add" => {
          let name = p.name("name")?;
          let mut new = p.uris()?;
          let position = p.position()?;
          // Que hacer con las que ya estan: preguntar (error 1009 con la
          // lista, el cliente confirma), agregarlas igual u omitirlas.
          let duplicates = match job.params.get("duplicates") {
            None | Some(Value::Null) => "ask",
            Some(v) => v.as_str().filter(|d| ["ask", "add", "skip"].contains(d)).ok_or_else(|| p.invalid("duplicates"))?,
          };
          // Todo o nada: se valida cada URI antes de escribir.
          player::resolve(id, &new, self.ids.reserve(new.len()))?;
          let count = self.update(id, &[&name], |l| {
            let uris = l[0].as_mut().ok_or_else(|| not_found(id))?;
            let at = insert_at(id, position, uris.len())?;
            let mut repeated: Vec<&String> = new.iter().filter(|n| uris.contains(n)).collect();
            repeated.dedup();
            if !repeated.is_empty() && duplicates == "ask" {
              return Err(
                ErrorReply::new(Some(id), ALREADY_IN_PLAYLIST, "already in playlist").with_data(json!({"duplicates": repeated})),
              );
            }
            if duplicates == "skip" {
              new.retain(|n| !uris.contains(n));
            }
            let count = new.len();
            uris.splice(at..at, new);
            Ok(count)
          })?;
          if count > 0 {
            changed.push(name);
          }
          Ok(json!({"added": count}))
        }
        "playlist.remove" => {
          let name = p.name("name")?;
          // Por posicion (`indexes`) o por cancion (`uris`: todas sus copias),
          // uno de los dos.
          let by_uri = match (job.params.contains_key("indexes"), job.params.contains_key("uris")) {
            (true, false) => None,
            (false, true) => Some(p.uris()?),
            _ => return Err(ErrorReply::new(Some(id), codes::INVALID_PARAMS, "give either indexes or uris")),
          };
          let indexes = if by_uri.is_none() { p.indexes()? } else { Vec::new() };
          let removed = self.update(id, &[&name], |l| {
            let uris = l[0].as_mut().ok_or_else(|| not_found(id))?;
            let before = uris.len();
            match &by_uri {
              Some(gone) => uris.retain(|u| !gone.contains(u)),
              None => {
                let remove = validate_indexes(id, &indexes, uris.len())?;
                let mut i = 0;
                uris.retain(|_| {
                  let keep = !remove.contains(&i);
                  i += 1;
                  keep
                });
              }
            }
            Ok(before - uris.len())
          })?;
          if removed > 0 {
            changed.push(name);
          }
          Ok(json!({"removed": removed}))
        }
        "playlist.move" => {
          let name = p.name("name")?;
          let (from, to) = (p.index("from")?, p.index("to")?);
          self.update(id, &[&name], |l| {
            let uris = l[0].as_mut().ok_or_else(|| not_found(id))?;
            if from >= uris.len() || to >= uris.len() {
              return Err(out_of_range(id));
            }
            let uri = uris.remove(from);
            uris.insert(to, uri);
            Ok(())
          })?;
          changed.push(name);
          Ok(json!({}))
        }
        "playlist.transfer" => {
          let from_name = p.name("from_name")?;
          let to_name = p.name("to_name")?;
          let indexes = p.indexes()?;
          let position = p.position()?;
          let moving = match job.params.get("mode").and_then(Value::as_str) {
            Some("move") => true,
            Some("copy") => false,
            _ => return Err(p.invalid("mode")),
          };
          // Dentro de la misma playlist se reordena con playlist.move.
          if from_name == to_name {
            return Err(ErrorReply::new(Some(id), codes::INVALID_PARAMS, "from_name and to_name must differ; use playlist.move"));
          }
          // Origen y destino cambian juntos, en una sola transaccion.
          let count = self.update(id, &[&from_name, &to_name], |l| {
            let (source, dest) = l.split_at_mut(1);
            let source = source[0].as_mut().ok_or_else(|| not_found(id))?;
            let dest = dest[0].as_mut().ok_or_else(|| not_found(id))?;
            let picked = validate_indexes(id, &indexes, source.len())?;
            let at = insert_at(id, position, dest.len())?;
            // Las pistas llegan en el orden que tenian en el origen.
            let items: Vec<String> =
              source.iter().enumerate().filter(|(i, _)| picked.contains(i)).map(|(_, u)| u.clone()).collect();
            let count = items.len();
            dest.splice(at..at, items);
            if moving {
              let mut i = 0;
              source.retain(|_| {
                let keep = !picked.contains(&i);
                i += 1;
                keep
              });
            }
            Ok(count)
          })?;
          changed.push(to_name);
          if moving {
            changed.push(from_name);
          }
          Ok(json!({"transferred": count}))
        }
        "playlist.load" => {
          let name = p.name("name")?;
          let replace = p.bool("replace")?;
          let uris = self.store.items(&name).map_err(|e| other(id, e))?.ok_or_else(|| not_found(id))?;
          // Solo entran a la cola las pistas que se pueden reproducir.
          let playable =
            self.lenient(&uris).into_iter().filter(|t| t.path.is_none() || t.info.codec.is_some()).collect();
          load = Some((playable, replace));
          Ok(json!({}))
        }
        "favorites.set" => {
          let uri = p.uri()?;
          let favorite = p.bool("favorite")?;
          self.update(id, &[FAVORITES], |l| {
            let list = l[0].get_or_insert_with(Vec::new);
            if favorite {
              if !list.contains(&uri) {
                list.push(uri);
              }
            } else {
              list.retain(|u| *u != uri);
            }
            Ok(())
          })?;
          changed.push(FAVORITES.to_string());
          Ok(json!({}))
        }
        "track.playlists" => {
          let uri = p.uri()?;
          let (playlists, favorite) = self.store.memberships(&uri).map_err(|e| other(id, e))?;
          Ok(json!({"playlists": playlists, "favorite": favorite}))
        }
        // Interno: lo pide la ventana de sync (`MetaGate`), no un cliente.
        "sync.meta" if job.client == GATE_CLIENT => {
          let (reply, touched) = self.sync_meta(id, &job.params, images_dir())?;
          changed.extend(touched);
          changed.push(String::new());
          Ok(reply)
        }
        _ => Err(ErrorReply::new(Some(id), codes::METHOD_NOT_FOUND, "method not found")),
      }
    })();
    if result.is_err() {
      changed.clear();
      load = None;
    }
    // La base ya cambio: se escriben las copias. Si falla una copia, la
    // proxima operacion la vuelve a escribir.
    if let Some(dir) = dir() {
      for name in &changed {
        self.export(&dir, name);
      }
    }
    Done { client: job.client, request_id: id, result, changed, load }
  }

  /// Une playlists y grupos con los del telefono (`sync_meta::merge`).
  /// Sin `apply` solo devuelve los conflictos; con `apply` guarda el
  /// resultado (canciones unidas, imagenes recibidas) y lo devuelve para que
  /// el telefono quede igual. Devuelve tambien los nombres tocados.
  fn sync_meta(&mut self, id: u64, params: &Map<String, Value>, images: Option<PathBuf>) -> OpResult<(Value, Vec<String>)> {
    let invalid = |what: &str| ErrorReply::new(Some(id), codes::INVALID_PARAMS, format!("invalid {what}"));
    let mut phone: Meta = serde_json::from_value(params.get("meta").cloned().unwrap_or(Value::Null)).map_err(|_| invalid("meta"))?;
    // Lo que llega del telefono arma rutas (archivo .m3u por nombre, imagen
    // por uid): nombres y uids se validan antes de tocar nada.
    let uid_ok = |u: &str| !u.is_empty() && u.len() <= 64 && u.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    let name_ok = |n: &str| playlist::valid_name(n) && !n.contains('\\') && !n.chars().any(char::is_control);
    let bad = phone.playlists.iter().any(|p| !uid_ok(&p.uid) || !name_ok(&p.name) || p.group.as_deref().is_some_and(|g| !uid_ok(g)))
      || phone.groups.iter().any(|g| !uid_ok(&g.uid) || g.name.trim().is_empty() || g.name.len() > 200 || g.name.chars().any(char::is_control) || g.parent.as_deref().is_some_and(|p| !uid_ok(p)))
      || phone.tombstones.iter().any(|t| !uid_ok(&t.uid));
    if bad {
      return Err(invalid("meta: names or ids"));
    }
    // Los favoritos (y cualquier playlist que no sea del usuario) son de la
    // PC: lo que el telefono mande con su uid se ignora.
    let reserved: HashSet<String> = self.store.playlists().map_err(|e| other(id, e))?.into_iter().filter(|p| p.kind != "user").map(|p| p.uid).collect();
    phone.playlists.retain(|p| !reserved.contains(&p.uid) && p.name != FAVORITES);
    phone.tombstones.retain(|t| !(t.kind == Kind::Playlist && reserved.contains(&t.uid)));
    let last_sync = params.get("last_sync").and_then(Value::as_i64).unwrap_or(0);
    let mut choices = HashMap::new();
    for c in params.get("choices").and_then(Value::as_array).into_iter().flatten() {
      let kind: Kind = serde_json::from_value(c["kind"].clone()).map_err(|_| invalid("choices"))?;
      let side: Side = serde_json::from_value(c["side"].clone()).map_err(|_| invalid("choices"))?;
      let uid = c["uid"].as_str().ok_or_else(|| invalid("choices"))?;
      choices.insert((kind, uid.to_string()), side);
    }
    let apply = params.get("apply").and_then(Value::as_bool).unwrap_or(false);
    let phone_first = params.get("priority").and_then(Value::as_str) != Some("pc");
    // Lo de la PC, con la imagen por hash como la ve el telefono.
    let infos: Vec<_> = self.store.playlists().map_err(|e| other(id, e))?.into_iter().filter(|p| p.kind == "user" && !p.uid.is_empty()).collect();
    let image_hash = |file: &Option<String>| file.as_ref().zip(images.as_ref()).and_then(|(f, d)| hash_file(&d.join(f)).ok());
    let pc = Meta {
      playlists: infos
        .iter()
        .map(|p| MetaPlaylist { uid: p.uid.clone(), name: p.name.clone(), group: p.group.clone(), image: image_hash(&p.image), changed_at: p.changed_at })
        .collect(),
      groups: self
        .store
        .playlist_groups()
        .map_err(|e| other(id, e))?
        .into_iter()
        .map(|g| MetaGroup { uid: g.uid, name: g.name, parent: g.parent, changed_at: g.changed_at })
        .collect(),
      tombstones: self
        .store
        .tombstones()
        .map_err(|e| other(id, e))?
        .into_iter()
        .filter_map(|t| {
          let kind = match t.kind.as_str() {
            "playlist" => Kind::Playlist,
            "group" => Kind::Group,
            _ => return None,
          };
          Some(Tomb { kind, uid: t.uid, deleted_at: t.deleted_at })
        })
        .collect(),
    };
    let mut merged = merge(&pc, &phone, last_sync, &choices);
    if !apply {
      return Ok((json!({"conflicts": merged.conflicts}), Vec::new()));
    }
    // `seen`: los conflictos que se le mostraron al usuario. Uno nuevo (algo
    // cambio entre la consulta y ahora) no se decide solo: no se guarda nada.
    if let Some(seen) = params.get("seen").and_then(Value::as_array) {
      let seen: HashSet<&str> = seen.iter().filter_map(Value::as_str).collect();
      if merged.conflicts.iter().any(|c| !seen.contains(c.uid.as_str())) {
        return Err(ErrorReply::new(Some(id), codes::INVALID_PARAMS, "the playlists changed during the sync: sync again"));
      }
    }
    // Imagenes: la de la PC si no cambio; si no, la que subio el telefono
    // (`PUT /image/<hash>`); si no llego, queda la de la PC.
    let mut files = HashMap::new();
    for p in &mut merged.meta.playlists {
      let info = infos.iter().find(|i| i.uid == p.uid);
      let pc_hash = info.and_then(|i| image_hash(&i.image));
      let file = match (&p.image, images.as_ref()) {
        (None, _) => None,
        (Some(h), _) if Some(h) == pc_hash.as_ref() => info.and_then(|i| i.image.clone()),
        (Some(h), Some(dir)) if received_image(dir, h).is_file() => {
          let file = format!("{}.jpg", p.uid);
          let tmp = dir.join(format!("{file}.part"));
          std::fs::copy(received_image(dir, h), &tmp).and_then(|_| std::fs::rename(&tmp, dir.join(&file))).map_err(|e| other(id, e))?;
          Some(file)
        }
        _ => {
          p.image = pc_hash;
          info.and_then(|i| i.image.clone())
        }
      };
      files.insert(p.uid.clone(), file);
    }
    // Canciones: las del lado que manda primero y despues las que solo tiene
    // el otro (nada se saca). Del telefono llegan por hash; las que la PC no
    // tiene quedan afuera hasta que lleguen.
    let mut items = HashMap::new();
    for p in &merged.meta.playlists {
      let Some(hashes) = params.get("songs").and_then(|s| s.get(&p.uid)).and_then(Value::as_array) else { continue };
      let mut from_phone = Vec::new();
      for h in hashes.iter().filter_map(Value::as_str) {
        if let Some(path) = self.store.path_for_hash(h).map_err(|e| other(id, e))? {
          from_phone.push(ketai_core::uri::path_to_file_uri(&path));
        }
      }
      let from_pc = match infos.iter().find(|i| i.uid == p.uid) {
        Some(i) => self.store.items(&i.name).map_err(|e| other(id, e))?.unwrap_or_default(),
        None => Vec::new(),
      };
      let (first, second) = if phone_first { (from_phone, from_pc) } else { (from_pc, from_phone) };
      let mut joined = first.clone();
      joined.extend(second.into_iter().filter(|u| !first.contains(u)));
      items.insert(p.uid.clone(), joined);
    }
    let mut touched = self.store.apply_meta(&mut merged.meta, &items, &files).map_err(|e| other(id, e))?;
    // Favoritos del telefono: se suman a los de la PC (solo se agregan; los
    // favoritos no se renombran ni se borran desde el telefono).
    let mut liked = Vec::new();
    for h in params.get("favorites").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
      if let Some(path) = self.store.path_for_hash(h).map_err(|e| other(id, e))? {
        liked.push(ketai_core::uri::path_to_file_uri(&path));
      }
    }
    if !liked.is_empty() {
      let added = self.update(id, &[FAVORITES], |l| {
        let list = l[0].get_or_insert_with(Vec::new);
        let before = list.len();
        for u in liked {
          if !list.contains(&u) {
            list.push(u);
          }
        }
        Ok(list.len() - before)
      })?;
      if added > 0 {
        touched.push(FAVORITES.to_string());
      }
    }
    Ok((json!({"conflicts": merged.conflicts, "meta": merged.meta}), touched))
  }

  /// Cambio atomico en la base (ver `Store::update`).
  fn update<T>(
    &mut self,
    id: u64,
    names: &[&str],
    change: impl FnOnce(&mut Vec<Option<Vec<String>>>) -> OpResult<T>,
  ) -> OpResult<T> {
    self.store.update(names, change).map_err(|e| other(id, e))?
  }

  /// Pone la carpeta al dia con la base. Un archivo que la base no conoce
  /// (copiado a mano) se importa; uno que cambio por fuera de ketai o que
  /// falta se vuelve a escribir desde la base.
  fn sync(&mut self, id: u64, dir: &Path) -> OpResult<()> {
    let known: HashSet<String> = self.store.playlists().map_err(|e| other(id, e))?.into_iter().map(|p| p.name).collect();
    let entries = match fs::read_dir(dir) {
      Ok(e) => e.flatten().collect::<Vec<_>>(),
      Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
      Err(e) => return Err(other(id, e)),
    };
    let mut on_disk = HashSet::new();
    for entry in entries {
      let path = entry.path();
      if path.extension().and_then(|e| e.to_str()) != Some(playlist::EXTENSION) {
        continue;
      }
      let Some(name) = path.file_stem().and_then(|s| s.to_str()).map(str::to_string) else { continue };
      if !playlist::valid_name(&name) {
        continue;
      }
      on_disk.insert(name.clone());
      let stamp = stamp(&path);
      if !known.contains(&name) {
        let uris = fs::read_to_string(&path).map(|t| playlist::parse(&t, dir)).unwrap_or_default();
        self.update(id, &[&name], |l| {
          l[0] = Some(uris);
          Ok(())
        })?;
        self.store.set_file_stamp(&name, stamp.as_deref()).map_err(|e| other(id, e))?;
      } else if self.store.file_stamp(&name).map_err(|e| other(id, e))? != stamp {
        self.export(dir, &name);
      }
    }
    for name in known.difference(&on_disk) {
      self.export(dir, name);
    }
    Ok(())
  }

  /// Escribe la copia de una playlist (o la borra si ya no existe) y anota
  /// su marca.
  fn export(&mut self, dir: &Path, name: &str) {
    let path = file(dir, name);
    match self.store.items(name) {
      Ok(Some(uris)) => {
        if let Err(e) = session::write_atomic(&path, playlist::render(&uris).as_bytes()) {
          eprintln!("ketaid: could not write {}: {e}", path.display());
          return;
        }
        let _ = self.store.set_file_stamp(name, stamp(&path).as_deref());
      }
      Ok(None) => {
        let _ = fs::remove_file(&path);
      }
      Err(e) => eprintln!("ketaid: playlist {name}: {e}"),
    }
  }

  fn lenient(&self, uris: &[String]) -> Vec<Track> {
    let first = self.ids.reserve(uris.len());
    uris.iter().enumerate().map(|(n, uri)| player::resolve_lenient(uri, first + n as u64)).collect()
  }
}

/// Caratula generada de una playlist (ver `ketai_core::collage`): las
/// canciones mas recientes son las del final. Se guarda en la carpeta de
/// portadas con el hash de esas canciones en el nombre, asi solo se vuelve
/// a armar cuando cambian. `None` si ninguna tiene portada.
fn collage_for(uris: &[String]) -> io::Result<Option<PathBuf>> {
  let mut seen = HashSet::new();
  let recent: Vec<&String> = uris.iter().rev().filter(|u| seen.insert(u.as_str())).take(collage::LOOK_AT).collect();
  if recent.is_empty() {
    return Ok(None);
  }
  let key = recent.iter().map(|u| u.as_str()).collect::<Vec<_>>().join("\n");
  let id = format!("pl_{}", &hash_bytes(key.as_bytes())[..32]);
  let dir = crate::library::covers_dir()?;
  let path = dir.join(format!("{id}.jpg"));
  if path.is_file() {
    return Ok(Some(path));
  }
  let covers: Vec<Vec<u8>> = recent
    .iter()
    .filter_map(|u| ketai_core::uri::file_uri_to_path(u))
    .filter_map(|p| metadata::cover(&p))
    .map(|c| c.data)
    .collect();
  let Some(jpeg) = collage::playlist_collage(covers.iter().map(Vec::as_slice)) else { return Ok(None) };
  let cover = metadata::Cover { data: jpeg, mime: "image/jpeg".into() };
  crate::library::write_cover(&id, &cover).map(Some)
}

/// Marca de un archivo: tamano, mtime con nanosegundos e inodo.
fn stamp(path: &Path) -> Option<String> {
  use std::os::unix::fs::MetadataExt;
  let m = fs::metadata(path).ok()?;
  Some(format!("{}:{}.{}:{}", m.len(), m.mtime(), m.mtime_nsec(), m.ino()))
}

fn file(dir: &Path, name: &str) -> PathBuf {
  dir.join(format!("{name}.{}", playlist::EXTENSION))
}

fn insert_at(id: u64, position: Option<usize>, len: usize) -> OpResult<usize> {
  let at = position.unwrap_or(len);
  if at > len { Err(out_of_range(id)) } else { Ok(at) }
}

/// Indices sin repetir y dentro del rango.
fn validate_indexes(id: u64, indexes: &[usize], len: usize) -> OpResult<HashSet<usize>> {
  let mut set = HashSet::new();
  for &i in indexes {
    if i >= len {
      return Err(out_of_range(id));
    }
    if !set.insert(i) {
      return Err(ErrorReply::new(Some(id), codes::INVALID_PARAMS, "duplicate index"));
    }
  }
  Ok(set)
}

/// Carpeta de las imagenes de playlists: `XDG_DATA_HOME/ketai/playlist-images`.
pub fn images_dir() -> Option<PathBuf> {
  crate::library::data_dir().map(|d| d.join("playlist-images"))
}

/// Imagenes que se aceptan (extension) y su tamano maximo.
const IMAGE_EXTENSIONS: [&str; 4] = ["jpg", "jpeg", "png", "webp"];
const IMAGE_MAX_BYTES: u64 = 10 * 1024 * 1024;

/// Lado maximo de la imagen guardada.
const IMAGE_MAX_SIDE: u32 = 640;

/// Cuadrado a recortar, en pixeles de la imagen original.
pub struct Crop {
  x: u32,
  y: u32,
  size: u32,
}

/// Recorta la imagen en un cuadrado (el elegido o el mas grande centrado),
/// la achica a 640 px si es mas grande y la guarda como JPEG (calidad 82:
/// perdida leve, poco peso) en la carpeta
/// de ketai (asi no depende de que el original siga ahi). Devuelve su
/// nombre: `<uid>.jpg`.
fn store_image(id: u64, uid: &str, path: &str, crop: Option<Crop>) -> OpResult<String> {
  let invalid = |m: &str| ErrorReply::new(Some(id), codes::INVALID_PARAMS, m.to_string());
  let src = crate::playlists::expand(path).filter(|p| p.is_absolute()).ok_or_else(|| invalid("path must be an absolute image path"))?;
  src
    .extension()
    .and_then(|e| e.to_str())
    .map(str::to_ascii_lowercase)
    .filter(|e| IMAGE_EXTENSIONS.contains(&e.as_str()))
    .ok_or_else(|| invalid("image must be a .jpg, .jpeg, .png or .webp file"))?;
  let meta = std::fs::metadata(&src).map_err(|e| invalid(&format!("{}: {e}", src.display())))?;
  if !meta.is_file() || meta.len() > IMAGE_MAX_BYTES {
    return Err(invalid("image must be a file of at most 10 MB"));
  }
  let dir = images_dir().ok_or_else(|| other(id, "no data folder for images"))?;
  std::fs::create_dir_all(&dir).map_err(|e| other(id, format!("{}: {e}", dir.display())))?;
  let img = image::open(&src).map_err(|e| invalid(&format!("{}: {e}", src.display())))?;
  let (w, h) = (img.width(), img.height());
  let c = crop.unwrap_or_else(|| {
    let size = w.min(h);
    Crop { x: (w - size) / 2, y: (h - size) / 2, size }
  });
  if c.size == 0 || c.x.checked_add(c.size).is_none_or(|e| e > w) || c.y.checked_add(c.size).is_none_or(|e| e > h) {
    return Err(invalid("crop must be a square inside the image"));
  }
  let mut square = img.crop_imm(c.x, c.y, c.size, c.size);
  if c.size > IMAGE_MAX_SIDE {
    square = square.resize_exact(IMAGE_MAX_SIDE, IMAGE_MAX_SIDE, image::imageops::FilterType::Lanczos3);
  }
  let file = format!("{uid}.jpg");
  // Primero a un temporal y despues el cambio de nombre: nunca queda a medias.
  let tmp = dir.join(format!("{file}.part"));
  let out = std::fs::File::create(&tmp).map_err(|e| other(id, format!("{}: {e}", tmp.display())))?;
  let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(std::io::BufWriter::new(out), 82);
  enc.encode_image(&square.to_rgb8()).map_err(|e| other(id, e))?;
  drop(enc);
  std::fs::rename(&tmp, dir.join(&file)).map_err(|e| other(id, e))?;
  Ok(file)
}

/// Imagen de playlist que subio el telefono, por hash.
pub fn received_image(images_dir: &Path, hash: &str) -> PathBuf {
  images_dir.join("received").join(format!("{hash}.jpg"))
}

fn group_error(id: u64, e: GroupError) -> ErrorReply {
  match e {
    GroupError::NotFound => ErrorReply::new(Some(id), GROUP_NOT_FOUND, "group not found"),
    GroupError::Cycle => ErrorReply::new(Some(id), codes::INVALID_PARAMS, "a group cannot be inside itself or one of its groups"),
    GroupError::Db(e) => other(id, e),
  }
}

fn not_found(id: u64) -> ErrorReply {
  ErrorReply::new(Some(id), PLAYLIST_NOT_FOUND, "playlist not found")
}

fn out_of_range(id: u64) -> ErrorReply {
  ErrorReply::new(Some(id), INDEX_OUT_OF_RANGE, "index out of range")
}

fn other(id: u64, e: impl std::fmt::Display) -> ErrorReply {
  ErrorReply::new(Some(id), -32603, format!("internal error: {e}"))
}

struct Params<'a> {
  id: u64,
  map: &'a Map<String, Value>,
}

impl Params<'_> {
  fn invalid(&self, key: &str) -> ErrorReply {
    ErrorReply::new(Some(self.id), codes::INVALID_PARAMS, format!("invalid or missing param: {key}"))
  }

  /// Texto obligatorio, no vacio.
  fn text(&self, key: &str) -> OpResult<String> {
    self.map.get(key).and_then(Value::as_str).map(str::trim).filter(|t| !t.is_empty()).map(str::to_string).ok_or_else(|| self.invalid(key))
  }

  /// `crop`: `{"x", "y", "size"}` en pixeles (opcional).
  fn crop(&self) -> OpResult<Option<Crop>> {
    match self.map.get("crop") {
      None | Some(Value::Null) => Ok(None),
      Some(v) => {
        let n = |k: &str| v.get(k).and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok()).ok_or_else(|| self.invalid("crop"));
        Ok(Some(Crop { x: n("x")?, y: n("y")?, size: n("size")? }))
      }
    }
  }

  /// Texto opcional (sin la clave o null: None).
  fn opt_text(&self, key: &str) -> OpResult<Option<String>> {
    match self.map.get(key) {
      None | Some(Value::Null) => Ok(None),
      Some(v) => v.as_str().map(|t| Some(t.to_string())).ok_or_else(|| self.invalid(key)),
    }
  }

  fn name(&self, key: &str) -> OpResult<String> {
    self
      .map
      .get(key)
      .and_then(Value::as_str)
      .filter(|n| playlist::valid_name(n))
      .map(str::to_string)
      .ok_or_else(|| self.invalid(key))
  }

  fn bool(&self, key: &str) -> OpResult<bool> {
    self.map.get(key).and_then(Value::as_bool).ok_or_else(|| self.invalid(key))
  }

  fn index(&self, key: &str) -> OpResult<usize> {
    self.map.get(key).and_then(Value::as_u64).map(|v| v as usize).ok_or_else(|| self.invalid(key))
  }

  fn position(&self) -> OpResult<Option<usize>> {
    match self.map.get("position") {
      None | Some(Value::Null) => Ok(None),
      Some(v) => v.as_u64().map(|n| Some(n as usize)).ok_or_else(|| self.invalid("position")),
    }
  }

  fn indexes(&self) -> OpResult<Vec<usize>> {
    let list = self.map.get("indexes").and_then(Value::as_array).filter(|l| !l.is_empty());
    let list = list.ok_or_else(|| self.invalid("indexes"))?;
    list.iter().map(|v| v.as_u64().map(|n| n as usize).ok_or_else(|| self.invalid("indexes"))).collect()
  }

  fn uri(&self) -> OpResult<String> {
    let s = self.map.get("uri").and_then(Value::as_str).ok_or_else(|| self.invalid("uri"))?;
    let ok = ["file://", "http://", "https://"].iter().any(|p| s.starts_with(p));
    if ok { Ok(s.to_string()) } else { Err(self.invalid("uri")) }
  }

  fn uris(&self) -> OpResult<Vec<String>> {
    let list = self.map.get("uris").and_then(Value::as_array).filter(|l| !l.is_empty());
    let list = list.ok_or_else(|| self.invalid("uris"))?;
    list
      .iter()
      .map(|v| {
        let s = v.as_str().ok_or_else(|| self.invalid("uris"))?;
        let ok = ["file://", "http://", "https://"].iter().any(|p| s.starts_with(p));
        if ok { Ok(s.to_string()) } else { Err(self.invalid("uris")) }
      })
      .collect()
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn tmp(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("ketai-playlists-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).unwrap();
    p
  }

  fn worker() -> Worker {
    Worker { ids: TrackIds::default(), store: Store::open(Path::new(":memory:")).unwrap() }
  }

  fn put(w: &mut Worker, name: &str, uris: &[&str]) -> String {
    w.store
      .update::<_, rusqlite::Error>(&[name], |l| {
        l[0] = Some(uris.iter().map(|u| u.to_string()).collect());
        Ok(())
      })
      .unwrap()
      .unwrap();
    w.store.playlists().unwrap().into_iter().find(|p| p.name == name).unwrap().uid
  }

  /// Pedido con un conflicto nuevo sobre `uid` (cambio en los dos lados).
  fn req_late(uid: &str, at: i64) -> Value {
    json!({
      "meta": {"playlists": [{"uid": uid, "name": "Late", "group": null, "image": null, "changed_at": at + 1_000_000}], "groups": [], "tombstones": []},
      "last_sync": at - 1, "apply": true
    })
  }

  fn params(v: Value) -> Map<String, Value> {
    v.as_object().unwrap().clone()
  }

  #[test]
  fn a_dry_run_only_reports_conflicts() {
    let mut w = worker();
    let uid = put(&mut w, "mix", &["file:///pc/a.ogg"]);
    let at = w.store.playlists().unwrap()[0].changed_at;
    let phone = json!({"playlists": [{"uid": uid, "name": "Mix phone", "group": null, "image": null, "changed_at": at + 5}], "groups": [], "tombstones": []});
    let (reply, touched) = w.sync_meta(1, &params(json!({"meta": phone, "last_sync": at - 1})), None).unwrap();
    assert_eq!(reply["conflicts"].as_array().unwrap().len(), 1, "{reply}");
    assert_eq!(reply["conflicts"][0]["winner"], "phone", "the most recent is preselected");
    assert!(touched.is_empty());
    assert!(w.store.items("mix").unwrap().is_some(), "nothing changed");
  }

  #[test]
  fn applying_joins_songs_and_takes_the_chosen_side() {
    let d = tmp("apply");
    let song = d.join("phone.ogg");
    fs::write(&song, b"PHONE").unwrap();
    let mut w = worker();
    w.store.save_hash(&song, 5, 0, "h1").unwrap();
    let uid = put(&mut w, "mix", &["file:///pc/a.ogg"]);
    let at = w.store.playlists().unwrap()[0].changed_at;
    let phone = json!({
      "playlists": [
        {"uid": uid, "name": "Mix phone", "group": null, "image": null, "changed_at": at + 5},
        {"uid": "p-run", "name": "Run", "group": "g1", "image": null, "changed_at": at + 6}
      ],
      "groups": [{"uid": "g1", "name": "Sport", "parent": null, "changed_at": at + 6}],
      "tombstones": []
    });
    let req = json!({
      "meta": phone, "last_sync": at - 1, "apply": true,
      "choices": [{"kind": "playlist", "uid": uid, "side": "pc"}],
      "songs": {"p-run": ["h1", "unknown"], (uid.clone()): ["h1"]}
    });
    let (reply, touched) = w.sync_meta(1, &params(req), None).unwrap();
    // Se eligio la PC en el conflicto: queda el nombre "mix". Las canciones
    // se unen: primero las del telefono (prioridad por defecto).
    let uri = ketai_core::uri::path_to_file_uri(&song);
    assert_eq!(w.store.items("mix").unwrap().unwrap(), [uri.clone(), "file:///pc/a.ogg".to_string()]);
    assert_eq!(w.store.items("Run").unwrap().unwrap(), [uri], "unknown hashes are left out");
    let run = w.store.playlists().unwrap().into_iter().find(|p| p.name == "Run").unwrap();
    assert_eq!((run.uid.as_str(), run.group.as_deref()), ("p-run", Some("g1")));
    assert_eq!(reply["conflicts"][0]["winner"], "pc");
    let names: Vec<&str> = reply["meta"]["playlists"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap()).collect();
    assert!(names.contains(&"mix") && names.contains(&"Run"), "{names:?}");
    assert!(touched.contains(&"Run".to_string()));
    // Invalido: error, nada cambia.
    assert!(w.sync_meta(1, &params(json!({"meta": 5})), None).is_err());
    // Un conflicto que el usuario no vio: no se aplica nada.
    let names = |w: &Worker| w.store.playlists().unwrap().into_iter().map(|p| (p.uid, p.name, p.changed_at)).collect::<Vec<_>>();
    let before = names(&w);
    let mut late = req_late(&uid, at);
    late["seen"] = json!([]);
    let e = w.sync_meta(1, &params(late), None).unwrap_err();
    assert_eq!(e.message, "the playlists changed during the sync: sync again");
    assert_eq!(names(&w), before);
    let _ = fs::remove_dir_all(d);
  }

  #[test]
  fn names_and_ids_from_the_phone_cannot_reach_outside_and_favorites_stay() {
    let mut w = worker();
    let fav = put(&mut w, FAVORITES, &["file:///pc/f.ogg"]);
    let pl = |uid: &str, name: &str| json!({"playlists": [{"uid": uid, "name": name, "group": null, "image": null, "changed_at": 9}], "groups": [], "tombstones": []});
    for (uid, name) in [("ok-1", "../../x"), ("ok-1", ".hidden"), ("ok-1", ""), ("ok-1", "a\\b"), ("ok-1", "a\u{1}b"), ("../../x", "fine"), ("UP", "fine")] {
      let r = w.sync_meta(1, &params(json!({"meta": pl(uid, name), "apply": true})), None);
      assert!(r.is_err(), "{uid:?} {name:?}");
    }
    // El telefono manda los favoritos con otro nombre y otras canciones: se ignoran.
    let phone = pl(&fav, "Mine");
    w.sync_meta(1, &params(json!({"meta": phone, "apply": true, "songs": {(fav.clone()): []}})), None).unwrap();
    let favs: Vec<_> = w.store.playlists().unwrap().into_iter().filter(|p| p.uid == fav).collect();
    assert_eq!(favs.len(), 1);
    assert_eq!(favs[0].name, FAVORITES);
    assert_eq!(w.store.items(FAVORITES).unwrap().unwrap(), ["file:///pc/f.ogg"]);
    // Los favoritos del telefono se suman (solo se agregan) a los de la PC.
    let d = tmp("favs");
    let song = d.join("liked.ogg");
    fs::write(&song, b"LIKED").unwrap();
    w.store.save_hash(&song, 5, 0, "hl").unwrap();
    let (_, touched) = w.sync_meta(1, &params(json!({"meta": {"playlists": [], "groups": [], "tombstones": []}, "apply": true, "favorites": ["hl", "unknown", "hl"]})), None).unwrap();
    let liked = ketai_core::uri::path_to_file_uri(&song);
    assert_eq!(w.store.items(FAVORITES).unwrap().unwrap(), ["file:///pc/f.ogg".to_string(), liked]);
    assert!(touched.contains(&FAVORITES.to_string()));
    // Otra vez: nada nuevo.
    let (_, touched) = w.sync_meta(1, &params(json!({"meta": {"playlists": [], "groups": [], "tombstones": []}, "apply": true, "favorites": ["hl"]})), None).unwrap();
    assert!(!touched.contains(&FAVORITES.to_string()));
    let _ = fs::remove_dir_all(d);
    // Los favoritos del telefono (otro id, mismo nombre) tampoco entran.
    w.sync_meta(1, &params(json!({"meta": pl("phone-fav", FAVORITES), "apply": true})), None).unwrap();
    assert!(w.store.playlists().unwrap().iter().all(|p| !p.name.starts_with(&format!("{FAVORITES} ("))));
  }
}
