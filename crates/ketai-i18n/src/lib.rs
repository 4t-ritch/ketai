//! Traducciones de la interfaz de ketai con catalogos Fluent (`.ftl`).
//!
//! Cada idioma es un archivo `locales/<lang>/main.ftl` embebido en el binario.
//! No depende de la TUI: cualquier cliente (TUI, escritorio, movil) usa los
//! mismos catalogos. Agregar un idioma es agregar su archivo y sumarlo a
//! [`LANGUAGES`] y a [`embedded`].

use std::collections::BTreeSet;
use std::path::Path;

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource, FluentValue};
use unic_langid::LanguageIdentifier;

/// Idiomas incluidos, el primero es el de respaldo.
pub const LANGUAGES: &[&str] = &["en", "es", "ja", "ru"];

/// Nombre de un idioma en ese mismo idioma (asi se reconoce aunque la
/// interfaz este en otro).
pub fn native_name(lang: &str) -> &'static str {
  match lang {
    "en" => "English",
    "es" => "Español",
    "ja" => "日本語",
    "ru" => "Русский",
    _ => "?",
  }
}

/// Idioma de respaldo: cuando falta una clave o el idioma no existe.
pub const FALLBACK: &str = "en";

/// Archivos de cada catalogo. Separados por zona para que se puedan editar
/// por partes; una clave no puede repetirse entre archivos.
macro_rules! catalog {
  ($lang:literal) => {
    &[
      include_str!(concat!("../locales/", $lang, "/main.ftl")),
      include_str!(concat!("../locales/", $lang, "/screens.ftl")),
      include_str!(concat!("../locales/", $lang, "/actions.ftl")),
    ]
  };
}

/// Catalogo embebido de un idioma (sus archivos).
pub fn embedded(lang: &str) -> Option<&'static [&'static str]> {
  match lang {
    "en" => Some(catalog!("en")),
    "es" => Some(catalog!("es")),
    "ja" => Some(catalog!("ja")),
    "ru" => Some(catalog!("ru")),
    _ => None,
  }
}

/// Idioma a usar: el de la configuracion si es conocido, si es `None` o
/// `"auto"` el del sistema (`LANG`), y si no, ingles.
pub fn resolve(config: Option<&str>, env_locale: Option<&str>) -> &'static str {
  let wanted = match config {
    Some(c) if c != "auto" => Some(c),
    _ => env_locale.map(|l| l.split(['_', '.', '@', '-']).next().unwrap_or("")),
  };
  wanted.and_then(|w| LANGUAGES.iter().find(|l| l.eq_ignore_ascii_case(w))).copied().unwrap_or(FALLBACK)
}

/// Locale del sistema segun POSIX: `LC_ALL`, `LC_MESSAGES` y despues `LANG`.
pub fn env_locale() -> Option<String> {
  ["LC_ALL", "LC_MESSAGES", "LANG"].iter().filter_map(|k| std::env::var(k).ok()).find(|v| !v.is_empty())
}

/// Valor de una variable en un mensaje (`{ $count }`).
pub enum Arg<'a> {
  Str(&'a str),
  Num(f64),
}

impl<'a> From<&'a str> for Arg<'a> {
  fn from(s: &'a str) -> Self {
    Arg::Str(s)
  }
}
impl<'a> From<&'a String> for Arg<'a> {
  fn from(s: &'a String) -> Self {
    Arg::Str(s)
  }
}
macro_rules! num_arg {
  ($($t:ty),*) => {$(
    impl From<$t> for Arg<'_> {
      fn from(n: $t) -> Self {
        Arg::Num(n as f64)
      }
    }
  )*};
}
num_arg!(i32, i64, u16, u32, u64, usize, f64);

/// Un texto por traducir: la clave y sus variables. Sirve cuando el texto se
/// arma antes de saber el idioma (por ejemplo, los errores del archivo de
/// configuracion, que es donde se elige el idioma) o se muestra varias veces
/// y el idioma puede cambiar entre medio.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
  pub id: &'static str,
  pub args: Vec<(&'static str, String)>,
}

impl Message {
  pub fn new(id: &'static str) -> Message {
    Message { id, args: Vec::new() }
  }

  /// Agrega una variable.
  pub fn arg(mut self, name: &'static str, value: impl ToString) -> Message {
    self.args.push((name, value.to_string()));
    self
  }
}

type Bundle = FluentBundle<FluentResource>;

