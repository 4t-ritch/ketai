//! TTML (formato de Apple Music).
//!
//! - `<p begin end itunes:key ttm:agent>`: una linea.
//! - `<span begin end>` dentro de `<p>`: una palabra o silaba.
//! - `<span ttm:role="x-bg">`: coro de fondo; se vuelve una linea aparte con
//!   `background: true`, a continuacion de su linea principal.
//! - `<ttm:agent xml:id>` con `<ttm:name>`: cantantes (duetos).
//! - `iTunesMetadata` -> `<translations>` y `<transliterations>`, con
//!   `<text for="key">`: capas extra (traducciones y romanizaciones).
//!
//! Los atributos se buscan por nombre local, sin prefijo de namespace.

use quick_xml::{
  Reader,
  events::{BytesStart, Event},
};

use super::{Doc, ExtraLayer, Kind, Line, Word, parse_time};

#[derive(Debug, Default)]
struct Element {
  name: String,
  attrs: Vec<(String, String)>,
  children: Vec<Node>,
}

#[derive(Debug)]
enum Node {
  Element(Element),
  Text(String),
}

impl Element {
  fn attr(&self, name: &str) -> Option<&str> {
    self.attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
  }

  fn elements(&self) -> impl Iterator<Item = &Element> {
    self.children.iter().filter_map(|n| match n {
      Node::Element(e) => Some(e),
      Node::Text(_) => None,
    })
  }

  /// Todos los descendientes con ese nombre, en orden de documento.
  fn find_all<'a>(&'a self, name: &str, out: &mut Vec<&'a Element>) {
    for e in self.elements() {
      if e.name == name {
        out.push(e);
      }
      e.find_all(name, out);
    }
  }

  fn text(&self) -> String {
    let mut s = String::new();
    for n in &self.children {
      match n {
        Node::Text(t) => s.push_str(t),
        Node::Element(e) => s.push_str(&e.text()),
      }
    }
    s
  }
}

fn local(name: &[u8]) -> String {
  let name = String::from_utf8_lossy(name);
  match name.rsplit_once(':') {
    Some((_, l)) => l.to_string(),
    None => name.into_owned(),
  }
}

fn element(start: &BytesStart) -> Element {
  let attrs = start
    .attributes()
    .flatten()
    .map(|a| (local(a.key.as_ref()), a.unescape_value().map(|v| v.into_owned()).unwrap_or_default()))
    .collect();
  Element { name: local(start.name().as_ref()), attrs, children: Vec::new() }
}

/// Arma el arbol y devuelve el elemento `<tt>`.
fn tree(xml: &str) -> Option<Element> {
  let mut reader = Reader::from_str(xml);
  // Raiz sintetica: contiene al `<tt>` y lo que haya alrededor.
  let mut stack: Vec<Element> = vec![Element::default()];
  loop {
    match reader.read_event().ok()? {
      Event::Start(s) => stack.push(element(&s)),
      Event::Empty(s) => stack.last_mut()?.children.push(Node::Element(element(&s))),
      Event::End(_) => {
        let done = stack.pop()?;
        stack.last_mut()?.children.push(Node::Element(done));
      }
      Event::Text(t) => {
        let text = t.unescape().ok()?.into_owned();
        stack.last_mut()?.children.push(Node::Text(text));
      }
      Event::CData(t) => stack.last_mut()?.children.push(Node::Text(String::from_utf8_lossy(&t).into_owned())),
      Event::Eof => break,
      _ => {}
    }
  }
  // Etiquetas sin cerrar: el XML esta roto.
  if stack.len() != 1 {
    return None;
  }
  stack.pop()?.children.into_iter().find_map(|n| match n {
    Node::Element(e) if e.name == "tt" => Some(e),
    _ => None,
  })
}

