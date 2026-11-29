//! Cola de reproduccion: logica pura, sin I/O ni audio.
//!
//! Los indices se cuentan desde 0. `current` es la pista seleccionada (la
//! que suena, esta en pausa o quedo detenida).
//!
//! `tracks()` es siempre el orden de reproduccion. Con shuffle ese orden es
//! una mezcla explicita (visible para los clientes) y el orden original se
//! guarda aparte: al desactivar shuffle se restaura, y cada activacion mezcla
//! de nuevo. Los ids de las pistas tienen que ser unicos dentro de la cola.

use std::{
  collections::{HashMap, HashSet},
  path::PathBuf,
};

use crate::metadata::TrackInfo;

#[derive(Debug, Clone, PartialEq)]
pub struct Track {
  pub id: String,
  pub uri: String,
  /// Ruta local; `None` para origenes remotos.
  pub path: Option<PathBuf>,
  pub info: TrackInfo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Repeat {
  Off,
  Track,
  Queue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueError {
  OutOfRange,
  Duplicate,
}

/// Que paso con la pista actual al quitar elementos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CurrentAfterRemove {
  /// La pista actual no se quito (su indice puede haber cambiado).
  Kept,
  /// Se quito; `current` ahora apunta a la siguiente que quedo.
  Replaced,
  /// Se quito y no queda ninguna pista despues.
  Gone,
}

pub struct Queue {
  /// Orden de reproduccion (mezclado si hay shuffle).
  tracks: Vec<Track>,
  current: Option<usize>,
  repeat: Repeat,
  /// Con shuffle activo: el orden original, para restaurarlo al desactivarlo.
  original: Option<Vec<Track>>,
  rng: u64,
}

impl Default for Queue {
  fn default() -> Self {
    Self::new(0x9e37_79b9_7f4a_7c15)
  }
}

impl Queue {
  /// `seed` inicializa el generador del shuffle (los tests usan uno fijo).
  pub fn new(seed: u64) -> Self {
    Self {
      tracks: Vec::new(),
      current: None,
      repeat: Repeat::Off,
      original: None,
      rng: seed.max(1),
    }
  }

  pub fn tracks(&self) -> &[Track] {
    &self.tracks
  }

  pub fn current(&self) -> Option<usize> {
    self.current
  }

  pub fn current_track(&self) -> Option<&Track> {
    self.current.map(|i| &self.tracks[i])
  }

  pub fn repeat(&self) -> Repeat {
    self.repeat
  }

  pub fn set_repeat(&mut self, repeat: Repeat) {
    self.repeat = repeat;
  }

  pub fn shuffle(&self) -> bool {
    self.original.is_some()
  }

  /// Activar mezcla un orden nuevo con la pista actual primero; desactivar
  /// restaura el orden original y deja seleccionada la misma pista. Pedir el
  /// estado que ya esta no cambia nada.
  pub fn set_shuffle(&mut self, shuffle: bool) {
    match (shuffle, self.original.is_some()) {
      (true, false) => {
        self.original = Some(self.tracks.clone());
        self.shuffle_tracks();
      }
      (false, true) => {
        let id = self.current_track().map(|t| t.id.clone());
        self.tracks = self.original.take().unwrap_or_default();
        self.current = id.and_then(|id| self.tracks.iter().position(|t| t.id == id));
      }
      _ => {}
    }
  }

  /// Orden original con shuffle activo, como indices de `tracks()`: el
  /// elemento `i` es la posicion actual de la pista que va `i`-esima en el
  /// orden original. `None` sin shuffle. Sirve para guardar la sesion.
  pub fn original_order(&self) -> Option<Vec<usize>> {
    let original = self.original.as_ref()?;
    let mut at: HashMap<&str, usize> = HashMap::with_capacity(self.tracks.len());
    for (i, t) in self.tracks.iter().enumerate() {
      at.entry(t.id.as_str()).or_insert(i);
    }
    Some(original.iter().filter_map(|t| at.get(t.id.as_str()).copied()).collect())
  }

