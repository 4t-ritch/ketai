//! Dibujo. Cada vista es una funcion pura del estado de la app.

use ratatui::{
  Frame as RFrame,
  buffer::Buffer,
  layout::Rect,
  style::{Modifier, Style},
  text::{Line, Span},
};

use std::cell::RefCell;

use unicode_width::UnicodeWidthStr;

use crate::{
  kitty,
  app::{App, Hit, Screen, Tab, fmt_ms},
  service::State,
  theme::Theme,
};

pub fn draw(f: &mut RFrame, app: &App) {
  QUEUE_SHOWN.with(|q| q.set(false));
  SLOTS.with(|s| s.borrow_mut().clear());
  WANTED.with(|w| w.borrow_mut().clear());
  RESEND.with(|r| r.borrow_mut().clear());
  HITS.with(|h| h.borrow_mut().clear());
  let t = &app.theme;
  let area = f.area();
  f.buffer_mut().set_style(area, Style::new().bg(t.bg));
  if let Screen::Service { state, observed, message, busy } = &app.screen {
    let binary = observed.binary.as_ref().map(|b| b.display().to_string());
    service(f, app, *state, binary.as_deref(), message.as_deref(), *busy);
    return;
  }
  if is_mini(area) {
    mini(f, app, area);
    if app.keys_blocked() {
      dim(f, t);
      begin_overlay();
      duplicate_keys(f, app);
    }
    return;
  }
  header(f, app, Rect::new(area.x, area.y, area.width, 3));
  let body = Rect::new(area.x, area.y + 3, area.width, area.height.saturating_sub(3));
  match app.tab {
    Tab::NowPlaying => now_playing(f, app, body),
    Tab::Lyrics => lyrics(f, app, body),
    Tab::Library => library(f, app, body),
    Tab::Search => search(f, app, body),
  }
  if app.palette_open {
    dim(f, t);
    begin_overlay();
    palette(f, app);
  }
  if app.devices_open {
    dim(f, t);
    begin_overlay();
    devices(f, app);
  }
  if app.language_open {
    dim(f, t);
    begin_overlay();
    language(f, app);
  }
  if app.lyrics_dir_open {
    dim(f, t);
    begin_overlay();
    lyrics_dir_popup(f, app);
  }
  if app.lyrics_paste.is_some() {
    dim(f, t);
    begin_overlay();
    lyrics_paste_popup(f, app);
  }
  if app.dicts_open {
    dim(f, t);
    begin_overlay();
    dicts_popup(f, app);
  }
  if app.folders_open {
    dim(f, t);
    begin_overlay();
    folders(f, app);
  }
  if app.sync_open {
    dim(f, t);
    begin_overlay();
    sync_popup(f, app);
  }
  if app.add_open {
    dim(f, t);
    begin_overlay();
    add_popup(f, app);
  }
  if app.keys_open {
    dim(f, t);
    begin_overlay();
    keys_list(f, app);
  }
  if app.keys_blocked() {
    dim(f, t);
    begin_overlay();
    duplicate_keys(f, app);
  }
  config_notice(f, app);
  if let Some(n) = &app.notice {
    let area = f.area();
    if area.height > 0 {
      let y = area.y + area.height - 1;
      putn(f.buffer_mut(), area.x + 1, y, n, area.width.saturating_sub(2) as usize, t.accent());
    }
  }
}

/// Error o aviso de config.toml en la ultima fila. Un error deja el tema
/// anterior: se muestra hasta que el archivo se corrige.
fn config_notice(f: &mut RFrame, app: &App) {
  let t = &app.theme;
  let area = f.area();
  let (text, color) = match (&app.config_error, app.config.warnings.first(), lyrics_dir_error(app)) {
    (Some(e), _, _) => (format!("config.toml: {}", app.i18n.render(e)), t.error),
    (None, Some(w), _) => (format!("config.toml: {}", app.i18n.render(w)), t.faint),
    (None, None, Some(e)) => (e, t.error),
    _ => return,
  };
  if area.height == 0 {
    return;
  }
  let y = area.y + area.height - 1;
  f.buffer_mut().set_style(Rect::new(area.x, y, area.width, 1), Style::new().bg(t.bg));
  putn(f.buffer_mut(), area.x + 1, y, text, area.width.saturating_sub(2) as usize, Style::new().fg(color));
}

/// Popup "Agregar a una playlist" y, si ya estaba, la confirmacion.
fn add_popup(f: &mut RFrame, app: &App) {
  let t = &app.theme;
  let area = f.area();
  let targets = app.add_targets();
  let h = (targets.len() as u16 * 2 + 8).clamp(10, area.height.saturating_sub(4).max(10));
  let w = 56.min(area.width.saturating_sub(4));
  let pop = Rect::new(area.x + (area.width.saturating_sub(w)) / 2, area.y + (area.height.saturating_sub(h)) / 3, w, h);
  popup_frame(f, t, pop);
  modal(f.area(), pop);
  let buf = f.buffer_mut();
  let x = pop.x + 3;
  let iw = pop.width.saturating_sub(6) as usize;
  if let Some(name) = &app.add_confirm {
    put(buf, x, pop.y + 1, app.t("add-again-title"), t.title());
    putn(buf, x, pop.y + 3, app.tf("add-already-in", &[("name", name.into())]), iw, t.text());
    put(buf, x, pop.y + 5, " a ", Style::new().fg(t.on_accent).bg(t.accent));
    put(buf, x + 4, pop.y + 5, app.t("add-anyway"), t.text());
    put(buf, x, pop.y + 6, " n ", t.dim());
    put(buf, x + 4, pop.y + 6, app.t("add-skip"), t.text());
    hit(Rect::new(x, pop.y + 5, 26, 1), Hit::Confirm(true));
    hit(Rect::new(x, pop.y + 6, 26, 1), Hit::Confirm(false));
    return;
  }
  put(buf, x, pop.y + 1, app.t("add-title"), t.title());
  // Desde la cola: que cancion se agrega (no es la que suena).
  if let Some(uri) = &app.add_uri {
    let track = app.queue_tracks().iter().find(|t| t["uri"] == uri.as_str());
    let name = track.map(track_title).unwrap_or_else(|| uri.rsplit('/').next().unwrap_or(uri).to_string());
    putn(buf, x, pop.y + 2, name, iw, t.faint());
  }
  put(buf, pop.x + pop.width.saturating_sub(9), pop.y + 1, "esc ✕", t.faint());
  if app.naming.is_some() {
    name_field(buf, app, x, pop.y + 3, pop.width.saturating_sub(6));
    return;
  }
  let mut y = pop.y + 3;
  if targets.is_empty() {
    put(buf, x, y, app.t(if app.playlists_loaded { "playlists-none" } else { "loading" }), t.faint());
  }
  for (i, name) in targets.iter().enumerate() {
    if y + 1 > pop.y + pop.height - 2 {
      break;
    }
    hit(Rect::new(pop.x + 1, y, pop.width.saturating_sub(2), 1), Hit::PopupRow(i));
    let mark = if app.add_marks().contains(name) { "  ✓" } else { "" };
    if i == app.add_cursor {
      buf.set_style(Rect::new(pop.x + 1, y, pop.width.saturating_sub(2), 1), Style::new().bg(t.row));
      put(buf, pop.x + 1, y, "▌", t.accent());
    }
    putn(buf, x, y, format!("{name}{mark}"), iw, t.text());
    y += 2;
  }
  putn(buf, x, pop.y + pop.height - 2, app.t("add-hints"), iw, t.faint());
}

/// Atenua todo lo dibujado (fondo de un popup modal).
fn dim(f: &mut RFrame, t: &Theme) {
  let black = crate::theme::rgb(0x000000);
  for cell in f.buffer_mut().content.iter_mut() {
    cell.fg = crate::theme::lerp(cell.fg, black, 0.6);
    // Las celdas con fondo por defecto son caratulas: se atenua la imagen
    // (se usa su version oscura), no la celda.
    if cell.bg != ratatui::style::Color::Reset {
      cell.bg = crate::theme::lerp(cell.bg, black, 0.6);
    }
  }
  let _ = t;
}

/// Recuadro redondeado con el borde en el color de acento.
fn popup_frame(f: &mut RFrame, t: &Theme, area: Rect) {
  use ratatui::widgets::{Block, BorderType, Clear, Widget};
  Clear.render(area, f.buffer_mut());
  Block::bordered().border_type(BorderType::Rounded).border_style(t.accent()).style(Style::new().bg(t.popup())).render(area, f.buffer_mut());
}

/// Lista de atajos (desde Ctrl+P): cada accion configurable con sus teclas
/// actuales (las de config.toml en este momento), agrupadas por donde
/// valen, con desplazamiento.
fn keys_list(f: &mut RFrame, app: &App) {
  use crate::keys::{ACTIONS, Scope, short_description};
  let t = &app.theme;
  let area = f.area();
  let mut lines: Vec<Line> = Vec::new();
  for (scope, title) in [(Scope::Global, "keys-group-global"), (Scope::Lyrics, "keys-group-lyrics"), (Scope::NowPlaying, "keys-group-queue"), (Scope::Player, "keys-group-player")] {
    lines.push(Line::styled(app.t(title), t.title()));
    for (name, action, _, _) in ACTIONS.iter().filter(|(_, a, _, _)| a.scope() == scope) {
      let keys = app.config.keys.keys(*action);
      let mut spans: Vec<Span> = Vec::new();
      if keys.is_empty() {
        spans.push(Span::styled(app.t("keys-none"), t.faint()));
      }
      for (k, key) in keys.iter().enumerate() {
        if k > 0 {
          spans.push(Span::raw(" "));
        }
        spans.push(keycap(t, &key.label_in(&app.i18n)));
      }
      // Tres columnas: teclas, nombre en [keys] y que hace (sin el
      // "Letras:" o "Cola:", que ya dice el titulo del grupo).
      let used = spans.iter().map(|s| s.width()).sum::<usize>();
      spans.push(Span::raw(" ".repeat(18usize.saturating_sub(used).max(2))));
      spans.push(Span::styled(format!("{name:<24}"), t.faint()));
      spans.push(Span::styled(short_description(*action, &app.i18n), t.text()));
      lines.push(Line::from(spans));
    }
    lines.push(Line::raw(""));
  }
  lines.push(Line::styled(app.t("keys-footer"), t.faint()));
  let w = 92.min(area.width.saturating_sub(2));
  let h = (lines.len() as u16 + 6).min(area.height.saturating_sub(2)).max(8.min(area.height));
  let pop = Rect::new(area.x + (area.width - w) / 2, area.y + (area.height - h) / 2, w, h);
  popup_frame(f, t, pop);
  modal(area, pop);
  let buf = f.buffer_mut();
  let x = pop.x + 3;
  let inner = w.saturating_sub(6);
  put(buf, x, pop.y + 1, app.t("keys-title"), t.title());
  put(buf, pop.x + pop.width.saturating_sub(9), pop.y + 1, "esc ✕", t.faint());
  let rows = h.saturating_sub(6) as usize;
  let max = lines.len().saturating_sub(rows);
  let from = (app.keys_scroll as usize).min(max);
  for (k, line) in lines.iter().skip(from).take(rows).enumerate() {
    put_line(buf, x, pop.y + 3 + k as u16, line, inner);
  }
  let more = if max > 0 { app.tf("keys-scroll", &[("at", (from + 1).into()), ("total", (max + 1).into())]) } else { String::new() };
  putn(buf, x, pop.y + h - 2, format!("{more}{}", app.t("keys-close")), inner as usize, t.faint());
}

/// Bloqueo por teclas repetidas en `[keys]`: la lista completa, agrupada
/// por tecla, con desplazamiento.
fn duplicate_keys(f: &mut RFrame, app: &App) {
  let t = &app.theme;
  let area = f.area();
  let mut lines: Vec<Line> = Vec::new();
  for (key, actions) in app.config.keys.duplicates() {
    let count = app.tf("keys-dup-count", &[("count", actions.len().into())]);
    lines.push(Line::from(vec![keycap(t, &key.label_in(&app.i18n)), Span::styled(format!("  {count}"), t.dim())]));
    for a in actions {
      let desc = crate::keys::description(a, &app.i18n);
      lines.push(Line::from(vec![Span::styled(format!("    {}", crate::keys::name(a)), t.text()), Span::styled(format!("  {desc}"), t.faint())]));
    }
    lines.push(Line::raw(""));
  }
  let w = 70.min(area.width.saturating_sub(2));
  let h = (lines.len() as u16 + 8).min(area.height.saturating_sub(2)).max(8.min(area.height));
  let pop = Rect::new(area.x + (area.width - w) / 2, area.y + (area.height - h) / 2, w, h);
  popup_frame(f, t, pop);
  modal(area, pop);
  let buf = f.buffer_mut();
  let x = pop.x + 3;
  let inner = w.saturating_sub(6) as usize;
  putn(buf, x, pop.y + 1, app.t("keys-dup-title"), inner, t.title());
  putn(buf, x, pop.y + 2, app.t("keys-dup-rule"), inner, t.dim());
  putn(buf, x, pop.y + 3, app.t("keys-dup-fix"), inner, t.dim());
  // La lista, desde `dup_scroll` (acotado a lo que hay).
  let rows = h.saturating_sub(7) as usize;
  let max = lines.len().saturating_sub(rows);
  let from = (app.dup_scroll as usize).min(max);
  for (k, line) in lines.iter().skip(from).take(rows).enumerate() {
    put_line(buf, x, pop.y + 5 + k as u16, line, inner as u16);
  }
  let more = if max > 0 { app.tf("keys-scroll", &[("at", (from + 1).into()), ("total", (max + 1).into())]) } else { String::new() };
  putn(buf, x, pop.y + h - 2, format!("{more}{}", app.t("keys-quit")), inner, t.faint());
}

/// Tipo de salida a partir del nombre del sink.
fn device_kind(id: &str) -> &'static str {
  if id.starts_with("bluez") {
    "bluetooth"
  } else if id.contains("hdmi") {
    "HDMI"
  } else {
    "audio"
  }
}

/// Selector de salida (maqueta 6-dispositivos).
fn devices(f: &mut RFrame, app: &App) {
  let t = &app.theme;
  let area = f.area();
  let rows = app.device_rows();
  let h = (rows.len() as u16 * 3 + 10).min(area.height.saturating_sub(4));
  let w = 64.min(area.width.saturating_sub(4));
  let pop = Rect::new(area.x + (area.width - w) / 2, area.y + (area.height - h) / 3, w, h);
  popup_frame(f, t, pop);
  modal(f.area(), pop);
  let buf = f.buffer_mut();
  let x = pop.x + 3;
  put(buf, x, pop.y + 1, app.t("devices-title"), t.title());
  put(buf, pop.x + pop.width.saturating_sub(9), pop.y + 1, "esc ✕", t.faint());
  let none = app.t("devices-none");
  let default_name = app.outputs.iter().find(|d| d["is_default"] == true).and_then(|d| d["name"].as_str()).unwrap_or(&none);
  let mut y = pop.y + 3;
  for (i, (id, name)) in rows.iter().enumerate() {
    if i == 0 {
      put(buf, x, y, app.t("devices-current"), t.faint());
      y += 1;
    } else if i == 1 {
      y += 1;
      put(buf, x, y, app.t("devices-other"), t.faint());
      y += 1;
    }
    if y + 2 > pop.y + pop.height - 1 {
      break;
    }
    hit(Rect::new(pop.x + 1, y, pop.width.saturating_sub(2), 2), Hit::PopupRow(i));
    let sel = i == app.devices_cursor;
    if sel {
      buf.set_style(Rect::new(pop.x + 1, y, pop.width.saturating_sub(2), 2), Style::new().bg(t.row));
      put(buf, pop.x + 1, y, "▌", t.accent());
      put(buf, pop.x + 1, y + 1, "▌", t.accent());
    }
    let (icon, detail) = match id {
      Some(id) => (if id.starts_with("bluez") { I_HEADPHONES } else { I_DEVICE }, format!("{} · {id}", device_kind(id))),
      None => (I_DEVICE, app.tf("devices-follows-default", &[("name", default_name.into())])),
    };
    let style = if i == 0 { t.accent().add_modifier(Modifier::BOLD) } else { t.text() };
    putn(buf, x, y, format!("{icon}   {name}"), pop.width.saturating_sub(6) as usize, style);
    putn(buf, x + 5, y + 1, detail, pop.width.saturating_sub(11) as usize, t.faint());
    y += 3;
  }
  if app.outputs.is_empty() {
    put(buf, x, y, app.t(if app.outputs_loaded { "devices-no-server" } else { "loading" }), t.faint());
  }
  put(buf, x, pop.y + pop.height - 2, app.t("devices-hints"), t.faint());
}

