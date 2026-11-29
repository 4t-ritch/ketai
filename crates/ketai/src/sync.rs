//! Metodos `sync.selection`, `sync.select` y `sync.plan`.
//!
//! El usuario elige en la PC que carpetas y playlists manda al telefono; la
//! eleccion se guarda en la base (`store`). `sync.plan` arma el manifiesto
//! (ver `ketai_core::sync`) con esas canciones y dice de donde sale cada
//! archivo en la PC: el audio y su TTML canonico. Hashear es lento, por eso
//! corre en su propio thread y los hashes quedan guardados.

use std::{
  collections::HashSet,
  path::{Path, PathBuf},
  sync::mpsc::{self, Sender},
  thread,
};

use ketai_core::sync::{Manifest, Source, hash_file};
use ketai_protocol::{ErrorReply, Request, codes};
use serde_json::{Map, Value, json};

use crate::{
  server::{ClientId, Message},
  store::Store,
};

struct Job {
  client: ClientId,
  request_id: u64,
  method: String,
  params: Map<String, Value>,
}

/// Resultado de una operacion, para el loop central.
pub struct Done {
  pub client: ClientId,
  pub request_id: u64,
  pub result: Result<Value, ErrorReply>,
}

pub struct SyncService {
  jobs: Sender<Job>,
}

impl SyncService {
  pub fn new(tx: Sender<Message>) -> Self {
    let (jobs, rx) = mpsc::channel::<Job>();
    thread::Builder::new()
      .name("ketai-sync".into())
      .spawn(move || {
        let mut store = crate::store::open_default();
        for job in rx {
          let result = run(&mut store, &job, lyrics_base().as_deref());
          if tx.send(Message::Sync(Done { client: job.client, request_id: job.request_id, result })).is_err() {
            return;
          }
        }
      })
      .expect("spawn sync thread");
    Self { jobs }
  }

  pub fn handles(method: &str) -> bool {
    method.starts_with("sync.")
  }

  /// Encola la operacion; la respuesta llega como `Message::Sync`.
  pub fn submit(&self, client: ClientId, req: &Request) {
    let _ = self.jobs.send(Job { client, request_id: req.id, method: req.method.clone(), params: req.params.clone() });
  }
}

/// Carpeta de las letras canonicas: la de config.toml o la default.
fn lyrics_base() -> Option<PathBuf> {
  crate::lyrics_dir::configured_from_config().or_else(crate::lyrics_dir::default_dir)
}

fn run(store: &mut Store, job: &Job, lyrics: Option<&Path>) -> Result<Value, ErrorReply> {
  let id = job.request_id;
  let invalid = |msg: &str| ErrorReply::new(Some(id), codes::INVALID_PARAMS, msg.to_string());
  let db = |e: rusqlite::Error| ErrorReply::new(Some(id), codes::INTERNAL_ERROR, format!("library database: {e}"));
  match job.method.as_str() {
    "sync.selection" => {
      let (folders, playlists) = store.sync_selection().map_err(db)?;
      Ok(json!({"folders": folders, "playlists": playlists}))
    }
    "sync.select" => {
      let list = |key: &str| -> Result<Vec<String>, ErrorReply> {
        match job.params.get(key) {
          None | Some(Value::Null) => Ok(Vec::new()),
          Some(Value::Array(items)) => items
            .iter()
            .map(|v| v.as_str().map(str::to_string))
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| invalid(&format!("{key} must be a list of strings"))),
          Some(_) => Err(invalid(&format!("{key} must be a list of strings"))),
        }
      };
      let (folders, playlists) = (list("folders")?, list("playlists")?);
      if folders.iter().any(|f| !Path::new(f).is_absolute()) {
        return Err(invalid("folders must be absolute paths"));
      }
      let known: HashSet<String> = store.playlists().map_err(db)?.into_iter().map(|p| p.name).collect();
      if let Some(unknown) = playlists.iter().find(|p| !known.contains(*p)) {
        return Err(invalid(&format!("unknown playlist: {unknown}")));
      }
      store.set_sync_selection(&folders, &playlists).map_err(db)?;
      Ok(json!({}))
    }
    "sync.plan" => plan(store, lyrics).map_err(|e| ErrorReply::new(Some(id), codes::INTERNAL_ERROR, e)),
    _ => Err(ErrorReply::new(Some(id), codes::METHOD_NOT_FOUND, "method not found")),
  }
}

