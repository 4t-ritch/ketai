//! Union de los datos de playlists (nombre, grupo, imagen) y de los grupos
//! entre la PC y el telefono. Las canciones de cada playlist se unen aparte
//! (`sync::merge_playlist`).
//!
//! Regla: lo que cambio en un solo lado desde la ultima sincronizacion gana.
//! Si cambio en los dos lados es un conflicto: gana el cambio mas reciente,
//! salvo que el usuario elija otro lado (`choices`). Borrar en un lado y
//! cambiar en el otro tambien es un conflicto.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MetaPlaylist {
  pub uid: String,
  pub name: String,
  #[serde(default)]
  pub group: Option<String>,
  /// Hash de la imagen (None: sin imagen).
  #[serde(default)]
  pub image: Option<String>,
  pub changed_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MetaGroup {
  pub uid: String,
  pub name: String,
  #[serde(default)]
  pub parent: Option<String>,
  pub changed_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
  Playlist,
  Group,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tomb {
  pub kind: Kind,
  pub uid: String,
  pub deleted_at: i64,
}

/// Todo lo de un lado.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Meta {
  #[serde(default)]
  pub playlists: Vec<MetaPlaylist>,
  #[serde(default)]
  pub groups: Vec<MetaGroup>,
  #[serde(default)]
  pub tombstones: Vec<Tomb>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
  Pc,
  Phone,
}

