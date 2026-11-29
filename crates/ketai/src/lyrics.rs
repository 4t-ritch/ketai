//! Metodos `lyrics.*` y el evento `lyrics.changed`.
//!
//! Buscar y leer letras es I/O de disco: lo hace un unico thread, en el orden
//! en que llegan las peticiones. Los offsets del usuario se guardan por
//! archivo (URI) en `$XDG_STATE_HOME/ketai/lyrics-offsets.json`, porque el
//! `track_id` cambia en cada sesion.
//!
//! Vigilancia: cada `KETAI_LYRICS_WATCH_MS` (2 s por defecto) el mismo thread
//! toma una huella de los archivos de la pista actual (nombre, tamano y fecha
//! de los que empiezan por su nombre). Si aparece o cambia una letra se emite
//! `lyrics.changed` y el cliente la vuelve a pedir. Si la letra desaparece no
//! se avisa: el cliente sigue con la que tiene cargada hasta el proximo cambio
//! de pista.
//!
//! Romanizacion generada: si el original esta en una escritura que se
//! romaniza (coreano, cirilico, chino, y japones si hay un diccionario
//! instalado, ver `dictionaries`), el mismo thread la genera despues de
//! responder (el original sale al instante), la guarda como TTML (original +
//! romanizacion) en la carpeta de letras (`lyrics_dir`) y emite
//! `lyrics.changed`. Ese TTML se lee antes que los archivos junto al audio y
//! su romanizacion reemplaza a la de los archivos del usuario, que nunca se
//! modifican. Si la carpeta de letras no se puede usar, el TTML va a
//! `$XDG_RUNTIME_DIR/ketai/lyrics` (solo dura la sesion).

use std::{
  collections::{BTreeMap, HashSet, VecDeque},
  fs,
  path::{Path, PathBuf},
  sync::mpsc::{self, RecvTimeoutError, Sender, TryRecvError},
  thread,
  time::{Duration, Instant, SystemTime},
};

use ketai_core::lyrics::{
  Doc, ExtraLayer, Kind,
  layers::{self, Found, Layer, Origin},
  package::{self, BuildError, Package},
  ttml::{self, RomanizedLayer, RomanizedLine, Source},
};
use ketai_romanize::{Lang, TimedWord};
use ketai_protocol::{ErrorReply, Request, codes};
use serde_json::{Map, Value, json};

use crate::{
  lyrics_dir::{self, DirStatus},
  server::{ClientId, Message},
};

const INVALID_LYRICS: i64 = 1006;
const LAYER_NOT_FOUND: i64 = 1007;

/// Pista a la que se refiere la peticion, resuelta por el loop central.
pub struct TrackRef {
  pub uri: String,
  pub path: Option<PathBuf>,
}

enum Work {
  Request(Job),
  /// Revisar la pista actual; `force` avisa aunque no haya cambios.
  Watch { track_id: String, path: PathBuf, force: bool },
  /// Revisar toda la biblioteca: encolar lo que falta romanizar y borrar
  /// los TTML generados de canciones que ya no estan.
  Library,
}

/// Una romanizacion por hacer.
struct Gen {
  /// Pista de la cola a avisar con `lyrics.changed` (None en el lote).
  track_id: Option<String>,
  path: PathBuf,
  target: PathBuf,
  japanese: bool,
}

/// Cola unica con prioridades: la cancion abierta, despues todo el japones
/// junto (el diccionario se carga una sola vez) y despues el resto, que es
/// instantaneo.
#[derive(Default)]
struct Queue {
  open: VecDeque<Gen>,
  japanese: VecDeque<Gen>,
  other: VecDeque<Gen>,
}

impl Queue {
  fn is_empty(&self) -> bool {
    self.open.is_empty() && self.japanese.is_empty() && self.other.is_empty()
  }

  fn push(&mut self, job: Gen) {
    if job.track_id.is_some() {
      // La cancion abierta pasa adelante aunque ya estuviera en el lote.
      self.japanese.retain(|g| g.path != job.path);
      self.other.retain(|g| g.path != job.path);
      self.open.push_back(job);
    } else if job.japanese {
      self.japanese.push_back(job);
    } else {
      self.other.push_back(job);
    }
  }

  /// Siguiente trabajo. Mientras se compila un diccionario el japones espera.
  fn pop(&mut self, building: bool) -> Option<Gen> {
    let ready = |g: &Gen| !(g.japanese && building);
    if let Some(i) = self.open.iter().position(ready) {
      return self.open.remove(i);
    }
    if !building && let Some(g) = self.japanese.pop_front() {
      return Some(g);
    }
    self.other.pop_front()
  }
}

struct Job {
  client: ClientId,
  request_id: u64,
  method: String,
  params: Map<String, Value>,
  track: TrackRef,
}

pub struct Done {
  /// None si no responde a ninguna peticion (vigilancia).
  pub client: Option<ClientId>,
  pub request_id: u64,
  pub result: Result<Value, ErrorReply>,
  /// `track_id` para `lyrics.changed` si cambio un offset o la letra.
  pub changed: Option<String>,
  /// Nuevo estado de la carpeta de letras, para el evento `lyrics.dir`.
  pub dir: Option<Value>,
}