/// Texto de una capa secundaria para la linea. La romanizacion es un
/// subtitulo solo de la linea actual (en las demas satura de texto) y no se
/// muestra si es igual al original (una linea que ya esta en latin).
fn secondary_text<'a>(app: &App, line: &'a serde_json::Value, id: &str, current: bool) -> Option<&'a str> {
  let text = line["secondary"][id].as_str()?;
  let romanized = app.lyrics_layers.iter().any(|l| l["id"] == id && l["kind"] == "romanized");
  if romanized && (!current || text.trim() == line["text"].as_str().unwrap_or("").trim()) {
    return None;
  }
  Some(text)
}

/// Aviso de la carpeta de letras generadas, traducido segun su codigo.
fn lyrics_dir_error(app: &App) -> Option<String> {
  let e = app.lyrics_dir.get("error").filter(|e| e.is_object())?;
  let code = e["code"].as_str().unwrap_or("not_writable");
  let none = app.t("lyrics-dir-none");
  let configured = e["configured"].as_str().unwrap_or(&none);
  let using = e["using"].as_str().unwrap_or(&none);
  Some(app.tf(&format!("lyrics-dir-error-{}", code.replace('_', "-")), &[("configured", configured.into()), ("using", using.into())]))
}

/// La carpeta de letras generadas: cual se usa y como cambiarla.
fn lyrics_dir_popup(f: &mut RFrame, app: &App) {
  let t = &app.theme;
  let area = f.area();
  let h = 12.min(area.height.saturating_sub(4));
  let w = 76.min(area.width.saturating_sub(4));
  let pop = Rect::new(area.x + (area.width - w) / 2, area.y + (area.height - h) / 3, w, h);
  popup_frame(f, t, pop);
  modal(f.area(), pop);
  let error = lyrics_dir_error(app);
  let buf = f.buffer_mut();
  let x = pop.x + 3;
  let iw = pop.width.saturating_sub(6) as usize;
  put(buf, x, pop.y + 1, app.t("lyrics-dir-title"), t.title());
  put(buf, pop.x + pop.width.saturating_sub(9), pop.y + 1, "esc ✕", t.faint());
  let none = app.t("lyrics-dir-none");
  let using = app.lyrics_dir["using"].as_str().unwrap_or(&none);
  putn(buf, x, pop.y + 3, app.t("lyrics-dir-using"), iw, t.faint());
  putn(buf, x, pop.y + 4, using, iw, t.accent().add_modifier(Modifier::BOLD));
  match error {
    Some(e) => putn(buf, x, pop.y + 6, e, iw, Style::new().fg(t.error)),
    None => putn(buf, x, pop.y + 6, app.t("lyrics-dir-ok"), iw, t.text()),
  };
  putn(buf, x, pop.y + 8, app.t("lyrics-dir-hint"), iw, t.faint());
}

/// Modal para agregar letra: el texto pegado (o como pegarlo) y cuantas
/// lineas tiene.
fn lyrics_paste_popup(f: &mut RFrame, app: &App) {
  let t = &app.theme;
  let area = f.area();
  // Tamano medio: entra buena parte de una letra y el resto se desplaza.
  let h = 28.min(area.height.saturating_sub(4)).max(8).min(area.height);
  let w = 88.min(area.width.saturating_sub(4));
  let pop = Rect::new(area.x + (area.width - w) / 2, area.y + (area.height - h) / 2, w, h);
  popup_frame(f, t, pop);
  modal(f.area(), pop);
  let buf = f.buffer_mut();
  let x = pop.x + 3;
  let iw = pop.width.saturating_sub(6) as usize;
  put(buf, x, pop.y + 1, app.t("lyrics-paste-title"), t.title());
  put(buf, pop.x + pop.width.saturating_sub(9), pop.y + 1, "esc ✕", t.faint());
  let lines = app.lyrics_paste_lines();
  // Si la cancion ya tiene letra, se avisa que la nueva la reemplaza.
  let warning = if app.current_has_lyrics() {
    wrap_text(&format!("{I_WARNING}  {}", app.t("lyrics-paste-replace")), iw).into_iter().take(3).collect()
  } else {
    Vec::new()
  };
  for (i, l) in warning.iter().enumerate() {
    putn(buf, x, pop.y + 3 + i as u16, l, iw, Style::new().fg(t.error));
  }
  // Despues del aviso queda una linea en blanco.
  let used = if warning.is_empty() { 0 } else { warning.len() as u16 + 1 };
  let body = pop.y + 3 + used;
  let room = (h.saturating_sub(7 + used) as usize).max(1);
  PASTE_ROOM.with(|r| r.set(room));
  if lines.is_empty() {
    for (i, l) in wrap_text(&app.t("lyrics-paste-empty"), iw).iter().take(room).enumerate() {
      putn(buf, x, body + i as u16, l, iw, t.faint());
    }
  } else {
    // La ultima pagina siempre queda llena.
    let start = app.lyrics_paste_scroll.min(lines.len().saturating_sub(room));
    let end = (start + room).min(lines.len());
    for (i, l) in lines[start..end].iter().enumerate() {
      putn(buf, x, body + i as u16, l, iw, t.text());
    }
    // Barra de desplazamiento cuando no entra todo: el riel es el alto del
    // texto y el indicador, que parte se ve y donde.
    if lines.len() > room {
      let bar = pop.x + pop.width.saturating_sub(3);
      let thumb = (room * room / lines.len()).max(1);
      let top = (start * (room - thumb)).div_ceil(lines.len() - room);
      for i in 0..room {
        let (ch, style) = if (top..top + thumb).contains(&i) { ("┃", t.accent()) } else { ("│", t.faint()) };
        put(buf, bar, body + i as u16, ch, style);
      }
    }
    let count = app.tf(
      "lyrics-paste-showing",
      &[("from", ((start + 1) as i64).into()), ("to", (end as i64).into()), ("lines", (lines.len() as i64).into())],
    );
    putn(buf, x, pop.y + h.saturating_sub(3), count, iw, t.faint());
  }
  putn(buf, x, pop.y + h.saturating_sub(2), app.t("lyrics-paste-hints"), iw, t.faint());
}

/// Bytes en MB (decimales, como los tamanos de descarga).
fn mb(bytes: u64) -> String {
  format!("{} MB", (bytes + 500_000) / 1_000_000)
}

/// Parte un texto en lineas de `width` columnas: por palabras y, si una
/// palabra no entra (japones sin espacios, una ruta larga), por caracteres.
/// Nunca recorta texto.
fn wrap_text(text: &str, width: usize) -> Vec<String> {
  use unicode_width::UnicodeWidthChar;
  let width = width.max(1);
  let (mut lines, mut cur, mut cw) = (Vec::new(), String::new(), 0usize);
  for word in text.split(' ') {
    let ww = word.width();
    let sep = usize::from(!cur.is_empty());
    if cw + sep + ww <= width {
      if sep == 1 {
        cur.push(' ');
      }
      cur.push_str(word);
      cw += sep + ww;
      continue;
    }
    if !cur.is_empty() {
      lines.push(std::mem::take(&mut cur));
      cw = 0;
    }
    for ch in word.chars() {
      let w = ch.width().unwrap_or(0);
      if cw + w > width && !cur.is_empty() {
        lines.push(std::mem::take(&mut cur));
        cw = 0;
      }
      cur.push(ch);
      cw += w;
    }
  }
  if !cur.is_empty() || lines.is_empty() {
    lines.push(cur);
  }
  lines
}

/// Barra de progreso de una descarga: celdas llenas y vacias, porcentaje,
/// MB bajados del total y la velocidad (si se esta bajando).
fn dict_progress_line(t: &Theme, progress: &serde_json::Value, status: &str, width: usize) -> Line<'static> {
  let done = progress["done"].as_u64().unwrap_or(0);
  let total = progress["total"].as_u64().unwrap_or(0).max(1);
  let pct = (done.min(total) * 100 / total) as usize;
  let mut info = format!(" {pct:>3}%  {} / {}", mb(done).trim_end_matches(" MB"), mb(total));
  let bps = progress["bytes_per_sec"].as_u64().unwrap_or(0);
  if bps > 0 && status == "downloading" {
    info.push_str(&format!("  ·  {:.1} MB/s", bps as f64 / 1_000_000.0));
  }
  let cells = width.saturating_sub(info.width()).clamp(4, 40);
  let filled = cells * pct / 100;
  Line::from(vec![
    Span::styled("█".repeat(filled), t.accent()),
    Span::styled("░".repeat(cells - filled), t.faint()),
    Span::styled(info, t.text()),
  ])
}

/// Teclas en recuadro con su texto, repartidas en lineas de `width`.
fn keycap_lines(t: &Theme, keys: &[(&str, String)], width: usize) -> Vec<Line<'static>> {
  let mut lines: Vec<Line<'static>> = Vec::new();
  let (mut cur, mut cw): (Vec<Span<'static>>, usize) = (Vec::new(), 0);
  for (key, label) in keys {
    let item = key.width() + 2 + 1 + label.width();
    let gap = if cur.is_empty() { 0 } else { 3 };
    if cw + gap + item > width && !cur.is_empty() {
      lines.push(Line::from(std::mem::take(&mut cur)));
      cw = 0;
    } else if gap > 0 {
      cur.push(Span::raw("   "));
      cw += gap;
    }
    cur.push(keycap(t, key));
    cur.push(Span::styled(format!(" {label}"), t.faint()));
    cw += item;
  }
  if !cur.is_empty() {
    lines.push(Line::from(cur));
  }
  lines
}

/// Diccionarios para romanizar japones: arriba una lista corta (nombre,
/// estado y, si descarga, su barra); abajo solo el detalle del elegido (lo
/// que gana y pierde, tamanos, carpeta) y sus teclas. La forma de instalarlo
/// a mano aparece solo cuando el elegido no esta instalado.
fn dicts_popup(f: &mut RFrame, app: &App) {
  let t = &app.theme;
  let area = f.area();
  let dicts = app.dicts["dictionaries"].as_array().cloned().unwrap_or_default();
  let w = 76.min(area.width.saturating_sub(4));
  let iw = w.saturating_sub(6) as usize;
  let selected = app.dicts_cursor.min(dicts.len().saturating_sub(1));
  let home = std::env::var("HOME").unwrap_or_default();
  // La carpeta con `~`: mas corta y facil de leer.
  let short = |p: &str| if !home.is_empty() && p.starts_with(&home) { format!("~{}", &p[home.len()..]) } else { p.to_string() };

  let mut lines: Vec<Line<'static>> = Vec::new();
  if dicts.is_empty() {
    lines.push(Line::styled(app.t("dict-loading"), t.faint()));
  }
  for (i, d) in dicts.iter().enumerate() {
    let id = d["id"].as_str().unwrap_or_default();
    let status = d["status"].as_str().unwrap_or("missing");
    let is_sel = i == selected;
    let name = format!("{} UniDic {}", if is_sel { "›" } else { " " }, id.trim_start_matches("unidic-"));
    let name_style = if is_sel { t.accent().add_modifier(Modifier::BOLD) } else { t.text() };
    let status_style = match status {
      "installed" => Style::new().fg(t.accent),
      "broken" | "failed" => Style::new().fg(t.error),
      "missing" => t.faint(),
      _ => t.text().add_modifier(Modifier::BOLD),
    };
    let pad = 16usize.saturating_sub(name.width());
    let mut row = vec![
      Span::styled(name, name_style),
      Span::raw(" ".repeat(pad + 2)),
      Span::styled(app.t(&format!("dict-status-{status}")), status_style),
    ];
    if d["active"] == true {
      row.push(Span::styled(format!(" · {}", app.t("dict-in-use")), t.accent().add_modifier(Modifier::BOLD)));
    }
    lines.push(Line::from(row));
    if d["progress"].is_object() {
      let mut bar = dict_progress_line(t, &d["progress"], status, iw.saturating_sub(4));
      bar.spans.insert(0, Span::raw("    "));
      lines.push(bar);
    }
  }

  // Detalle del elegido, debajo de una linea.
  let mut detail: Vec<Line<'static>> = Vec::new();
  if let Some(d) = dicts.get(selected) {
    let id = d["id"].as_str().unwrap_or_default();
    let status = d["status"].as_str().unwrap_or("missing");
    if let Some(code) = d["error"].as_str() {
      for l in wrap_text(&app.t(&format!("dict-error-{}", code.replace('_', "-"))), iw) {
        detail.push(Line::styled(l, Style::new().fg(t.error)));
      }
    }
    detail.push(Line::styled(app.t(&format!("dict-short-{}", id.replace('.', "-"))), t.text()));
    let size = |k: &str| mb(d[k].as_u64().unwrap_or(0));
    let (download, disk, ram) = (size("download_bytes"), size("disk_bytes"), size("ram_bytes"));
    let sizes = app.tf("dict-sizes", &[("download", download.as_str().into()), ("disk", disk.as_str().into()), ("ram", ram.as_str().into())]);
    for l in wrap_text(&sizes, iw) {
      detail.push(Line::styled(l, t.faint()));
    }
    for l in wrap_text(&short(d["path"].as_str().unwrap_or_default()), iw) {
      detail.push(Line::styled(l, t.faint()));
    }
    if d["local_zip"] == true {
      detail.push(Line::raw(""));
      for l in wrap_text(&app.t("dict-local-zip"), iw) {
        detail.push(Line::styled(l, t.accent()));
      }
    }
    // Instalar a mano: solo sirve si todavia no esta instalado.
    if matches!(status, "missing" | "failed" | "broken") && d["local_zip"] != true {
      detail.push(Line::raw(""));
      let dir = short(d["path"].as_str().unwrap_or_default());
      for l in wrap_text(&app.tf("dict-manual", &[("dir", dir.as_str().into())]), iw) {
        detail.push(Line::styled(l, t.faint()));
      }
    }
  }
  let mut keys: Vec<(&str, String)> = vec![("↑↓", app.t("dict-key-select"))];
  if let Some((_, status, active, local_zip)) = app.dict_selected() {
    keys.extend(crate::app::dict_actions(&status, active, local_zip).iter().map(|a| (a.key(), app.t(a.label()))));
  }
  keys.push(("esc", app.t("dict-key-close")));
  let key_lines = keycap_lines(t, &keys, iw);

  // Titulo (3) + lista + separador (3) + detalle + espacio + teclas + borde.
  let want = 3 + lines.len() + 3 + detail.len() + 1 + key_lines.len() + 1;
  let h = (want as u16).min(area.height.saturating_sub(2));
  let pop = Rect::new(area.x + (area.width - w) / 2, area.y + (area.height - h) / 3, w, h);
  popup_frame(f, t, pop);
  modal(f.area(), pop);
  let buf = f.buffer_mut();
  let x = pop.x + 3;
  put(buf, x, pop.y + 1, app.t("dict-title"), t.title());
  put(buf, pop.x + pop.width.saturating_sub(9), pop.y + 1, "esc ✕", t.faint());
  let bottom = pop.y + pop.height.saturating_sub(1);
  let mut y = pop.y + 3;
  let draw = |buf: &mut Buffer, y: &mut u16, line: &Line| {
    if *y < bottom {
      put_line(buf, x, *y, line, iw as u16);
      *y += 1;
    }
  };
  for l in &lines {
    draw(buf, &mut y, l);
  }
  y += 1;
  draw(buf, &mut y, &Line::styled("─".repeat(iw), Style::new().fg(t.raised)));
  y += 1;
  for l in &detail {
    draw(buf, &mut y, l);
  }
  let keys_y = bottom.saturating_sub(key_lines.len() as u16).max(y + 1);
  let mut ky = keys_y;
  for l in &key_lines {
    draw(buf, &mut ky, l);
  }
}

/// Elegir el idioma de la interfaz.
fn language(f: &mut RFrame, app: &App) {
  let t = &app.theme;
  let area = f.area();
  let rows = App::language_rows();
  let h = (rows.len() as u16 * 2 + 7).min(area.height.saturating_sub(4));
  let w = 48.min(area.width.saturating_sub(4));
  let pop = Rect::new(area.x + (area.width - w) / 2, area.y + (area.height - h) / 3, w, h);
  popup_frame(f, t, pop);
  modal(f.area(), pop);
  let buf = f.buffer_mut();
  let x = pop.x + 3;
  put(buf, x, pop.y + 1, app.t("language-title"), t.title());
  put(buf, pop.x + pop.width.saturating_sub(9), pop.y + 1, "esc ✕", t.faint());
  let system = ketai_i18n::resolve(None, ketai_i18n::env_locale().as_deref());
  let chosen = app.config.ui.language.as_deref().unwrap_or("auto");
  let mut y = pop.y + 3;
  for (i, lang) in rows.iter().enumerate() {
    if y + 1 > pop.y + pop.height - 2 {
      break;
    }
    let row = Rect::new(pop.x + 1, y, pop.width.saturating_sub(2), 1);
    hit(row, Hit::PopupRow(i));
    if i == app.language_cursor {
      buf.set_style(row, Style::new().bg(t.row));
      put(buf, pop.x + 1, y, "▌", t.accent());
    }
    let name = if *lang == "auto" {
      app.tf("language-auto", &[("name", ketai_i18n::native_name(system).into())])
    } else {
      ketai_i18n::native_name(lang).to_string()
    };
    let style = if *lang == chosen { t.accent().add_modifier(Modifier::BOLD) } else { t.text() };
    putn(buf, x, y, name, pop.width.saturating_sub(6) as usize, style);
    y += 2;
  }
  put(buf, x, pop.y + pop.height - 2, app.t("language-hints"), t.faint());
}

