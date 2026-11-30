//! Archivo de configuracion (config.toml): colores y acento de la caratula.

use ketai_tui::{
  app::App,
  client::DaemonMsg,
  config::{Color as Cfg, Config},
  theme::{Theme, rgb},
  ui,
};
use ratatui::{Terminal, backend::TestBackend};
use serde_json::json;

/// Texto en espanol de los errores y avisos (son mensajes por traducir).
trait Es {
  type Out;
  fn es(&self) -> Self::Out;
}
impl Es for ketai_i18n::Message {
  type Out = String;
  fn es(&self) -> String {
    ketai_i18n::Catalog::new("es", None).render(self)
  }
}
impl Es for Vec<ketai_i18n::Message> {
  type Out = Vec<String>;
  fn es(&self) -> Vec<String> {
    self.iter().map(Es::es).collect()
  }
}

#[test]
fn an_empty_file_gives_the_defaults() {
  let c = Config::parse("").unwrap();
  assert_eq!(c.theme.accent, Cfg::Cover);
  assert_eq!(c.theme.background, Cfg::Cover);
  assert!(c.warnings.es().is_empty());
}

#[test]
fn colors_override_the_defaults() {
  let c = Config::parse("[theme]\naccent = \"#ff8800\"\nbackground = \"#101010\"\nforeground = \"#EEEEEE\"\n").unwrap();
  assert_eq!(c.theme.accent, Cfg::Fixed(rgb(0xff8800)));
  assert_eq!(c.theme.background, Cfg::Fixed(rgb(0x101010)));
  let t = c.theme(None);
  assert_eq!((t.accent, t.bg, t.fg), (rgb(0xff8800), rgb(0x101010), rgb(0xeeeeee)));
  // Lo que no se menciona queda como antes.
  assert_eq!(t.faint, Theme::default().faint);
}

#[test]
fn errors_name_the_key_or_the_line() {
  let e = Config::parse("[theme]\naccent = \"#zzz\"\n").unwrap_err().es();
  assert!(e.contains("theme.accent") && e.contains("#zzz"), "{e}");
  let e = Config::parse("[theme]\nforeground = \"cover\"\n").unwrap_err().es();
  assert!(e.contains("theme.foreground"), "only background and accent can follow the cover: {e}");
  let e = Config::parse("[theme\naccent = 1\n").unwrap_err().es();
  assert!(e.contains("line 1") || e.contains("línea 1"), "{e}");
  let e = Config::parse("theme = 3\n").unwrap_err().es();
  assert!(e.contains("theme"), "{e}");
}

#[test]
fn unknown_keys_are_warned_about_but_do_not_stop_the_rest() {
  let c = Config::parse("[theme]\naccent = \"#ff0000\"\naccnet = \"#00ff00\"\n[future]\nx = 1\n").unwrap();
  assert_eq!(c.theme.accent, Cfg::Fixed(rgb(0xff0000)));
  assert_eq!(c.warnings.es().len(), 2, "{:?}", c.warnings.es());
  // [playlists] es del daemon: la TUI no la avisa como desconocida.
  assert!(Config::parse("[playlists]\ndir = \"~/x\"\n").unwrap().warnings.es().is_empty());
  // [sync] es de `ketai sync`: tampoco se avisa.
  assert!(Config::parse("[sync]\nplaylist_priority = \"phone\"\n").unwrap().warnings.es().is_empty());
  assert!(c.warnings.es().iter().any(|w| w.contains("theme.accnet")));
}

#[test]
fn cover_colors_follow_the_track_that_plays() {
  let mut app = App { connected: true, ..App::default() };
  app.on_daemon(DaemonMsg::Event { name: "player.state".into(), data: json!({"status": "playing", "track": {"id": "t", "uri": "file:///a.ogg"}}) });
  // Caratula roja.
  app.covers.want("file:///a.ogg");
  app.covers.sent(1, "file:///a.ogg");
  app.covers.on_reply(1, Ok(json!({"path": "/x.png"})));
  app.covers.decoded("file:///a.ogg", Some(image::RgbImage::from_pixel(8, 8, image::Rgb([200, 30, 30]))));
  app.refresh_theme();
  let ratatui::style::Color::Rgb(r, g, b) = app.theme.accent else { panic!() };
  assert!(r > g && r > b, "accent comes from the red cover: {:?}", app.theme.accent);
  let ratatui::style::Color::Rgb(br, _, _) = app.theme.bg else { panic!() };
  assert!(br < 100, "background is a dark tint");
  // Con colores fijos, la caratula no cambia nada.
  app.config = Config::parse("[theme]\naccent = \"#00ff00\"\nbackground = \"#000000\"\n").unwrap();
  app.refresh_theme();
  assert_eq!((app.theme.accent, app.theme.bg), (rgb(0x00ff00), rgb(0x000000)));
}

