//! Motor de audio: un thread propio que es el unico dueno de la salida.
//!
//! La salida se abre recien cuando algo suena y se reutiliza para todas las
//! pistas (nunca un stream por pista). Tras un rato en pausa se cierra y al
//! reanudar se reabre la pista donde estaba. Asi ketai no tiene un stream
//! abierto sin sonar: cada stream que aparece o desaparece hace que el
//! servidor de sonido (PipeWire) reacomode su grafo, y eso corta un instante
//! el audio de otros programas.
//!
//! Cada carga lleva un numero de generacion. Los eventos que llegan con una
//! generacion vieja son de una pista anterior y el receptor los descarta.
//!
//! El seek nunca usa `Player::try_seek` de rodio: espera una confirmacion del
//! thread de audio que no llega si la pista termina justo durante el seek, y
//! el motor quedaba trabado para siempre. En su lugar se reabre la pista y se
//! la posiciona antes de entregarla al player, sin esperar a nadie.

use std::{
  path::PathBuf,
  sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
  thread,
  time::{Duration, Instant},
};

#[cfg(feature = "playback")]
use rodio::{DeviceSinkBuilder, MixerDeviceSink};
use rodio::{Player, Source, queue::SourcesQueueOutput};

use crate::{
  decoder::AudioSource,
  filter::{FilterSlot, Filtered},
  viz::{SharedRing, Tap},
};

/// Tiempo en pausa (o detenido) tras el que se cierra la salida.
const IDLE_CLOSE: Duration = Duration::from_secs(15);
/// Tamano de bloque pedido a la salida (~46 ms a 44,1 kHz). Con 1024 hubo
/// underruns con Bluetooth; como la salida solo esta abierta mientras suena,
/// el bloque mas grande no afecta al resto del sistema en pausa.
#[cfg(feature = "playback")]
const BUFFER_FRAMES: u32 = 2048;

/// Cada cuanto se informa la posicion mientras suena.
const POSITION_INTERVAL: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
  /// Dispositivo por defecto del sistema.
  System,
  /// Sin dispositivo: consume el audio en tiempo real y lo descarta.
  /// Se usa en los tests para no sonar por los parlantes.
  Null,
}

impl Backend {
  /// `KETAI_AUDIO_BACKEND=null` selecciona el backend nulo.
  pub fn from_env() -> Self {
    match std::env::var("KETAI_AUDIO_BACKEND").as_deref() {
      Ok("null") => Backend::Null,
      _ => Backend::System,
    }
  }
}

/// Salida provista por quien embebe el core. Se llama cada vez que el motor
/// abre la salida, con el audio del player: debe consumirlo al ritmo real
/// (normalmente en un thread propio) hasta que `next()` devuelva `None`,
/// que indica que el motor cerro la salida.
pub type OutputFn = std::sync::Arc<dyn Fn(SourcesQueueOutput) + Send + Sync>;

/// A donde va el audio.
#[derive(Clone)]
enum Output {
  Backend(Backend),
  External(OutputFn),
}

#[derive(Debug)]
pub enum Command {
  Load { generation: u64, path: PathBuf, start_ms: u64, play: bool },
  Play,
  Pause,
  Stop,
  Seek(u64),
  Volume(f32),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
  Loaded { generation: u64, duration_ms: Option<u64> },
  Failed { generation: u64, message: String },
  Position { generation: u64, position_ms: u64 },
  Ended { generation: u64 },
}

pub struct EngineHandle {
  tx: Sender<Command>,
  filter: FilterSlot,
}

impl EngineHandle {
  pub fn send(&self, cmd: Command) {
    // Si el motor murio no hay nada que hacer: el daemon lo reporta por los
    // eventos que dejan de llegar.
    let _ = self.tx.send(cmd);
  }

  /// Ranura del filtro de audio (vacia hasta que alguien pone uno).
  pub fn filter(&self) -> FilterSlot {
    self.filter.clone()
  }
}

/// Lanza el thread del motor. Los eventos salen por `events`; una copia
/// mono de lo que suena va a `ring` (para el visualizador).
pub fn spawn(backend: Backend, events: Sender<Event>, ring: SharedRing) -> EngineHandle {
  spawn_output(Output::Backend(backend), events, ring)
}

/// Como `spawn`, pero el audio va a una salida propia en lugar del
/// dispositivo del sistema (ver `OutputFn`).
pub fn spawn_with_output(output: OutputFn, events: Sender<Event>, ring: SharedRing) -> EngineHandle {
  spawn_output(Output::External(output), events, ring)
}