  /// Activa shuffle tomando `tracks()` como la mezcla ya hecha y
  /// `original_order` (ver `original_order`) como el orden original, sin
  /// mezclar de nuevo. Si el orden no es una permutacion valida, el orden
  /// original pasa a ser el actual.
  pub fn restore_shuffle(&mut self, original_order: &[usize]) {
    let n = self.tracks.len();
    let mut seen = vec![false; n];
    let valid = original_order.len() == n && original_order.iter().all(|&i| i < n && !std::mem::replace(&mut seen[i], true));
    self.original = Some(if valid {
      original_order.iter().map(|&i| self.tracks[i].clone()).collect()
    } else {
      self.tracks.clone()
    });
  }

  pub fn is_empty(&self) -> bool {
    self.tracks.is_empty()
  }

  pub fn len(&self) -> usize {
    self.tracks.len()
  }

  /// Inserta las pistas juntas a partir de `position` (al final si es None).
  pub fn add(&mut self, tracks: Vec<Track>, position: Option<usize>) -> Result<usize, QueueError> {
    let at = position.unwrap_or(self.tracks.len());
    if at > self.tracks.len() {
      return Err(QueueError::OutOfRange);
    }
    let count = tracks.len();
    if let Some(original) = &mut self.original {
      // En el orden original van despues de la pista que las precede en la
      // mezcla (al principio si no hay ninguna antes).
      let to = match at {
        0 => 0,
        _ => {
          let before = &self.tracks[at - 1].id;
          original.iter().position(|t| &t.id == before).map_or(original.len(), |p| p + 1)
        }
      };
      let to = if at == self.tracks.len() { original.len() } else { to };
      original.splice(to..to, tracks.iter().cloned());
    }
    self.tracks.splice(at..at, tracks);
    if let Some(cur) = self.current
      && cur >= at
    {
      self.current = Some(cur + count);
    }
    Ok(count)
  }

  /// Quita las pistas en `indexes` (contados antes de quitar nada).
  pub fn remove(&mut self, indexes: &[usize]) -> Result<CurrentAfterRemove, QueueError> {
    let mut seen = HashSet::new();
    for &i in indexes {
      if i >= self.tracks.len() {
        return Err(QueueError::OutOfRange);
      }
      if !seen.insert(i) {
        return Err(QueueError::Duplicate);
      }
    }

    let old_current = self.current;
    let mut kept = Vec::with_capacity(self.tracks.len() - indexes.len());
    let mut new_current = None;
    let mut current_removed = false;
    for (i, track) in std::mem::take(&mut self.tracks).into_iter().enumerate() {
      if seen.contains(&i) {
        if Some(i) == old_current {
          current_removed = true;
        }
        if let Some(original) = &mut self.original
          && let Some(p) = original.iter().position(|t| t.id == track.id)
        {
          original.remove(p);
        }
        continue;
      }
      // La siguiente pista que queda despues de la actual quitada.
      if Some(i) == old_current || (current_removed && new_current.is_none()) {
        new_current = Some(kept.len());
      }
      kept.push(track);
    }
    self.tracks = kept;
    self.current = new_current;
    // La pista que reemplaza a la actual entra al historial del shuffle,
    // asi `previous` vuelve a la anterior real y no se salta una.
    if current_removed && let Some(i) = new_current {
      self.select(i);
    }

    Ok(match (old_current, current_removed, new_current) {
      (None, _, _) | (Some(_), false, _) => CurrentAfterRemove::Kept,
      (Some(_), true, Some(_)) => CurrentAfterRemove::Replaced,
      (Some(_), true, None) => CurrentAfterRemove::Gone,
    })
  }

  /// Saca la pista en `from` y la inserta en `to`.
  pub fn move_track(&mut self, from: usize, to: usize) -> Result<(), QueueError> {
    if from >= self.tracks.len() || to >= self.tracks.len() {
      return Err(QueueError::OutOfRange);
    }
    let track = self.tracks.remove(from);
    self.tracks.insert(to, track);
    if let Some(cur) = self.current {
      self.current = Some(if cur == from {
        to
      } else if from < cur && to >= cur {
        cur - 1
      } else if from > cur && to <= cur {
        cur + 1
      } else {
        cur
      });
    }
    Ok(())
  }