pub struct LyricsService {
  jobs: Sender<Work>,
  changed: Vec<String>,
  dir_events: Vec<Value>,
  watch_every: Duration,
  next_watch: Instant,
  /// Pasada periodica por la biblioteca (`KETAI_LYRICS_LIBRARY_MS`, 15 min
  /// por defecto): encuentra letras nuevas sin abrir la cancion.
  library_every: Duration,
  next_library: Instant,
}

impl LyricsService {
  pub fn new(tx: Sender<Message>) -> Self {
    let (jobs, rx) = mpsc::channel::<Work>();
    let own = jobs.clone();
    thread::Builder::new()
      .name("ketai-lyrics".into())
      .spawn(move || {
        let mut worker = Worker::load(own);
        loop {
          let next = if worker.queue.is_empty() {
            match &worker.analyzer {
              // Con el diccionario cargado se espera un margen por si llega
              // mas japones; despues se suelta.
              // Se revisa seguido por si alguien quiere borrar el diccionario.
              Some((_, _, in_use)) => match rx.recv_timeout(worker.release_after.min(Duration::from_millis(200))) {
                Ok(w) => Some(w),
                Err(RecvTimeoutError::Timeout) => {
                  if in_use.wanted_gone() || worker.last_used.elapsed() >= worker.release_after {
                    worker.unload();
                  }
                  continue;
                }
                Err(RecvTimeoutError::Disconnected) => return,
              },
              None => match rx.recv() {
                Ok(w) => Some(w),
                Err(_) => return,
              },
            }
          } else {
            match rx.try_recv() {
              Ok(w) => Some(w),
              Err(TryRecvError::Empty) => None,
              Err(TryRecvError::Disconnected) => return,
            }
          };
          let done = match next {
            Some(Work::Request(job)) => {
              std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| worker.run(&job))).unwrap_or_else(|_| Done {
                client: Some(job.client),
                request_id: job.request_id,
                result: Err(ErrorReply::new(Some(job.request_id), INVALID_LYRICS, "lyrics could not be read")),
                changed: None,
                dir: None,
              })
            }
            Some(Work::Watch { track_id, path, force }) => match worker.watch(&track_id, &path, force) {
              true => Done { client: None, request_id: 0, result: Ok(Value::Null), changed: Some(track_id), dir: None },
              false => continue,
            },
            Some(Work::Library) => {
              let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| worker.library_pass()));
              continue;
            }
            None => {
              // Alguien quiere borrar el diccionario cargado: se suelta ya.
              if worker.analyzer.as_ref().is_some_and(|(_, _, g)| g.wanted_gone()) {
                worker.unload();
              }
              let Some(job) = worker.queue.pop(crate::dictionaries::building()) else {
                // Solo queda japones esperando a que termine una compilacion.
                worker.unload();
                if let Ok(w) = rx.recv_timeout(Duration::from_millis(500)) {
                  worker.requeue(w);
                }
                continue;
              };
              let ok = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| worker.generate(&job.path, &job.target)))
                .unwrap_or(false);
              worker.pending.remove(&job.path);
              if !ok {
                worker.failed.insert(job.path);
                continue;
              }
              match job.track_id {
                Some(track_id) => Done { client: None, request_id: 0, result: Ok(Value::Null), changed: Some(track_id), dir: None },
                None => continue,
              }
            }
          };
          if tx.send(Message::Lyrics(done)).is_err() {
            return;
          }
        }
      })
      .expect("spawn lyrics thread");
    let watch_every = std::env::var("KETAI_LYRICS_WATCH_MS")
      .ok()
      .and_then(|v| v.parse().ok())
      .map(Duration::from_millis)
      .unwrap_or(Duration::from_secs(2));
    let library_every = std::env::var("KETAI_LYRICS_LIBRARY_MS")
      .ok()
      .and_then(|v| v.parse().ok())
      .map(Duration::from_millis)
      .unwrap_or(Duration::from_secs(15 * 60));
    Self {
      jobs,
      changed: Vec::new(),
      dir_events: Vec::new(),
      watch_every,
      next_watch: Instant::now(),
      library_every,
      next_library: Instant::now() + library_every,
    }
  }

  /// Revisar toda la biblioteca (despues de un escaneo o al instalar un
  /// diccionario).
  pub fn library_pass(&mut self) {
    self.next_library = Instant::now() + self.library_every;
    let _ = self.jobs.send(Work::Library);
  }

  /// Pulso del loop central: revisa la pista actual si ya toca.
  pub fn tick(&mut self, current: Option<(String, PathBuf)>) {
    let now = Instant::now();
    if now >= self.next_library {
      self.library_pass();
    }
    if now < self.next_watch {
      return;
    }
    self.next_watch = now + self.watch_every;
    if let Some((track_id, path)) = current {
      let _ = self.jobs.send(Work::Watch { track_id, path, force: false });
    }
  }

  /// `lyrics.rescan`: vuelve a buscar la letra de la pista actual y avisa
  /// siempre, para que el cliente la recargue.
  pub fn rescan(&mut self, current: Option<(String, PathBuf)>) {
    if let Some((track_id, path)) = current {
      let _ = self.jobs.send(Work::Watch { track_id, path, force: true });
    }
  }

  pub fn handles(method: &str) -> bool {
    method.starts_with("lyrics.")
  }

  /// `track_id` de la peticion, o el error a responder si falta.
  pub fn track_id(req: &Request) -> Result<String, ErrorReply> {
    req
      .params
      .get("track_id")
      .and_then(Value::as_str)
      .map(str::to_string)
      .ok_or_else(|| ErrorReply::new(Some(req.id), codes::INVALID_PARAMS, "track_id is required"))
  }

  pub fn submit(&self, client: ClientId, req: &Request, track: TrackRef) {
    let _ = self.jobs.send(Work::Request(Job {
      client,
      request_id: req.id,
      method: req.method.clone(),
      params: req.params.clone(),
      track,
    }));
  }

  pub fn note_changed(&mut self, track_id: Option<String>) {
    self.changed.extend(track_id);
  }

  pub fn take_changed(&mut self) -> Vec<String> {
    std::mem::take(&mut self.changed)
  }

  pub fn note_dir(&mut self, status: Option<Value>) {
    self.dir_events.extend(status);
  }

  /// Estados nuevos de la carpeta de letras para `lyrics.dir`.
  pub fn take_dir(&mut self) -> Vec<Value> {
    std::mem::take(&mut self.dir_events)
  }
}

