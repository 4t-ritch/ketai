//! Diccionarios japoneses: `dict.list`, `dict.install`, `dict.remove`, el
//! evento `dict.changed` y la romanizacion japonesa cuando hay uno instalado.
//! Nunca se descarga nada real: el zip es un UniDic diminuto armado aqui, la
//! descarga sale de un `file://` local y el hash esperado se cambia con
//! `KETAI_DICT_TEST_SHA256`.

mod common;

use std::{
  fs,
  io::Write,
  path::{Path, PathBuf},
  time::{Duration, Instant},
};

use common::{Client, Daemon, fixture_uri, temp_runtime_dir};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const ID: &str = "unidic-2.1.2";

/// UniDic minimo con el formato de la 2.1.2: f[0] categoria, f[9]
/// pronunciacion.
fn mini_zip() -> Vec<u8> {
  let lex = "君,0,0,100,名詞,普通名詞,一般,*,*,*,キミ,君,君,キミ\n\
             の,0,0,100,助詞,格助詞,*,*,*,*,ノ,の,の,ノ\n\
             名,0,0,100,名詞,普通名詞,一般,*,*,*,ナ,名,名,ナ\n\
             は,0,0,100,助詞,係助詞,*,*,*,*,ハ,は,は,ワ\n";
  let files = [
    ("unidic-mini/lex.csv", lex),
    ("unidic-mini/matrix.def", "1 1\n0 0 0\n"),
    ("unidic-mini/char.def", "DEFAULT 0 1 0\n"),
    ("unidic-mini/unk.def", "DEFAULT,0,0,1000,補助記号,一般,*,*,*,*\n"),
  ];
  let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
  for (name, body) in files {
    z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
    z.write_all(body.as_bytes()).unwrap();
  }
  z.finish().unwrap().into_inner()
}

