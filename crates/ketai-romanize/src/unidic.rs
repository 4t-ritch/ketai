//! Analizador morfologico japones con UniDic (via vibrato).
//!
//! El diccionario no viene en el binario: [`build_from_zip`] lo compila desde
//! el zip oficial de UniDic (NINJAL) a un archivo `system.dic` y
//! [`Analyzer::load`] lo carga. Sirven las dos distribuciones:
//! `unidic-mecab-2.1.2_src.zip` (lex.csv + matrix.def) y
//! `unidic-cwj-3.1.1.zip` (lex_3_1.csv + matrix.bin). Cargado ocupa mucha
//! memoria (unos 220 MB la 2.1.2, unos 730 MB la 3.1.1): conviene cargarlo
//! solo mientras se romaniza y soltarlo despues.

use std::{
  fs::{self, File},
  io::{self, BufReader, BufWriter, Read, Write},
  path::{Path, PathBuf},
};

use vibrato::{Dictionary, SystemDictionaryBuilder, Tokenizer};

use super::{Token, romanize_tokens, spelled_reading};
use crate::Romanization;

/// Version de vibrato con la que se compila el diccionario: un `system.dic`
/// de otra version puede no cargar y hay que volver a compilarlo.
pub const VIBRATO_VERSION: &str = "0.5.3";

/// Nombre del diccionario compilado dentro de su carpeta.
pub const SYSTEM_DIC: &str = "system.dic";

fn other(e: impl std::fmt::Display) -> io::Error {
  io::Error::new(io::ErrorKind::InvalidData, e.to_string())
}

/// Lee una entrada del zip cuyo nombre termina en `suffix`.
fn entry(z: &mut zip::ZipArchive<File>, pick: impl Fn(&str) -> bool) -> io::Result<Option<Vec<u8>>> {
  let Some(name) = z.file_names().find(|n| pick(n)).map(str::to_string) else { return Ok(None) };
  let mut v = Vec::new();
  z.by_name(&name).map_err(other)?.read_to_end(&mut v)?;
  Ok(Some(v))
}

/// `matrix.bin` de MeCab (u16 lsize, u16 rsize, i16 cost[l + lsize * r])
/// leido como el texto de `matrix.def`, por partes, sin armar todo el texto.
struct BinDef {
  bin: Vec<u8>,
  l: usize,
  n: usize,
  i: usize,
  buf: Vec<u8>,
  pos: usize,
}

impl BinDef {
  fn new(bin: Vec<u8>) -> io::Result<Self> {
    if bin.len() < 4 {
      return Err(other("matrix.bin is too short"));
    }
    let l = u16::from_le_bytes([bin[0], bin[1]]) as usize;
    let r = u16::from_le_bytes([bin[2], bin[3]]) as usize;
    if bin.len() != 4 + 2 * l * r {
      return Err(other("matrix.bin has an unexpected size"));
    }
    let buf = format!("{l} {r}\n").into_bytes();
    Ok(BinDef { bin, l, n: l * r, i: 0, buf, pos: 0 })
  }
}

impl Read for BinDef {
  fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
    while self.pos == self.buf.len() {
      if self.i == self.n {
        return Ok(0);
      }
      self.buf.clear();
      self.pos = 0;
      let end = (self.i + 4096).min(self.n);
      for k in self.i..end {
        let c = i16::from_le_bytes([self.bin[4 + 2 * k], self.bin[5 + 2 * k]]);
        writeln!(self.buf, "{} {} {}", k % self.l, k / self.l, c)?;
      }
      self.i = end;
    }
    let m = out.len().min(self.buf.len() - self.pos);
    out[..m].copy_from_slice(&self.buf[self.pos..self.pos + m]);
    self.pos += m;
    Ok(m)
  }
}