struct Worker {
  jobs: Sender<Work>,
  /// Estado de la carpeta de letras (se vuelve a resolver si cambia la
  /// configuracion o si hay un error, por si ya se corrigio).
  dir: Option<DirStatus>,
  /// Romanizaciones por hacer.
  queue: Queue,
  /// Analizador japones cargado (carpeta, analizador, marca de uso). Se
  /// reusa en todo el lote y se suelta `release_after` despues de vaciarse
  /// la cola.
  analyzer: Option<(PathBuf, ketai_romanize::japanese::Analyzer, crate::dictionaries::InUse)>,
  release_after: Duration,
  /// Ultima vez que se uso el analizador.
  last_used: Instant,
  /// Pistas con la romanizacion en la cola o que fallaron (no se reintenta
  /// en esta sesion).
  pending: HashSet<PathBuf>,
  failed: HashSet<PathBuf>,
  path: Option<PathBuf>,
  offsets: BTreeMap<String, i64>,
  /// Ultima huella vista: (track_id, huella).
  seen: Option<(String, Fingerprint)>,
}

/// Archivos de letra junto al audio y el propio audio (letra embebida).
#[derive(Debug, Default, PartialEq, Eq)]
struct Fingerprint {
  audio: Option<(u64, Option<SystemTime>)>,
  /// Nombre, tamano, fecha y huella del contenido de cada letra: el
  /// contenido cuenta porque un archivo reemplazado puede traer el mismo
  /// tamano y una fecha vieja.
  lyrics: Vec<(String, u64, Option<SystemTime>, u64)>,
}

const LYRICS_EXT: [&str; 3] = ["ttml", "lrc", "txt"];

/// Una sola lectura de la carpeta de la pista.
fn fingerprint(audio: &Path) -> Fingerprint {
  let stamp = |m: &fs::Metadata| (m.len(), m.modified().ok());
  let mut fp = Fingerprint { audio: fs::metadata(audio).ok().as_ref().map(stamp), lyrics: Vec::new() };
  let (Some(dir), Some(stem)) = (audio.parent(), audio.file_stem().and_then(|s| s.to_str())) else { return fp };
  let Ok(entries) = fs::read_dir(dir) else { return fp };
  for entry in entries.flatten() {
    let name = entry.file_name();
    let Some(name) = name.to_str() else { continue };
    let is_lyrics = name.strip_prefix(stem).is_some_and(|r| r.starts_with('.'))
      && name.rsplit_once('.').is_some_and(|(_, ext)| LYRICS_EXT.iter().any(|e| e.eq_ignore_ascii_case(ext)));
    if is_lyrics && let Ok(m) = entry.metadata() {
      let (len, modified) = stamp(&m);
      fp.lyrics.push((name.to_string(), len, modified, content_hash(&entry.path())));
    }
  }
  fp.lyrics.sort();
  fp
}

/// FNV-1a del contenido de un archivo de letra (0 si no se puede leer).
fn content_hash(path: &Path) -> u64 {
  let Ok(bytes) = fs::read(path) else { return 0 };
  bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3))
}

impl Worker {
  fn load(jobs: Sender<Work>) -> Self {
    let path = crate::session::path().and_then(|p| p.parent().map(|d| d.join("lyrics-offsets.json")));
    let offsets = path
      .as_ref()
      .and_then(|p| fs::read_to_string(p).ok())
      .and_then(|t| serde_json::from_str::<BTreeMap<String, i64>>(&t).ok())
      .unwrap_or_default();
    let release_after = std::env::var("KETAI_ROMANIZE_RELEASE_MS")
      .ok()
      .and_then(|v| v.parse().ok())
      .map(Duration::from_millis)
      .unwrap_or(Duration::from_secs(5));
    let mut w = Self {
      jobs,
      dir: None,
      queue: Queue::default(),
      analyzer: None,
      release_after,
      last_used: Instant::now(),
      pending: HashSet::new(),
      failed: HashSet::new(),
      path,
      offsets,
      seen: None,
    };
    w.refresh_dir();
    w
  }