/// Devuelve None si el texto no es TTML valido.
pub fn parse(xml: &str) -> Option<Doc> {
  let tt = tree(xml)?;
  let mut doc = Doc { language: tt.attr("lang").map(str::to_string), ..Default::default() };

  let mut agents = Vec::new();
  tt.find_all("agent", &mut agents);
  for a in agents {
    if let Some(id) = a.attr("id") {
      let mut names = Vec::new();
      a.find_all("name", &mut names);
      let name = names.first().map(|n| n.text().trim().to_string()).unwrap_or_else(|| id.to_string());
      doc.agents.push((id.to_string(), name));
    }
  }

  let mut ps = Vec::new();
  tt.find_all("p", &mut ps);
  for p in ps {
    let (main, bg) = paragraph(p);
    doc.lines.push(main);
    doc.lines.extend(bg);
  }

  for (container, kind) in [("translation", Kind::Translation), ("transliteration", Kind::Romanized)] {
    let mut blocks = Vec::new();
    tt.find_all(container, &mut blocks);
    for block in blocks {
      let Some(lang) = block.attr("lang") else { continue };
      let mut texts = Vec::new();
      block.find_all("text", &mut texts);
      let lines = texts
        .iter()
        .map(|t| {
          let (mut line, _) = paragraph(t);
          line.key = t.attr("for").map(str::to_string);
          line
        })
        .collect();
      doc.extra.push(ExtraLayer {
        kind,
        language: lang.to_string(),
        doc: Doc { lines, language: Some(lang.to_string()), ..Default::default() },
      });
    }
  }
  Some(doc)
}

/// Convierte un `<p>` (o un `<text>` de una capa extra) en su linea y las
/// lineas de coro de fondo que tenga dentro.
fn paragraph(p: &Element) -> (Line, Vec<Line>) {
  let key = p.attr("key").map(str::to_string);
  let mut line = Line {
    key: key.clone(),
    start_ms: p.attr("begin").and_then(parse_time),
    end_ms: p.attr("end").and_then(parse_time),
    agent: p.attr("agent").map(str::to_string),
    ..Default::default()
  };
  let mut words: Vec<Word> = Vec::new();
  let mut background = Vec::new();
  for node in &p.children {
    match node {
      Node::Text(t) => {
        line.text.push_str(t);
        // El espacio entre spans pertenece a la palabra anterior.
        if let Some(last) = words.last_mut() {
          last.text.push_str(t);
        }
      }
      Node::Element(span) if span.name == "span" && span.attr("role") == Some("x-bg") => {
        let (mut bg, _) = paragraph(span);
        bg.background = true;
        bg.agent = line.agent.clone();
        bg.key = key.as_ref().map(|k| format!("{k}-bg"));
        bg.text = bg.text.trim().to_string();
        background.push(bg);
      }
      Node::Element(span) if span.name == "span" => {
        let text = span.text();
        line.text.push_str(&text);
        line.fragments += 1;
        if let Some(start) = span.attr("begin").and_then(parse_time) {
          words.push(Word { start_ms: start, end_ms: span.attr("end").and_then(parse_time), text });
        }
      }
      Node::Element(other) => line.text.push_str(&other.text()),
    }
  }
  line.text = line.text.split_whitespace().collect::<Vec<_>>().join(" ");
  for w in &mut words {
    let trailing_space = w.text.ends_with(char::is_whitespace);
    w.text = w.text.split_whitespace().collect::<Vec<_>>().join(" ");
    if trailing_space {
      w.text.push(' ');
    }
  }
  if let Some(last) = words.last_mut() {
    last.text = last.text.trim_end().to_string();
  }
  if !words.is_empty() {
    line.words = Some(words);
  }
  // Una linea de coro hereda tiempos de sus palabras si no los trae.
  for bg in &mut background {
    if bg.start_ms.is_none() {
      bg.start_ms = bg.words.as_ref().and_then(|w| w.first()).map(|w| w.start_ms);
      bg.end_ms = bg.words.as_ref().and_then(|w| w.last()).and_then(|w| w.end_ms);
    }
  }
  (line, background)
}

