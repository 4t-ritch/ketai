//! `backup.export` y `backup.import`: el zip de una PC se importa en otra
//! con la musica en otras carpetas.

mod common;

use std::fs;
use std::path::PathBuf;

use common::{Daemon, temp_runtime_dir};
use serde_json::json;

fn fixture() -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../ketai-core/tests/fixtures/full_tags.ogg")
}

#[test]
fn export_then_import_on_another_pc_merges_playlists() {
  let dir_a = temp_runtime_dir();
  fs::create_dir_all(dir_a.join("music/band")).unwrap();
  fs::create_dir_all(dir_a.join("music/playlists")).unwrap();
  let song_a = dir_a.join("music/band/full_tags.ogg");
  fs::copy(fixture(), &song_a).unwrap();
  fs::write(dir_a.join("music/playlists/road.m3u8"), format!("#EXTM3U\n{}\n", song_a.display())).unwrap();
  let a = Daemon::start_in(dir_a.clone(), &[]);
  let mut c = a.connect();
  let r = c.request(2, "backup.export", json!({}));
  let path = r["result"]["path"].as_str().unwrap_or_else(|| panic!("{r}")).to_string();
  assert!(path.starts_with(&dir_a.join("home/ketai/backups").display().to_string()), "{path}");
  assert_eq!(r["result"]["playlists"], 1);

  let dir_b = temp_runtime_dir();
  fs::create_dir_all(dir_b.join("music/other")).unwrap();
  let song_b = dir_b.join("music/other/full_tags.ogg");
  fs::copy(fixture(), &song_b).unwrap();
  let b = Daemon::start_in(dir_b.clone(), &[]);
  let mut c = b.connect();
  let r = c.request(2, "backup.import", json!({"path": path}));
  assert_eq!(r["result"]["playlists"], 1, "{r}");
  assert_eq!(r["result"]["missing"], 0);
  let text = fs::read_to_string(dir_b.join("music/playlists/road.m3u8")).unwrap();
  assert!(text.contains(&song_b.display().to_string()), "{text}");

  // Sin path: parametros invalidos. Un archivo que no es respaldo: error.
  assert_eq!(c.request(3, "backup.import", json!({}))["error"]["code"], -32602);
  assert_eq!(c.request(4, "backup.import", json!({"path": song_b}))["error"]["code"], -32603);
  drop((a, b));
  let _ = fs::remove_dir_all(dir_a);
  let _ = fs::remove_dir_all(dir_b);
}
