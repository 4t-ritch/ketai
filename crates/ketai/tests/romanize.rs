//! Romanizacion generada: capa `<lang>-Latn` con origen `generated`, TTML en
//! la carpeta de letras y el estado de la carpeta (`lyrics.dir`).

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
    let dir = temp_runtime_dir();
    fs::create_dir_all(dir.join("music")).unwrap();
    let daemon = Daemon::start_in(dir.clone(), &[]);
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
fn latin_lyrics_are_not_romanized() {
  let mut s = S::new();
  let audio = s.track("e.ogg");
  s.write("e.lrc", "[00:01.00]hello\n");
  let id = s.add(&audio);
  s.ok("lyrics.layers", json!({"track_id": id}));
  std::thread::sleep(Duration::from_millis(300));
  let layers = s.ok("lyrics.layers", json!({"track_id": id}));
  assert_eq!(layers["layers"].as_array().unwrap().len(), 1);
  assert!(!s.lyrics_dir().join("e.ttml").exists());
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
