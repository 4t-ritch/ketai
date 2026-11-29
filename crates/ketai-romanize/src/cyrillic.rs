//! Cirilico: ruso con un esquema legible (tipo BGN/PCGN, `ё` = `yo`) y
//! ucraniano con la tabla oficial de 2010.

use crate::{Lang, Romanization, Segment, passthrough};

pub fn romanize(text: &str, lang: Lang) -> Romanization {
  let mut segments = Vec::new();
  let mut prev: Option<char> = None;
  for (at, c) in text.char_indices() {
    let lower = c.to_lowercase().next().unwrap_or(c);
    // Inicio de palabra: antes no hay una letra (ni apostrofo de palabra).
    let initial = !prev.is_some_and(|p| p.is_alphabetic() || (lang == Lang::Ukrainian && is_apostrophe(p)));
    let after_vowel = prev.is_some_and(|p| is_vowel(p.to_lowercase().next().unwrap_or(p)) || matches!(p, 'ъ' | 'ь' | 'Ъ' | 'Ь'));
    let out = match lang {
      Lang::Ukrainian => ukrainian(lower, initial),
      _ => russian(lower, initial || after_vowel),
    };
    prev = Some(c);
    match out {
      Some(s) => {
        let text = if c.is_uppercase() { capitalize(s) } else { s.to_string() };
        segments.push(Segment { source: at..at + c.len_utf8(), text, sustained: false });
      }
      None => segments.push(passthrough(at, c)),
    }
  }
  Romanization { segments }
}

fn is_apostrophe(c: char) -> bool {
  matches!(c, '\'' | '’' | 'ʼ')
}

fn is_vowel(c: char) -> bool {
  matches!(c, 'а' | 'е' | 'ё' | 'и' | 'о' | 'у' | 'ы' | 'э' | 'ю' | 'я' | 'і' | 'ї' | 'є')
}

fn capitalize(s: &str) -> String {
  let mut chars = s.chars();
  chars.next().map(|f| f.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// `iotated`: inicio de palabra o despues de vocal / signo duro o blando,
/// donde `е` suena `ye`.
fn russian(c: char, iotated: bool) -> Option<&'static str> {
  Some(match c {
    'а' => "a",
    'б' => "b",
    'в' => "v",
    'г' => "g",
    'д' => "d",
    'е' if iotated => "ye",
    'е' => "e",
    'ё' => "yo",
    'ж' => "zh",
    'з' => "z",
    'и' => "i",
    'й' => "y",
    'к' => "k",
    'л' => "l",
    'м' => "m",
    'н' => "n",
    'о' => "o",
    'п' => "p",
    'р' => "r",
    'с' => "s",
    'т' => "t",
    'у' => "u",
    'ф' => "f",
    'х' => "kh",
    'ц' => "ts",
    'ч' => "ch",
    'ш' => "sh",
    'щ' => "shch",
    'ъ' | 'ь' => "",
    'ы' => "y",
    'э' => "e",
    'ю' => "yu",
    'я' => "ya",
    _ => return None,
  })
}

/// Tabla oficial (resolucion del Gabinete de Ministros de Ucrania, 2010):
/// algunas letras cambian al inicio de palabra.
fn ukrainian(c: char, initial: bool) -> Option<&'static str> {
  Some(match c {
    'а' => "a",
    'б' => "b",
    'в' => "v",
    'г' => "h",
    'ґ' => "g",
    'д' => "d",
    'е' => "e",
    'є' => if initial { "ye" } else { "ie" },
    'ж' => "zh",
    'з' => "z",
    'и' => "y",
    'і' => "i",
    'ї' => if initial { "yi" } else { "i" },
    'й' => if initial { "y" } else { "i" },
    'к' => "k",
    'л' => "l",
    'м' => "m",
    'н' => "n",
    'о' => "o",
    'п' => "p",
    'р' => "r",
    'с' => "s",
    'т' => "t",
    'у' => "u",
    'ф' => "f",
    'х' => "kh",
    'ц' => "ts",
    'ч' => "ch",
    'ш' => "sh",
    'щ' => "shch",
    'ь' => "",
    'ю' => if initial { "yu" } else { "iu" },
    'я' => if initial { "ya" } else { "ia" },
    '\'' | '’' | 'ʼ' => "",
    _ => return None,
  })
}