fn sha(bytes: &[u8]) -> String {
  Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

struct S {
  dir: PathBuf,
  daemon: Daemon,
  c: Client,
  id: u64,
}

impl S {
  /// Daemon con el hash esperado de `ID` cambiado a `hash` y la descarga
  /// apuntando a `<dir>/mirror`.
  fn new(hash: &str) -> Self {
    let dir = temp_runtime_dir();
    fs::create_dir_all(dir.join("music")).unwrap();
    let mirror = format!("file://{}", dir.join("mirror").display());
    let sums = format!("{ID}={hash}");
    let daemon = Daemon::start_in(dir.clone(), &[("KETAI_DICT_BASE_URL", &mirror), ("KETAI_DICT_TEST_SHA256", &sums)]);
    let c = daemon.connect();
    let mut s = Self { dir, daemon, c, id: 1 };
    let music = s.dir.join("music");
    s.ok("library.add_folder", json!({"path": music}));
    s
  }

  fn dict_dir(&self) -> PathBuf {
    self.dir.join("home/ketai/dictionaries/ja").join(ID)
  }

  fn ok(&mut self, method: &str, params: Value) -> Value {
    self.id += 1;
    let r = self.c.request(self.id, method, params);
    assert!(r.get("error").is_none(), "{method}: {r}");
    r["result"].clone()
  }

  fn watcher(&self) -> Client {
    let mut w = self.daemon.connect();
    w.request(1, "events.subscribe", json!({"topics": ["lyrics"]}));
    w
  }

  fn entry(list: &Value, id: &str) -> Value {
    list["dictionaries"].as_array().unwrap().iter().find(|d| d["id"] == id).unwrap().clone()
  }

  /// Espera un `dict.changed` donde `ID` quede sin actividad.
  fn wait_settled(w: &mut Client) -> Value {
    let deadline = Instant::now() + Duration::from_secs(20);
    while Instant::now() < deadline {
      if let Some(m) = w.read_message()
        && m["event"] == "dict.changed"
      {
        let d = Self::entry(&m["data"], ID);
        if !matches!(d["status"].as_str(), Some("downloading" | "building")) {
          return d;
        }
      }
    }
    panic!("dictionary never settled");
  }

  fn track(&mut self, name: &str, lrc: &str) -> String {
    let audio = self.dir.join("music").join(name);
    fs::copy(fixture_uri("vorbis.ogg").trim_start_matches("file://"), &audio).unwrap();
    fs::write(audio.with_extension("lrc"), lrc).unwrap();
    let uri = format!("file://{}", audio.display());
    self.ok("queue.add", json!({"uris": [uri]}));
    let list = self.ok("queue.list", json!({}));
    list["tracks"].as_array().unwrap().last().unwrap()["id"].as_str().unwrap().to_string()
  }

  fn layer_ids(&mut self, track: &str) -> Vec<String> {
    let layers = self.ok("lyrics.layers", json!({"track_id": track}));
    layers["layers"].as_array().unwrap().iter().map(|l| l["id"].as_str().unwrap().to_string()).collect()
  }
}

impl Drop for S {
  fn drop(&mut self) {
    let _ = fs::remove_dir_all(&self.dir);
  }
}

fn place(path: &Path, bytes: &[u8]) {
  fs::create_dir_all(path.parent().unwrap()).unwrap();
  fs::write(path, bytes).unwrap();
}

#[test]
fn dict_list_shows_both_versions_with_sizes_and_folder() {
  let mut s = S::new("00");
  let list = s.ok("dict.list", json!({}));
  assert_eq!(list["dir"], json!(s.dir.join("home/ketai/dictionaries")));
  let ids: Vec<&str> = list["dictionaries"].as_array().unwrap().iter().map(|d| d["id"].as_str().unwrap()).collect();
  assert_eq!(ids, ["unidic-2.1.2", "unidic-3.1.1"]);
  let d = S::entry(&list, "unidic-3.1.1");
  assert_eq!(d["language"], "ja");
  assert_eq!(d["status"], "missing");
  assert_eq!(d["progress"], Value::Null);
  assert_eq!(d["error"], Value::Null);
  assert_eq!(d["download_bytes"], 551_323_689);
  assert!(d["disk_bytes"].as_u64().unwrap() > 0 && d["ram_bytes"].as_u64().unwrap() > 0);
  assert_eq!(d["path"], json!(s.dir.join("home/ketai/dictionaries/ja/unidic-3.1.1")));
  assert!(d["url"].as_str().unwrap().ends_with("cwj/3.1.1/unidic-cwj-3.1.1.zip"));
}

#[test]
fn japanese_lyrics_are_not_romanized_without_a_dictionary() {
  let mut s = S::new("00");
  let id = s.track("j.ogg", "[00:01.00]君の名は\n");
  s.layer_ids(&id);
  std::thread::sleep(Duration::from_millis(400));
  assert_eq!(s.layer_ids(&id), ["original"]);
  assert!(!s.dir.join("home/ketai/lyrics/j.ttml").exists());
}

#[test]
fn a_manually_placed_zip_is_verified_built_and_used_to_romanize_japanese() {
  let zip = mini_zip();
  let mut s = S::new(&sha(&zip));
  let id = s.track("j.ogg", "[00:01.00]君の名は\n");
  assert_eq!(s.layer_ids(&id), ["original"]);
  place(&s.dict_dir().join(format!("{ID}.zip")), &zip);
  let mut w = s.watcher();
  s.ok("dict.install", json!({"id": ID}));
  let d = S::wait_settled(&mut w);
  assert_eq!((d["status"].clone(), d["error"].clone()), (json!("installed"), Value::Null), "{d}");
  assert!(s.dict_dir().join("system.dic").is_file());
  let meta: Value = serde_json::from_slice(&fs::read(s.dict_dir().join("meta.json")).unwrap()).unwrap();
  assert_eq!(meta["zip_sha256"], json!(sha(&zip)));
  assert!(meta["vibrato"].is_string());
  // El zip se borra despues de compilar.
  assert!(!s.dict_dir().join(format!("{ID}.zip")).exists());
  // La letra japonesa ahora se romaniza sin reiniciar.
  let deadline = Instant::now() + Duration::from_secs(10);
  while !s.layer_ids(&id).contains(&"ja-Latn".to_string()) {
    assert!(Instant::now() < deadline, "no ja-Latn layer");
    std::thread::sleep(Duration::from_millis(50));
  }
  let p = s.ok("lyrics.get", json!({"track_id": id, "primary": "ja-Latn"}));
  assert_eq!(p["lines"][0]["text"], "kimi no na wa");
}

#[test]
fn install_downloads_through_ketai_and_remove_deletes_it() {
  let zip = mini_zip();
  let mut s = S::new(&sha(&zip));
  place(&s.dir.join("mirror/cwj/2.1.2/unidic-mecab-2.1.2_src.zip"), &zip);
  let mut w = s.watcher();
  s.ok("dict.install", json!({"id": ID}));
  assert_eq!(S::wait_settled(&mut w)["status"], "installed");
  assert_eq!(S::entry(&s.ok("dict.list", json!({})), ID)["status"], "installed");
  assert!(!s.dict_dir().join(format!("{ID}.zip.part")).exists());
  s.ok("dict.remove", json!({"id": ID}));
  let d = S::wait_settled(&mut w);
  assert_eq!(d["status"], "missing");
  assert!(!s.dict_dir().exists());
}

#[test]
fn a_hash_mismatch_reports_an_error_and_installs_nothing() {
  let zip = mini_zip();
  let mut s = S::new(&"0".repeat(64));
  place(&s.dir.join("mirror/cwj/2.1.2/unidic-mecab-2.1.2_src.zip"), &zip);
  let mut w = s.watcher();
  s.ok("dict.install", json!({"id": ID}));
  let d = S::wait_settled(&mut w);
  assert_eq!((d["status"].clone(), d["error"].clone()), (json!("missing"), json!("hash_mismatch")), "{d}");
  let left: Vec<_> = fs::read_dir(s.dict_dir()).map(|r| r.flatten().map(|e| e.file_name()).collect()).unwrap_or_default();
  assert!(left.is_empty(), "{left:?}");
}

#[test]
fn unknown_dictionary_is_an_error() {
  let mut s = S::new("00");
  s.id += 1;
  let r = s.c.request(s.id, "dict.install", json!({"id": "nope"}));
  assert!(r["error"].is_object(), "{r}");
}
