//! La romanizacion se muestra como subtitulo de la letra original.

use ketai_tui::{
  app::{App, Tab},
  client::DaemonMsg,
  ui,
};
use ratatui::{
  Terminal,
  backend::TestBackend,
  crossterm::event::{KeyCode, KeyEvent, KeyModifiers},
};
use serde_json::{Value, json};

fn key(c: char) -> KeyEvent {
  KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE)
}

const LAYERS: &str = r#"{"layers": [
  {"id": "original", "kind": "original", "language": "ru", "timing": "line", "format": "lrc", "origin": "generated"},
  {"id": "en", "kind": "translation", "language": "en", "timing": "line", "format": "lrc", "origin": "sidecar"},
  {"id": "ru-Latn", "kind": "romanized", "language": "ru-Latn", "timing": "word", "format": "ttml", "origin": "generated"}
]}"#;

/// Respuesta a `cmd` (como si el daemon contestara).
fn reply(app: &mut App, cmd: &(String, Value), result: Value) -> Vec<(String, Value)> {
  app.sent(900, &cmd.0);
  app.on_daemon(DaemonMsg::Reply { id: 900, result: Ok(result) })
}

fn get(cmds: &[(String, Value)]) -> (String, Value) {
  cmds.iter().find(|(m, _)| m == "lyrics.get").cloned().expect("lyrics.get")
}

fn app_with_layers() -> (App, Vec<(String, Value)>) {
  let mut app = App { connected: true, tab: Tab::Lyrics, ..App::default() };
  let cmds = app.on_daemon(DaemonMsg::Event {
    name: "player.state".into(),
    data: json!({"status": "paused", "position_ms": 1500, "volume": 1.0, "repeat": "off", "shuffle": false,
                 "track": {"id": "t_1", "title": "winter 4ever", "artist": "Baby Jane", "duration_ms": 175000}}),
  });
  let layers = cmds.iter().find(|(m, _)| m == "lyrics.layers").cloned().unwrap();
  let after = reply(&mut app, &layers, serde_json::from_str(LAYERS).unwrap());
  (app, after)
}

#[test]
fn the_original_layer_shows_only_the_original_by_default() {
  let (app, cmds) = app_with_layers();
  assert_eq!(get(&cmds).1["primary"], "original");
  assert_eq!(get(&cmds).1["secondary"], json!(["en"]));
  assert!(!app.romanized_subtitle);
}

#[test]
fn the_subtitle_is_drawn_under_the_line() {
  let (mut app, cmds) = app_with_layers();
  // Capa romanizada: el original con la romanizacion de subtitulo.
  app.on_key(key('o'));
  reply(&mut app, &get(&cmds), json!({
    "primary": "original", "secondary": ["ru-Latn"], "timing": "line", "offset_ms": 0, "user_offset_ms": 0, "agents": [],
    "lines": [{"start_ms": 1000, "end_ms": 3000, "text": "моя вечная зима", "words": null, "agent": null, "background": false,
               "secondary": {"ru-Latn": "moya vechnaya zima"}}]
  }));
  let mut term = Terminal::new(TestBackend::new(120, 34)).unwrap();
  term.draw(|f| ui::draw(f, &app)).unwrap();
  let buf = term.backend().buffer();
  let rows: Vec<String> = (0..buf.area.height).map(|y| (0..buf.area.width).map(|x| buf[(x, y)].symbol().to_string()).collect()).collect();
  let line = rows.iter().position(|r| r.contains("моя вечная зима")).expect("original line");
  assert!(rows[line + 1].contains("moya vechnaya zima"), "subtitle right below:\n{}", rows.join("\n"));
}

#[test]
fn the_layer_key_toggles_original_and_romanized_with_its_subtitle() {
  let (mut app, _) = app_with_layers();
  // Capa romanizada: el original sigue arriba y la romanizacion va debajo
  // (encima de la traduccion).
  let s = app.on_key(key('o'));
  assert_eq!((get(&s).1["primary"].clone(), get(&s).1["secondary"].clone()), (json!("original"), json!(["ru-Latn", "en"])));
  let mut term = Terminal::new(TestBackend::new(120, 34)).unwrap();
  term.draw(|f| ui::draw(f, &app)).unwrap();
  let top: String = (0..6).flat_map(|y| (0..120).map(move |x| (x, y))).map(|p| term.backend().buffer()[p].symbol().to_string()).collect();
  assert!(top.contains("Romanización: sí"), "the header says it is shown: {top}");
  // Capa original: solo el original.
  let s = app.on_key(key('o'));
  assert_eq!((get(&s).1["primary"].clone(), get(&s).1["secondary"].clone()), (json!("original"), json!(["en"])));
}

#[test]
fn the_translation_key_leaves_the_subtitle_alone() {
  let (mut app, _) = app_with_layers();
  app.on_key(key('o'));
  let s = app.on_key(key('t'));
  assert_eq!(get(&s).1["secondary"], json!(["ru-Latn"]));
  let s = app.on_key(key('t'));
  assert_eq!(get(&s).1["secondary"], json!(["ru-Latn", "en"]));
}