/// Espacio de nombres de los metadatos propios de ketai en un TTML.
const KETAI_NS: &str = "https://github.com/4t-ritch/ketai";

/// Huella de origen guardada por `write` en un TTML generado, si la tiene.
pub fn source_of(text: &str) -> Option<String> {
  let tag = &text[text.find("<ketai:source")?..];
  let tag = &tag[..tag.find('>')?];
  let value = &tag[tag.find("fingerprint=\"")? + "fingerprint=\"".len()..];
  Some(value[..value.find('"')?].to_string())
}

/// Romanizacion que ketai escribe junto a la letra original.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RomanizedLayer {
  /// Huella de la letra de la que sale (ver `lyrics::fingerprint`). Se
  /// guarda en el archivo para saber si quedo vieja sin mirar fechas.
  pub source: Option<String>,
  /// Etiqueta de idioma, por ejemplo `ko-Latn`.
  pub language: String,
  /// Una entrada por linea del original, en el mismo orden.
  pub lines: Vec<RomanizedLine>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RomanizedLine {
  pub text: String,
  /// Palabras con tiempo: (inicio_ms, fin_ms, texto).
  pub words: Option<Vec<(u64, u64, String)>>,
}

fn escape(s: &str) -> String {
  quick_xml::escape::escape(s).into_owned()
}

fn time(ms: u64) -> String {
  format!("{}.{:03}", ms / 1000, ms % 1000)
}

/// Escribe un `<span begin end>` por palabra; el espacio final de la palabra
/// queda fuera del span, como lo espera `parse`.
fn spans(out: &mut String, words: impl Iterator<Item = (u64, Option<u64>, String)>) {
  for (start, end, text) in words {
    let trimmed = text.trim_end();
    out.push_str(&format!("<span begin=\"{}\"", time(start)));
    if let Some(end) = end {
      out.push_str(&format!(" end=\"{}\"", time(end)));
    }
    out.push_str(&format!(">{}</span>{}", escape(trimmed), &text[trimmed.len()..]));
  }
}

fn timing_attrs(start: Option<u64>, end: Option<u64>) -> String {
  let mut s = String::new();
  if let Some(b) = start {
    s.push_str(&format!(" begin=\"{}\"", time(b)));
  }
  if let Some(e) = end {
    s.push_str(&format!(" end=\"{}\"", time(e)));
  }
  s
}

