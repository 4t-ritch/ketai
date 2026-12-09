//! Ecualizador: 5, 8 o 10 bandas (filtros peaking), refuerzo de graves
//! (low shelf) con su propio encendido, perfiles de fabrica y perfiles
//! guardados como JSON. Va en la ranura de filtro del engine
//! (`EngineHandle::filter()`), asi cualquier cliente lo puede usar.
//!
//! Para que no ensucie el sonido:
//! - los filtros calculan en `f64` (en `f32` los graves a 48 kHz meten ruido);
//! - antes de filtrar se baja el volumen exactamente lo que sube el pico de
//!   la curva completa (bandas + graves), asi la suma nunca satura;
//! - el refuerzo de graves usa una pendiente suave y un corte bajo 25 Hz para
//!   no gastar margen en frecuencias que no se oyen.

use std::f64::consts::PI;

use serde::{Deserialize, Serialize};

use crate::filter::Filter;

/// Ganancia maxima de una banda o del refuerzo de graves, en dB (+/-).
pub const MAX_DB: f32 = 12.0;
/// Frecuencia del refuerzo de graves.
const BASS_HZ: f64 = 90.0;
/// Corte bajo (subgraves inaudibles) cuando el refuerzo esta encendido.
const SUB_HZ: f64 = 25.0;
/// Cantidades de bandas soportadas.
pub const COUNTS: [usize; 3] = [5, 8, 10];

/// Frecuencias centrales para cada cantidad de bandas.
pub fn freqs(count: usize) -> &'static [f32] {
  match count {
    5 => &[60.0, 230.0, 910.0, 3600.0, 14000.0],
    8 => &[60.0, 150.0, 400.0, 1000.0, 2500.0, 6000.0, 12000.0, 16000.0],
    _ => &[31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0],
  }
}

/// Ancho de banda segun cuantas hay: con menos bandas cada una cubre mas.
fn q_for(count: usize) -> f64 {
  match count {
    5 => 0.75,
    8 => 1.0,
    _ => 1.41,
  }
}

/// Un perfil: ganancias por banda (5, 8 o 10) y el refuerzo de graves
/// (cuanto, en dB, y si esta encendido; apagarlo conserva el valor).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(from = "RawProfile")]
pub struct Profile {
  pub name: String,
  pub gains: Vec<f32>,
  pub bass: f32,
  pub bass_on: bool,
}

/// Lo que se lee del archivo: un perfil sin `bass_on` tiene el refuerzo
/// encendido si `bass` es mayor que 0.
#[derive(Deserialize)]
struct RawProfile {
  name: String,
  gains: Vec<f32>,
  #[serde(default)]
  bass: f32,
  bass_on: Option<bool>,
}

impl From<RawProfile> for Profile {
  fn from(r: RawProfile) -> Self {
    Self { bass_on: r.bass_on.unwrap_or(r.bass > 0.0), name: r.name, gains: r.gains, bass: r.bass }
  }
}

impl Profile {
  pub fn flat(count: usize) -> Self {
    Self { name: "Flat".into(), gains: vec![0.0; freqs(count).len()], bass: 0.0, bass_on: false }
  }

  /// Corrige lo que venga de un archivo: cantidad de bandas valida y
  /// ganancias dentro de +/- MAX_DB.
  pub fn sane(mut self) -> Self {
    if !COUNTS.contains(&self.gains.len()) {
      self.gains = resample(&self.gains, 10);
    }
    for g in &mut self.gains {
      *g = if g.is_finite() { g.clamp(-MAX_DB, MAX_DB) } else { 0.0 };
    }
    self.bass = if self.bass.is_finite() { self.bass.clamp(0.0, MAX_DB) } else { 0.0 };
    self
  }

  pub fn from_json(text: &str) -> Option<Self> {
    serde_json::from_str::<Self>(text).ok().map(Self::sane).filter(|p| !p.name.trim().is_empty())
  }

  pub fn to_json(&self) -> String {
    serde_json::to_string_pretty(&self.clone().sane()).unwrap_or_default()
  }
}

/// Lleva las ganancias a otra cantidad de bandas, interpolando sobre la
/// escala logaritmica de frecuencia (cambiar 10 -> 5 -> 10 conserva la forma).
pub fn resample(gains: &[f32], count: usize) -> Vec<f32> {
  let to = freqs(count);
  if gains.is_empty() {
    return vec![0.0; to.len()];
  }
  let from = freqs(gains.len());
  if from.len() != gains.len() {
    let avg = gains.iter().sum::<f32>() / gains.len() as f32;
    return vec![avg; to.len()];
  }
  to.iter()
    .map(|&f| {
      let x = f.ln();
      if x <= from[0].ln() {
        return gains[0];
      }
      for i in 1..from.len() {
        let (a, b) = (from[i - 1].ln(), from[i].ln());
        if x <= b {
          return gains[i - 1] + (gains[i] - gains[i - 1]) * (x - a) / (b - a);
        }
      }
      gains[gains.len() - 1]
    })
    .collect()
}