/// Compila el diccionario del zip de UniDic en `out_dir/system.dic`. Se
/// escribe primero a un `.part` y se renombra al final, asi un corte no deja
/// un diccionario a medias. Devuelve la ruta del diccionario.
pub fn build_from_zip(zip: &Path, out_dir: &Path) -> io::Result<PathBuf> {
  let mut z = zip::ZipArchive::new(File::open(zip)?).map_err(other)?;
  let missing = |f: &str| other(format!("{f} not found in the zip"));
  let lex = entry(&mut z, |n| n.ends_with(".csv") && n.rsplit('/').next().is_some_and(|f| f.starts_with("lex")))?.ok_or_else(|| missing("lex.csv"))?;
  let matrix: Box<dyn Read> = match entry(&mut z, |n| n.ends_with("/matrix.def") || n == "matrix.def")? {
    Some(m) => Box::new(io::Cursor::new(m)),
    None => Box::new(BinDef::new(entry(&mut z, |n| n.ends_with("matrix.bin"))?.ok_or_else(|| missing("matrix.def"))?)?),
  };
  let chars = entry(&mut z, |n| n.ends_with("char.def"))?.ok_or_else(|| missing("char.def"))?;
  let unk = entry(&mut z, |n| n.ends_with("unk.def"))?.ok_or_else(|| missing("unk.def"))?;
  drop(z);
  let dict = SystemDictionaryBuilder::from_readers(&lex[..], matrix, &chars[..], &unk[..]).map_err(other)?;
  drop(lex);
  fs::create_dir_all(out_dir)?;
  let target = out_dir.join(SYSTEM_DIC);
  let part = out_dir.join(format!("{SYSTEM_DIC}.part"));
  let written = (|| {
    let mut w = BufWriter::new(File::create(&part)?);
    dict.write(&mut w).map_err(other)?;
    w.into_inner().map_err(|e| e.into_error())?.sync_all()
  })();
  if let Err(e) = written {
    let _ = fs::remove_file(&part);
    return Err(e);
  }
  fs::rename(&part, &target)?;
  Ok(target)
}

/// Diccionario cargado, listo para partir texto en palabras.
pub struct Analyzer {
  tokenizer: Tokenizer,
}

impl Analyzer {
  /// Carga `dir/system.dic` (compilado con [`build_from_zip`]).
  pub fn load(dir: &Path) -> io::Result<Self> {
    let dict = Dictionary::read(BufReader::new(File::open(dir.join(SYSTEM_DIC))?)).map_err(other)?;
    Ok(Self { tokenizer: Tokenizer::new(dict) })
  }

  /// Palabras del texto con su lectura escrita en katakana y si son
  /// particulas.
  pub fn tokens(&self, text: &str) -> Vec<Token> {
    let mut w = self.tokenizer.new_worker();
    w.reset_sentence(text);
    w.tokenize();
    let mut out: Vec<Token> = Vec::new();
    for t in w.token_iter() {
      let f: Vec<&str> = t.feature().split(',').collect();
      // f[0]: categoria (助詞 = particula). La lectura es la escrita
      // (unmei), no la pronunciada (unmee).
      let reading = spelled_reading(t.feature());
      let source = t.range_byte();
      // Los auxiliares (ます, たい) y sufijos van pegados a la palabra
      // anterior: ikimasu, no iki masu.
      let attach = matches!(f.first(), Some(&"助動詞") | Some(&"接尾辞"));
      if attach
        && let Some(prev) = out.last_mut().filter(|p| p.source.end == source.start && !p.particle && p.reading.is_some())
        && let Some(r) = &reading
      {
        prev.source.end = source.end;
        prev.reading.get_or_insert_default().push_str(r);
        continue;
      }
      out.push(Token { source, reading, particle: f.first() == Some(&"助詞") });
    }
    out
  }
}

/// Romaniza texto japones (kanji, hiragana y katakana) con el analizador.
pub fn romanize_japanese(text: &str, analyzer: &Analyzer) -> Romanization {
  romanize_tokens(text, &analyzer.tokens(text))
}
