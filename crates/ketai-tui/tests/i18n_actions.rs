//! Textos de acciones, avisos y pantalla de servicio en otros idiomas.

use ketai_tui::{
  app::{App, Screen},
  config::Config,
  keys::{Action, description, short_description},
  service::{Observed, State},
  ui,
};
use ratatui::{Terminal, backend::TestBackend};

fn text(app: &App, w: u16, h: u16) -> String {
  let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
  term.draw(|f| ui::draw(f, app)).unwrap();
  let buf = term.backend().buffer();
  (0..buf.area.height).map(|y| (0..buf.area.width).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>() + "\n").collect()
}

fn in_lang(lang: &str) -> App {
  let mut app = App { connected: true, ..App::default() };
  app.i18n = ketai_i18n::Catalog::new(lang, None);
  app
}

#[test]
fn the_shortcuts_popup_is_in_english() {
  let mut app = in_lang("en");
  app.keys_open = true;
  let t = text(&app, 160, 120);
  for want in ["Keyboard shortcuts", "In every view", "In Lyrics", "In Now Playing (queue)", "Ctrl+C always quits"] {
    assert!(t.contains(want), "missing {want:?}\n{t}");
  }
  let row = t.lines().find(|l| l.contains(" volume_up ")).unwrap();
  assert!(row.contains("Volume up"), "{row}");
  // En el grupo no se repite el prefijo.
  let row = t.lines().find(|l| l.contains(" lyrics_layer ")).unwrap();
  assert!(row.contains("change the main layer") && !row.contains("Lyrics:"), "{row}");
  assert!(!t.contains("Atajos"), "{t}");
}

#[test]
fn descriptions_carry_the_view_prefix_outside_the_group() {
  let en = ketai_i18n::Catalog::new("en", None);
  assert_eq!(description(Action::LyricsLayer, &en), "Lyrics: change the main layer");
  assert_eq!(short_description(Action::LyricsLayer, &en), "change the main layer");
  assert_eq!(description(Action::QueueRemove, &en), "Queue: remove the chosen song");
  assert_eq!(description(Action::Mute, &en), "Mute");
  // El espanol queda igual que antes.
  let es = ketai_i18n::Catalog::new("es", None);
  assert_eq!(description(Action::LyricsTranslation, &es), "Letras: mostrar u ocultar la traducción");
  assert_eq!(short_description(Action::QueueRemove, &es), "quitar la canción elegida");
}

#[test]
fn the_repeated_keys_popup_is_in_english() {
  let mut app = in_lang("en");
  app.config = Config::parse("[keys]\nmute = \"n\"").unwrap();
  let t = text(&app, 120, 40);
  assert!(t.contains("Repeated keys in config.toml"), "{t}");
  assert!(t.contains("in 2 actions"), "{t}");
  assert!(t.contains("Mute"), "{t}");
}

#[test]
fn the_service_screen_is_in_english() {
  let mut app = in_lang("en");
  app.connected = false;
  app.screen = Screen::Service { state: State::Stopped { enabled: false }, observed: Observed::default(), message: None, busy: false };
  let t = text(&app, 120, 34);
  for want in ["The ketaid service is not running", "Start service", "Always start with the session", "ketaid binary not found"] {
    assert!(t.contains(want), "missing {want:?}\n{t}");
  }
  app.screen = Screen::Service { state: State::Unresponsive { pid: 42 }, observed: Observed::default(), message: None, busy: false };
  let t = text(&app, 120, 34);
  assert!(t.contains("ketaid is not responding") && t.contains("Process 42"), "{t}");
}

#[test]
fn notices_are_in_english() {
  let mut app = in_lang("en");
  app.queue = serde_json::json!({"current": 0, "tracks": [{"uri": "a"}, {"uri": "b"}]});
  app.tab = ketai_tui::app::Tab::NowPlaying;
  app.queue_cursor = 0;
  app.do_action(Action::QueueRemove);
  assert!(app.notice.as_deref().is_some_and(|n| n.contains("It is the one playing")), "{:?}", app.notice);
}

#[test]
fn the_shortcuts_popup_is_in_russian() {
  let mut app = in_lang("ru");
  app.keys_open = true;
  let t = text(&app, 160, 120);
  assert!(t.contains("Сочетания клавиш"), "{t}");
  let row = t.lines().find(|l| l.contains(" volume_up ")).unwrap();
  assert!(row.contains("Громче"), "{row}");
}
