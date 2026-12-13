//! Historial de reproducciones (SQLite): cada reproduccion es un evento
//! inmutable con un id unico entre dispositivos. Sincronizar es unir
//! conjuntos (`merge` inserta lo que falta e ignora lo que ya esta), asi da
//! igual el orden y repetir no duplica: entre telefono y PC o contra un
//! servidor propio. `since` entrega lo recibido despues de un cursor local
//! para sincronizar de a partes.

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

/// Como termino una reproduccion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Ending {
  /// Llego al final.
  Completed,
  /// Se paso a otra antes del final.
  Skipped,
  /// Se detuvo (se cerro la app, se cambio la cola...).
  Stopped,
}

impl Ending {
  fn as_str(self) -> &'static str {
    match self {
      Ending::Completed => "completed",
      Ending::Skipped => "skipped",
      Ending::Stopped => "stopped",
    }
  }

  fn parse(s: &str) -> Ending {
    match s {
      "completed" => Ending::Completed,
      "skipped" => Ending::Skipped,
      _ => Ending::Stopped,
    }
  }
}

/// Una reproduccion nueva, antes de tener id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewPlay {
  /// Hash del contenido (SHA-256), si se conoce: la misma cancion en otro
  /// dispositivo tiene el mismo.
  pub song_hash: Option<String>,
  pub file_name: String,
  pub title: Option<String>,
  pub artist: Option<String>,
  /// Inicio, en milisegundos desde 1970 (UTC).
  pub started_at: i64,
  /// Diferencia de la hora local con UTC en ese momento, en minutos: el
  /// resumen del ano agrupa por dia y hora del lugar donde se escucho.
  #[serde(default)]
  pub tz_offset_min: Option<i32>,
  /// Tiempo realmente escuchado (sin contar pausas ni saltos).
  pub listened_ms: i64,
  pub duration_ms: Option<i64>,
  pub ending: Ending,
  /// Desde donde se reprodujo: "playlist", "group", "folder"...
  pub context_kind: Option<String>,
  /// Id de ese origen (uid de la playlist o del grupo).
  pub context_id: Option<String>,
}

/// Una reproduccion guardada: la nueva mas su id y el dispositivo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Play {
  /// Unico entre dispositivos: `<dispositivo>:<numero local>`.
  pub id: String,
  pub device: String,
  #[serde(flatten)]
  pub play: NewPlay,
}

/// Una busqueda nueva, antes de tener id. Cada busqueda es un registro
/// aparte, aunque el texto se repita: el resumen del ano cuenta cuantas veces.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewSearch {
  pub query: String,
  /// Cuando se busco, en milisegundos desde 1970 (UTC).
  pub searched_at: i64,
  #[serde(default)]
  pub tz_offset_min: Option<i32>,
}

/// Una busqueda guardada: la nueva mas su id y el dispositivo que la hizo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Search {
  /// Unico entre dispositivos: `<dispositivo>:<numero local>`.
  pub id: String,
  pub device: String,
  #[serde(flatten)]
  pub search: NewSearch,
}

/// Error de la base (re-exportado: quien usa el historial no depende de rusqlite).
pub use rusqlite::Error;

pub type Result<T> = rusqlite::Result<T>;

