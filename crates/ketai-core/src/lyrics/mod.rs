//! Letras: modelo comun y parsers de cada formato.
//!
//! Cada parser produce un `Doc`: lineas con tiempos opcionales y palabras
//! opcionales. Los tiempos de un `Doc` son los del archivo, sin offsets
//! aplicados; el offset del archivo viaja aparte en `offset_ms`.

pub mod id3;
pub mod layers;
pub mod lrc;
pub mod package;
pub mod text;
pub mod ttml;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Word {
  pub start_ms: u64,
  pub end_ms: Option<u64>,
  pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Line {
  /// Identificador de la linea en el origen (TTML `itunes:key`).
  pub key: Option<String>,
  pub start_ms: Option<u64>,
  pub end_ms: Option<u64>,
  pub text: String,
  /// Palabras con tiempo propio; `None` si el origen no las tiene.
  pub words: Option<Vec<Word>>,
  /// Agente (cantante) de TTML.
  pub agent: Option<String>,
  /// Coro de fondo (TTML `ttm:role="x-bg"`).
  pub background: bool,
  /// Cantidad de fragmentos (`<span>`) que la linea tenia en el origen,
  /// aunque no tuvieran tiempo. Se usa para el emparejamiento 1 a 1.
  pub fragments: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timing {
  None,
  Line,
  Word,
  /// Fragmentos emparejados 1 a 1 con la capa original, sin tiempo propio.
  WordPaired,
}

impl Timing {
  pub fn as_str(self) -> &'static str {
    match self {
      Timing::None => "none",
      Timing::Line => "line",
      Timing::Word => "word",
      Timing::WordPaired => "word-paired",
    }
  }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
  Text,
  Lrc,
  Ttml,
}

impl Format {
  pub fn as_str(self) -> &'static str {
    match self {
      Format::Text => "text",
      Format::Lrc => "lrc",
      Format::Ttml => "ttml",
    }
  }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Doc {
  pub lines: Vec<Line>,
  /// Offset del archivo (`[offset:]` de LRC). Positivo: la letra aparece
  /// antes.
  pub offset_ms: i64,
  /// Agentes de TTML: (id, nombre).
  pub agents: Vec<(String, String)>,
  /// Idioma declarado por el archivo (TTML `xml:lang`).
  pub language: Option<String>,
  /// Capas extra que trae el mismo archivo (TTML `translations` y
  /// `transliterations`).
  pub extra: Vec<ExtraLayer>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
  Original,
  Romanized,
  Translation,
}

impl Kind {
  pub fn as_str(self) -> &'static str {
    match self {
      Kind::Original => "original",
      Kind::Romanized => "romanized",
      Kind::Translation => "translation",
    }
  }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtraLayer {
  pub kind: Kind,
  pub language: String,
  pub doc: Doc,
}

impl Doc {
  /// Copia con el offset del archivo aplicado a todos los tiempos (minimo 0)
  /// y `offset_ms` en 0. TTML no tiene offset: se usa antes de escribirlo.
  pub fn without_offset(&self) -> Doc {
    let mut d = self.clone();
    let shift = |t: u64| (t as i64 - self.offset_ms).max(0) as u64;
    for line in &mut d.lines {
      line.start_ms = line.start_ms.map(shift);
      line.end_ms = line.end_ms.map(shift);
      for w in line.words.iter_mut().flatten() {
        w.start_ms = shift(w.start_ms);
        w.end_ms = w.end_ms.map(shift);
      }
    }
    d.offset_ms = 0;
    d
  }

  /// Fin de la linea `i`: el suyo, el inicio de la siguiente con tiempo o su
  /// ultima palabra; sin nada de eso, dos segundos despues de empezar. None
  /// si la linea no tiene inicio.
  pub fn line_end(&self, i: usize) -> Option<u64> {
    let line = &self.lines[i];
    let start = line.start_ms?;
    line
      .end_ms
      .or_else(|| self.lines[i + 1..].iter().find_map(|l| l.start_ms))
      .or_else(|| line.words.as_ref().and_then(|w| w.last()).and_then(|w| w.end_ms))
      .or(Some(start + 2000))
  }

