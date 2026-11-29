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
const ID2: &str = "unidic-3.1.1";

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
    let mirror = format!("file://{}", dir.join("mirror").display());
    Self::start(dir, &mirror, hash, &[])
  }

  /// Daemon sobre `dir` (que puede traer ya archivos) descargando de `base`.
  fn start(dir: PathBuf, base: &str, hash: &str, extra: &[(&str, &str)]) -> Self {
    fs::create_dir_all(dir.join("music")).unwrap();
    let sums = format!("{ID}={hash},{ID2}={hash}");
    let mut envs = vec![("KETAI_DICT_BASE_URL", base), ("KETAI_DICT_TEST_SHA256", sums.as_str())];
    envs.extend_from_slice(extra);
    let daemon = Daemon::start_in(dir.clone(), &envs);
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
        if !matches!(d["status"].as_str(), Some("preparing" | "downloading" | "resuming" | "cancelling" | "downloaded" | "building")) {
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
  // La letra se guarda en TTML igual, pero sin romanizacion.
  let ttml = std::fs::read_to_string(s.dir.join("home/ketai/lyrics/j.ttml")).unwrap();
  assert!(ttml.contains("君の名は") && !ttml.contains("transliteration"), "{ttml}");
}

#[test]
fn a_manually_placed_zip_is_verified_built_and_used_to_romanize_japanese() {
  let zip = mini_zip();
  let mut s = S::new(&sha(&zip));
  let id = s.track("j.ogg", "[00:01.00]君の名は\n");
  assert_eq!(s.layer_ids(&id), ["original"]);
  place(&s.dict_dir().join(format!("{ID}.zip")), &zip);
  let mut w = s.watcher();
  s.ok("dict.install_local", json!({"id": ID}));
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
  wait_for(&mut w, ID, status_is("missing"));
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
  assert_eq!((d["status"].clone(), d["error"].clone()), (json!("failed"), json!("hash_mismatch")), "{d}");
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

// --- Descarga por HTTP: pausa, reanudar, cancelar y cortes de conexion ---
//
// Servidor HTTP minimo en un thread del test (127.0.0.1, nunca la red):
// entiende `Range` y cada conexion sigue el siguiente modo del plan.

use std::{
  collections::VecDeque,
  io::{BufRead, BufReader},
  net::{TcpListener, TcpStream},
  sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
  },
};

#[derive(Clone, Copy)]
enum Mode {
  /// Responde todo (206 si pidieron rango).
  Full,
  /// Ignora `Range` y responde 200 con el archivo entero.
  NoRange,
  /// Manda n bytes y se queda callado sin cerrar.
  StallAfter(usize),
  /// Manda n bytes y cierra la conexion.
  CloseAfter(usize),
}

struct Server {
  url: String,
  plan: Arc<Mutex<VecDeque<Mode>>>,
  ranges: Arc<Mutex<Vec<Option<String>>>>,
  stop: Arc<AtomicBool>,
}

impl Server {
  fn new(body: Vec<u8>, plan: &[Mode]) -> Self {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let plan = Arc::new(Mutex::new(plan.iter().copied().collect::<VecDeque<_>>()));
    let ranges = Arc::new(Mutex::new(Vec::new()));
    let stop = Arc::new(AtomicBool::new(false));
    let (p, r, st, body) = (plan.clone(), ranges.clone(), stop.clone(), Arc::new(body));
    std::thread::spawn(move || {
      for conn in listener.incoming().flatten() {
        let mode = p.lock().unwrap().pop_front().unwrap_or(Mode::Full);
        let (r, st, body) = (r.clone(), st.clone(), body.clone());
        std::thread::spawn(move || serve(conn, mode, &body, &r, &st));
      }
    });
    Self { url, plan, ranges, stop }
  }

  fn ranges(&self) -> Vec<Option<String>> {
    self.ranges.lock().unwrap().clone()
  }
}

impl Drop for Server {
  fn drop(&mut self) {
    self.stop.store(true, Ordering::SeqCst);
    self.plan.lock().unwrap().clear();
  }
}

fn serve(mut conn: TcpStream, mode: Mode, body: &[u8], ranges: &Mutex<Vec<Option<String>>>, stop: &AtomicBool) {
  let mut reader = BufReader::new(conn.try_clone().unwrap());
  let mut range = None;
  loop {
    let mut line = String::new();
    if reader.read_line(&mut line).unwrap_or(0) == 0 || line.trim().is_empty() {
      break;
    }
    if let Some((k, v)) = line.split_once(':')
      && k.eq_ignore_ascii_case("range")
    {
      range = Some(v.trim().to_string());
    }
  }
  ranges.lock().unwrap().push(range.clone());
  let from: usize = range.as_deref().and_then(|r| r.strip_prefix("bytes=")).and_then(|r| r.trim_end_matches('-').parse().ok()).unwrap_or(0);
  let (head, slice) = if from > 0 && !matches!(mode, Mode::NoRange) {
    let len = body.len();
    let head = format!(
      "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {from}-{}/{len}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
      len - from,
      len - 1
    );
    (head, &body[from..])
  } else {
    (format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n", body.len()), body)
  };
  let _ = conn.write_all(head.as_bytes());
  match mode {
    Mode::Full | Mode::NoRange => {
      let _ = conn.write_all(slice);
    }
    Mode::StallAfter(n) => {
      let _ = conn.write_all(&slice[..n.min(slice.len())]);
      let _ = conn.flush();
      while !stop.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(50));
      }
    }
    Mode::CloseAfter(n) => {
      let _ = conn.write_all(&slice[..n.min(slice.len())]);
    }
  }
  let _ = conn.flush();
  let _ = conn.shutdown(std::net::Shutdown::Both);
}

