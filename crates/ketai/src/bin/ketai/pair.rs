//! `ketai sync`: abre la ventana de emparejamiento del daemon (`sync.pair`)
//! y muestra el QR que escanea ketai movil para bajar la seleccion por la
//! red local. La ventana se cierra al vencer, con Enter o con Ctrl+C (el
//! daemon la cierra cuando este comando se desconecta).

use std::{
  io::{self, BufRead, BufReader, Write},
  os::unix::net::UnixStream,
  sync::mpsc,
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

pub fn run(minutes: Option<u64>) -> Result<()> {
  let path = ketai_tui::client::socket_path().ok_or("XDG_RUNTIME_DIR is not set")?;
  let stream = UnixStream::connect(&path).map_err(|e| format!("ketaid is not running ({}): {e}", path.display()))?;
  let mut writer = stream.try_clone().map_err(|e| e.to_string())?;
  let mut lines = BufReader::new(stream).lines();
  let mut call = |id: u64, method: &str, params: Value| -> Result<Value> {
    let mut line = json!({"id": id, "method": method, "params": params}).to_string();
    line.push('\n');
    writer.write_all(line.as_bytes()).map_err(|e| e.to_string())?;
    for line in lines.by_ref() {
      let v: Value = match serde_json::from_str(&line.map_err(|e| e.to_string())?) {
        Ok(v) => v,
        Err(_) => continue,
      };
      if v.get("id").and_then(Value::as_u64) != Some(id) {
        continue;
      }
      if let Some(e) = v.get("error") {
        return Err(e["message"].as_str().unwrap_or("request failed").to_string());
      }
      return Ok(v.get("result").cloned().unwrap_or(Value::Null));
    }
    Err("ketaid closed the connection".into())
  };

  let params = match minutes {
    Some(m) => json!({"minutes": m}),
    None => json!({}),
  };
  let pair = call(1, "sync.pair", params)?;
  let uri = pair["uri"].as_str().ok_or("bad sync.pair reply")?;
  let expires = pair["expires_in_s"].as_u64().unwrap_or(600);
  println!("{}", qr_text(uri)?);
  println!("Scan this code with ketai on your phone (same Wi-Fi network).");
  println!("Serving {}:{} for {} min. Press Enter to stop.", pair["host"].as_str().unwrap_or("?"), pair["port"], expires / 60);
  let _ = io::stdout().flush();

  // Enter cierra antes; si no, espera a que venza.
  let (tx, rx) = mpsc::channel();
  thread::spawn(move || {
    let mut line = String::new();
    let _ = io::stdin().read_line(&mut line);
    let _ = tx.send(());
  });
  let _ = rx.recv_timeout(Duration::from_secs(expires));
  call(2, "sync.unpair", json!({}))?;
  println!("Sync window closed.");
  Ok(())
}

#[cfg(test)]
mod tests {
  use super::*;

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
