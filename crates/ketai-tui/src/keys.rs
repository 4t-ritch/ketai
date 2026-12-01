//! Atajos configurables (`[keys]` de config.toml).
//!
//! Cada accion tiene teclas por defecto; en config.toml se reemplazan por
//! accion con un texto ("ctrl+p") o una lista (["n", "ctrl+right"]). Las
//! acciones de Letras (`lyrics_*`) valen solo en esa vista. Una tecla no
//! puede estar en dos globales, en una global y una de vista, ni dos veces
//! en la misma vista: asi todas las funciones quedan al alcance. Si puede
//! repetirse entre vistas distintas (cada una se usa en la suya). Las demas
//! teclas propias de cada vista (h / l en Biblioteca) son fijas. Ctrl+C
//! siempre sale.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
  Toggle,
  Next,
  Previous,
  SeekForward,
  SeekBack,
  VolumeUp,
  VolumeDown,
  Mute,
  Shuffle,
  Repeat,
  Devices,
  Folders,
  Sync,
  Favorite,
  AddToPlaylist,
  Actions,
  Quit,
  NextTab,
  PrevTab,
  TabNowPlaying,
  TabLyrics,
  TabLibrary,
  TabSearch,
  // Solo en Letras.
  LyricsLayer,
  LyricsTranslation,
  LyricsOffsetDown,
  LyricsOffsetUp,
  LyricsMode,
  LyricsEstimate,
  // En Letras y en Reproduciendo.
  AddLyrics,
  // Solo en Reproduciendo (cola).
  QueueMoveUp,
  QueueMoveDown,
  QueueRemove,
  QueueAddToPlaylist,
}

/// Donde vale una accion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
  Global,
  Lyrics,
  NowPlaying,
  /// Letras y Reproduciendo (las vistas de la cancion que suena).
  Player,
}

impl Scope {
  /// Dos acciones con la misma tecla chocan salvo que sean de vistas
  /// distintas (cada una vale solo en la suya).
  pub fn clashes_with(self, other: Scope) -> bool {
    self == Scope::Global || other == Scope::Global || self == other || self.covers(other) || other.covers(self)
  }

  /// La accion vale en la vista `view`.
  pub fn covers(self, view: Scope) -> bool {
    self == view || (self == Scope::Player && matches!(view, Scope::Lyrics | Scope::NowPlaying))
  }
}

impl Action {
  pub fn scope(self) -> Scope {
    match self {
      Action::QueueMoveUp | Action::QueueMoveDown | Action::QueueRemove | Action::QueueAddToPlaylist => Scope::NowPlaying,
      Action::AddLyrics => Scope::Player,
      a if a.is_lyrics() => Scope::Lyrics,
      _ => Scope::Global,
    }
  }

  /// Accion de la vista de Letras (no global).
  pub fn is_lyrics(self) -> bool {
    matches!(
      self,
      Action::LyricsLayer
        | Action::LyricsTranslation
        | Action::LyricsOffsetDown
        | Action::LyricsOffsetUp
        | Action::LyricsMode
        | Action::LyricsEstimate
    )
  }
}