impl S {
  fn part(&self) -> PathBuf {
    self.dict_dir().join(format!("{ID}.zip.part"))
  }

  fn status(&mut self, id: &str) -> Value {
    let list = self.ok("dict.list", json!({}));
    Self::entry(&list, id)
  }

  fn error_code(&mut self, method: &str, id: &str) -> i64 {
    self.id += 1;
    let r = self.c.request(self.id, method, json!({"id": id}));
    r["error"]["code"].as_i64().unwrap_or_else(|| panic!("{method}: expected an error, got {r}"))
  }
}

/// Espera un `dict.changed` donde `id` cumpla `pred`; devuelve la entrada y
/// los estados vistos por el camino.
fn wait_for(w: &mut Client, id: &str, pred: impl Fn(&Value) -> bool) -> (Value, Vec<String>) {
  let deadline = Instant::now() + Duration::from_secs(30);
  let mut seen = Vec::new();
  while Instant::now() < deadline {
    if let Some(m) = w.read_message()
      && m["event"] == "dict.changed"
    {
      let d = S::entry(&m["data"], id);
      let st = d["status"].as_str().unwrap_or_default().to_string();
      if seen.last() != Some(&st) {
        seen.push(st);
      }
      if pred(&d) {
        return (d, seen);
      }
    }
  }
  panic!("{id}: condition never met, seen {seen:?}");
}

fn wait_file_len(path: &Path, len: u64) {
  let deadline = Instant::now() + Duration::from_secs(10);
  while fs::metadata(path).map(|m| m.len()).unwrap_or(0) != len {
    assert!(Instant::now() < deadline, "{} never reached {len} bytes", path.display());
    std::thread::sleep(Duration::from_millis(20));
  }
}

fn status_is(s: &'static str) -> impl Fn(&Value) -> bool {
  move |d: &Value| d["status"] == s
}

