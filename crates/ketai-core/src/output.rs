//! Dispositivos de salida.
//!
//! Un thread propio habla con el servidor de sonido (PulseAudio, o PipeWire a
//! traves de pipewire-pulse). Lista los sinks, sigue cual es el default y
//! mueve los streams de este proceso al sink que corresponde:
//! - el elegido con `set_target`, si existe;
//! - si no, el default del sistema (y lo sigue si cambia).
//!
//! El stream de audio se abre una sola vez; cambiar de salida lo mueve, no lo
//! reabre.

use std::{
  sync::mpsc::{self, Receiver, Sender},
  thread,
};

use crate::engine::Backend;

#[cfg(all(target_os = "linux", feature = "playback"))]
mod pulse;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
  pub id: String,
  pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Snapshot {
  pub devices: Vec<Device>,
  pub default: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
  /// Cambio la lista de dispositivos o el default.
  Changed(Snapshot),
  /// No hay servidor de sonido con el que hablar.
  Unavailable(String),
}

enum Command {
  #[cfg_attr(not(all(target_os = "linux", feature = "playback")), allow(dead_code))]
  SetTarget(Option<String>),
}

pub struct OutputHandle {
  tx: Sender<Command>,
}

impl OutputHandle {
  /// `None` sigue el default del sistema.
  pub fn set_target(&self, id: Option<String>) {
    let _ = self.tx.send(Command::SetTarget(id));
  }
}

pub fn spawn(backend: Backend, events: Sender<Event>) -> OutputHandle {
  let (tx, rx) = mpsc::channel();
  thread::Builder::new()
    .name("ketai-output".into())
    .spawn(move || match backend {
      Backend::Null => fake(rx, events),
      Backend::System => {
        if let Err(msg) = system(rx, &events) {
          eprintln!("ketaid: output control unavailable: {msg}");
          let _ = events.send(Event::Unavailable(msg));
        }
      }
    })
    .expect("spawn output thread");
  OutputHandle { tx }
}

/// Backend de los tests: dispositivos fijos de `KETAI_FAKE_OUTPUTS`
/// (`id=Nombre;id2=Nombre2`, el primero es el default).
fn fake(rx: Receiver<Command>, events: Sender<Event>) {
  let devices: Vec<Device> = std::env::var("KETAI_FAKE_OUTPUTS")
    .unwrap_or_default()
    .split(';')
    .filter_map(|entry| {
      let (id, name) = entry.split_once('=')?;
      Some(Device { id: id.to_string(), name: name.to_string() })
    })
    .collect();
  let default = devices.first().map(|d| d.id.clone());
  let _ = events.send(Event::Changed(Snapshot { devices, default }));
  // Los comandos no hacen nada: no hay audio real que mover.
  for _ in rx {}
}

#[cfg(all(target_os = "linux", feature = "playback"))]
fn system(rx: Receiver<Command>, events: &Sender<Event>) -> Result<(), String> {
  pulse::pulse(rx, events)
}

/// Fuera de Linux todavia no hay control de salidas: el audio va al default
/// que elija el sistema.
#[cfg(not(all(target_os = "linux", feature = "playback")))]
fn system(rx: Receiver<Command>, _events: &Sender<Event>) -> Result<(), String> {
  drop(rx);
  Err("output control not supported on this platform".into())
}
