//! `ketai sync`: abre la ventana de emparejamiento del daemon (`sync.pair`)
//! y muestra el QR que escanea ketai movil para bajar la seleccion por la
//! red local, con el avance que avisa el daemon (`sync.changed`). La ventana
//! es del daemon: Enter o Ctrl+C la cierran; si la cierra otro cliente o
//! vence, este comando termina.

use std::{
  io::{self, BufRead, BufReader, Write},
  os::unix::net::UnixStream,
  sync::{
    atomic::{AtomicBool, Ordering},
    mpsc,
  },
  thread,
  time::Duration,
};

use qrcode::{QrCode, render::unicode::Dense1x2};
use serde_json::{Value, json};

type Result<T> = std::result::Result<T, String>;

/// QR para la terminal, con caracteres de medio bloque (dos filas por linea).
pub fn qr_text(data: &str) -> Result<String> {
  let code = QrCode::new(data.as_bytes()).map_err(|e| format!("could not build the QR code: {e}"))?;
  Ok(code.render::<Dense1x2>().dark_color(Dense1x2::Light).light_color(Dense1x2::Dark).quiet_zone(true).build())
}

/// Llego Ctrl+C: el loop cierra la ventana y sale.
static INTERRUPTED: AtomicBool = AtomicBool::new(false);

extern "C" fn on_sigint(_: libc::c_int) {
  INTERRUPTED.store(true, Ordering::SeqCst);
  // Un segundo Ctrl+C sale sin esperar (por si el daemon no responde).
  // SAFETY: signal() es seguro dentro de un handler de senales.
  unsafe { libc::signal(libc::SIGINT, libc::SIG_DFL) };
}

/// Linea de avance para `sync.changed`, None si no hay nada nuevo que decir.
pub fn progress_line(status: &Value, last: &mut (Option<String>, u64)) -> Option<String> {
  if status["open"] != json!(true) {
    return None;
  }
  let peer = status["peer"].as_str().map(str::to_string);
  let files = status["served"]["files"].as_u64().unwrap_or(0);
  let mb = status["served"]["bytes"].as_u64().unwrap_or(0) as f64 / 1_048_576.0;
  let line = match (&last.0, &peer) {
    (None, Some(p)) => format!("Phone connected ({p})."),
    _ if files != last.1 => format!("{files} songs downloaded ({mb:.1} MB)."),
    _ => return None,
  };
  *last = (peer, files);
  Some(line)
}

