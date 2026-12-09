//! Espacio para un filtro de audio entre el decodificador y la salida (por
//! ejemplo un ecualizador). El nucleo no trae ninguno: quien usa el motor
//! pone el suyo con `EngineHandle::filter().set(...)`.

use std::{
  num::NonZero,
  sync::{Arc, Mutex},
  time::Duration,
};

use rodio::{Source, source::SeekError};

/// Procesa bloques de audio intercalado (cuadros completos) en el lugar.
pub trait Filter: Send {
  fn process(&mut self, samples: &mut [f32], channels: u16, sample_rate: u32);
  /// Olvida el estado interno (tras un seek o una pista nueva).
  fn reset(&mut self) {}
}

/// Ranura compartida: el motor la lee, la app pone o quita el filtro.
#[derive(Clone, Default)]
pub struct FilterSlot(Arc<Mutex<Option<Box<dyn Filter>>>>);

impl std::fmt::Debug for FilterSlot {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    f.write_str("FilterSlot")
  }
}

impl FilterSlot {
  /// Pone (o quita con `None`) el filtro; vale desde el siguiente bloque.
  pub fn set(&self, filter: Option<Box<dyn Filter>>) {
    *self.0.lock().unwrap_or_else(|e| e.into_inner()) = filter;
  }

  /// Cambia el filtro actual sin reemplazarlo (por ejemplo sus ganancias).
  /// Devuelve `None` si no hay filtro.
  pub fn with<R>(&self, f: impl FnOnce(&mut (dyn Filter + 'static)) -> R) -> Option<R> {
    let mut guard = self.0.lock().unwrap_or_else(|e| e.into_inner());
    guard.as_mut().map(|b| f(b.as_mut()))
  }

  fn run(&self, samples: &mut [f32], channels: u16, rate: u32) {
    if let Some(f) = self.0.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
      f.process(samples, channels, rate);
    }
  }

  fn reset(&self) {
    if let Some(f) = self.0.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
      f.reset();
    }
  }
}

/// Cuadros por bloque que se pasan al filtro (~12 ms a 44,1 kHz).
const BLOCK_FRAMES: usize = 512;

/// Fuente que pasa el audio por el filtro de la ranura, en bloques.
pub struct Filtered<S> {
  inner: S,
  slot: FilterSlot,
  block: Vec<f32>,
  at: usize,
}

impl<S: Source<Item = f32>> Filtered<S> {
  pub fn new(inner: S, slot: FilterSlot) -> Self {
    slot.reset();
    Self { inner, slot, block: Vec::with_capacity(BLOCK_FRAMES * 2), at: 0 }
  }

  fn fill(&mut self) {
    self.block.clear();
    self.at = 0;
    let channels = self.inner.channels().get();
    let rate = self.inner.sample_rate().get();
    let want = BLOCK_FRAMES * channels as usize;
    while self.block.len() < want {
      match self.inner.next() {
        Some(s) => self.block.push(s),
        None => break,
      }
    }
    // Solo cuadros completos al filtro; un resto al final pasa sin filtrar.
    let whole = self.block.len() - self.block.len() % channels as usize;
    if whole > 0 {
      self.slot.run(&mut self.block[..whole], channels, rate);
    }
  }
}

impl<S: Source<Item = f32>> Iterator for Filtered<S> {
  type Item = f32;

  fn next(&mut self) -> Option<f32> {
    if self.at >= self.block.len() {
      self.fill();
    }
    let s = *self.block.get(self.at)?;
    self.at += 1;
    Some(s)
  }
}

impl<S: Source<Item = f32>> Source for Filtered<S> {
  fn current_span_len(&self) -> Option<usize> {
    self.inner.current_span_len()
  }

  fn channels(&self) -> NonZero<u16> {
    self.inner.channels()
  }

  fn sample_rate(&self) -> NonZero<u32> {
    self.inner.sample_rate()
  }

  fn total_duration(&self) -> Option<Duration> {
    self.inner.total_duration()
  }

  fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
    self.block.clear();
    self.at = 0;
    self.slot.reset();
    self.inner.try_seek(pos)
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use rodio::buffer::SamplesBuffer;

  struct Half;
  impl Filter for Half {
    fn process(&mut self, samples: &mut [f32], _: u16, _: u32) {
      samples.iter_mut().for_each(|s| *s *= 0.5);
    }
  }

  fn source(n: usize) -> SamplesBuffer {
    SamplesBuffer::new(NonZero::new(2).unwrap(), NonZero::new(44_100).unwrap(), vec![1.0; n])
  }

  #[test]
  fn without_a_filter_the_audio_passes_unchanged() {
    let out: Vec<f32> = Filtered::new(source(3000), FilterSlot::default()).collect();
    assert_eq!(out, vec![1.0; 3000]);
  }

  #[test]
  fn the_filter_in_the_slot_processes_every_sample() {
    let slot = FilterSlot::default();
    slot.set(Some(Box::new(Half)));
    let out: Vec<f32> = Filtered::new(source(3000), slot).collect();
    assert_eq!(out, vec![0.5; 3000]);
  }

  #[test]
  fn a_filter_set_while_playing_applies_from_the_next_block() {
    let slot = FilterSlot::default();
    let mut f = Filtered::new(source(BLOCK_FRAMES * 2 * 2), slot.clone());
    let first: Vec<f32> = f.by_ref().take(BLOCK_FRAMES * 2).collect();
    slot.set(Some(Box::new(Half)));
    let rest: Vec<f32> = f.collect();
    assert!(first.iter().all(|s| *s == 1.0));
    assert!(rest.iter().all(|s| *s == 0.5));
  }
}
