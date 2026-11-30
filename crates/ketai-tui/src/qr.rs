//! Codigo QR en texto para la terminal (lo usan la TUI y `ketai sync`).

use qrcode::{QrCode, render::unicode::Dense1x2};

/// El QR con caracteres de medio bloque (dos filas del codigo por linea),
/// claro sobre oscuro y con el margen que piden los lectores.
pub fn text(data: &str) -> Result<String, String> {
  let code = QrCode::new(data.as_bytes()).map_err(|e| format!("could not build the QR code: {e}"))?;
  Ok(code.render::<Dense1x2>().dark_color(Dense1x2::Light).light_color(Dense1x2::Dark).quiet_zone(true).build())
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn qr_is_square_text_for_the_terminal() {
    let text = text("ketai-sync://192.168.1.5:47800?token=ab").unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert!(lines.len() > 10);
    let width = lines[0].chars().count();
    assert!(lines.iter().all(|l| l.chars().count() == width));
    // Dos filas del codigo por linea: casi el doble de ancho que de alto.
    assert!(width > lines.len());
  }
}