pub fn run(minutes: Option<u64>) -> Result<()> {
  let path = ketai_tui::client::socket_path().ok_or("XDG_RUNTIME_DIR is not set")?;
  let stream = UnixStream::connect(&path).map_err(|e| format!("ketaid is not running ({}): {e}", path.display()))?;
  let mut writer = stream.try_clone().map_err(|e| e.to_string())?;
  // Todo lo que manda el daemon (respuestas y eventos) llega por un canal.
  let (tx, rx) = mpsc::channel::<Option<Value>>();
  let from_daemon = tx.clone();
  thread::spawn(move || {
    for line in BufReader::new(stream).lines() {
      let Ok(line) = line else { break };
      if let Ok(v) = serde_json::from_str::<Value>(&line) {
        let _ = from_daemon.send(Some(v));
      }
    }
    let _ = from_daemon.send(None);
  });
  let mut send = |id: u64, method: &str, params: Value| -> Result<()> {
    let mut line = json!({"id": id, "method": method, "params": params}).to_string();
    line.push('\n');
    writer.write_all(line.as_bytes()).map_err(|e| e.to_string())
  };
  // Espera la respuesta `id`; los eventos que lleguen antes se descartan.
  let reply = |id: u64| -> Result<Value> {
    loop {
      let v = rx.recv().map_err(|e| e.to_string())?.ok_or("ketaid closed the connection")?;
      if v.get("id").and_then(Value::as_u64) != Some(id) {
        continue;
      }
      if let Some(e) = v.get("error") {
        return Err(e["message"].as_str().unwrap_or("request failed").to_string());
      }
      return Ok(v.get("result").cloned().unwrap_or(Value::Null));
    }
  };

  send(1, "events.subscribe", json!({"topics": ["sync"]}))?;
  reply(1)?;
  let params = match minutes {
    Some(m) => json!({"minutes": m}),
    None => json!({}),
  };
  // La ventana es del daemon: Ctrl+C desde ahora (aun mientras se abre)
  // tiene que cerrarla, no solo terminar este comando.
  // SAFETY: el handler solo guarda en un AtomicBool y restaura SIG_DFL.
  unsafe { libc::signal(libc::SIGINT, on_sigint as extern "C" fn(libc::c_int) as usize as libc::sighandler_t) };
  send(2, "sync.pair", params)?;
  let pair = reply(2)?;
  if INTERRUPTED.load(Ordering::SeqCst) {
    send(3, "sync.unpair", json!({}))?;
    reply(3)?;
    println!("Sync window closed.");
    return Ok(());
  }
  let uri = pair["uri"].as_str().ok_or("bad sync.pair reply")?;
  let id = pair["id"].clone();
  let expires = pair["expires_in_s"].as_u64().unwrap_or(600);
  println!("{}", qr_text(uri)?);
  println!("Scan this code with ketai on your phone (same Wi-Fi network).");
  println!("Serving {}:{} for {} min. Press Enter or Ctrl+C to stop.", pair["host"].as_str().unwrap_or("?"), pair["port"], expires.div_ceil(60));
  if pair["port_fallback"] == json!(true) {
    println!("Port 47800 is used by another program, so this window uses {}; a firewall may block it.", pair["port"]);
  }
  let _ = io::stdout().flush();

  let enter = tx;
  thread::spawn(move || {
    // Solo un Enter de verdad: sin entrada (un script, </dev/null) la
    // ventana sigue hasta que vence o se cierra con Ctrl+C.
    let mut line = String::new();
    if io::stdin().read_line(&mut line).is_ok_and(|n| n > 0) {
      let _ = enter.send(Some(json!({"stdin": true})));
    }
  });
  let mut last = (None, 0);
  let reason = loop {
    if INTERRUPTED.load(Ordering::SeqCst) {
      break "stopped";
    }
    match rx.recv_timeout(Duration::from_millis(200)) {
      Ok(Some(v)) if v.get("stdin").is_some() => break "stopped",
      Ok(Some(v)) if v["event"] == json!("sync.changed") => {
        let data = &v["data"];
        if data["id"] != id {
          continue;
        }
        if data["open"] != json!(true) {
          // Vencio o la cerro otro cliente (la TUI, por ejemplo).
          break "closed";
        }
        if let Some(line) = progress_line(data, &mut last) {
          println!("{line}");
        }
      }
      Ok(Some(_)) | Err(mpsc::RecvTimeoutError::Timeout) => {}
      Ok(None) | Err(mpsc::RecvTimeoutError::Disconnected) => return Err("ketaid closed the connection".into()),
    }
  };
  if reason == "stopped" {
    send(3, "sync.unpair", json!({}))?;
    reply(3)?;
  }
  println!("Sync window closed.");
  Ok(())
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn progress_says_when_the_phone_connects_and_each_song() {
    let mut last = (None, 0);
    let st = |peer: Value, files: u64, bytes: u64| json!({"open": true, "peer": peer, "served": {"files": files, "bytes": bytes}});
    assert_eq!(progress_line(&st(Value::Null, 0, 0), &mut last), None);
    assert_eq!(progress_line(&st(json!("192.168.1.7"), 0, 0), &mut last), Some("Phone connected (192.168.1.7).".into()));
    assert_eq!(progress_line(&st(json!("192.168.1.7"), 0, 500), &mut last), None);
    assert_eq!(progress_line(&st(json!("192.168.1.7"), 1, 6_312_179), &mut last), Some("1 songs downloaded (6.0 MB).".into()));
    assert_eq!(progress_line(&json!({"open": false, "id": 1}), &mut last), None);
  }

  #[test]
  fn qr_is_square_text_for_the_terminal() {
    let text = qr_text("ketai-sync://192.168.1.5:40123?token=ab").unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert!(lines.len() > 10);
    let width = lines[0].chars().count();
    assert!(lines.iter().all(|l| l.chars().count() == width));
    // Dos filas del codigo por linea: casi el doble de ancho que de alto.
    assert!(width > lines.len());
  }
}
