use ketai_romanize::{Lang, TimedWord, align, romanize, words};

fn w(text: &str, start_ms: u64, end_ms: u64) -> TimedWord {
  TimedWord { start_ms, end_ms, text: text.into() }
}

#[test]
fn segments_inherit_the_timing_of_their_source_words() {
  let src = "사랑해 너를";
  let rom = romanize(src, Lang::Korean).unwrap();
  let timed = align(&rom, src, Some(&[w("사랑해 ", 1000, 2500), w("너를", 2500, 4000)]), (1000, 4000));
  let seg: Vec<(&str, u64, u64)> = timed.iter().map(|t| (t.text.as_str(), t.start_ms, t.end_ms)).collect();
  // Dentro de la palabra se reparte por caracter visible (el espacio no cuenta).
  assert_eq!(seg[..3], [("sa", 1000, 1500), ("rang", 1500, 2000), ("hae", 2000, 2500)]);
  assert_eq!(seg[4..], [("neo", 2500, 3250), ("reul", 3250, 4000)]);
  assert_eq!(words(&timed), [w("saranghae ", 1000, 2500), w("neoreul", 2500, 4000)]);
}

#[test]
fn a_sustained_note_keeps_its_long_timing() {
  let src = "사랑해~";
  let rom = romanize(src, Lang::Korean).unwrap();
  let timed = align(&rom, src, Some(&[w("사랑해", 0, 900), w("~", 900, 3000)]), (0, 3000));
  let last = timed.last().unwrap();
  assert!(last.sustained);
  assert_eq!((last.text.as_str(), last.start_ms, last.end_ms), ("~", 900, 3000));
  // Sin espacio entre medio, la nota sostenida es parte de la misma palabra.
  assert_eq!(words(&timed), [w("saranghae~", 0, 3000)]);
}

#[test]
fn without_word_timing_the_line_is_spread_by_romanized_length() {
  let src = "안녕";
  let rom = romanize(src, Lang::Korean).unwrap();
  let timed = align(&rom, src, None, (0, 3000));
  let seg: Vec<(&str, u64, u64)> = timed.iter().map(|t| (t.text.as_str(), t.start_ms, t.end_ms)).collect();
  assert_eq!(seg, [("an", 0, 750), ("nyeong", 750, 3000)]);
}

#[test]
fn words_that_do_not_match_the_text_fall_back_to_the_line() {
  let src = "안녕";
  let rom = romanize(src, Lang::Korean).unwrap();
  let timed = align(&rom, src, Some(&[w("otra cosa", 0, 100)]), (0, 3000));
  assert_eq!((timed[0].start_ms, timed[1].end_ms), (0, 3000));
}

#[test]
fn times_never_go_backwards() {
  let src = "Привет, мир!";
  let rom = romanize(src, Lang::Russian).unwrap();
  let timed = align(&rom, src, Some(&[w("Привет, ", 0, 1200), w("мир!", 1300, 2000)]), (0, 2000));
  let mut at = 0;
  for t in &timed {
    assert!(t.start_ms >= at && t.end_ms >= t.start_ms, "{t:?}");
    at = t.start_ms;
  }
}