  /// Toma la huella de la pista; true si hay que emitir `lyrics.changed`.
  /// La primera vez que se ve una pista solo se guarda la foto: el cliente ya
  /// pidio la letra al cambiar de pista.
  fn watch(&mut self, track_id: &str, path: &Path, force: bool) -> bool {
    if force {
      // Puede que ahora si se pueda romanizar (por ejemplo, se instalo un
      // diccionario): se vuelve a intentar lo que fallo.
      self.failed.clear();
    }
    let now = fingerprint(path);
    let changed = match &self.seen {
      Some((id, before)) if id == track_id => {
        // Que desaparezca una letra o el audio no se avisa: el cliente sigue
        // con la letra que ya tiene en memoria.
        let vanished = now.audio.is_none() || (now.lyrics.is_empty() && !before.lyrics.is_empty());
        *before != now && !vanished
      }
      _ => false,
    };
    self.seen = Some((track_id.to_string(), now));
    force || changed
  }

  fn run(&mut self, job: &Job) -> Done {
    let id = job.request_id;
    let track_id = job.params.get("track_id").and_then(Value::as_str).unwrap_or_default().to_string();
    let mut changed = None;
    let dir = self.refresh_dir();
    let result = match job.method.as_str() {
      "lyrics.dir" => Ok(self.dir.as_ref().map(DirStatus::to_json).unwrap_or(Value::Null)),
      "lyrics.layers" => self.discover(id, &job.track, &track_id).map(|layers| match layers {
        None => json!({"layers": []}),
        Some(layers) => {
          let offered = package::offered(&layers);
          json!({"layers": offered.iter().map(|(l, t)| layer_json(l, t.as_str())).collect::<Vec<_>>()})
        }
      }),
      "lyrics.get" => self.get(id, job),
      "lyrics.set_offset" => match job.params.get("offset_ms").and_then(Value::as_i64) {
        Some(offset) => {
          if offset == 0 {
            self.offsets.remove(&job.track.uri);
          } else {
            self.offsets.insert(job.track.uri.clone(), offset);
          }
          self.save();
          changed = Some(track_id);
          Ok(json!({}))
        }
        None => Err(ErrorReply::new(Some(id), codes::INVALID_PARAMS, "offset_ms must be an integer")),
      },
      "lyrics.import" => {
        let r = self.import(id, job);
        if r.is_ok() {
          changed = Some(track_id);
        }
        r
      }
      _ => Err(ErrorReply::new(Some(id), codes::METHOD_NOT_FOUND, "method not found")),
    };
    Done { client: Some(job.client), request_id: id, result, changed, dir }
  }

  /// Resuelve la carpeta de letras si hace falta. Devuelve el estado nuevo
  /// si cambio (para avisar a los clientes).
  fn refresh_dir(&mut self) -> Option<Value> {
    let configured = lyrics_dir::configured_from_config();
    if let Some(d) = &self.dir
      && d.configured == configured
      && d.error.is_none()
    {
      return None;
    }
    let (Some(default), Some(state)) = (lyrics_dir::default_dir(), lyrics_dir::state_file()) else { return None };
    let status = lyrics_dir::resolve(configured.as_deref(), &default, &state);
    let changed = self.dir.as_ref() != Some(&status);
    let json = status.to_json();
    self.dir = Some(status);
    changed.then_some(json)
  }

  /// Donde va (o esta) el TTML generado de la pista: en la carpeta de letras,
  /// o si no se puede usar, en la carpeta de la sesion.
  fn generated_path(&self, audio: &Path) -> Option<PathBuf> {
    let base = self.generated_base()?;
    let folders = crate::store::open_default().folders().unwrap_or_default();
    Some(lyrics_dir::track_path(&base, audio, &folders))
  }

  /// Pone en la cola la romanizacion si la letra (ya en el TTML de la
  /// carpeta de letras) se puede romanizar y su romanizacion falta o quedo
  /// vieja.
  fn maybe_generate(&mut self, track_id: &str, audio: &Path, found: &[Layer], target: &Path) {
    if self.pending.contains(audio) || self.failed.contains(audio) {
      return;
    }
    let Some(original) = found.iter().find(|l| l.id == "original" && l.origin == Origin::Generated) else { return };
    let romanized = found.iter().any(|l| l.kind == Kind::Romanized && l.origin == Origin::Generated);
    if romanized && is_current_for(target, &original.doc) {
      return;
    }
    if romanizable(&original.doc).is_none() {
      return;
    }
    let japanese = romanizable(&original.doc) == Some(Lang::Japanese);
    self.pending.insert(audio.to_path_buf());
    self.queue.push(Gen { track_id: Some(track_id.to_string()), path: audio.to_path_buf(), target: target.to_path_buf(), japanese });
    // Ya que se carga el diccionario, se romaniza todo el japones pendiente.
    if japanese {
      let _ = self.jobs.send(Work::Library);
    }
  }

  /// Vuelve a mandar un trabajo al thread (llego mientras se esperaba).
  fn requeue(&self, work: Work) {
    let _ = self.jobs.send(work);
  }

  /// Suelta el analizador japones y devuelve la memoria al sistema.
  fn unload(&mut self) {
    if let Some((_, analyzer, in_use)) = self.analyzer.take() {
      drop(analyzer);
      release_heap();
      // Recien ahora se puede borrar el diccionario.
      drop(in_use);
    }
  }

