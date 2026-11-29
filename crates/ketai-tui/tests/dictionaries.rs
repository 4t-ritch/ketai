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
  screen_sized(app, 120, 40)
}

fn screen_sized(app: &App, w: u16, h: u16) -> String {
  let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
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
    "Más liviano, menos preciso",
    "141 MB",
    "199 MB",
    "220 MB",
    "/home/me/ketai/dictionaries/ja/unidic-2.1.2",
    "No instalado",
    "Instalado",
  ] {
    assert!(s.contains(want), "missing {want:?}\n{s}");
  }
  // Instalar la seleccionada (la primera) y borrar la segunda.
  assert_eq!(app.on_key(key(KeyCode::Char('i'))), vec![("dict.install".to_string(), json!({"id": "unidic-2.1.2"}))]);
  app.on_key(key(KeyCode::Down));
  // Solo se detalla el elegido: ahora la 3.1.1.
  let s = screen(&app);
  assert!(s.contains("730 MB") && !s.contains("220 MB"), "{s}");
  assert_eq!(app.on_key(key(KeyCode::Char('d'))), vec![("dict.remove".to_string(), json!({"id": "unidic-3.1.1"}))]);
  app.on_key(key(KeyCode::Esc));
  assert!(!app.dicts_open);
}

#[test]
fn progress_and_errors_come_from_dict_changed() {
  let mut app = App { connected: true, ..App::default() };
  open(&mut app);
  let progress = json!({"done": 70258906, "total": 140517811, "bytes_per_sec": 3200000});
  app.on_daemon(DaemonMsg::Event { name: "dict.changed".into(), data: list("downloading", progress, Value::Null) });
  let s = screen(&app);
  for want in ["Descargando", "█", "░", "50%", "70 / 141 MB", "3.2 MB/s"] {
    assert!(s.contains(want), "missing {want:?}\n{s}");
  }
  app.on_daemon(DaemonMsg::Event { name: "dict.changed".into(), data: list("failed", Value::Null, json!("hash_mismatch")) });
  let s = screen(&app);
  assert!(s.contains("no coincide") && s.contains("Falló"), "{s}");
  app.i18n = ketai_i18n::Catalog::new("en", None);
  let s = screen(&app);
  assert!(s.contains("Dictionaries") && s.contains("Lighter, less accurate"), "{s}");
}

#[test]
fn every_state_is_localized_and_paused_keeps_its_bar() {
  let mut app = App { connected: true, ..App::default() };
  open(&mut app);
  for (status, want) in [
    ("preparing", "Preparando"),
    ("paused", "Descarga pausada"),
    ("resuming", "Reanudando"),
    ("cancelling", "Cancelando descarga"),
    ("downloaded", "Descargado (verificado)"),
    ("building", "Compilando"),
    ("failed", "Falló"),
  ] {
    app.on_daemon(DaemonMsg::Event { name: "dict.changed".into(), data: list(status, Value::Null, Value::Null) });
    assert!(screen(&app).contains(want), "{status}: missing {want:?}\n{}", screen(&app));
  }
  let progress = json!({"done": 14100000, "total": 140517811, "bytes_per_sec": 0});
  app.on_daemon(DaemonMsg::Event { name: "dict.changed".into(), data: list("paused", progress, json!("network")) });
  let s = screen(&app);
  assert!(s.contains("10%") && s.contains("Se perdió la conexión") && !s.contains("MB/s"), "{s}");
}

#[test]
fn the_footer_and_texts_wrap_instead_of_being_cut_at_100_columns() {
  let mut app = App { connected: true, ..App::default() };
  open(&mut app);
  let mut data = list("missing", Value::Null, Value::Null);
  let dir = "/srv/someone-with-a-long-name/ketai/dictionaries/ja/unidic-2.1.2";
  data["dictionaries"][0]["path"] = json!(dir);
  app.on_daemon(DaemonMsg::Event { name: "dict.changed".into(), data });
  let s = screen_sized(&app, 100, 40);
  assert!(s.contains(dir), "path cut\n{s}");
  assert!(s.contains("pulsa m."), "manual hint cut\n{s}");
  assert!(s.contains("Más liviano, menos preciso"), "trade-off cut\n{s}");
  // Ya instalada, la forma de instalarla a mano no se muestra.
  app.on_key(key(KeyCode::Down));
  assert!(!screen_sized(&app, 100, 40).contains("pulsa m."));
  app.on_key(key(KeyCode::Up));
  // En una terminal baja se desplaza para mostrar el elegido.
  app.on_key(key(KeyCode::Down));
  let s = screen_sized(&app, 80, 18);
  assert!(s.contains("UniDic 3.1.1") && s.contains("esc  cerrar"), "{s}");
}