fn spawn_output(output: Output, events: Sender<Event>, ring: SharedRing) -> EngineHandle {
  let (tx, rx) = mpsc::channel();
  let filter = FilterSlot::default();
  let slot = filter.clone();
  thread::Builder::new()
    .name("ketai-engine".into())
    .spawn(move || {
      let mut engine = Engine::with_output(output, events, ring);
      engine.filter = slot;
      engine.run(rx)
    })
    .expect("spawn engine thread");
  EngineHandle { tx, filter }
}

struct Engine {
  output: Output,
  events: Sender<Event>,
  ring: SharedRing,
  // El sink del sistema debe vivir mientras se usa el player.
  #[cfg(feature = "playback")]
  _sink: Option<MixerDeviceSink>,
  player: Option<Player>,
  generation: u64,
  /// Pista cargada, para reabrirla en cada seek.
  path: Option<PathBuf>,
  /// Generacion de la ultima carga que ya informo Loaded.
  loaded_generation: u64,
  /// Posicion desde la que arranco la fuente actual. El player cuenta desde
  /// 0 cada fuente nueva, asi que la posicion real es `base_ms + get_pos`.
  base_ms: u64,
  loaded: bool,
  playing: bool,
  volume: f32,
  filter: FilterSlot,
  last_position: Instant,
  /// Pista cargada sin fuente en el player (salida cerrada o carga en
  /// pausa): posicion desde donde reabrirla al reproducir.
  resume_ms: Option<u64>,
  /// Desde cuando no suena (para cerrar la salida).
  idle_since: Option<Instant>,
  /// La salida informo un error (por ejemplo POLLERR porque el dispositivo
  /// desaparecio): hay que cerrarla y reabrirla.
  broken: std::sync::Arc<std::sync::atomic::AtomicBool>,
  /// Ultima reapertura, para no reintentar en bucle.
  last_recover: Option<Instant>,
}

impl Engine {
  #[cfg(test)]
  fn new(backend: Backend, events: Sender<Event>, ring: SharedRing) -> Self {
    Self::with_output(Output::Backend(backend), events, ring)
  }

  fn with_output(output: Output, events: Sender<Event>, ring: SharedRing) -> Self {
    Self {
      output,
      events,
      ring,
      #[cfg(feature = "playback")]
      _sink: None,
      player: None,
      generation: 0,
      path: None,
      loaded_generation: 0,
      base_ms: 0,
      loaded: false,
      playing: false,
      volume: 1.0,
      filter: FilterSlot::default(),
      last_position: Instant::now(),
      resume_ms: None,
      idle_since: None,
      broken: Default::default(),
      last_recover: None,
    }
  }

  fn run(mut self, rx: Receiver<Command>) {
    loop {
      match rx.recv_timeout(POSITION_INTERVAL / 2) {
        Ok(cmd) => self.handle(cmd),
        Err(RecvTimeoutError::Timeout) => {}
        Err(RecvTimeoutError::Disconnected) => return,
      }
      self.tick();
    }
  }

  fn handle(&mut self, cmd: Command) {
    match cmd {
      Command::Load { generation, path, start_ms, play } => {
        self.generation = generation;
        if let Err(message) = self.load(path, start_ms, play) {
          self.loaded = false;
          self.playing = false;
          self.emit(Event::Failed { generation, message });
        }
      }
      Command::Play => {
        if !self.loaded {
          return;
        }
        self.idle_since = None;
        match (self.resume_ms, self.path.clone()) {
          // Sin fuente en el player: se reabre la pista donde estaba.
          (Some(at), Some(path)) => {
            if let Err(message) = self.load(path, at, true) {
              self.loaded = false;
              self.emit(Event::Failed { generation: self.generation, message });
            }
          }
          _ => {
            if let Some(p) = &self.player {
              p.play();
              self.playing = true;
            }
          }
        }
      }
      Command::Pause => {
        if let Some(p) = &self.player {
          p.pause();
        }
        self.playing = false;
        self.idle_since = Some(Instant::now());
      }
      Command::Stop => {
        if let Some(p) = &self.player {
          p.clear();
        }
        self.loaded = false;
        self.playing = false;
        self.resume_ms = None;
        self.idle_since = Some(Instant::now());
      }
      Command::Seek(ms) => {
        if let (true, Some(path)) = (self.loaded, self.path.clone()) {
          let play = self.playing;
          if self.load(path, ms, play).is_err() {
            // La pista ya se abrio bien al cargarla: si ahora no se puede
            // posicionar (por ejemplo, mas alla del final), se da por
            // terminada y la cola sigue.
            if let Some(p) = &self.player {
              p.clear();
            }
            self.loaded = false;
            self.playing = false;
            self.emit(Event::Ended { generation: self.generation });
            return;
          }
          self.report_position();
        }
      }
      Command::Volume(v) => {
        self.volume = v;
        if let Some(p) = &self.player {
          p.set_volume(v);
        }
      }
    }
  }