const SCHEMA: &[&str] = &["CREATE TABLE meta (key TEXT PRIMARY KEY NOT NULL, value TEXT NOT NULL);
   CREATE TABLE plays (
     seq INTEGER PRIMARY KEY AUTOINCREMENT,
     id TEXT NOT NULL UNIQUE,
     device TEXT NOT NULL,
     song_hash TEXT,
     file_name TEXT NOT NULL,
     title TEXT,
     artist TEXT,
     started_at INTEGER NOT NULL,
     listened_ms INTEGER NOT NULL,
     duration_ms INTEGER,
     ending TEXT NOT NULL,
     context_kind TEXT,
     context_id TEXT
   );
   CREATE INDEX plays_song ON plays(song_hash);
   CREATE INDEX plays_file ON plays(file_name);
   CREATE INDEX plays_started ON plays(started_at);",
  "ALTER TABLE plays ADD COLUMN tz_offset_min INTEGER;",
  // Busquedas: se sincronizan como las reproducciones. `search_hidden` es
  // solo de este dispositivo (lo que se quito de recientes) y no viaja.
  "CREATE TABLE searches (
     seq INTEGER PRIMARY KEY AUTOINCREMENT,
     id TEXT NOT NULL UNIQUE,
     device TEXT NOT NULL,
     query TEXT NOT NULL,
     searched_at INTEGER NOT NULL,
     tz_offset_min INTEGER
   );
   CREATE INDEX searches_device ON searches(device, searched_at);
   CREATE TABLE search_hidden (query_key TEXT PRIMARY KEY NOT NULL, hidden_at INTEGER NOT NULL);"];

pub struct History {
  conn: Connection,
  device: String,
}

impl History {
  /// Abre (o crea) la base en `path`.
  pub fn open(path: &Path) -> Result<Self> {
    Self::init(Connection::open(path)?)
  }

  /// Base en memoria (pruebas).
  pub fn in_memory() -> Result<Self> {
    Self::init(Connection::open_in_memory()?)
  }

  fn init(mut conn: Connection) -> Result<Self> {
    conn.pragma_update(None, "journal_mode", "WAL")?;
    let version: usize = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    for (i, step) in SCHEMA.iter().enumerate().skip(version) {
      let tx = conn.transaction()?;
      tx.execute_batch(step)?;
      tx.pragma_update(None, "user_version", i + 1)?;
      tx.commit()?;
    }
    let saved: Option<String> = conn.query_row("SELECT value FROM meta WHERE key = 'device'", [], |r| r.get(0)).optional()?;
    let device = match saved {
      Some(d) => d,
      None => {
        let d = new_device_id();
        conn.execute("INSERT INTO meta (key, value) VALUES ('device', ?1)", params![d])?;
        d
      }
    };
    Ok(Self { conn, device })
  }

  /// Id de este dispositivo: se crea una vez y no cambia.
  pub fn device(&self) -> &str {
    &self.device
  }

