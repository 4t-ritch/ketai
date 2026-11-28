use ketai_i18n::{Catalog, LANGUAGES, resolve};

#[test]
fn resolve_prefers_config_then_lang_then_english() {
  assert_eq!(resolve(Some("ja"), Some("es_AR.UTF-8")), "ja");
  assert_eq!(resolve(Some("auto"), Some("ru_RU.UTF-8")), "ru");
  assert_eq!(resolve(None, Some("es_AR.UTF-8")), "es");
  assert_eq!(resolve(None, Some("ja_JP")), "ja");
  assert_eq!(resolve(None, Some("C")), "en");
  assert_eq!(resolve(None, None), "en");
  assert_eq!(resolve(Some("fr"), Some("es_AR.UTF-8")), "en");
}

#[test]
fn every_language_loads_its_own_text() {
  let texts: Vec<String> = LANGUAGES.iter().map(|l| Catalog::new(l, None).get("queue-empty")).collect();
  assert_eq!(texts[0], "The queue is empty");
  assert_eq!(texts[1], "La cola está vacía");
  for t in &texts {
    assert!(!t.is_empty() && t != "queue-empty", "{t}");
  }
  assert_eq!(Catalog::new("ru", None).lang(), "ru");
  assert_eq!(Catalog::new("xx", None).lang(), "en");
}

#[test]
fn russian_plurals_use_three_forms() {
  let ru = Catalog::new("ru", None);
  let n = |c: i64| ru.fmt("in-playlists", &[("count", c.into())]);
  assert_eq!(n(1), "В 1 плейлисте");
  assert_eq!(n(3), "В 3 плейлистах");
  assert_eq!(n(5), "В 5 плейлистах");
  let en = Catalog::new("en", None);
  assert_eq!(en.fmt("in-playlists", &[("count", 1.into())]), "In 1 playlist");
  assert_eq!(en.fmt("in-playlists", &[("count", 2.into())]), "In 2 playlists");
}

#[test]
fn variables_have_no_bidi_isolation_marks() {
  let es = Catalog::new("es", None);
  let t = es.fmt("search-no-results", &[("query", "abc".into())]);
  assert_eq!(t, "Sin resultados para «abc»");
}

#[test]
fn missing_key_falls_back_to_english_then_to_the_id() {
  let dir = scratch("missing");
  std::fs::create_dir_all(dir.join("es")).unwrap();
  std::fs::write(dir.join("es/main.ftl"), "queue-empty = Vacía\n").unwrap();
  let es = Catalog::new("es", Some(&dir));
  assert_eq!(es.get("queue-empty"), "Vacía");
  assert_eq!(es.get("no-such-key"), "no-such-key");
  std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn override_file_replaces_only_its_keys() {
  let dir = scratch("override");
  std::fs::create_dir_all(dir.join("en")).unwrap();
  std::fs::write(dir.join("en/main.ftl"), "queue-empty = Nothing queued\n").unwrap();
  let en = Catalog::new("en", Some(&dir));
  assert_eq!(en.get("queue-empty"), "Nothing queued");
  assert_eq!(en.get("loading"), Catalog::new("en", None).get("loading"));
  std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn broken_override_is_ignored() {
  let dir = scratch("broken");
  std::fs::create_dir_all(dir.join("en")).unwrap();
  std::fs::write(dir.join("en/main.ftl"), "queue-empty = { $\n").unwrap();
  let en = Catalog::new("en", Some(&dir));
  assert_eq!(en.get("queue-empty"), "The queue is empty");
  std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn all_catalogs_parse_and_share_the_same_keys() {
  let en = ketai_i18n::message_ids("en").unwrap();
  assert!(!en.is_empty());
  for lang in LANGUAGES {
    let ids = ketai_i18n::message_ids(lang).unwrap_or_else(|e| panic!("{lang}: {e}"));
    let missing: Vec<_> = en.difference(&ids).collect();
    let extra: Vec<_> = ids.difference(&en).collect();
    assert!(missing.is_empty() && extra.is_empty(), "{lang}: missing {missing:?} extra {extra:?}");
  }
}

fn scratch(name: &str) -> std::path::PathBuf {
  std::env::temp_dir().join(format!("ketai-i18n-{name}-{}", std::process::id()))
}

#[test]
fn a_message_keeps_its_arguments_until_it_is_rendered() {
  let m = ketai_i18n::Message::new("search-no-results").arg("query", "x");
  assert_eq!(Catalog::new("en", None).render(&m), "No results for «x»");
  assert_eq!(Catalog::new("es", None).render(&m), "Sin resultados para «x»");
}
