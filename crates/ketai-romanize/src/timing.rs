//! Tiempos de la romanizacion: cada tramo hereda el tiempo de los caracteres
//! del original de los que sale.

use std::ops::Range;

use crate::Romanization;

/// Una palabra con tiempo (como las `words` de una linea de letra). Su texto
/// incluye el espacio que la sigue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimedWord {
  pub start_ms: u64,
  pub end_ms: u64,
  pub text: String,
}

/// Un tramo de la romanizacion con su tiempo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimedSegment {
  pub source: Range<usize>,
  pub text: String,
  pub sustained: bool,
  pub start_ms: u64,
  pub end_ms: u64,
}

/// Da tiempos a los tramos de `rom` (romanizacion de `source`).
///
/// Con `words` (palabras del original con tiempo, que juntas forman
/// `source`), cada tramo toma el tiempo de sus caracteres: dentro de una
/// palabra se reparte por caracter visible. Sin palabras, o si no coinciden
/// con el texto, la linea (`line` = inicio y fin) se reparte segun el largo
/// de cada tramo romanizado.
pub fn align(rom: &Romanization, source: &str, words: Option<&[TimedWord]>, line: (u64, u64)) -> Vec<TimedSegment> {
  let words = words.filter(|w| w.iter().map(|w| w.text.as_str()).collect::<String>() == source);
  match words {
    Some(words) => by_words(rom, source, words),
    None => by_length(rom, line),
  }
}

fn visible(s: &str) -> u64 {
  s.chars().filter(|c| !c.is_whitespace()).count() as u64
}

fn by_words(rom: &Romanization, source: &str, words: &[TimedWord]) -> Vec<TimedSegment> {
  // Bytes del original que ocupa cada palabra.
  let mut spans = Vec::with_capacity(words.len());
  let mut at = 0;
  for w in words {
    spans.push((at..at + w.text.len(), w));
    at += w.text.len();
  }
  let time_at = |b: usize| -> u64 {
    let Some((range, w)) = spans.iter().rev().find(|(r, _)| r.start <= b) else { return 0 };
    let total = visible(&w.text);
    if total == 0 {
      return w.start_ms;
    }
    let done = visible(&source[range.start..b.min(range.end)]);
    w.start_ms + (w.end_ms.saturating_sub(w.start_ms)) * done / total
  };
  let mut out: Vec<TimedSegment> = Vec::with_capacity(rom.segments.len());
  let mut last = 0;
  for s in &rom.segments {
    // Nunca para atras, aunque las palabras se solapen.
    let start = time_at(s.source.start).max(last);
    let end = time_at(s.source.end).max(start);
    last = start;
    out.push(TimedSegment { source: s.source.clone(), text: s.text.clone(), sustained: s.sustained, start_ms: start, end_ms: end });
  }
  out
}

fn by_length(rom: &Romanization, (start, end): (u64, u64)) -> Vec<TimedSegment> {
  let total: u64 = rom.segments.iter().map(|s| visible(&s.text)).sum();
  let span = end.saturating_sub(start);
  let mut done = 0;
  rom
    .segments
    .iter()
    .map(|s| {
      let from = start + (span * done).checked_div(total).unwrap_or(0);
      done += visible(&s.text);
      let to = start + (span * done).checked_div(total).unwrap_or(0);
      TimedSegment { source: s.source.clone(), text: s.text.clone(), sustained: s.sustained, start_ms: from, end_ms: to }
    })
    .collect()
}

/// Junta los tramos en palabras (como las `words` de una linea): una palabra
/// termina con el espacio que la sigue, que queda en su texto. Una nota
/// sostenida pegada (`chu~`) es parte de la misma palabra.
pub fn words(timed: &[TimedSegment]) -> Vec<TimedWord> {
  let mut out: Vec<TimedWord> = Vec::new();
  let mut open = false;
  for t in timed {
    let space = !t.text.is_empty() && t.text.chars().all(char::is_whitespace);
    match out.last_mut() {
      Some(w) if open || space => {
        w.text.push_str(&t.text);
        w.end_ms = w.end_ms.max(t.end_ms);
      }
      _ => out.push(TimedWord { start_ms: t.start_ms, end_ms: t.end_ms, text: t.text.clone() }),
    }
    open = !space;
  }
  out
}

/// Palabras romanizadas con tiempo para una linea que empieza en `start` y
/// termina en `end`. `source_words` son las palabras con tiempo del original
/// (inicio y fin opcional, texto); sin fin, cada una termina donde empieza la
/// siguiente y la ultima al final de la linea. Devuelve (inicio, fin, texto).
pub fn timed_words(
  rom: &Romanization,
  source: &str,
  source_words: Option<&[(u64, Option<u64>, String)]>,
  start: u64,
  end: u64,
) -> Vec<(u64, u64, String)> {
  let words: Option<Vec<TimedWord>> = source_words.map(|ws| {
    ws.iter()
      .enumerate()
      .map(|(j, (s, e, text))| TimedWord {
        start_ms: *s,
        end_ms: e.or_else(|| ws.get(j + 1).map(|n| n.0)).unwrap_or(end),
        text: text.clone(),
      })
      .collect()
  });
  let timed = align(rom, source, words.as_deref(), (start, end));
  self::words(&timed).into_iter().map(|w| (w.start_ms, w.end_ms, w.text)).collect()
}
