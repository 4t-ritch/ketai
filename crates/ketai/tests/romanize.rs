//! Romanizacion generada: capa `<lang>-Latn` con origen `generated`, TTML en
//! la carpeta de letras y el estado de la carpeta (`lyrics.dir`). Tambien la
//! conversion de toda letra a TTML y `lyrics.import`.

mod common;

use std::{
  fs,
  path::{Path, PathBuf},
  time::{Duration, Instant},
};

use common::{Client, Daemon, fixture_uri, temp_runtime_dir};
use serde_json::{Value, json};

struct S {
  dir: PathBuf,
  daemon: Daemon,
  c: Client,
  id: u64,
}

impl S {
  fn new() -> Self {
    Self::with_env(&[])
  }

  fn with_env(envs: &[(&str, &str)]) -> Self {
    let dir = temp_runtime_dir();
    fs::create_dir_all(dir.join("music")).unwrap();
    let daemon = Daemon::start_in(dir.clone(), envs);
    let c = daemon.connect();
    let mut s = Self { dir, daemon, c, id: 1 };
    let music = s.music();
    s.ok("library.add_folder", json!({"path": music}));
    s
  }

  fn music(&self) -> PathBuf {
    self.dir.join("music")
  }

  fn lyrics_dir(&self) -> PathBuf {
    self.dir.join("home/ketai/lyrics")
  }

  fn track(&self, name: &str) -> PathBuf {
    let target = self.music().join(name);
    fs::copy(fixture_uri("vorbis.ogg").trim_start_matches("file://"), &target).unwrap();
    target
  }

  fn write(&self, name: &str, content: &str) {
    fs::write(self.music().join(name), content).unwrap();
  }

  fn ok(&mut self, method: &str, params: Value) -> Value {
    self.id += 1;
    let r = self.c.request(self.id, method, params);
    assert!(r.get("error").is_none(), "{method}: {r}");
    r["result"].clone()
  }

  fn add(&mut self, path: &Path) -> String {
    let uri = format!("file://{}", path.display());
    self.ok("queue.add", json!({"uris": [uri]}));
    let list = self.ok("queue.list", json!({}));
    list["tracks"].as_array().unwrap().last().unwrap()["id"].as_str().unwrap().to_string()
  }

  fn watcher(&self) -> Client {
    let mut w = self.daemon.connect();
    w.request(1, "events.subscribe", json!({"topics": ["lyrics"]}));
    w
  }

  /// Pide las capas hasta que aparezca `id` (la romanizacion llega despues).
  fn layers_until(&mut self, track: &str, id: &str) -> Value {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
      let layers = self.ok("lyrics.layers", json!({"track_id": track}));
      if layers["layers"].as_array().unwrap().iter().any(|l| l["id"] == id) {
        return layers;
      }
      assert!(Instant::now() < deadline, "no {id} layer: {layers}");
      std::thread::sleep(Duration::from_millis(50));
    }
  }
}

impl Drop for S {
  fn drop(&mut self) {
    let _ = fs::remove_dir_all(&self.dir);
  }
}

fn wait_event(w: &mut Client, name: &str) -> Value {
  let deadline = Instant::now() + Duration::from_secs(5);
  while Instant::now() < deadline {
    if let Some(m) = w.read_message()
      && m["event"] == name
    {
      return m["data"].clone();
    }
  }
  panic!("no {name} event");
}

