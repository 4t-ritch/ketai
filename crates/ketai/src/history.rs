//! Historial de reproducciones de la PC (`data_dir()/history.db`).
//!
//! Un thread propio es dueno de la base: el loop central y el servidor de
//! sync le mandan pedidos por un canal (`HistoryGate`) y nunca tocan el disco
//! ni calculan hashes. Anotar es "dispara y olvida"; el intercambio con el
//! telefono (`POST /plays`) espera la respuesta.

use std::{
  path::PathBuf,
  sync::mpsc::{self, Sender},
  thread,
  time::Duration,
};

use ketai_core::history::{History, NewPlay, Play, Search};
use serde_json::{Value, json};

/// Tope de reproducciones por respuesta de `POST /plays`.
pub const MAX_LIMIT: u32 = 1000;

/// Pedido de intercambio del telefono (cuerpo de `POST /plays`).
#[derive(Debug, Default)]
pub struct Exchange {
  /// Id del dispositivo que pregunta: sus reproducciones no se le devuelven.
  pub device: String,
  /// Cursor de la PC desde donde seguir (0: desde el principio).
  pub after: i64,
  pub limit: u32,
  pub plays: Vec<Play>,
  /// Cursor de busquedas de la PC; None: un telefono de antes, que no
  /// manda ni recibe busquedas.
  pub searches_after: Option<i64>,
  /// Busquedas del telefono (cada una un registro, aunque se repita).
  pub searches: Vec<Search>,
}

impl Exchange {
  /// None si el cuerpo no tiene la forma pedida.
  pub fn parse(body: &[u8]) -> Option<Self> {
    let v: Value = serde_json::from_slice(body).ok()?;
    Some(Self {
      device: v.get("device")?.as_str()?.to_string(),
      after: match v.get("after") {
        None | Some(Value::Null) => 0,
        Some(a) => a.as_i64()?,
      },
      limit: u32::try_from(v.get("limit")?.as_u64()?).unwrap_or(u32::MAX),
      plays: match v.get("plays") {
        None | Some(Value::Null) => Vec::new(),
        Some(p) => serde_json::from_value(p.clone()).ok()?,
      },
      searches_after: match v.get("searches_after") {
        None | Some(Value::Null) => None,
        Some(a) => Some(a.as_i64()?),
      },
      searches: match v.get("searches") {
        None | Some(Value::Null) => Vec::new(),
        Some(p) => serde_json::from_value(p.clone()).ok()?,
      },
    })
  }
}

enum Request {
  Record { path: Option<PathBuf>, play: NewPlay },
  Exchange { req: Exchange, reply: Sender<Result<Value, String>> },
}

/// Llega al historial desde cualquier thread.
#[derive(Clone)]
pub struct HistoryGate {
  tx: Sender<Request>,
}

impl HistoryGate {
  /// Anota una reproduccion; el hash de `path` se calcula en el thread del
  /// historial. Si no se puede, se pierde sin molestar a quien reproduce.
  pub fn record(&self, path: Option<PathBuf>, play: NewPlay) {
    let _ = self.tx.send(Request::Record { path, play });
  }

  /// Une las del telefono y devuelve las de la PC (ver docs/protocol.md).
  pub fn exchange(&self, req: Exchange) -> Result<Value, String> {
    let (reply, rx) = mpsc::channel();
    self.tx.send(Request::Exchange { req, reply }).map_err(|_| "history is not available".to_string())?;
    rx.recv_timeout(Duration::from_secs(60)).map_err(|_| "history did not answer".to_string())?
  }
}

/// Arranca el thread con la base de `data_dir()`.
pub fn spawn() -> HistoryGate {
  spawn_with(crate::library::data_dir().map(|d| d.join("history.db")), crate::store::open_default)
}

/// Igual, con la ruta de la base y la biblioteca (para hashes) dadas.
pub fn spawn_with(path: Option<PathBuf>, open_store: fn() -> crate::store::Store) -> HistoryGate {
  let (tx, rx) = mpsc::channel::<Request>();
  thread::Builder::new()
    .name("ketai-history".into())
    .spawn(move || {
      let mut history = path.and_then(|p| {
        if let Some(dir) = p.parent() {
          let _ = std::fs::create_dir_all(dir);
        }
        History::open(&p).map_err(|e| eprintln!("ketaid: could not open history.db: {e}")).ok()
      });
      let store = open_store();
      for request in rx {
        match request {
          Request::Record { path, mut play } => {
            let Some(h) = history.as_ref() else { continue };
            if play.song_hash.is_none() {
              play.song_hash = path.and_then(|p| crate::sync::hash_cached(&store, &p)).map(|(hash, _)| hash);
            }
            if let Err(e) = h.record(play) {
              eprintln!("ketaid: could not save the play: {e}");
            }
          }
          Request::Exchange { req, reply } => {
            let _ = reply.send(match history.as_mut() {
              Some(h) => exchange(h, req),
              None => Err("history is not available".into()),
            });
          }
        }
      }
    })
    .expect("spawn history thread");
  HistoryGate { tx }
}