#[test]
fn pause_keeps_the_part_and_resume_continues_with_range_until_installed() {
  let zip = mini_zip();
  let srv = Server::new(zip.clone(), &[Mode::StallAfter(100)]);
  let mut s = S::start(temp_runtime_dir(), &srv.url, &sha(&zip), &[("KETAI_DICT_TEST_READ_TIMEOUT_MS", "3000")]);
  let mut w = s.watcher();
  s.ok("dict.install", json!({"id": ID}));
  wait_file_len(&s.part(), 100);
  s.ok("dict.pause", json!({"id": ID}));
  let (d, _) = wait_for(&mut w, ID, status_is("paused"));
  assert_eq!((d["progress"]["done"].clone(), d["error"].clone()), (json!(100), Value::Null), "{d}");
  assert_eq!(fs::metadata(s.part()).unwrap().len(), 100);
  s.ok("dict.resume", json!({"id": ID}));
  let (d, seen) = wait_for(&mut w, ID, status_is("installed"));
  assert_eq!(d["error"], Value::Null);
  assert!(seen.contains(&"resuming".to_string()) && seen.contains(&"building".to_string()), "{seen:?}");
  assert_eq!(srv.ranges(), [None, Some("bytes=100-".to_string())]);
  assert!(!s.part().exists());
}

#[test]
fn a_stalled_server_never_blocks_replies_and_cancel_deletes_the_part() {
  let zip = mini_zip();
  let srv = Server::new(zip.clone(), &[Mode::StallAfter(100)]);
  let mut s = S::start(temp_runtime_dir(), &srv.url, &sha(&zip), &[("KETAI_DICT_TEST_READ_TIMEOUT_MS", "3000")]);
  let mut w = s.watcher();
  s.ok("dict.install", json!({"id": ID}));
  wait_file_len(&s.part(), 100);
  // Una segunda instalacion espera en la cola.
  s.ok("dict.install", json!({"id": ID2}));
  let t = Instant::now();
  assert_eq!(s.status(ID2)["status"], "preparing");
  s.ok("dict.cancel", json!({"id": ID}));
  assert!(t.elapsed() < Duration::from_secs(1), "replies took {:?}", t.elapsed());
  let (d, seen) = wait_for(&mut w, ID, status_is("missing"));
  assert!(seen.contains(&"cancelling".to_string()), "{seen:?}");
  assert_eq!((d["progress"].clone(), d["error"].clone()), (Value::Null, Value::Null));
  assert!(!s.part().exists());
  // Luego corre la que esperaba.
  wait_for(&mut w, ID2, status_is("installed"));
}

#[test]
fn a_dropped_connection_resumes_automatically_and_installs() {
  let zip = mini_zip();
  let srv = Server::new(zip.clone(), &[Mode::CloseAfter(100)]);
  let mut s = S::start(temp_runtime_dir(), &srv.url, &sha(&zip), &[("KETAI_DICT_TEST_BACKOFF_MS", "100")]);
  let mut w = s.watcher();
  s.ok("dict.install", json!({"id": ID}));
  let (_, seen) = wait_for(&mut w, ID, status_is("installed"));
  assert!(seen.contains(&"resuming".to_string()), "{seen:?}");
  assert_eq!(srv.ranges(), [None, Some("bytes=100-".to_string())]);
}

#[test]
fn a_drop_beyond_the_retries_pauses_with_a_network_error_and_can_resume() {
  let zip = mini_zip();
  let plan = [Mode::CloseAfter(100), Mode::CloseAfter(0), Mode::CloseAfter(0), Mode::CloseAfter(0)];
  let srv = Server::new(zip.clone(), &plan);
  let mut s = S::start(temp_runtime_dir(), &srv.url, &sha(&zip), &[("KETAI_DICT_TEST_BACKOFF_MS", "50")]);
  let mut w = s.watcher();
  s.ok("dict.install", json!({"id": ID}));
  let d = S::wait_settled(&mut w);
  assert_eq!((d["status"].clone(), d["error"].clone(), d["progress"]["done"].clone()), (json!("paused"), json!("network"), json!(100)), "{d}");
  assert_eq!(srv.ranges().len(), 4);
  s.ok("dict.resume", json!({"id": ID}));
  let (d, _) = wait_for(&mut w, ID, status_is("installed"));
  assert_eq!(d["error"], Value::Null);
}

