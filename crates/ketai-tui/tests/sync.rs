//! Sincronizar con el telefono: elegir carpetas y playlists, mostrar el QR
//! y ver el avance (la ventana es del daemon).

use ketai_tui::{app::App, client::DaemonMsg, ui};
use ratatui::{
  Terminal,
  backend::TestBackend,
  crossterm::event::{KeyCode, KeyEvent, KeyModifiers},
};
use serde_json::{Value, json};

fn key(c: KeyCode) -> KeyEvent {
  KeyEvent::new(c, KeyModifiers::NONE)
}

fn reply(app: &mut App, method: &str, result: Result<Value, Value>) -> Vec<(String, Value)> {
  let id = 500 + app.pending.len() as u64;
  app.sent(id, method);
  app.on_daemon(DaemonMsg::Reply { id, result })
}

const TOKEN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn open_status() -> Value {
  json!({
    "open": true, "id": 1, "uri": format!("ketai-sync://192.168.1.29:47800?token={TOKEN}"),
    "host": "192.168.1.29", "port": 47800, "port_fallback": false, "token": TOKEN,
    "expires_in_s": 600, "peer": null, "served": {"files": 0, "bytes": 0}
  })
}

fn opened() -> App {
  let mut app = App { connected: true, ..App::default() };
  let cmds = app.on_key(key(KeyCode::Char('Y')));
  assert_eq!(
    cmds,
    vec![
      ("sync.options".to_string(), json!({})),
      ("sync.selection".to_string(), json!({})),
      ("sync.pairing".to_string(), json!({})),
    ]
  );
  assert!(app.sync_open);
  reply(
    &mut app,
    "sync.options",
    Ok(json!({
      "folders": [{"path": "/home/u/music/kpop", "tracks": 12}, {"path": "/home/u/music/gym", "tracks": 30}],
      "playlists": [{"name": "Favoritos", "tracks": 40}, {"name": "mix", "tracks": 5}]
    })),
  );
  reply(&mut app, "sync.selection", Ok(json!({"folders": ["/home/u/music/gym"], "playlists": ["Favoritos"]})));
  reply(&mut app, "sync.pairing", Ok(json!({"open": false})));
  app
}

fn text(app: &App, w: u16, h: u16) -> String {
  let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
  term.draw(|f| ui::draw(f, app)).unwrap();
  let buf = term.backend().buffer();
  (0..buf.area.height).map(|y| (0..buf.area.width).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>() + "\n").collect()
}

#[test]
fn lists_folders_and_playlists_with_what_is_chosen() {
  let t = text(&opened(), 160, 44);
  for want in ["Sincronizar con el teléfono", "Esta PC  →  Teléfono", "Carpetas en /home/u/music", "[ ] kpop", "[x] gym", "[x] Favoritos", "[ ] mix", "12 canciones", "espacio", "marcar"] {
    assert!(t.contains(want), "missing {want:?}\n{t}");
  }
}

#[test]
fn space_marks_and_enter_saves_the_selection() {
  let mut app = opened();
  // El cursor empieza en la primera carpeta (kpop): se marca.
  assert!(app.on_key(key(KeyCode::Char(' '))).is_empty());
  // Baja hasta mix (kpop, gym, Favoritos, mix) y la marca.
  for _ in 0..3 {
    app.on_key(key(KeyCode::Down));
  }
  app.on_key(key(KeyCode::Char(' ')));
  let cmds = app.on_key(key(KeyCode::Enter));
  assert_eq!(
    cmds,
    vec![("sync.select".to_string(), json!({"folders": ["/home/u/music/kpop", "/home/u/music/gym"], "playlists": ["Favoritos", "mix"]}))]
  );
  reply(&mut app, "sync.select", Ok(json!({})));
  assert!(text(&app, 160, 44).contains("Selección guardada"));
}