fn exchange(history: &mut History, req: Exchange) -> Result<Value, String> {
  let db = |e: ketai_core::history::Error| format!("history database: {e}");
  let merged = history.merge(&req.plays).map_err(db)?;
  let limit = req.limit.clamp(1, MAX_LIMIT);
  let (all, cursor) = history.since(req.after, limit).map_err(db)?;
  // El cursor avanza sobre todo lo leido; lo del propio telefono no se le
  // devuelve, pero igual se salta.
  let plays: Vec<Play> = all.into_iter().filter(|p| p.device != req.device).collect();
  let mut more = !history.since(cursor, 1).map_err(db)?.0.is_empty();
  let mut reply = json!({"plays": plays, "cursor": cursor, "merged": merged});
  // Busquedas: igual que las reproducciones, con su propio cursor. Solo si
  // el telefono las pide (uno de antes no sabe de ellas).
  if let Some(after) = req.searches_after {
    let searches_merged = history.merge_searches(&req.searches).map_err(db)?;
    let (all, searches_cursor) = history.searches_since(after, limit).map_err(db)?;
    let searches: Vec<Search> = all.into_iter().filter(|s| s.device != req.device).collect();
    more |= !history.searches_since(searches_cursor, 1).map_err(db)?.0.is_empty();
    reply["searches"] = json!(searches);
    reply["searches_cursor"] = json!(searches_cursor);
    reply["searches_merged"] = json!(searches_merged);
  }
  reply["more"] = json!(more);
  Ok(reply)
}

/// Hora de la pared ahora: milisegundos desde 1970 (UTC) y la diferencia de
/// la hora local con UTC, en minutos.
pub fn wall_clock() -> (i64, Option<i32>) {
  let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
  (ms, local_offset_min(ms / 1000))
}

/// Diferencia de la zona horaria local con UTC en ese instante (segundos
/// desde 1970), en minutos; None si el sistema no la sabe.
fn local_offset_min(secs: i64) -> Option<i32> {
  // SAFETY: `localtime_r` solo escribe en el `tm` que le damos, y no usa
  // estado compartido (a diferencia de `localtime`).
  unsafe {
    let t: libc::time_t = secs as libc::time_t;
    let mut tm: libc::tm = std::mem::zeroed();
    if libc::localtime_r(&t, &mut tm).is_null() {
      return None;
    }
    Some((tm.tm_gmtoff / 60) as i32)
  }
}

/// La reproduccion en curso: acumula el tiempo escuchado y cuando empezo.
///
/// El reloj entra por parametro para poder probarla sin esperar.
pub struct CurrentPlay {
  path: Option<PathBuf>,
  file_name: String,
  title: Option<String>,
  artist: Option<String>,
  duration_ms: Option<i64>,
  listened_ms: u64,
  /// Desde cuando suena sin interrupcion; None en pausa.
  since: Option<std::time::Instant>,
  /// Inicio (UTC ms) y zona: se fijan la primera vez que suena.
  started: Option<(i64, Option<i32>)>,
}

impl CurrentPlay {
  /// None si la pista no es un archivo local (no hay nombre que guardar).
  pub fn new(track: &ketai_core::queue::Track) -> Option<Self> {
    let path = track.path.clone()?;
    let file_name = path.file_name()?.to_string_lossy().into_owned();
    Some(Self {
      path: Some(path),
      file_name,
      title: track.info.title.clone(),
      artist: track.info.artist.clone(),
      duration_ms: track.info.duration_ms.map(|d| d as i64),
      listened_ms: 0,
      since: None,
      started: None,
    })
  }

  /// Empieza (o sigue) a sonar. `wall` da la hora de pared solo la primera vez.
  pub fn resume(&mut self, now: std::time::Instant, wall: impl FnOnce() -> (i64, Option<i32>)) {
    if self.since.is_none() {
      self.since = Some(now);
    }
    if self.started.is_none() {
      self.started = Some(wall());
    }
  }