#[test]
fn korean_lyrics_get_a_generated_romanization_and_a_ttml_file() {
  let mut s = S::new();
  let audio = s.track("k.ogg");
  s.write("k.lrc", "[00:01.00]사랑해\n[00:03.00]너를\n[00:05.00]\n");
  let id = s.add(&audio);
  let mut w = s.watcher();
  // El original sale al instante; la romanizacion avisa con lyrics.changed.
  let first = s.ok("lyrics.layers", json!({"track_id": id}));
  assert_eq!(first["layers"][0]["id"], "original");
  assert_eq!(wait_event(&mut w, "lyrics.changed"), json!({"track_id": id}));
  let layers = s.layers_until(&id, "ko-Latn");
  let rom = layers["layers"].as_array().unwrap().iter().find(|l| l["id"] == "ko-Latn").unwrap().clone();
  assert_eq!((rom["kind"].clone(), rom["origin"].clone()), (json!("romanized"), json!("generated")));
  let p = s.ok("lyrics.get", json!({"track_id": id, "primary": "ko-Latn"}));
  assert_eq!(p["lines"][0]["text"], "saranghae");
  assert_eq!(p["lines"][1]["text"], "neoreul");
  assert_eq!(p["lines"][0]["start_ms"], 1000);
  assert!(p["lines"][0]["words"].is_array(), "timed words for karaoke: {p}");
  // Como subtitulo (secundaria) trae sus palabras con tiempo para animarse.
  let p = s.ok("lyrics.get", json!({"track_id": id, "secondary": ["ko-Latn"]}));
  let words = &p["lines"][0]["secondary_words"]["ko-Latn"];
  assert_eq!(words[0]["text"], "saranghae", "{p}");
  assert_eq!(words[0]["start_ms"], 1000);
  let ttml = fs::read_to_string(s.lyrics_dir().join("k.ttml")).unwrap();
  assert!(ttml.contains("사랑해") && ttml.contains("saranghae"), "{ttml}");
}

#[test]
fn the_generated_romanization_replaces_the_one_in_the_users_files() {
  let mut s = S::new();
  let audio = s.track("r.ogg");
  s.write("r.lrc", "[00:01.00]Привет\n[00:03.00]мир\n");
  s.write("r.romanized.lrc", "[00:01.00]PRIVYET WRONG\n[00:03.00]MEER\n");
  let id = s.add(&audio);
  let layers = s.layers_until(&id, "ru-Latn");
  let ids: Vec<&str> = layers["layers"].as_array().unwrap().iter().map(|l| l["id"].as_str().unwrap()).collect();
  assert!(!ids.contains(&"romanized"), "{ids:?}");
  let p = s.ok("lyrics.get", json!({"track_id": id, "primary": "ru-Latn"}));
  assert_eq!(p["lines"][0]["text"], "Privet");
  // El archivo del usuario no se toca.
  assert!(fs::read_to_string(s.music().join("r.romanized.lrc")).unwrap().contains("WRONG"));
}

#[test]
fn latin_lyrics_are_converted_to_ttml_but_not_romanized() {
  let mut s = S::new();
  let audio = s.track("e.ogg");
  s.write("e.lrc", "[00:01.00]hello\n");
  let id = s.add(&audio);
  s.ok("lyrics.layers", json!({"track_id": id}));
  std::thread::sleep(Duration::from_millis(300));
  let layers = s.ok("lyrics.layers", json!({"track_id": id}));
  assert_eq!(layers["layers"].as_array().unwrap().len(), 1, "{layers}");
  assert_eq!(layers["layers"][0]["origin"], "generated");
  let ttml = fs::read_to_string(s.lyrics_dir().join("e.ttml")).unwrap();
  assert!(ttml.contains("hello") && !ttml.contains("transliteration"), "{ttml}");
  // Por defecto el archivo original no se borra.
  assert!(s.music().join("e.lrc").exists());
}

#[test]
fn lyrics_dir_reports_the_folder_and_falls_back_with_an_event() {
  let mut s = S::new();
  let st = s.ok("lyrics.dir", json!({}));
  assert_eq!(st["using"], json!(s.lyrics_dir()));
  assert_eq!(st["error"], Value::Null);
  // Una ruta configurada que no se puede usar: se usa la default y se avisa.
  let blocker = s.dir.join("file");
  fs::write(&blocker, "x").unwrap();
  let config = s.dir.join("config/ketai");
  fs::create_dir_all(&config).unwrap();
  fs::write(config.join("config.toml"), format!("[lyrics]\ndir = \"{}\"\n", blocker.join("lyrics").display())).unwrap();
  let mut w = s.watcher();
  let st = s.ok("lyrics.dir", json!({}));
  assert_eq!(st["using"], json!(s.lyrics_dir()));
  assert!(st["error"]["code"].is_string(), "{st}");
  assert_eq!(st["error"]["configured"], json!(blocker.join("lyrics")));
  let ev = wait_event(&mut w, "lyrics.dir");
  assert_eq!(ev, st);
}