  /// El analizador del diccionario japones en uso, cargandolo si hace falta
  /// (o si se cambio de diccionario). None si no hay o no se puede cargar.
  fn japanese_analyzer(&mut self) -> Option<&ketai_romanize::japanese::Analyzer> {
    let wanted = crate::dictionaries::installed_japanese()?;
    if self.analyzer.as_ref().is_some_and(|(dir, _, g)| *dir != wanted || g.wanted_gone()) {
      self.unload();
    }
    if self.analyzer.is_none() {
      // Se marca en uso antes de cargarlo: mientras tanto nadie lo borra. Si
      // se esta por borrar (volver a descargar o quitar) no se carga.
      let (dir, in_use) = crate::dictionaries::acquire_japanese()?;
      match ketai_romanize::japanese::Analyzer::load(&dir) {
        Ok(a) => self.analyzer = Some((dir, a, in_use)),
        Err(e) => {
          eprintln!("ketaid: could not load the Japanese dictionary {}: {e}", dir.display());
          crate::dictionaries::mark_broken(&dir);
          return None;
        }
      }
    }
    self.last_used = Instant::now();
    self.analyzer.as_ref().map(|(_, a, _)| a)
  }

  /// Pasada por toda la biblioteca, si `[lyrics] romanize_library` lo
  /// permite: convierte a TTML la letra que falte y encola (en el lote) lo
  /// que falta romanizar. Los TTML de canciones que ya no estan no se borran:
  /// pueden ser la unica copia de su letra.
  fn library_pass(&mut self) {
    self.refresh_dir();
    if !lyrics_dir::romanize_library_from_config() {
      return;
    }
    let Some(base) = self.generated_base() else { return };
    let store = crate::store::open_default();
    let folders = store.folders().unwrap_or_default();
    let Some(Ok((tracks, _))) = store.tracks(None, 0, i64::MAX as u64) else { return };
    for entry in tracks {
      if self.pending.contains(&entry.path) || self.failed.contains(&entry.path) {
        continue;
      }
      let target = lyrics_dir::track_path(&base, &entry.path, &folders);
      if !self.ensure_canonical(&entry.path, &target) {
        continue;
      }
      let found = layers::discover_with(&entry.path, Some(&target));
      let Some(original) = found.layers.iter().find(|l| l.id == "original") else { continue };
      let Some(lang) = romanizable(&original.doc) else { continue };
      let romanized = found.layers.iter().any(|l| l.kind == Kind::Romanized && l.origin == Origin::Generated);
      if romanized && is_current_for(&target, &original.doc) {
        continue;
      }
      self.pending.insert(entry.path.clone());
      self.queue.push(Gen { track_id: None, path: entry.path, target, japanese: lang == Lang::Japanese });
    }
  }

  /// Deja la letra de la pista en un TTML en `target` (la carpeta de
  /// letras). Convierte las letras del usuario (original y traducciones) si
  /// no hay TTML o si cambiaron desde la ultima conversion; una letra
  /// convertida desde un archivo no la reemplaza la letra embebida. Con
  /// `[lyrics] delete_original` borra los archivos convertidos una vez que
  /// el TTML se escribio y se pudo leer. true si hay un TTML usable.
  fn ensure_canonical(&mut self, audio: &Path, target: &Path) -> bool {
    let external = layers::discover(audio);
    let existing = fs::read_to_string(target).ok();
    let parsed = existing.as_deref().and_then(ttml::parse).filter(|d| !d.lines.is_empty());
    let Some(ext_original) = external.layers.iter().find(|l| l.id == "original") else {
      // Sin letra del usuario: lo que haya en la carpeta de letras.
      return parsed.is_some();
    };
    let key = external_key(&external.layers);
    let convert = match (&parsed, existing.as_deref().and_then(ttml::source_meta)) {
      // TTML puesto por el usuario en la carpeta de letras (sin metadatos de
      // ketai): no se toca nunca, aunque no se pueda leer.
      (_, None) if existing.is_some() => false,
      (None, _) => true,
      (Some(_), None) => false,
      (Some(_), Some(meta)) => match &meta.external {
        Some(recorded) => {
          let covered = meta.origin.as_deref() == Some("sidecar") && ext_original.origin == Origin::Embedded;
          *recorded != key && !covered
        }
        // TTML de una version anterior (solo romanizacion): se rehace si la
        // letra del usuario cambio.
        None => !is_current_for(target, &ext_original.doc),
      },
    };
    if !convert {
      return parsed.is_some();
    }
    let Some(saved) = convert_to_ttml(&external, &key, target) else {
      return parsed.is_some() && existing.as_deref().and_then(ttml::source_meta).is_some_and(|m| m.external.is_some());
    };
    // Se volvio a convertir: la romanizacion se rehace (si fallo antes,
    // puede que ahora salga).
    self.failed.remove(audio);
    // Solo se borra si el TTML quedo en la carpeta de letras: la de la
    // sesion se pierde al cerrar la sesion.
    let durable = self.dir.as_ref().is_some_and(|d| d.using.is_some());
    if durable && lyrics_dir::delete_original_from_config() {
      delete_converted(audio, &external, &saved);
    }
    true
  }