#[test]
fn a_romanization_that_arrives_later_becomes_the_subtitle() {
  let mut app = App { connected: true, tab: Tab::Lyrics, ..App::default() };
  let cmds = app.on_daemon(DaemonMsg::Event {
    name: "player.state".into(),
    data: json!({"status": "paused", "position_ms": 0, "volume": 1.0, "repeat": "off", "shuffle": false,
                 "track": {"id": "t_1", "title": "x", "artist": "y", "duration_ms": 1000}}),
  });
  let layers = cmds.iter().find(|(m, _)| m == "lyrics.layers").cloned().unwrap();
  reply(&mut app, &layers, json!({"layers": [{"id": "original", "kind": "original", "language": "ru", "timing": "line", "format": "lrc", "origin": "sidecar"}]}));
  let cmds = app.on_daemon(DaemonMsg::Event { name: "lyrics.changed".into(), data: json!({"track_id": "t_1"}) });
  let layers = cmds.iter().find(|(m, _)| m == "lyrics.layers").cloned().unwrap();
  // Con la capa romanizada elegida, la romanizacion que llega despues se
  // pone como subtitulo sola.
  app.romanized_subtitle = true;
  let after = reply(&mut app, &layers, serde_json::from_str(LAYERS).unwrap());
  assert_eq!(get(&after).1["secondary"][0], "ru-Latn");
}

fn rows_with(lines: Value, pos: u64) -> Vec<String> {
  rows_in(lines, pos, false)
}

/// Pantalla con `lines`; `karaoke` activa el modo karaoke (la linea actual
/// va como imagen y no aparece como texto).
fn rows_in(lines: Value, pos: u64, karaoke: bool) -> Vec<String> {
  let (mut app, cmds) = app_with_layers();
  // Capa romanizada: el original con la romanizacion de subtitulo.
  app.on_key(key('o'));
  if karaoke {
    app.images = true;
    app.cell_px = Some((10, 20));
    app.karaoke_fonts = true;
    app.lyrics_mode = ketai_tui::config::LyricsMode::Karaoke;
  }
  reply(&mut app, &get(&cmds), json!({
    "primary": "original", "secondary": ["ru-Latn"], "timing": "line", "offset_ms": 0, "user_offset_ms": 0, "agents": [],
    "lines": lines
  }));
  app.on_daemon(DaemonMsg::Event { name: "player.position".into(), data: json!({"position_ms": pos}) });
  let mut term = Terminal::new(TestBackend::new(120, 40)).unwrap();
  term.draw(|f| ui::draw(f, &app)).unwrap();
  let buf = term.backend().buffer();
  (0..buf.area.height).map(|y| (0..buf.area.width).map(|x| buf[(x, y)].symbol().to_string()).collect()).collect()
}

fn line(start: u64, text: &str, rom: &str) -> Value {
  json!({"start_ms": start, "end_ms": start + 2000, "text": text, "words": null, "agent": null, "background": false, "secondary": {"ru-Latn": rom}})
}

#[test]
fn only_the_current_line_has_its_romanization() {
  let rows = rows_with(json!([line(1000, "я любила тебя", "ya lyubila tebya"), line(3000, "моя вечная зима", "moya vechnaya zima"), line(5000, "и тебя назвала", "i tebya nazvala")]), 3500);
  let all = rows.join("\n");
  assert!(all.contains("moya vechnaya zima"), "{all}");
  assert!(!all.contains("ya lyubila tebya") && !all.contains("i tebya nazvala"), "{all}");
}

#[test]
fn a_line_already_in_latin_is_not_repeated() {
  let rows = rows_with(json!([line(1000, "Winter forever", "Winter forever")]), 1500);
  assert_eq!(rows.iter().filter(|r| r.contains("Winter forever")).count(), 1, "{}", rows.join("\n"));
}