#[test]
fn p_saves_pending_changes_and_shows_the_qr_with_the_address() {
  let mut app = opened();
  app.on_key(key(KeyCode::Char(' ')));
  let cmds = app.on_key(key(KeyCode::Char('p')));
  assert_eq!(cmds[0].0, "sync.select");
  assert_eq!(cmds[1], ("sync.pair".to_string(), json!({})));
  // Sin cambios: solo abre la ventana.
  reply(&mut app, "sync.select", Ok(json!({})));
  reply(&mut app, "sync.pair", Ok(open_status()));
  let t = text(&app, 160, 44);
  assert!(t.contains("192.168.1.29:47800"), "{t}");
  assert!(t.contains("▀") || t.contains("▄"), "the QR should be drawn\n{t}");
  assert_eq!(app.on_key(key(KeyCode::Char('p'))), vec![("sync.pair".to_string(), json!({}))]);
}

#[test]
fn progress_comes_from_the_daemon_for_every_client() {
  let mut app = opened();
  let mut status = open_status();
  status["peer"] = json!("192.168.1.7");
  status["served"] = json!({"files": 3, "bytes": 18_900_000});
  app.on_daemon(DaemonMsg::Event { name: "sync.changed".into(), data: status });
  let t = text(&app, 160, 44);
  assert!(t.contains("192.168.1.7"), "{t}");
  assert!(t.contains("3 canciones bajadas (18.0 MB)"), "{t}");
  // Se cerro (vencio, o la cerro otro cliente): vuelve al estado sin QR.
  app.on_daemon(DaemonMsg::Event { name: "sync.changed".into(), data: json!({"open": false, "id": 1}) });
  assert!(!text(&app, 160, 44).contains("192.168.1.29:47800"));
}

#[test]
fn u_closes_the_window_but_esc_only_closes_the_popup() {
  let mut app = opened();
  reply(&mut app, "sync.pair", Ok(open_status()));
  assert_eq!(app.on_key(key(KeyCode::Char('u'))), vec![("sync.unpair".to_string(), json!({}))]);
  assert!(app.on_key(key(KeyCode::Esc)).is_empty());
  assert!(!app.sync_open);
}

#[test]
fn a_small_terminal_shows_the_address_instead_of_the_qr() {
  let mut app = opened();
  reply(&mut app, "sync.pair", Ok(open_status()));
  let t = text(&app, 80, 24);
  assert!(t.contains("ketai-sync://192.168.1.29:47800"), "{t}");
}

#[test]
fn errors_from_the_daemon_are_shown() {
  let mut app = opened();
  reply(&mut app, "sync.pair", Err(json!({"code": -32602, "message": "nothing selected: choose folders or playlists to sync first"})));
  assert!(text(&app, 160, 44).contains("nothing selected"));
}

#[test]
fn the_palette_opens_it_too() {
  let mut app = App { connected: true, ..App::default() };
  app.on_key(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::CONTROL));
  // Es la ultima accion de la lista (las demas no cambian de lugar).
  for _ in 0..9 {
    app.on_key(key(KeyCode::Down));
  }
  let cmds = app.on_key(key(KeyCode::Enter));
  assert!(app.sync_open);
  assert_eq!(cmds[0], ("sync.options".to_string(), json!({})));
}

fn many(n: usize) -> App {
  let mut app = App { connected: true, ..App::default() };
  app.on_key(key(KeyCode::Char('Y')));
  let folders: Vec<Value> = (0..n).map(|i| json!({"path": format!("/m/folder_{i:03}"), "tracks": 1})).collect();
  reply(&mut app, "sync.options", Ok(json!({"folders": folders, "playlists": [{"name": "zz_last_playlist", "tracks": 2}]})));
  reply(&mut app, "sync.selection", Ok(json!({"folders": [], "playlists": []})));
  app
}

#[test]
fn a_long_list_scrolls_with_the_cursor() {
  let mut app = many(60);
  let t = text(&app, 160, 44);
  assert!(t.contains("folder_000") && !t.contains("folder_059"), "{t}");
  assert!(t.contains("1–"), "position indicator\n{t}");
  // Bajando de a uno hasta el final se ve lo ultimo, no lo primero.
  for _ in 0..60 {
    app.on_key(key(KeyCode::Down));
  }
  let t = text(&app, 160, 44);
  assert!(t.contains("zz_last_playlist") && !t.contains("folder_000"), "{t}");
  assert!(t.contains("61 de 61"), "{t}");
  // Subir un poco no mueve la vista (solo si el cursor sale de lo visible).
  app.on_key(key(KeyCode::Up));
  assert!(text(&app, 160, 44).contains("zz_last_playlist"));
}