/// Carpetas de la biblioteca: agregar, quitar y escanear.
/// Colores del QR con el esquema del tema, siempre legibles. Los lectores
/// necesitan contraste (claro contra oscuro), no un color: los modulos
/// claros toman el acento y los oscuros el fondo. Si no llegan a 7:1
/// (WCAG), el acento se aclara y el fondo se oscurece de a poco, sin
/// cambiar el tono, hasta llegar (en el peor caso, blanco sobre negro).
pub fn qr_colors(t: &Theme) -> (ratatui::style::Color, ratatui::style::Color) {
  use ratatui::style::Color;
  let rgb = |c: Color, fallback: Color| if matches!(c, Color::Rgb(..)) { c } else { fallback };
  let (bg, accent) = (rgb(t.bg, Color::Rgb(0, 0, 0)), rgb(t.accent, Color::Rgb(255, 255, 255)));
  for step in 0..=10 {
    let k = step as f32 / 10.0;
    let dark = crate::theme::lerp(bg, Color::Rgb(0, 0, 0), 0.3 + 0.7 * k);
    let light = crate::theme::lerp(accent, Color::Rgb(255, 255, 255), k);
    if crate::covers::contrast(dark, light) >= 7.0 {
      return (dark, light);
    }
  }
  (Color::Rgb(0, 0, 0), Color::Rgb(255, 255, 255))
}

/// Prefijo de carpeta comun a todas las rutas (termina en `/`), para no
/// repetirlo en cada fila.
fn common_dir(paths: &[&str]) -> String {
  let Some(first) = paths.first() else { return String::new() };
  let mut prefix: &str = first.rsplit_once('/').map_or("", |(d, _)| d);
  for p in &paths[1..] {
    while !(prefix.is_empty() || p.starts_with(prefix) && p[prefix.len()..].starts_with('/')) {
      prefix = prefix.rsplit_once('/').map_or("", |(d, _)| d);
    }
  }
  if prefix.is_empty() { String::new() } else { format!("{prefix}/") }
}

/// Sincronizar con el telefono: arriba de donde a donde va la musica, a la
/// izquierda que se manda y a la derecha el QR de la ventana del daemon con
/// su avance; abajo las teclas.
fn sync_popup(f: &mut RFrame, app: &App) {
  let t = &app.theme;
  let area = f.area();
  let w = 104.min(area.width.saturating_sub(4));
  let h = 36.min(area.height.saturating_sub(2).max(1));
  let pop = Rect::new(area.x + (area.width.saturating_sub(w)) / 2, area.y + (area.height.saturating_sub(h)) / 3, w, h);
  popup_frame(f, t, pop);
  modal(f.area(), pop);
  let buf = f.buffer_mut();
  let x = pop.x + 3;
  let inner = pop.width.saturating_sub(6);
  put(buf, x, pop.y + 1, app.t("sync-title"), t.title());
  put(buf, pop.x + pop.width.saturating_sub(9), pop.y + 1, "esc ✕", t.faint());
  // De donde a donde: hoy siempre de esta PC al telefono.
  let direction = Line::from(vec![
    Span::styled(app.t("sync-from-pc"), t.text().add_modifier(Modifier::BOLD)),
    Span::styled("  →  ", t.accent()),
    Span::styled(app.t("sync-to-phone"), t.text().add_modifier(Modifier::BOLD)),
  ]);
  put_line(buf, x, pop.y + 2, &direction, inner);

  let status = &app.sync_status;
  let open = status["open"].as_bool() == Some(true);
  let modules = if open { status["uri"].as_str().and_then(|u| crate::qr::modules(u).ok()) } else { None };
  let qr_w = modules.as_ref().map_or(0, |m| m.len() as u16);
  let qr_h = modules.as_ref().map_or(0, |m| m.len().div_ceil(2) as u16);

  // Teclas abajo, en recuadros (una o dos lineas segun el ancho).
  let space = app.t("sync-key-space");
  let mut keys: Vec<(&str, String)> = vec![(space.as_str(), app.t("sync-key-mark")), ("⏎", app.t("sync-key-save"))];
  if open {
    keys.push(("p", app.t("sync-key-new-qr")));
    keys.push(("u", app.t("sync-key-stop")));
    keys.push(("esc", app.t("sync-key-close-sharing")));
  } else {
    keys.push(("p", app.t("sync-key-show-qr")));
    keys.push(("esc", app.t("sync-key-close")));
  }
  let key_lines = keycap_lines(t, &keys, inner as usize);
  let keys_y = pop.y + pop.height.saturating_sub(1 + key_lines.len() as u16);
  for (i, line) in key_lines.iter().enumerate() {
    put_line(buf, x, keys_y + i as u16, line, inner);
  }
  // Fila del aviso, arriba de las teclas.
  let bottom = keys_y.saturating_sub(2);

  // Lo que dice la ventana: direccion y avance, o como abrirla.
  let mut lines: Vec<(String, Style)> = Vec::new();
  if open {
    lines.push((format!("{}:{}", status["host"].as_str().unwrap_or("?"), status["port"]), t.title()));
    match status["peer"].as_str() {
      Some(peer) => lines.push((app.tf("sync-phone", &[("peer", peer.into())]), t.text())),
      None => lines.push((app.t("sync-waiting"), t.dim())),
    }
    let files = status["served"]["files"].as_u64().unwrap_or(0);
    if files > 0 || status["peer"].is_string() {
      let mb = format!("{:.1}", status["served"]["bytes"].as_u64().unwrap_or(0) as f64 / 1_048_576.0);
      lines.push((app.tf("sync-progress", &[("files", files.into()), ("mb", mb.as_str().into())]), t.accent()));
    }
    if status["port_fallback"].as_bool() == Some(true) {
      lines.push((app.t("sync-port-fallback"), Style::new().fg(t.error)));
    }
  } else {
    lines.push((app.t("sync-closed"), t.dim()));
  }

  let top_y = pop.y + 4;
  // El QR va a la derecha si entra entero; si no, la direccion en texto.
  let fits = modules.is_some() && pop.width >= qr_w + 40 && bottom >= top_y + qr_h + 2;
  let list_w = if fits { pop.width.saturating_sub(qr_w + 9) } else { inner };
  // Texto de la ventana ajustado al ancho donde va.
  let info_w = if fits { qr_w as usize } else { inner as usize };
  let mut info: Vec<(String, Style)> = Vec::new();
  if open && !fits && let Some(uri) = status["uri"].as_str() {
    info.push((uri.to_string(), t.title()));
    info.push((app.t("sync-too-small"), t.faint()));
  }
  for (text, style) in lines.iter().skip(usize::from(open && !fits)) {
    for l in wrap_text(text, info_w) {
      info.push((l, *style));
    }
  }
  let side_rows = if fits { 0 } else { info.len() as u16 + 1 };

  // Lista: carpetas y despues playlists, con su marca. Se arma en filas
  // (titulos, separacion e items) y se muestra la parte donde esta el
  // cursor, que solo se mueve cuando el cursor sale de lo visible.
  if app.sync_items.is_empty() {
    put(buf, x, top_y, app.t("sync-empty"), t.dim());
  }
  let folder_paths: Vec<&str> = app.sync_items.iter().filter(|i| !i.playlist).map(|i| i.value.as_str()).collect();
  let prefix = common_dir(&folder_paths);
  enum Row {
    Header(bool),
    Gap,
    Item(usize),
  }
  let mut rows = Vec::new();
  let mut cursor_row = 0;
  for (i, item) in app.sync_items.iter().enumerate() {
    if i == 0 || app.sync_items[i - 1].playlist != item.playlist {
      if i > 0 {
        rows.push(Row::Gap);
      }
      rows.push(Row::Header(item.playlist));
    }
    if i == app.sync_cursor {
      cursor_row = rows.len();
    }
    rows.push(Row::Item(i));
  }
  // Una fila queda para la posicion ("1-24 de 120").
  let visible = bottom.saturating_sub(side_rows).saturating_sub(top_y + 1) as usize;
  let mut start = app.sync_top.get().min(rows.len().saturating_sub(visible.max(1)));
  if cursor_row < start {
    // Al subir se muestra tambien el titulo de la seccion.
    start = if cursor_row > 0 && matches!(rows[cursor_row - 1], Row::Header(_)) { cursor_row - 1 } else { cursor_row };
  } else if visible > 0 && cursor_row >= start + visible {
    start = cursor_row + 1 - visible;
  }
  app.sync_top.set(start);
  app.sync_page.set(visible.saturating_sub(2));
  for (y, row) in (top_y..).zip(rows.iter().skip(start).take(visible)) {
    match row {
      Row::Header(true) => put(buf, x, y, app.t("sync-playlists"), t.faint()),
      Row::Header(false) => {
        let label = if prefix.is_empty() { app.t("sync-folders") } else { app.tf("sync-folders-in", &[("dir", prefix.trim_end_matches('/').into())]) };
        putn(buf, x, y, label, list_w as usize, t.faint());
      }
      Row::Gap => {}
      Row::Item(i) => {
        let item = &app.sync_items[*i];
        let sel = *i == app.sync_cursor;
        hit(Rect::new(pop.x + 1, y, list_w + 2, 1), Hit::PopupRow(*i));
        if sel {
          buf.set_style(Rect::new(pop.x + 1, y, list_w + 2, 1).intersection(buf.area), Style::new().bg(t.row));
          put(buf, pop.x + 1, y, "▌", t.accent());
        }
        let mark = if item.checked { "[x]" } else { "[ ]" };
        let name = if item.playlist { item.value.as_str() } else { item.value.strip_prefix(prefix.as_str()).unwrap_or(&item.value) };
        let count = app.tf("track-count", &[("count", item.tracks.into())]);
        let label_w = (list_w as usize).saturating_sub(count.width() + 2);
        let style = if sel { t.accent().add_modifier(Modifier::BOLD) } else if item.checked { t.text() } else { t.dim() };
        putn(buf, x, y, format!("{mark} {name}"), label_w, style);
        put(buf, x + list_w.saturating_sub(count.width() as u16), y, &count, t.faint());
      }
    }
  }
  if !app.sync_items.is_empty() && rows.len() > visible {
    // Posicion en items (no en filas): de que item a que item se ve.
    let shown: Vec<usize> = rows.iter().skip(start).take(visible).filter_map(|r| if let Row::Item(i) = r { Some(*i) } else { None }).collect();
    let (from, to) = (shown.first().map_or(0, |i| i + 1), shown.last().map_or(0, |i| i + 1));
    let label = app.tf("sync-showing", &[("from", from.into()), ("to", to.into()), ("total", app.sync_items.len().into())]);
    put(buf, x + list_w.saturating_sub(label.width() as u16), top_y + visible as u16, &label, t.faint());
  }

  if fits && let Some(m) = &modules {
    // Dos filas del QR por celda: arriba el color del texto, abajo el fondo.
    let (dark, light) = qr_colors(t);
    let qx = pop.x + pop.width.saturating_sub(qr_w + 3);
    let color = |d: bool| if d { dark } else { light };
    for (row, pair) in m.chunks(2).enumerate() {
      for col in 0..m.len() {
        let top = color(pair[0][col]);
        let below = pair.get(1).map_or(light, |r| color(r[col]));
        let (cx, cy) = (qx + col as u16, top_y + row as u16);
        if buf.area.contains(ratatui::layout::Position::new(cx, cy)) {
          buf[(cx, cy)].set_symbol("▀").set_style(Style::new().fg(top).bg(below));
        }
      }
    }
    for (i, (text, style)) in info.iter().enumerate() {
      putn(buf, qx, top_y + qr_h + 1 + i as u16, text, qr_w as usize, *style);
    }
  } else {
    // Justo arriba de la fila del aviso.
    let ly = bottom.saturating_sub(info.len() as u16);
    for (i, (text, style)) in info.iter().enumerate() {
      putn(buf, x, ly + i as u16, text, inner as usize, *style);
    }
  }
  if let Some(msg) = &app.sync_message {
    putn(buf, x, bottom, msg, inner as usize, t.accent());
  }
}

fn folders(f: &mut RFrame, app: &App) {
  let t = &app.theme;
  let area = f.area();
  let w = 84.min(area.width.saturating_sub(4));
  // En terminales bajas el maximo puede quedar por debajo de 16: manda el
  // maximo (clamp fallaria con min > max).
  let h = (app.folders.len() as u16 * 3 + 14).max(16).min(area.height.saturating_sub(4).max(1));
  let pop = Rect::new(area.x + (area.width.saturating_sub(w)) / 2, area.y + (area.height.saturating_sub(h)) / 3, w, h);
  popup_frame(f, t, pop);
  modal(f.area(), pop);
  let buf = f.buffer_mut();
  let x = pop.x + 3;
  let inner = pop.width.saturating_sub(6);
  put(buf, x, pop.y + 1, app.t("folders-title"), t.title());
  put(buf, pop.x + pop.width.saturating_sub(9), pop.y + 1, "esc ✕", t.faint());
  let mut y = pop.y + 3;
  if app.folders.is_empty() {
    put(buf, x, y, app.t("folders-empty"), t.dim());
    y += 2;
  }
  for (i, folder) in app.folders.iter().enumerate() {
    if y + 2 > pop.y + pop.height.saturating_sub(6) {
      break;
    }
    hit(Rect::new(pop.x + 1, y, pop.width.saturating_sub(2), 2), Hit::PopupRow(i));
    let sel = i == app.folders_cursor;
    if sel {
      buf.set_style(Rect::new(pop.x + 1, y, pop.width.saturating_sub(2), 2).intersection(buf.area), Style::new().bg(t.row));
      put(buf, pop.x + 1, y, "▌", t.accent());
      put(buf, pop.x + 1, y + 1, "▌", t.accent());
    }
    let path = folder["path"].as_str().unwrap_or("");
    putn(buf, x, y, format!("{I_FOLDER}  {path}"), inner as usize, if sel { t.accent().add_modifier(Modifier::BOLD) } else { t.text() });
    putn(buf, x + 5, y + 1, app.tf("track-count", &[("count", folder["tracks"].as_u64().unwrap_or(0).into())]), inner as usize, t.faint());
    y += 3;
  }
  // Agregar, confirmacion, progreso y errores, abajo.
  let bottom = pop.y + pop.height.saturating_sub(5);
  if let Some(input) = &app.folder_input {
    let line = Line::from(vec![Span::styled(format!("{} ", app.t("folders-add-label")), t.faint()), Span::styled(input.clone(), t.title()), Span::styled("█", t.text())]);
    put_line(buf, x, bottom, &line, inner);
  } else if app.folder_confirm_remove {
    let path = app.folders.get(app.folders_cursor).and_then(|f| f["path"].as_str()).unwrap_or("");
    putn(buf, x, bottom, app.tf("folders-remove-confirm", &[("path", path.into())]), inner as usize, Style::new().fg(t.error));
  } else if let Some((_, done, total)) = app.scan {
    let label = app.tf("folders-scanning", &[("done", done.into()), ("total", total.into())]);
    put(buf, x, bottom, &label, t.dim());
    let bar_w = inner.saturating_sub(label.width() as u16 + 2);
    let filled = (bar_w as u64 * done.min(total)).checked_div(total).unwrap_or(0) as u16;
    let bx = x + label.width() as u16 + 2;
    put(buf, bx, bottom, "━".repeat(filled as usize), t.accent());
    put(buf, bx + filled, bottom, "━".repeat(bar_w.saturating_sub(filled) as usize), Style::new().fg(t.raised));
  } else if let Some(err) = &app.folders_error {
    putn(buf, x, bottom, err, inner as usize, Style::new().fg(t.error));
  }
  let hints = app.t(if app.folder_input.is_some() { "folders-hints-input" } else { "folders-hints" });
  putn(buf, x, pop.y + pop.height.saturating_sub(2), hints, inner as usize, t.faint());
}

