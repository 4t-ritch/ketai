//! Agregar letras pegandolas en un modal (accion `add_lyrics`): se abre en
//! Letras y Reproduciendo, recibe el texto pegado en la terminal y lo manda
//! con `lyrics.import`.

use ketai_tui::{
  app::{App, Tab},
  client::DaemonMsg,
  config::Config,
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

fn key(c: KeyCode) -> KeyEvent {
  KeyEvent::new(c, KeyModifiers::NONE)
}

fn playing(tab: Tab) -> App {
  let mut app = App { connected: true, tab, ..App::default() };
  app.player = json!({"status": "playing", "track": {"id": "t_1", "uri": "file:///m/a.ogg", "title": "A"}});
  app
}

#[test]
fn the_key_opens_the_modal_in_lyrics_and_now_playing_only() {
  for tab in [Tab::Lyrics, Tab::NowPlaying] {
    let mut app = playing(tab);
    assert!(app.on_key(key(KeyCode::Char('i'))).is_empty());
    assert!(app.lyrics_paste.is_some(), "{tab:?}");
  }
  for tab in [Tab::Library, Tab::Search] {
    let mut app = playing(tab);
    app.on_key(key(KeyCode::Char('i')));
    assert!(app.lyrics_paste.is_none(), "{tab:?}");
  }
  // Sin pista sonando no hay a que agregarle letra.
  let mut app = App { connected: true, tab: Tab::Lyrics, ..App::default() };
  app.on_key(key(KeyCode::Char('i')));
  assert!(app.lyrics_paste.is_none());
}

#[test]
fn pasted_text_is_previewed_and_sent_with_enter() {
  let mut app = playing(Tab::Lyrics);
  app.on_key(key(KeyCode::Char('i')));
  let s = screen(&app);
  assert!(s.contains("Agregar letra") && s.contains("Pega la letra"), "{s}");
  // Enter sin texto no manda nada.
  assert!(app.on_key(key(KeyCode::Enter)).is_empty());
  assert!(app.lyrics_paste.is_some());
  app.on_paste("[00:01.00]hola\r\n[00:02.00]mundo\r\n".into());
  let s = screen(&app);
  assert!(s.contains("[00:01.00]hola") && s.contains("líneas 1–2 de 2"), "{s}");
  let cmds = app.on_key(key(KeyCode::Enter));
  assert_eq!(cmds, vec![("lyrics.import".to_string(), json!({"track_id": "t_1", "text": "[00:01.00]hola\n[00:02.00]mundo\n"}))]);
  assert!(app.lyrics_paste.is_none());
}

#[test]
fn backspace_clears_esc_cancels_and_a_paste_outside_the_modal_is_ignored() {
  let mut app = playing(Tab::NowPlaying);
  assert!(app.on_paste("ignored".into()).is_empty());
  app.on_key(key(KeyCode::Char('i')));
  app.on_paste("uno".into());
  app.on_key(key(KeyCode::Backspace));
  assert_eq!(app.lyrics_paste.as_deref(), Some(""));
  // Las teclas no llegan a la vista mientras el modal esta abierto.
  assert!(app.on_key(key(KeyCode::Char('x'))).is_empty());
  app.on_key(key(KeyCode::Esc));
  assert!(app.lyrics_paste.is_none());
}

#[test]
fn the_reply_shows_whether_the_lyrics_were_saved() {
  let mut app = playing(Tab::Lyrics);
  app.sent_with(7, "lyrics.import", &json!({"track_id": "t_1", "text": "a"}));
  app.on_daemon(DaemonMsg::Reply { id: 7, result: Ok(json!({})) });
  assert!(screen(&app).contains("Letra guardada"));
  app.sent_with(8, "lyrics.import", &json!({"track_id": "t_1", "text": "a"}));
  app.on_daemon(DaemonMsg::Reply { id: 8, result: Err(json!({"code": -32602, "message": "text has no lyrics lines"})) });
  assert!(screen(&app).contains("No se pudo guardar la letra: text has no lyrics lines"));
}

#[test]
fn the_key_is_configurable_and_clashes_with_both_views() {
  let mut app = playing(Tab::Lyrics);
  app.config = Config::parse("[keys]\nadd_lyrics = \"ctrl+l\"\n").unwrap();
  app.on_key(key(KeyCode::Char('i')));
  assert!(app.lyrics_paste.is_none());
  app.on_key(KeyEvent::new(KeyCode::Char('l'), KeyModifiers::CONTROL));
  assert!(app.lyrics_paste.is_some());
  // Vale en las dos vistas: choca con las teclas de cada una y con las globales.
  for other in ["queue_add_to_playlist", "lyrics_layer", "next"] {
    let c = Config::parse(&format!("[keys]\nadd_lyrics = \"z\"\n{other} = \"z\"\n")).unwrap();
    assert!(!c.keys.duplicates().is_empty(), "{other}");
  }
  let c = Config::parse("[keys]\nadd_lyrics = \"i\"\n").unwrap();
  assert!(c.keys.duplicates().is_empty());
}

#[test]
fn long_pasted_lyrics_can_be_scrolled_to_the_end() {
  let mut app = playing(Tab::Lyrics);
  app.on_key(key(KeyCode::Char('i')));
  let text: String = (1..=46).map(|n| format!("linea numero {n}\n")).collect();
  app.on_paste(text);
  let s = screen(&app);
  assert!(s.contains("linea numero 1 ") || s.contains("linea numero 1\u{2502}") || s.contains("linea numero 1"), "{s}");
  assert!(!s.contains("linea numero 46"), "{s}");
  assert!(s.contains("líneas 1–") && s.contains("de 46"), "{s}");
  // Fin lleva a la ultima linea; las teclas no cierran el modal.
  app.on_key(key(KeyCode::End));
  let s = screen(&app);
  assert!(s.contains("linea numero 46") && s.contains("–46 de 46"), "{s}");
  assert!(app.lyrics_paste.is_some());
  // Inicio vuelve arriba; flechas y j/k mueven de a una.
  app.on_key(key(KeyCode::Home));
  app.on_key(key(KeyCode::Down));
  app.on_key(key(KeyCode::Char('j')));
  let s = screen(&app);
  assert!(s.contains("líneas 3–") && !s.contains("linea numero 2\n"), "{s}");
  app.on_key(key(KeyCode::Char('k')));
  assert!(screen(&app).contains("líneas 2–"));
  // Pegar de nuevo vuelve arriba.
  app.on_key(key(KeyCode::End));
  app.on_paste("a\nb".into());
  assert!(screen(&app).contains("líneas 1–2 de 2"));
}

#[test]
fn going_up_from_the_end_moves_the_view_right_away() {
  let mut app = playing(Tab::Lyrics);
  app.on_key(key(KeyCode::Char('i')));
  app.on_paste((1..=46).map(|n| format!("linea numero {n}\n")).collect());
  screen(&app);
  app.on_key(key(KeyCode::End));
  let end = screen(&app);
  app.on_key(key(KeyCode::Up));
  let up = screen(&app);
  assert!(end.contains("–46 de 46") && up.contains("–45 de 46"), "{up}");
}

/// Filas (desde arriba) donde aparece `ch` (la barra es lo unico que lo usa
/// dentro del modal).
fn bar_rows(s: &str, ch: char) -> Vec<usize> {
  s.lines().enumerate().filter(|(_, l)| l.chars().filter(|c| *c == ch).count() == 1 && l.contains("linea numero")).map(|(i, _)| i).collect()
}

#[test]
fn a_scrollbar_shows_where_the_view_is_when_the_text_does_not_fit() {
  let mut app = playing(Tab::Lyrics);
  app.on_key(key(KeyCode::Char('i')));
  app.on_paste("a\nb".into());
  let s = screen(&app);
  assert!(!s.contains('┃') && !s.contains('▲') && !s.contains('▼'), "no bar when everything fits: {s}");
  app.on_paste((1..=46).map(|n| format!("linea numero {n}\n")).collect());
  let top = screen(&app);
  assert!(!top.contains('▲') && !top.contains('▼'), "{top}");
  let thumb_top = bar_rows(&top, '┃');
  assert!(!thumb_top.is_empty(), "{top}");
  app.on_key(key(KeyCode::End));
  let bottom = screen(&app);
  let thumb_bottom = bar_rows(&bottom, '┃');
  assert!(thumb_bottom[0] > thumb_top[0], "the thumb moves down: {thumb_top:?} -> {thumb_bottom:?}");
  // El riel ocupa el resto del alto: en esas filas hay un `│` mas que el
  // borde del modal.
  let borders = |l: &str| l.chars().filter(|c| *c == '│').count();
  let base = bottom.lines().find(|l| l.contains("Agregar letra")).map(borders).unwrap();
  assert!(bottom.lines().any(|l| l.contains("linea numero") && borders(l) == base + 1), "{bottom}");
}

#[test]
fn the_modal_counts_as_a_popup_so_images_do_not_cover_it() {
  // Con un popup abierto no se dibujan imagenes (caratulas, linea del
  // karaoke): quedarian encima del modal.
  let mut app = playing(Tab::Lyrics);
  assert!(!app.popup_open());
  app.on_key(key(KeyCode::Char('i')));
  assert!(app.popup_open());
}

#[test]
fn the_modal_warns_when_the_song_already_has_lyrics() {
  let warning = "\u{f071}  Esta canción ya tiene letra.";
  let mut app = playing(Tab::Lyrics);
  app.on_key(key(KeyCode::Char('i')));
  assert!(!screen(&app).contains(warning));
  app.on_key(key(KeyCode::Esc));
  app.lyrics_track = Some("t_1".into());
  app.lyrics_loaded = true;
  app.lyrics = json!({"lines": [{"text": "hola", "start_ms": 1000}]});
  app.on_key(key(KeyCode::Char('i')));
  let s = screen(&app);
  assert!(s.contains(warning) && s.contains("reemplaza a la actual") && s.contains("traducciones"), "{s}");
}

#[test]
fn the_modal_has_a_medium_size_on_a_tall_screen() {
  let mut app = playing(Tab::Lyrics);
  app.on_key(key(KeyCode::Char('i')));
  let mut term = Terminal::new(TestBackend::new(200, 60)).unwrap();
  term.draw(|f| ui::draw(f, &app)).unwrap();
  let buf = term.backend().buffer();
  let rows: Vec<String> = (0..60).map(|y| (0..200).map(|x| buf[(x, y)].symbol().to_string()).collect()).collect();
  let top = rows.iter().position(|r| r.contains("Agregar letra")).unwrap();
  let bottom = rows.iter().position(|r| r.contains("esc cancelar")).unwrap();
  let height = bottom - top + 3;
  assert!((20..=30).contains(&height), "modal height {height}");
  let title: Vec<char> = rows[top].chars().collect();
  let left = title.iter().position(|c| *c == '│').unwrap();
  let right = title.iter().rposition(|c| *c == '│').unwrap();
  assert!((60..=90).contains(&(right - left)), "modal width {}: {}", right - left, rows[top]);
}