/// Nombre en config.toml, accion, teclas por defecto y clave de su
/// descripcion en el catalogo (sin el prefijo de la vista: ver
/// [`description`] y [`short_description`]).
pub const ACTIONS: &[(&str, Action, &[&str], &str)] = &[
  ("toggle", Action::Toggle, &["space"], "action-toggle"),
  ("next", Action::Next, &["n"], "action-next"),
  ("previous", Action::Previous, &["p"], "action-previous"),
  ("seek_forward", Action::SeekForward, &["right"], "action-seek-forward"),
  ("seek_back", Action::SeekBack, &["left"], "action-seek-back"),
  ("volume_up", Action::VolumeUp, &["+", "="], "action-volume-up"),
  ("volume_down", Action::VolumeDown, &["-"], "action-volume-down"),
  ("mute", Action::Mute, &["m"], "action-mute"),
  ("shuffle", Action::Shuffle, &["s"], "action-shuffle"),
  ("repeat", Action::Repeat, &["r"], "action-repeat"),
  ("devices", Action::Devices, &["d"], "action-devices"),
  ("folders", Action::Folders, &["f"], "action-folders"),
  ("sync", Action::Sync, &["Y"], "action-sync"),
  ("favorite", Action::Favorite, &["*"], "action-favorite"),
  ("add_to_playlist", Action::AddToPlaylist, &["P"], "action-add-to-playlist"),
  ("actions", Action::Actions, &["ctrl+p"], "action-actions"),
  ("quit", Action::Quit, &["q"], "action-quit"),
  ("next_tab", Action::NextTab, &["tab"], "action-next-tab"),
  ("prev_tab", Action::PrevTab, &["shift+tab"], "action-prev-tab"),
  ("tab_now_playing", Action::TabNowPlaying, &["1"], "action-tab-now-playing"),
  ("tab_lyrics", Action::TabLyrics, &["2"], "action-tab-lyrics"),
  ("tab_library", Action::TabLibrary, &["3"], "action-tab-library"),
  ("tab_search", Action::TabSearch, &["4"], "action-tab-search"),
  ("lyrics_layer", Action::LyricsLayer, &["o"], "action-lyrics-layer"),
  ("lyrics_translation", Action::LyricsTranslation, &["t"], "action-lyrics-translation"),
  ("lyrics_offset_down", Action::LyricsOffsetDown, &["["], "action-lyrics-offset-down"),
  ("lyrics_offset_up", Action::LyricsOffsetUp, &["]"], "action-lyrics-offset-up"),
  ("lyrics_mode", Action::LyricsMode, &["k"], "action-lyrics-mode"),
  ("lyrics_estimate", Action::LyricsEstimate, &["w"], "action-lyrics-estimate"),
  ("add_lyrics", Action::AddLyrics, &["i"], "action-add-lyrics"),
  ("queue_move_up", Action::QueueMoveUp, &["K"], "action-queue-move-up"),
  ("queue_move_down", Action::QueueMoveDown, &["J"], "action-queue-move-down"),
  ("queue_remove", Action::QueueRemove, &["x"], "action-queue-remove"),
  ("queue_add_to_playlist", Action::QueueAddToPlaylist, &["a"], "action-queue-add-to-playlist"),
];

/// Una tecla con sus modificadores.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Key {
  pub code: KeyCode,
  pub ctrl: bool,
  pub alt: bool,
}

impl Key {
  /// "ctrl+p", "alt+x", "space", "left", "shift+tab", "f5", "P", "+".
  pub fn parse(spec: &str) -> Option<Key> {
    let mut key = Key { code: KeyCode::Null, ctrl: false, alt: false };
    let mut shift = false;
    let parts: Vec<&str> = spec.split('+').collect();
    // "+" solo, o "ctrl++": el ultimo tramo vacio es la tecla "+".
    let (mods, last) = match parts.as_slice() {
      [.., "", ""] => (&parts[..parts.len() - 2], "+"),
      [rest @ .., last] => (rest, *last),
      [] => return None,
    };
    for m in mods {
      match m.to_ascii_lowercase().as_str() {
        "ctrl" | "control" => key.ctrl = true,
        "alt" => key.alt = true,
        "shift" => shift = true,
        _ => return None,
      }
    }
    key.code = match last.to_ascii_lowercase().as_str() {
      "space" => KeyCode::Char(' '),
      "enter" => KeyCode::Enter,
      "esc" | "escape" => KeyCode::Esc,
      "tab" if shift => KeyCode::BackTab,
      "tab" => KeyCode::Tab,
      "backspace" => KeyCode::Backspace,
      "left" => KeyCode::Left,
      "right" => KeyCode::Right,
      "up" => KeyCode::Up,
      "down" => KeyCode::Down,
      "home" => KeyCode::Home,
      "end" => KeyCode::End,
      "pageup" => KeyCode::PageUp,
      "pagedown" => KeyCode::PageDown,
      f if f.len() > 1 && f.starts_with('f') && f[1..].parse::<u8>().is_ok_and(|n| (1..=12).contains(&n)) => {
        KeyCode::F(f[1..].parse().ok()?)
      }
      _ => {
        let mut chars = last.chars();
        let c = chars.next()?;
        if chars.next().is_some() {
          return None;
        }
        // Con Ctrl la terminal no distingue mayusculas.
        let c = if key.ctrl { c.to_ascii_lowercase() } else if shift { c.to_ascii_uppercase() } else { c };
        KeyCode::Char(c)
      }
    };
    // Shift solo se distingue en letras (sin Ctrl) y en Tab. En el resto la
    // terminal no lo manda o manda otro caracter ("shift+1" llega como "!"):
    // se rechaza en vez de aceptar un atajo que no responde a lo escrito.
    if shift {
      let ok = match key.code {
        KeyCode::BackTab => true,
        KeyCode::Char(c) => c.is_ascii_alphabetic() && !key.ctrl,
        _ => false,
      };
      if !ok {
        return None;
      }
    }
    Some(key)
  }

