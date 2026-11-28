use ketai_romanize::{Lang, Unsupported, detect, romanize};

fn r(text: &str, lang: Lang) -> String {
  romanize(text, lang).unwrap().text()
}

#[test]
fn detects_the_dominant_script() {
  assert_eq!(detect("사랑해"), Some(Lang::Korean));
  assert_eq!(detect("Привет, мир"), Some(Lang::Russian));
  assert_eq!(detect("Київ"), Some(Lang::Ukrainian));
  assert_eq!(detect("君の名は"), Some(Lang::Japanese));
  assert_eq!(detect("カタカナ"), Some(Lang::Japanese));
  assert_eq!(detect("我爱你"), Some(Lang::Chinese));
  assert_eq!(detect("hello baby 사랑해"), Some(Lang::Korean));
  assert_eq!(detect("hello"), None);
}

#[test]
fn korean_follows_revised_romanization() {
  for (ko, rr) in [
    ("안녕하세요", "annyeonghaseyo"),
    ("사랑해", "saranghae"),
    ("한국어", "hangugeo"),
    ("음악", "eumak"),
    ("감사합니다", "gamsahamnida"),
    ("신라", "silla"),
    ("좋아", "joa"),
    ("같이", "gachi"),
    ("백리", "baengni"),
    ("않아", "ana"),
    ("놓는", "nonneun"),
  ] {
    assert_eq!(r(ko, Lang::Korean), rr, "{ko}");
  }
}

#[test]
fn spaces_and_punctuation_pass_through() {
  assert_eq!(r("사랑해, 너를", Lang::Korean), "saranghae, neoreul");
  assert_eq!(r("baby 사랑해!", Lang::Korean), "baby saranghae!");
}

#[test]
fn each_segment_points_to_its_source_syllable() {
  let text = "한국어";
  let rom = romanize(text, Lang::Korean).unwrap();
  let parts: Vec<(&str, &str)> = rom.segments.iter().map(|s| (&text[s.source.clone()], s.text.as_str())).collect();
  // La consonante que se liga pasa a la silaba que la pronuncia.
  assert_eq!(parts, [("한", "han"), ("국", "gu"), ("어", "geo")]);
}

#[test]
fn sustain_marks_become_a_sustained_tilde() {
  for src in ["사랑해~", "사랑해〜", "사랑해～"] {
    let rom = romanize(src, Lang::Korean).unwrap();
    assert_eq!(rom.text(), "saranghae~", "{src}");
    let last = rom.segments.last().unwrap();
    assert!(last.sustained && &src[last.source.clone()] != "해");
  }
}

#[test]
fn russian_uses_a_readable_scheme() {
  for (ru, lat) in [
    ("Привет, мир", "Privet, mir"),
    ("щука", "shchuka"),
    ("ёлка", "yolka"),
    ("объём", "obyom"),
    ("Москва", "Moskva"),
    ("Жизнь", "Zhizn"),
    ("ель", "yel"),
    ("моё", "moyo"),
    ("хочу", "khochu"),
  ] {
    assert_eq!(r(ru, Lang::Russian), lat, "{ru}");
  }
}

#[test]
fn ukrainian_uses_the_official_table() {
  for (uk, lat) in [("Київ", "Kyiv"), ("Їжак", "Yizhak"), ("Україна", "Ukraina"), ("Євген", "Yevhen"), ("пісня", "pisnia")] {
    assert_eq!(r(uk, Lang::Ukrainian), lat, "{uk}");
  }
}

#[test]
fn every_byte_of_the_source_is_covered_once_and_in_order() {
  for (text, lang) in [("사랑해, 너를~", Lang::Korean), ("Привет, мир!", Lang::Russian)] {
    let rom = romanize(text, lang).unwrap();
    let mut at = 0;
    for s in &rom.segments {
      assert_eq!(s.source.start, at, "{text}");
      at = s.source.end;
    }
    assert_eq!(at, text.len());
  }
}

#[test]
fn japanese_needs_its_dictionary() {
  assert_eq!(romanize("君の名は", Lang::Japanese).unwrap_err(), Unsupported(Lang::Japanese));
}

#[test]
fn chinese_becomes_pinyin_with_tone_marks() {
  for (zh, py) in [
    ("我爱你", "wǒ ài nǐ"),
    ("你好，世界", "nǐ hǎo，shì jiè"),
    ("我爱你 baby", "wǒ ài nǐ baby"),
    ("月亮代表我的心", "yuè liàng dài biǎo wǒ de xīn"),
  ] {
    assert_eq!(r(zh, Lang::Chinese), py, "{zh}");
  }
}

#[test]
fn each_chinese_character_is_its_own_segment() {
  let src = "我爱你~";
  let rom = romanize(src, Lang::Chinese).unwrap();
  let parts: Vec<(&str, &str)> = rom.segments.iter().map(|s| (&src[s.source.clone()], s.text.as_str())).collect();
  assert_eq!(parts, [("我", "wǒ "), ("爱", "ài "), ("你", "nǐ"), ("~", "~")]);
}