  /// `lyrics.import`: guarda el texto pegado (TTML, LRC o texto plano) como
  /// la letra de la pista, en TTML en la carpeta de letras.
  fn import(&mut self, id: u64, job: &Job) -> Result<Value, ErrorReply> {
    let invalid = |msg: &str| ErrorReply::new(Some(id), codes::INVALID_PARAMS, msg.to_string());
    let text = job.params.get("text").and_then(Value::as_str).ok_or_else(|| invalid("text must be a string"))?;
    let Some(audio) = &job.track.path else { return Err(invalid("lyrics can only be added to local tracks")) };
    let (_, doc) = layers::parse_pasted(text).ok_or_else(|| invalid("text has no lyrics lines"))?;
    let target = self.generated_path(audio).ok_or_else(|| invalid("no lyrics folder available"))?;
    let mut doc = doc.without_offset();
    ttml::assign_keys(&mut doc);
    // Se anotan las letras del usuario de ahora: solo le ganan a la importada
    // si despues cambian.
    let external = layers::discover(audio);
    let source = Source { fingerprint: None, origin: Some("import".into()), external: Some(external_key(&external.layers)) };
    let content = ttml::write_doc(&doc, &source);
    if let Err(e) = target.parent().map_or(Ok(()), fs::create_dir_all).and_then(|_| crate::session::write_atomic(&target, content.as_bytes())) {
      eprintln!("ketaid: could not save the imported lyrics {}: {e}", target.display());
      return Err(ErrorReply::new(Some(id), codes::INTERNAL_ERROR, format!("could not save the lyrics: {e}")));
    }
    self.failed.remove(audio.as_path());
    Ok(json!({}))
  }

  /// Carpeta base de los TTML generados.
  fn generated_base(&self) -> Option<PathBuf> {
    match self.dir.as_ref().and_then(|d| d.using.clone()) {
      Some(using) => Some(using),
      None => std::env::var_os("XDG_RUNTIME_DIR").map(|d| PathBuf::from(d).join("ketai").join("lyrics")),
    }
  }

  /// Genera la romanizacion de la letra del TTML en `target` y la guarda en
  /// el mismo archivo, conservando sus traducciones y sus metadatos. false si
  /// no se pudo.
  fn generate(&mut self, audio: &Path, target: &Path) -> bool {
    if !self.ensure_canonical(audio, target) {
      return false;
    }
    let Some(existing) = fs::read_to_string(target).ok() else { return false };
    let Some(mut doc) = ttml::parse(&existing) else { return false };
    let meta = ttml::source_meta(&existing).unwrap_or_default();
    doc.extra.retain(|e| e.kind != Kind::Romanized);
    let Some(lang) = romanizable(&doc) else { return false };
    let source = source_key(&doc);
    // El analizador japones ocupa cientos de MB: se carga una vez para todo
    // el japones de la cola y se suelta poco despues de vaciarse.
    let analyzer = match lang {
      Lang::Japanese => match self.japanese_analyzer() {
        Some(a) => Some(a),
        None => return false,
      },
      _ => None,
    };
    let mut lines = Vec::with_capacity(doc.lines.len());
    for (i, line) in doc.lines.iter().enumerate() {
      let rom = match &analyzer {
        Some(a) => ketai_romanize::japanese::romanize_japanese(&line.text, a),
        None => match ketai_romanize::romanize(&line.text, lang) {
          Ok(rom) => rom,
          Err(_) => return false,
        },
      };
      let end = line_end(&doc, i);
      let words = match (line.start_ms, end) {
        (Some(start), Some(end)) => {
          let src_words: Option<Vec<TimedWord>> = line.words.as_ref().map(|ws| {
            ws.iter()
              .enumerate()
              .map(|(j, w)| TimedWord {
                start_ms: w.start_ms,
                end_ms: w.end_ms.or_else(|| ws.get(j + 1).map(|n| n.start_ms)).unwrap_or(end),
                text: w.text.clone(),
              })
              .collect()
          });
          let timed = ketai_romanize::align(&rom, &line.text, src_words.as_deref(), (start, end));
          Some(ketai_romanize::words(&timed).into_iter().map(|w| (w.start_ms, w.end_ms, w.text)).collect())
        }
        _ => None,
      };
      lines.push(RomanizedLine { text: rom.text(), words });
    }
    let text = ttml::write_romanized(&doc, &RomanizedLayer { source: Some(source), language: lang.romanized_code(), lines }, meta);
    let Some(dir) = target.parent() else { return false };
    if let Err(e) = fs::create_dir_all(dir).and_then(|_| crate::session::write_atomic(target, text.as_bytes())) {
      eprintln!("ketaid: could not save the generated lyrics {}: {e}", target.display());
      return false;
    }
    true
  }

  /// Capas de la pista. None si no tiene letra; error si solo hay origenes
  /// rotos.
  fn discover(&mut self, id: u64, track: &TrackRef, track_id: &str) -> Result<Option<Vec<Layer>>, ErrorReply> {
    // Pistas remotas: todavia no hay letras para ellas.
    let Some(path) = &track.path else { return Ok(None) };
    let target = self.generated_path(path);
    // Toda letra se usa desde su TTML en la carpeta de letras; si no se pudo
    // escribir, se usan las letras del usuario tal cual.
    let canonical = target.clone().filter(|t| self.ensure_canonical(path, t));
    let found = layers::discover_with(path, canonical.as_deref());
    if let Some(target) = &target {
      self.maybe_generate(track_id, path, &found.layers, target);
    }
    if found.layers.is_empty() {
      return if found.invalid {
        Err(ErrorReply::new(Some(id), INVALID_LYRICS, "lyrics found but none could be read"))
      } else {
        Ok(None)
      };
    }
    Ok(Some(found.layers))
  }