/// Como quedo algo en un lado: su nombre o borrado, y cuando.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Version {
  /// None: borrado.
  pub name: Option<String>,
  pub at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Conflict {
  pub kind: Kind,
  pub uid: String,
  pub pc: Version,
  pub phone: Version,
  /// El lado que se aplico (el mas reciente o el elegido).
  pub winner: Side,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Merged {
  pub meta: Meta,
  pub conflicts: Vec<Conflict>,
}

/// Estado de un elemento en un lado.
#[derive(Clone)]
enum State<T> {
  Alive(T, i64),
  Dead(i64),
}

impl<T> State<T> {
  fn at(&self) -> i64 {
    match self {
      State::Alive(_, at) | State::Dead(at) => *at,
    }
  }
}

/// Une los dos lados. `last_sync`: milisegundos de la ultima sincronizacion
/// (0 si nunca hubo). `choices`: el lado elegido por el usuario para cada
/// conflicto.
pub fn merge(pc: &Meta, phone: &Meta, last_sync: i64, choices: &HashMap<(Kind, String), Side>) -> Merged {
  let mut conflicts = Vec::new();
  let mut tombs: BTreeMap<(Kind, String), i64> = BTreeMap::new();
  let mut take = |kind: Kind, uid: &str, pc: Option<(Option<String>, i64)>, phone: Option<(Option<String>, i64)>| -> Option<Side> {
    // Que lado queda; None: no existe en ninguno.
    let side = match (&pc, &phone) {
      (None, None) => return None,
      (Some(_), None) => Side::Pc,
      (None, Some(_)) => Side::Phone,
      (Some((pn, pa)), Some((fn_, fa))) => {
        let pc_new = *pa > last_sync;
        let phone_new = *fa > last_sync;
        match (pc_new, phone_new) {
          (true, true) if pn != fn_ => {
            let newest = if fa > pa { Side::Phone } else { Side::Pc };
            let winner = choices.get(&(kind, uid.to_string())).copied().unwrap_or(newest);
            conflicts.push(Conflict {
              kind,
              uid: uid.to_string(),
              pc: Version { name: pn.clone(), at: *pa },
              phone: Version { name: fn_.clone(), at: *fa },
              winner,
            });
            winner
          }
          (_, true) => Side::Phone,
          (true, false) => Side::Pc,
          // Ninguno cambio: los dos son iguales salvo borrados viejos.
          (false, false) => if fa > pa { Side::Phone } else { Side::Pc },
        }
      }
    };
    Some(side)
  };

  fn states<T: Clone>(items: &[T], tombs: &[Tomb], kind: Kind, key: impl Fn(&T) -> (&str, i64)) -> HashMap<String, State<T>> {
    let mut m: HashMap<String, State<T>> = HashMap::new();
    for t in tombs.iter().filter(|t| t.kind == kind) {
      m.insert(t.uid.clone(), State::Dead(t.deleted_at));
    }
    for i in items {
      let (uid, at) = key(i);
      // Vivo y con lapida: vale lo mas nuevo.
      if m.get(uid).is_none_or(|s| s.at() <= at) {
        m.insert(uid.to_string(), State::Alive(i.clone(), at));
      }
    }
    m
  }

  let pl_pc = states(&pc.playlists, &pc.tombstones, Kind::Playlist, |p| (&p.uid, p.changed_at));
  let pl_ph = states(&phone.playlists, &phone.tombstones, Kind::Playlist, |p| (&p.uid, p.changed_at));
  let gr_pc = states(&pc.groups, &pc.tombstones, Kind::Group, |g| (&g.uid, g.changed_at));
  let gr_ph = states(&phone.groups, &phone.tombstones, Kind::Group, |g| (&g.uid, g.changed_at));

  fn view<T>(s: Option<&State<T>>, name: impl Fn(&T) -> String) -> Option<(Option<String>, i64)> {
    s.map(|s| match s {
      State::Alive(t, at) => (Some(name(t)), *at),
      State::Dead(at) => (None, *at),
    })
  }

  fn pick<T: Clone>(
    a: &HashMap<String, State<T>>,
    b: &HashMap<String, State<T>>,
    kind: Kind,
    name: impl Fn(&T) -> String + Copy,
    take: &mut impl FnMut(Kind, &str, Option<(Option<String>, i64)>, Option<(Option<String>, i64)>) -> Option<Side>,
    tombs: &mut BTreeMap<(Kind, String), i64>,
  ) -> Vec<T> {
    let uids: std::collections::BTreeSet<&String> = a.keys().chain(b.keys()).collect();
    let mut out = Vec::new();
    for uid in uids {
      let Some(side) = take(kind, uid, view(a.get(uid), name), view(b.get(uid), name)) else { continue };
      let chosen = if side == Side::Pc { a.get(uid) } else { b.get(uid) };
      match chosen {
        Some(State::Alive(t, _)) => out.push(t.clone()),
        Some(State::Dead(at)) => {
          tombs.insert((kind, uid.clone()), *at);
        }
        None => {}
      }
    }
    out
  }

  let mut groups = pick(&gr_pc, &gr_ph, Kind::Group, |g: &MetaGroup| format!("{}|{:?}", g.name, g.parent), &mut take, &mut tombs);
  let mut playlists = pick(&pl_pc, &pl_ph, Kind::Playlist, |p: &MetaPlaylist| format!("{}|{:?}|{:?}", p.name, p.group, p.image), &mut take, &mut tombs);

  // Coherencia: sin padres borrados ni ciclos (dos movimientos cruzados).
  let alive: HashSet<String> = groups.iter().map(|g| g.uid.clone()).collect();
  for g in &mut groups {
    if g.parent.as_ref().is_some_and(|p| !alive.contains(p)) {
      g.parent = None;
    }
  }
  let parent: HashMap<String, Option<String>> = groups.iter().map(|g| (g.uid.clone(), g.parent.clone())).collect();
  let mut cut = HashSet::new();
  for g in &groups {
    let mut seen = HashSet::from([g.uid.clone()]);
    let mut at = parent.get(&g.uid).cloned().flatten();
    while let Some(p) = at {
      if !seen.insert(p.clone()) {
        cut.insert(g.uid.clone());
        break;
      }
      at = parent.get(&p).cloned().flatten();
    }
  }
  // De cada ciclo se sube a la raiz un solo grupo (el de uid menor).
  let mut cut: Vec<String> = cut.into_iter().collect();
  cut.sort();
  let mut parent = parent;
  for uid in cut {
    let mut at = parent.get(&uid).cloned().flatten();
    let mut seen = HashSet::from([uid.clone()]);
    let mut cyclic = false;
    while let Some(p) = at {
      if !seen.insert(p.clone()) {
        cyclic = true;
        break;
      }
      at = parent.get(&p).cloned().flatten();
    }
    if cyclic {
      parent.insert(uid.clone(), None);
    }
  }
  for g in &mut groups {
    g.parent = parent.get(&g.uid).cloned().flatten();
  }
  for p in &mut playlists {
    if p.group.as_ref().is_some_and(|g| !alive.contains(g)) {
      p.group = None;
    }
  }

  // Las lapidas de los dos lados (la mas nueva de cada una), salvo lo vivo.
  for t in pc.tombstones.iter().chain(&phone.tombstones) {
    let e = tombs.entry((t.kind, t.uid.clone())).or_insert(t.deleted_at);
    *e = (*e).max(t.deleted_at);
  }
  let living: HashSet<(Kind, &str)> =
    groups.iter().map(|g| (Kind::Group, g.uid.as_str())).chain(playlists.iter().map(|p| (Kind::Playlist, p.uid.as_str()))).collect();
  let tombstones = tombs
    .into_iter()
    .filter(|((k, u), _)| !living.contains(&(*k, u.as_str())))
    .map(|((kind, uid), deleted_at)| Tomb { kind, uid, deleted_at })
    .collect();

  Merged { meta: Meta { playlists, groups, tombstones }, conflicts }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn pl(uid: &str, name: &str, group: Option<&str>, at: i64) -> MetaPlaylist {
    MetaPlaylist { uid: uid.into(), name: name.into(), group: group.map(Into::into), image: None, changed_at: at }
  }
  fn gr(uid: &str, name: &str, parent: Option<&str>, at: i64) -> MetaGroup {
    MetaGroup { uid: uid.into(), name: name.into(), parent: parent.map(Into::into), changed_at: at }
  }
  fn tomb(kind: Kind, uid: &str, at: i64) -> Tomb {
    Tomb { kind, uid: uid.into(), deleted_at: at }
  }
  fn none() -> HashMap<(Kind, String), Side> {
    HashMap::new()
  }

  #[test]
  fn a_change_on_one_side_wins_without_conflict() {
    let pc = Meta { playlists: vec![pl("a", "mix", None, 50)], ..Default::default() };
    let phone = Meta { playlists: vec![pl("a", "gym mix", None, 200)], ..Default::default() };
    let m = merge(&pc, &phone, 100, &none());
    assert_eq!(m.meta.playlists, [pl("a", "gym mix", None, 200)]);
    assert!(m.conflicts.is_empty());
  }

  #[test]
  fn new_things_on_either_side_are_kept() {
    let pc = Meta { playlists: vec![pl("a", "pc", None, 200)], groups: vec![gr("g", "Gym", None, 200)], ..Default::default() };
    let phone = Meta { playlists: vec![pl("b", "phone", Some("g"), 300)], ..Default::default() };
    let m = merge(&pc, &phone, 100, &none());
    assert_eq!(m.meta.playlists.len(), 2);
    assert_eq!(m.meta.groups.len(), 1);
    assert!(m.conflicts.is_empty());
  }

  #[test]
  fn both_changed_most_recent_wins_and_is_reported() {
    let pc = Meta { playlists: vec![pl("a", "pc name", None, 300)], ..Default::default() };
    let phone = Meta { playlists: vec![pl("a", "phone name", None, 200)], ..Default::default() };
    let m = merge(&pc, &phone, 100, &none());
    assert_eq!(m.meta.playlists[0].name, "pc name");
    assert_eq!(m.conflicts.len(), 1);
    assert_eq!(m.conflicts[0].winner, Side::Pc);
    assert_eq!(m.conflicts[0].kind, Kind::Playlist);
  }

  #[test]
  fn the_user_can_choose_the_other_side() {
    let pc = Meta { playlists: vec![pl("a", "pc name", None, 300)], ..Default::default() };
    let phone = Meta { playlists: vec![pl("a", "phone name", None, 200)], ..Default::default() };
    let choices = HashMap::from([((Kind::Playlist, "a".to_string()), Side::Phone)]);
    let m = merge(&pc, &phone, 100, &choices);
    assert_eq!(m.meta.playlists[0].name, "phone name");
    assert_eq!(m.conflicts[0].winner, Side::Phone);
  }

  #[test]
  fn a_deletion_spreads_unless_the_other_side_changed_it() {
    // Borrada en el telefono, sin cambios en la PC: se borra.
    let pc = Meta { playlists: vec![pl("a", "mix", None, 50)], ..Default::default() };
    let phone = Meta { tombstones: vec![tomb(Kind::Playlist, "a", 200)], ..Default::default() };
    let m = merge(&pc, &phone, 100, &none());
    assert!(m.meta.playlists.is_empty());
    assert_eq!(m.meta.tombstones, [tomb(Kind::Playlist, "a", 200)]);
    assert!(m.conflicts.is_empty());
    // Cambiada en la PC despues de la ultima sync: conflicto (gana lo nuevo).
    let pc = Meta { playlists: vec![pl("a", "mix", Some("x"), 300)], ..Default::default() };
    let m = merge(&pc, &phone, 100, &none());
    assert_eq!(m.conflicts.len(), 1);
    assert_eq!(m.conflicts[0].phone.name, None);
    assert_eq!(m.meta.playlists.len(), 1, "the newer change (PC) wins");
    assert!(m.meta.tombstones.is_empty());
  }

  #[test]
  fn orphans_go_to_the_root_and_cycles_are_cut() {
    // PC mueve A dentro de B; el telefono mueve B dentro de A.
    let pc = Meta { groups: vec![gr("A", "A", Some("B"), 200), gr("B", "B", None, 50)], ..Default::default() };
    let phone = Meta { groups: vec![gr("A", "A", None, 50), gr("B", "B", Some("A"), 300)], ..Default::default() };
    let m = merge(&pc, &phone, 100, &none());
    let parent = |u: &str| m.meta.groups.iter().find(|g| g.uid == u).unwrap().parent.clone();
    assert!(parent("A").is_none() || parent("B").is_none(), "no cycle");
    // Playlist dentro de un grupo borrado: a la raiz.
    let pc = Meta { playlists: vec![pl("p", "mix", Some("G"), 200)], ..Default::default() };
    let phone = Meta { tombstones: vec![tomb(Kind::Group, "G", 300)], ..Default::default() };
    let m = merge(&pc, &phone, 100, &none());
    assert_eq!(m.meta.playlists[0].group, None);
  }

  #[test]
  fn the_same_change_on_both_sides_is_not_a_conflict() {
    let pc = Meta { playlists: vec![pl("a", "gym", None, 200)], ..Default::default() };
    let phone = Meta { playlists: vec![pl("a", "gym", None, 300)], ..Default::default() };
    assert!(merge(&pc, &phone, 100, &none()).conflicts.is_empty());
  }

  #[test]
  fn nothing_changed_means_nothing_to_report() {
    let side = Meta { playlists: vec![pl("a", "mix", None, 50)], groups: vec![gr("g", "Gym", None, 50)], ..Default::default() };
    let m = merge(&side, &side, 100, &none());
    assert_eq!(m.meta, side);
    assert!(m.conflicts.is_empty());
  }
}