#[test]
fn a_part_left_by_a_previous_run_shows_paused_and_resumes_from_its_size() {
  let zip = mini_zip();
  let dir = temp_runtime_dir();
  place(&dir.join(format!("home/ketai/dictionaries/ja/{ID}/{ID}.zip.part")), &zip[..50]);
  let srv = Server::new(zip.clone(), &[]);
  let mut s = S::start(dir, &srv.url, &sha(&zip), &[]);
  let d = s.status(ID);
  assert_eq!((d["status"].clone(), d["progress"]["done"].clone()), (json!("paused"), json!(50)), "{d}");
  let mut w = s.watcher();
  s.ok("dict.resume", json!({"id": ID}));
  wait_for(&mut w, ID, status_is("installed"));
  assert_eq!(srv.ranges(), [Some("bytes=50-".to_string())]);
}

#[test]
fn a_server_ignoring_range_restarts_from_zero() {
  let zip = mini_zip();
  let dir = temp_runtime_dir();
  place(&dir.join(format!("home/ketai/dictionaries/ja/{ID}/{ID}.zip.part")), &[0xAA; 50]);
  let srv = Server::new(zip.clone(), &[Mode::NoRange]);
  let mut s = S::start(dir, &srv.url, &sha(&zip), &[]);
  let mut w = s.watcher();
  s.ok("dict.resume", json!({"id": ID}));
  let (d, _) = wait_for(&mut w, ID, |d| matches!(d["status"].as_str(), Some("installed" | "failed")));
  assert_eq!((d["status"].clone(), d["error"].clone()), (json!("installed"), Value::Null), "{d}");
}

#[test]
fn pause_and_resume_without_a_download_are_errors() {
  let mut s = S::new("00");
  assert_eq!(s.error_code("dict.pause", ID), 1012);
  assert_eq!(s.error_code("dict.resume", ID), 1012);
}

#[test]
fn the_active_dictionary_is_reported_chosen_in_config_and_regenerates_on_change() {
  let zip = mini_zip();
  let mut s = S::new(&sha(&zip));
  let list = s.ok("dict.list", json!({}));
  assert_eq!(list["active"], Value::Null, "nothing installed, nothing in use");
  let id = s.track("j.ogg", "[00:01.00]君の名は\n");
  place(&s.dict_dir().join(format!("{ID}.zip")), &zip);
  let mut w = s.watcher();
  s.ok("dict.install_local", json!({"id": ID}));
  assert_eq!(S::wait_settled(&mut w)["status"], "installed");
  let list = s.ok("dict.list", json!({}));
  assert_eq!(list["active"], ID);
  assert_eq!(S::entry(&list, ID)["active"], true);
  // La romanizacion se genera con ese diccionario.
  let deadline = Instant::now() + Duration::from_secs(10);
  while !s.layer_ids(&id).contains(&"ja-Latn".to_string()) {
    assert!(Instant::now() < deadline, "no ja-Latn layer");
    std::thread::sleep(Duration::from_millis(50));
  }
  let ttml = s.dir.join("home/ketai/lyrics/j.ttml");
  let first = fs::read_to_string(&ttml).unwrap();
  // Se instala la otra version (copia del mismo diccionario) y se elige en
  // config.toml: pasa a estar en uso y la romanizacion se vuelve a generar.
  let other = if ID == "unidic-3.1.1" { "unidic-2.1.2" } else { "unidic-3.1.1" };
  let from = s.dict_dir();
  let to = from.with_file_name(other);
  fs::create_dir_all(&to).unwrap();
  for f in ["system.dic", "meta.json"] {
    fs::copy(from.join(f), to.join(f)).unwrap();
  }
  let config = s.dir.join("config/ketai");
  fs::create_dir_all(&config).unwrap();
  fs::write(config.join("config.toml"), format!("[lyrics]\njapanese_dictionary = \"{other}\"\n")).unwrap();
  assert_eq!(s.ok("dict.list", json!({}))["active"], other);
  let deadline = Instant::now() + Duration::from_secs(10);
  loop {
    s.layer_ids(&id);
    if fs::read_to_string(&ttml).is_ok_and(|t| t != first) {
      break;
    }
    assert!(Instant::now() < deadline, "the romanization was not made again with the new dictionary");
    std::thread::sleep(Duration::from_millis(100));
  }
}

