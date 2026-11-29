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

/// Clase de un tramo, para decidir donde van los espacios.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
  /// Palabra japonesa romanizada.
  Word,
  /// Letra o numero de otro idioma (latin, acentos, ancho completo).
  Latin,
  /// Signo que abre (`"`, `(`).
  Open,
  /// Signo que cierra (`,`, `.`, `!`, `?`, `"`, `)`).
  Close,
  Space,
  Other,
}

/// Signo japones o caracter de ancho completo a su forma latina. Las
/// comillas 「」 y 『』 salen las dos como `"`.
fn punct(c: char) -> Option<(String, Kind)> {
  let p = |s: &str, k| Some((s.to_string(), k));
  match c {
    '、' => p(",", Kind::Close),
    '。' | '｡' => p(".", Kind::Close),
    '「' | '『' | '｢' => p("\"", Kind::Open),
    '」' | '』' | '｣' => p("\"", Kind::Close),
    '・' | '･' | '　' => p(" ", Kind::Space),
    '…' => p("...", Kind::Close),
    // Ancho completo (！ a ｝) a ASCII; ～ queda como sostenido.
    '\u{FF01}'..='\u{FF5D}' => {
      let a = char::from_u32(c as u32 - 0xFEE0)?;
      let k = match a {
        _ if a.is_ascii_alphanumeric() => Kind::Latin,
        '(' | '[' | '{' => Kind::Open,
        ',' | '.' | '!' | '?' | ':' | ';' | ')' | ']' | '}' => Kind::Close,
        _ => Kind::Other,
      };
      Some((a.to_string(), k))
    }
    _ => None,
  }
}

/// Caracter propio del japones (kana o kanji), sin contar sus signos.
fn japanese(c: char) -> bool {
  (is_kana(c) || is_han(c) || c == '々') && punct(c).is_none()
}

fn is_katakana(c: char) -> bool {
  matches!(c, '\u{30A1}'..='\u{30FA}' | '\u{31F0}'..='\u{31FF}')
}

/// Tramo de un caracter fuera de las palabras japonesas: los signos japoneses
/// pasan a latinos, el resto pasa igual.
fn other_char(at: usize, c: char) -> (Segment, Kind) {
  if let Some((text, kind)) = punct(c) {
    return (Segment { source: at..at + c.len_utf8(), text, sustained: false }, kind);
  }
  let kind = match c {
    _ if is_sustain(c) => Kind::Other,
    _ if c.is_whitespace() => Kind::Space,
    _ if c.is_alphanumeric() && !japanese(c) => Kind::Latin,
    _ => Kind::Other,
  };
  (passthrough(at, c), kind)
}

/// Tramos romanizados a partir de las palabras del analizador. Entre dos
/// palabras japonesas seguidas va un espacio (queda en la primera). Lo que no
/// es japones (latin, numeros, apostrofos) pasa igual aunque el diccionario
/// le de lectura; los signos japoneses pasan a latinos (、 -> `,`). Entre
/// japones y latin pegados va un espacio, dentro del tramo japones. Nunca
/// quedan dos espacios seguidos ni espacios agregados al principio o al
/// final. Una linea sin caracteres japoneses sale igual que el original.
pub fn romanize_tokens(text: &str, tokens: &[Token]) -> Romanization {
  if !text.chars().any(japanese) {
    return Romanization { segments: text.char_indices().map(|(at, c)| passthrough(at, c)).collect() };
  }
  let mut tokens: Vec<&Token> = tokens
    .iter()
    .filter(|t| t.source.end <= text.len() && t.source.start < t.source.end && text.is_char_boundary(t.source.start) && text.is_char_boundary(t.source.end))
    // Solo las palabras con algun caracter japones se romanizan.
    .filter(|t| text[t.source.clone()].chars().any(japanese))
    .collect();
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
  let mut segs: Vec<(Segment, Kind)> = Vec::new();
  let mut at = 0;
  for (k, t) in tokens.iter().enumerate() {
    for (b, c) in text[at..t.source.start].char_indices() {
      segs.push(other_char(at + b, c));
    }
    let surface = &text[t.source.clone()];
    let (mut rom, sokuon) = romaji[k].clone();
    let next = tokens.get(k + 1).filter(|n| n.source.start == t.source.end);
    let next_rom = next.map(|_| romaji[k + 1].0.as_str());
    match next_rom.and_then(|r| r.chars().next().filter(|f| f.is_ascii_alphabetic() && !"aiueo".contains(*f)).map(|f| (r, f))) {
      // っ al final de la palabra: dobla la consonante de la siguiente, sin
      // espacio entre las dos (kit + te).
      Some((r, f)) if sokuon => rom.push(if r.starts_with("ch") { 't' } else { f }),
      _ if next.is_some() => rom.push(' '),
      _ => {}
    }
    let sustained = surface.chars().all(is_sustain);
    segs.push((Segment { source: t.source.clone(), text: rom, sustained }, Kind::Word));
    at = t.source.end;
  }
  for (b, c) in text[at..].char_indices() {
    segs.push(other_char(at + b, c));
  }
  space_boundaries(&mut segs);
  let mut segments: Vec<Segment> = segs.into_iter().map(|(s, _)| s).collect();
  collapse_spaces(text, &mut segments);
  Romanization { segments }
}