/// Los textos de un idioma, con ingles detras para las claves que falten.
pub struct Catalog {
  lang: &'static str,
  bundle: Bundle,
  fallback: Option<Box<Bundle>>,
}

impl std::fmt::Debug for Catalog {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    f.debug_struct("Catalog").field("lang", &self.lang).finish()
  }
}

impl Catalog {
  /// Catalogo de `lang` (si no existe, ingles). Si `override_dir` tiene
  /// `<lang>/main.ftl`, sus claves reemplazan a las embebidas; un archivo con
  /// errores se ignora entero.
  pub fn new(lang: &str, override_dir: Option<&Path>) -> Catalog {
    let lang = LANGUAGES.iter().copied().find(|l| *l == lang).unwrap_or(FALLBACK);
    let bundle = bundle_from(lang, override_dir);
    let fallback = (lang != FALLBACK).then(|| Box::new(bundle_from(FALLBACK, None)));
    Catalog { lang, bundle, fallback }
  }

  /// Codigo del idioma cargado.
  pub fn lang(&self) -> &'static str {
    self.lang
  }

  /// Texto de un mensaje sin variables.
  pub fn get(&self, id: &str) -> String {
    self.fmt(id, &[])
  }

  /// Texto de un mensaje con variables. Si la clave no existe en ningun
  /// catalogo, devuelve la clave (se ve el error sin romper la pantalla).
  pub fn fmt(&self, id: &str, args: &[(&str, Arg)]) -> String {
    let mut fa = FluentArgs::new();
    for (k, v) in args {
      match v {
        Arg::Str(s) => fa.set(*k, FluentValue::from(*s)),
        Arg::Num(n) => fa.set(*k, FluentValue::from(*n)),
      }
    }
    let args = (!args.is_empty()).then_some(&fa);
    std::iter::once(&self.bundle)
      .chain(self.fallback.as_deref())
      .find_map(|b| format(b, id, args))
      .unwrap_or_else(|| id.to_string())
  }
}

impl Catalog {
  /// Texto de un mensaje guardado.
  pub fn render(&self, m: &Message) -> String {
    let args: Vec<(&str, Arg)> = m.args.iter().map(|(k, v)| (*k, Arg::Str(v))).collect();
    self.fmt(m.id, &args)
  }
}

impl Default for Catalog {
  fn default() -> Self {
    Catalog::new(FALLBACK, None)
  }
}

fn format(bundle: &Bundle, id: &str, args: Option<&FluentArgs>) -> Option<String> {
  let pattern = bundle.get_message(id)?.value()?;
  let mut errors = Vec::new();
  Some(bundle.format_pattern(pattern, args, &mut errors).into_owned())
}

fn bundle_from(lang: &'static str, override_dir: Option<&Path>) -> Bundle {
  let id: LanguageIdentifier = lang.parse().unwrap_or_default();
  let mut b = FluentBundle::new_concurrent(vec![id]);
  // Sin marcas de aislamiento bidi: la terminal las muestra o las cuenta
  // como ancho.
  b.set_use_isolating(false);
  for src in embedded(lang).unwrap_or_default() {
    match FluentResource::try_new(src.to_string()) {
      Ok(r) => {
        let _ = b.add_resource(r);
      }
      // Los tests garantizan que los embebidos son validos; igual se usa lo
      // que se pudo leer.
      Err((r, _)) => {
        let _ = b.add_resource(r);
      }
    }
  }
  if let Some(text) = override_dir.and_then(|d| std::fs::read_to_string(d.join(lang).join("main.ftl")).ok())
    && let Ok(r) = FluentResource::try_new(text)
  {
    b.add_resource_overriding(r);
  }
  b
}

/// Claves de un catalogo embebido, o el error de lectura (tambien si una
/// clave se repite entre archivos).
pub fn message_ids(lang: &str) -> Result<BTreeSet<String>, String> {
  let files = embedded(lang).ok_or_else(|| format!("unknown language {lang}"))?;
  let mut ids = BTreeSet::new();
  for src in files {
    let res = FluentResource::try_new(src.to_string()).map_err(|(_, e)| format!("{e:?}"))?;
    for e in res.entries() {
      if let fluent_syntax::ast::Entry::Message(m) = e
        && !ids.insert(m.id.name.to_string())
      {
        return Err(format!("duplicate key {}", m.id.name));
      }
    }
  }
  Ok(ids)
}