  /// Deja de sonar (pausa o fin): suma lo escuchado hasta ahora.
  pub fn pause(&mut self, now: std::time::Instant) {
    if let Some(since) = self.since.take() {
      self.listened_ms += now.saturating_duration_since(since).as_millis() as u64;
    }
  }

  /// Cierra la reproduccion; None si no se escucho nada.
  pub fn finish(mut self, now: std::time::Instant, ending: ketai_core::history::Ending) -> Option<(Option<PathBuf>, NewPlay)> {
    self.pause(now);
    if self.listened_ms == 0 {
      return None;
    }
    let (started_at, tz_offset_min) = self.started?;
    Some((
      self.path,
      NewPlay {
        song_hash: None,
        file_name: self.file_name,
        title: self.title,
        artist: self.artist,
        started_at,
        tz_offset_min,
        listened_ms: self.listened_ms as i64,
        duration_ms: self.duration_ms,
        ending,
        context_kind: None,
        context_id: None,
      },
    ))
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use ketai_core::history::Ending;
  use std::time::{Duration, Instant};

  fn current() -> CurrentPlay {
    CurrentPlay {
      path: Some(PathBuf::from("/m/a.ogg")),
      file_name: "a.ogg".into(),
      title: Some("A".into()),
      artist: Some("X".into()),
      duration_ms: Some(200_000),
      listened_ms: 0,
      since: None,
      started: None,
    }
  }

  #[test]
  fn listened_time_counts_only_while_sounding_and_start_is_the_first_sound() {
    let t0 = Instant::now();
    let ms = |n: u64| t0 + Duration::from_millis(n);
    let mut p = current();
    // Cargada en pausa: el tiempo pasa pero no se escucha nada.
    p.pause(ms(5_000));
    p.resume(ms(10_000), || (1_700_000_000_000, Some(-180)));
    p.pause(ms(13_000));
    // La segunda vez que suena no cambia el inicio ni la zona.
    p.resume(ms(20_000), || panic!("the start is fixed at the first sound"));
    let (path, play) = p.finish(ms(22_500), Ending::Skipped).unwrap();
    assert_eq!(path, Some(PathBuf::from("/m/a.ogg")));
    assert_eq!(play.listened_ms, 5_500);
    assert_eq!((play.started_at, play.tz_offset_min), (1_700_000_000_000, Some(-180)));
    assert_eq!(play.ending, Ending::Skipped);
    assert_eq!((play.file_name.as_str(), play.title.as_deref(), play.artist.as_deref()), ("a.ogg", Some("A"), Some("X")));
    assert_eq!(play.duration_ms, Some(200_000));
    assert_eq!((play.song_hash, play.context_kind, play.context_id), (None, None, None));
  }

  #[test]
  fn a_play_that_never_sounded_is_not_recorded() {
    let t0 = Instant::now();
    assert!(current().finish(t0 + Duration::from_secs(9), Ending::Stopped).is_none());
    let mut p = current();
    p.resume(t0, || (1, None));
    assert!(p.finish(t0, Ending::Completed).is_none(), "zero listened time");
  }

  #[test]
  fn the_local_offset_is_a_sane_number_of_minutes() {
    let (ms, offset) = wall_clock();
    assert!(ms > 1_700_000_000_000);
    let offset = offset.expect("the system knows its time zone");
    assert!((-14 * 60..=14 * 60).contains(&offset), "{offset}");
    assert_eq!(offset, local_offset_min(ms / 1000).unwrap());
  }

  fn plays_gate(dir: &std::path::Path) -> HistoryGate {
    spawn_with(Some(dir.join("history.db")), || crate::store::Store::open(std::path::Path::new(":memory:")).unwrap())
  }

  fn new_play(name: &str) -> NewPlay {
    NewPlay {
      song_hash: Some("ab".into()),
      file_name: name.into(),
      title: None,
      artist: None,
      started_at: 1,
      tz_offset_min: None,
      listened_ms: 10,
      duration_ms: None,
      ending: Ending::Completed,
      context_kind: None,
      context_id: None,
    }
  }

  #[test]
  fn recording_hashes_the_file_off_the_caller_and_stores_it() {
    let dir = std::env::temp_dir().join(format!("ketai-history-gate-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let audio = dir.join("s.ogg");
    std::fs::write(&audio, b"AUDIO").unwrap();
    let gate = plays_gate(&dir);
    let mut play = new_play("s.ogg");
    play.song_hash = None;
    gate.record(Some(audio), play);
    let got = gate.exchange(Exchange { device: "other".into(), after: 0, limit: 10, plays: vec![], ..Default::default() }).unwrap();
    let plays = got["plays"].as_array().unwrap();
    assert_eq!(plays.len(), 1);
    assert_eq!(plays[0]["song_hash"], ketai_core::sync::hash_bytes(b"AUDIO"));
    assert_eq!(plays[0]["file_name"], "s.ogg");
    let _ = std::fs::remove_dir_all(dir);
  }

  #[test]
  fn exchange_merges_pages_and_leaves_out_the_askers_own_plays() {
    let dir = std::env::temp_dir().join(format!("ketai-history-exchange-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let gate = plays_gate(&dir);
    for n in ["a", "b", "c"] {
      gate.record(None, new_play(n));
    }
    let phone = |n: u32| Play { id: format!("phone:{n}"), device: "phone".into(), play: new_play("p.ogg") };
    let ask = |after, limit, plays| gate.exchange(Exchange { device: "phone".into(), after, limit, plays, ..Default::default() }).unwrap();
    let first = ask(0, 2, vec![phone(1)]);
    assert_eq!(first["merged"], 1);
    assert_eq!(first["more"], true);
    let names = |v: &Value| v["plays"].as_array().unwrap().iter().map(|p| p["file_name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(names(&first), ["a", "b"]);
    // Segunda pagina: la ultima de la PC; la del telefono se salta.
    let second = ask(first["cursor"].as_i64().unwrap(), 2, vec![phone(1)]);
    assert_eq!(second["merged"], 0, "merging again adds nothing");
    assert_eq!(second["more"], false);
    assert_eq!(names(&second), ["c"]);
    assert!(second["plays"][0]["device"] != "phone");
    // Sin nada nuevo: vacio y el cursor no retrocede.
    let cursor = second["cursor"].as_i64().unwrap();
    let third = ask(cursor, 2, vec![]);
    assert_eq!((names(&third).len(), third["cursor"].as_i64().unwrap(), &third["more"]), (0, cursor, &json!(false)));
    // Un limite enorme se acota.
    assert_eq!(names(&ask(0, u32::MAX, vec![])).len(), 3);
    let _ = std::fs::remove_dir_all(dir);
  }

  #[test]
  fn exchange_merges_searches_and_returns_the_pcs_and_other_devices() {
    let dir = std::env::temp_dir().join(format!("ketai-history-searches-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let gate = plays_gate(&dir);
    let body = |after: i64, searches: Value| {
      json!({"device": "phone", "after": 0, "limit": 10, "searches_after": after, "searches": searches}).to_string()
    };
    let mine = json!([{"id": "phone:1", "device": "phone", "query": "twice", "searched_at": 5, "tz_offset_min": -360},
                      {"id": "phone:2", "device": "phone", "query": "twice", "searched_at": 6}]);
    let other = json!([{"id": "tablet:1", "device": "tablet", "query": "slowed", "searched_at": 7}]);
    // Otro telefono deja su busqueda en la PC.
    let first = gate.exchange(Exchange::parse(body(0, other).replace("\"phone\"", "\"tablet\"").as_bytes()).unwrap()).unwrap();
    assert_eq!(first["searches_merged"], 1);
    // El telefono manda las suyas (repetidas cuentan) y recibe las del otro, no las propias.
    let got = gate.exchange(Exchange::parse(body(0, mine.clone()).as_bytes()).unwrap()).unwrap();
    assert_eq!(got["searches_merged"], 2);
    let queries: Vec<_> = got["searches"].as_array().unwrap().iter().map(|s| s["query"].as_str().unwrap().to_string()).collect();
    assert_eq!(queries, ["slowed"]);
    assert_eq!(got["more"], false);
    // Repetir no duplica y el cursor no retrocede.
    let cursor = got["searches_cursor"].as_i64().unwrap();
    let again = gate.exchange(Exchange::parse(body(cursor, mine).as_bytes()).unwrap()).unwrap();
    assert_eq!((again["searches_merged"].as_i64(), again["searches_cursor"].as_i64()), (Some(0), Some(cursor)));
    // Un telefono de antes (sin `searches_after`) no recibe busquedas.
    let old = gate.exchange(Exchange::parse(br#"{"device":"old","limit":10}"#).unwrap()).unwrap();
    assert!(old.get("searches").is_none());
    let _ = std::fs::remove_dir_all(dir);
  }
}