/// Busqueda rapida (maqueta 3-busqueda-rapida).
fn palette(f: &mut RFrame, app: &App) {
  use crate::app::PaletteItem;
  let t = &app.theme;
  let area = f.area();
  let w = 90.min(area.width.saturating_sub(4));
  let h = 30.min(area.height.saturating_sub(4));
  let pop = Rect::new(area.x + (area.width - w) / 2, area.y + 4.min(area.height / 8), w, h);
  popup_frame(f, t, pop);
  modal(f.area(), pop);
  let x = pop.x + 3;
  let inner_w = pop.width.saturating_sub(6);
  let mut slots = Vec::new();
  {
    let buf = f.buffer_mut();
    let field = Line::from(vec![Span::styled(format!("{I_SEARCH}  "), t.accent()), Span::styled(app.palette_query.clone(), t.title()), Span::styled("█", t.text())]);
    put_line(buf, x, pop.y + 1, &field, inner_w);
    put(buf, pop.x + 1, pop.y + 2, "─".repeat(pop.width.saturating_sub(2) as usize), Style::new().fg(t.raised));
    let mut y = pop.y + 3;
    let mut section = "";
    for (i, item) in app.palette_items().iter().enumerate() {
      let title = match item {
        PaletteItem::Song(_) => "section-songs",
        PaletteItem::Playlist(_) => "section-playlists",
        PaletteItem::Action(_) => "palette-actions",
      };
      if title != section {
        if !section.is_empty() {
          y += 1;
        }
        section = title;
        put(buf, x, y, app.t(title), t.faint());
        y += 1;
      }
      let rows = if matches!(item, PaletteItem::Song(_)) { 2 } else { 1 };
      if y + rows > pop.y + pop.height - 1 {
        break;
      }
      hit(Rect::new(pop.x + 1, y, pop.width.saturating_sub(2), rows), Hit::PopupRow(i));
      let sel = i == app.palette_cursor;
      if sel {
        buf.set_style(Rect::new(pop.x + 1, y, pop.width.saturating_sub(2), rows), Style::new().bg(t.row));
      }
      match item {
        PaletteItem::Song(tr) => {
          slots.push((Rect::new(x, y, 4, 2), tr["uri"].as_str().map(str::to_string)));
          putn(buf, x + 6, y, track_title(tr), inner_w.saturating_sub(30) as usize, if sel { t.accent().add_modifier(Modifier::BOLD) } else { t.text() });
          putn(buf, x + 6, y + 1, tr["artist"].as_str().unwrap_or(""), inner_w.saturating_sub(30) as usize, t.faint());
          if sel {
            put(buf, pop.x + pop.width.saturating_sub(24), y, app.t("palette-song-hints"), t.faint());
          }
        }
        PaletteItem::Playlist(name) => {
          put(buf, x, y, format!("{I_LIBRARY}  {name}"), if sel { t.accent() } else { t.text() });
        }
        PaletteItem::Action(a) => {
          put(buf, x, y, app.t(a.label_key()), if sel { t.accent() } else { t.dim() });
        }
      }
      y += rows;
    }
    put(buf, x, pop.y + pop.height - 2, app.t("palette-hints"), t.faint());
  }
  for (s, uri) in slots {
    draw_cover(f, app, s, uri.as_deref());
  }
}

// Iconos de Nerd Font (rango FontAwesome, presente en todas).
pub const I_PLAY: &str = "\u{f04b}";
pub const I_PAUSE: &str = "\u{f04c}";
pub const I_NEXT: &str = "\u{f051}";
pub const I_PREV: &str = "\u{f048}";
pub const I_SHUFFLE: &str = "\u{f074}";
pub const I_REPEAT: &str = "\u{f01e}";
pub const I_VOLUME: &str = "\u{f028}";
pub const I_MUTE: &str = "\u{f026}";
pub const I_MUSIC: &str = "\u{f001}";

/// Barra de progreso fina: hecho en blanco, resto en tono de fondo.
fn progress(buf: &mut Buffer, t: &Theme, x: u16, y: u16, w: u16, pos: u64, dur: Option<u64>) {
  let left = fmt_ms(pos);
  let right = dur.map(fmt_ms).unwrap_or_else(|| "--:--".into());
  let bar_w = w.saturating_sub(left.len() as u16 + right.len() as u16 + 4);
  let done = match dur {
    Some(d) if d > 0 => (bar_w as u64 * pos.min(d) / d) as u16,
    _ => 0,
  };
  put(buf, x, y, &left, t.dim());
  let bx = x + left.len() as u16 + 2;
  put(buf, bx, y, "━".repeat(done as usize), Style::new().fg(t.control));
  put(buf, bx + done, y, "●", Style::new().fg(t.control));
  put(buf, bx + done + 1, y, "━".repeat(bar_w.saturating_sub(done + 1) as usize), Style::new().fg(t.raised));
  put(buf, bx + bar_w + 2, y, &right, t.dim());
  hit(Rect::new(bx, y, bar_w, 1), Hit::Seek { x: bx, w: bar_w });
}

/// Espectro de `viz.sock` con bloques de octavos; degradado del acento al
/// rosa hacia arriba. Siempre una barra cada 2 columnas, haya sonido o no:
/// las bandas se reparten entre las barras (se interpolan si son menos y se
/// agrupan si son mas). Una barra en cero muestra solo su suelo tenue.
fn spectrum(buf: &mut Buffer, t: &Theme, area: Rect, values: &[f32]) {
  const EIGHTHS: [&str; 9] = [" ", "▁", "▂", "▃", "▄", "▅", "▆", "▇", "█"];
  if area.width < 2 || area.height == 0 {
    return;
  }
  let bars = area.width as usize / 2;
  let x0 = area.x + (area.width - bars as u16 * 2) / 2;
  let top = t.spectrum_top;
  for b in 0..bars {
    let v = band(values, b, bars).clamp(0.0, 1.0);
    let units = (v * area.height as f32 * 8.0) as u16;
    for row in 0..area.height {
      let from_bottom = area.height - 1 - row;
      let n = units.saturating_sub(from_bottom * 8).min(8);
      if n == 0 {
        if from_bottom == 0 {
          put(buf, x0 + b as u16 * 2, area.y + row, EIGHTHS[1], t.faint());
        }
        continue;
      }
      let color = crate::theme::lerp(t.accent, top, from_bottom as f32 / area.height as f32);
      put(buf, x0 + b as u16 * 2, area.y + row, EIGHTHS[n as usize], Style::new().fg(color));
    }
  }
}

/// Valor de la barra `b` de `bars` a partir de las bandas.
fn band(values: &[f32], b: usize, bars: usize) -> f32 {
  let len = values.len();
  if len == 0 {
    return 0.0;
  }
  if bars <= len {
    // Mas bandas que barras: el maximo del grupo.
    let from = b * len / bars;
    let to = ((b + 1) * len / bars).max(from + 1).min(len);
    return values[from..to].iter().copied().fold(0.0, f32::max);
  }
  // Menos bandas que barras: interpolacion lineal entre vecinas.
  let pos = (b as f32 + 0.5) * len as f32 / bars as f32 - 0.5;
  let i = pos.floor().clamp(0.0, (len - 1) as f32) as usize;
  let j = (i + 1).min(len - 1);
  let f = (pos - i as f32).clamp(0.0, 1.0);
  values[i] * (1.0 - f) + values[j] * f
}

/// Reproduciendo (maqueta 1-inicio-reproduciendo).
fn now_playing(f: &mut RFrame, app: &App, area: Rect) {
  let t = &app.theme;
  let track = &app.player["track"];
  if !track.is_object() {
    let y = area.y + area.height / 3;
    center(f, y, Line::styled(format!("{I_MUSIC}  {}", app.t("now-nothing")), t.title()));
    center(f, y + 2, Line::styled(app.t("now-pick-something"), t.faint()));
    return;
  }
  let viz_h = (area.height / 4).clamp(3, 12);
  let top_h = area.height.saturating_sub(viz_h + 2);
  // La caratula ocupa un cuadrado: las celdas miden ~1:2.2. En paneles
  // angostos (4:3) se achica para dejar al menos 34 columnas al texto.
  let cover_h = top_h.saturating_sub(2).min(24).min(area.width.saturating_sub(52) / 2);
  let margin = if area.width < 110 { 3 } else { 6 };
  let cover = Rect::new(area.x + margin, area.y + 1, (cover_h as u32 * 2) as u16, cover_h);
  draw_cover(f, app, cover, app.player["track"]["uri"].as_str());
  let buf = f.buffer_mut();
  let x = cover.x + cover.width + margin;
  let full_w = (area.x + area.width).saturating_sub(x + margin);
  // La cola va en una columna a la derecha, hasta la barra de progreso. La
  // informacion tiene prioridad: la cola usa lo que sobra despues de su
  // ancho (el volumen y la salida en una fila); si no alcanza, no se
  // muestra.
  let spare = full_w.saturating_sub(INFO_MIN_W + 4);
  let queue_w = if spare >= QUEUE_MIN_W { (full_w / 3).clamp(QUEUE_MIN_W, 48).min(spare) } else { 0 };
  let w = if queue_w > 0 { full_w - queue_w - 4 } else { full_w };
  let s = |k: &str| track[k].as_str().unwrap_or("").to_string();
  let title = track_title(track);
  let roomy = top_h >= 24;
  let mut y = area.y + if roomy { 3 } else { 1 };
  put(buf, x, y, app.t("now-playing-heading"), t.faint());
  y += 2;
  putm(buf, app, x, y, &title, w as usize, t.title());
  put(buf, x, y + 1, "▔".repeat(title.width().min(w as usize)), t.accent());
  y += 3;
  putm(buf, app, x, y, s("artist"), w as usize, t.text());
  putm(buf, app, x, y + 1, s("album"), w as usize, t.faint());
  y += if roomy { 4 } else { 3 };
  // Detalles: volumen y salida, favorito y agregar, formato. Cada fila con
  // aire; despues la letra y lo que sigue, y abajo progreso y controles.
  let keycap = |k: &str| keycap(t, k);
  let muted = app.player["muted"].as_bool().unwrap_or(false);
  let vol = app.player["volume"].as_f64().unwrap_or(1.0);
  let filled = (vol * 14.0).round() as usize;
  let volume = Line::from(vec![
    Span::styled(format!("{}  ", if muted { I_MUTE } else { I_VOLUME }), t.dim()),
    Span::styled("━".repeat(filled), Style::new().fg(t.control)),
    Span::styled("●", Style::new().fg(t.control)),
    Span::styled("━".repeat(14 - filled.min(14)), Style::new().fg(t.raised)),
    // Ancho fijo ("100%", " 40%", "  5%"): lo de la derecha no se corre.
    Span::styled(format!("  {:>4}  ", format!("{}%", (vol * 100.0).round())), t.text()),
    keycap(&key_label(app, crate::keys::Action::VolumeDown)),
    Span::raw(" "),
    keycap(&key_label(app, crate::keys::Action::VolumeUp)),
  ]);
  put_line(buf, x, y, &volume, w);
  hit(Rect::new(x + 3, y, 15, 1), Hit::Volume { x: x + 3, w: 15 });
  {
    use crate::keys::Action as A;
    span_hits(x, y, &volume, &[None, None, None, None, None, Some(A::VolumeDown), None, Some(A::VolumeUp)]);
  }
  {
    let name = app.output_label();
    let icon = if app.output_active.as_deref().is_some_and(|o| o.starts_with("bluez")) { I_HEADPHONES } else { I_DEVICE };
    let device = Line::from(vec![
      Span::styled(format!("{icon}  "), t.dim()),
      Span::styled(format!("{name}  "), t.text()),
      keycap(&key_label(app, crate::keys::Action::Devices)),
    ]);
    // Al lado del volumen si entra; si no, en la fila siguiente.
    let vw = volume.width() as u16 + 5;
    let dw = device.width() as u16;
    let dx = if w >= vw + dw {
      x + vw
    } else {
      y += 1;
      x
    };
    put_line(buf, dx, y, &device, w);
    hit(Rect::new(dx, y, dw, 1), Hit::Act(crate::keys::Action::Devices));
  }
  y += 2;
  let fav = app.now_favorite == Some(true);
  let mine = vec![
    Span::styled(format!("{} {} ", if fav { I_HEART } else { I_HEART_EMPTY }, app.t("now-favorite")), if fav { t.accent() } else { t.dim() }),
    keycap(&key_label(app, crate::keys::Action::Favorite)),
    Span::raw("     "),
    Span::styled(format!("+ {} ", app.t("now-add-to-playlist")), t.dim()),
    keycap(&key_label(app, crate::keys::Action::AddToPlaylist)),
  ];
  let mine = Line::from(mine);
  put_line(buf, x, y, &mine, w);
  {
    use crate::keys::Action as A;
    span_hits(x, y, &mine, &[Some(A::Favorite), Some(A::Favorite), None, Some(A::AddToPlaylist), Some(A::AddToPlaylist)]);
  }
  y += 2;
  // En cuantas playlists esta.
  let mut info = Vec::new();
  let n = app.now_playlists.len();
  if n > 0 {
    info.push(app.tf("in-playlists", &[("count", n.into())]));
  }
  putn(buf, x, y, info.join("   ·   "), w as usize, t.faint());
  y += 2;
  // Con poco alto se omiten la letra y lo que sigue.
  if roomy {
    lyrics_preview(buf, app, x, y, w);
    y += 5;
    // Lo que sigue lo muestra la cola.
    y += 2;
  }
  // Progreso y controles al pie de la columna.
  let py = y.max((area.y + top_h).saturating_sub(3));
  let w = full_w;
  progress(buf, t, x, py, w, app.position_ms(), track["duration_ms"].as_u64());
  let mut controls = controls(app, false, true);
  if controls.width() as u16 > w {
    controls = self::controls(app, true, true);
  }
  let cw = controls.width() as u16;
  put_line(buf, x + w.saturating_sub(cw) / 2, py + 2, &controls, w);
  span_hits(x + w.saturating_sub(cw) / 2, py + 2, &controls, &CONTROL_ACTIONS);

  let viz = Rect::new(area.x + 2, area.y + area.height - viz_h - 1, area.width.saturating_sub(4), viz_h);
  spectrum(buf, t, viz, &app.viz);
  QUEUE_SHOWN.with(|q| q.set(queue_w > 0));
  if queue_w > 0 {
    let top = area.y + 1;
    queue_panel(f, app, Rect::new(x + full_w - queue_w, top, queue_w, py.saturating_sub(top + 1)));
  }
}

/// Ancho minimo de la columna de la cola.
const QUEUE_MIN_W: u16 = 28;
/// Ancho que necesita la informacion de Reproduciendo junto a la cola (la
/// fila del volumen y la salida sin partirse).
const INFO_MIN_W: u16 = 62;
/// Filas por cancion de la cola: caratula de 2 filas y una de aire.
const QUEUE_ROW_H: u16 = 3;

/// Cuantas canciones de la cola entran en un alto de columna (cabecera
/// de 2 filas).
pub fn queue_rows(height: u16) -> usize {
  (height.saturating_sub(2) / QUEUE_ROW_H) as usize
}

