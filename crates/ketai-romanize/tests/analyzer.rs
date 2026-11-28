//! Analizador japones con los diccionarios reales (zips descargados antes).
//! Se corren con `cargo test -p ketai-romanize --features japanese-dict -- --ignored`
//! y la variable `KETAI_UNIDIC_ZIPS` apuntando a la carpeta de los zips.
#![cfg(feature = "japanese-dict")]

use std::{path::PathBuf, time::Instant};

use ketai_romanize::japanese::{Analyzer, build_from_zip, romanize_japanese};

fn zips() -> PathBuf {
  PathBuf::from(std::env::var("KETAI_UNIDIC_ZIPS").expect("KETAI_UNIDIC_ZIPS points to the folder with the UniDic zips"))
}

fn check(zip: &str) {
  let out = std::env::temp_dir().join(format!("ketai-analyzer-{}-{zip}", std::process::id()));
  let t = Instant::now();
  build_from_zip(&zips().join(zip), &out).unwrap();
  eprintln!("{zip}: build {:?}", t.elapsed());
  let t = Instant::now();
  let a = Analyzer::load(&out).unwrap();
  eprintln!("{zip}: load {:?}", t.elapsed());
  let r = |s: &str| romanize_japanese(s, &a).text();
  assert_eq!(r("君の名は"), "kimi no na wa");
  assert_eq!(r("切って"), "kitte");
  assert_eq!(r("東京へ行きます"), "tookyoo e ikimasu");
  assert_eq!(r("コーヒーを飲みたい"), "koohii o nomitai");
  assert!(r("ちゅ〜 大好き").starts_with("chu~ "), "{}", r("ちゅ〜 大好き"));
  let toks = a.tokens("君の名は");
  assert_eq!(toks.len(), 4);
  assert!(toks[1].particle);
  drop(a);
  std::fs::remove_dir_all(&out).unwrap();
}

#[test]
#[ignore]
fn unidic_2_1_2_reads_kanji_and_particles() {
  check("unidic-mecab-2.1.2_src.zip");
}

#[test]
#[ignore]
fn unidic_3_1_1_reads_kanji_and_particles() {
  check("unidic-cwj-3.1.1.zip");
}