  pub fn clear(&mut self) {
    self.tracks.clear();
    self.current = None;
    if let Some(original) = &mut self.original {
      original.clear();
    }
  }

  pub fn jump(&mut self, index: usize) -> Result<(), QueueError> {
    if index >= self.tracks.len() {
      return Err(QueueError::OutOfRange);
    }
    self.select(index);
    Ok(())
  }

  /// Selecciona la primera pista si no hay ninguna seleccionada.
  pub fn select_first(&mut self) -> Option<usize> {
    if self.current.is_none() && !self.tracks.is_empty() {
      self.select(0);
    }
    self.current
  }

  /// Pista siguiente pedida por el usuario. Ignora `Repeat::Track`.
  #[allow(clippy::should_implement_trait)]
  /// Devuelve None si no hay siguiente (y no cambia la seleccion).
  pub fn next(&mut self) -> Option<usize> {
    let next = self.next_in_order()?;
    self.select(next);
    Some(next)
  }

  /// Pista siguiente cuando la actual termina sola.
  pub fn next_on_end(&mut self) -> Option<usize> {
    if self.repeat == Repeat::Track {
      return self.current;
    }
    self.next()
  }

  /// Pista anterior. None si no hay anterior.
  pub fn previous(&mut self) -> Option<usize> {
    let cur = self.current?;
    let prev = if cur > 0 {
      cur - 1
    } else if self.repeat == Repeat::Queue {
      self.tracks.len() - 1
    } else {
      return None;
    };
    self.current = Some(prev);
    Some(prev)
  }

  fn next_in_order(&self) -> Option<usize> {
    let cur = self.current?;
    if cur + 1 < self.tracks.len() {
      Some(cur + 1)
    } else if self.repeat == Repeat::Queue && !self.tracks.is_empty() {
      Some(0)
    } else {
      None
    }
  }

  fn select(&mut self, index: usize) {
    self.current = Some(index);
  }

  /// Mezcla `tracks` (Fisher-Yates) con la pista actual primero.
  fn shuffle_tracks(&mut self) {
    if let Some(cur) = self.current {
      self.tracks.swap(0, cur);
      self.current = Some(0);
    }
    let from = usize::from(self.current.is_some());
    for i in (from + 1..self.tracks.len()).rev() {
      let j = from + (self.random() % (i - from + 1) as u64) as usize;
      self.tracks.swap(i, j);
    }
  }

