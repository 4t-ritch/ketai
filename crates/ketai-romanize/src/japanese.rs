//! Japones: de la lectura en kana a Hepburn modificado, y de las palabras
//! que da el analizador morfologico a tramos romanizados.
//!
//! El analizador (con el diccionario UniDic) es el que lee los kanji y dice
//! que palabras son particulas; este modulo no depende de el: recibe
//! [`Token`]s con la lectura en katakana. Las vocales largas se escriben
//! duplicadas (`koohii`), sin macron, para que se lean facil al cantar.

use std::ops::Range;

use crate::{Romanization, Segment, is_han, is_kana, is_sustain, passthrough};

#[cfg(feature = "japanese-dict")]
#[path = "unidic.rs"]
mod unidic;
#[cfg(feature = "japanese-dict")]
pub use unidic::{Analyzer, SYSTEM_DIC, VIBRATO_VERSION, build_from_zip, romanize_japanese};

/// Una palabra del analizador.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
  /// Bytes del texto original.
  pub source: Range<usize>,
  /// Lectura en katakana (o hiragana), si el diccionario la conoce.
  pub reading: Option<String>,
  /// Es una particula (は, へ, を se leen wa, e, o).
  pub particle: bool,
}

/// Silaba basica de un katakana (sin las chicas, que se combinan aparte).
fn base(c: char) -> Option<&'static str> {
  Some(match c {
    'ア' => "a", 'イ' => "i", 'ウ' => "u", 'エ' => "e", 'オ' => "o",
    'カ' => "ka", 'キ' => "ki", 'ク' => "ku", 'ケ' => "ke", 'コ' => "ko",
    'ガ' => "ga", 'ギ' => "gi", 'グ' => "gu", 'ゲ' => "ge", 'ゴ' => "go",
    'サ' => "sa", 'シ' => "shi", 'ス' => "su", 'セ' => "se", 'ソ' => "so",
    'ザ' => "za", 'ジ' => "ji", 'ズ' => "zu", 'ゼ' => "ze", 'ゾ' => "zo",
    'タ' => "ta", 'チ' => "chi", 'ツ' => "tsu", 'テ' => "te", 'ト' => "to",
    'ダ' => "da", 'ヂ' => "ji", 'ヅ' => "zu", 'デ' => "de", 'ド' => "do",
    'ナ' => "na", 'ニ' => "ni", 'ヌ' => "nu", 'ネ' => "ne", 'ノ' => "no",
    'ハ' => "ha", 'ヒ' => "hi", 'フ' => "fu", 'ヘ' => "he", 'ホ' => "ho",
    'バ' => "ba", 'ビ' => "bi", 'ブ' => "bu", 'ベ' => "be", 'ボ' => "bo",
    'パ' => "pa", 'ピ' => "pi", 'プ' => "pu", 'ペ' => "pe", 'ポ' => "po",
    'マ' => "ma", 'ミ' => "mi", 'ム' => "mu", 'メ' => "me", 'モ' => "mo",
    'ヤ' => "ya", 'ユ' => "yu", 'ヨ' => "yo",
    'ラ' => "ra", 'リ' => "ri", 'ル' => "ru", 'レ' => "re", 'ロ' => "ro",
    'ワ' => "wa", 'ヰ' => "i", 'ヱ' => "e", 'ヲ' => "o", 'ヴ' => "vu",
    'ァ' => "a", 'ィ' => "i", 'ゥ' => "u", 'ェ' => "e", 'ォ' => "o",
    'ャ' => "ya", 'ュ' => "yu", 'ョ' => "yo", 'ヮ' => "wa",
    _ => return None,
  })
}

/// Silaba con una kana chica despues (キャ, シェ, ファ, ティ...).
fn digraph(c: char, small: char) -> Option<String> {
  let b = base(c)?;
  let v = match small {
    'ャ' => "a", 'ュ' => "u", 'ョ' => "o",
    'ァ' => "a", 'ィ' => "i", 'ゥ' => "u", 'ェ' => "e", 'ォ' => "o",
    _ => return None,
  };
  let yoon = matches!(small, 'ャ' | 'ュ' | 'ョ');
  Some(match (c, yoon) {
    // シャ, ジャ, チャ: sin la y.
    ('シ' | 'ジ' | 'チ' | 'ヂ', _) => format!("{}{v}", &b[..b.len() - 1]),
    (_, true) if b.ends_with('i') => format!("{}y{v}", &b[..b.len() - 1]),
    ('フ', false) => format!("f{v}"),
    ('テ', false) => format!("t{v}"),
    ('デ', false) => format!("d{v}"),
    ('ト', false) => format!("t{v}"),
    ('ド', false) => format!("d{v}"),
    ('ウ', false) => format!("w{v}"),
    ('ヴ', false) => format!("v{v}"),
    _ => return None,
  })
}

/// Hiragana a katakana (misma tabla).
fn katakana(c: char) -> char {
  match c {
    '\u{3041}'..='\u{3096}' => char::from_u32(c as u32 + 0x60).unwrap_or(c),
    _ => c,
  }
}