/// Perfiles de fabrica (10 bandas). Curvas suaves (+4,5 dB como mucho) y
/// sin refuerzo de graves: ese lo decide el usuario aparte.
pub fn presets() -> Vec<Profile> {
  let p = |name: &str, gains: [f32; 10]| Profile { name: name.into(), gains: gains.to_vec(), bass: 0.0, bass_on: false };
  vec![
    p("Flat", [0.0; 10]),
    p("Acoustic", [2.0, 2.0, 1.5, 0.5, 1.0, 1.0, 1.5, 2.0, 1.5, 1.0]),
    p("Classical", [2.5, 2.0, 1.0, 0.5, 0.0, 0.0, 0.0, 1.0, 2.0, 2.5]),
    p("Rock", [3.0, 2.5, 1.5, 0.0, -1.0, -0.5, 1.0, 2.0, 2.5, 3.0]),
    p("Pop", [-0.5, 0.5, 1.5, 2.5, 3.0, 2.5, 1.5, 0.5, 0.0, -0.5]),
    p("Jazz", [2.0, 1.5, 0.5, 1.0, -0.5, -0.5, 0.0, 1.0, 1.5, 2.0]),
    p("Electronic", [3.5, 3.0, 1.0, 0.0, -1.0, 0.5, 0.0, 1.0, 2.5, 3.0]),
    p("Hip-Hop", [3.5, 3.0, 1.5, 2.0, -0.5, -0.5, 0.5, 0.0, 1.0, 1.5]),
    p("Vocal", [-1.5, -1.0, 0.0, 1.0, 2.5, 3.0, 2.5, 1.0, 0.0, -1.0]),
    p("Bass", [4.5, 4.0, 3.0, 1.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    p("Treble", [0.0, 0.0, 0.0, 0.0, 0.0, 0.5, 1.5, 3.0, 4.0, 4.5]),
  ]
}

/// Coeficientes de un biquad (RBJ), normalizados por a0.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Coefs {
  b0: f64,
  b1: f64,
  b2: f64,
  a1: f64,
  a2: f64,
}

impl Coefs {
  fn norm(b0: f64, b1: f64, b2: f64, a0: f64, a1: f64, a2: f64) -> Self {
    Self { b0: b0 / a0, b1: b1 / a0, b2: b2 / a0, a1: a1 / a0, a2: a2 / a0 }
  }

  fn peaking(rate: f64, freq: f64, db: f64, q: f64) -> Self {
    let a = 10f64.powf(db / 40.0);
    let w = 2.0 * PI * freq / rate;
    let alpha = w.sin() / (2.0 * q);
    let cos = w.cos();
    Self::norm(1.0 + alpha * a, -2.0 * cos, 1.0 - alpha * a, 1.0 + alpha / a, -2.0 * cos, 1.0 - alpha / a)
  }

  /// Low shelf con pendiente S = 0.7 (mas suave que la estandar de 1).
  fn low_shelf(rate: f64, freq: f64, db: f64) -> Self {
    let a = 10f64.powf(db / 40.0);
    let w = 2.0 * PI * freq / rate;
    let cos = w.cos();
    let s = 0.7;
    let alpha = w.sin() / 2.0 * ((a + 1.0 / a) * (1.0 / s - 1.0) + 2.0).sqrt();
    let k = 2.0 * a.sqrt() * alpha;
    Self::norm(
      a * ((a + 1.0) - (a - 1.0) * cos + k),
      2.0 * a * ((a - 1.0) - (a + 1.0) * cos),
      a * ((a + 1.0) - (a - 1.0) * cos - k),
      (a + 1.0) + (a - 1.0) * cos + k,
      -2.0 * ((a - 1.0) + (a + 1.0) * cos),
      (a + 1.0) + (a - 1.0) * cos - k,
    )
  }

  /// Pasa altos de segundo orden (Butterworth).
  fn high_pass(rate: f64, freq: f64) -> Self {
    let w = 2.0 * PI * freq / rate;
    let cos = w.cos();
    let alpha = w.sin() / (2.0 * std::f64::consts::FRAC_1_SQRT_2);
    Self::norm((1.0 + cos) / 2.0, -(1.0 + cos), (1.0 + cos) / 2.0, 1.0 + alpha, -2.0 * cos, 1.0 - alpha)
  }

  /// Ganancia (lineal) a la frecuencia `f`.
  fn magnitude(&self, rate: f64, f: f64) -> f64 {
    let w = 2.0 * PI * f / rate;
    let (c1, s1, c2, s2) = (w.cos(), w.sin(), (2.0 * w).cos(), (2.0 * w).sin());
    let nr = self.b0 + self.b1 * c1 + self.b2 * c2;
    let ni = -(self.b1 * s1 + self.b2 * s2);
    let dr = 1.0 + self.a1 * c1 + self.a2 * c2;
    let di = -(self.a1 * s1 + self.a2 * s2);
    ((nr * nr + ni * ni) / (dr * dr + di * di)).sqrt()
  }
}

/// Estado de un biquad para un canal (forma directa II transpuesta).
#[derive(Clone, Copy, Default)]
struct State {
  z1: f64,
  z2: f64,
}

impl State {
  #[inline]
  fn run(&mut self, c: &Coefs, x: f64) -> f64 {
    let y = c.b0 * x + self.z1;
    self.z1 = c.b1 * x - c.a1 * y + self.z2;
    self.z2 = c.b2 * x - c.a2 * y;
    y
  }
}

/// Filtros de un perfil a una frecuencia de muestreo.
fn design(p: &Profile, rate: f64) -> Vec<Coefs> {
  let nyquist = rate / 2.0 * 0.95;
  let q = q_for(p.gains.len());
  let mut out: Vec<Coefs> = freqs(p.gains.len())
    .iter()
    .zip(&p.gains)
    .filter(|(f, g)| (**f as f64) < nyquist && g.abs() > 0.01)
    .map(|(f, g)| Coefs::peaking(rate, *f as f64, *g as f64, q))
    .collect();
  if p.bass_on && p.bass > 0.01 {
    out.push(Coefs::low_shelf(rate, BASS_HZ, p.bass as f64));
    out.push(Coefs::high_pass(rate, SUB_HZ));
  }
  out
}

/// Ganancia previa para que el pico de la curva completa quede en 0 dB.
fn headroom(coefs: &[Coefs], rate: f64) -> f64 {
  let top = (rate / 2.0 * 0.95).min(20_000.0);
  let steps = 240;
  let mut peak = 1.0f64;
  for i in 0..=steps {
    let f = 20.0 * (top / 20.0).powf(i as f64 / steps as f64);
    let m: f64 = coefs.iter().map(|c| c.magnitude(rate, f)).product();
    peak = peak.max(m);
  }
  1.0 / peak
}

/// El filtro que va en el engine.
pub struct Equalizer {
  profile: Profile,
  rate: u32,
  channels: usize,
  coefs: Vec<Coefs>,
  states: Vec<State>,
  pre: f64,
}

impl Equalizer {
  pub fn new(profile: Profile) -> Self {
    Self { profile: profile.sane(), rate: 0, channels: 0, coefs: Vec::new(), states: Vec::new(), pre: 1.0 }
  }

  /// Cambia el perfil sin cortar el sonido (conserva el estado de los
  /// filtros si su cantidad no cambia).
  pub fn set(&mut self, profile: Profile) {
    self.profile = profile.sane();
    self.rate = 0;
  }

  fn prepare(&mut self, channels: usize, rate: u32) {
    if rate == self.rate && channels == self.channels {
      return;
    }
    let r = rate as f64;
    let coefs = design(&self.profile, r);
    self.pre = headroom(&coefs, r);
    if coefs.len() * channels != self.states.len() {
      self.states = vec![State::default(); coefs.len() * channels];
    }
    self.coefs = coefs;
    self.rate = rate;
    self.channels = channels;
  }
}

impl Filter for Equalizer {
  fn process(&mut self, samples: &mut [f32], channels: u16, sample_rate: u32) {
    let ch = channels.max(1) as usize;
    self.prepare(ch, sample_rate);
    if self.coefs.is_empty() {
      return;
    }
    let n = self.coefs.len();
    for frame in samples.chunks_exact_mut(ch) {
      for (c, s) in frame.iter_mut().enumerate() {
        let mut x = *s as f64 * self.pre;
        for (i, k) in self.coefs.iter().enumerate() {
          x = self.states[c * n + i].run(k, x);
        }
        *s = x.clamp(-1.0, 1.0) as f32;
      }
    }
  }

  fn reset(&mut self) {
    self.states.iter_mut().for_each(|s| *s = State::default());
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use std::f32::consts::PI as PI32;

  fn profile(gains: Vec<f32>, bass: f32, bass_on: bool) -> Profile {
    Profile { name: "x".into(), gains, bass, bass_on }
  }

  /// Amplitud de salida de un seno de `freq` y amplitud `amp`.
  fn out_peak(eq: &mut Equalizer, freq: f32, amp: f32) -> f32 {
    let rate = 48_000;
    let n = rate as usize;
    let mut buf: Vec<f32> = (0..n).map(|i| amp * (2.0 * PI32 * freq * i as f32 / rate as f32).sin()).collect();
    eq.reset();
    eq.process(&mut buf, 1, rate);
    buf[n / 2..].iter().fold(0f32, |m, s| m.max(s.abs()))
  }

  fn db(x: f32) -> f32 {
    20.0 * x.log10()
  }

  #[test]
  fn a_flat_profile_leaves_the_audio_untouched() {
    let mut eq = Equalizer::new(Profile::flat(10));
    let mut buf = vec![0.3, -0.2, 0.1, 0.0];
    eq.process(&mut buf, 2, 44_100);
    assert_eq!(buf, vec![0.3, -0.2, 0.1, 0.0]);
  }

  #[test]
  fn a_band_raises_its_frequency_over_the_far_ones() {
    let mut gains = vec![0.0; 10];
    gains[5] = 9.0; // 1 kHz
    let mut eq = Equalizer::new(profile(gains, 0.0, false));
    let rel = db(out_peak(&mut eq, 1000.0, 0.1)) - db(out_peak(&mut eq, 60.0, 0.1));
    assert!((rel - 9.0).abs() < 0.7, "1 kHz over 60 Hz: {rel} dB");
  }

  #[test]
  fn the_peak_of_the_curve_never_goes_over_the_input() {
    // Perfil de graves + refuerzo encendido: lo que antes distorsionaba.
    let bass = presets().into_iter().find(|p| p.name == "Bass").unwrap();
    let mut eq = Equalizer::new(Profile { bass: 4.0, bass_on: true, ..bass });
    for f in [30.0, 50.0, 62.0, 90.0, 125.0, 1000.0] {
      let out = out_peak(&mut eq, f, 0.9);
      assert!(out <= 0.9 * 1.02, "{f} Hz: {out}");
    }
  }

  #[test]
  fn bass_boost_raises_the_lows_only_when_switched_on() {
    let mut on = Equalizer::new(profile(vec![0.0; 5], 8.0, true));
    let rel = db(out_peak(&mut on, 50.0, 0.1)) - db(out_peak(&mut on, 5000.0, 0.1));
    assert!(rel > 6.0, "on: {rel} dB");
    let mut off = Equalizer::new(profile(vec![0.0; 5], 8.0, false));
    let rel = db(out_peak(&mut off, 50.0, 0.1)) - db(out_peak(&mut off, 5000.0, 0.1));
    assert!(rel.abs() < 0.3, "off: {rel} dB");
  }

  #[test]
  fn resampling_keeps_the_shape_and_the_band_count() {
    let ten = presets().into_iter().find(|p| p.name == "Rock").unwrap().gains;
    let five = resample(&ten, 5);
    assert_eq!(five.len(), 5);
    assert_eq!(resample(&ten, 8).len(), 8);
    assert!(five[0] > 2.0 && five[4] > 2.0 && five[2] < 1.0, "{five:?}");
  }

  #[test]
  fn profiles_keep_the_bass_boost_through_json() {
    let p = Profile { name: "Mine".into(), gains: vec![1.0, 2.0, 3.0, 4.0, 5.0], bass: 3.0, bass_on: false };
    assert_eq!(Profile::from_json(&p.to_json()), Some(p));
  }

  #[test]
  fn old_files_without_the_switch_and_bad_values_are_fixed() {
    let old = Profile::from_json(r#"{"name":"x","gains":[40,-40,0,0,0],"bass":5}"#).unwrap();
    assert_eq!(old.gains[..2], [MAX_DB, -MAX_DB]);
    assert!(old.bass_on);
    assert_eq!(Profile::from_json("not json"), None);
  }

  #[test]
  fn presets_are_gentle_and_leave_the_bass_boost_alone() {
    let all = presets();
    for n in ["Flat", "Classical", "Rock", "Pop", "Jazz"] {
      assert!(all.iter().any(|p| p.name == n), "{n}");
    }
    assert!(all.iter().all(|p| !p.bass_on && p.gains.iter().all(|g| g.abs() <= 5.0)));
  }
}