  /// Guarda una reproduccion de este dispositivo.
  pub fn record(&self, play: NewPlay) -> Result<Play> {
    // El numero local sale de un contador propio (no del rowid): una
    // reproduccion recibida de otro lado no gasta numeros de este.
    let tx = self.conn.unchecked_transaction()?;
    let next: i64 = tx
      .query_row("SELECT value FROM meta WHERE key = 'next'", [], |r| r.get::<_, String>(0))
      .optional()?
      .and_then(|v| v.parse().ok())
      .unwrap_or(1);
    // Si el contador se perdio o volvio atras (una copia de seguridad vieja),
    // sigue despues del mayor numero propio ya guardado: un id repetido se
    // perderia al unir con otro dispositivo.
    let prefix = format!("{}:", self.device);
    let max_own: Option<i64> = tx.query_row(
      "SELECT MAX(CAST(substr(id, ?2) AS INTEGER)) FROM plays WHERE device = ?1 AND substr(id, 1, ?3) = ?4",
      params![self.device, prefix.len() as i64 + 1, prefix.len() as i64, prefix],
      |r| r.get(0),
    )?;
    let next = next.max(max_own.map_or(1, |m| m + 1));
    tx.execute("INSERT OR REPLACE INTO meta (key, value) VALUES ('next', ?1)", params![(next + 1).to_string()])?;
    let saved = Play { id: format!("{}:{next}", self.device), device: self.device.clone(), play };
    // Sin OR IGNORE: un id propio repetido es un error, no un descarte.
    if insert(&tx, &saved)? == 0 {
      return Err(Error::SqliteFailure(rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CONSTRAINT), Some(format!("duplicate play id {}", saved.id))));
    }
    tx.commit()?;
    Ok(saved)
  }

  /// Agrega las de otro lado que falten; devuelve cuantas eran nuevas.
  pub fn merge(&mut self, plays: &[Play]) -> Result<usize> {
    let tx = self.conn.transaction()?;
    let mut added = 0;
    for p in plays {
      added += insert(&tx, p)?;
    }
    tx.commit()?;
    Ok(added)
  }

  /// Hasta `limit` reproducciones recibidas despues del cursor `after`
  /// (0: desde el principio), en el orden en que llegaron, y el cursor
  /// para pedir las siguientes.
  pub fn since(&self, after: i64, limit: u32) -> Result<(Vec<Play>, i64)> {
    let mut stmt = self.conn.prepare(
      "SELECT seq, id, device, song_hash, file_name, title, artist, started_at, listened_ms, duration_ms, ending,
              context_kind, context_id, tz_offset_min
       FROM plays WHERE seq > ?1 ORDER BY seq LIMIT ?2",
    )?;
    let mut cursor = after;
    let plays = stmt
      .query_map(params![after, limit], |r| {
        Ok((
          r.get::<_, i64>(0)?,
          Play {
            id: r.get(1)?,
            device: r.get(2)?,
            play: NewPlay {
              song_hash: r.get(3)?,
              file_name: r.get(4)?,
              title: r.get(5)?,
              artist: r.get(6)?,
              started_at: r.get(7)?,
              tz_offset_min: r.get(13)?,
              listened_ms: r.get(8)?,
              duration_ms: r.get(9)?,
              ending: Ending::parse(&r.get::<_, String>(10)?),
              context_kind: r.get(11)?,
              context_id: r.get(12)?,
            },
          },
        ))
      })?
      .map(|row| row.map(|(seq, p)| {
        cursor = seq;
        p
      }))
      .collect::<Result<Vec<_>>>()?;
    Ok((plays, cursor))
  }

  /// Guarda una busqueda de este dispositivo (siempre un registro nuevo).
  pub fn record_search(&self, search: NewSearch) -> Result<Search> {
    let tx = self.conn.unchecked_transaction()?;
    let next: i64 = tx
      .query_row("SELECT value FROM meta WHERE key = 'search_next'", [], |r| r.get::<_, String>(0))
      .optional()?
      .and_then(|v| v.parse().ok())
      .unwrap_or(1);
    // Como en `record`: nunca por debajo del mayor numero propio ya guardado.
    let prefix = format!("{}:", self.device);
    let max_own: Option<i64> = tx.query_row(
      "SELECT MAX(CAST(substr(id, ?2) AS INTEGER)) FROM searches WHERE device = ?1 AND substr(id, 1, ?3) = ?4",
      params![self.device, prefix.len() as i64 + 1, prefix.len() as i64, prefix],
      |r| r.get(0),
    )?;
    let next = next.max(max_own.map_or(1, |m| m + 1));
    tx.execute("INSERT OR REPLACE INTO meta (key, value) VALUES ('search_next', ?1)", params![(next + 1).to_string()])?;
    let saved = Search { id: format!("{}:{next}", self.device), device: self.device.clone(), search };
    if insert_search(&tx, &saved)? == 0 {
      return Err(Error::SqliteFailure(rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CONSTRAINT), Some(format!("duplicate search id {}", saved.id))));
    }
    tx.commit()?;
    Ok(saved)
  }

  /// Agrega las busquedas de otro lado que falten; devuelve cuantas eran nuevas.
  pub fn merge_searches(&mut self, searches: &[Search]) -> Result<usize> {
    let tx = self.conn.transaction()?;
    let mut added = 0;
    for s in searches {
      added += insert_search(&tx, s)?;
    }
    tx.commit()?;
    Ok(added)
  }

  /// Hasta `limit` busquedas recibidas despues del cursor `after`, en orden
  /// de llegada, y el cursor para pedir las siguientes.
  pub fn searches_since(&self, after: i64, limit: u32) -> Result<(Vec<Search>, i64)> {
    let mut stmt = self.conn.prepare(
      "SELECT seq, id, device, query, searched_at, tz_offset_min FROM searches WHERE seq > ?1 ORDER BY seq LIMIT ?2",
    )?;
    let mut cursor = after;
    let found = stmt
      .query_map(params![after, limit], |r| {
        Ok((
          r.get::<_, i64>(0)?,
          Search {
            id: r.get(1)?,
            device: r.get(2)?,
            search: NewSearch { query: r.get(3)?, searched_at: r.get(4)?, tz_offset_min: r.get(5)? },
          },
        ))
      })?
      .map(|row| row.map(|(seq, s)| {
        cursor = seq;
        s
      }))
      .collect::<Result<Vec<_>>>()?;
    Ok((found, cursor))
  }

  /// Busquedas recientes de ESTE dispositivo (no las de otros), la mas
  /// nueva primero, sin repetidas (sin importar mayusculas) y sin las que
  /// se quitaron despues de buscarlas por ultima vez.
  pub fn recent_searches(&self, limit: u32) -> Result<Vec<String>> {
    let cleared: i64 = self
      .conn
      .query_row("SELECT value FROM meta WHERE key = 'searches_cleared_at'", [], |r| r.get::<_, String>(0))
      .optional()?
      .and_then(|v| v.parse().ok())
      .unwrap_or(i64::MIN);
    let mut stmt = self.conn.prepare(
      "SELECT s.query FROM searches s
       JOIN (SELECT lower(query) AS k, MAX(seq) AS last FROM searches WHERE device = ?1 GROUP BY lower(query)) g ON s.seq = g.last
       LEFT JOIN search_hidden h ON h.query_key = g.k
       WHERE s.searched_at > ?2 AND (h.hidden_at IS NULL OR s.searched_at > h.hidden_at)
       ORDER BY s.searched_at DESC, s.seq DESC LIMIT ?3",
    )?;
    stmt.query_map(params![self.device, cleared, limit], |r| r.get(0))?.collect()
  }

  /// Quita una busqueda de las recientes de este dispositivo (los registros
  /// quedan). Si se vuelve a buscar despues de `at`, vuelve a aparecer.
  pub fn hide_search(&self, query: &str, at: i64) -> Result<()> {
    self.conn.execute(
      "INSERT OR REPLACE INTO search_hidden (query_key, hidden_at) VALUES (lower(?1), ?2)",
      params![query.trim(), at],
    )?;
    Ok(())
  }

  /// Quita todas las recientes de este dispositivo hasta `at` (los registros quedan).
  pub fn clear_searches(&self, at: i64) -> Result<()> {
    self.conn.execute("INSERT OR REPLACE INTO meta (key, value) VALUES ('searches_cleared_at', ?1)", params![at.to_string()])?;
    Ok(())
  }
}