/// La cola completa en su orden real: caratula, titulo (se desplaza si no
/// entra) y artista. La que suena marcada; las que ya sonaron, tenues; la
/// elegida, resaltada.
fn queue_panel(f: &mut RFrame, app: &App, area: Rect) {
  let t = &app.theme;
  let tracks = app.queue_tracks();
  let current = app.queue_current();
  {
    let buf = f.buffer_mut();
    let count = app.tf("track-count", &[("count", tracks.len().into())]);
    // Que pasa al terminar: el orden real depende de repetir y aleatorio.
    let note = if app.player["shuffle"].as_bool().unwrap_or(false) {
      app.t("queue-shuffle")
    } else if app.player["repeat"] == "queue" {
      app.t("queue-repeat")
    } else {
      String::new()
    };
    let head = Line::from(vec![Span::styled(app.t("queue-heading"), t.faint()), Span::styled(format!("  ·  {count}"), t.faint())]);
    put_line(buf, area.x, area.y, &head, area.width);
    putn(buf, area.x, area.y + 1, note, area.width as usize, t.accent());
    if tracks.is_empty() {
      putn(buf, area.x, area.y + 2, app.t("queue-empty"), area.width as usize, t.faint());
      return;
    }
  }
  let rows = queue_rows(area.height);
  // La elegida queda en el primer tercio: se ve algo de lo que ya sono.
  let first = app.queue_cursor.saturating_sub(rows / 3).min(tracks.len().saturating_sub(rows.max(1)));
  for (k, (i, track)) in tracks.iter().enumerate().skip(first).take(rows).enumerate() {
    let y = area.y + 2 + k as u16 * QUEUE_ROW_H;
    let selected = i == app.queue_cursor;
    let dragged = app.queue_drag.is_some_and(|d| d.over == i);
    if selected || dragged {
      let bg = if dragged { t.raised } else { t.row };
      f.buffer_mut().set_style(Rect::new(area.x, y, area.width, 2), Style::new().bg(bg));
    }
    draw_cover(f, app, Rect::new(area.x, y, 4, 2), track["uri"].as_str());
    let buf = f.buffer_mut();
    let playing = Some(i) == current;
    let played = current.is_some_and(|c| i < c);
    let tw = area.width.saturating_sub(8) as usize;
    let style = if playing {
      t.accent().add_modifier(Modifier::BOLD)
    } else if played {
      t.faint()
    } else if selected {
      t.title()
    } else {
      t.text()
    };
    if playing {
      put(buf, area.x + 5, y, "▶", t.accent());
    }
    // La elegida deja lugar a la derecha para sus botones.
    let tw = if selected { tw.saturating_sub(5) } else { tw };
    // Solo se anima el titulo de la que suena: con listas enormes, todas
    // moviendose cansan la vista. Las demas se cortan.
    if playing {
      putm(buf, app, area.x + 7, y, track_title(track), tw, style);
    } else {
      putn(buf, area.x + 7, y, track_title(track), tw, style);
    }
    putn(buf, area.x + 7, y + 1, track["artist"].as_str().unwrap_or(""), tw, t.faint());
    hit(Rect::new(area.x, y, area.width, 2), Hit::QueueRow(i));
    // Botones de la elegida, para el mouse (las teclas estan en la lista de
    // atajos de Ctrl+P): agregar a una playlist y quitar.
    if selected {
      use crate::keys::Action as A;
      let bx = area.x + area.width.saturating_sub(4);
      put(buf, bx, y + 1, "+", t.text());
      hit(Rect::new(bx, y + 1, 1, 1), Hit::Act(A::QueueAddToPlaylist));
      if !playing {
        put(buf, bx + 2, y + 1, "✕", t.text());
        hit(Rect::new(bx + 2, y + 1, 1, 1), Hit::Act(A::QueueRemove));
      }
    }
  }
}

/// Controles de reproduccion. Compactos cuando el espacio no alcanza.
fn controls(app: &App, compact: bool, repeat_count: bool) -> Line<'static> {
  let t = &app.theme;
  let on = |b: bool| if b { t.accent() } else { t.faint() };
  let shuffle = app.player["shuffle"].as_bool().unwrap_or(false);
  let repeat = app.player["repeat"].as_str().unwrap_or("off");
  let play = if app.playing() { I_PAUSE } else { I_PLAY };
  let gap = if compact { "   " } else { "      " };
  let one = if repeat_count && repeat == "track" { "1" } else { "" };
  Line::from(vec![
    Span::styled(format!("{I_SHUFFLE}{gap}"), on(shuffle)),
    Span::styled(format!("{I_PREV}{gap}"), t.text()),
    Span::styled(format!("  {play}  "), Style::new().fg(t.on_accent).bg(t.control)),
    Span::styled(format!("{gap}{I_NEXT}{gap}"), t.text()),
    Span::styled(format!("{I_REPEAT}{one}"), on(repeat != "off")),
  ])
}

/// Titulo de la pista, o el nombre del archivo si no tiene etiqueta.
pub fn track_title(track: &serde_json::Value) -> String {
  match track["title"].as_str().filter(|t| !t.is_empty()) {
    Some(t) => t.to_string(),
    None => {
      let uri = track["uri"].as_str().unwrap_or("");
      let name = uri.rsplit('/').next().unwrap_or(uri);
      percent_decode(name)
    }
  }
}

/// Decodifica los `%XX` de una URI (UTF-8). Lo que no es valido queda igual.
fn percent_decode(s: &str) -> String {
  let b = s.as_bytes();
  let mut out = Vec::with_capacity(b.len());
  let mut i = 0;
  while i < b.len() {
    let hex = |c: u8| (c as char).to_digit(16);
    if b[i] == b'%'
      && i + 2 < b.len()
      && let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2]))
    {
      out.push((h * 16 + l) as u8);
      i += 3;
      continue;
    }
    out.push(b[i]);
    i += 1;
  }
  String::from_utf8(out).unwrap_or_else(|_| s.to_string())
}


/// Tres lineas alrededor de la actual (en Reproduciendo). Antes de la
/// primera linea se anticipan las que vienen, sin marcar ninguna.
fn lyrics_preview(buf: &mut Buffer, app: &App, x: u16, y: u16, w: u16) {
  let t = &app.theme;
  let Some(lines) = app.lyrics["lines"].as_array() else { return };
  let text = |i: usize| lines.get(i).and_then(|l| l["text"].as_str()).unwrap_or("").to_string();
  let Some(cur) = app.lyrics_line() else {
    putn(buf, x + 2, y + 1, text(0), w as usize, t.faint());
    putn(buf, x + 2, y + 2, text(1), w as usize, t.faint());
    return;
  };
  if cur > 0 {
    putn(buf, x + 2, y, text(cur - 1), w as usize, t.faint());
  }
  putn(buf, x, y + 1, format!("▶ {}", text(cur)), w as usize, t.title());
  // Anterior y siguiente del mismo tono tenue: la que se canta pesa mas.
  putn(buf, x + 2, y + 2, text(cur + 1), w as usize, t.faint());
}

/// Linea actual con la palabra que suena resaltada.
fn sung_line(app: &App, line: &serde_json::Value, pos: u64) -> Line<'static> {
  let t = &app.theme;
  let bold = Modifier::BOLD;
  let Some(words) = line["words"].as_array().filter(|w| !w.is_empty()) else {
    return Line::styled(line["text"].as_str().unwrap_or("").to_string(), t.title());
  };
  Line::from(
    words
      .iter()
      .map(|w| {
        let text = w["text"].as_str().unwrap_or("").to_string();
        let start = w["start_ms"].as_u64().unwrap_or(0);
        let end = w["end_ms"].as_u64().unwrap_or(u64::MAX);
        let style = if pos >= end {
          t.title()
        } else if pos >= start {
          Style::new().fg(t.accent).add_modifier(bold | Modifier::UNDERLINED)
        } else {
          Style::new().fg(app.theme.upcoming()).add_modifier(bold)
        };
        Span::styled(text, style)
      })
      .collect::<Vec<_>>(),
  )
}

/// Subtitulo del modo karaoke que se pinta al cantarse, con los colores del
/// relleno de la linea principal (cantado y sin cantar). La palabra que suena
/// se llena letra por letra segun el tiempo que lleva.
fn sung_subtitle(app: &App, words: &[serde_json::Value], pos: u64) -> Line<'static> {
  let t = &app.theme;
  let italic = Modifier::ITALIC;
  let (sung, rest) = (t.karaoke_sung(), t.karaoke_unsung());
  let sung = Style::new().fg(sung).add_modifier(italic);
  let left = Style::new().fg(rest).add_modifier(italic);
  let mut spans = Vec::new();
  for w in words {
    let text = w["text"].as_str().unwrap_or("");
    let start = w["start_ms"].as_u64().unwrap_or(0);
    let end = w["end_ms"].as_u64().unwrap_or(start).max(start);
    if pos >= end {
      spans.push(Span::styled(text.to_string(), sung));
    } else if pos <= start {
      spans.push(Span::styled(text.to_string(), left));
    } else {
      // Solo cuentan las letras visibles: el espacio final no se "canta".
      let visible = text.trim_end().chars().count() as u64;
      let done = (visible * (pos - start) / (end - start).max(1)) as usize;
      let cut = text.char_indices().nth(done).map_or(text.len(), |(b, _)| b);
      spans.push(Span::styled(text[..cut].to_string(), sung));
      spans.push(Span::styled(text[cut..].to_string(), left));
    }
  }
  Line::from(spans)
}

/// Letras (maqueta 2-letras).
fn lyrics(f: &mut RFrame, app: &App, area: Rect) {
  let t = &app.theme;
  let track = &app.player["track"];
  if !track.is_object() {
    center(f, area.y + area.height / 3, Line::styled(app.t("now-nothing"), t.title()));
    return;
  }
  draw_cover(f, app, Rect::new(area.x + 4, area.y + 1, 8, 4), app.player["track"]["uri"].as_str());
  let buf = f.buffer_mut();
  put(buf, area.x + 14, area.y + 2, track_title(track), t.title());
  put(buf, area.x + 14, area.y + 3, track["artist"].as_str().unwrap_or(""), t.dim());

  // Opciones de la letra, arriba a la derecha, como en Reproduciendo: cada
  // una con su tecla en un recuadro, y todo clickeable.
  use crate::keys::Action as A;
  // La tecla que muestra cada opcion es la configurada en ese momento.
  let cap = |a: A| action_keycap(app, a);
  let gap = || (Span::raw("        "), None);
  // Etiqueta clara y valor tenue: se lee que es cada cosa.
  let label = |s: &str, a: A| (Span::styled(format!("{s}: "), t.text()), Some(a));
  let value = |s: String, a: Option<A>| (Span::styled(format!("{s}  "), t.faint()), a);
  // La traduccion que se muestra (el subtitulo romanizado no cuenta).
  let shown = app.lyrics_secondary.iter().find(|id| app.lyrics_layers.iter().any(|l| l["id"] == id.as_str() && l["kind"] == "translation"));
  let translation = match shown {
    Some(id) => app.lyrics_layers.iter().find(|l| l["id"] == id.as_str()).and_then(|l| l["language"].as_str()).unwrap_or(id).to_string(),
    None => app.t("lyrics-off"),
  };
  let offset = app.lyrics["user_offset_ms"].as_i64().unwrap_or(0);
  // El modo elegido; si se pidio karaoke y la terminal no puede, se avisa.
  let mode = match app.lyrics_mode {
    crate::config::LyricsMode::Classic => app.t("lyrics-mode-classic"),
    crate::config::LyricsMode::Karaoke if app.karaoke_on() || !app.images => app.t("lyrics-mode-karaoke"),
    crate::config::LyricsMode::Karaoke => app.t("lyrics-mode-karaoke-unavailable"),
  };
  let rows: [Vec<(Span, Option<A>)>; 2] = [
    vec![
      // Hay una sola romanizacion por cancion: solo se dice si se muestra.
      label(&app.t("lyrics-romanization"), A::LyricsLayer),
      value(app.t(if app.romanized_subtitle { "lyrics-yes" } else { "lyrics-off" }), Some(A::LyricsLayer)),
      (cap(A::LyricsLayer), Some(A::LyricsLayer)),
      gap(),
      label(&app.t("lyrics-translation"), A::LyricsTranslation),
      value(translation, Some(A::LyricsTranslation)),
      (cap(A::LyricsTranslation), Some(A::LyricsTranslation)),
    ],
    vec![
      (Span::styled(format!("{}: ", app.t("lyrics-offset")), t.text()), None),
      value(format!("{offset} ms"), None),
      (cap(A::LyricsOffsetDown), Some(A::LyricsOffsetDown)),
      (Span::raw(" "), None),
      (cap(A::LyricsOffsetUp), Some(A::LyricsOffsetUp)),
      gap(),
      label(&app.t("lyrics-mode"), A::LyricsMode),
      value(mode, Some(A::LyricsMode)),
      (cap(A::LyricsMode), Some(A::LyricsMode)),
    ],
  ];
  let buf = f.buffer_mut();
  for (k, row) in rows.into_iter().enumerate() {
    let line = Line::from(row.iter().map(|(s, _)| s.clone()).collect::<Vec<_>>());
    // Una fila en blanco entre las dos, a la altura de la caratula.
    let y = area.y + 1 + 2 * k as u16;
    let mut x = area.x + area.width.saturating_sub(line.width() as u16 + 4);
    put_line(buf, x, y, &line, area.width);
    for (span, key) in &row {
      let w = span.width() as u16;
      if let Some(a) = key {
        hit(Rect::new(x, y, w, 1), Hit::Act(*a));
      }
      x += w;
    }
  }

  let bottom = 8;
  let lines_area = Rect::new(area.x, area.y + 6, area.width, area.height.saturating_sub(6 + bottom));
  let lines = app.lyrics["lines"].as_array();
  match lines {
    None if !app.lyrics_loaded => center(f, lines_area.y + lines_area.height / 2, Line::styled(app.t("lyrics-loading"), t.faint())),
    None => {
      center(f, lines_area.y + lines_area.height / 2 - 1, Line::styled(app.t("lyrics-none"), t.title()));
      center(f, lines_area.y + lines_area.height / 2 + 1, Line::styled(app.t("lyrics-none-hint"), t.faint()));
    }
    Some(lines) => {
      let pos = app.position_ms();
      let cur = app.lyrics_line();
      // En modo karaoke la linea actual es una imagen de `size` filas.
      // Con un popup abierto la linea va como texto: la imagen va encima del
      // texto y lo taparia.
      let karaoke_view = app.karaoke_on() && !app.popup_open();
      let karaoke = karaoke_view && cur.is_some();
      // Antes de la primera linea (la introduccion) el lugar del karaoke
      // queda vacio y la primera espera debajo, como las que vienen.
      let waiting = karaoke_view && cur.is_none();
      let size = app.config.lyrics.size;
      let big = if karaoke_view { size + 2 } else { 4 };
      // La linea actual va en el centro de la vista; las otras, hacia
      // arriba y hacia abajo, las que entren.
      let anchor = cur.unwrap_or(0);
      let secondary = app.lyrics_secondary.iter().filter(|id| secondary_text(app, &lines[anchor], id, true).is_some()).count() as u16;
      let block = if karaoke_view { size } else { 1 } + secondary;
      let bottom = lines_area.y + lines_area.height;
      let middle = lines_area.y + lines_area.height / 2;
      // Dos filas por encima del centro: abajo estan el espectro y el
      // progreso, y la ultima linea no queda pegada al espectro.
      let y_cur = middle.saturating_sub(block / 2 + 2).max(lines_area.y);
      let before = (app.config.lyrics.lines_before as usize).min(anchor);
      let after = app.config.lyrics.lines_after as usize;
      let mut slots: Vec<(usize, u16)> = Vec::new();
      for k in (1..=before).rev() {
        if let Some(y) = y_cur.checked_sub(4 * k as u16).filter(|y| *y >= lines_area.y) {
          slots.push((anchor - k, y));
        }
      }
      if !waiting {
        slots.push((anchor, y_cur));
      }
      // Esperando, la primera linea ocupa el primer lugar de abajo.
      let first_below = if waiting { 0 } else { anchor + 1 };
      // Los subtitulos de la linea actual empujan las de abajo, con una fila
      // libre extra, para que no queden pegados a la siguiente (aunque entre
      // una linea menos).
      let pushed = if waiting || secondary == 0 { 0 } else { secondary + 1 };
      for k in 0..after {
        let y = y_cur + big + pushed + 4 * k as u16;
        if first_below + k < lines.len() && y < bottom {
          slots.push((first_below + k, y));
        }
      }
      for (i, y) in slots {
        let line = &lines[i];
        let mut below = y + 1;
        let mut width: u16;
        if karaoke && cur == Some(i) {
          let next = lines.get(i + 1).and_then(|l| l["start_ms"].as_u64());
          let area = Rect::new(lines_area.x, y, lines_area.width, size.min(bottom.saturating_sub(y)));
          // Las celdas quedan con el fondo del tema: la imagen va encima, y
          // si por un instante falta (al cambiar de linea o de tamano) no se
          // ve el fondo de la terminal.
          if let Some((words, times)) = crate::karaoke::line_words(line, next) {
            let colors = crate::karaoke::Colors { background: rgb(t.bg), unsung: rgb(t.karaoke_unsung()), sung: rgb(t.karaoke_sung()) };
            KARAOKE.with(|k| *k.borrow_mut() = Some(crate::karaoke::Slot { area, words, times, colors }));
          }
          below = y + area.height;
          width = lines_area.width;
        } else {
          // En karaoke las otras lineas van mas tenues: la que se canta
          // es la que se lee.
          let (past, next) = if karaoke {
            (crate::theme::lerp(t.faint, t.bg, 0.45), crate::theme::lerp(t.upcoming(), t.bg, 0.35))
          } else {
            (t.faint, t.upcoming())
          };
          let text = line["text"].as_str().unwrap_or("").to_string();
          let main = match cur {
            Some(c) if i == c => sung_line(app, line, pos),
            Some(c) if i < c => Line::styled(text, Style::new().fg(past)),
            _ => Line::styled(text, Style::new().fg(next).add_modifier(Modifier::BOLD)),
          };
          width = main.width() as u16;
          center(f, y, main);
        }
        let mut rows = below - y;
        let mut k = 0;
        for id in &app.lyrics_secondary {
          let Some(tr) = secondary_text(app, line, id, cur == Some(i)) else { continue };
          let color = if cur == Some(i) { t.dim } else { t.upcoming_secondary() };
          let romanized = app.layer_is_romanized(id);
          // En karaoke el subtitulo romanizado de la linea actual se va
          // pintando como se canta (si trae tiempos por palabra); en clasico
          // va quieto y entre parentesis: las animaciones son del karaoke.
          let animated = line["secondary_words"][id.as_str()].as_array().filter(|w| app.karaoke_on() && cur == Some(i) && !w.is_empty());
          let tr = match animated {
            Some(words) => sung_subtitle(app, words, pos),
            None if romanized => Line::styled(format!("({tr})"), Style::new().fg(color).add_modifier(Modifier::ITALIC)),
            None => Line::styled(tr.to_string(), Style::new().fg(color).add_modifier(Modifier::ITALIC)),
          };
          width = width.max(tr.width() as u16);
          center(f, below + k as u16, tr);
          rows = rows.max(below + k as u16 + 1 - y);
          k += 1;
        }
        // El parrafo entero (linea y traducciones) salta a su inicio.
        if let Some(ms) = line["start_ms"].as_u64() {
          let w = width.min(lines_area.width);
          let x = lines_area.x + (lines_area.width - w) / 2;
          hit(Rect::new(x, y, w, rows.min(bottom.saturating_sub(y))), Hit::LyricLine(ms));
        }
      }
    }
  }

  // Espectro, progreso y controles abajo.
  let buf = f.buffer_mut();
  spectrum(buf, t, Rect::new(area.x + 2, area.y + area.height - bottom, area.width.saturating_sub(4), 3), &app.viz);
  let pw = area.width.saturating_sub(60).max(40).min(area.width);
  progress(buf, t, area.x + (area.width - pw) / 2, area.y + area.height - 4, pw, app.position_ms(), track["duration_ms"].as_u64());
  let play = if app.playing() { I_PAUSE } else { I_PLAY };
  let controls = Line::from(vec![
    Span::styled(format!("{I_PREV}      "), t.text()),
    Span::styled(format!("  {play}  "), Style::new().fg(t.on_accent).bg(t.control)),
    Span::styled(format!("      {I_NEXT}"), t.text()),
  ]);
  let cw = controls.width() as u16;
  {
    use crate::keys::Action as A;
    span_hits(area.x + area.width.saturating_sub(cw) / 2, area.y + area.height - 2, &controls, &[Some(A::Previous), Some(A::Toggle), Some(A::Next)]);
  }
  center(f, area.y + area.height - 2, controls);
  let end = area.x + (area.width + cw) / 2;
  status_right(f.buffer_mut(), app, area, area.y + area.height - 2, end);
}