  /// Nivel de tiempo propio del documento.
  pub fn timing(&self) -> Timing {
    if self.lines.iter().any(|l| l.words.as_ref().is_some_and(|w| !w.is_empty())) {
      Timing::Word
    } else if self.lines.iter().any(|l| l.start_ms.is_some()) {
      Timing::Line
    } else {
      Timing::None
    }
  }
}

/// Lee un tiempo con alguno de estos formatos y lo devuelve en ms:
/// `12.345`, `12.345s`, `1:02.345`, `01:02:03.4`, `mm:ss:xx` (LRC viejo).
pub fn parse_time(s: &str) -> Option<u64> {
  let s = s.trim();
  let s = s.strip_suffix('s').unwrap_or(s);
  let parts: Vec<&str> = s.split(':').collect();
  let seconds = |p: &str| -> Option<f64> {
    let v: f64 = p.parse().ok()?;
    (v >= 0.0 && v.is_finite()).then_some(v)
  };
  let int = |p: &str| -> Option<f64> { p.parse::<u64>().ok().map(|v| v as f64) };
  let total = match parts.as_slice() {
    [sec] => seconds(sec)?,
    [min, sec] => int(min)? * 60.0 + seconds(sec)?,
    // hh:mm:ss.xx, o mm:ss:xx (centesimas separadas por ':').
    [a, b, c] if c.contains('.') || a.len() > 2 => int(a)? * 3600.0 + int(b)? * 60.0 + seconds(c)?,
    [min, sec, cs] => int(min)? * 60.0 + int(sec)? + int(cs)? / 10f64.powi(cs.len() as i32),
    _ => return None,
  };
  Some((total * 1000.0).round() as u64)
}

/// Huella del contenido de una letra (textos y tiempos de lineas y palabras).
/// Lo generado a partir de una letra guarda esta huella: si la letra cambia,
/// la huella no coincide y lo generado se vuelve a hacer, aunque el archivo
/// nuevo tenga una fecha vieja. FNV-1a de 64 bits: estable entre versiones.
pub fn fingerprint(doc: &Doc) -> String {
  let mut h: u64 = 0xcbf2_9ce4_8422_2325;
  let mut eat = |bytes: &[u8]| {
    for b in bytes {
      h ^= u64::from(*b);
      h = h.wrapping_mul(0x0100_0000_01b3);
    }
  };
  let time = |t: Option<u64>| t.map_or(u64::MAX, |t| t).to_le_bytes();
  eat(&doc.offset_ms.to_le_bytes());
  for line in &doc.lines {
    eat(&time(line.start_ms));
    eat(&time(line.end_ms));
    eat(line.text.as_bytes());
    eat(&[0]);
    for w in line.words.iter().flatten() {
      eat(&w.start_ms.to_le_bytes());
      eat(&time(w.end_ms));
      eat(w.text.as_bytes());
      eat(&[1]);
    }
    eat(&[u8::from(line.background), 2]);
  }
  format!("{h:016x}")
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn without_offset_applies_the_file_offset_to_every_time() {
    let doc = lrc::parse("[offset:+500]\n[00:00.20]a\n[00:02.00]<00:02.00>b <00:02.60>c").unwrap();
    let d = doc.without_offset();
    assert_eq!(d.offset_ms, 0);
    assert_eq!((d.lines[0].start_ms, d.lines[1].start_ms), (Some(0), Some(1500)));
    let words: Vec<_> = d.lines[1].words.as_ref().unwrap().iter().map(|w| w.start_ms).collect();
    assert_eq!(words, [1500, 2100]);
  }

  #[test]
  fn parses_time_formats() {
    assert_eq!(parse_time("12.345"), Some(12345));
    assert_eq!(parse_time("12.3s"), Some(12300));
    assert_eq!(parse_time("1:02.5"), Some(62500));
    assert_eq!(parse_time("01:02:03.4"), Some(3723400));
    assert_eq!(parse_time("00:12:50"), Some(12500));
    assert_eq!(parse_time("abc"), None);
    assert_eq!(parse_time("-1"), None);
  }
}