#[test]
fn a_config_error_is_shown_on_screen() {
  let app = App { connected: true, config_error: Some(Config::parse("[theme]\naccent = \"#zzz\"\n").unwrap_err()), ..App::default() };
  let mut term = Terminal::new(TestBackend::new(120, 30)).unwrap();
  term.draw(|f| ui::draw(f, &app)).unwrap();
  let buf = term.backend().buffer();
  let t: String = (0..buf.area.height).map(|y| (0..buf.area.width).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>() + "\n").collect();
  assert!(t.contains("color inválido"), "{t}");
}

/// Paleta de una caratula roja, armada por el mismo camino que la TUI.
fn red_palette() -> ketai_tui::config::CoverPalette {
  let mut app = App::default();
  app.covers.want("u");
  app.covers.sent(1, "u");
  app.covers.on_reply(1, Ok(json!({"path": "/x.png"})));
  app.covers.decoded("u", Some(image::RgbImage::from_pixel(8, 8, image::Rgb([200, 30, 30]))));
  app.covers.palette("u").unwrap()
}

#[test]
fn cover_color_true_paints_the_whole_ui_and_ignores_manual_colors() {
  let p = red_palette();
  let c = Config::parse("[theme]\ncover_color = true\nbackground = \"#000000\"\naccent = \"#00ff00\"\nfaint = \"#123456\"\nrow = \"#654321\"\n").unwrap();
  let t = c.theme(Some(p));
  assert_eq!((t.bg, t.accent, t.raised, t.row), (p.background, p.accent, p.raised, p.row));
  assert_eq!((t.dim, t.faint, t.on_accent, t.spectrum_top), (p.dim, p.faint, p.on_accent, p.spectrum_top));
  // Todos tiran al rojo de la caratula.
  for color in [t.faint, t.dim, t.row, t.spectrum_top] {
    let ratatui::style::Color::Rgb(r, g, b) = color else { panic!() };
    assert!(r >= g && r >= b, "{color:?} follows the red cover");
  }
  // Sin caratula todavia: los colores por defecto, no los manuales.
  assert_eq!(c.theme(None).bg, Theme::default().bg);
}

#[test]
fn cover_color_false_uses_only_manual_colors() {
  let p = red_palette();
  let c = Config::parse("[theme]\ncover_color = false\naccent = \"#00ff00\"\nbackground = \"cover\"\n").unwrap();
  let t = c.theme(Some(p));
  assert_eq!(t.accent, rgb(0x00ff00));
  assert_eq!(t.bg, Theme::default().bg, "\"cover\" means the default when cover_color is false");
  assert_eq!(t.faint, Theme::default().faint);
  assert!(Config::parse("[theme]\ncover_color = \"yes\"\n").unwrap_err().es().contains("theme.cover_color"));
}

#[test]
fn lyrics_mode_size_and_font() {
  use ketai_tui::config::{LyricsConfig, LyricsMode};
  assert_eq!(Config::parse("").unwrap().lyrics, LyricsConfig { mode: LyricsMode::Classic, size: 3, font: None, lines_before: 2, lines_after: 3, romanized: false });
  let c = Config::parse("[lyrics]\nmode = \"karaoke\"\nsize = 5\nfont = \"/fonts/a.ttf\"\n").unwrap();
  assert_eq!(c.lyrics, LyricsConfig { mode: LyricsMode::Karaoke, size: 5, font: Some("/fonts/a.ttf".into()), lines_before: 2, lines_after: 3, romanized: false });
  assert!(c.warnings.es().is_empty(), "{:?}", c.warnings.es());
  assert_eq!(Config::parse("[lyrics]\nmode = \"big\"").unwrap_err().es(), "lyrics.mode: tiene que ser \"classic\" o \"karaoke\"");
  for bad in ["1", "9", "\"3\""] {
    assert_eq!(Config::parse(&format!("[lyrics]\nsize = {bad}")).unwrap_err().es(), "lyrics.size: tiene que ser un número de 2 a 8 (filas)");
  }
  assert_eq!(Config::parse("[lyrics]\nzoom = 2").unwrap().warnings.es(), ["lyrics.zoom: clave desconocida, se ignora"]);
}