/// Inserta la busqueda si el id no esta; devuelve 1 si era nueva.
fn insert_search(conn: &Connection, s: &Search) -> Result<usize> {
  conn.execute(
    "INSERT OR IGNORE INTO searches (id, device, query, searched_at, tz_offset_min) VALUES (?1, ?2, ?3, ?4, ?5)",
    params![s.id, s.device, s.search.query, s.search.searched_at, s.search.tz_offset_min],
  )
}

/// Inserta si el id no esta; devuelve 1 si era nueva.
fn insert(conn: &Connection, p: &Play) -> Result<usize> {
  let n = &p.play;
  conn.execute(
    "INSERT OR IGNORE INTO plays (id, device, song_hash, file_name, title, artist, started_at, listened_ms, duration_ms,
                                  ending, context_kind, context_id, tz_offset_min)
     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
    params![
      p.id, p.device, n.song_hash, n.file_name, n.title, n.artist, n.started_at, n.listened_ms, n.duration_ms,
      n.ending.as_str(), n.context_kind, n.context_id, n.tz_offset_min
    ],
  )
}

/// 128 bits al azar en hexadecimal (RandomState trae su propia semilla al
/// azar del sistema operativo; dos dispositivos no coinciden).
fn new_device_id() -> String {
  use std::hash::{BuildHasher, Hasher};
  let part = || {
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
    h.finish()
  };
  format!("{:016x}{:016x}", part(), part())
}

