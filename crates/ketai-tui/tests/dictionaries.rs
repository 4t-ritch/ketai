//! Popup de diccionarios japoneses: versiones, lo que se gana y se pierde,
//! carpeta, progreso, errores traducidos y teclas para instalar o borrar.

use ketai_tui::{
  app::{App, PaletteAction, PaletteItem},
  client::DaemonMsg,
  ui,
};
use ratatui::{
  Terminal,
  backend::TestBackend,
  crossterm::event::{KeyCode, KeyEvent, KeyModifiers},
};
use serde_json::{Value, json};

fn screen(app: &App) -> String {
  let mut term = Terminal::new(TestBackend::new(120, 40)).unwrap();
  term.draw(|f| ui::draw(f, app)).unwrap();
  let buf = term.backend().buffer();
  (0..buf.area.height).map(|y| (0..buf.area.width).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>() + "\n").collect()
}

fn list(status_212: &str, progress: Value, error: Value) -> Value {
  json!({"dir": "/home/me/ketai/dictionaries", "dictionaries": [
    {"id": "unidic-2.1.2", "language": "ja", "download_bytes": 140517811u64, "disk_bytes": 199000000u64, "ram_bytes": 220000000u64,
     "url": "https://x/2.zip", "status": status_212, "progress": progress, "error": error,
     "path": "/home/me/ketai/dictionaries/ja/unidic-2.1.2"},
    {"id": "unidic-3.1.1", "language": "ja", "download_bytes": 551323689u64, "disk_bytes": 717000000u64, "ram_bytes": 730000000u64,
     "url": "https://x/3.zip", "status": "installed", "progress": null, "error": null,
     "path": "/home/me/ketai/dictionaries/ja/unidic-3.1.1"},
  ]})
}

fn key(c: KeyCode) -> KeyEvent {
  KeyEvent::new(c, KeyModifiers::NONE)
}

fn open(app: &mut App) -> Vec<(String, Value)> {
  app.palette_open = true;
  app.palette_cursor = app.palette_items().iter().position(|i| *i == PaletteItem::Action(PaletteAction::Dictionaries)).unwrap();
  app.on_key(key(KeyCode::Enter))
}

#[test]
fn the_palette_opens_the_dictionaries_popup_with_gains_losses_path_and_keys() {
  let mut app = App { connected: true, ..App::default() };
  let cmds = open(&mut app);
  assert!(app.dicts_open);
  assert_eq!(cmds, vec![("dict.list".to_string(), json!({}))]);
  app.sent(7, "dict.list");
  app.on_daemon(DaemonMsg::Reply { id: 7, result: Ok(list("missing", Value::Null, Value::Null)) });
  let s = screen(&app);
  for want in [
    "Diccionarios",
    "UniDic 2.1.2",
    "UniDic 3.1.1",
    "Más ligero pero menor precisión",
    "141 MB",
    "199 MB",
    "220 MB",
    "730 MB",
    "/home/me/ketai/dictionaries/ja/unidic-2.1.2",
    "No instalado",
    "Instalado",
  ] {
    assert!(s.contains(want), "missing {want:?}\n{s}");
  }
  // Instalar la seleccionada (la primera) y borrar la segunda.
  assert_eq!(app.on_key(key(KeyCode::Char('i'))), vec![("dict.install".to_string(), json!({"id": "unidic-2.1.2"}))]);
  app.on_key(key(KeyCode::Down));
  assert_eq!(app.on_key(key(KeyCode::Char('d'))), vec![("dict.remove".to_string(), json!({"id": "unidic-3.1.1"}))]);
  app.on_key(key(KeyCode::Esc));
  assert!(!app.dicts_open);
}

#[test]
fn progress_and_errors_come_from_dict_changed() {
  let mut app = App { connected: true, ..App::default() };
  open(&mut app);
  app.on_daemon(DaemonMsg::Event { name: "dict.changed".into(), data: list("downloading", json!({"done": 70258906, "total": 140517811}), Value::Null) });
  assert!(screen(&app).contains("Descargando 50%"), "{}", screen(&app));
  app.on_daemon(DaemonMsg::Event { name: "dict.changed".into(), data: list("missing", Value::Null, json!("hash_mismatch")) });
  let s = screen(&app);
  assert!(s.contains("no coincide"), "{s}");
  app.i18n = ketai_i18n::Catalog::new("en", None);
  let s = screen(&app);
  assert!(s.contains("Dictionaries") && s.contains("Lighter but less accurate"), "{s}");
}