/// Texto romanizado (como subtitulo) de la primera linea, cuando ya esta.
fn subtitle(s: &mut S, id: &str) -> Option<String> {
  let layers = s.ok("lyrics.layers", json!({"track_id": id}));
  let rom = layers["layers"].as_array()?.iter().find(|l| l["kind"] == "romanized")?["id"].as_str()?.to_string();
  let p = s.ok("lyrics.get", json!({"track_id": id, "secondary": [rom.clone()]}));
  p["lines"][0]["secondary"][rom.as_str()].as_str().map(str::to_string)
}

fn wait_subtitle(s: &mut S, id: &str, want: &str) {
  let deadline = Instant::now() + Duration::from_secs(5);
  loop {
    let got = subtitle(s, id);
    if got.as_deref() == Some(want) {
      return;
    }
    assert!(Instant::now() < deadline, "subtitle {got:?}, want {want:?}");
    std::thread::sleep(Duration::from_millis(100));
  }
}

#[test]
fn lyrics_added_or_edited_while_playing_update_the_romanization_too() {
  let mut s = S::with_env(&[("KETAI_LYRICS_WATCH_MS", "100")]);
  let audio = s.track("h.ogg");
  let id = s.add(&audio);
  s.ok("player.play", json!({}));
  s.ok("player.pause", json!({}));
  std::thread::sleep(Duration::from_millis(300));
  assert_eq!(s.ok("lyrics.get", json!({"track_id": id})), Value::Null);
  // Se agrega la letra sonando: aparece el original y su romanizacion.
  s.write("h.lrc", "[00:01.00]사랑해\n");
  wait_subtitle(&mut s, &id, "saranghae");
  // Se edita la letra: la romanizacion sigue al original.
  std::thread::sleep(Duration::from_millis(1100));
  s.write("h.lrc", "[00:01.00]너를\n");
  wait_subtitle(&mut s, &id, "neoreul");
}

/// Como un cliente: solo reacciona a `lyrics.changed` (pide capas y paquete),
/// sin consultar en bucle. Devuelve el subtitulo al que llega.
fn follow_events(s: &mut S, w: &mut Client, id: &str, want: &str) -> Option<String> {
  let deadline = Instant::now() + Duration::from_secs(5);
  let mut last = None;
  while Instant::now() < deadline {
    let Some(m) = w.read_message() else { continue };
    if m["event"] == "lyrics.changed" && m["data"]["track_id"] == id {
      last = subtitle(s, id);
      if last.as_deref() == Some(want) {
        break;
      }
    }
  }
  last
}

#[test]
fn a_client_that_only_follows_events_gets_the_new_romanization() {
  let mut s = S::with_env(&[("KETAI_LYRICS_WATCH_MS", "100")]);
  let audio = s.track("v.ogg");
  let id = s.add(&audio);
  s.ok("player.play", json!({}));
  s.ok("player.pause", json!({}));
  let mut w = s.watcher();
  w.writer.set_read_timeout(Some(Duration::from_millis(200))).unwrap();
  std::thread::sleep(Duration::from_millis(300));
  s.write("v.lrc", "[00:01.00]사랑해\n");
  assert_eq!(follow_events(&mut s, &mut w, &id, "saranghae").as_deref(), Some("saranghae"), "added");
  std::thread::sleep(Duration::from_millis(1100));
  s.write("v.lrc", "[00:01.00]너를\n");
  assert_eq!(follow_events(&mut s, &mut w, &id, "neoreul").as_deref(), Some("neoreul"), "edited");
}

