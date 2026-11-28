use ketai_romanize::japanese::{Token, kana_to_romaji, romanize_tokens};

#[test]
fn kana_follow_modified_hepburn() {
  for (kana, rom) in [
    ("きみ", "kimi"),
    ("シンブン", "shinbun"),
    ("きって", "kitte"),
    ("まっちゃ", "matcha"),
    ("コーヒー", "koohii"),
    ("ちゅう", "chuu"),
    ("きゃりー", "kyarii"),
    ("ファン", "fan"),
    ("ゲンイン", "gen'in"),
    ("しんや", "shin'ya"),
    ("ティー", "tii"),
    ("づ", "zu"),
    ("あっ", "a"),
  ] {
    assert_eq!(kana_to_romaji(kana), rom, "{kana}");
  }
}

fn tok(text: &str, from: &str, reading: Option<&str>, particle: bool) -> Token {
  let start = text.find(from).unwrap();
  Token { source: start..start + from.len(), reading: reading.map(str::to_string), particle }
}

#[test]
fn tokens_become_spaced_words_with_particles_read_as_spoken() {
  let text = "君の名は";
  let tokens = vec![tok(text, "君", Some("キミ"), false), tok(text, "の", Some("ノ"), true), tok(text, "名", Some("ナ"), false), tok(text, "は", Some("ハ"), true)];
  let rom = romanize_tokens(text, &tokens);
  assert_eq!(rom.text(), "kimi no na wa");
  let parts: Vec<(&str, &str)> = rom.segments.iter().map(|s| (&text[s.source.clone()], s.text.as_str())).collect();
  assert_eq!(parts, [("君", "kimi "), ("の", "no "), ("名", "na "), ("は", "wa")]);
}

#[test]
fn he_and_wo_particles_and_sustain_marks() {
  let text = "東京へ ちゅ〜";
  let tokens = vec![tok(text, "東京", Some("トウキョウ"), false), tok(text, "へ", Some("ヘ"), true), tok(text, "ちゅ", Some("チュ"), false)];
  let rom = romanize_tokens(text, &tokens);
  assert_eq!(rom.text(), "toukyou e chu~");
  assert!(rom.segments.last().unwrap().sustained);
}

#[test]
fn unknown_words_without_reading_fall_back_to_their_kana_or_pass_through() {
  let text = "ラブ love 曲";
  let tokens = vec![tok(text, "ラブ", None, false), tok(text, "曲", None, false)];
  assert_eq!(romanize_tokens(text, &tokens).text(), "rabu love 曲");
}

#[test]
fn sokuon_at_the_end_of_a_token_doubles_the_next_token_consonant_without_a_space() {
  let text = "切って";
  let tokens = vec![tok(text, "切っ", Some("キッ"), false), tok(text, "て", Some("テ"), true)];
  let rom = romanize_tokens(text, &tokens);
  assert_eq!(rom.text(), "kitte");
  let parts: Vec<(&str, &str)> = rom.segments.iter().map(|s| (&text[s.source.clone()], s.text.as_str())).collect();
  assert_eq!(parts, [("切っ", "kit"), ("て", "te")]);
  // Con ch delante se dobla como t (matchau).
  let text = "待っちゃう";
  let tokens = vec![tok(text, "待っ", Some("マッ"), false), tok(text, "ちゃう", Some("チャウ"), false)];
  assert_eq!(romanize_tokens(text, &tokens).text(), "matchau");
}