  pub fn matches(&self, ev: &KeyEvent) -> bool {
    let ctrl = ev.modifiers.contains(KeyModifiers::CONTROL);
    let alt = ev.modifiers.contains(KeyModifiers::ALT);
    let code = match ev.code {
      KeyCode::Char(c) if ctrl => KeyCode::Char(c.to_ascii_lowercase()),
      c => c,
    };
    code == self.code && ctrl == self.ctrl && alt == self.alt
  }

  /// Si la tecla escribe texto (sin Ctrl ni Alt): no vale mientras se
  /// escribe en Buscar.
  pub fn is_text(&self) -> bool {
    !self.ctrl && !self.alt && matches!(self.code, KeyCode::Char(_))
  }

  /// Texto para mostrar en el idioma de la interfaz ("Ctrl+P", "Espacio").
  pub fn label_in(&self, i18n: &ketai_i18n::Catalog) -> String {
    match self.code {
      KeyCode::Char(' ') => self.label().replace("Espacio", &i18n.get("keys-space")),
      _ => self.label(),
    }
  }

  /// Texto para mostrar ("Ctrl+P", "Espacio").
  pub fn label(&self) -> String {
    let mut s = String::new();
    if self.ctrl {
      s.push_str("Ctrl+");
    }
    if self.alt {
      s.push_str("Alt+");
    }
    s.push_str(&match self.code {
      KeyCode::Char(' ') => "Espacio".to_string(),
      KeyCode::Char(c) if self.ctrl || self.alt => c.to_ascii_uppercase().to_string(),
      KeyCode::Char(c) => c.to_string(),
      KeyCode::Enter => "Enter".into(),
      KeyCode::Esc => "Esc".into(),
      KeyCode::Tab => "Tab".into(),
      KeyCode::BackTab => "Shift+Tab".into(),
      KeyCode::Left => "←".into(),
      KeyCode::Right => "→".into(),
      KeyCode::Up => "↑".into(),
      KeyCode::Down => "↓".into(),
      KeyCode::F(n) => format!("F{n}"),
      other => format!("{other:?}"),
    });
    s
  }
}

/// Teclas de cada accion.
#[derive(Debug, Clone, PartialEq)]
pub struct Keymap {
  bindings: Vec<(Action, Vec<Key>)>,
}

impl Default for Keymap {
  fn default() -> Self {
    let bindings = ACTIONS
      .iter()
      .map(|(_, action, keys, _)| (*action, keys.iter().filter_map(|k| Key::parse(k)).collect()))
      .collect();
    Self { bindings }
  }
}

impl Keymap {
  /// Reemplaza las teclas de una accion.
  pub fn set(&mut self, action: Action, keys: Vec<Key>) {
    if let Some((_, k)) = self.bindings.iter_mut().find(|(a, _)| *a == action) {
      *k = keys;
    }
  }

  /// Accion de una tecla. `typing`: se esta escribiendo, solo valen las
  /// teclas con Ctrl o Alt.
  pub fn action(&self, ev: &KeyEvent, typing: bool) -> Option<Action> {
    self
      .bindings
      .iter()
      .filter(|(a, _)| a.scope() == Scope::Global)
      .find(|(_, keys)| keys.iter().any(|k| k.matches(ev) && !(typing && k.is_text())))
      .map(|(a, _)| *a)
  }

