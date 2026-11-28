//! Pantallas traducidas: las vistas salen del catalogo del idioma elegido.

use ketai_tui::{
  app::{App, Tab},
  client::DaemonMsg,
  ui,
};
use ratatui::{Terminal, backend::TestBackend, buffer::Buffer};
use serde_json::{Value, json};

fn render(app: &App) -> String {
  let mut term = Terminal::new(TestBackend::new(160, 44)).unwrap();
  term.draw(|f| ui::draw(f, app)).unwrap();
  text(term.backend().buffer())
}

/// Texto de la pantalla sin espacios (los caracteres anchos dejan celdas vacias).
fn text(buf: &Buffer) -> String {
  (0..buf.area.height)
    .map(|y| (0..buf.area.width).map(|x| buf[(x, y)].symbol().replace(' ', "")).collect::<String>() + "\n")
    .collect()
}

fn has(screen: &str, needle: &str) -> bool {
  screen.contains(&needle.replace(' ', ""))
}

fn app(lang: &str) -> App {
  let mut app = App { connected: true, ..App::default() };
  app.i18n = ketai_i18n::Catalog::new(lang, None);
  app
}

fn state(track_id: &str) -> DaemonMsg {
  DaemonMsg::Event {
    name: "player.state".into(),
    data: json!({"status": "paused", "position_ms": 0, "volume": 1.0, "repeat": "off", "shuffle": false,
                 "track": {"id": track_id, "title": "Song", "artist": "Artist", "duration_ms": 201000}}),
  }
}

#[test]
fn empty_search_tab_in_english() {
  let mut app = app("en");
  app.tab = Tab::Search;
  let t = render(&app);
  assert!(has(&t, "Type to search your library"), "{t}");
}

#[test]
fn nothing_playing_in_english() {
  let mut app = app("en");
  app.tab = Tab::NowPlaying;
  let t = render(&app);
  assert!(has(&t, "Nothing playing"), "{t}");
  assert!(has(&t, "Pick something in Library (3) or Search (4)"), "{t}");
}

#[test]
fn track_without_lyrics_in_english() {
  let mut app = app("en");
  let cmds = app.on_daemon(state("t_9"));
  for (i, (m, _)) in cmds.iter().enumerate() {
    app.sent(200 + i as u64, m);
    let result = if m == "lyrics.layers" { json!({"layers": []}) } else { Value::Null };
    app.on_daemon(DaemonMsg::Reply { id: 200 + i as u64, result: Ok(result) });
  }
  app.tab = Tab::Lyrics;
  let t = render(&app);
  assert!(has(&t, "This song has no lyrics"), "{t}");
}

#[test]
fn nothing_playing_in_japanese() {
  let mut app = app("ja");
  app.tab = Tab::Library;
  let t = render(&app);
  assert!(has(&t, "再生中の曲はありません"), "{t}");
}

#[test]
fn tabs_and_search_filters_follow_the_language() {
  let mut en = app("en");
  en.tab = Tab::Search;
  let s = render(&en);
  for w in ["Now Playing", "Lyrics", "Library", "Local files"] {
    assert!(has(&s, w), "{w}\n{s}");
  }
  let mut ru = app("ru");
  ru.tab = Tab::Search;
  assert!(has(&render(&ru), "Библиотека"));
}
