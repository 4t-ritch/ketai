//! Coreano con la Romanizacion Revisada (2000), segun como suena: las reglas
//! de pronunciacion entre silabas (ligadura, nasalizacion, ㄹ, aspiracion,
//! palatalizacion) se aplican dentro de cada palabra. No necesita
//! diccionario: el hangul es silabico y cada bloque se descompone.

use crate::{Romanization, Segment, passthrough};

const INITIALS: [char; 19] = ['ㄱ', 'ㄲ', 'ㄴ', 'ㄷ', 'ㄸ', 'ㄹ', 'ㅁ', 'ㅂ', 'ㅃ', 'ㅅ', 'ㅆ', 'ㅇ', 'ㅈ', 'ㅉ', 'ㅊ', 'ㅋ', 'ㅌ', 'ㅍ', 'ㅎ'];

const MEDIALS: [&str; 21] =
  ["a", "ae", "ya", "yae", "eo", "e", "yeo", "ye", "o", "wa", "wae", "oe", "yo", "u", "wo", "we", "wi", "yu", "eu", "ui", "i"];

/// Vocal ㅣ (para la palatalizacion).
const MEDIAL_I: usize = 20;

/// Finales: vacio, simples y dobles (las dobles se guardan como dos).
const FINALS: [&[char]; 28] = [
  &[],
  &['ㄱ'],
  &['ㄲ'],
  &['ㄱ', 'ㅅ'],
  &['ㄴ'],
  &['ㄴ', 'ㅈ'],
  &['ㄴ', 'ㅎ'],
  &['ㄷ'],
  &['ㄹ'],
  &['ㄹ', 'ㄱ'],
  &['ㄹ', 'ㅁ'],
  &['ㄹ', 'ㅂ'],
  &['ㄹ', 'ㅅ'],
  &['ㄹ', 'ㅌ'],
  &['ㄹ', 'ㅍ'],
  &['ㄹ', 'ㅎ'],
  &['ㅁ'],
  &['ㅂ'],
  &['ㅂ', 'ㅅ'],
  &['ㅅ'],
  &['ㅆ'],
  &['ㅇ'],
  &['ㅈ'],
  &['ㅊ'],
  &['ㅋ'],
  &['ㅌ'],
  &['ㅍ'],
  &['ㅎ'],
];

struct Syllable {
  at: usize,
  len: usize,
  initial: char,
  medial: usize,
  last: Vec<char>,
}

fn decompose(at: usize, c: char) -> Option<Syllable> {
  let n = (c as u32).checked_sub(0xAC00).filter(|n| *n < 11172)? as usize;
  Some(Syllable { at, len: c.len_utf8(), initial: INITIALS[n / 588], medial: (n % 588) / 28, last: FINALS[n % 28].to_vec() })
}

pub fn romanize(text: &str) -> Romanization {
  let mut segments = Vec::new();
  let mut word: Vec<Syllable> = Vec::new();
  for (at, c) in text.char_indices() {
    match decompose(at, c) {
      Some(s) => word.push(s),
      None => {
        flush(&mut word, &mut segments);
        segments.push(passthrough(at, c));
      }
    }
  }
  flush(&mut word, &mut segments);
  Romanization { segments }
}

/// Romaniza una palabra (silabas seguidas) aplicando las reglas entre ellas.
fn flush(word: &mut Vec<Syllable>, out: &mut Vec<Segment>) {
  for i in 1..word.len() {
    let (a, b) = word.split_at_mut(i);
    join(a.last_mut().unwrap(), &mut b[0]);
  }
  for (i, s) in word.iter().enumerate() {
    let after_l = i > 0 && word[i - 1].last.last() == Some(&'ㄹ');
    let initial = if s.initial == 'ㄹ' && after_l { "l" } else { initial(s.initial) };
    let text = format!("{initial}{}{}", MEDIALS[s.medial], final_sound(&s.last));
    out.push(Segment { source: s.at..s.at + s.len, text, sustained: false });
  }
  word.clear();
}