#[test]
fn a_replaced_lyrics_file_with_an_old_date_still_updates_the_romanization() {
  let mut s = S::with_env(&[("KETAI_LYRICS_WATCH_MS", "100")]);
  let audio = s.track("m.ogg");
  let id = s.add(&audio);
  s.ok("player.play", json!({}));
  s.ok("player.pause", json!({}));
  let mut w = s.watcher();
  w.writer.set_read_timeout(Some(Duration::from_millis(200))).unwrap();
  std::thread::sleep(Duration::from_millis(300));
  s.write("m.lrc", "[00:01.00]사랑해\n");
  assert_eq!(follow_events(&mut s, &mut w, &id, "saranghae").as_deref(), Some("saranghae"));
  // Como un archivo movido o copiado conservando su fecha: mas viejo que el
  // TTML generado.
  let lrc = s.music().join("m.lrc");
  fs::write(&lrc, "[00:01.00]너를 사랑해\n").unwrap();
  let old = std::time::SystemTime::now() - Duration::from_secs(3600 * 24 * 30);
  fs::File::options().write(true).open(&lrc).unwrap().set_modified(old).unwrap();
  assert_eq!(follow_events(&mut s, &mut w, &id, "neoreul saranghae").as_deref(), Some("neoreul saranghae"));
  let p = s.ok("lyrics.get", json!({"track_id": id}));
  assert_eq!(p["lines"][0]["text"], "너를 사랑해", "the original follows the file too");
}

#[test]
fn a_same_size_replacement_with_an_old_date_is_noticed() {
  let mut s = S::with_env(&[("KETAI_LYRICS_WATCH_MS", "100")]);
  let audio = s.track("z.ogg");
  let id = s.add(&audio);
  s.ok("player.play", json!({}));
  s.ok("player.pause", json!({}));
  let mut w = s.watcher();
  w.writer.set_read_timeout(Some(Duration::from_millis(200))).unwrap();
  std::thread::sleep(Duration::from_millis(300));
  let lrc = s.music().join("z.lrc");
  s.write("z.lrc", "[00:01.00]사랑해\n");
  assert_eq!(follow_events(&mut s, &mut w, &id, "saranghae").as_deref(), Some("saranghae"));
  let before = fs::metadata(&lrc).unwrap().modified().unwrap();
  // Mismo largo en bytes y la misma fecha que antes.
  fs::write(&lrc, "[00:01.00]사랑아\n").unwrap();
  fs::File::options().write(true).open(&lrc).unwrap().set_modified(before).unwrap();
  assert!(follow_events(&mut s, &mut w, &id, "saranga").is_some(), "the replacement is noticed");
  assert_eq!(subtitle(&mut s, &id).as_deref(), Some("saranga"));
}

#[test]
fn chinese_lyrics_get_pinyin() {
  let mut s = S::new();
  let audio = s.track("c.ogg");
  s.write("c.lrc", "[00:01.00]我爱你\n");
  let id = s.add(&audio);
  s.layers_until(&id, "zh-Latn");
  assert_eq!(subtitle(&mut s, &id).as_deref(), Some("wǒ ài nǐ"));
}

/// Escanea toda la biblioteca y espera el ultimo progreso.
fn scan_all(s: &mut S) {
  let mut w = s.daemon.connect();
  w.request(1, "events.subscribe", json!({"topics": ["library"]}));
  let job = s.ok("library.scan", json!({}))["job"].as_str().unwrap().to_string();
  let deadline = Instant::now() + Duration::from_secs(10);
  loop {
    assert!(Instant::now() < deadline, "scan never finished");
    let m = w.read_message().expect("event");
    if m["event"] == "library.progress" && m["data"]["job"] == job.as_str() && m["data"]["done"] == m["data"]["total"] {
      return;
    }
  }
}