/// Manifiesto de lo elegido y, por hash, el audio y la letra en la PC.
fn plan(store: &Store, lyrics: Option<&Path>) -> Result<Value, String> {
  let db = |e: rusqlite::Error| format!("library database: {e}");
  let (folders, playlists) = store.sync_selection().map_err(db)?;
  let roots = store.folders().map_err(db)?;

  // Canciones: las de las carpetas elegidas y las de las playlists elegidas.
  let mut paths: Vec<PathBuf> = Vec::new();
  for f in &folders {
    paths.extend(store.paths_under(Path::new(f)).map_err(db)?);
  }
  let mut lists: Vec<(String, Vec<PathBuf>)> = Vec::new();
  for name in &playlists {
    let uris = store.items(name).map_err(db)?.unwrap_or_default();
    let files: Vec<PathBuf> = uris.iter().filter_map(|u| ketai_core::uri::file_uri_to_path(u)).collect();
    paths.extend(files.iter().cloned());
    lists.push((name.clone(), files));
  }

  let mut seen = HashSet::new();
  let mut sources = Vec::new();
  let mut files = Vec::new();
  let mut hash_of = std::collections::HashMap::new();
  let mut file_of: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
  for path in paths {
    if !seen.insert(path.clone()) {
      continue;
    }
    // Un archivo que ya no esta o no se puede leer no se manda.
    let Some((hash, size)) = hash_cached(store, &path) else { continue };
    let ttml = lyrics.map(|base| crate::lyrics_dir::track_path(base, &path, &roots)).filter(|t| t.is_file());
    sources.push(Source {
      hash: hash.clone(),
      size,
      file_name: path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
      folder: folder_label(&path, &roots),
      lyrics: ttml.is_some(),
    });
    // Una entrada por hash; la letra puede venir de cualquier copia.
    match file_of.get(&hash) {
      Some(&i) => {
        let f: &mut Value = &mut files[i];
        if f["lyrics"].is_null() && ttml.is_some() {
          f["lyrics"] = json!(ttml);
        }
      }
      None => {
        file_of.insert(hash.clone(), files.len());
        files.push(json!({"hash": hash, "path": path, "lyrics": ttml}));
      }
    }
    hash_of.insert(path, hash);
  }
  let lists: Vec<(String, Vec<String>)> =
    lists.into_iter().map(|(name, ps)| (name, ps.iter().filter_map(|p| hash_of.get(p).cloned()).collect())).collect();
  let manifest = Manifest::build(&sources, &lists);
  Ok(json!({"manifest": manifest, "files": files}))
}

/// Hash y tamano del archivo, del cache si no cambio.
fn hash_cached(store: &Store, path: &Path) -> Option<(String, u64)> {
  let meta = std::fs::metadata(path).ok().filter(|m| m.is_file())?;
  let size = meta.len();
  let mtime = meta
    .modified()
    .ok()
    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
    .map(|d| d.as_nanos() as i64)
    .unwrap_or(0);
  if let Ok(Some(h)) = store.cached_hash(path, size, mtime) {
    return Some((h, size));
  }
  let hash = hash_file(path).ok()?;
  let _ = store.save_hash(path, size, mtime, &hash);
  Some((hash, size))
}