/// Genera un TTML con la letra original y su romanizacion en
/// `<transliterations>`, legible por `parse`. Las lineas de coro de fondo se
/// escriben dentro de su linea principal; su romanizacion no se escribe.
/// El offset del documento no se guarda (TTML no lo tiene).
pub fn write(original: &Doc, romanized: &RomanizedLayer) -> String {
  // Clave de cada linea principal, junto con su indice en el original.
  let mut mains: Vec<(usize, String)> = Vec::new();
  for (i, line) in original.lines.iter().enumerate() {
    if !line.background {
      mains.push((i, line.key.clone().unwrap_or_else(|| format!("L{}", mains.len() + 1))));
    }
  }

  let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
  out.push_str(
    "<tt xmlns=\"http://www.w3.org/ns/ttml\" xmlns:ttm=\"http://www.w3.org/ns/ttml#metadata\" \
     xmlns:itunes=\"http://music.apple.com/lyric-ttml-internal\"",
  );
  if let Some(lang) = &original.language {
    out.push_str(&format!(" xml:lang=\"{}\"", escape(lang)));
  }
  out.push_str(">\n<head><metadata>\n");
  if let Some(fp) = &romanized.source {
    out.push_str(&format!("<ketai:source xmlns:ketai=\"{KETAI_NS}\" fingerprint=\"{}\"/>\n", escape(fp)));
  }
  for (id, name) in &original.agents {
    out.push_str(&format!(
      "<ttm:agent type=\"person\" xml:id=\"{}\"><ttm:name type=\"full\">{}</ttm:name></ttm:agent>\n",
      escape(id),
      escape(name)
    ));
  }
  out.push_str("<iTunesMetadata xmlns=\"http://music.apple.com/lyric-ttml-internal\"><transliterations>");
  out.push_str(&format!("<transliteration xml:lang=\"{}\">\n", escape(&romanized.language)));
  for (i, key) in &mains {
    let Some(ro) = romanized.lines.get(*i) else { continue };
    out.push_str(&format!("<text for=\"{}\">", escape(key)));
    match &ro.words {
      Some(words) if !words.is_empty() => {
        // Espacios entre palabras segun el texto de la linea.
        let n = words.len();
        spans(
          &mut out,
          words.iter().enumerate().map(|(j, (s, e, t))| {
            let t = t.trim();
            let text = if j + 1 < n && ro.text.contains(&format!("{t} ")) { format!("{t} ") } else { t.to_string() };
            (*s, Some(*e), text)
          }),
        );
      }
      _ => out.push_str(&escape(&ro.text)),
    }
    out.push_str("</text>\n");
  }
  out.push_str("</transliteration></transliterations></iTunesMetadata>\n</metadata></head>\n<body><div>\n");

  for (n, (i, key)) in mains.iter().enumerate() {
    let line = &original.lines[*i];
    out.push_str(&format!("<p{} itunes:key=\"{}\"", timing_attrs(line.start_ms, line.end_ms), escape(key)));
    if let Some(agent) = &line.agent {
      out.push_str(&format!(" ttm:agent=\"{}\"", escape(agent)));
    }
    out.push('>');
    write_body(&mut out, line);
    // Lineas de coro que siguen a esta principal.
    let next = mains.get(n + 1).map_or(original.lines.len(), |(j, _)| *j);
    for bg in &original.lines[i + 1..next] {
      out.push_str(&format!("<span ttm:role=\"x-bg\"{}>", timing_attrs(bg.start_ms, bg.end_ms)));
      write_body(&mut out, bg);
      out.push_str("</span>");
    }
    out.push_str("</p>\n");
  }
  out.push_str("</div></body>\n</tt>\n");
  out
}