  fn get(&mut self, id: u64, job: &Job) -> Result<Value, ErrorReply> {
    let invalid = |msg: &str| ErrorReply::new(Some(id), codes::INVALID_PARAMS, msg.to_string());
    let primary = match job.params.get("primary") {
      None | Some(Value::Null) => "original".to_string(),
      Some(Value::String(s)) => s.clone(),
      Some(_) => return Err(invalid("primary must be a string")),
    };
    let secondary: Vec<String> = match job.params.get("secondary") {
      None | Some(Value::Null) => Vec::new(),
      Some(Value::Array(a)) => a
        .iter()
        .map(|v| v.as_str().map(str::to_string).ok_or_else(|| invalid("secondary must be a list of strings")))
        .collect::<Result<_, _>>()?,
      Some(_) => return Err(invalid("secondary must be a list of strings")),
    };
    let estimate = match job.params.get("estimate_words") {
      None | Some(Value::Null) => false,
      Some(Value::Bool(b)) => *b,
      Some(_) => return Err(invalid("estimate_words must be a boolean")),
    };

    let track_id = job.params.get("track_id").and_then(Value::as_str).unwrap_or_default().to_string();
    let Some(layers) = self.discover(id, &job.track, &track_id)? else { return Ok(Value::Null) };
    // Solo se pueden pedir capas que se ofrecen (las que se alinean).
    let offered: Vec<&str> = package::offered(&layers).iter().map(|(l, _)| l.id.as_str()).collect();
    for wanted in std::iter::once(&primary).chain(&secondary) {
      if !offered.contains(&wanted.as_str()) {
        return Err(ErrorReply::new(Some(id), LAYER_NOT_FOUND, format!("lyrics layer not found: {wanted}")));
      }
    }
    let user_offset = self.offsets.get(&job.track.uri).copied().unwrap_or(0);
    match package::build(&layers, &primary, &secondary, estimate, user_offset) {
      Ok(p) => Ok(package_json(&p)),
      Err(BuildError::UnknownLayer(l)) => Err(ErrorReply::new(Some(id), LAYER_NOT_FOUND, format!("lyrics layer not found: {l}"))),
      Err(BuildError::Repeated(_)) => Err(invalid("the same layer cannot be primary and secondary")),
    }
  }

  fn save(&self) {
    let Some(path) = &self.path else { return };
    let content = serde_json::to_string_pretty(&self.offsets).unwrap_or_default();
    if let Err(e) = crate::session::write_atomic(path, content.as_bytes()) {
      eprintln!("ketaid: could not save lyrics offsets: {e}");
    }
  }
}

/// Idioma a romanizar segun la escritura del original, si se puede.
/// Devuelve al sistema la memoria libre del heap. Al soltar el analizador
/// japones glibc se queda con la mayor parte (unos 160 MB de los 220 MB de
/// UniDic 2.1.2, unos 280 MB de los 750 MB de la 3.1.1) hasta que se le pide
/// devolverla.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn release_heap() {
  // SAFETY: malloc_trim solo devuelve paginas libres del heap al sistema.
  unsafe {
    libc::malloc_trim(0);
  }
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
fn release_heap() {}

fn romanizable(doc: &Doc) -> Option<Lang> {
  let text: String = doc.lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n");
  let lang = ketai_romanize::detect(&text)?;
  // Japones solo con un diccionario instalado; sin el no se genera nada.
  if lang == Lang::Japanese {
    return crate::dictionaries::installed_japanese().map(|_| lang);
  }
  ketai_romanize::romanize("", lang).ok().map(|_| lang)
}

/// Fin de la linea `i`: el suyo, el inicio de la siguiente o su ultima
/// palabra; sin nada de eso, dos segundos despues de empezar.
fn line_end(doc: &Doc, i: usize) -> Option<u64> {
  let line = &doc.lines[i];
  let start = line.start_ms?;
  line
    .end_ms
    .or_else(|| doc.lines[i + 1..].iter().find_map(|l| l.start_ms))
    .or_else(|| line.words.as_ref().and_then(|w| w.last()).and_then(|w| w.end_ms))
    .or(Some(start + 2000))
}

/// La romanizacion del TTML en `target` salio de `original`: su huella
/// coincide. No se miran fechas (un archivo movido o copiado puede traer una
/// fecha vieja).
fn is_current_for(target: &Path, original: &Doc) -> bool {
  let Some(recorded) = fs::read_to_string(target).ok().as_deref().and_then(ttml::source_of) else { return false };
  let key = source_key(original);
  // Japones sin diccionario instalado: la romanizacion ya hecha sigue
  // sirviendo (no se puede rehacer) si sale de la misma letra.
  key == recorded || (key.ends_with(':') && recorded.starts_with(&key))
}

/// Huella de lo que se usa para generar: la letra original y, en japones, la
/// version del diccionario en uso. Si se cambia de diccionario la huella deja
/// de coincidir y la romanizacion se vuelve a hacer con el nuevo.
fn source_key(doc: &Doc) -> String {
  let fp = ketai_core::lyrics::fingerprint(doc);
  let text: String = doc.lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n");
  match ketai_romanize::detect(&text) {
    Some(Lang::Japanese) => {
      let dict = crate::dictionaries::base_dir().and_then(|b| crate::dictionaries::active_id(&b)).unwrap_or_default();
      format!("{fp}:{dict}")
    }
    _ => fp,
  }
}