#[test]
fn lines_before_and_after_are_kept_between_one_and_the_default() {
  let l = |text: &str| {
    let c = Config::parse(text).unwrap().lyrics;
    (c.lines_before, c.lines_after)
  };
  assert_eq!(l("[lyrics]\nlines_before = 1\nlines_after = 2"), (1, 2));
  // Menos de 1 o negativo: 1.
  assert_eq!(l("[lyrics]\nlines_before = 0\nlines_after = -4"), (1, 1));
  // Mas del maximo: el valor por defecto, dos arriba y tres abajo.
  assert_eq!(l("[lyrics]\nlines_before = 7\nlines_after = 10"), (2, 3));
  assert_eq!(Config::parse("[lyrics]\nlines_after = \"3\"").unwrap_err().es(), "lyrics.lines_after: tiene que ser un número (líneas)");
}

#[test]
fn the_lyrics_mode_is_written_without_touching_the_rest() {
  use ketai_tui::config::{LyricsMode, with_lyrics_mode};
  let k = LyricsMode::Karaoke;
  // Cambia solo la linea de [lyrics]; comentarios y otras secciones quedan.
  let text = "# mine\n[theme]\nmode = \"x\"\n\n[lyrics]\n# the mode\n  mode = \"classic\"\nsize = 4\n";
  assert_eq!(with_lyrics_mode(text, k), "# mine\n[theme]\nmode = \"x\"\n\n[lyrics]\n# the mode\n  mode = \"karaoke\"\nsize = 4\n");
  // Un `mode` comentado no cuenta: se agrega debajo de la seccion.
  assert_eq!(with_lyrics_mode("[lyrics]\n# mode = \"classic\"\n", k), "[lyrics]\nmode = \"karaoke\"\n# mode = \"classic\"\n");
  // Sin seccion: se agrega al final.
  assert_eq!(with_lyrics_mode("[keys]\nquit = \"q\"", k), "[keys]\nquit = \"q\"\n\n[lyrics]\nmode = \"karaoke\"\n");
  assert_eq!(with_lyrics_mode("", LyricsMode::Classic), "[lyrics]\nmode = \"classic\"\n");
  // Lo escrito se vuelve a leer con el modo nuevo.
  assert_eq!(Config::parse(&with_lyrics_mode(text, k)).unwrap().lyrics.mode, k);
}