#[cfg(test)]
mod tests {
  use super::*;

  fn play(file: &str, at: i64) -> NewPlay {
    NewPlay {
      song_hash: Some(format!("hash-{file}")),
      file_name: file.into(),
      title: Some("t".into()),
      artist: None,
      started_at: at,
      tz_offset_min: Some(-360),
      listened_ms: 1000,
      duration_ms: Some(2000),
      ending: Ending::Skipped,
      context_kind: Some("playlist".into()),
      context_id: Some("uid1".into()),
    }
  }

  #[test]
  fn recorded_plays_come_back_in_order_with_unique_ids() {
    let h = History::in_memory().unwrap();
    let a = h.record(play("a.mp3", 10)).unwrap();
    let b = h.record(play("b.mp3", 20)).unwrap();
    assert_ne!(a.id, b.id);
    assert!(a.id.starts_with(h.device()));
    assert_eq!(a.device, h.device());
    let (all, cursor) = h.since(0, 100).unwrap();
    assert_eq!(all, vec![a.clone(), b.clone()]);
    let (rest, same) = h.since(cursor, 100).unwrap();
    assert!(rest.is_empty());
    assert_eq!(same, cursor);
    let (first, c1) = h.since(0, 1).unwrap();
    assert_eq!(first, vec![a]);
    assert_eq!(h.since(c1, 1).unwrap().0, vec![b]);
  }

  #[test]
  fn merge_adds_what_is_missing_and_repeating_changes_nothing() {
    let phone = History::in_memory().unwrap();
    let mut pc = History::in_memory().unwrap();
    assert_ne!(phone.device(), pc.device());
    let p = phone.record(play("a.mp3", 10)).unwrap();
    let q = pc.record(play("b.mp3", 20)).unwrap();
    assert_eq!(pc.merge(&[p.clone()]).unwrap(), 1);
    assert_eq!(pc.merge(&[p.clone(), q.clone()]).unwrap(), 0);
    let (all, _) = pc.since(0, 100).unwrap();
    assert_eq!(all, vec![q, p]);
  }