/// Reglas de pronunciacion entre el final de `a` y el inicio de `b`.
fn join(a: &mut Syllable, b: &mut Syllable) {
  let Some(&last) = a.last.last() else { return };
  // Palatalizacion: ㄷ/ㅌ + 이 -> 지/치 (같이 = gachi).
  if b.initial == 'ㅇ' && b.medial == MEDIAL_I && matches!(last, 'ㄷ' | 'ㅌ') {
    a.last.pop();
    b.initial = if last == 'ㄷ' { 'ㅈ' } else { 'ㅊ' };
    return;
  }
  // Ligadura: la consonante final pasa a la silaba siguiente si empieza en
  // vocal (ㅇ muda). La ㅎ final se pierde; la ㅇ final se queda.
  if b.initial == 'ㅇ' {
    if last == 'ㅎ' {
      a.last.pop();
      if let Some(c) = a.last.pop() {
        b.initial = c;
      }
    } else if last != 'ㅇ' {
      b.initial = a.last.pop().unwrap_or('ㅇ');
    }
    return;
  }
  // Aspiracion con ㅎ (좋고 = joko, 축하 = chuka).
  if last == 'ㅎ' && matches!(b.initial, 'ㄱ' | 'ㄷ' | 'ㅈ') {
    a.last.pop();
    b.initial = aspirate(b.initial);
    return;
  }
  if b.initial == 'ㅎ' && matches!(last, 'ㄱ' | 'ㄷ' | 'ㅂ' | 'ㅈ') {
    a.last.pop();
    b.initial = aspirate(last);
    return;
  }
  // ㄹ: ㄴ+ㄹ y ㄹ+ㄴ suenan ll; tras otra consonante la ㄹ suena ㄴ.
  if b.initial == 'ㄹ' {
    match last {
      'ㄴ' => *a.last.last_mut().unwrap() = 'ㄹ',
      'ㄹ' => {}
      _ => b.initial = 'ㄴ',
    }
  } else if last == 'ㄹ' && b.initial == 'ㄴ' {
    b.initial = 'ㄹ';
  }
  // Nasalizacion: k/t/p antes de ㄴ/ㅁ se vuelven ng/n/m.
  if matches!(b.initial, 'ㄴ' | 'ㅁ') {
    let nasal = match final_sound(&a.last) {
      "k" => Some('ㅇ'),
      "t" => Some('ㄴ'),
      "p" => Some('ㅁ'),
      _ => None,
    };
    if let Some(n) = nasal {
      a.last = vec![n];
    }
  }
}

fn aspirate(c: char) -> char {
  match c {
    'ㄱ' => 'ㅋ',
    'ㄷ' => 'ㅌ',
    'ㅂ' => 'ㅍ',
    'ㅈ' => 'ㅊ',
    other => other,
  }
}

fn initial(c: char) -> &'static str {
  match c {
    'ㄱ' => "g",
    'ㄲ' => "kk",
    'ㄴ' => "n",
    'ㄷ' => "d",
    'ㄸ' => "tt",
    'ㄹ' => "r",
    'ㅁ' => "m",
    'ㅂ' => "b",
    'ㅃ' => "pp",
    'ㅅ' => "s",
    'ㅆ' => "ss",
    'ㅈ' => "j",
    'ㅉ' => "jj",
    'ㅊ' => "ch",
    'ㅋ' => "k",
    'ㅌ' => "t",
    'ㅍ' => "p",
    'ㅎ' => "h",
    _ => "",
  }
}

/// Sonido de la consonante final (neutralizada) al cerrar la silaba.
fn final_sound(last: &[char]) -> &'static str {
  match last {
    [] => "",
    ['ㄱ' | 'ㄲ' | 'ㅋ'] | ['ㄱ', 'ㅅ'] | ['ㄹ', 'ㄱ'] => "k",
    ['ㄴ'] | ['ㄴ', _] => "n",
    ['ㄷ' | 'ㅅ' | 'ㅆ' | 'ㅈ' | 'ㅊ' | 'ㅌ' | 'ㅎ'] => "t",
    ['ㄹ'] | ['ㄹ', 'ㅂ' | 'ㅅ' | 'ㅌ' | 'ㅎ'] => "l",
    ['ㅁ'] | ['ㄹ', 'ㅁ'] => "m",
    ['ㅂ' | 'ㅍ'] | ['ㅂ', 'ㅅ'] | ['ㄹ', 'ㅍ'] => "p",
    ['ㅇ'] => "ng",
    _ => "",
  }
}