#[test]
fn page_and_home_end_jump_through_the_list() {
  let mut app = many(60);
  text(&app, 160, 44);
  app.on_key(key(KeyCode::End));
  assert_eq!(app.sync_cursor, 60);
  app.on_key(key(KeyCode::Home));
  assert_eq!(app.sync_cursor, 0);
  text(&app, 160, 44);
  app.on_key(key(KeyCode::PageDown));
  assert!(app.sync_cursor > 10, "a page is many rows, got {}", app.sync_cursor);
  let at = app.sync_cursor;
  app.on_key(key(KeyCode::PageUp));
  assert_eq!(app.sync_cursor, 0, "from {at}");
}

#[test]
fn clicking_a_row_marks_it() {
  let mut app = many(3);
  let mut term = Terminal::new(TestBackend::new(160, 44)).unwrap();
  term.draw(|f| ui::draw(f, &app)).unwrap();
  let buf = term.backend().buffer().clone();
  app.hits = ui::take_hits();
  let (x, y) = (0..buf.area.height)
    .flat_map(|y| (0..buf.area.width).map(move |x| (x, y)))
    .find(|&(x, y)| buf[(x, y)].symbol() == "1" && (1..4).all(|d| x >= d) && buf[(x - 1, y)].symbol() == "0" && buf[(x - 2, y)].symbol() == "0")
    .unwrap();
  let click = ratatui::crossterm::event::MouseEvent {
    kind: ratatui::crossterm::event::MouseEventKind::Down(ratatui::crossterm::event::MouseButton::Left),
    column: x,
    row: y,
    modifiers: KeyModifiers::NONE,
  };
  app.on_mouse(click, std::time::Instant::now());
  assert_eq!(app.sync_cursor, 1);
  assert!(app.sync_items[1].checked, "folder_001 is marked");
}

#[test]
fn the_qr_uses_the_theme_only_with_enough_contrast() {
  use ratatui::style::Color;
  let theme = ketai_tui::theme::Theme::default();
  let (dark, light) = ui::qr_colors(&theme);
  let lum = |c: Color| {
    let Color::Rgb(r, g, b) = c else { panic!("rgb") };
    let ch = |v: u8| {
      let v = v as f32 / 255.0;
      if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * ch(r) + 0.7152 * ch(g) + 0.0722 * ch(b)
  };
  let (a, b) = (lum(dark), lum(light));
  assert!((a.max(b) + 0.05) / (a.min(b) + 0.05) >= 7.0, "{dark:?} on {light:?}");
  assert!(a < b, "dark modules must be darker than the light ones");
  // Siempre con el color del tema: un acento oscuro sobre un fondo claro se
  // ajusta (sin perder el tono) hasta llegar al contraste.
  for (bg, accent) in [((200, 200, 200), (90, 40, 140)), ((40, 10, 60), (255, 120, 200)), ((10, 10, 10), (30, 30, 30))] {
    let t = ketai_tui::theme::Theme { bg: Color::Rgb(bg.0, bg.1, bg.2), accent: Color::Rgb(accent.0, accent.1, accent.2), ..theme.clone() };
    let (dark, light) = ui::qr_colors(&t);
    let (a, b) = (lum(dark), lum(light));
    assert!(a < b && (b + 0.05) / (a + 0.05) >= 7.0, "{bg:?}/{accent:?} -> {dark:?} on {light:?}");
  }
  // Con un acento vivo el claro conserva su color (no es blanco).
  let vivid = ketai_tui::theme::Theme { bg: Color::Rgb(40, 10, 60), accent: Color::Rgb(255, 120, 200), ..theme };
  assert_ne!(ui::qr_colors(&vivid).1, Color::Rgb(255, 255, 255));
}