/// Lectura en kana a Hepburn modificado.
pub fn kana_to_romaji(kana: &str) -> String {
  let chars: Vec<char> = kana.chars().map(katakana).collect();
  let mut out = String::new();
  let mut geminate = false;
  let mut i = 0;
  while i < chars.len() {
    let c = chars[i];
    let (syl, used) = match chars.get(i + 1).and_then(|&n| digraph(c, n)) {
      Some(d) => (Some(d), 2),
      None => (base(c).map(str::to_string), 1),
    };
    i += used;
    match c {
      // っ: dobla la consonante que sigue (tch delante de ch).
      'ッ' => {
        geminate = true;
        continue;
      }
      'ン' => {
        // n' si sigue una vocal o y (gen'in, shin'ya).
        let next = chars.get(i).and_then(|&n| base(n)).and_then(|s| s.chars().next());
        out.push_str(if next.is_some_and(|f| "aiueoy".contains(f)) { "n'" } else { "n" });
        continue;
      }
      // ー: alarga la vocal anterior.
      'ー' => {
        if let Some(v) = out.chars().last().filter(|v| "aiueo".contains(*v)) {
          out.push(v);
        }
        continue;
      }
      _ => {}
    }
    match syl {
      Some(s) => {
        if std::mem::take(&mut geminate) && let Some(f) = s.chars().next().filter(|f| !"aiueo".contains(*f)) {
          out.push(if s.starts_with("ch") { 't' } else { f });
        }
        out.push_str(&s);
      }
      None if is_sustain(c) => out.push('~'),
      None => out.push(c),
    }
  }
  out
}

fn japanese(c: char) -> bool {
  is_kana(c) || is_han(c) || c == '々'
}

/// Tramos romanizados a partir de las palabras del analizador. Entre dos
/// palabras japonesas seguidas va un espacio (queda en la primera); lo que no
/// es una palabra (espacios, latin, signos) pasa igual.
pub fn romanize_tokens(text: &str, tokens: &[Token]) -> Romanization {
  let mut tokens: Vec<&Token> = tokens.iter().filter(|t| t.source.end <= text.len() && t.source.start < t.source.end).collect();
  tokens.sort_by_key(|t| t.source.start);
  // Sin solapes: una palabra que empieza antes del final de la anterior se
  // descarta.
  let mut end = 0;
  tokens.retain(|t| {
    let keep = t.source.start >= end;
    if keep {
      end = t.source.end;
    }
    keep
  });
  let romaji: Vec<(String, bool)> = tokens.iter().map(|t| token_romaji(text, t)).collect();
  let mut segments = Vec::new();
  let mut at = 0;
  for (k, t) in tokens.iter().enumerate() {
    for (b, c) in text[at..t.source.start].char_indices() {
      segments.push(passthrough(at + b, c));
    }
    let surface = &text[t.source.clone()];
    let (mut rom, sokuon) = romaji[k].clone();
    let next = tokens.get(k + 1).filter(|n| n.source.start == t.source.end && text[n.source.clone()].chars().any(japanese));
    let next_rom = next.map(|_| romaji[k + 1].0.as_str());
    match next_rom.and_then(|r| r.chars().next().filter(|f| f.is_ascii_alphabetic() && !"aiueo".contains(*f)).map(|f| (r, f))) {
      // っ al final de la palabra: dobla la consonante de la siguiente, sin
      // espacio entre las dos (kit + te).
      Some((r, f)) if sokuon => rom.push(if r.starts_with("ch") { 't' } else { f }),
      _ if next.is_some() && surface.chars().any(japanese) => rom.push(' '),
      _ => {}
    }
    let sustained = surface.chars().all(is_sustain);
    segments.push(Segment { source: t.source.clone(), text: rom, sustained });
    at = t.source.end;
  }
  for (b, c) in text[at..].char_indices() {
    segments.push(passthrough(at + b, c));
  }
  Romanization { segments }
}

/// Romaji de una palabra (sin espacio) y si su lectura termina en っ.
fn token_romaji(text: &str, t: &Token) -> (String, bool) {
  let surface = &text[t.source.clone()];
  let reading = t.reading.as_deref().map(str::trim).filter(|r| !r.is_empty() && *r != "*");
  let particle = t.particle.then(|| match reading.unwrap_or(surface) {
    "ハ" | "は" => Some("wa"),
    "ヘ" | "へ" => Some("e"),
    "ヲ" | "を" => Some("o"),
    _ => None,
  });
  let kana = match (particle.flatten(), reading) {
    (Some(p), _) => return (p.to_string(), false),
    (None, Some(r)) => r,
    // Sin lectura: si es kana se lee igual; si no, pasa como esta.
    (None, None) if surface.chars().all(|c| is_kana(c) || c == 'ー' || is_sustain(c)) => surface,
    (None, None) => return (surface.to_string(), false),
  };
  (kana_to_romaji(kana), kana.ends_with(['ッ', 'っ']))
}
