//! Conformidad de eventos: `events.subscribe` / `events.unsubscribe` y la
//! seccion 6 de docs/protocol.md.

mod common;

use std::time::{Duration, Instant};

use common::{Client, Daemon, fixture_uri};
use serde_json::{Value, json};

/// Cliente que separa respuestas de eventos.
struct Watcher {
  client: Client,
  next_id: u64,
  events: Vec<Value>,
}

impl Watcher {
  fn new(daemon: &Daemon) -> Self {
    Self { client: daemon.connect(), next_id: 1000, events: Vec::new() }
  }

  fn call(&mut self, method: &str, params: Value) -> Value {
    self.next_id += 1;
    let id = self.next_id;
    let msg = json!({"id": id, "method": method, "params": params});
    self.client.send_raw(format!("{msg}\n").as_bytes());
    loop {
      let m = self.client.read_message().expect("connection closed");
      if m.get("event").is_some() {
        self.events.push(m);
      } else if m["id"] == id {
        assert!(m.get("error").is_none(), "unexpected error: {m}");
        return m["result"].clone();
      }
    }
  }

  fn call_raw(&mut self, method: &str, params: Value) -> Value {
    self.next_id += 1;
    let id = self.next_id;
    let msg = json!({"id": id, "method": method, "params": params});
    self.client.send_raw(format!("{msg}\n").as_bytes());
    loop {
      let m = self.client.read_message().expect("connection closed");
      if m.get("event").is_some() {
        self.events.push(m);
      } else if m["id"] == id {
        return m;
      }
    }
  }

  /// Espera un evento con ese nombre que cumpla la condicion. Lo consume.
  fn wait_event(&mut self, name: &str, timeout: Duration, cond: impl Fn(&Value) -> bool) -> Value {
    let deadline = Instant::now() + timeout;
    loop {
      if let Some(pos) = self.events.iter().position(|e| e["event"] == name && cond(&e["data"])) {
        return self.events.remove(pos);
      }
      assert!(Instant::now() < deadline, "event {name} never arrived; got {:?}", self.events);
      let remaining = deadline.saturating_duration_since(Instant::now()).max(Duration::from_millis(1));
      self.client.writer.set_read_timeout(Some(remaining)).unwrap();
      if let Some(m) = self.client.read_message() {
        self.events.push(m);
      }
    }
  }

  /// Junta todos los eventos que lleguen durante `window`.
  fn collect(&mut self, window: Duration) -> Vec<Value> {
    let deadline = Instant::now() + window;
    while Instant::now() < deadline {
      let remaining = deadline.saturating_duration_since(Instant::now()).max(Duration::from_millis(1));
      self.client.writer.set_read_timeout(Some(remaining)).unwrap();
      if let Some(m) = self.client.read_message() {
        self.events.push(m);
      }
    }
    self.client.writer.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    std::mem::take(&mut self.events)
  }

  fn subscribe(&mut self, topics: &[&str]) {
    assert_eq!(self.call("events.subscribe", json!({"topics": topics})), json!({}));
  }
}

fn names(events: &[Value]) -> Vec<String> {
  events.iter().map(|e| e["event"].as_str().unwrap_or("").to_string()).collect()
}

#[test]
fn subscribe_to_player_sends_current_state_right_away() {
  let daemon = Daemon::start();
  let mut w = Watcher::new(&daemon);
  w.subscribe(&["player"]);
  let ev = w.wait_event("player.state", Duration::from_secs(2), |_| true);
  assert_eq!(ev["data"]["status"], "stopped");
  assert!(ev.get("id").is_none(), "events carry no id");
}

#[test]
fn subscribe_validates_topics() {
  let daemon = Daemon::start();
  let mut w = Watcher::new(&daemon);
  for params in [json!({"topics": ["nope"]}), json!({"topics": []}), json!({}), json!({"topics": "player"})] {
    let reply = w.call_raw("events.subscribe", params);
    assert_eq!(reply["error"]["code"], -32602);
  }
  let reply = w.call_raw("events.unsubscribe", json!({"topics": ["nope"]}));
  assert_eq!(reply["error"]["code"], -32602);
}

#[test]
fn every_documented_topic_is_accepted() {
  let daemon = Daemon::start();
  let mut w = Watcher::new(&daemon);
  w.subscribe(&["player", "queue", "playlist", "output", "library", "lyrics", "cache"]);
}