const I_LIBRARY: &str = "\u{f02d}";
pub const I_HEART: &str = "\u{f004}";
pub const I_HEART_EMPTY: &str = "\u{f08a}";
const I_FOLDER: &str = "\u{f07b}";
const I_HEADPHONES: &str = "\u{f025}";
const I_DEVICE: &str = "\u{f108}";
const I_SEARCH: &str = "\u{f002}";
const I_CLOCK: &str = "\u{f017}";
const I_WARNING: &str = "\u{f071}";

/// Columna de playlists (izquierda en Biblioteca y Buscar).
fn playlists_column(buf: &mut Buffer, app: &App, area: Rect) -> Vec<(Rect, Option<String>)> {
  let t = &app.theme;
  let x = area.x + 2;
  put(buf, x, area.y, format!("{I_LIBRARY}  {}", app.t("library-title")), t.title());
  if app.tab == Tab::Library {
    view_chips(buf, app, x, area.y + 2, area.width.saturating_sub(3));
    if app.naming.as_ref().is_some_and(|(_, f)| *f != crate::app::NameFor::Add) {
      name_field(buf, app, x, area.y + 4, area.width.saturating_sub(3));
      return Vec::new();
    }
  } else {
    put(buf, x, area.y + 2, format!(" {} ", app.t("library-playlists-chip")), Style::new().fg(t.on_accent).bg(t.accent));
  }
  let mut slots = Vec::new();
  let focused = app.lib_focus == crate::app::LibFocus::Playlists && app.tab == Tab::Library;
  // Arbol de grupos y playlists, con desplazamiento si no entra.
  let rows = (area.height.saturating_sub(4) / 4).max(1) as usize;
  let first = app.lib_cursor.saturating_sub(rows.saturating_sub(1));
  if app.tab == Tab::Library {
    hit(Rect::new(area.x, area.y + 4, area.width, area.height.saturating_sub(4)), Hit::LibSideArea);
  }
  for (slot, i) in (first..app.side.len()).take(rows).enumerate() {
    let row = &app.side[i];
    let y = area.y + 4 + slot as u16 * 4;
    if app.tab == Tab::Library {
      hit(Rect::new(area.x, y, area.width, 3), Hit::LibSide(i));
    }
    if y + 3 > area.y + area.height {
      break;
    }
    let sel = i == app.lib_cursor && app.tab == Tab::Library;
    if sel {
      buf.set_style(Rect::new(area.x, y, area.width, 3), Style::new().bg(t.row));
      if focused {
        for dy in 0..3 {
          put(buf, area.x, y + dy, "▌", t.accent());
        }
      }
    }
    let indent = (row.depth as u16 * 2).min(area.width / 3);
    let rx = x + indent;
    let w = area.width.saturating_sub(11 + indent) as usize;
    let moving = app.moving.as_ref() == Some(&row.kind);
    let style = if moving { t.dim() } else if sel { t.accent().add_modifier(Modifier::BOLD) } else { t.text() };
    match &row.kind {
      crate::app::SideKind::Group(uid, open) => {
        put(buf, rx + 1, y + 1, if *open { "▾" } else { "▸" }, t.faint());
        put(buf, rx + 3, y + 1, "🗀", t.faint());
        putn(buf, rx + 8, y, &row.label, w, style);
        let count = app.groups.iter().filter(|g| g["parent"] == uid.as_str()).count()
          + app.playlists.iter().filter(|p| p["group"] == uid.as_str()).count();
        putn(buf, rx + 8, y + 1, app.tf("group-count", &[("count", count.into())]), w, t.faint());
      }
      crate::app::SideKind::Playlist(pi) => {
        let p = &app.playlists[*pi];
        let name = p["name"].as_str().unwrap_or("");
        let art = p["image"]
          .as_str()
          .map(|path| format!("{}{path}#{}", crate::covers::LOCAL_IMAGE, p["changed_at"].as_i64().unwrap_or(0)))
          .or_else(|| playlist_cover(app, name));
        slots.push((Rect::new(rx, y, 6, 3), art));
        putn(buf, rx + 8, y, name, w, style);
        let count = p["count"].as_u64().unwrap_or(0);
        putn(buf, rx + 8, y + 1, app.tf("track-count", &[("count", count.into())]), w, t.faint());
      }
    }
    if moving {
      putn(buf, rx + 8, y + 2, app.t("library-moving"), w, t.accent());
    }
  }
  if app.playlists.is_empty() {
    put(buf, x, area.y + 5, app.t(if app.playlists_loaded { "library-no-playlists" } else { "loading" }), t.faint());
    if app.playlists_loaded && app.tab == Tab::Library {
      put(buf, x, area.y + 6, app.t("library-create-hint"), t.faint());
    }
  }
  slots
}

/// Columna derecha: lo que suena (como el panel de la opcion A).
fn now_column(f: &mut RFrame, app: &App, area: Rect) {
  let t = &app.theme;
  let track = &app.player["track"];
  let x = area.x + 1;
  let w = area.width.saturating_sub(2);
  put(f.buffer_mut(), x, area.y, app.t("now-playing-heading"), t.faint());
  if !track.is_object() {
    put(f.buffer_mut(), x, area.y + 2, app.t("now-nothing"), t.dim());
    return;
  }
  let side = w * 10 / 22 + 1;
  draw_cover(f, app, Rect::new(x, area.y + 2, w, side), app.player["track"]["uri"].as_str());
  let buf = f.buffer_mut();
  let y = area.y + 3 + side;
  putn(buf, x, y, track_title(track), w as usize, t.title());
  putn(buf, x, y + 1, track["artist"].as_str().unwrap_or(""), w as usize, t.dim());
  lyrics_preview(buf, app, x, y + 3, w);
  if let Some(next) = app.next_track() {
    put(buf, x, y + 8, app.t("now-up-next"), t.faint());
    putn(buf, x, y + 10, track_title(next), w as usize, t.text());
    putn(buf, x, y + 11, next["artist"].as_str().unwrap_or(""), w as usize, t.faint());
  }
}

/// Primera tecla configurada para una accion (para mostrarla).
/// Tecla en un recuadro, como en Reproduciendo y Letras.
pub fn keycap(t: &crate::theme::Theme, label: &str) -> Span<'static> {
  Span::styled(format!(" {label} "), Style::new().fg(t.fg).bg(t.raised))
}

/// La tecla configurada de una accion, en su recuadro. Sale de la
/// configuracion actual: si se cambia `[keys]`, cambia lo que se ve.
pub fn action_keycap(app: &App, action: crate::keys::Action) -> Span<'static> {
  keycap(&app.theme, &key_label(app, action))
}

fn key_label(app: &App, action: crate::keys::Action) -> String {
  app.config.keys.keys(action).first().map(|k| k.label_in(&app.i18n)).unwrap_or_else(|| "—".into())
}

/// Estado del reproductor activo, para todas las vistas: volumen, salida y
/// favorito.
fn player_status(app: &App) -> Line<'static> {
  let t = &app.theme;
  let muted = app.player["muted"].as_bool().unwrap_or(false);
  let vol = (app.player["volume"].as_f64().unwrap_or(1.0) * 100.0).round();
  let mut spans = vec![Span::styled(format!("{} {:>4}", if muted { I_MUTE } else { I_VOLUME }, format!("{vol}%")), t.faint())];
  {
    let name = app.output_label();
    let icon = if app.output_active.as_deref().is_some_and(|o| o.starts_with("bluez")) { I_HEADPHONES } else { I_DEVICE };
    spans.push(Span::styled(format!("   {icon} {name}"), t.faint()));
  }
  if app.player["track"].is_object() {
    let fav = app.now_favorite == Some(true);
    spans.push(Span::styled(format!("   {}", if fav { I_HEART } else { I_HEART_EMPTY }), if fav { t.accent() } else { t.faint() }));
  }
  Line::from(spans)
}

/// Pone el estado del reproductor a la derecha de `y`, si entra antes de
/// `limit` (la columna donde termina lo que ya esta en esa fila).
fn status_right(buf: &mut Buffer, app: &App, area: Rect, y: u16, limit: u16) {
  let status = player_status(app);
  let w = status.width() as u16;
  let x = (area.x + area.width).saturating_sub(w + 2);
  if x > limit + 2 {
    put_line(buf, x, y, &status, w);
    // Volumen: silenciar; salida: elegir otra; corazon: favorito.
    use crate::keys::Action as A;
    span_hits(x, y, &status, &[Some(A::Mute), Some(A::Devices), Some(A::Favorite)]);
  }
}

/// Barra de reproduccion de abajo, en las vistas de navegacion.
fn player_bar(f: &mut RFrame, app: &App, area: Rect) {
  let t = &app.theme;
  let track = &app.player["track"];
  if track.is_object() {
    draw_cover(f, app, Rect::new(area.x + 2, area.y, 6, 3), app.player["track"]["uri"].as_str());
  }
  let buf = f.buffer_mut();
  let mut controls = controls(app, false, false);
  if area.width < 110 {
    controls = self::controls(app, true, false);
  }
  let cx = area.x + area.width / 2;
  let start = cx.saturating_sub(controls.width() as u16 / 2);
  if track.is_object() {
    // El titulo termina antes de los controles.
    let tw = start.saturating_sub(area.x + 12).min(40) as usize;
    putm(buf, app, area.x + 10, area.y, track_title(track), tw, t.title());
    putm(buf, app, area.x + 10, area.y + 1, track["artist"].as_str().unwrap_or(""), tw, t.dim());
  }
  put_line(buf, start, area.y, &controls, area.width);
  span_hits(start, area.y, &controls, &CONTROL_ACTIONS);
  // Volumen, salida y favorito a la derecha (o en la fila de abajo si no
  // entran al lado de los controles).
  let end = start + controls.width() as u16;
  let status_w = player_status(app).width() as u16;
  if (area.x + area.width).saturating_sub(status_w + 2) > end + 2 {
    status_right(buf, app, area, area.y, end);
  } else {
    status_right(buf, app, area, area.y + 1, area.x + area.width / 2);
  }
  let pw = 70.min(area.width.saturating_sub(70)).max(controls.width() as u16 + 12);
  progress(buf, t, cx.saturating_sub(pw / 2), area.y + 2, pw, app.position_ms(), track["duration_ms"].as_u64());
}

fn fmt_total(app: &App, ms: u64) -> String {
  let min = ms / 60_000;
  if min >= 60 {
    app.tf("duration-hours-minutes", &[("hours", (min / 60).into()), ("minutes", (min % 60).into())])
  } else {
    app.tf("duration-minutes", &[("minutes", min.into())])
  }
}

/// Vistas de Biblioteca como pestanas chicas (h / l). Si no entran todas,
/// se muestran las que rodean a la elegida, con flechas que avisan que hay
/// mas y la posicion ("1/7").
fn view_chips(buf: &mut Buffer, app: &App, x: u16, y: u16, w: u16) {
  let t = &app.theme;
  let views = crate::app::LibView::ALL;
  let at = views.iter().position(|v| *v == app.lib_view).unwrap_or(0);
  let pos = format!("{}/{}", at + 1, views.len());
  // Lugar para "‹ ", " ›" y la posicion.
  let room = w.saturating_sub(pos.width() as u16 + 5);
  let width = |from: usize, to: usize| views[from..=to].iter().map(|v| app.t(v.label_key()).width() as u16 + 3).sum::<u16>();
  let mut first = 0;
  while first < at && width(first, at) > room {
    first += 1;
  }
  let mut cx = x;
  let n = views.len();
  if first > 0 {
    put(buf, cx, y, "‹", t.accent());
    hit(Rect::new(cx, y, 1, 1), Hit::LibView(views[(at + n - 1) % n]));
  }
  cx += 2;
  let mut last = first;
  for (i, v) in views.iter().enumerate().skip(first) {
    let label = format!(" {} ", app.t(v.label_key()));
    let lw = label.width() as u16;
    if cx + lw > x + room + 2 {
      break;
    }
    let style = if *v == app.lib_view { Style::new().fg(t.on_accent).bg(t.accent) } else { t.dim() };
    put(buf, cx, y, &label, style);
    hit(Rect::new(cx, y, lw, 1), Hit::LibView(*v));
    cx += lw + 1;
    last = i;
  }
  if last + 1 < views.len() {
    put(buf, cx, y, "›", t.accent());
    hit(Rect::new(cx, y, 1, 1), Hit::LibView(views[(at + 1) % n]));
  }
  put(buf, x + w.saturating_sub(pos.width() as u16), y, &pos, t.faint());
  put(buf, x + 2, y + 1, app.t("library-switch-view"), t.faint());
}

/// Campo para escribir el nombre de una playlist nueva.
fn name_field(buf: &mut Buffer, app: &App, x: u16, y: u16, w: u16) {
  let t = &app.theme;
  let Some((name, what)) = &app.naming else { return };
  let label = match what {
    crate::app::NameFor::Group(_) => "group-new-name",
    crate::app::NameFor::Image(_) => "playlist-image-path",
    _ => "playlist-new-name",
  };
  put(buf, x, y, app.t(label), t.faint());
  buf.set_style(Rect::new(x, y + 1, w, 1), Style::new().bg(t.raised));
  putn(buf, x + 1, y + 1, format!("{name}▏"), w.saturating_sub(2) as usize, t.title());
  put(buf, x, y + 2, app.t("playlist-new-hints"), t.faint());
}

