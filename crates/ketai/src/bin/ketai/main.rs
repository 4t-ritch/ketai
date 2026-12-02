//! Binario `ketai`: la TUI. Vive en este paquete para que `cargo install
//! ketai` instale el daemon y la TUI juntos. `ketai sync` manda la seleccion
//! al telefono por la red local (QR) o por USB (`--usb`), sin abrir la TUI.

mod pair;
mod usb;

const USAGE: &str = "usage: ketai              open the player\n       ketai sync [--minutes <1-60>]\n                          show a QR code for the phone to download the selected folders and\n                          playlists over the local network (closes after 10 minutes without
                          activity, never while the phone downloads)\n       ketai sync --usb [--serial <device>]\n                          send the selected folders and playlists to the phone over USB (adb)";

fn main() -> std::io::Result<()> {
  let args: Vec<String> = std::env::args().skip(1).collect();
  match args.first().map(String::as_str) {
    None => ketai_tui::run::run(),
    Some("-h" | "--help") => {
      println!("{USAGE}");
      Ok(())
    }
    Some("sync") => {
      let mut usb = false;
      let mut serial = None;
      let mut minutes = None;
      let mut rest = args[1..].iter();
      while let Some(a) = rest.next() {
        match a.as_str() {
          "--usb" => usb = true,
          "--serial" => serial = rest.next().cloned(),
          "--minutes" => match rest.next().and_then(|m| m.parse::<u64>().ok()) {
            Some(m) => minutes = Some(m),
            None => return usage_error(),
          },
          _ => return usage_error(),
        }
      }
      // --serial solo tiene sentido con --usb, y --minutes sin --usb.
      if (usb && minutes.is_some()) || (!usb && serial.is_some()) {
        return usage_error();
      }
      let result = if usb { usb::run(serial.as_deref()) } else { pair::run(minutes) };
      if let Err(e) = result {
        eprintln!("ketai sync: {e}");
        std::process::exit(1);
      }
      Ok(())
    }
    Some(_) => usage_error(),
  }
}

fn usage_error() -> std::io::Result<()> {
  eprintln!("{USAGE}");
  std::process::exit(2);
}
