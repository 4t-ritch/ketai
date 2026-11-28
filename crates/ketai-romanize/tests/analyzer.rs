//! Analizador japones con los diccionarios reales (zips descargados antes).
//! Se corren con `cargo test -p ketai-romanize --features japanese-dict -- --ignored --test-threads=1`
//! y la variable `KETAI_UNIDIC_ZIPS` apuntando a la carpeta de los zips.
#![cfg(feature = "japanese-dict")]

use std::{path::PathBuf, time::Instant};

use ketai_romanize::japanese::{Analyzer, build_from_zip, romanize_japanese};

fn zips() -> PathBuf {
  PathBuf::from(std::env::var("KETAI_UNIDIC_ZIPS").expect("KETAI_UNIDIC_ZIPS points to the folder with the UniDic zips"))
}

/// Memoria residente del proceso en kB (solo Linux; 0 si no se puede leer).
fn rss_kb() -> u64 {
  std::fs::read_to_string("/proc/self/status")
    .ok()
    .and_then(|s| s.lines().find(|l| l.starts_with("VmRSS:")).and_then(|l| l.split_whitespace().nth(1)?.parse().ok()))
    .unwrap_or(0)
}

/// Devuelve al sistema la memoria libre del heap (glibc).
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn trim() {
  unsafe extern "C" {
    fn malloc_trim(pad: usize) -> i32;
  }
  unsafe {
    malloc_trim(0);
  }
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
fn trim() {}

fn check(zip: &str) {
  let out = std::env::temp_dir().join(format!("ketai-analyzer-{}-{zip}", std::process::id()));
  let t = Instant::now();
  build_from_zip(&zips().join(zip), &out).unwrap();
  eprintln!("{zip}: build {:?}", t.elapsed());
  trim();
  let base = rss_kb();
  let t = Instant::now();
  let a = Analyzer::load(&out).unwrap();
  eprintln!("{zip}: load {:?}", t.elapsed());
  let loaded = rss_kb();
  let r = |s: &str| romanize_japanese(s, &a).text();
  assert_eq!(r("君の名は"), "kimi no na wa");
  assert_eq!(r("切って"), "kitte");
  assert_eq!(r("東京へ行きます"), "toukyou e ikimasu");
  assert_eq!(r("今日は"), "kyou wa");
  assert_eq!(r("コーヒーを飲みたい"), "koohii o nomitai");
  assert!(r("ちゅ〜 大好き").starts_with("chu~ "), "{}", r("ちゅ〜 大好き"));
  // Lineas reales de "LUCKY" (KISS OF LIFE).
  for line in ["外したヴェール、この運命There's no escape", "You don't know how lucky you are"] {
    eprintln!("{zip}: {line} -> {}", r(line));
  }
  assert_eq!(r("外したヴェール、この運命There's no escape"), "hazushita veeru, kono unmei There's no escape");
  assert_eq!(r("You don't know how lucky you are"), "You don't know how lucky you are");
  let toks = a.tokens("君の名は");
  assert_eq!(toks.len(), 4);
  assert!(toks[1].particle);
  let used = rss_kb();
  drop(a);
  let dropped = rss_kb();
  trim();
  let trimmed = rss_kb();
  eprintln!("{zip}: RSS kB base {base}, loaded {loaded}, after tokenizing {used}, after drop {dropped}, after malloc_trim {trimmed}");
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