/// Espera hasta que `path` contenga `text` o pasen `secs` segundos.
fn wait_contains(path: &Path, text: &str, secs: u64) -> bool {
  let deadline = Instant::now() + Duration::from_secs(secs);
  while Instant::now() < deadline {
    if fs::read_to_string(path).is_ok_and(|t| t.contains(text)) {
      return true;
    }
    std::thread::sleep(Duration::from_millis(50));
  }
  false
}

/// Espera hasta que `path` exista (o no) o pasen `secs` segundos.
fn wait_file(path: &Path, exists: bool, secs: u64) -> bool {
  let deadline = Instant::now() + Duration::from_secs(secs);
  while Instant::now() < deadline {
    if path.exists() == exists {
      return true;
    }
    std::thread::sleep(Duration::from_millis(50));
  }
  path.exists() == exists
}

#[test]
fn a_library_scan_romanizes_songs_that_were_never_opened() {
  let mut s = S::new();
  s.track("a.ogg");
  s.write("a.lrc", "[00:01.00]사랑해\n");
  s.track("b.ogg");
  s.write("b.lrc", "[00:01.00]привет\n");
  scan_all(&mut s);
  // El TTML se escribe primero con la letra y despues se le agrega la
  // romanizacion: se espera el contenido, no solo el archivo.
  let ttml = s.lyrics_dir().join("a.ttml");
  assert!(wait_contains(&ttml, "saranghae", 5), "batch romanization never wrote {}", ttml.display());
  assert!(wait_contains(&s.lyrics_dir().join("b.ttml"), "privet", 5));
}

#[test]
fn romanize_library_false_turns_the_batch_off_but_not_the_open_song() {
  let dir_cfg = |s: &S| s.dir.join("config/ketai");
  let mut s = S::new();
  fs::create_dir_all(dir_cfg(&s)).unwrap();
  fs::write(dir_cfg(&s).join("config.toml"), "[lyrics]\nromanize_library = false\n").unwrap();
  s.track("a.ogg");
  s.write("a.lrc", "[00:01.00]사랑해\n");
  let opened = s.track("o.ogg");
  s.write("o.lrc", "[00:01.00]너를\n");
  scan_all(&mut s);
  let id = s.add(&opened);
  s.layers_until(&id, "ko-Latn");
  assert!(!s.lyrics_dir().join("a.ttml").exists(), "batch ran with romanize_library = false");
}

#[test]
fn a_scan_keeps_the_lyrics_of_songs_that_no_longer_exist() {
  let mut s = S::new();
  let audio = s.track("gone.ogg");
  s.write("gone.lrc", "[00:01.00]사랑해\n");
  scan_all(&mut s);
  let ttml = s.lyrics_dir().join("gone.ttml");
  assert!(wait_file(&ttml, true, 5));
  let own = s.lyrics_dir().join("mine.ttml");
  fs::write(&own, "<tt xmlns=\"http://www.w3.org/ns/ttml\"><body><div><p>hola</p></div></body></tt>").unwrap();
  fs::remove_file(&audio).unwrap();
  fs::remove_file(s.music().join("gone.lrc")).unwrap();
  scan_all(&mut s);
  std::thread::sleep(Duration::from_millis(500));
  // El TTML puede ser la unica copia de la letra: no se borra.
  assert!(ttml.exists(), "the TTML of a removed song was deleted");
  assert!(own.exists(), "a user TTML was deleted");
}

#[test]
fn new_lyrics_are_found_by_the_periodic_pass_without_opening_the_song() {
  let mut s = S::with_env(&[("KETAI_LYRICS_LIBRARY_MS", "300")]);
  s.track("late.ogg");
  scan_all(&mut s);
  s.write("late.lrc", "[00:01.00]사랑해\n");
  assert!(wait_contains(&s.lyrics_dir().join("late.ttml"), "saranghae", 5), "periodic pass never romanized new lyrics");
}

/// Escribe `[lyrics]` en config.toml.
fn lyrics_config(s: &S, body: &str) {
  let dir = s.dir.join("config/ketai");
  fs::create_dir_all(&dir).unwrap();
  fs::write(dir.join("config.toml"), format!("[lyrics]\n{body}\n")).unwrap();
}