/// Huella de las letras del usuario que se convierten (original y
/// traducciones): si cambia, el TTML se vuelve a convertir.
fn external_key(found: &[Layer]) -> String {
  let mut parts: Vec<String> = found
    .iter()
    .filter(|l| matches!(l.kind, Kind::Original | Kind::Translation))
    .map(|l| format!("{}:{}", l.id, ketai_core::lyrics::fingerprint(&l.doc)))
    .collect();
  parts.sort();
  let joined = parts.join(";");
  let h = joined.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
  format!("{h:016x}")
}

/// Escribe en `target` el TTML con la original y las traducciones que se
/// alinean. Devuelve los ids de las capas guardadas (`original` y las
/// traducciones) si se escribio y se pudo volver a leer.
fn convert_to_ttml(external: &Found, key: &str, target: &Path) -> Option<Vec<String>> {
  let original = external.layers.iter().find(|l| l.id == "original")?;
  let mut doc = original.doc.without_offset();
  doc.extra.clear();
  ttml::assign_keys(&mut doc);
  for layer in external.layers.iter().filter(|l| l.kind == Kind::Translation) {
    if let Some(lines) = ttml::keyed_layer(&doc, &layer.doc) {
      doc.extra.push(ExtraLayer { kind: Kind::Translation, language: layer.id.clone(), doc: lines });
    }
  }
  let source = Source { fingerprint: None, origin: Some(original.origin.as_str().into()), external: Some(key.into()) };
  let content = ttml::write_doc(&doc, &source);
  let dir = target.parent()?;
  if let Err(e) = fs::create_dir_all(dir).and_then(|_| crate::session::write_atomic(target, content.as_bytes())) {
    eprintln!("ketaid: could not save the converted lyrics {}: {e}", target.display());
    return None;
  }
  // Se vuelve a leer: solo se da por guardado lo que se puede leer igual.
  let back = ttml::parse(&fs::read_to_string(target).ok()?)?;
  if back.lines.len() != original.doc.lines.len() {
    return None;
  }
  let mut saved = vec!["original".to_string()];
  saved.extend(back.extra.iter().filter(|e| e.kind == Kind::Translation).map(|e| e.language.clone()));
  Some(saved)
}

/// Un TTML del usuario puede traer capas propias (romanizaciones,
/// traducciones): solo se puede borrar si todas quedaron guardadas.
fn fully_saved(path: &Path, saved: &[String]) -> bool {
  let is_ttml = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("ttml"));
  if !is_ttml {
    return true;
  }
  match fs::read_to_string(path).ok().as_deref().and_then(ttml::parse) {
    Some(doc) => doc.extra.iter().all(|e| saved.contains(&e.language)),
    None => false,
  }
}

/// Borra los archivos de letra del usuario ya convertidos: los de la
/// original y los de las traducciones que entraron al TTML (`saved`), en
/// todos sus formatos. La letra embebida y las demas capas no se tocan.
fn delete_converted(audio: &Path, external: &Found, saved: &[String]) {
  let converted: Vec<&str> = external
    .layers
    .iter()
    .filter(|l| l.origin == Origin::Sidecar && saved.contains(&l.id))
    .map(|l| l.id.as_str())
    .collect();
  if !converted.contains(&"original") {
    return;
  }
  for (id, path) in layers::sidecar_files(audio) {
    if !converted.contains(&id.as_str()) || !fully_saved(&path, saved) {
      continue;
    }
    if let Err(e) = fs::remove_file(&path) {
      eprintln!("ketaid: could not delete the converted lyrics {}: {e}", path.display());
    }
  }
}

fn layer_json(l: &Layer, timing: &str) -> Value {
  json!({
    "id": l.id,
    "kind": l.kind.as_str(),
    "language": l.language,
    "timing": timing,
    "format": l.format.as_str(),
    "origin": l.origin.as_str(),
  })
}

fn package_json(p: &Package) -> Value {
  json!({
    "primary": p.primary,
    "secondary": p.secondary,
    "timing": p.timing,
    "offset_ms": p.offset_ms,
    "user_offset_ms": p.user_offset_ms,
    "agents": p.agents.iter().map(|(id, name)| json!({"id": id, "name": name})).collect::<Vec<_>>(),
    "lines": p.lines.iter().map(|l| json!({
      "start_ms": l.start_ms,
      "end_ms": l.end_ms,
      "text": l.text,
      "agent": l.agent,
      "background": l.background,
      "words": l.words.as_ref().map(|ws| ws.iter().map(|w| json!({
        "start_ms": w.start_ms, "end_ms": w.end_ms, "text": w.text,
      })).collect::<Vec<_>>()),
      "secondary": l.secondary.iter().map(|(k, v)| (k.clone(), Value::from(v.clone()))).collect::<Map<_, _>>(),
      "secondary_words": l.secondary_words.iter().map(|(k, ws)| (k.clone(), Value::from(ws.iter().map(|w| json!({
        "start_ms": w.start_ms, "end_ms": w.end_ms, "text": w.text,
      })).collect::<Vec<_>>()))).collect::<Map<_, _>>(),
    })).collect::<Vec<_>>(),
  })
}