/// Carpeta de la cancion como se muestra: relativa a la carpeta de la
/// biblioteca que la contiene; si esta en la raiz, el nombre de la raiz.
fn folder_label(path: &Path, roots: &[PathBuf]) -> String {
  let parent = path.parent().unwrap_or(Path::new(""));
  let name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
  match roots.iter().filter(|r| parent.starts_with(r)).max_by_key(|r| r.components().count()) {
    Some(root) => match parent.strip_prefix(root) {
      Ok(rel) if !rel.as_os_str().is_empty() => rel.to_string_lossy().into_owned(),
      _ => name(root),
    },
    None => name(parent),
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use ketai_core::{library::Entry, metadata::TrackInfo};
  use std::fs;

  struct Tmp(PathBuf);
  impl Tmp {
    fn new(name: &str) -> Tmp {
      let p = std::env::temp_dir().join(format!("ketai-sync-{}-{name}", std::process::id()));
      let _ = fs::remove_dir_all(&p);
      fs::create_dir_all(&p).unwrap();
      Tmp(p)
    }
  }
  impl Drop for Tmp {
    fn drop(&mut self) {
      let _ = fs::remove_dir_all(&self.0);
    }
  }

  fn job(method: &str, params: Value) -> Job {
    Job { client: ClientId::default(), request_id: 1, method: method.into(), params: params.as_object().cloned().unwrap_or_default() }
  }

  fn write(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
  }

  /// Biblioteca: /music con kpop/a.ogg, gym/a.ogg (identica), gym/b.ogg y
  /// rock/c.ogg; letra canonica solo para kpop/a.ogg.
  fn library(t: &Tmp) -> (Store, PathBuf, PathBuf) {
    let music = t.0.join("music");
    let lyrics = t.0.join("lyrics");
    let files = [("kpop/a.ogg", b"AAA" as &[u8]), ("gym/a.ogg", b"AAA"), ("gym/b.ogg", b"BBB"), ("rock/c.ogg", b"CCC")];
    let mut store = Store::open(&t.0.join("library.db")).unwrap();
    store.add_folder(&music).unwrap();
    let entries: Vec<Entry> = files
      .iter()
      .map(|(rel, bytes)| {
        write(&music.join(rel), bytes);
        Entry { path: music.join(rel), info: TrackInfo::default() }
      })
      .collect();
    store.save_batch(&entries).unwrap();
    write(&lyrics.join("kpop/a.ttml"), b"<tt/>");
    (store, music, lyrics)
  }

  #[test]
  fn selection_is_remembered() {
    let t = Tmp::new("remember");
    let (mut store, music, _) = library(&t);
    let gym = music.join("gym").to_string_lossy().into_owned();
    let r = run(&mut store, &job("sync.select", json!({"folders": [gym]})), None).unwrap();
    assert_eq!(r, json!({}));
    let r = run(&mut store, &job("sync.selection", json!({})), None).unwrap();
    assert_eq!(r, json!({"folders": [gym], "playlists": []}));
  }

  #[test]
  fn select_rejects_bad_input() {
    let t = Tmp::new("reject");
    let (mut store, _, _) = library(&t);
    for (params, msg) in [
      (json!({"folders": ["relative"]}), "folders must be absolute paths"),
      (json!({"folders": "x"}), "folders must be a list of strings"),
      (json!({"playlists": ["nope"]}), "unknown playlist: nope"),
    ] {
      let e = run(&mut store, &job("sync.select", params), None).unwrap_err();
      assert_eq!(e.code, codes::INVALID_PARAMS);
      assert_eq!(e.message, msg);
    }
    // La seleccion anterior no cambio.
    let r = run(&mut store, &job("sync.selection", json!({})), None).unwrap();
    assert_eq!(r, json!({"folders": [], "playlists": []}));
  }

  #[test]
  fn plan_dedups_copies_keeps_folders_and_points_to_lyrics() {
    let t = Tmp::new("plan");
    let (mut store, music, lyrics) = library(&t);
    let folders = json!([music.join("kpop"), music.join("gym")]);
    run(&mut store, &job("sync.select", json!({"folders": folders})), None).unwrap();
    let r = run(&mut store, &job("sync.plan", json!({})), Some(&lyrics)).unwrap();
    let m: Manifest = serde_json::from_value(r["manifest"].clone()).unwrap();
    // gym/a.ogg es identica a kpop/a.ogg: una sola entrada con las dos carpetas.
    let names: Vec<(&str, Vec<&str>, bool)> =
      m.tracks.iter().map(|e| (e.file.as_str(), e.folders.iter().map(String::as_str).collect(), e.lyrics)).collect();
    assert_eq!(names, [("a.ogg", vec!["gym", "kpop"], true), ("b.ogg", vec!["gym"], false)]);
    let a = &m.tracks[0];
    let file = r["files"].as_array().unwrap().iter().find(|f| f["hash"] == a.hash.as_str()).unwrap();
    assert_eq!(file["lyrics"], json!(lyrics.join("kpop/a.ttml")));
    assert_eq!(r["files"].as_array().unwrap().len(), 2);
    // rock no estaba elegida.
    assert!(m.tracks.iter().all(|e| e.file != "c.ogg"));
  }

  #[test]
  fn plan_includes_selected_playlists_in_order() {
    let t = Tmp::new("playlists");
    let (mut store, music, _) = library(&t);
    let uri = |rel: &str| format!("file://{}", music.join(rel).display());
    store
      .update::<_, rusqlite::Error>(&["mix"], |l| {
        l[0] = Some(vec![uri("rock/c.ogg"), uri("gym/b.ogg")]);
        Ok(())
      })
      .unwrap()
      .unwrap();
    run(&mut store, &job("sync.select", json!({"playlists": ["mix"]})), None).unwrap();
    let r = run(&mut store, &job("sync.plan", json!({})), None).unwrap();
    let m: Manifest = serde_json::from_value(r["manifest"].clone()).unwrap();
    assert_eq!(m.render_playlist(&m.playlists[0]), "#EXTM3U\n../music/c.ogg\n../music/b.ogg\n");
  }

  #[test]
  fn changed_file_is_hashed_again() {
    let t = Tmp::new("rehash");
    let (store, music, _) = library(&t);
    let p = music.join("gym/b.ogg");
    let (first, _) = hash_cached(&store, &p).unwrap();
    write(&p, b"DIFFERENT");
    let (second, size) = hash_cached(&store, &p).unwrap();
    assert_ne!(first, second);
    assert_eq!(size, 9);
  }
}