  fn load(&mut self, path: PathBuf, start_ms: u64, play: bool) -> Result<(), String> {
    let mut source = AudioSource::open(&path).map_err(|e| e.to_string())?;
    let duration_ms = source.total_duration().map(|d| d.as_millis() as u64);
    if start_ms > 0 {
      source.try_seek(Duration::from_millis(start_ms)).map_err(|e| e.to_string())?;
    }
    let first = !self.loaded || self.loaded_generation != self.generation;
    if !play {
      // En pausa no se abre la salida: se recuerda donde arrancar.
      if let Some(p) = &self.player {
        p.clear();
      }
      self.path = Some(path);
      self.base_ms = start_ms;
      self.resume_ms = Some(start_ms);
      self.loaded = true;
      self.loaded_generation = self.generation;
      self.playing = false;
      self.idle_since.get_or_insert_with(Instant::now);
      if first {
        self.emit(Event::Loaded { generation: self.generation, duration_ms });
      }
      return Ok(());
    }
    self.ensure_player()?;
    self.path = Some(path);
    self.base_ms = start_ms;
    self.resume_ms = None;
    self.idle_since = None;
    let player = self.player.as_ref().expect("player ready");
    // clear() deja el player en pausa; se reanuda abajo si corresponde.
    player.clear();
    player.set_volume(self.volume);
    // Lo que quedaba de la pista anterior no debe aparecer en el espectro.
    self.ring.lock().unwrap_or_else(|e| e.into_inner()).clear();
    player.append(Tap::new(Filtered::new(source, self.filter.clone()), self.ring.clone()));
    player.play();
    self.loaded = true;
    self.loaded_generation = self.generation;
    self.playing = true;
    // Un seek reabre la pista, pero para el receptor sigue siendo la misma
    // carga: Loaded se informa una sola vez por generacion.
    if first {
      self.emit(Event::Loaded { generation: self.generation, duration_ms });
    }
    Ok(())
  }

  fn ensure_player(&mut self) -> Result<(), String> {
    if self.player.is_some() {
      return Ok(());
    }
    match self.output.clone() {
      #[cfg(not(feature = "playback"))]
      Output::Backend(Backend::System) => return Err("ketai-core built without the playback feature".into()),
      #[cfg(feature = "playback")]
      Output::Backend(Backend::System) => {
        // Con el bloque de PipeWire; si el dispositivo no lo acepta, el de
        // rodio.
        // Un error de la salida no se imprime en bucle: se avisa una vez y el
        // motor la reabre (ver `recover`).
        let broken = self.broken.clone();
        let on_error = move |e: rodio::cpal::StreamError| {
          if needs_reopen(&e) && !broken.swap(true, std::sync::atomic::Ordering::SeqCst) {
            eprintln!("ketaid: {} audio output error, reopening: {e}", utc_now());
          }
        };
        let mut sink = DeviceSinkBuilder::from_default_device()
          .and_then(|b| {
            b.with_buffer_size(rodio::cpal::BufferSize::Fixed(BUFFER_FRAMES)).with_error_callback(on_error.clone()).open_stream()
          })
          .or_else(|_| DeviceSinkBuilder::from_default_device().and_then(|b| b.with_error_callback(on_error).open_stream()))
          .map_err(|e| e.to_string())?;
        sink.log_on_drop(false);
        self.player = Some(Player::connect_new(sink.mixer()));
        self._sink = Some(sink);
      }
      Output::External(out) => {
        let (player, output) = Player::new();
        out(output);
        self.player = Some(player);
      }
      Output::Backend(Backend::Null) => {
        let (player, output) = Player::new();
        thread::Builder::new()
          .name("ketai-null-output".into())
          .spawn(move || null_output(output))
          .map_err(|e| e.to_string())?;
        self.player = Some(player);
      }
    }
    Ok(())
  }