/// Columna de grupos (artistas, albumes, carpetas, anos, generos).
fn groups_column(buf: &mut Buffer, app: &App, area: Rect) {
  let t = &app.theme;
  let x = area.x + 2;
  put(buf, x, area.y, format!("{I_LIBRARY}  {}", app.t("library-title")), t.title());
  view_chips(buf, app, x, area.y + 2, area.width.saturating_sub(3));
  let focused = app.lib_focus == crate::app::LibFocus::Playlists;
  hit(Rect::new(area.x, area.y + 4, area.width, area.height.saturating_sub(4)), Hit::LibSideArea);
  if app.lib_view == crate::app::LibView::All {
    put(buf, x, area.y + 4, app.tf("track-count", &[("count", app.lib_total.into())]), t.dim());
    return;
  }
  let rows = area.height.saturating_sub(4) / 2;
  let first = app.lib_cursor.saturating_sub((rows as usize).saturating_sub(1));
  for (slot, i) in (first..app.lib_groups.len()).take(rows as usize).enumerate() {
    let g = &app.lib_groups[i];
    let y = area.y + 4 + slot as u16 * 2;
    hit(Rect::new(area.x, y, area.width, 2), Hit::LibSide(i));
    if i == app.lib_cursor {
      buf.set_style(Rect::new(area.x, y, area.width, 2), Style::new().bg(t.row));
      if focused {
        put(buf, area.x, y, "▌", t.accent());
        put(buf, area.x, y + 1, "▌", t.accent());
      }
    }
    let name = g["name"].as_str().map(|n| {
      // Las carpetas se muestran por su ultimo tramo.
      if app.lib_view == crate::app::LibView::Folders { n.rsplit('/').next().unwrap_or(n).to_string() } else { n.to_string() }
    });
    let w = area.width.saturating_sub(3) as usize;
    match name {
      Some(n) => putn(buf, x, y, n, w, t.text()),
      None => putn(buf, x, y, app.t("library-unknown"), w, t.faint()),
    }
    let count = g["count"].as_u64().unwrap_or(0);
    put(buf, x, y + 1, app.tf("track-count", &[("count", count.into())]), t.faint());
  }
}

/// Tabla de canciones en columnas, como en Spotify: #, titulo y artista,
/// album, ano y duracion. Devuelve los lugares de las caratulas.
fn track_table(buf: &mut Buffer, app: &App, area: Rect, rows_src: &[serde_json::Value]) -> Vec<(Rect, Option<String>)> {
  let t = &app.theme;
  let wide = area.width >= 70;
  let dur_x = area.x + area.width.saturating_sub(6);
  let year_x = if wide { dur_x.saturating_sub(7) } else { dur_x };
  let album_x = area.x + area.width * 55 / 100;
  let cols = [area.x + 1, area.x + 5, album_x, year_x, dur_x];
  let mut heads = vec![(cols[0], "#".to_string()), (cols[1], app.t("table-title")), (cols[2], app.t("table-album"))];
  if wide {
    heads.push((cols[3], app.t("table-year")));
  }
  heads.push((cols[4], I_CLOCK.to_string()));
  for (cx, h) in heads {
    put(buf, cx, area.y, h, t.faint());
  }
  // Toda la lista responde a la rueda; las filas, ademas, al clic.
  hit(area, Hit::LibListArea);
  let playing_uri = app.player["track"]["uri"].as_str();
  let rows = (area.height.saturating_sub(2) / 3) as usize;
  let first = app.track_cursor.saturating_sub(rows.saturating_sub(1));
  let mut slots = Vec::new();
  let focus = app.lib_focus == crate::app::LibFocus::Tracks;
  for (slot, i) in (first..rows_src.len()).take(rows).enumerate() {
    let tr = &rows_src[i];
    let ry = area.y + 2 + slot as u16 * 3;
    hit(Rect::new(area.x, ry, area.width, 2), Hit::LibTrack(i));
    let playing = playing_uri.is_some() && tr["uri"].as_str() == playing_uri;
    if focus && i == app.track_cursor {
      buf.set_style(Rect::new(area.x, ry, area.width, 2), Style::new().bg(t.row));
      put(buf, area.x, ry, "▌", t.accent());
      put(buf, area.x, ry + 1, "▌", t.accent());
    }
    put(buf, cols[0], ry, if playing { "▶".to_string() } else { (i + 1).to_string() }, if playing { t.accent() } else { t.faint() });
    slots.push((Rect::new(cols[1], ry, 4, 2), tr["uri"].as_str().map(str::to_string)));
    let tw = cols[2].saturating_sub(cols[1] + 7) as usize;
    // Solo la fila elegida se desplaza: una lista entera en movimiento cansa.
    let style = if playing { t.accent().add_modifier(Modifier::BOLD) } else { t.text() };
    let (title, artist) = (track_title(tr), tr["artist"].as_str().unwrap_or("").to_string());
    if focus && i == app.track_cursor {
      putm(buf, app, cols[1] + 6, ry, title, tw, style);
      putm(buf, app, cols[1] + 6, ry + 1, artist, tw, t.faint());
    } else {
      putn(buf, cols[1] + 6, ry, title, tw, style);
      putn(buf, cols[1] + 6, ry + 1, artist, tw, t.faint());
    }
    putn(buf, cols[2], ry, tr["album"].as_str().unwrap_or(""), cols[3].saturating_sub(cols[2] + 2) as usize, t.dim());
    if wide && let Some(y) = tr["year"].as_u64() {
      put(buf, cols[3], ry, y.to_string(), t.faint());
    }
    put(buf, cols[4], ry, tr["duration_ms"].as_u64().map(fmt_ms).unwrap_or_default(), t.faint());
  }
  slots
}

/// Biblioteca en las vistas de canciones y grupos.
fn library_browse(f: &mut RFrame, app: &App, body: Rect) {
  let t = &app.theme;
  let side_w = if body.width < 130 { (body.width / 3).clamp(18, 34) } else { 34 };
  groups_column(f.buffer_mut(), app, Rect::new(body.x, body.y, side_w, body.height));
  let center = Rect::new(body.x + side_w + 3, body.y, body.width.saturating_sub(side_w + 4), body.height);
  let buf = f.buffer_mut();
  let title = match app.lib_view {
    crate::app::LibView::All => app.t("library-all-songs"),
    _ => app
      .lib_groups
      .get(app.lib_cursor)
      .map(|g| g["name"].as_str().map(str::to_string).unwrap_or_else(|| app.t("library-unknown")))
      .unwrap_or_default(),
  };
  putn(buf, center.x, center.y + 1, &title, center.width as usize, t.title());
  put(buf, center.x, center.y + 2, "▔".repeat(title.width().min(center.width as usize)), t.accent());
  let n = app.lib_total;
  let total: u64 = app.lib_tracks.iter().filter_map(|t| t["duration_ms"].as_u64()).sum();
  put(buf, center.x, center.y + 3, format!("{} · {}", app.tf("track-count", &[("count", n.into())]), fmt_total(app, total)), t.dim());
  putn(buf, center.x, center.y + 4, app.t("library-hints"), center.width as usize, t.faint());
  let table = Rect::new(center.x, center.y + 6, center.width, center.height.saturating_sub(6));
  let slots = track_table(buf, app, table, &app.lib_tracks);
  for (s, uri) in slots {
    draw_cover(f, app, s, uri.as_deref());
  }
}

/// Biblioteca: playlists, la playlist abierta y lo que suena (maqueta
/// 4-biblioteca-playlist).
fn library(f: &mut RFrame, app: &App, area: Rect) {
  let t = &app.theme;
  let body = Rect::new(area.x, area.y + 1, area.width, area.height.saturating_sub(6));
  if app.lib_view != crate::app::LibView::Playlists {
    library_browse(f, app, body);
    player_bar(f, app, Rect::new(area.x, area.y + area.height - 4, area.width, 3));
    return;
  }
  // En paneles angostos (4:3) la columna de lo que suena se oculta (ya esta
  // la barra de abajo) y la de playlists se achica.
  let side_w = if body.width < 130 { (body.width / 3).clamp(18, 34) } else { 34 };
  let slots = playlists_column(f.buffer_mut(), app, Rect::new(body.x, body.y, side_w, body.height));
  for (s, uri) in slots {
    draw_cover(f, app, s, uri.as_deref());
  }
  let right_w = if body.width < 130 { 0 } else { 34 };
  let center = Rect::new(body.x + side_w + 3, body.y, body.width.saturating_sub(side_w + 3 + right_w + 3), body.height);
  if right_w > 0 {
    now_column(f, app, Rect::new(body.x + body.width - right_w - 1, body.y, right_w, body.height));
  }
  player_bar(f, app, Rect::new(area.x, area.y + area.height - 4, area.width, 3));

  let Some(name) = app.lib_open.clone() else { return };
  let tracks = app.playlist["tracks"].as_array().cloned().unwrap_or_default();
  // Con poco alto la cabecera se achica para dejar lugar a las canciones.
  let short = center.height < 30;
  let (cw, ch) = if short { (10, 4) } else { (20, 9) };
  draw_cover(f, app, Rect::new(center.x, center.y, cw, ch), tracks.first().and_then(|t| t["uri"].as_str()));
  let buf = f.buffer_mut();
  let x = center.x + cw + 3;
  let w = center.width.saturating_sub(cw + 3);
  let total: u64 = tracks.iter().filter_map(|t| t["duration_ms"].as_u64()).sum();
  let count = format!("{} · {}", app.tf("track-count", &[("count", tracks.len().into())]), fmt_total(app, total));
  let y = if short {
    putn(buf, x, center.y, &name, w as usize, t.title());
    put(buf, x, center.y + 1, "▔".repeat(name.width().min(w as usize)), t.accent());
    put(buf, x, center.y + 2, count, t.dim());
    putn(buf, x, center.y + 3, app.playlist["path"].as_str().unwrap_or(""), w as usize, t.faint());
    center.y + 5
  } else {
    put(buf, x, center.y + 1, app.t("playlist-heading"), t.faint());
    putn(buf, x, center.y + 3, &name, w as usize, t.title());
    put(buf, x, center.y + 4, "▔".repeat(name.width().min(w as usize)), t.accent());
    put(buf, x, center.y + 6, count, t.dim());
    // La ruta la dice el daemon (la carpeta se configura en config.toml).
    putn(buf, x, center.y + 7, app.playlist["path"].as_str().unwrap_or(""), w as usize, t.faint());
    center.y + 11
  };
  put(buf, center.x, y, format!("  {I_PLAY}  "), Style::new().fg(t.on_accent).bg(t.accent).add_modifier(Modifier::BOLD));
  putn(buf, center.x + 9, y, app.t("playlist-hints"), center.width.saturating_sub(9) as usize, t.faint());

  let hy = y + if short { 2 } else { 3 };
  let tracks_src = app.lib_rows().to_vec();
  let cover_slots = track_table(buf, app, Rect::new(center.x, hy, center.width, (center.y + center.height).saturating_sub(hy)), &tracks_src);
  for (s, uri) in cover_slots {
    draw_cover(f, app, s, uri.as_deref());
  }
}

/// Ruta legible de una URI `file://`.
fn uri_path(uri: &str) -> String {
  uri.strip_prefix("file://").unwrap_or(uri).replace("%20", " ").replace("%25", "%")
}

/// Buscar (maqueta 5-buscar).
fn search(f: &mut RFrame, app: &App, area: Rect) {
  let t = &app.theme;
  let body = Rect::new(area.x, area.y + 1, area.width, area.height.saturating_sub(6));
  let slots = playlists_column(f.buffer_mut(), app, Rect::new(body.x, body.y, 34, body.height));
  for (s, uri) in slots {
    draw_cover(f, app, s, uri.as_deref());
  }
  player_bar(f, app, Rect::new(area.x, area.y + area.height - 4, area.width, 3));
  let c = Rect::new(body.x + 37, body.y, body.width.saturating_sub(39), body.height);
  let buf = f.buffer_mut();
  let mut x = c.x;
  for (i, key) in crate::app::SEARCH_FILTERS.iter().enumerate() {
    let name = app.t(key);
    let style = if i == app.search_filter { Style::new().fg(t.on_accent).bg(t.accent) } else { t.faint() };
    put(buf, x, c.y, format!(" {name} "), style);
    hit(Rect::new(x, c.y, name.width() as u16 + 2, 1), Hit::SearchFilter(i));
    x += name.width() as u16 + 3;
  }
  let q = app.search_query.trim();
  let mid = c.y + c.height / 3;
  if q.is_empty() {
    put(buf, c.x, mid, app.t("search-empty"), t.title());
    put(buf, c.x, mid + 2, app.t("search-empty-hint"), t.faint());
    return;
  }
  if !app.search_done {
    put(buf, c.x, mid, app.t("search-searching"), t.faint());
    return;
  }
  let tracks = app.search_tracks();
  let playlists = app.search_playlists();
  if tracks.is_empty() && playlists.is_empty() {
    put(buf, c.x, mid, app.tf("search-no-results", &[("query", q.into())]), t.title());
    put(buf, c.x, mid + 2, app.t("search-no-results-hint"), t.faint());
    return;
  }
  let mut slots = Vec::new();
  let mut y = c.y + 3;
  let files_only = app.search_filter == 3;
  if let (Some(best), false) = (tracks.first(), files_only) {
    // Mejor resultado a la izquierda, canciones a la derecha.
    put(buf, c.x, y, app.t("search-best"), t.faint());
    slots.push((Rect::new(c.x, y + 2, 20, 9), best["uri"].as_str().map(str::to_string)));
    let title = track_title(best);
    putn(buf, c.x, y + 12, &title, 38, t.title());
    put(buf, c.x, y + 13, "▔".repeat(title.width().min(38)), t.accent());
    let what = [best["artist"].as_str(), best["album"].as_str()].into_iter().flatten().collect::<Vec<_>>().join(" · ");
    let song = app.t("search-song");
    let kind = if what.is_empty() { song } else { format!("{song} · {what}") };
    putn(buf, c.x, y + 14, kind, 38, t.dim());
    put(buf, c.x, y + 16, format!("  {I_PLAY}  {}  ", app.t("search-play")), Style::new().fg(t.on_accent).bg(t.accent).add_modifier(Modifier::BOLD));
    let rx = c.x + 44;
    let rw = c.width.saturating_sub(44);
    put(buf, rx, y, app.t("section-songs"), t.faint());
    let rows = 6usize;
    let first = app.search_cursor.saturating_sub(rows - 1);
    for (slot, i) in (first..tracks.len()).take(rows).enumerate() {
      let tr = &tracks[i];
      let ry = y + 2 + slot as u16 * 3;
      hit(Rect::new(rx, ry, rw, 2), Hit::SearchRow(i));
      if !app.search_editing && i == app.search_cursor {
        buf.set_style(Rect::new(rx, ry, rw, 2), Style::new().bg(t.row));
        put(buf, rx, ry, "▌", t.accent());
        put(buf, rx, ry + 1, "▌", t.accent());
      }
      slots.push((Rect::new(rx + 2, ry, 4, 2), tr["uri"].as_str().map(str::to_string)));
      let tw = rw.saturating_sub(16) as usize;
      if !app.search_editing && i == app.search_cursor {
        putm(buf, app, rx + 8, ry, track_title(tr), tw, t.text());
        putm(buf, app, rx + 8, ry + 1, tr["artist"].as_str().unwrap_or(""), tw, t.faint());
      } else {
        putn(buf, rx + 8, ry, track_title(tr), tw, t.text());
        putn(buf, rx + 8, ry + 1, tr["artist"].as_str().unwrap_or(""), tw, t.faint());
      }
      put(buf, rx + rw.saturating_sub(6), ry, tr["duration_ms"].as_u64().map(fmt_ms).unwrap_or_default(), t.faint());
    }
    y += 20;
  }
  if !playlists.is_empty() {
    put(buf, c.x, y, app.t("section-playlists"), t.faint());
    for (i, p) in playlists.iter().take(3).enumerate() {
      put(buf, c.x, y + 1 + i as u16, format!("{I_LIBRARY}  {}", p["name"].as_str().unwrap_or("")), t.text());
    }
    y += 5;
  }
  if !tracks.is_empty() && y + 2 < c.y + c.height {
    put(buf, c.x, y, app.t("search-local"), t.faint());
    let room = (c.y + c.height).saturating_sub(y + 2) as usize;
    for (i, tr) in tracks.iter().take(room).enumerate() {
      let selected = files_only && !app.search_editing && i == app.search_cursor;
      let style = if selected { t.accent() } else { t.dim() };
      let line = Line::from(vec![Span::styled(format!("{I_MUSIC}  "), t.faint()), Span::styled(uri_path(tr["uri"].as_str().unwrap_or("")), style)]);
      put_line(buf, c.x, y + 2 + i as u16, &line, c.width);
      hit(Rect::new(c.x, y + 2 + i as u16, c.width, 1), Hit::SearchRow(i));
    }
  }
  for (s, uri) in slots {
    draw_cover(f, app, s, uri.as_deref());
  }
}

/// Caratula de la playlist en la columna: la de su primera pista, si es la
/// playlist abierta (las demas todavia no se pidieron).
fn playlist_cover(app: &App, name: &str) -> Option<String> {
  if app.lib_open.as_deref() != Some(name) {
    return None;
  }
  app.playlist["tracks"][0]["uri"].as_str().map(str::to_string)
}