#[test]
fn saving_the_mode_creates_or_updates_the_file() {
  use ketai_tui::config::{LyricsMode, save_lyrics_mode};
  let dir = std::env::temp_dir().join(format!("ketai-save-mode-{}", std::process::id()));
  let path = dir.join("ketai").join("config.toml");
  save_lyrics_mode(&path, LyricsMode::Karaoke).unwrap();
  assert_eq!(std::fs::read_to_string(&path).unwrap(), "[lyrics]\nmode = \"karaoke\"\n");
  std::fs::write(&path, "[lyrics]\nmode = \"karaoke\"\nsize = 5\n").unwrap();
  save_lyrics_mode(&path, LyricsMode::Classic).unwrap();
  assert_eq!(std::fs::read_to_string(&path).unwrap(), "[lyrics]\nmode = \"classic\"\nsize = 5\n");
  assert!(!path.with_file_name(".config.toml.ketai-tmp").exists(), "no temp file left");
  std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn redraw_on_focus_is_off_unless_asked() {
  assert!(!Config::parse("").unwrap().terminal.redraw_on_focus);
  assert!(Config::parse("[terminal]\nredraw_on_focus = true\n").unwrap().terminal.redraw_on_focus);
  let err = Config::parse("[terminal]\nredraw_on_focus = \"yes\"\n").unwrap_err().es();
  assert!(err.contains("terminal.redraw_on_focus"), "{err}");
  let c = Config::parse("[terminal]\nother = 1\n").unwrap();
  assert!(c.warnings.es().iter().any(|w| w.contains("terminal.other")), "{:?}", c.warnings.es());
}

/// App sonando con una caratula de `img`.
fn with_cover(img: image::RgbImage) -> App {
  let mut app = App { connected: true, ..App::default() };
  app.on_daemon(DaemonMsg::Event { name: "player.state".into(), data: json!({"status": "playing", "track": {"id": "t", "uri": "file:///a.ogg"}}) });
  app.covers.want("file:///a.ogg");
  app.covers.sent(1, "file:///a.ogg");
  app.covers.on_reply(1, Ok(json!({"path": "/x.png"})));
  app.covers.decoded("file:///a.ogg", Some(img));
  app.refresh_theme();
  app
}

fn rgb_of(c: ratatui::style::Color) -> [f32; 3] {
  let ratatui::style::Color::Rgb(r, g, b) = c else { panic!("{c:?}") };
  [r as f32, g as f32, b as f32]
}

/// Contraste WCAG entre dos colores.
fn contrast(a: ratatui::style::Color, b: ratatui::style::Color) -> f32 {
  let lum = |c| {
    let ch = |v: f32| {
      let v = v / 255.0;
      if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    let [r, g, b] = rgb_of(c);
    0.2126 * ch(r) + 0.7152 * ch(g) + 0.0722 * ch(b)
  };
  let (x, y) = (lum(a), lum(b));
  (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

#[test]
fn the_accent_is_the_predominant_color_not_the_average() {
  // 60% rojo vivo y 40% verde vivo: el promedio seria un oliva.
  let img = image::RgbImage::from_fn(10, 10, |x, _| if x < 6 { image::Rgb([220, 20, 30]) } else { image::Rgb([20, 200, 40]) });
  let t = with_cover(img).theme;
  let [r, g, b] = rgb_of(t.accent);
  assert!(r > g * 1.6 && r > b * 1.6, "accent is red, the predominant color: {:?}", t.accent);
}

#[test]
fn every_text_color_takes_the_cover_tone() {
  let t = with_cover(image::RgbImage::from_pixel(8, 8, image::Rgb([60, 90, 220]))).theme;
  for (name, c) in [("fg", t.fg), ("dim", t.dim), ("faint", t.faint), ("accent", t.accent)] {
    let [r, _, b] = rgb_of(c);
    assert!(b > r + 4.0, "{name} is tinted blue: {c:?}");
  }
  assert_ne!(t.fg, rgb(0xffffff), "the main text is not plain white");
}

#[test]
fn dark_covers_never_give_dark_text_on_a_dark_background() {
  for px in [[4, 4, 20], [0, 0, 0], [30, 5, 5], [250, 250, 250], [255, 240, 0]] {
    let t = with_cover(image::RgbImage::from_pixel(8, 8, image::Rgb(px))).theme;
    for (name, c, min) in [("fg", t.fg, 7.0), ("dim", t.dim, 4.5), ("accent", t.accent, 4.5), ("faint", t.faint, 3.0), ("spectrum_top", t.spectrum_top, 3.0)] {
      let k = contrast(c, t.bg);
      assert!(k >= min, "cover {px:?}: {name} {c:?} on {:?} has contrast {k:.2} < {min}", t.bg);
    }
    assert!(contrast(t.on_accent, t.accent) >= 4.5, "cover {px:?}: text on the accent");
  }
  // Mismo tono: una caratula azul casi negra da un acento azul, no gris.
  let t = with_cover(image::RgbImage::from_pixel(8, 8, image::Rgb([4, 4, 40]))).theme;
  let [r, g, b] = rgb_of(t.accent);
  assert!(b > r + 20.0 && b > g + 20.0, "same family, lighter: {:?}", t.accent);
}

/// Celda de `buf` con el texto `needle` (la primera).
fn cell_of(app: &App, needle: &str) -> ratatui::buffer::Cell {
  let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(160, 45)).unwrap();
  term.draw(|f| ketai_tui::ui::draw(f, app)).unwrap();
  let buf = term.backend().buffer().clone();
  for y in 0..buf.area.height {
    for x in 0..buf.area.width {
      if buf[(x, y)].symbol() == needle {
        return buf[(x, y)].clone();
      }
    }
  }
  panic!("{needle:?} not on screen");
}

#[test]
fn ui_text_cover_color_tints_text_and_controls_or_keeps_them_white() {
  assert!(Config::default().theme.ui_text_cover_color, "on by default");
  let blue = || image::RgbImage::from_pixel(8, 8, image::Rgb([60, 90, 220]));

  // true: textos del tono de la caratula y controles con el acento.
  let mut app = with_cover(blue());
  app.player["track"]["duration_ms"] = json!(200000);
  app.player["position_ms"] = json!(100000);
  let t = app.theme;
  let [r, _, b] = rgb_of(t.fg);
  assert!(b > r + 12.0, "main text clearly tinted: {:?}", t.fg);
  assert_eq!(t.control, t.accent, "controls take the accent");
  assert_eq!(cell_of(&app, "●").fg, t.control, "progress knob");
  assert_eq!(cell_of(&app, "R").fg, t.control, "active tab");

  // false: blanco y grises, como antes, en textos y controles.
  let mut app = with_cover(blue());
  app.config = Config::parse("[theme]\nui_text_cover_color = false\n").unwrap();
  app.refresh_theme();
  let t = app.theme;
  assert_eq!(t.fg, rgb(0xffffff));
  for c in [t.dim, t.faint] {
    let [r, g, b] = rgb_of(c);
    assert!(r == g && g == b, "neutral grey: {c:?}");
  }
  assert_eq!(t.control, t.fg, "white controls");
  assert_ne!(t.accent, t.fg, "the accent still follows the cover");

  let e = Config::parse("[theme]\nui_text_cover_color = \"si\"\n").unwrap_err().es();
  assert!(e.contains("theme.ui_text_cover_color"), "{e}");
}

#[test]
fn ui_language_accepts_known_languages_and_auto() {
  assert_eq!(Config::parse("").unwrap().ui.language, None);
  assert_eq!(Config::parse("[ui]\nlanguage = \"ja\"\n").unwrap().ui.language.as_deref(), Some("ja"));
  assert_eq!(Config::parse("[ui]\nlanguage = \"auto\"\n").unwrap().ui.language.as_deref(), Some("auto"));
  let e = Config::parse("[ui]\nlanguage = \"fr\"\n").unwrap_err().es();
  assert!(e.contains("ui.language") && e.contains("\"fr\""), "{e}");
  let c = Config::parse("[ui]\ncolor = 1\n").unwrap();
  assert!(c.warnings.es().iter().any(|w| w.contains("ui.color")), "{:?}", c.warnings.es());
}

#[test]
fn the_language_comes_from_the_config_then_from_the_system() {
  let mut app = App { config: Config::parse("[ui]\nlanguage = \"ru\"\n").unwrap(), ..App::default() };
  app.apply_language(Some("ja_JP.UTF-8"));
  assert_eq!(app.i18n.lang(), "ru");
  app.config = Config::parse("").unwrap();
  app.apply_language(Some("ja_JP.UTF-8"));
  assert_eq!(app.i18n.lang(), "ja");
  app.apply_language(Some("C"));
  assert_eq!(app.i18n.lang(), "en");
}

#[test]
fn errors_are_shown_in_the_interface_language() {
  let e = Config::parse("[theme]\naccent = \"#zzz\"\n").unwrap_err();
  let en = ketai_i18n::Catalog::new("en", None).render(&e);
  assert_eq!(en, "theme.accent: invalid color \"#zzz\" (use \"#rrggbb\" or \"cover\")");
  let w = Config::parse("[lyrics]\nzoom = 2").unwrap().warnings;
  assert_eq!(ketai_i18n::Catalog::new("en", None).render(&w[0]), "lyrics.zoom: unknown key, ignored");
  // En pantalla, el aviso sale en el idioma elegido.
  let mut app = App { config_error: Some(e), ..App::default() };
  app.i18n = ketai_i18n::Catalog::new("en", None);
  let mut term = Terminal::new(TestBackend::new(100, 30)).unwrap();
  term.draw(|f| ui::draw(f, &app)).unwrap();
  let buf = term.backend().buffer();
  let last: String = (0..100).map(|x| buf[(x, 29)].symbol().to_string()).collect();
  assert!(last.contains("config.toml: theme.accent: invalid color"), "{last}");
}

#[test]
fn lyrics_dir_belongs_to_the_daemon_and_is_not_a_warning() {
  let c = Config::parse("[lyrics]\ndir = \"~/ketai/lyrics\"\n").unwrap();
  assert!(c.warnings.es().is_empty(), "{:?}", c.warnings.es());
}
