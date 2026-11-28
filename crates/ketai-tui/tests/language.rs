//! Cambiar el idioma desde la busqueda rapida y guardarlo en config.toml.

use ketai_tui::app::{App, PaletteAction, PaletteItem};
use ketai_tui::config::{Config, with_value};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

fn key(c: KeyCode) -> KeyEvent {
  KeyEvent::new(c, KeyModifiers::NONE)
}

fn open_language(app: &mut App) {
  app.palette_open = true;
  let i = app.palette_items().iter().position(|it| *it == PaletteItem::Action(PaletteAction::Language)).expect("action in palette");
  app.palette_cursor = i;
  app.on_key(key(KeyCode::Enter));
}

#[test]
fn choosing_a_language_applies_it_and_saves_it() {
  let dir = std::env::temp_dir().join(format!("ketai-lang-{}", std::process::id()));
  let path = dir.join("config.toml");
  std::fs::create_dir_all(&dir).unwrap();
  std::fs::write(&path, "# keep me\n[theme]\naccent = \"#ff8800\"\n").unwrap();
  let mut app = App { connected: true, config_path: Some(path.clone()), ..App::default() };
  open_language(&mut app);
  assert!(app.language_open && !app.palette_open);
  // Filas: auto, en, es, ja, ru. Sin idioma en el archivo empieza en auto.
  assert_eq!(app.language_cursor, 0);
  for _ in 0..3 {
    app.on_key(key(KeyCode::Down));
  }
  app.on_key(key(KeyCode::Enter));
  assert!(!app.language_open);
  assert_eq!(app.i18n.lang(), "ja");
  let text = std::fs::read_to_string(&path).unwrap();
  assert_eq!(text, "# keep me\n[theme]\naccent = \"#ff8800\"\n\n[ui]\nlanguage = \"ja\"\n");
  // Al recargar el archivo guardado, sigue en japones.
  app.config = Config::parse(&text).unwrap();
  app.apply_language(Some("es_AR.UTF-8"));
  assert_eq!(app.i18n.lang(), "ja");
  // Al volver a abrirlo, el cursor esta en el idioma elegido.
  open_language(&mut app);
  assert_eq!(app.language_cursor, 3);
  std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn esc_closes_without_changing() {
  let mut app = App { connected: true, ..App::default() };
  open_language(&mut app);
  app.on_key(key(KeyCode::Down));
  app.on_key(key(KeyCode::Esc));
  assert!(!app.language_open);
  assert_eq!(app.i18n.lang(), "es");
}

#[test]
fn with_value_replaces_only_that_line() {
  let text = "[ui]\n  language = \"en\" \n# c\n[lyrics]\nmode = \"classic\"\n";
  assert_eq!(with_value(text, "ui", "language", "\"ru\""), "[ui]\n  language = \"ru\"\n# c\n[lyrics]\nmode = \"classic\"\n");
  assert_eq!(with_value("", "ui", "language", "\"auto\""), "[ui]\nlanguage = \"auto\"\n");
}

#[test]
fn the_popup_shows_native_names() {
  use ratatui::{Terminal, backend::TestBackend};
  let mut app = App { connected: true, ..App::default() };
  open_language(&mut app);
  let mut term = Terminal::new(TestBackend::new(120, 40)).unwrap();
  term.draw(|f| ketai_tui::ui::draw(f, &app)).unwrap();
  let buf = term.backend().buffer();
  let s: String = (0..buf.area.height).flat_map(|y| (0..buf.area.width).map(move |x| (x, y))).map(|p| buf[p].symbol().replace(' ', "")).collect();
  for w in ["Idiomadelainterfaz", "Automático", "English", "Español", "日本語", "Русский"] {
    assert!(s.contains(w), "{w}");
  }
}