#[test]
fn no_events_without_subscription() {
  let daemon = Daemon::start();
  let mut w = Watcher::new(&daemon);
  w.call("queue.add", json!({"uris": [fixture_uri("vorbis.ogg")]}));
  w.call("player.play", json!({}));
  assert!(w.collect(Duration::from_millis(1500)).is_empty());
}

#[test]
fn changes_by_another_client_reach_subscribers() {
  let daemon = Daemon::start();
  let mut watcher = Watcher::new(&daemon);
  watcher.subscribe(&["player", "queue"]);
  watcher.wait_event("player.state", Duration::from_secs(2), |_| true);

  let mut actor = Watcher::new(&daemon);
  actor.call("queue.add", json!({"uris": [fixture_uri("vorbis.ogg")]}));
  watcher.wait_event("queue.changed", Duration::from_secs(2), |d| *d == json!({}));

  actor.call("player.play", json!({}));
  let ev = watcher.wait_event("track.changed", Duration::from_secs(2), |_| true);
  assert_eq!(ev["data"]["track"]["uri"], fixture_uri("vorbis.ogg"));
  watcher.wait_event("player.state", Duration::from_secs(2), |d| d["status"] == "playing");

  actor.call("player.set_volume", json!({"volume": 0.3}));
  watcher.wait_event("player.state", Duration::from_secs(2), |d| d["volume"] == 0.3);

  // El actor no se suscribio: no recibe nada.
  assert!(actor.events.is_empty());
}

#[test]
fn only_subscribed_topics_are_delivered() {
  let daemon = Daemon::start();
  let mut w = Watcher::new(&daemon);
  w.subscribe(&["queue"]);
  w.call("queue.add", json!({"uris": [fixture_uri("vorbis.ogg")]}));
  w.call("player.play", json!({}));
  let got = w.collect(Duration::from_millis(1200));
  assert_eq!(names(&got), ["queue.changed"]);
}

#[test]
fn position_events_are_at_most_one_per_second() {
  let daemon = Daemon::start();
  let mut w = Watcher::new(&daemon);
  w.call("queue.add", json!({"uris": [fixture_uri("vorbis.ogg"), fixture_uri("opus.ogg")]}));
  w.subscribe(&["player"]);
  w.call("player.play", json!({}));
  let got = w.collect(Duration::from_millis(3000));
  let positions: Vec<&Value> = got.iter().filter(|e| e["event"] == "player.position").collect();
  assert!(positions.len() >= 2, "expected position updates, got {:?}", names(&got));
  assert!(positions.len() <= 4, "too many position updates: {}", positions.len());
  for p in &positions {
    assert!(p["data"]["position_ms"].is_u64());
  }
}

#[test]
fn seek_reports_position_immediately() {
  let daemon = Daemon::start();
  let mut w = Watcher::new(&daemon);
  w.call("queue.add", json!({"uris": [fixture_uri("vorbis.ogg")]}));
  w.call("player.play", json!({}));
  w.call("player.pause", json!({}));
  w.subscribe(&["player"]);
  w.call("player.seek", json!({"position_ms": 1000}));
  let ev = w.wait_event("player.position", Duration::from_millis(500), |_| true);
  let pos = ev["data"]["position_ms"].as_u64().unwrap();
  assert!((900..1200).contains(&pos), "position {pos}");
}

#[test]
fn track_end_emits_track_changed_and_queue_end_emits_stopped() {
  let daemon = Daemon::start();
  let mut w = Watcher::new(&daemon);
  w.call("queue.add", json!({"uris": [fixture_uri("vorbis.ogg"), fixture_uri("opus.ogg")]}));
  w.call("player.play", json!({}));
  w.subscribe(&["player"]);
  let ev = w.wait_event("track.changed", Duration::from_secs(5), |_| true);
  assert_eq!(ev["data"]["track"]["uri"], fixture_uri("opus.ogg"));
  w.wait_event("player.state", Duration::from_secs(5), |d| d["status"] == "stopped");
}

#[test]
fn clearing_the_queue_emits_track_changed_null() {
  let daemon = Daemon::start();
  let mut w = Watcher::new(&daemon);
  w.call("queue.add", json!({"uris": [fixture_uri("vorbis.ogg")]}));
  w.call("player.play", json!({}));
  w.subscribe(&["player", "queue"]);
  w.call("queue.clear", json!({}));
  let ev = w.wait_event("track.changed", Duration::from_secs(2), |_| true);
  assert_eq!(ev["data"]["track"], Value::Null);
  w.wait_event("queue.changed", Duration::from_secs(2), |_| true);
}