#[test]
fn the_subtitle_fills_in_as_it_is_sung_in_karaoke() {
  let (mut app, cmds) = app_with_layers();
  // Capa romanizada: el original con la romanizacion de subtitulo.
  app.on_key(key('o'));
  app.images = true;
  app.cell_px = Some((10, 20));
  app.karaoke_fonts = true;
  app.lyrics_mode = ketai_tui::config::LyricsMode::Karaoke;
  reply(&mut app, &get(&cmds), json!({
    "primary": "original", "secondary": ["ru-Latn"], "timing": "line", "offset_ms": 0, "user_offset_ms": 0, "agents": [],
    "lines": [{"start_ms": 1000, "end_ms": 4000, "text": "моя вечная зима", "words": null, "agent": null, "background": false,
               "secondary": {"ru-Latn": "moya vechnaya zima"},
               "secondary_words": {"ru-Latn": [
                 {"start_ms": 1000, "end_ms": 2000, "text": "moya "},
                 {"start_ms": 2000, "end_ms": 3000, "text": "vechnaya "},
                 {"start_ms": 3000, "end_ms": 4000, "text": "zima"}]}}]
  }));
  // A mitad de "vechnaya": "moya" y la primera mitad cantadas, "zima" no.
  app.on_daemon(DaemonMsg::Event { name: "player.position".into(), data: json!({"position_ms": 2500}) });
  let mut term = Terminal::new(TestBackend::new(120, 40)).unwrap();
  term.draw(|f| ui::draw(f, &app)).unwrap();
  let buf = term.backend().buffer();
  let y = (0..buf.area.height).find(|y| (0..buf.area.width).map(|x| buf[(x, *y)].symbol()).collect::<String>().contains("moya vechnaya")).unwrap();
  let row: String = (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect();
  let x0 = row.find("moya").unwrap() as u16;
  let fg = |dx: u16| buf[(x0 + dx, y)].fg;
  let (m, v_sung, v_left, z) = (fg(0), fg(5), fg(12), fg(14));
  assert_eq!(m, v_sung, "sung part of the current word looks like sung words");
  assert_ne!(v_sung, v_left, "the current word fills in");
  assert_eq!(v_left, z, "the rest of the word looks like upcoming words");
  assert_ne!(m, z);
  // Los mismos colores que el relleno de la linea principal.
  assert_eq!((m, z), (app.theme.karaoke_sung(), app.theme.karaoke_unsung()));
  let _ = ui::take_karaoke();
}

#[test]
fn in_classic_mode_the_subtitle_is_in_parentheses_and_still() {
  let rows = rows_with(json!([{"start_ms": 1000, "end_ms": 4000, "text": "моя вечная зима", "words": null, "agent": null, "background": false,
    "secondary": {"ru-Latn": "moya vechnaya zima"},
    "secondary_words": {"ru-Latn": [{"start_ms": 1000, "end_ms": 2000, "text": "moya "}, {"start_ms": 2000, "end_ms": 3000, "text": "vechnaya "}, {"start_ms": 3000, "end_ms": 4000, "text": "zima"}]}}]), 2500);
  assert!(rows.iter().any(|r| r.contains("(moya vechnaya zima)")), "{}", rows.join("\n"));
}

#[test]
fn the_subtitle_leaves_room_before_the_next_line() {
  let rows = rows_in(json!([line(1000, "моя вечная зима", "moya vechnaya zima"), line(3000, "и тебя назвала", "i tebya nazvala")]), 1500, true);
  let _ = ui::take_karaoke();
  let sub = rows.iter().position(|r| r.contains("moya vechnaya zima")).unwrap();
  let next = rows.iter().position(|r| r.contains("и тебя назвала")).unwrap();
  assert!(next >= sub + 3, "at least two empty rows between the subtitle and the next line:\n{}", rows.join("\n"));
}

#[test]
fn the_romanization_setting_is_read_saved_and_reloaded_from_config() {
  use ketai_tui::config::Config;
  assert!(!Config::parse("").unwrap().lyrics.romanized);
  assert!(Config::parse("[lyrics]\nromanized = true\n").unwrap().lyrics.romanized);
  assert!(Config::parse("[lyrics]\nromanized = 1\n").is_err());

  let dir = std::env::temp_dir().join(format!("ketai-rom-cfg-{}", std::process::id()));
  std::fs::create_dir_all(&dir).unwrap();
  let path = dir.join("config.toml");
  std::fs::write(&path, "# keep\n[lyrics]\nmode = \"classic\"\n").unwrap();
  let (mut app, _) = app_with_layers();
  app.config_path = Some(path.clone());
  // La tecla la prende y lo guarda en el archivo.
  let cmds = app.on_key(key('o'));
  assert!(app.romanized_subtitle);
  assert_eq!(get(&cmds).1["secondary"][0], "ru-Latn");
  let text = std::fs::read_to_string(&path).unwrap();
  assert_eq!(text, "# keep\n[lyrics]\nromanized = true\nmode = \"classic\"\n");
  // Hot reload: el archivo dice que no, la vista la apaga y pide el paquete.
  app.config = Config::parse("[lyrics]\nromanized = false\n").unwrap();
  let cmds = app.apply_lyrics_config();
  assert!(!app.romanized_subtitle);
  assert!(!get(&cmds).1["secondary"].as_array().unwrap().iter().any(|s| s == "ru-Latn"));
  // Guardar otra cosa del archivo no pisa lo elegido con la tecla.
  app.on_key(key('o'));
  app.config = Config::parse("[lyrics]\nromanized = true\nsize = 4\n").unwrap();
  app.apply_lyrics_config();
  assert!(app.romanized_subtitle);
  std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_header_says_whether_the_romanization_is_shown() {
  let (mut app, _) = app_with_layers();
  let header = |app: &App| {
    let mut term = Terminal::new(TestBackend::new(120, 34)).unwrap();
    term.draw(|f| ui::draw(f, app)).unwrap();
    let b = term.backend().buffer();
    (0..6).map(|y| (0..120).map(|x| b[(x, y)].symbol().to_string()).collect::<String>()).collect::<Vec<_>>().join("\n")
  };
  let h = header(&app);
  assert!(h.contains("Romanización: no") && !h.contains("Capa"), "{h}");
  app.on_key(key('o'));
  let h = header(&app);
  assert!(h.contains("Romanización: sí") && !h.contains("ru-Latn"), "{h}");
}