// --- Volver a descargar, diccionario en uso e instalacion local ---

fn settled_installed(w: &mut Client) {
  let (d, _) = wait_for(w, ID, |d| matches!(d["status"].as_str(), Some("installed" | "failed")));
  assert_eq!((d["status"].clone(), d["error"].clone()), (json!("installed"), Value::Null), "{d}");
}

#[test]
fn redownloading_an_installed_dictionary_removes_it_first_and_pause_resume_work() {
  let zip = mini_zip();
  let srv = Server::new(zip.clone(), &[Mode::Full, Mode::StallAfter(100)]);
  let mut s = S::start(temp_runtime_dir(), &srv.url, &sha(&zip), &[("KETAI_DICT_TEST_READ_TIMEOUT_MS", "3000")]);
  let mut w = s.watcher();
  s.ok("dict.install", json!({"id": ID}));
  settled_installed(&mut w);
  // Volver a descargar: primero se borra lo instalado.
  s.ok("dict.install", json!({"id": ID}));
  wait_for(&mut w, ID, status_is("downloading"));
  assert!(!s.dict_dir().join("system.dic").exists());
  assert!(!s.dict_dir().join("meta.json").exists());
  wait_file_len(&s.part(), 100);
  s.ok("dict.pause", json!({"id": ID}));
  wait_for(&mut w, ID, status_is("paused"));
  assert_eq!(s.status(ID)["status"], "paused");
  s.ok("dict.resume", json!({"id": ID}));
  settled_installed(&mut w);
  assert_eq!(srv.ranges(), [None, None, Some("bytes=100-".to_string())]);
  let files: Vec<String> = fs::read_dir(s.dict_dir()).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
  assert_eq!(files.iter().filter(|f| f.as_str() == "system.dic").count(), 1);
  assert!(!s.part().exists() && !s.dict_dir().join(format!("{ID}.zip")).exists(), "{files:?}");
}

#[test]
fn a_part_always_wins_over_an_installed_dictionary_in_the_list() {
  let zip = mini_zip();
  let mut s = S::new(&sha(&zip));
  place(&s.dict_dir().join(format!("{ID}.zip")), &zip);
  let mut w = s.watcher();
  s.ok("dict.install_local", json!({"id": ID}));
  settled_installed(&mut w);
  drop(w);
  place(&s.part(), &zip[..10]);
  assert_eq!(s.status(ID)["status"], "paused");
}

#[test]
fn redownload_and_remove_wait_in_unloading_while_the_dictionary_is_in_use() {
  let zip = mini_zip();
  let srv = Server::new(zip.clone(), &[]);
  let mut s = S::start(temp_runtime_dir(), &srv.url, &sha(&zip), &[("KETAI_DICT_TEST_HOOKS", "1")]);
  let mut w = s.watcher();
  s.ok("dict.install", json!({"id": ID}));
  settled_installed(&mut w);
  s.ok("dict.debug_acquire", json!({"id": ID}));
  s.ok("dict.install", json!({"id": ID}));
  wait_for(&mut w, ID, status_is("unloading"));
  std::thread::sleep(Duration::from_millis(300));
  assert_eq!(s.status(ID)["status"], "unloading");
  assert!(s.dict_dir().join("system.dic").exists(), "deleted while in use");
  assert_eq!(srv.ranges().len(), 1, "downloaded while in use");
  s.ok("dict.debug_release", json!({"id": ID}));
  settled_installed(&mut w);
  assert_eq!(srv.ranges().len(), 2);
  // Borrar mientras esta en uso tambien espera.
  s.ok("dict.debug_acquire", json!({"id": ID}));
  s.ok("dict.remove", json!({"id": ID}));
  assert_eq!(s.status(ID)["status"], "unloading");
  std::thread::sleep(Duration::from_millis(300));
  assert!(s.dict_dir().join("system.dic").exists(), "deleted while in use");
  s.ok("dict.debug_release", json!({"id": ID}));
  wait_for(&mut w, ID, status_is("missing"));
  assert!(!s.dict_dir().exists());
}