#[test]
fn translations_are_saved_in_the_ttml_and_kept_by_the_romanization() {
  let mut s = S::new();
  let audio = s.track("t.ogg");
  s.write("t.lrc", "[00:01.00]사랑해\n[00:03.00]너를\n");
  s.write("t.es.lrc", "[00:01.00]te amo\n[00:03.00]a ti\n");
  let id = s.add(&audio);
  let layers = s.layers_until(&id, "ko-Latn");
  let ids: Vec<&str> = layers["layers"].as_array().unwrap().iter().map(|l| l["id"].as_str().unwrap()).collect();
  assert_eq!(ids, ["original", "es", "ko-Latn"], "{layers}");
  let ttml = fs::read_to_string(s.lyrics_dir().join("t.ttml")).unwrap();
  assert!(ttml.contains("xml:lang=\"es\"") && ttml.contains("te amo") && ttml.contains("saranghae"), "{ttml}");
  let p = s.ok("lyrics.get", json!({"track_id": id, "secondary": ["es"]}));
  assert_eq!(p["lines"][1]["secondary"]["es"], "a ti");
}

#[test]
fn delete_original_removes_the_converted_files_after_saving_the_ttml() {
  let mut s = S::new();
  lyrics_config(&s, "delete_original = true");
  let audio = s.track("d.ogg");
  s.write("d.lrc", "[00:01.00]hello\n[00:03.00]world\n");
  s.write("d.txt", "hello\nworld\n");
  s.write("d.es.lrc", "[00:01.00]hola\n[00:03.00]mundo\n");
  // Una traduccion que no se alinea no entra al TTML: no se borra.
  s.write("d.fr.txt", "un\ndeux\ntrois\n");
  let id = s.add(&audio);
  s.ok("lyrics.layers", json!({"track_id": id}));
  for name in ["d.lrc", "d.txt", "d.es.lrc"] {
    assert!(!s.music().join(name).exists(), "{name} was not deleted");
  }
  assert!(s.music().join("d.fr.txt").exists(), "a translation that was not saved was deleted");
  let ttml = fs::read_to_string(s.lyrics_dir().join("d.ttml")).unwrap();
  assert!(ttml.contains("world") && ttml.contains("mundo"), "{ttml}");
  // La letra se sigue sirviendo desde el TTML.
  let p = s.ok("lyrics.get", json!({"track_id": id, "secondary": ["es"]}));
  assert_eq!((p["lines"][1]["text"].clone(), p["lines"][1]["secondary"]["es"].clone()), (json!("world"), json!("mundo")));
}

#[test]
fn an_edited_lyrics_file_replaces_the_converted_ttml() {
  let mut s = S::new();
  let audio = s.track("v.ogg");
  s.write("v.lrc", "[00:01.00]first\n");
  let id = s.add(&audio);
  s.ok("lyrics.layers", json!({"track_id": id}));
  s.write("v.lrc", "[00:01.00]second\n");
  let p = s.ok("lyrics.get", json!({"track_id": id}));
  assert_eq!(p["lines"][0]["text"], "second");
  assert!(fs::read_to_string(s.lyrics_dir().join("v.ttml")).unwrap().contains("second"));
}

#[test]
fn imported_lyrics_are_saved_as_ttml_and_win_over_unchanged_files() {
  let mut s = S::new();
  let audio = s.track("i.ogg");
  s.write("i.txt", "old line\n");
  let id = s.add(&audio);
  s.ok("lyrics.layers", json!({"track_id": id}));
  let mut w = s.watcher();
  s.ok("lyrics.import", json!({"track_id": id, "text": "[00:01.00]hola\n[00:02.50]mundo\n"}));
  assert_eq!(wait_event(&mut w, "lyrics.changed"), json!({"track_id": id}));
  let p = s.ok("lyrics.get", json!({"track_id": id}));
  assert_eq!((p["lines"][1]["text"].clone(), p["lines"][1]["start_ms"].clone()), (json!("mundo"), json!(2500)));
  let ttml = fs::read_to_string(s.lyrics_dir().join("i.ttml")).unwrap();
  assert!(ttml.contains("origin=\"import\"") && ttml.contains("hola"), "{ttml}");
  // El archivo del usuario no se toca y no le gana a la letra importada.
  assert!(s.music().join("i.txt").exists());
  let p = s.ok("lyrics.get", json!({"track_id": id}));
  assert_eq!(p["lines"][0]["text"], "hola");
}

