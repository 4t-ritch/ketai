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

fn parts<'a>(text: &'a str, rom: &'a ketai_romanize::Romanization) -> Vec<(&'a str, &'a str)> {
  rom.segments.iter().map(|s| (&text[s.source.clone()], s.text.as_str())).collect()
}

fn covers_every_byte_once(text: &str, rom: &ketai_romanize::Romanization) {
  let mut at = 0;
  for s in &rom.segments {
    assert_eq!(s.source.start, at, "{text}");
    at = s.source.end;
  }
  assert_eq!(at, text.len(), "{text}");
}

#[test]
fn tokens_without_japanese_characters_pass_through_even_with_a_reading() {
  // El diccionario trae lecturas en katakana para palabras latinas
  // (There's -> テアエス): no se usan.
  let text = "You don't know";
  let tokens = vec![
    tok(text, "You", Some("ワイオーユー"), false),
    tok(text, "don", Some("ディーオーエヌ"), false),
    tok(text, "'t", Some("ティー"), false),
    tok(text, "know", Some("ノウ"), false),
  ];
  let rom = romanize_tokens(text, &tokens);
  assert_eq!(rom.text(), text);
  covers_every_byte_once(text, &rom);
}

#[test]
fn a_latin_word_glued_to_japanese_gets_one_space_inside_the_japanese_segment() {
  let text = "この運命There's no escape";
  let tokens = vec![
    tok(text, "この", Some("コノ"), false),
    tok(text, "運命", Some("ウンメイ"), false),
    tok(text, "There", Some("テアー"), false),
    tok(text, "'s", Some("エス"), false),
    tok(text, "no", Some("エヌオー"), false),
  ];
  let rom = romanize_tokens(text, &tokens);
  assert_eq!(rom.text(), "kono unmei There's no escape");
  covers_every_byte_once(text, &rom);
  assert_eq!(parts(text, &rom)[1], ("運命", "unmei "));
  // Latin antes del japones: el espacio va al principio del tramo japones.
  let text = "Baby君";
  let rom = romanize_tokens(text, &[tok(text, "君", Some("キミ"), false)]);
  assert_eq!(rom.text(), "Baby kimi");
  assert_eq!(parts(text, &rom).last().unwrap(), &("君", " kimi"));
}

#[test]
fn japanese_punctuation_becomes_latin_punctuation_with_one_space_after() {
  let text = "外したヴェール、この運命";
  let tokens = vec![
    tok(text, "外し", Some("ハズシ"), false),
    tok(text, "た", Some("タ"), false),
    tok(text, "ヴェール", Some("ベール"), false),
    tok(text, "この", Some("コノ"), false),
    tok(text, "運命", Some("ウンメイ"), false),
  ];
  let rom = romanize_tokens(text, &tokens);
  assert_eq!(rom.text(), "hazushi ta veeru, kono unmei");
  covers_every_byte_once(text, &rom);
  for (text, want) in [
    ("君。君！君？", "kimi. kimi! kimi?"),
    ("「君」と", "\"kimi\" to"),
    ("『君』", "\"kimi\""),
    ("（君）", "(kimi)"),
    ("君・君", "kimi kimi"),
    ("君…", "kimi..."),
    ("君　君", "kimi kimi"),
    ("君ＡＢＣ１２", "kimi ABC12"),
  ] {
    let tokens: Vec<Token> = text
      .match_indices(['君', 'と'])
      .map(|(at, s)| Token { source: at..at + s.len(), reading: Some(if s == "と" { "ト" } else { "キミ" }.into()), particle: s == "と" })
      .collect();
    let rom = romanize_tokens(text, &tokens);
    assert_eq!(rom.text(), want, "{text}");
    covers_every_byte_once(text, &rom);
  }
}

#[test]
fn katakana_words_are_read_from_their_spelling_not_the_dictionary_reading() {
  // ヴェール: el diccionario da ベール; se respeta la ヴ escrita.
  let text = "ヴェール";
  assert_eq!(romanize_tokens(text, &[tok(text, "ヴェール", Some("ベール"), false)]).text(), "veeru");
}

#[test]
fn the_spelled_reading_is_preferred_over_the_pronunciation() {
  use ketai_romanize::japanese::spelled_reading;
  // UniDic 2.1.2 (17 campos): sin flexion se usa lForm (f[6]).
  let unmei = "名詞,普通名詞,一般,*,*,*,ウンメイ,運命,運命,ウンメー,運命,ウンメー,漢,*,*,*,*";
  assert_eq!(spelled_reading(unmei).as_deref(), Some("ウンメイ"));
  let tokyo = "名詞,固有名詞,地名,一般,*,*,トウキョウ,トウキョウ,東京,トーキョー,東京,トーキョー,固,*,*,*,*";
  assert_eq!(spelled_reading(tokyo).as_deref(), Some("トウキョウ"));
  // Con flexion: la raiz escrita de lForm mas la terminacion pronunciada.
  let hazushi = "動詞,一般,*,*,五段-サ行,連用形-一般,ハズス,外す,外し,ハズシ,外す,ハズス,和,*,*,*,*";
  assert_eq!(spelled_reading(hazushi).as_deref(), Some("ハズシ"));
  let omoi = "動詞,一般,*,*,五段-ワア行,連用形-一般,オモウ,思う,思い,オモイ,思う,オモウ,和,*,*,*,*";
  assert_eq!(spelled_reading(omoi).as_deref(), Some("オモイ"));
  // UniDic 3.1.1: el campo kana (f[20]).
  let v3 = "名詞,普通名詞,一般,*,*,*,ウンメイ,運命,運命,ウンメー,運命,ウンメー,漢,*,*,*,*,*,*,体,ウンメイ,ウンメイ,ウンメイ,ウンメイ,1,C1,*,989569088627200,3600";
  assert_eq!(spelled_reading(v3).as_deref(), Some("ウンメイ"));
  // Palabra desconocida con solo la pronunciacion o sin nada.
  assert_eq!(spelled_reading("名詞,普通名詞,一般,*,*,*,*,*,*,キミ").as_deref(), Some("キミ"));
  assert_eq!(spelled_reading("名詞,普通名詞,一般,*,*,*").as_deref(), None);
  // Con la lectura escrita, 今日は es kyou wa (no kyoo).
  let text = "今日は";
  let kyou = spelled_reading("名詞,普通名詞,副詞可能,*,*,*,キョウ,今日,今日,キョー,今日,キョー,和,*,*,*,*");
  let tokens = vec![tok(text, "今日", kyou.as_deref(), false), tok(text, "は", Some("ハ"), true)];
  assert_eq!(romanize_tokens(text, &tokens).text(), "kyou wa");
}

#[test]
fn a_line_without_japanese_characters_is_left_as_is() {
  for text in ["You don't know how lucky you are", "Hola, que tal?", "  dos  espacios ", "a、b"] {
    let rom = romanize_tokens(text, &[]);
    assert_eq!(rom.text(), text);
    covers_every_byte_once(text, &rom);
  }
}

#[test]
fn no_double_leading_or_trailing_spaces_are_added() {
  let text = "君 ・ 君";
  let last = text.rfind('君').unwrap();
  let tokens = vec![tok(text, "君", Some("キミ"), false), Token { source: last..text.len(), reading: Some("キミ".into()), particle: false }];
  assert_eq!(romanize_tokens(text, &tokens).text(), "kimi kimi");
  let text = "君、";
  assert_eq!(romanize_tokens(text, &[tok(text, "君", Some("キミ"), false)]).text(), "kimi,");
}