thread_local! {
  /// Caratulas del cuadro que se esta dibujando: (celdas, uri, atenuada).
  static SLOTS: RefCell<Vec<(Rect, String, bool)>> = const { RefCell::new(Vec::new()) };
  /// Caratulas que todavia no se pidieron.
  static WANTED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
  /// Caratulas `Stale` dibujadas en este cuadro.
  static RESEND: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
  /// La columna de la cola se vio en el ultimo cuadro (sus teclas solo
  /// valen si se ve).
  static QUEUE_SHOWN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
  /// Lineas que entran en el modal de agregar letra.
  static PASTE_ROOM: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
  /// Linea del karaoke del cuadro que se esta dibujando.
  static KARAOKE: RefCell<Option<crate::karaoke::Slot>> = const { RefCell::new(None) };
  /// Lo clickeable del cuadro que se esta dibujando.
  static HITS: RefCell<Vec<(Rect, Hit)>> = const { RefCell::new(Vec::new()) };
}

/// Registra algo clickeable. Lo que se registra despues queda encima.
fn hit(area: Rect, h: Hit) {
  if area.width > 0 && area.height > 0 {
    HITS.with(|v| v.borrow_mut().push((area, h)));
  }
}

/// Lo clickeable del ultimo `draw`.
pub fn take_hits() -> Vec<(Rect, Hit)> {
  HITS.with(|v| std::mem::take(&mut *v.borrow_mut()))
}

/// Un popup tapa todo: lo de atras deja de responder y un clic fuera del
/// popup lo cierra.
fn modal(area: Rect, pop: Rect) {
  HITS.with(|v| v.borrow_mut().clear());
  hit(area, Hit::Backdrop);
  hit(pop, Hit::Popup);
}

/// Registra cada tramo de una linea dibujada en (x, y) con su accion.
fn span_hits(x: u16, y: u16, line: &Line, actions: &[Option<crate::keys::Action>]) {
  let mut cx = x;
  for (span, action) in line.spans.iter().zip(actions) {
    let w = span.width() as u16;
    if let Some(a) = action {
      hit(Rect::new(cx, y, w, 1), Hit::Act(*a));
    }
    cx += w;
  }
}

/// Acciones de los cinco tramos de `controls`.
const CONTROL_ACTIONS: [Option<crate::keys::Action>; 5] = {
  use crate::keys::Action as A;
  [Some(A::Shuffle), Some(A::Previous), Some(A::Toggle), Some(A::Next), Some(A::Repeat)]
};

/// Lo que dejo el ultimo dibujo para la capa de imagenes.
#[derive(Debug, Default, PartialEq)]
pub struct Frame {
  pub placements: Vec<kitty::Placement>,
  pub wanted: Vec<String>,
  /// Caratulas detras de un popup que todavia no tienen version atenuada.
  pub wanted_dimmed: Vec<String>,
  /// Caratulas en pantalla que hay que volver a mandar (`Stale`).
  pub resend: Vec<String>,
  /// Todas las caratulas dibujadas en este cuadro (para no borrarlas).
  pub on_screen: Vec<String>,
  /// Caratulas que no se olvidan aunque no esten en pantalla: la que suena
  /// y la siguiente (sus colores se usan al cambiar de pista).
  pub keep: Vec<String>,
}

/// Lineas que entraron en el modal de agregar letra en el ultimo `draw` (0
/// si no se dibujo).
pub fn lyrics_paste_room() -> usize {
  PASTE_ROOM.with(|r| r.get())
}

/// La columna de la cola se vio en el ultimo `draw`.
pub fn queue_visible() -> bool {
  QUEUE_SHOWN.with(|q| q.get())
}

/// La linea del karaoke que pidio el ultimo `draw`, si hay.
pub fn take_karaoke() -> Option<crate::karaoke::Slot> {
  KARAOKE.with(|k| k.borrow_mut().take())
}

/// Un color del tema como RGB (los del tema son siempre RGB).
fn rgb(c: ratatui::style::Color) -> [u8; 3] {
  match c {
    ratatui::style::Color::Rgb(r, g, b) => [r, g, b],
    _ => [128, 128, 128],
  }
}

/// Ubicaciones y pedidos del ultimo `draw`.
pub fn take_frame(app: &App) -> Frame {
  let slots = SLOTS.with(|s| std::mem::take(&mut *s.borrow_mut()));
  let mut slots_uris: Vec<String> = slots.iter().map(|s| s.1.clone()).collect();
  slots_uris.sort();
  let wanted = WANTED.with(|w| std::mem::take(&mut *w.borrow_mut()));
  let mut wanted_dimmed: Vec<String> = Vec::new();
  let mut placements = Vec::new();
  for (area, uri, dimmed) in slots {
    match app.covers.image_for(&uri, dimmed) {
      Some(image) => placements.push(kitty::Placement { image, area }),
      // Mientras se prepara la atenuada, esa caratula no se muestra.
      None if dimmed && !wanted_dimmed.contains(&uri) => wanted_dimmed.push(uri),
      None => {}
    }
  }
  let resend = RESEND.with(|r| std::mem::take(&mut *r.borrow_mut()));
  let mut on_screen: Vec<String> = slots_uris;
  on_screen.dedup();
  let keep: Vec<String> =
    [app.now_uri(), app.next_track().and_then(|t| t["uri"].as_str()).map(str::to_string)].into_iter().flatten().collect();
  let mut wanted = wanted;
  // La siguiente se prepara por adelantado (solo esa): al cambiar de pista
  // sus colores ya estan y el tema no parpadea.
  if app.images
    && let Some(next) = keep.get(1).filter(|_| app.now_uri().is_some())
    && app.covers.state(next).is_none()
    && !wanted.contains(next)
  {
    wanted.push(next.clone());
  }
  Frame { placements, wanted, wanted_dimmed, resend, on_screen, keep }
}

/// Lo que ya se dibujo queda detras de un popup: sus caratulas pasan a la
/// version atenuada. Las del popup, que se dibujan despues, no.
fn begin_overlay() {
  SLOTS.with(|s| s.borrow_mut().iter_mut().for_each(|slot| slot.2 = true));
}

/// Caratula de `uri` en `area`. Con la imagen lista, las celdas quedan con el
/// fondo por defecto para que la terminal muestre la imagen (protocolo
/// kitty, ver `kitty.rs`); si no, se ve un lugar reservado.
fn draw_cover(f: &mut RFrame, app: &App, area: Rect, uri: Option<&str>) {
  let t = &app.theme;
  let area = area.intersection(f.area());
  if area.width == 0 || area.height == 0 {
    return;
  }
  if let (true, Some(uri)) = (app.images, uri) {
    if app.covers.image_for(uri, false).is_some() {
      let buf = f.buffer_mut();
      for y in area.y..area.y + area.height {
        for x in area.x..area.x + area.width {
          buf[(x, y)].set_symbol(" ").set_bg(ratatui::style::Color::Reset);
        }
      }
      SLOTS.with(|s| s.borrow_mut().push((area, uri.to_string(), false)));
      return;
    }
    if let Some(crate::covers::CoverState::Stale { .. }) = app.covers.state(uri) {
      RESEND.with(|r| {
        let mut r = r.borrow_mut();
        if !r.iter().any(|u| u == uri) {
          r.push(uri.to_string());
        }
      });
    }
    if app.covers.state(uri).is_none() {
      WANTED.with(|w| {
        let mut w = w.borrow_mut();
        if !w.iter().any(|u| u == uri) {
          w.push(uri.to_string());
        }
      });
    }
  }
  f.buffer_mut().set_style(area, Style::new().bg(t.raised));
  put(f.buffer_mut(), area.x + area.width / 2, area.y + area.height / 2, I_MUSIC, t.faint());
}

/// Escrituras que ignoran lo que cae fuera de la pantalla. Ratatui recorta
/// hacia la derecha, pero una fila o columna fuera de rango hace fallar el
/// dibujo; en terminales chicas eso pasa.
fn visible(buf: &Buffer, x: u16, y: u16) -> bool {
  let a = buf.area;
  x >= a.x && y >= a.y && x < a.x + a.width && y < a.y + a.height
}

fn put<S: AsRef<str>>(buf: &mut Buffer, x: u16, y: u16, text: S, style: Style) {
  if visible(buf, x, y) {
    buf.set_string(x, y, text, style);
  }
}

/// Como `putn`, pero si el texto no entra se desplaza (ver `marquee`).
fn putm<S: AsRef<str>>(buf: &mut Buffer, app: &App, x: u16, y: u16, text: S, width: usize, style: Style) {
  putn(buf, x, y, crate::marquee::visible(text.as_ref(), width, app.anim_ms), width, style);
}

fn putn<S: AsRef<str>>(buf: &mut Buffer, x: u16, y: u16, text: S, width: usize, style: Style) {
  if visible(buf, x, y) {
    buf.set_stringn(x, y, text, width, style);
  }
}

fn put_line(buf: &mut Buffer, x: u16, y: u16, line: &Line, width: u16) {
  if visible(buf, x, y) {
    buf.set_line(x, y, line, width);
  }
}

/// Debajo de este tamano se usa el modo mini (panel chico de herdr o tmux).
pub const MINI_WIDTH: u16 = 72;
pub const MINI_HEIGHT: u16 = 15;

pub fn is_mini(area: Rect) -> bool {
  area.width < MINI_WIDTH || area.height < MINI_HEIGHT
}

/// Modo mini (maqueta 7-mini): caratula, cancion, linea de letra,
/// progreso, controles y un espectro chico.
fn mini(f: &mut RFrame, app: &App, area: Rect) {
  let t = &app.theme;
  let track = &app.player["track"];
  if !track.is_object() {
    let y = area.y + area.height / 2;
    center(f, y, Line::styled(format!("{I_MUSIC}  {}", app.t("now-nothing")), t.title()));
    return;
  }
  // Caratula cuadrada a la izquierda si entra.
  let cover_h = area.height.saturating_sub(2).min(8);
  let cover_w = cover_h * 2;
  let show_cover = area.width >= cover_w + 30 && cover_h >= 3;
  if show_cover {
    draw_cover(f, app, Rect::new(area.x + 1, area.y + 1, cover_w, cover_h), app.player["track"]["uri"].as_str());
  }
  let buf = f.buffer_mut();
  let x = if show_cover { area.x + cover_w + 3 } else { area.x + 1 };
  let w = (area.x + area.width).saturating_sub(x + 1);
  let viz_w = if w >= 50 { 12 } else { 0 };
  let text_w = w.saturating_sub(viz_w);
  let rows: Vec<u16> = (area.y..area.y + area.height).collect();
  let row = |i: usize| rows.get(i).copied();
  if let Some(y) = row(1) {
    putn(buf, x, y, track_title(track), text_w as usize, t.title());
  }
  if let Some(y) = row(2) {
    let sub = [track["artist"].as_str(), track["album"].as_str()].into_iter().flatten().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
    putn(buf, x, y, sub, text_w as usize, t.dim());
  }
  if let (Some(y), Some(line)) = (row(4), app.lyrics_line().and_then(|i| app.lyrics["lines"][i]["text"].as_str())) {
    putn(buf, x, y, format!("▶ {line}"), text_w as usize, t.text());
  }
  let prog_row = if area.height >= 8 { 6 } else { area.height.saturating_sub(2) as usize };
  if let Some(y) = row(prog_row)
    && text_w >= 20
  {
    progress(buf, t, x, y, text_w, app.position_ms(), track["duration_ms"].as_u64());
  }
  if let Some(y) = row(prog_row + 2) {
    let play = if app.playing() { I_PAUSE } else { I_PLAY };
    let vol = (app.player["volume"].as_f64().unwrap_or(1.0) * 100.0).round();
    let heart = if app.now_favorite == Some(true) { I_HEART } else { I_HEART_EMPTY };
    let controls = format!("{I_SHUFFLE}  {I_PREV}  {play}  {I_NEXT}  {I_REPEAT}    {I_VOLUME} {:>4}  {heart}", format!("{vol}%"));
    putn(buf, x, y, controls, text_w as usize, t.text());
  }
  if viz_w > 0 && area.height >= 6 {
    let h = 3.min(area.height.saturating_sub(4));
    spectrum(buf, t, Rect::new(x + text_w + 1, area.y + prog_row as u16 - h + 1, viz_w - 1, h), &app.viz);
  }
}

/// Texto centrado en una fila.
fn center(f: &mut RFrame, y: u16, line: Line) {
  let area = f.area();
  let w = line.width() as u16;
  if y < area.height {
    put_line(f.buffer_mut(), area.x + area.width.saturating_sub(w) / 2, y, &line, area.width);
  }
}

/// Pantalla cuando no hay daemon (maqueta 8-servicio).
fn service(f: &mut RFrame, app: &App, state: State, binary: Option<&str>, message: Option<&str>, busy: bool) {
  let t = &app.theme;
  let top = f.area().height.saturating_sub(16) / 2;
  for (i, row) in ["█ █ █▀▀ ▀█▀ ▄▀█ █", "█▀▄ ██▄  █  █▀█ █"].iter().enumerate() {
    center(f, top + i as u16, Line::styled(*row, t.accent().add_modifier(Modifier::BOLD)));
  }
  let crate::service::ScreenText { title, sub, buttons, hints } = crate::service::screen_text(state, binary, &app.i18n);
  center(f, top + 5, Line::styled(title, t.title()));
  center(f, top + 7, Line::styled(sub, t.faint()));
  let mut spans = Vec::new();
  for (i, b) in buttons.iter().enumerate() {
    let style = if i == 0 { Style::new().fg(t.on_accent).bg(t.accent).add_modifier(Modifier::BOLD) } else { Style::new().fg(t.fg).bg(t.raised) };
    spans.push(Span::styled(format!("   {b}   "), style));
    spans.push(Span::raw("   "));
  }
  center(f, top + 10, Line::from(spans));
  let note = if busy {
    Line::styled(app.t("service-working"), t.dim())
  } else if app.confirm_restart {
    if let State::Unresponsive { pid } = state {
      Line::styled(app.tf("service-confirm-restart", &[("pid", pid.into())]), Style::new().fg(t.error))
    } else {
      Line::raw("")
    }
  } else if let Some(m) = message {
    Line::styled(m.to_string(), Style::new().fg(t.error))
  } else {
    Line::raw("")
  };
  center(f, top + 12, note);
  center(f, top + 14, Line::styled(hints, t.faint()));
}

/// Pestanas a la izquierda; dispositivo y estado del daemon a la derecha.
fn header(f: &mut RFrame, app: &App, area: Rect) {
  let t = &app.theme;
  let buf = f.buffer_mut();
  let mut x = area.x + 2;
  for tab in Tab::ALL {
    let style = if tab == app.tab { Style::new().fg(t.control).add_modifier(Modifier::BOLD | Modifier::UNDERLINED) } else { t.faint() };
    let label = app.t(tab.label_key());
    put(buf, x, area.y + 1, &label, style);
    hit(Rect::new(x, area.y, label.width() as u16, 3), Hit::Tab(tab));
    x += label.width() as u16 + 4;
  }
  // Campo de busqueda junto a las pestanas, en Buscar.
  let fx = x + 2;
  let fw = 52u16.min(area.width.saturating_sub(fx + 30));
  if app.tab == Tab::Search && fw >= 12 {
    let border = if app.search_editing { t.accent() } else { t.faint() };
    put(buf, fx, area.y, format!("╭{}╮", "─".repeat(fw as usize - 2)), border);
    put(buf, fx, area.y + 1, "│", border);
    put(buf, fx + fw - 1, area.y + 1, "│", border);
    put(buf, fx, area.y + 2, format!("╰{}╯", "─".repeat(fw as usize - 2)), border);
    let cursor = if app.search_editing { "█" } else { "" };
    let field = Line::from(vec![
      Span::styled(format!("{I_SEARCH}  "), t.accent()),
      Span::styled(app.search_query.clone(), t.title()),
      Span::styled(cursor, t.text()),
    ]);
    put_line(buf, fx + 2, area.y + 1, &field, fw.saturating_sub(4));
  }
  // Solo se avisa cuando se pierde la conexion: estando conectado no hace
  // falta ocupar lugar.
  if app.connected {
    return;
  }
  let status = Line::from(vec![Span::styled("● ", Style::new().fg(t.error)), Span::styled(app.t("header-disconnected"), Style::new().fg(t.error))]);
  // La salida activa se ve en el reproductor, no aca.
  let w = status.width() as u16;
  if area.width > w + 2 {
    put_line(buf, area.x + area.width - w - 2, area.y + 1, &status, w);
  }
}