#[test]
fn unsubscribe_stops_events() {
  let daemon = Daemon::start();
  let mut w = Watcher::new(&daemon);
  w.subscribe(&["player", "queue"]);
  w.wait_event("player.state", Duration::from_secs(2), |_| true);
  assert_eq!(w.call("events.unsubscribe", json!({"topics": ["player", "queue"]})), json!({}));
  w.call("queue.add", json!({"uris": [fixture_uri("vorbis.ogg")]}));
  w.call("player.play", json!({}));
  assert!(w.collect(Duration::from_millis(1500)).is_empty());
}

#[test]
fn reply_comes_before_the_events_it_causes() {
  let daemon = Daemon::start();
  let mut w = Watcher::new(&daemon);
  w.call("queue.add", json!({"uris": [fixture_uri("vorbis.ogg")]}));
  w.subscribe(&["player"]);
  w.wait_event("player.state", Duration::from_secs(2), |_| true);
  w.collect(Duration::from_millis(100));
  // Se lee a mano: lo primero que llega tras play debe ser su respuesta.
  w.client.send_raw(b"{\"id\":77,\"method\":\"player.play\",\"params\":{}}\n");
  let first = w.client.read_message().unwrap();
  assert_eq!(first["id"], 77, "got {first}");
}

#[test]
fn toggling_shuffle_reorders_the_queue_and_notifies() {
  // La mezcla es visible en queue.list: los clientes (TUI) se enteran por
  // queue.changed. Con 10 pistas, la chance de que la mezcla quede igual es
  // 1 en 9! (la actual va primero).
  let daemon = Daemon::start();
  let mut w = Watcher::new(&daemon);
  w.call("queue.add", json!({"uris": vec![fixture_uri("vorbis.ogg"); 10]}));
  w.call("queue.jump", json!({"index": 4}));
  let ids = |l: &Value| -> Vec<String> {
    l["tracks"].as_array().unwrap().iter().map(|t| t["id"].as_str().unwrap().to_string()).collect()
  };
  let before = ids(&w.call("queue.list", json!({})));
  w.subscribe(&["queue"]);

  w.call("player.set_shuffle", json!({"shuffle": true}));
  w.wait_event("queue.changed", Duration::from_secs(2), |_| true);
  let list = w.call("queue.list", json!({}));
  let mixed = ids(&list);
  assert_eq!(list["current"], 0);
  assert_eq!(mixed[0], before[4], "the current track goes first");
  assert_ne!(mixed, before);

  w.call("player.set_shuffle", json!({"shuffle": false}));
  w.wait_event("queue.changed", Duration::from_secs(2), |_| true);
  let list = w.call("queue.list", json!({}));
  assert_eq!(ids(&list), before);
  assert_eq!(list["current"], 4);
}

/// Reproducciones anotadas por el daemon (`<data>/ketai/history.db`); espera
/// hasta `n` (se anotan en otro thread).
fn plays_after(daemon: &Daemon, n: usize) -> Vec<ketai_core::history::Play> {
  let path = daemon.runtime_dir.join("data").join("ketai").join("history.db");
  let deadline = Instant::now() + Duration::from_secs(5);
  loop {
    let plays = if path.exists() { ketai_core::history::History::open(&path).and_then(|h| h.since(0, 100)).map(|(p, _)| p).unwrap_or_default() } else { Vec::new() };
    if plays.len() >= n || Instant::now() > deadline {
      return plays;
    }
    std::thread::sleep(Duration::from_millis(50));
  }
}

#[test]
fn skipping_records_a_skipped_play_with_the_time_listened() {
  let daemon = Daemon::start();
  let mut w = Watcher::new(&daemon);
  w.call("queue.add", json!({"uris": [fixture_uri("vorbis.ogg"), fixture_uri("opus.ogg")]}));
  w.call("player.play", json!({}));
  std::thread::sleep(Duration::from_millis(400));
  w.call("player.next", json!({}));
  let plays = plays_after(&daemon, 1);
  assert_eq!(plays.len(), 1, "{plays:?}");
  let p = &plays[0];
  assert_eq!(p.play.file_name, "vorbis.ogg");
  assert_eq!(p.play.ending, ketai_core::history::Ending::Skipped);
  assert!((300..2000).contains(&p.play.listened_ms), "listened {}", p.play.listened_ms);
  assert!(p.play.started_at > 1_700_000_000_000);
  assert!(p.play.tz_offset_min.is_some());
  assert!(p.play.duration_ms.is_some());
  assert_eq!(p.play.song_hash.as_deref().map(str::len), Some(64), "hash from the library cache, off the central loop");
  assert_eq!((&p.play.context_kind, &p.play.context_id), (&None, &None));
  assert!(p.id.starts_with(&format!("{}:", p.device)));
}

