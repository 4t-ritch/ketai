//! Binario `ketai`: la TUI. Vive en este paquete para que `cargo install
//! ketai` instale el daemon y la TUI juntos. `ketai sync --usb` manda la
//! seleccion al telefono por adb, sin abrir la TUI.

mod usb;

const USAGE: &str = "usage: ketai              open the player\n       ketai sync --usb [--serial <device>]\n                          send the selected folders and playlists to the phone over USB (adb)";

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
      let mut rest = args[1..].iter();
      while let Some(a) = rest.next() {
        match a.as_str() {
          "--usb" => usb = true,
          "--serial" => serial = rest.next().cloned(),
          _ => return usage_error(),
        }
      }
      if !usb {
        return usage_error();
      }
      if let Err(e) = usb::run(serial.as_deref()) {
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