#[test]
fn only_the_keys_valid_for_the_selected_state_are_shown_and_accepted() {
  let mut app = App { connected: true, ..App::default() };
  open(&mut app);
  let progress = json!({"done": 1, "total": 140517811, "bytes_per_sec": 0});
  app.on_daemon(DaemonMsg::Event { name: "dict.changed".into(), data: list("downloading", progress.clone(), Value::Null) });
  let s = screen(&app);
  assert!(s.contains("pausar") && s.contains("cancelar") && s.contains("cerrar"), "{s}");
  assert!(!s.contains("i  instalar") && !s.contains("d  borrar") && !s.contains("reanudar"), "{s}");
  assert_eq!(app.on_key(key(KeyCode::Char('i'))), vec![]);
  assert_eq!(app.on_key(key(KeyCode::Char('d'))), vec![]);
  assert_eq!(app.on_key(key(KeyCode::Char('p'))), vec![("dict.pause".to_string(), json!({"id": "unidic-2.1.2"}))]);
  assert_eq!(app.on_key(key(KeyCode::Char('c'))), vec![("dict.cancel".to_string(), json!({"id": "unidic-2.1.2"}))]);
  app.on_daemon(DaemonMsg::Event { name: "dict.changed".into(), data: list("paused", progress, Value::Null) });
  assert!(screen(&app).contains("reanudar"));
  assert_eq!(app.on_key(key(KeyCode::Char('p'))), vec![("dict.resume".to_string(), json!({"id": "unidic-2.1.2"}))]);
  app.on_daemon(DaemonMsg::Event { name: "dict.changed".into(), data: list("building", Value::Null, Value::Null) });
  assert_eq!(app.on_key(key(KeyCode::Char('c'))), vec![]);
  // La segunda (instalada): volver a descargar y borrar, sin pausa.
  app.on_key(key(KeyCode::Down));
  let s = screen(&app);
  assert!(s.contains("volver a descargar") && s.contains("borrar") && !s.contains("pausar"), "{s}");
}

#[test]
fn the_dictionary_in_use_is_marked_and_another_installed_one_can_be_chosen() {
  let dir = std::env::temp_dir().join(format!("ketai-dict-use-{}", std::process::id()));
  std::fs::create_dir_all(&dir).unwrap();
  let path = dir.join("config.toml");
  std::fs::write(&path, "# keep\n[lyrics]\nmode = \"karaoke\"\n").unwrap();
  let mut app = App { connected: true, config_path: Some(path.clone()), ..App::default() };
  open(&mut app);
  let mut l = list("installed", Value::Null, Value::Null);
  l["active"] = json!("unidic-3.1.1");
  l["dictionaries"][1]["active"] = json!(true);
  l["dictionaries"][0]["active"] = json!(false);
  app.on_daemon(DaemonMsg::Event { name: "dict.changed".into(), data: l });
  // El cursor esta en la 2.1.2 (instalada, no en uso): se puede usar.
  app.dicts_cursor = 0;
  let s = screen(&app);
  assert!(s.contains("En uso"), "the active one is marked:\n{s}");
  assert!(s.contains("usar"), "the key to use it is offered:\n{s}");
  let cmds = app.on_key(key(KeyCode::Char('u')));
  let methods: Vec<&str> = cmds.iter().map(|(m, _)| m.as_str()).collect();
  assert!(methods.contains(&"dict.list") && methods.contains(&"lyrics.rescan"), "{methods:?}");
  let text = std::fs::read_to_string(&path).unwrap();
  assert_eq!(text, "# keep\n[lyrics]\njapanese_dictionary = \"unidic-2.1.2\"\nmode = \"karaoke\"\n");
  // La que ya esta en uso no ofrece usarla.
  app.dicts_cursor = 1;
  assert!(app.on_key(key(KeyCode::Char('u'))).is_empty());
  std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn i_downloads_and_m_installs_the_local_zip_only_when_there_is_one() {
  let mut app = App { connected: true, ..App::default() };
  open(&mut app);
  app.on_daemon(DaemonMsg::Event { name: "dict.changed".into(), data: list("missing", Value::Null, Value::Null) });
  let s = screen(&app);
  assert!(s.contains("i  descargar") && !s.contains("instalar zip local") && !s.contains("Hay un zip"), "{s}");
  assert_eq!(app.on_key(key(KeyCode::Char('m'))), vec![]);
  assert_eq!(app.on_key(key(KeyCode::Char('i'))), vec![("dict.install".to_string(), json!({"id": "unidic-2.1.2"}))]);
  let mut data = list("missing", Value::Null, Value::Null);
  data["dictionaries"][0]["local_zip"] = json!(true);
  data["dictionaries"][1]["local_zip"] = json!(true);
  app.on_daemon(DaemonMsg::Event { name: "dict.changed".into(), data });
  let s = screen(&app);
  assert!(s.contains("m  instalar zip local") && s.contains("Hay un zip en la carpeta: pulsa m para instalarlo"), "{s}");
  assert_eq!(app.on_key(key(KeyCode::Char('m'))), vec![("dict.install_local".to_string(), json!({"id": "unidic-2.1.2"}))]);
  assert_eq!(app.on_key(key(KeyCode::Char('i'))), vec![("dict.install".to_string(), json!({"id": "unidic-2.1.2"}))]);
  // Instalado con un zip al lado: tambien se puede reinstalar desde el zip.
  app.on_key(key(KeyCode::Down));
  assert!(screen(&app).contains("volver a descargar"));
  assert_eq!(app.on_key(key(KeyCode::Char('m'))), vec![("dict.install_local".to_string(), json!({"id": "unidic-3.1.1"}))]);
}

#[test]
fn unloading_is_localized_and_offers_no_actions() {
  let mut app = App { connected: true, ..App::default() };
  open(&mut app);
  app.on_daemon(DaemonMsg::Event { name: "dict.changed".into(), data: list("unloading", Value::Null, Value::Null) });
  let s = screen(&app);
  assert!(s.contains("Eliminando…") && !s.contains("descargar") && !s.contains("borrar"), "{s}");
  for c in ['i', 'm', 'd', 'p', 'c'] {
    assert_eq!(app.on_key(key(KeyCode::Char(c))), vec![]);
  }
  for (lang, want) in [("en", "Removing…"), ("ja", "削除中…"), ("ru", "Удаление…")] {
    app.i18n = ketai_i18n::Catalog::new(lang, None);
    // Los caracteres anchos ocupan dos celdas: se comparan sin espacios.
    assert!(screen(&app).replace(' ', "").contains(want), "{lang}\n{}", screen(&app));
  }
}
