//! Chino a pinyin con marcas de tono, caracter por caracter, con la lectura
//! mas comun de cada uno (datos de `pinyin`, MIT, que salen de Unihan). Los
//! caracteres con varias lecturas pueden salir con la menos usada en esa
//! palabra: no hay diccionario de palabras.

use pinyin::ToPinyin;

use crate::{Romanization, Segment, is_han, passthrough};

pub fn romanize(text: &str) -> Romanization {
  let chars: Vec<(usize, char)> = text.char_indices().collect();
  let mut segments = Vec::with_capacity(chars.len());
  for (i, &(at, c)) in chars.iter().enumerate() {
    let Some(py) = is_han(c).then(|| c.to_pinyin()).flatten() else {
      segments.push(passthrough(at, c));
      continue;
    };
    // Las silabas seguidas van separadas por un espacio, que queda en la
    // silaba (asi cada palabra romanizada lleva su espacio, como las letras).
    let next_han = chars.get(i + 1).is_some_and(|&(_, n)| is_han(n));
    let text = if next_han { format!("{} ", py.with_tone()) } else { py.with_tone().to_string() };
    segments.push(Segment { source: at..at + c.len_utf8(), text, sustained: false });
  }
  Romanization { segments }
}
