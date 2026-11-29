//! Carpeta de letras generadas: el aviso de la carpeta y el popup con la ruta.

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
use serde_json::json;

fn screen(app: &App) -> String {
  let mut term = Terminal::new(TestBackend::new(120, 34)).unwrap();
  term.draw(|f| ui::draw(f, app)).unwrap();
  let buf = term.backend().buffer();
  (0..buf.area.height).map(|y| (0..buf.area.width).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>() + "\n").collect()
}

fn status_error() -> serde_json::Value {
  json!({"configured": "/mnt/nas/lyrics", "using": "/home/me/ketai/lyrics",
         "error": {"code": "not_writable", "configured": "/mnt/nas/lyrics", "using": "/home/me/ketai/lyrics"}})
}

#[test]
fn the_folder_event_shows_a_translated_warning() {
  let mut app = App { connected: true, ..App::default() };
  app.on_daemon(DaemonMsg::Event { name: "lyrics.dir".into(), data: status_error() });
  let s = screen(&app);
  assert!(s.contains("No se puede escribir en /mnt/nas/lyrics; se usa /home/me/ketai/lyrics"), "{s}");
  app.i18n = ketai_i18n::Catalog::new("en", None);
  assert!(screen(&app).contains("Cannot write to /mnt/nas/lyrics; using /home/me/ketai/lyrics"));
  // Cuando se corrige, el aviso desaparece.
  app.on_daemon(DaemonMsg::Event { name: "lyrics.dir".into(), data: json!({"configured": null, "using": "/home/me/ketai/lyrics", "error": null}) });
  assert!(!screen(&app).contains("Cannot write"));
}

#[test]
fn the_palette_opens_the_folder_popup_with_its_path() {
  let mut app = App { connected: true, ..App::default() };
  app.on_daemon(DaemonMsg::Event { name: "lyrics.dir".into(), data: status_error() });
  app.palette_open = true;
  app.palette_cursor = app.palette_items().iter().position(|i| *i == PaletteItem::Action(PaletteAction::LyricsDir)).unwrap();
  app.on_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
  assert!(app.lyrics_dir_open);
  let s = screen(&app);
  assert!(s.contains("Carpeta de letras") && s.contains("/home/me/ketai/lyrics") && s.contains("[lyrics] dir"), "{s}");
  app.on_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
  assert!(!app.lyrics_dir_open);
}