  /// Cierra una salida rota y, si estaba sonando, la reabre en la misma
  /// posicion. Como mucho una vez por segundo.
  fn recover(&mut self) {
    if self.last_recover.is_some_and(|t| t.elapsed() < Duration::from_secs(1)) {
      return;
    }
    self.broken.store(false, std::sync::atomic::Ordering::SeqCst);
    self.last_recover = Some(Instant::now());
    let Some(player) = &self.player else { return };
    let at = self.resume_ms.unwrap_or(self.base_ms + player.get_pos().as_millis() as u64);
    self.close_output();
    if !self.loaded {
      return;
    }
    match (self.playing, self.path.clone()) {
      (true, Some(path)) => {
        if let Err(message) = self.load(path, at, true) {
          self.loaded = false;
          self.playing = false;
          self.emit(Event::Failed { generation: self.generation, message });
        }
      }
      _ => self.resume_ms = Some(at),
    }
  }

  fn tick(&mut self) {
    if self.broken.load(std::sync::atomic::Ordering::SeqCst) {
      self.recover();
    }
    let Some(player) = &self.player else { return };
    // Un rato sin sonar: se cierra la salida.
    if !self.playing && self.idle_since.is_some_and(|t| t.elapsed() >= IDLE_CLOSE) {
      if self.loaded && self.resume_ms.is_none() {
        self.resume_ms = Some(self.base_ms + player.get_pos().as_millis() as u64);
      }
      self.close_output();
      self.idle_since = None;
      return;
    }
    if self.loaded && self.resume_ms.is_none() && player.empty() {
      self.loaded = false;
      self.playing = false;
      self.emit(Event::Ended { generation: self.generation });
      return;
    }
    if self.playing && self.last_position.elapsed() >= POSITION_INTERVAL {
      self.report_position();
    }
  }

  fn close_output(&mut self) {
    self.player = None;
    #[cfg(feature = "playback")]
    {
      self._sink = None;
    }
  }

  fn report_position(&mut self) {
    let position_ms = match (self.resume_ms, &self.player) {
      (Some(at), _) => at,
      (None, Some(p)) => self.base_ms + p.get_pos().as_millis() as u64,
      (None, None) => return,
    };
    self.last_position = Instant::now();
    self.emit(Event::Position { generation: self.generation, position_ms });
  }

  fn emit(&self, event: Event) {
    let _ = self.events.send(event);
  }
}

/// Hora UTC `HH:MM:SS.mmm`, para cruzar el log con el de otros programas.
#[cfg(feature = "playback")]
fn utc_now() -> String {
  let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
  let s = d.as_secs() % 86_400;
  format!("{:02}:{:02}:{:02}.{:03}", s / 3600, s / 60 % 60, s % 60, d.subsec_millis())
}

/// Errores de la salida que la dejan inutilizable (el dispositivo ya no
/// esta, el stream quedo invalido, POLLERR). Un underrun no: el stream
/// sigue vivo y reabrirlo cortaria mas que el propio underrun.
#[cfg(feature = "playback")]
fn needs_reopen(e: &rodio::cpal::StreamError) -> bool {
  !matches!(e, rodio::cpal::StreamError::BufferUnderrun)
}

