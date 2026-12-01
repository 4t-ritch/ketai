//! Romanizacion de letras con alineacion por tramos.
//!
//! Cada [`Segment`] dice de que bytes del texto original sale, asi un
//! cliente puede darle a la romanizacion los mismos tiempos que al original
//! (modo karaoke) o resaltar el tramo que se canta. No depende de ketai: lo
//! pueden usar la TUI, un cliente grafico, uno movil u otro proyecto.

use std::ops::Range;

mod chinese;
mod cyrillic;
pub mod japanese;
mod korean;
mod timing;

pub use timing::{TimedSegment, TimedWord, align, timed_words, words};

/// Idiomas que se pueden detectar y romanizar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lang {
  Korean,
  Russian,
  Ukrainian,
  Japanese,
  Chinese,
}

impl Lang {
  /// Codigo BCP 47 del idioma.
  pub fn code(self) -> &'static str {
    match self {
      Lang::Korean => "ko",
      Lang::Russian => "ru",
      Lang::Ukrainian => "uk",
      Lang::Japanese => "ja",
      Lang::Chinese => "zh",
    }
  }

  /// Codigo BCP 47 de la romanizacion (por ejemplo `ko-Latn`).
  pub fn romanized_code(self) -> String {
    format!("{}-Latn", self.code())
  }
}

/// Un tramo de la romanizacion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
  /// Bytes del texto original de los que sale este tramo.
  pub source: Range<usize>,
  /// Texto romanizado (puede ser vacio, por ejemplo una h muda).
  pub text: String,
  /// El tramo marca una nota sostenida (`~`, `〜`, `ー`).
  pub sustained: bool,
}

/// Resultado de romanizar un texto: tramos en orden que cubren todo el
/// original, cada byte una sola vez.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Romanization {
  pub segments: Vec<Segment>,
}

impl Romanization {
  /// El texto romanizado completo.
  pub fn text(&self) -> String {
    self.segments.iter().map(|s| s.text.as_str()).collect()
  }
}

/// El idioma todavia no se puede romanizar (falta su implementacion o su
/// diccionario).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unsupported(pub Lang);

impl std::fmt::Display for Unsupported {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    write!(f, "romanization not available for {}", self.0.code())
  }
}

impl std::error::Error for Unsupported {}

/// Romaniza `text` como `lang`. Lo que no es de ese idioma (latin, numeros,
/// signos) pasa igual.
pub fn romanize(text: &str, lang: Lang) -> Result<Romanization, Unsupported> {
  match lang {
    Lang::Korean => Ok(korean::romanize(text)),
    Lang::Russian | Lang::Ukrainian => Ok(cyrillic::romanize(text, lang)),
    Lang::Chinese => Ok(chinese::romanize(text)),
    Lang::Japanese => Err(Unsupported(lang)),
  }
}

/// Idioma predominante del texto segun su escritura, o `None` si no hay
/// ninguna que se romanice (por ejemplo, todo en latin). Con kana es japones
/// aunque tenga kanji; solo kanji (hanzi) es chino.
pub fn detect(text: &str) -> Option<Lang> {
  let (mut hangul, mut kana, mut han, mut cyr, mut uk) = (0, 0, 0, 0, false);
  for c in text.chars() {
    match c {
      _ if is_hangul(c) => hangul += 1,
      _ if is_kana(c) => kana += 1,
      _ if is_han(c) => han += 1,
      '\u{0400}'..='\u{04FF}' => {
        cyr += 1;
        uk |= matches!(c, 'і' | 'І' | 'ї' | 'Ї' | 'є' | 'Є' | 'ґ' | 'Ґ');
      }
      _ => {}
    }
  }
  let japanese = if kana > 0 { kana + han } else { 0 };
  let chinese = if kana == 0 { han } else { 0 };
  let cyrillic = (cyr, if uk { Lang::Ukrainian } else { Lang::Russian });
  [(hangul, Lang::Korean), (japanese, Lang::Japanese), (chinese, Lang::Chinese), cyrillic]
    .into_iter()
    .filter(|(n, _)| *n > 0)
    .max_by_key(|(n, _)| *n)
    .map(|(_, l)| l)
}

pub(crate) fn is_hangul(c: char) -> bool {
  matches!(c, '\u{AC00}'..='\u{D7A3}' | '\u{1100}'..='\u{11FF}' | '\u{3130}'..='\u{318F}')
}

pub(crate) fn is_kana(c: char) -> bool {
  matches!(c, '\u{3040}'..='\u{30FF}' | '\u{31F0}'..='\u{31FF}' | '\u{FF66}'..='\u{FF9F}')
}

pub(crate) fn is_han(c: char) -> bool {
  matches!(c, '\u{4E00}'..='\u{9FFF}' | '\u{3400}'..='\u{4DBF}' | '\u{F900}'..='\u{FAFF}')
}

/// Marcas de nota sostenida que se escriben como `~`.
pub(crate) fn is_sustain(c: char) -> bool {
  matches!(c, '~' | '〜' | '～' | '∼')
}

/// Tramo de un caracter que no se romaniza: pasa igual, salvo las marcas de
/// sostenido, que salen como `~`.
pub(crate) fn passthrough(at: usize, c: char) -> Segment {
  let source = at..at + c.len_utf8();
  if is_sustain(c) {
    Segment { source, text: "~".into(), sustained: true }
  } else {
    Segment { source, text: c.to_string(), sustained: false }
  }
}