/// Contenido de una linea: sus palabras con tiempo o su texto.
fn write_body(out: &mut String, line: &Line) {
  match &line.words {
    Some(words) if !words.is_empty() => spans(out, words.iter().map(|w| (w.start_ms, w.end_ms, w.text.clone()))),
    _ => out.push_str(&escape(&line.text)),
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::lyrics::Timing;

  const SAMPLE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<tt xmlns="http://www.w3.org/ns/ttml" xmlns:ttm="http://www.w3.org/ns/ttml#metadata"
    xmlns:itunes="http://music.apple.com/lyric-ttml-internal" xml:lang="ja">
  <head>
    <metadata>
      <ttm:agent type="person" xml:id="v1"><ttm:name type="full">Lead</ttm:name></ttm:agent>
      <ttm:agent type="person" xml:id="v2"/>
      <iTunesMetadata xmlns="http://music.apple.com/lyric-ttml-internal">
        <translations>
          <translation type="replacement" xml:lang="es">
            <text for="L1">tu voz</text>
            <text for="L2">otra</text>
          </translation>
        </translations>
        <transliterations>
          <transliteration xml:lang="ja-Latn">
            <text for="L1"><span begin="12.000" end="12.600">kimi</span> <span begin="12.600" end="12.900">no</span></text>
          </transliteration>
        </transliterations>
      </iTunesMetadata>
    </metadata>
  </head>
  <body>
    <div>
      <p begin="12.000" end="15.500" itunes:key="L1" ttm:agent="v1"><span begin="12.000" end="12.600">君</span><span begin="12.600" end="12.900">の</span>
        <span ttm:role="x-bg"><span begin="13.000" end="13.400">(ah)</span></span></p>
      <p begin="00:16.000" end="00:18.000" itunes:key="L2" ttm:agent="v2">plain &amp; simple</p>
    </div>
  </body>
</tt>"#;

  #[test]
  fn parses_lines_words_agents_and_background() {
    let doc = parse(SAMPLE).unwrap();
    assert_eq!(doc.language.as_deref(), Some("ja"));
    assert_eq!(doc.agents, [("v1".to_string(), "Lead".to_string()), ("v2".to_string(), "v2".to_string())]);
    assert_eq!(doc.lines.len(), 3);

    let l1 = &doc.lines[0];
    assert_eq!((l1.key.as_deref(), l1.start_ms, l1.end_ms), (Some("L1"), Some(12000), Some(15500)));
    assert_eq!(l1.text, "君の");
    assert_eq!(l1.agent.as_deref(), Some("v1"));
    let words: Vec<&str> = l1.words.as_ref().unwrap().iter().map(|w| w.text.as_str()).collect();
    assert_eq!(words, ["君", "の"]);

    let bg = &doc.lines[1];
    assert!(bg.background);
    assert_eq!((bg.text.as_str(), bg.start_ms, bg.end_ms), ("(ah)", Some(13000), Some(13400)));
    assert_eq!(bg.key.as_deref(), Some("L1-bg"));

    let l2 = &doc.lines[2];
    assert_eq!((l2.text.as_str(), l2.start_ms, l2.words.is_none()), ("plain & simple", Some(16000), true));
    assert_eq!(doc.timing(), Timing::Word);
  }

  #[test]
  fn parses_translations_and_transliterations() {
    let doc = parse(SAMPLE).unwrap();
    assert_eq!(doc.extra.len(), 2);
    let es = doc.extra.iter().find(|e| e.kind == Kind::Translation).unwrap();
    assert_eq!(es.language, "es");
    let got: Vec<(Option<&str>, &str)> = es.doc.lines.iter().map(|l| (l.key.as_deref(), l.text.as_str())).collect();
    assert_eq!(got, [(Some("L1"), "tu voz"), (Some("L2"), "otra")]);

    let ro = doc.extra.iter().find(|e| e.kind == Kind::Romanized).unwrap();
    assert_eq!(ro.language, "ja-Latn");
    let line = &ro.doc.lines[0];
    assert_eq!(line.text, "kimi no");
    let words: Vec<(u64, &str)> = line.words.as_ref().unwrap().iter().map(|w| (w.start_ms, w.text.as_str())).collect();
    assert_eq!(words, [(12000, "kimi "), (12600, "no")]);
  }

  fn word(start_ms: u64, end_ms: u64, text: &str) -> Word {
    Word { start_ms, end_ms: Some(end_ms), text: text.into() }
  }

  #[test]
  fn write_round_trips_word_timing() {
    let original = Doc {
      language: Some("ko".into()),
      agents: vec![("v1".into(), "Lead".into())],
      lines: vec![
        Line {
          start_ms: Some(1000),
          end_ms: Some(2500),
          text: "안녕 하세요".into(),
          words: Some(vec![word(1000, 1500, "안녕 "), word(1500, 2500, "하세요")]),
          agent: Some("v1".into()),
          fragments: 2,
          ..Default::default()
        },
        Line {
          start_ms: Some(61000),
          end_ms: Some(62000),
          text: "사랑".into(),
          words: Some(vec![word(61000, 62000, "사랑")]),
          fragments: 1,
          ..Default::default()
        },
      ],
      ..Default::default()
    };
    let ro = RomanizedLayer {
      source: None,
      language: "ko-Latn".into(),
      lines: vec![
        RomanizedLine {
          text: "annyeong haseyo".into(),
          words: Some(vec![(1000, 1500, "annyeong".into()), (1500, 2500, "haseyo".into())]),
        },
        RomanizedLine { text: "sarang".into(), words: Some(vec![(61000, 62000, "sarang".into())]) },
      ],
    };
    let back = parse(&write(&original, &ro)).unwrap();
    assert_eq!(back.language.as_deref(), Some("ko"));
    assert_eq!(back.agents, original.agents);
    assert_eq!(back.lines.len(), 2);
    for (got, want) in back.lines.iter().zip(&original.lines) {
      assert_eq!((got.start_ms, got.end_ms, &got.text, &got.words), (want.start_ms, want.end_ms, &want.text, &want.words));
      assert_eq!(got.agent, want.agent);
      assert!(got.key.is_some());
    }
    assert_eq!(back.extra.len(), 1);
    let layer = &back.extra[0];
    assert_eq!((layer.kind, layer.language.as_str()), (Kind::Romanized, "ko-Latn"));
    let keys: Vec<_> = back.lines.iter().map(|l| l.key.clone()).collect();
    let ro_keys: Vec<_> = layer.doc.lines.iter().map(|l| l.key.clone()).collect();
    assert_eq!(keys, ro_keys);
    assert_eq!(layer.doc.lines[0].text, "annyeong haseyo");
    let words: Vec<(u64, Option<u64>, &str)> =
      layer.doc.lines[0].words.as_ref().unwrap().iter().map(|w| (w.start_ms, w.end_ms, w.text.as_str())).collect();
    assert_eq!(words, [(1000, Some(1500), "annyeong "), (1500, Some(2500), "haseyo")]);
    assert_eq!(layer.doc.lines[1].words.as_ref().unwrap()[0].start_ms, 61000);
  }

  #[test]
  fn write_round_trips_line_timing_and_escapes() {
    let original = Doc {
      lines: vec![Line {
        key: Some("K\"1".into()),
        start_ms: Some(500),
        end_ms: Some(900),
        text: "a < b & \"c\" 'd'".into(),
        ..Default::default()
      }],
      ..Default::default()
    };
    let ro = RomanizedLayer {
      source: None,
      language: "ja-Latn".into(),
      lines: vec![RomanizedLine { text: "x > y & 'z'".into(), words: None }],
    };
    let back = parse(&write(&original, &ro)).unwrap();
    let l = &back.lines[0];
    assert_eq!((l.key.as_deref(), l.start_ms, l.end_ms, l.text.as_str()), (Some("K\"1"), Some(500), Some(900), "a < b & \"c\" 'd'"));
    assert!(l.words.is_none());
    let r = &back.extra[0].doc.lines[0];
    assert_eq!((r.key.as_deref(), r.text.as_str(), r.words.is_none()), (Some("K\"1"), "x > y & 'z'", true));
  }

  #[test]
  fn rejects_non_ttml() {
    assert!(parse("[00:01.00]lrc").is_none());
    assert!(parse("<html><body>x</body></html>").is_none());
    assert!(parse("<tt><p>unclosed</tt>").is_none());
  }

  #[test]
  fn the_source_fingerprint_travels_inside_the_file() {
    let doc = super::super::lrc::parse("[00:01.00]사랑해\n").unwrap();
    let fp = super::super::fingerprint(&doc);
    let ro = RomanizedLayer { source: Some(fp.clone()), language: "ko-Latn".into(), lines: vec![RomanizedLine { text: "saranghae".into(), words: None }] };
    let text = write(&doc, &ro);
    assert_eq!(source_of(&text).as_deref(), Some(fp.as_str()));
    // El archivo se sigue leyendo igual.
    assert_eq!(parse(&text).unwrap().lines[0].text, "사랑해");
    assert_eq!(source_of("<tt></tt>"), None);
  }

  #[test]
  fn the_fingerprint_changes_with_text_or_timing_only() {
    let fp = |src: &str| super::super::fingerprint(&super::super::lrc::parse(src).unwrap());
    assert_eq!(fp("[00:01.00]a\n"), fp("[00:01.00]a\n"));
    assert_ne!(fp("[00:01.00]a\n"), fp("[00:01.00]b\n"));
    assert_ne!(fp("[00:01.00]a\n"), fp("[00:02.00]a\n"));
  }
}