#[test]
fn imported_lyrics_get_romanized_and_empty_text_is_rejected() {
  let mut s = S::new();
  let audio = s.track("j.ogg");
  let id = s.add(&audio);
  s.ok("lyrics.import", json!({"track_id": id, "text": "사랑해\n너를"}));
  s.layers_until(&id, "ko-Latn");
  s.id += 1;
  let r = s.c.request(s.id, "lyrics.import", json!({"track_id": id, "text": " \n "}));
  assert_eq!(r["error"]["code"], -32602, "{r}");
  let r = s.c.request(s.id + 1, "lyrics.import", json!({"track_id": id}));
  assert_eq!(r["error"]["code"], -32602, "{r}");
}

#[test]
fn delete_original_keeps_the_files_when_the_ttml_would_only_live_in_the_session() {
  let mut s = S::new();
  // Ni la carpeta configurada ni la de por defecto se pueden usar: se usa la
  // de la sesion.
  let _ = fs::remove_dir_all(s.dir.join("home/ketai"));
  fs::write(s.dir.join("home/ketai"), "x").unwrap();
  lyrics_config(&s, &format!("delete_original = true\ndir = \"{}\"", s.dir.join("home/ketai/lyrics").display()));
  let audio = s.track("r.ogg");
  s.write("r.lrc", "[00:01.00]hello\n[00:03.00]world\n");
  let id = s.add(&audio);
  let st = s.ok("lyrics.dir", json!({}));
  assert_eq!(st["using"], Value::Null, "{st}");
  let p = s.ok("lyrics.get", json!({"track_id": id}));
  assert_eq!(p["lines"][1]["text"], "world");
  assert!(s.music().join("r.lrc").exists(), "original deleted while the TTML is session-only");
}

#[test]
fn delete_original_keeps_a_ttml_file_whose_own_layers_were_not_saved() {
  let mut s = S::new();
  lyrics_config(&s, "delete_original = true");
  let audio = s.track("k.ogg");
  s.write(
    "k.ttml",
    r#"<tt xmlns="http://www.w3.org/ns/ttml" xmlns:itunes="http://music.apple.com/lyric-ttml-internal"><head><metadata><iTunesMetadata xmlns="http://music.apple.com/lyric-ttml-internal"><transliterations><transliteration xml:lang="ko-Latn"><text for="L1">SARANGHAE MINE</text></transliteration></transliterations></iTunesMetadata></metadata></head><body><div><p begin="1.0" end="3.0" itunes:key="L1">사랑해</p></div></body></tt>"#,
  );
  let id = s.add(&audio);
  s.ok("lyrics.layers", json!({"track_id": id}));
  assert!(s.music().join("k.ttml").exists(), "a TTML with a romanization that was not saved was deleted");
}

#[test]
fn a_user_ttml_in_the_lyrics_folder_is_never_overwritten_even_if_it_cannot_be_read() {
  let mut s = S::new();
  let audio = s.track("u.ogg");
  s.write("u.lrc", "[00:01.00]hello\n");
  fs::create_dir_all(s.lyrics_dir()).unwrap();
  let own = s.lyrics_dir().join("u.ttml");
  fs::write(&own, "<tt>broken").unwrap();
  let id = s.add(&audio);
  let p = s.ok("lyrics.get", json!({"track_id": id}));
  assert_eq!(p["lines"][0]["text"], "hello");
  assert_eq!(fs::read_to_string(&own).unwrap(), "<tt>broken");
}