/// Consume la salida del player al ritmo real del audio y la descarta.
fn null_output(mut output: impl Source<Item = f32>) {
  const CHUNK: Duration = Duration::from_millis(10);
  let mut next = Instant::now();
  loop {
    let per_second = output.sample_rate().get() as u64 * output.channels().get() as u64;
    let samples = per_second / 100;
    for _ in 0..samples {
      if output.next().is_none() {
        // El player se destruyo.
        return;
      }
    }
    next += CHUNK;
    let now = Instant::now();
    if next > now {
      thread::sleep(next - now);
    } else {
      next = now;
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/vorbis.ogg")
  }

  fn engine() -> (Engine, Receiver<Event>) {
    let (tx, rx) = mpsc::channel();
    (Engine::new(Backend::Null, tx, SharedRing::default()), rx)
  }

  #[test]
  fn the_output_is_not_opened_until_something_plays() {
    // Abrir la salida cambia el grafo de audio del sistema (PipeWire) y
    // corta un instante el audio de otros programas: restaurar la sesion en
    // pausa no debe abrirla.
    let (mut e, rx) = engine();
    e.handle(Command::Load { generation: 1, path: fixture(), start_ms: 500, play: false });
    assert!(e.player.is_none(), "paused load must not open the output");
    assert!(matches!(rx.try_recv(), Ok(Event::Loaded { generation: 1, .. })));
    e.handle(Command::Seek(800));
    assert!(e.player.is_none());
    e.tick();
    assert!(rx.try_iter().all(|ev| !matches!(ev, Event::Ended { .. })), "a paused track has not ended");
    e.handle(Command::Play);
    assert!(e.player.is_some());
    assert_eq!(e.base_ms, 800, "resumes where it was");
  }

  #[test]
  fn the_output_closes_after_a_while_paused_and_resumes_in_place() {
    let (mut e, rx) = engine();
    e.handle(Command::Load { generation: 1, path: fixture(), start_ms: 0, play: true });
    assert!(e.player.is_some());
    thread::sleep(Duration::from_millis(300));
    e.handle(Command::Pause);
    e.idle_since = Some(Instant::now() - IDLE_CLOSE);
    e.tick();
    assert!(e.player.is_none(), "closed after being paused for a while");
    let at = e.resume_ms.expect("remembers where it was");
    assert!(at >= 200, "{at}");
    assert!(rx.try_iter().all(|ev| !matches!(ev, Event::Ended { .. })));
    e.handle(Command::Play);
    assert!(e.player.is_some());
    assert_eq!(e.base_ms, at);
  }

  #[test]
  fn a_broken_output_is_reopened_where_it_was() {
    // Un dispositivo que desaparece (Bluetooth que se desconecta) deja el
    // stream roto (POLLERR): se cierra y se reabre en la misma posicion.
    let (mut e, rx) = engine();
    e.handle(Command::Load { generation: 1, path: fixture(), start_ms: 0, play: true });
    thread::sleep(Duration::from_millis(300));
    e.broken.store(true, std::sync::atomic::Ordering::SeqCst);
    e.tick();
    assert!(e.player.is_some(), "reopened");
    assert!(e.playing);
    assert!(e.base_ms >= 200, "{}", e.base_ms);
    assert!(!e.broken.load(std::sync::atomic::Ordering::SeqCst));
    assert!(rx.try_iter().all(|ev| !matches!(ev, Event::Ended { .. } | Event::Failed { .. })));
    // En pausa: se cierra y se reabre al reproducir.
    e.handle(Command::Pause);
    e.broken.store(true, std::sync::atomic::Ordering::SeqCst);
    e.last_recover = None;
    e.tick();
    assert!(e.player.is_none());
    assert!(e.resume_ms.is_some());
  }

  #[test]
  fn an_external_output_receives_what_plays() {
    // Quien embebe el core (por ejemplo un sistema sin servidor de sonido)
    // entrega su propia salida: recibe el audio del player y lo escribe donde
    // quiera.
    let (count_tx, count_rx) = mpsc::channel();
    let output: OutputFn = std::sync::Arc::new(move |mut out: rodio::queue::SourcesQueueOutput| {
      let tx = count_tx.clone();
      thread::spawn(move || {
        let (rate, channels) = (out.sample_rate().get(), out.channels().get());
        let mut n = 0usize;
        while n < 4800 {
          if out.next().is_none() {
            break;
          }
          n += 1;
        }
        let _ = tx.send((rate, channels, n));
      });
    });
    let (tx, rx) = mpsc::channel();
    let handle = spawn_with_output(output, tx, SharedRing::default());
    handle.send(Command::Load { generation: 1, path: fixture(), start_ms: 0, play: true });
    let (rate, channels, n) = count_rx.recv_timeout(Duration::from_secs(5)).expect("samples reach the external output");
    assert_eq!(n, 4800);
    assert!(rate > 0 && channels > 0);
    assert!(matches!(rx.recv_timeout(Duration::from_secs(5)), Ok(Event::Loaded { generation: 1, .. })));
  }

  #[cfg(feature = "playback")]
  #[test]
  fn an_underrun_is_not_a_broken_output() {
    use rodio::cpal::{BackendSpecificError, StreamError};
    // Un bloque que llego tarde no rompe nada: reabrir cortaria mas.
    assert!(!needs_reopen(&StreamError::BufferUnderrun));
    assert!(needs_reopen(&StreamError::DeviceNotAvailable));
    assert!(needs_reopen(&StreamError::StreamInvalidated));
    assert!(needs_reopen(&StreamError::BackendSpecific { err: BackendSpecificError { description: "POLLERR".into() } }));
  }
}