  #[test]
  fn plays_and_device_survive_reopening() {
    let dir = std::env::temp_dir().join(format!("ketai-history-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("history.db");
    let _ = std::fs::remove_file(&path);
    let (device, saved) = {
      let h = History::open(&path).unwrap();
      (h.device().to_string(), h.record(play("a.mp3", 10)).unwrap())
    };
    let h = History::open(&path).unwrap();
    assert_eq!(h.device(), device);
    let next = h.record(play("b.mp3", 20)).unwrap();
    assert_ne!(next.id, saved.id);
    assert_eq!(h.since(0, 100).unwrap().0, vec![saved, next]);
    std::fs::remove_dir_all(&dir).unwrap();
  }

  #[test]
  fn a_play_without_time_zone_still_merges() {
    let mut h = History::in_memory().unwrap();
    let json = r#"{"id":"x:1","device":"x","song_hash":null,"file_name":"a.mp3","title":null,"artist":null,
      "started_at":5,"listened_ms":1,"duration_ms":null,"ending":"completed","context_kind":null,"context_id":null}"#;
    let p: Play = serde_json::from_str(json).unwrap();
    assert_eq!(p.play.tz_offset_min, None);
    assert_eq!(h.merge(&[p.clone()]).unwrap(), 1);
    assert_eq!(h.since(0, 10).unwrap().0, vec![p]);
  }

  #[test]
  fn a_lost_counter_never_reuses_an_own_id() {
    let mut h = History::in_memory().unwrap();
    let own = Play { id: format!("{}:5", h.device()), device: h.device().into(), play: play("a.mp3", 1) };
    h.merge(&[own]).unwrap();
    h.conn.execute("DELETE FROM meta WHERE key = 'next'", []).unwrap();
    let new = h.record(play("b.mp3", 2)).unwrap();
    assert_eq!(new.id, format!("{}:6", h.device()));
    assert_eq!(h.since(0, 10).unwrap().0.len(), 2);
  }

  #[test]
  fn a_first_version_base_keeps_its_plays_after_upgrading() {
    let dir = std::env::temp_dir().join(format!("ketai-history-v1-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("history.db");
    let _ = std::fs::remove_file(&path);
    {
      let c = Connection::open(&path).unwrap();
      c.execute_batch(SCHEMA[0]).unwrap();
      c.pragma_update(None, "user_version", 1).unwrap();
      c.execute(
        "INSERT INTO plays (id, device, file_name, started_at, listened_ms, ending) VALUES ('old:1', 'old', 'a.mp3', 7, 1, 'completed')",
        [],
      )
      .unwrap();
    }
    let h = History::open(&path).unwrap();
    let new = h.record(play("b.mp3", 9)).unwrap();
    let (all, _) = h.since(0, 10).unwrap();
    assert_eq!(all.len(), 2);
    assert_eq!((all[0].id.as_str(), all[0].play.started_at, all[0].play.tz_offset_min), ("old:1", 7, None));
    assert_eq!(all[1], new);
    std::fs::remove_dir_all(&dir).unwrap();
  }

  fn search(h: &History, q: &str, at: i64) -> Search {
    h.record_search(NewSearch { query: q.into(), searched_at: at, tz_offset_min: Some(-360) }).unwrap()
  }

  #[test]
  fn every_search_is_a_new_record_even_when_repeated() {
    let h = History::in_memory().unwrap();
    let a = search(&h, "twice", 1);
    let b = search(&h, "twice", 2);
    assert_ne!(a.id, b.id);
    let (all, _) = h.searches_since(0, 10).unwrap();
    assert_eq!(all.len(), 2);
    assert!(all.iter().all(|s| s.device == h.device()));
  }

  #[test]
  fn recent_searches_are_only_this_device_newest_first_without_repeats() {
    let mut h = History::in_memory().unwrap();
    search(&h, "twice", 1);
    search(&h, "slowed", 2);
    search(&h, "Twice", 3);
    let other = Search { id: "pc:1".into(), device: "pc".into(), search: NewSearch { query: "nightcore".into(), searched_at: 9, tz_offset_min: None } };
    assert_eq!(h.merge_searches(std::slice::from_ref(&other)).unwrap(), 1);
    assert_eq!(h.merge_searches(&[other]).unwrap(), 0);
    assert_eq!(h.recent_searches(10).unwrap(), vec!["Twice".to_string(), "slowed".to_string()]);
    // Lo del otro dispositivo se guarda (para el resumen) aunque no se liste.
    assert_eq!(h.searches_since(0, 10).unwrap().0.len(), 4);
  }

  #[test]
  fn hiding_and_clearing_are_local_and_keep_the_records() {
    let h = History::in_memory().unwrap();
    search(&h, "twice", 1);
    search(&h, "slowed", 2);
    h.hide_search("TWICE", 5).unwrap();
    assert_eq!(h.recent_searches(10).unwrap(), vec!["slowed".to_string()]);
    // Buscarla otra vez despues de ocultarla la vuelve a mostrar.
    search(&h, "twice", 6);
    assert_eq!(h.recent_searches(10).unwrap(), vec!["twice".to_string(), "slowed".to_string()]);
    h.clear_searches(7).unwrap();
    assert!(h.recent_searches(10).unwrap().is_empty());
    assert_eq!(h.searches_since(0, 10).unwrap().0.len(), 3);
  }

  #[test]
  fn searches_since_pages_with_a_cursor() {
    let h = History::in_memory().unwrap();
    for i in 0..5 {
      search(&h, &format!("q{i}"), i);
    }
    let (first, cursor) = h.searches_since(0, 3).unwrap();
    assert_eq!(first.len(), 3);
    let (rest, _) = h.searches_since(cursor, 3).unwrap();
    assert_eq!(rest.iter().map(|s| s.search.query.as_str()).collect::<Vec<_>>(), vec!["q3", "q4"]);
  }
}