#[test]
fn install_always_downloads_and_install_local_uses_the_verified_zip() {
  let zip = mini_zip();
  let srv = Server::new(zip.clone(), &[]);
  let mut s = S::start(temp_runtime_dir(), &srv.url, &sha(&zip), &[]);
  assert_eq!(s.status(ID)["local_zip"], false);
  assert_eq!(s.error_code("dict.install_local", ID), 1013);
  place(&s.dict_dir().join("unidic-mecab-2.1.2_src.zip"), &zip);
  assert_eq!(s.status(ID)["local_zip"], true);
  assert_eq!(s.status(ID2)["local_zip"], false);
  let mut w = s.watcher();
  // dict.install descarga aunque haya un zip local.
  s.ok("dict.install", json!({"id": ID}));
  settled_installed(&mut w);
  assert_eq!(srv.ranges().len(), 1);
  // dict.install_local no descarga: usa el zip (volviendo a instalar).
  s.ok("dict.install_local", json!({"id": ID}));
  let (_, seen) = wait_for(&mut w, ID, |d| d["status"] == "installed" || d["status"] == "failed");
  assert_eq!(s.status(ID)["status"], "installed", "{seen:?}");
  assert_eq!(srv.ranges().len(), 1);
  assert!(!seen.contains(&"downloading".to_string()), "{seen:?}");
  assert_eq!(s.status(ID)["local_zip"], false);
}

#[test]
fn install_local_verifies_the_hash() {
  let zip = mini_zip();
  let mut s = S::new(&"0".repeat(64));
  place(&s.dict_dir().join(format!("{ID}.zip")), &zip);
  let mut w = s.watcher();
  s.ok("dict.install_local", json!({"id": ID}));
  let d = S::wait_settled(&mut w);
  assert_eq!((d["status"].clone(), d["error"].clone()), (json!("failed"), json!("hash_mismatch")), "{d}");
  assert!(!s.dict_dir().join("system.dic").exists());
}

#[test]
fn installing_a_dictionary_romanizes_the_pending_japanese_songs_of_the_library() {
  let zip = mini_zip();
  let mut s = S::new(&sha(&zip));
  for (name, text) in [("a", "君の名は"), ("b", "名は君")] {
    let audio = s.dir.join("music").join(format!("{name}.ogg"));
    fs::copy(fixture_uri("vorbis.ogg").trim_start_matches("file://"), &audio).unwrap();
    fs::write(audio.with_extension("lrc"), format!("[00:01.00]{text}\n")).unwrap();
  }
  s.ok("library.scan", json!({}));
  place(&s.dict_dir().join(format!("{ID}.zip")), &zip);
  let mut w = s.watcher();
  s.ok("dict.install_local", json!({"id": ID}));
  assert_eq!(S::wait_settled(&mut w)["status"], "installed");
  let lyrics = s.dir.join("home/ketai/lyrics");
  let deadline = Instant::now() + Duration::from_secs(10);
  while !(lyrics.join("a.ttml").exists() && lyrics.join("b.ttml").exists()) {
    assert!(Instant::now() < deadline, "pending Japanese songs were not romanized after the install");
    std::thread::sleep(Duration::from_millis(50));
  }
}