#[test]
fn natural_end_records_completed_and_stop_records_stopped() {
  let daemon = Daemon::start();
  let mut w = Watcher::new(&daemon);
  w.call("queue.add", json!({"uris": [fixture_uri("vorbis.ogg")]}));
  w.call("player.play", json!({}));
  w.subscribe(&["player"]);
  w.wait_event("player.state", Duration::from_secs(5), |d| d["status"] == "stopped");
  let plays = plays_after(&daemon, 1);
  assert_eq!(plays.len(), 1, "{plays:?}");
  assert_eq!(plays[0].play.ending, ketai_core::history::Ending::Completed);
  assert!(plays[0].play.listened_ms > 0);
  // Un play y un stop antes del final: Stopped.
  w.call("player.play", json!({}));
  std::thread::sleep(Duration::from_millis(300));
  w.call("player.stop", json!({}));
  let plays = plays_after(&daemon, 2);
  assert_eq!(plays.len(), 2, "{plays:?}");
  assert_eq!(plays[1].play.ending, ketai_core::history::Ending::Stopped);
  assert_eq!(plays[1].play.file_name, "vorbis.ogg");
}

#[test]
fn time_spent_paused_is_not_counted_as_listened() {
  let daemon = Daemon::start();
  let mut w = Watcher::new(&daemon);
  w.call("queue.add", json!({"uris": [fixture_uri("vorbis.ogg"), fixture_uri("opus.ogg")]}));
  w.call("player.play", json!({}));
  std::thread::sleep(Duration::from_millis(300));
  w.call("player.pause", json!({}));
  std::thread::sleep(Duration::from_millis(1500));
  w.call("player.next", json!({}));
  let plays = plays_after(&daemon, 1);
  assert_eq!(plays.len(), 1, "{plays:?}");
  assert_eq!(plays[0].play.ending, ketai_core::history::Ending::Skipped);
  assert!((200..1000).contains(&plays[0].play.listened_ms), "listened {}", plays[0].play.listened_ms);
}

#[test]
fn a_track_that_never_sounded_records_nothing() {
  let daemon = Daemon::start();
  let mut w = Watcher::new(&daemon);
  w.call("queue.add", json!({"uris": [fixture_uri("vorbis.ogg"), fixture_uri("opus.ogg")]}));
  w.call("player.play", json!({}));
  std::thread::sleep(Duration::from_millis(200));
  w.call("player.pause", json!({}));
  // Cargada en pausa tras el salto: nunca sono.
  w.call("player.next", json!({}));
  w.call("player.stop", json!({}));
  assert_eq!(plays_after(&daemon, 1).len(), 1);
  std::thread::sleep(Duration::from_millis(500));
  let plays = plays_after(&daemon, 1);
  // Solo la primera (la que sono hasta la pausa), nunca la que no sono.
  assert!(plays.iter().all(|p| p.play.file_name == "vorbis.ogg"), "{plays:?}");
  assert_eq!(plays.len(), 1, "{plays:?}");
}

#[test]
fn queue_list_pages_with_offset_and_limit() {
  let daemon = Daemon::start();
  let mut w = Watcher::new(&daemon);
  w.call("queue.add", json!({"uris": vec![fixture_uri("vorbis.ogg"); 10]}));
  let all = w.call("queue.list", json!({}));
  assert_eq!(all["tracks"].as_array().unwrap().len(), 10, "without params it returns the whole queue");
  assert_eq!(all["total"], 10);

  let page = w.call("queue.list", json!({"offset": 8, "limit": 5}));
  assert_eq!((page["offset"].clone(), page["total"].clone()), (json!(8), json!(10)));
  let ids: Vec<&Value> = page["tracks"].as_array().unwrap().iter().map(|t| &t["id"]).collect();
  assert_eq!(ids, vec![&all["tracks"][8]["id"], &all["tracks"][9]["id"]]);
  assert_eq!(page["duration_ms"], all["duration_ms"]);

  let past = w.call("queue.list", json!({"offset": 50, "limit": 5}));
  assert_eq!((past["offset"].clone(), past["tracks"].as_array().unwrap().len()), (json!(10), 0));
}