  /// xorshift64: suficiente para mezclar, sin dependencias.
  fn random(&mut self) -> u64 {
    let mut x = self.rng;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    self.rng = x;
    x
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn track(n: u32) -> Track {
    Track {
      id: format!("t_{n}"),
      uri: format!("file:///{n}.ogg"),
      path: None,
      info: TrackInfo::default(),
    }
  }

  fn queue_of(n: u32) -> Queue {
    let mut q = Queue::new(42);
    q.add((0..n).map(track).collect(), None).unwrap();
    q
  }

  fn ids(q: &Queue) -> Vec<String> {
    q.tracks().iter().map(|t| t.id.clone()).collect()
  }

  #[test]
  fn add_inserts_in_order_and_shifts_current() {
    let mut q = queue_of(3);
    q.jump(1).unwrap();
    assert_eq!(q.add(vec![track(8), track(9)], Some(0)), Ok(2));
    assert_eq!(ids(&q), ["t_8", "t_9", "t_0", "t_1", "t_2"]);
    assert_eq!(q.current(), Some(3));
    assert_eq!(q.add(vec![track(7)], Some(9)), Err(QueueError::OutOfRange));
  }

  #[test]
  fn remove_counts_indexes_before_removing() {
    let mut q = queue_of(5);
    assert_eq!(q.remove(&[3, 1]), Ok(CurrentAfterRemove::Kept));
    assert_eq!(ids(&q), ["t_0", "t_2", "t_4"]);
  }

  #[test]
  fn remove_is_atomic_on_bad_indexes() {
    let mut q = queue_of(3);
    assert_eq!(q.remove(&[0, 7]), Err(QueueError::OutOfRange));
    assert_eq!(q.remove(&[1, 1]), Err(QueueError::Duplicate));
    assert_eq!(q.len(), 3);
  }

  #[test]
  fn removing_current_selects_next_remaining() {
    let mut q = queue_of(4);
    q.jump(1).unwrap();
    assert_eq!(q.remove(&[1, 2]), Ok(CurrentAfterRemove::Replaced));
    assert_eq!(q.current_track().unwrap().id, "t_3");
  }

  #[test]
  fn removing_current_with_nothing_after_is_gone() {
    let mut q = queue_of(3);
    q.jump(2).unwrap();
    assert_eq!(q.remove(&[2]), Ok(CurrentAfterRemove::Gone));
    assert_eq!(q.current(), None);
  }

  #[test]
  fn move_keeps_current_on_same_track() {
    let mut q = queue_of(4);
    q.jump(2).unwrap();
    q.move_track(0, 3).unwrap();
    assert_eq!(ids(&q), ["t_1", "t_2", "t_3", "t_0"]);
    assert_eq!(q.current_track().unwrap().id, "t_2");
    q.move_track(1, 0).unwrap();
    assert_eq!(q.current_track().unwrap().id, "t_2");
    assert_eq!(q.move_track(0, 4), Err(QueueError::OutOfRange));
  }

  #[test]
  fn next_stops_at_end_unless_repeat_queue() {
    let mut q = queue_of(2);
    q.select_first();
    assert_eq!(q.next(), Some(1));
    assert_eq!(q.next(), None);
    q.set_repeat(Repeat::Queue);
    assert_eq!(q.next(), Some(0));
  }

  #[test]
  fn repeat_track_only_applies_on_end() {
    let mut q = queue_of(2);
    q.select_first();
    q.set_repeat(Repeat::Track);
    assert_eq!(q.next_on_end(), Some(0));
    assert_eq!(q.next(), Some(1));
  }

  #[test]
  fn previous_goes_back_or_wraps_with_repeat_queue() {
    let mut q = queue_of(3);
    q.select_first();
    assert_eq!(q.previous(), None);
    q.set_repeat(Repeat::Queue);
    assert_eq!(q.previous(), Some(2));
    assert_eq!(q.previous(), Some(1));
  }

  #[test]
  fn shuffle_puts_current_first_and_keeps_every_track() {
    let mut q = queue_of(8);
    q.jump(3).unwrap();
    q.set_shuffle(true);
    assert!(q.shuffle());
    assert_eq!(q.current(), Some(0));
    assert_eq!(q.current_track().unwrap().id, "t_3");
    let mut shuffled = ids(&q);
    shuffled.sort();
    let mut all: Vec<String> = (0..8).map(|n| format!("t_{n}")).collect();
    all.sort();
    assert_eq!(shuffled, all);
  }

  #[test]
  fn shuffle_order_is_the_visible_play_order() {
    let mut q = queue_of(6);
    q.select_first();
    q.set_shuffle(true);
    let order = ids(&q);
    assert_ne!(order, ids(&queue_of(6)), "seed 42 mezcla 6 pistas");
    for expected in &order[1..] {
      q.next().unwrap();
      assert_eq!(&q.current_track().unwrap().id, expected);
    }
    assert_eq!(q.next(), None);
    q.previous().unwrap();
    assert_eq!(q.current_track().unwrap().id, order[4]);
  }

  #[test]
  fn disabling_shuffle_restores_original_order_and_keeps_current() {
    let mut q = queue_of(6);
    q.select_first();
    q.set_shuffle(true);
    q.next().unwrap();
    q.next().unwrap();
    let playing = q.current_track().unwrap().id.clone();
    q.set_shuffle(false);
    assert!(!q.shuffle());
    assert_eq!(ids(&q), ids(&queue_of(6)));
    assert_eq!(q.current_track().unwrap().id, playing);
  }

  #[test]
  fn each_activation_shuffles_again() {
    let mut q = queue_of(10);
    q.select_first();
    q.set_shuffle(true);
    let first = ids(&q);
    q.set_shuffle(false);
    q.set_shuffle(true);
    assert_ne!(ids(&q), first);
    // Pedir shuffle con shuffle activo no mezcla de nuevo.
    let second = ids(&q);
    q.set_shuffle(true);
    assert_eq!(ids(&q), second);
  }

  #[test]
  fn adding_while_shuffled_lands_in_both_orders() {
    let mut q = queue_of(4);
    q.select_first();
    q.set_shuffle(true);
    let after = q.tracks()[1].id.clone();
    q.add(vec![track(8)], Some(2)).unwrap();
    q.add(vec![track(9)], None).unwrap();
    assert_eq!(q.tracks()[2].id, "t_8");
    assert_eq!(q.tracks().last().unwrap().id, "t_9");
    q.set_shuffle(false);
    let original = ids(&q);
    let pos = original.iter().position(|id| *id == after).unwrap();
    assert_eq!(original[pos + 1], "t_8", "va despues de la que la precede en la mezcla");
    assert_eq!(original.last().unwrap(), "t_9");
    assert_eq!(original.len(), 6);
  }

  #[test]
  fn removing_and_moving_while_shuffled() {
    let mut q = queue_of(5);
    q.select_first();
    q.set_shuffle(true);
    let gone = q.tracks()[2].id.clone();
    q.remove(&[2]).unwrap();
    q.move_track(0, 3).unwrap();
    assert_eq!(q.current(), Some(3));
    q.set_shuffle(false);
    let expected: Vec<String> = ids(&queue_of(5)).into_iter().filter(|id| *id != gone).collect();
    assert_eq!(ids(&q), expected, "mover en la mezcla no cambia el orden original");
  }

  #[test]
  fn clearing_while_shuffled_keeps_shuffle_on() {
    let mut q = queue_of(3);
    q.set_shuffle(true);
    q.clear();
    assert!(q.shuffle());
    q.add(vec![track(7)], None).unwrap();
    q.set_shuffle(false);
    assert_eq!(ids(&q), vec!["t_7"]);
  }

  #[test]
  fn original_order_round_trips_through_restore_shuffle() {
    let mut q = queue_of(7);
    q.jump(2).unwrap();
    q.set_shuffle(true);
    let shuffled = ids(&q);
    let order = q.original_order().unwrap();

    // Como al restaurar una sesion: la mezcla se agrega tal cual.
    let mut r = Queue::new(1);
    r.add(q.tracks().to_vec(), None).unwrap();
    r.jump(0).unwrap();
    r.restore_shuffle(&order);
    assert!(r.shuffle());
    assert_eq!(ids(&r), shuffled, "restaurar no vuelve a mezclar");
    r.set_shuffle(false);
    assert_eq!(ids(&r), ids(&queue_of(7)));
    assert_eq!(r.current_track().unwrap().id, "t_2");
  }

  #[test]
  fn restore_shuffle_with_invalid_order_uses_current_order() {
    let mut q = queue_of(3);
    q.restore_shuffle(&[0, 0, 1]);
    assert!(q.shuffle());
    q.set_shuffle(false);
    assert_eq!(ids(&q), ids(&queue_of(3)));
    assert_eq!(queue_of(3).original_order(), None);
  }

  #[test]
  fn shuffle_single_track_with_repeat_queue_repeats() {
    let mut q = queue_of(1);
    q.set_shuffle(true);
    q.set_repeat(Repeat::Queue);
    q.select_first();
    assert_eq!(q.next(), Some(0));
  }

  #[test]
  fn shuffle_with_repeat_queue_wraps_to_the_start_of_the_mix() {
    let mut q = queue_of(3);
    q.select_first();
    q.set_shuffle(true);
    q.set_repeat(Repeat::Queue);
    let first = q.tracks()[0].id.clone();
    q.next().unwrap();
    q.next().unwrap();
    assert_eq!(q.next(), Some(0));
    assert_eq!(q.current_track().unwrap().id, first);
  }
}