  /// Accion de Letras de una tecla (se consulta antes que las globales
  /// cuando esa vista esta abierta).
  pub fn lyrics_action(&self, ev: &KeyEvent) -> Option<Action> {
    self.view_action(ev, Scope::Lyrics)
  }

  /// Accion de una vista para una tecla (se consulta antes que las
  /// globales cuando esa vista esta abierta).
  pub fn view_action(&self, ev: &KeyEvent, view: Scope) -> Option<Action> {
    self.bindings.iter().filter(|(a, _)| a.scope().covers(view)).find(|(_, keys)| keys.iter().any(|k| k.matches(ev))).map(|(a, _)| *a)
  }

  pub fn keys(&self, action: Action) -> &[Key] {
    self.bindings.iter().find(|(a, _)| *a == action).map(|(_, k)| k.as_slice()).unwrap_or(&[])
  }

  /// Teclas que chocan (ver `Scope::clashes_with`), agrupadas por tecla con
  /// las acciones que chocan, en el orden de la tabla. Con alguna, la TUI se
  /// bloquea hasta corregirlas.
  pub fn duplicates(&self) -> Vec<(Key, Vec<Action>)> {
    let mut groups: Vec<(Key, Vec<Action>)> = Vec::new();
    for (action, keys) in &self.bindings {
      for k in keys {
        match groups.iter_mut().find(|(g, _)| g == k) {
          Some((_, actions)) if !actions.contains(action) => actions.push(*action),
          Some(_) => {}
          None => groups.push((*k, vec![*action])),
        }
      }
    }
    groups
      .into_iter()
      .filter_map(|(k, actions)| {
        let clashing: Vec<Action> = actions
          .iter()
          .copied()
          .filter(|a| actions.iter().any(|b| b != a && a.scope().clashes_with(b.scope())))
          .collect();
        (!clashing.is_empty()).then_some((k, clashing))
      })
      .collect()
  }

  /// Teclas repetidas entre acciones, para avisar.
  pub fn conflicts(&self) -> Vec<ketai_i18n::Message> {
    let mut out = Vec::new();
    for (i, (a, keys)) in self.bindings.iter().enumerate() {
      for (b, other) in &self.bindings[i + 1..] {
        if !a.scope().clashes_with(b.scope()) {
          continue;
        }
        for k in keys {
          if other.contains(k) {
            out.push(ketai_i18n::Message::new("config-key-conflict").arg("key", k.label()).arg("first", name(*a)).arg("second", name(*b)));
          }
        }
      }
    }
    out
  }
}

pub fn name(action: Action) -> &'static str {
  ACTIONS.iter().find(|(_, a, _, _)| *a == action).map(|(n, _, _, _)| *n).unwrap_or("?")
}

pub fn action_named(name: &str) -> Option<Action> {
  ACTIONS.iter().find(|(n, _, _, _)| *n == name).map(|(_, a, _, _)| *a)
}

/// Que hace una accion, sin el prefijo de su vista: para la lista agrupada
/// por vista, donde el titulo del grupo ya la nombra.
pub fn short_description(action: Action, i18n: &ketai_i18n::Catalog) -> String {
  ACTIONS.iter().find(|(_, a, _, _)| *a == action).map(|(_, _, _, id)| i18n.get(id)).unwrap_or_default()
}

/// Que hace una accion, con el prefijo de su vista cuando no es global
/// ("Letras: ...", "Cola: ...").
pub fn description(action: Action, i18n: &ketai_i18n::Catalog) -> String {
  let short = short_description(action, i18n);
  match action.scope() {
    Scope::Global => short,
    Scope::Lyrics => i18n.fmt("action-in-lyrics", &[("action", short.as_str().into())]),
    Scope::NowPlaying => i18n.fmt("action-in-queue", &[("action", short.as_str().into())]),
    Scope::Player => i18n.fmt("action-in-player", &[("action", short.as_str().into())]),
  }
}