/// Un espacio entre japones y latin pegados, despues de un signo que cierra
/// y antes de uno que abre.
fn space_boundaries(segs: &mut [(Segment, Kind)]) {
  for i in 1..segs.len() {
    let (a, b) = (segs[i - 1].1, segs[i].1);
    match (a, b) {
      (Kind::Word, Kind::Latin | Kind::Open) | (Kind::Close, Kind::Word | Kind::Latin | Kind::Open) => segs[i - 1].0.text.push(' '),
      (Kind::Latin, Kind::Word | Kind::Open) => segs[i].0.text.insert(0, ' '),
      _ => {}
    }
  }
}

/// Junta los espacios seguidos y quita los agregados al principio y al final
/// (los del original en los extremos se respetan).
fn collapse_spaces(text: &str, segments: &mut [Segment]) {
  // Al principio cuenta como si viniera de un espacio, salvo que el
  // original empiece con uno.
  let mut after_space = !text.starts_with(char::is_whitespace);
  for s in segments.iter_mut() {
    if after_space && s.text.starts_with(' ') {
      s.text = s.text.trim_start_matches(' ').to_string();
    }
    if let Some(c) = s.text.chars().last() {
      after_space = c == ' ';
    }
  }
  if !text.ends_with(char::is_whitespace) {
    for s in segments.iter_mut().rev() {
      if s.text.is_empty() {
        continue;
      }
      let t = s.text.trim_end_matches(' ');
      let done = !t.is_empty();
      s.text = t.to_string();
      if done {
        break;
      }
    }
  }
}

/// Lectura escrita en katakana de una entrada de UniDic (los rasgos separados
/// por comas), para que 運命 sea unmei y no unmee como se pronuncia.
/// UniDic 3.1.1 la trae en el campo kana (f[20]). La 2.1.2 no: sin flexion
/// se usa la lectura del lema (lForm, f[6]); con flexion, la raiz de lForm
/// mas la terminacion de la pronunciacion (f[9]) frente a la del lema
/// (f[11]). Si no hay nada mejor, la pronunciacion.
pub fn spelled_reading(features: &str) -> Option<String> {
  let f: Vec<&str> = features.split(',').map(str::trim).collect();
  let get = |i: usize| f.get(i).copied().filter(|v| !v.is_empty() && *v != "*" && v.chars().all(|c| is_kana(c) || c == 'ー'));
  if let Some(k) = get(20) {
    return Some(k.to_string());
  }
  let pron = get(9);
  match (get(6), f.get(4).copied(), pron, get(11)) {
    (Some(l), Some("*"), _, _) => Some(l.to_string()),
    (Some(l), Some(_), Some(p), Some(pb)) => {
      let (l, p, pb): (Vec<char>, Vec<char>, Vec<char>) = (l.chars().collect(), p.chars().collect(), pb.chars().collect());
      let common = p.iter().zip(&pb).take_while(|(a, b)| a == b).count();
      let tail = pb.len() - common;
      if tail > l.len() {
        return Some(p.iter().collect());
      }
      Some(l[..l.len() - tail].iter().chain(&p[common..]).collect())
    }
    _ => pron.map(str::to_string),
  }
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
  // Solo katakana (prestamos): se lee lo escrito, no la lectura del
  // diccionario (ヴェール es veeru aunque el diccionario diga ベール).
  let katakana_only = surface.chars().any(is_katakana) && surface.chars().all(|c| is_katakana(c) || c == 'ー' || is_sustain(c));
  let kana = match (particle.flatten(), reading) {
    (Some(p), _) => return (p.to_string(), false),
    _ if katakana_only => surface,
    (None, Some(r)) => r,
    // Sin lectura: si es kana se lee igual; si no, pasa como esta.
    (None, None) if surface.chars().all(|c| is_kana(c) || c == 'ー' || is_sustain(c)) => surface,
    (None, None) => return (surface.to_string(), false),
  };
  (kana_to_romaji(kana), kana.ends_with(['ッ', 'っ']))
}
