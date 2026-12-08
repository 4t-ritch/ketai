//! Base de datos de ketai (SQLite, `XDG_DATA_HOME/ketai/library.db`).
//!
//! Guarda las carpetas de la biblioteca, las pistas indexadas (con su texto
//! de busqueda ya plegado), las playlists y los favoritos. Cada area tiene un
//! solo thread del daemon con su conexion, y todo cambio es una transaccion:
//! dos clientes que cambian algo al mismo tiempo quedan en fila, nunca se
//! pisan, y un corte a mitad de un cambio no deja la base a medias.
//!
//! La base manda sobre las playlists: los archivos `.m3u8` de la carpeta de
//! playlists son copias que escribe ketai (ver `playlists`).
//!
//! El esquema tiene version (`PRAGMA user_version`); cada version nueva se
//! aplica una vez al abrir.

use std::{
  collections::{HashMap, HashSet},
  path::{Path, PathBuf},
};

use ketai_core::{
  library::{self, Entry},
  metadata::TrackInfo,
  sync_meta::{Kind, Meta},
};
use rusqlite::{Connection, OptionalExtension, Transaction, params};

/// Pasos del esquema, en orden. El indice + 1 es la version.
const MIGRATIONS: &[&str] = &[
  // 1: carpetas y pistas.
  "CREATE TABLE folders (path TEXT PRIMARY KEY NOT NULL);
   CREATE TABLE tracks (
     path TEXT PRIMARY KEY NOT NULL,
     title TEXT, artist TEXT, album TEXT, album_artist TEXT, genre TEXT,
     year INTEGER, track_number INTEGER, disc_number INTEGER,
     duration_ms INTEGER, has_cover INTEGER NOT NULL DEFAULT 0,
     codec TEXT, sample_rate INTEGER, channels INTEGER,
     search_text TEXT NOT NULL
   );",
  // 2: playlists y favoritos. Una cancion puede estar en varias playlists
  // (y varias veces en la misma). `file_stamp` es la marca del archivo
  // copia que escribio ketai, para notar ediciones a mano.
  "CREATE TABLE playlists (
     id INTEGER PRIMARY KEY,
     name TEXT NOT NULL UNIQUE,
     kind TEXT NOT NULL DEFAULT 'user',
     file_stamp TEXT
   );
   CREATE TABLE playlist_items (
     playlist_id INTEGER NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
     position INTEGER NOT NULL,
     uri TEXT NOT NULL,
     PRIMARY KEY (playlist_id, position)
   );
   CREATE INDEX playlist_items_uri ON playlist_items(uri);",
  // 3: datos sueltos (por ejemplo, si ya se importo el indice viejo).
  "CREATE TABLE meta (key TEXT PRIMARY KEY NOT NULL, value TEXT);",
  // 4: carpeta de cada pista, para agrupar (se completa al migrar).
  "ALTER TABLE tracks ADD COLUMN folder TEXT;
   CREATE INDEX tracks_folder ON tracks(folder);",
  // 5: sincronizacion con el movil: lo elegido para mandar y el hash de
  // cada archivo (se rehace si cambia el tamano o la fecha).
  "CREATE TABLE sync_selection (
     kind TEXT NOT NULL,
     value TEXT NOT NULL,
     PRIMARY KEY (kind, value)
   );
   CREATE TABLE file_hashes (
     path TEXT PRIMARY KEY NOT NULL,
     size INTEGER NOT NULL,
     mtime INTEGER NOT NULL,
     hash TEXT NOT NULL
   );",
  // 6: playlists con id estable, fecha del ultimo cambio, grupo e imagen;
  // grupos anidados; y lo borrado (para sincronizar entre dispositivos).
  "ALTER TABLE playlists ADD COLUMN uid TEXT;
   ALTER TABLE playlists ADD COLUMN changed_at INTEGER NOT NULL DEFAULT 0;
   ALTER TABLE playlists ADD COLUMN group_uid TEXT;
   ALTER TABLE playlists ADD COLUMN image TEXT;
   CREATE TABLE playlist_groups (
     uid TEXT PRIMARY KEY NOT NULL,
     name TEXT NOT NULL,
     parent_uid TEXT,
     changed_at INTEGER NOT NULL
   );
   CREATE TABLE tombstones (
     kind TEXT NOT NULL,
     uid TEXT NOT NULL,
     deleted_at INTEGER NOT NULL,
     PRIMARY KEY (kind, uid)
   );",
  // 7: clave del audio de cada archivo (para no mandar dos veces la misma
  // cancion con otro empaquetado).
  "ALTER TABLE file_hashes ADD COLUMN audio TEXT;",
];

/// Agrupaciones de la biblioteca: nombre en el protocolo y expresion SQL.
pub const GROUPS: &[(&str, &str)] = &[
  ("artist", "artist"),
  ("album", "album"),
  ("folder", "folder"),
  ("year", "CAST(year AS TEXT)"),
  ("genre", "genre"),
];

/// Grupo: nombre (None si las pistas no tienen ese dato) y cantidad.
pub type Group = (Option<String>, u64);

fn group_expr(by: &str) -> Option<&'static str> {
  GROUPS.iter().find(|(name, _)| *name == by).map(|(_, expr)| *expr)
}

/// Nombre de la playlist de favoritos.
/// Ruta de la base: `XDG_DATA_HOME/ketai/library.db`.
pub fn default_path() -> Option<std::path::PathBuf> {
  crate::library::data_dir().map(|d| d.join("library.db"))
}

/// Base por defecto, o una en memoria si no hay carpeta de datos o no se
/// puede abrir (el daemon sigue funcionando, sin guardar).
pub fn open_default() -> Store {
  default_path()
    .and_then(|p| Store::open(&p).map_err(|e| eprintln!("ketaid: could not open library.db: {e}")).ok())
    .unwrap_or_else(|| Store::open(Path::new(":memory:")).expect("in-memory database"))
}

pub use ketai_core::playlist::FAVORITES;

/// Playlist de la lista: nombre, tipo, cantidad de pistas, id estable,
/// grupo, imagen (archivo en la carpeta de imagenes) y ultimo cambio.
pub struct PlaylistInfo {
  pub name: String,
  pub kind: String,
  pub count: u64,
  pub uid: String,
  pub group: Option<String>,
  pub image: Option<String>,
  pub changed_at: i64,
}

/// Grupo de playlists (puede estar dentro de otro).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistGroup {
  pub uid: String,
  pub name: String,
  pub parent: Option<String>,
  pub changed_at: i64,
}

/// Algo borrado: `kind` es "playlist" o "group".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tombstone {
  pub kind: String,
  pub uid: String,
  pub deleted_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GroupError {
  NotFound,
  /// Un grupo dentro de si mismo o de un grupo hijo suyo.
  Cycle,
  Db(String),
}

impl From<rusqlite::Error> for GroupError {
  fn from(e: rusqlite::Error) -> Self {
    GroupError::Db(e.to_string())
  }
}

/// Milisegundos desde 1970 (la fecha de cada cambio).
pub fn now_ms() -> i64 {
  std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// Id nuevo: 16 bytes al azar en hexadecimal.
pub fn new_uid() -> String {
  use std::io::Read;
  let mut b = [0u8; 16];
  if std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).is_err() {
    // Sin /dev/urandom: la hora con el contador del proceso.
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    b[..8].copy_from_slice(&(now_ms() as u64).to_le_bytes());
    b[8..].copy_from_slice(&n.to_le_bytes());
  }
  b.iter().map(|x| format!("{x:02x}")).collect()
}

pub struct Store {
  conn: Connection,
}

impl Store {
  /// Abre (o crea) la base. La pueden abrir varios threads del daemon, cada
  /// uno con su conexion: SQLite ordena las escrituras y el timeout espera
  /// a que termine la otra.
  pub fn open(path: &Path) -> rusqlite::Result<Self> {
    // Abrir y migrar, de a un thread por vez: pasar a WAL no espera el
    // timeout y fallaba con "database is locked" si dos threads abrian a la
    // vez.
    static OPENING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = OPENING.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(dir) = path.parent() {
      let _ = std::fs::create_dir_all(dir);
    }
    let conn = Connection::open(path)?;
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    // WAL: un lector nunca bloquea al que escribe.
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    conn.pragma_update(None, "foreign_keys", true)?;
    let mut store = Self { conn };
    store.migrate()?;
    Ok(store)
  }

  /// Importa el indice de versiones anteriores (`library.json`) una sola
  /// vez; ese archivo nunca se borra.
  pub fn import_legacy_once(&mut self, entries: &[Entry], folders: &[PathBuf]) -> rusqlite::Result<()> {
    let tx = self.conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let done = tx.query_row("SELECT 1 FROM meta WHERE key = 'legacy_imported'", [], |_| Ok(())).optional()?.is_some();
    if !done {
      for f in folders {
        tx.execute("INSERT OR IGNORE INTO folders (path) VALUES (?1)", [path_text(f)])?;
      }
      for e in entries {
        upsert(&tx, e)?;
      }
      tx.execute("INSERT INTO meta (key, value) VALUES ('legacy_imported', '1')", [])?;
    }
    tx.commit()
  }

  /// Aplica las migraciones pendientes. Devuelve true si la base es nueva.
  fn migrate(&mut self) -> rusqlite::Result<()> {
    // Immediate: si dos threads abren a la vez, uno espera al otro y despues
    // ve la version ya aplicada.
    let tx = self.conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let version: usize = tx.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    for (i, step) in MIGRATIONS.iter().enumerate().skip(version) {
      tx.execute_batch(step)?;
      tx.pragma_update(None, "user_version", i + 1)?;
    }
    if version < 4 {
      let paths: Vec<String> = {
        let mut st = tx.prepare("SELECT path FROM tracks")?;
        st.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?
      };
      for p in paths {
        tx.execute("UPDATE tracks SET folder = ?2 WHERE path = ?1", params![p, folder_of(Path::new(&p))])?;
      }
    }
    // Las playlists de antes de la version 6 reciben su id.
    if version < 6 {
      let names: Vec<String> = {
        let mut st = tx.prepare("SELECT name FROM playlists WHERE uid IS NULL")?;
        st.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?
      };
      for n in names {
        tx.execute("UPDATE playlists SET uid = ?2, changed_at = ?3 WHERE name = ?1", params![n, new_uid(), now_ms()])?;
      }
    }
    // Una base de antes de `meta` ya habia importado el indice viejo.
    if (1..3).contains(&version) {
      tx.execute("INSERT OR IGNORE INTO meta (key, value) VALUES ('legacy_imported', '1')", [])?;
    }
    tx.commit()
  }

  pub fn folders(&self) -> rusqlite::Result<Vec<PathBuf>> {
    let mut st = self.conn.prepare_cached("SELECT path FROM folders ORDER BY rowid")?;
    st.query_map([], |r| r.get::<_, String>(0).map(PathBuf::from))?.collect()
  }

  /// Agrega una carpeta; si ya estaba no hace nada.
  pub fn add_folder(&self, folder: &Path) -> rusqlite::Result<()> {
    self.conn.execute("INSERT OR IGNORE INTO folders (path) VALUES (?1)", [path_text(folder)])?;
    Ok(())
  }

  /// Quita una carpeta y sus pistas, todo junto. False si no estaba.
  pub fn remove_folder(&mut self, folder: &Path) -> rusqlite::Result<bool> {
    let tx = self.conn.transaction()?;
    let removed = tx.execute("DELETE FROM folders WHERE path = ?1", [path_text(folder)])? > 0;
    if removed {
      delete_under(&tx, folder)?;
    }
    tx.commit()?;
    Ok(removed)
  }

  /// Cantidad de pistas bajo `folder`.
  pub fn count_under(&self, folder: &Path) -> rusqlite::Result<u64> {
    let (lo, hi) = range(folder);
    self.conn.query_row("SELECT count(*) FROM tracks WHERE path >= ?1 AND path < ?2", params![lo, hi], |r| r.get(0))
  }

  /// Rutas de las pistas bajo `folder`, ordenadas.
  pub fn paths_under(&self, folder: &Path) -> rusqlite::Result<Vec<PathBuf>> {
    let (lo, hi) = range(folder);
    let mut st = self.conn.prepare_cached("SELECT path FROM tracks WHERE path >= ?1 AND path < ?2 ORDER BY path")?;
    st.query_map(params![lo, hi], |r| r.get::<_, String>(0).map(PathBuf::from))?.collect()
  }

  /// Seleccion para sincronizar: (carpetas, playlists), en orden alfabetico.
  pub fn sync_selection(&self) -> rusqlite::Result<(Vec<String>, Vec<String>)> {
    let mut st = self.conn.prepare_cached("SELECT value FROM sync_selection WHERE kind = ?1 ORDER BY value")?;
    let folders = st.query_map(["folder"], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    let playlists = st.query_map(["playlist"], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    Ok((folders, playlists))
  }

  /// Reemplaza la seleccion entera.
  pub fn set_sync_selection(&mut self, folders: &[String], playlists: &[String]) -> rusqlite::Result<()> {
    let tx = self.conn.transaction()?;
    tx.execute("DELETE FROM sync_selection", [])?;
    for (kind, values) in [("folder", folders), ("playlist", playlists)] {
      for v in values {
        tx.execute("INSERT OR IGNORE INTO sync_selection (kind, value) VALUES (?1, ?2)", params![kind, v])?;
      }
    }
    tx.commit()
  }

  /// Hashes guardados de archivos que siguen existiendo: canciones que la
  /// PC ya tiene (para no recibirlas de nuevo del telefono).
  pub fn known_hashes(&self) -> rusqlite::Result<std::collections::HashSet<String>> {
    let mut st = self.conn.prepare_cached("SELECT path, hash FROM file_hashes")?;
    let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    let mut out = std::collections::HashSet::new();
    for row in rows {
      let (path, hash) = row?;
      if Path::new(&path).is_file() {
        out.insert(hash);
      }
    }
    Ok(out)
  }

  /// Claves de audio ya calculadas de archivos que siguen existiendo.
  pub fn known_audio(&self) -> rusqlite::Result<HashSet<String>> {
    let mut st = self.conn.prepare_cached("SELECT path, audio FROM file_hashes WHERE audio IS NOT NULL")?;
    let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    let mut out = HashSet::new();
    for row in rows {
      let (path, audio) = row?;
      if Path::new(&path).is_file() {
        out.insert(audio);
      }
    }
    Ok(out)
  }

  /// Hash guardado del archivo, si el tamano y la fecha no cambiaron.
  pub fn cached_hash(&self, path: &Path, size: u64, mtime: i64) -> rusqlite::Result<Option<String>> {
    self
      .conn
      .query_row(
        "SELECT hash FROM file_hashes WHERE path = ?1 AND size = ?2 AND mtime = ?3",
        params![path_text(path), size as i64, mtime],
        |r| r.get(0),
      )
      .optional()
  }

  /// Clave del audio guardada, si el hash del archivo sigue al dia.
  pub fn cached_audio(&self, path: &Path, size: u64, mtime: i64) -> rusqlite::Result<Option<String>> {
    Ok(
      self
        .conn
        .query_row(
          "SELECT audio FROM file_hashes WHERE path = ?1 AND size = ?2 AND mtime = ?3",
          params![path_text(path), size as i64, mtime],
          |r| r.get(0),
        )
        .optional()?
        .flatten(),
    )
  }

  pub fn save_audio(&self, path: &Path, audio: &str) -> rusqlite::Result<()> {
    self.conn.execute("UPDATE file_hashes SET audio = ?2 WHERE path = ?1", params![path_text(path), audio])?;
    Ok(())
  }

  pub fn save_hash(&self, path: &Path, size: u64, mtime: i64, hash: &str) -> rusqlite::Result<()> {
    self.conn.execute(
      "INSERT OR REPLACE INTO file_hashes (path, size, mtime, hash) VALUES (?1, ?2, ?3, ?4)",
      params![path_text(path), size as i64, mtime, hash],
    )?;
    Ok(())
  }

  /// Guarda una tanda de pistas de un escaneo en curso, en una
  /// transaccion. Si el escaneo se corta, lo guardado queda.
  pub fn save_batch(&mut self, entries: &[Entry]) -> rusqlite::Result<()> {
    let tx = self.conn.transaction()?;
    for e in entries {
      upsert(&tx, e)?;
    }
    tx.commit()
  }

  /// Fin de un escaneo: borra lo indexado bajo `roots` que ya no aparecio
  /// (archivos borrados o que dejaron de poder leerse).
  pub fn finish_scan(&mut self, roots: &[PathBuf], seen: &std::collections::HashSet<PathBuf>) -> rusqlite::Result<()> {
    let tx = self.conn.transaction()?;
    for r in roots {
      let (lo, hi) = range(r);
      let stale: Vec<String> = {
        let mut st = tx.prepare("SELECT path FROM tracks WHERE path >= ?1 AND path < ?2")?;
        let rows = st.query_map(params![lo, hi], |row| row.get::<_, String>(0))?;
        rows.filter_map(Result::ok).filter(|p| !seen.contains(Path::new(p))).collect()
      };
      for p in stale {
        tx.execute("DELETE FROM tracks WHERE path = ?1", [p])?;
      }
    }
    tx.commit()
  }

  /// Grupos de la biblioteca por `by` (ver `GROUPS`), con su cantidad. Las
  /// pistas sin ese dato forman el grupo `None`, que va primero.
  pub fn groups(&self, by: &str) -> Option<rusqlite::Result<Vec<Group>>> {
    let expr = group_expr(by)?;
    let sql = format!("SELECT {expr} AS g, count(*) FROM tracks GROUP BY g ORDER BY g");
    Some((|| {
      let mut st = self.conn.prepare(&sql)?;
      st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect()
    })())
  }

  /// Una pagina de pistas, de toda la biblioteca o de un grupo, y el total.
  /// Dentro de un album van por disco y numero de pista.
  pub fn tracks(&self, group: Option<(&str, Option<&str>)>, offset: u64, limit: u64) -> Option<rusqlite::Result<(Vec<Entry>, u64)>> {
    let (filter, order, value) = match group {
      None => (String::from("1"), "path", None),
      Some((by, value)) => {
        let order = if by == "album" { "disc_number, track_number, path" } else { "path" };
        (format!("{} IS ?1", group_expr(by)?), order, value)
      }
    };
    Some((|| {
      let args: Vec<&dyn rusqlite::ToSql> = if group.is_some() { vec![&value] } else { vec![] };
      let total = self.conn.query_row(&format!("SELECT count(*) FROM tracks WHERE {filter}"), args.as_slice(), |r| r.get(0))?;
      let sql = format!("SELECT * FROM tracks WHERE {filter} ORDER BY {order} LIMIT {limit} OFFSET {offset}");
      let mut st = self.conn.prepare(&sql)?;
      let rows = st.query_map(args.as_slice(), entry_from_row)?.collect::<rusqlite::Result<_>>()?;
      Ok((rows, total))
    })())
  }

  pub fn playlists(&self) -> rusqlite::Result<Vec<PlaylistInfo>> {
    let mut st = self.conn.prepare_cached(
      "SELECT name, kind, (SELECT count(*) FROM playlist_items i WHERE i.playlist_id = p.id), uid, group_uid, image, changed_at FROM playlists p ORDER BY name",
    )?;
    st.query_map([], |r| {
      Ok(PlaylistInfo {
        name: r.get(0)?,
        kind: r.get(1)?,
        count: r.get(2)?,
        uid: r.get::<_, Option<String>>(3)?.unwrap_or_default(),
        group: r.get(4)?,
        image: r.get(5)?,
        changed_at: r.get(6)?,
      })
    })?
    .collect()
  }

  /// URIs de una playlist, en orden. None si no existe.
  pub fn items(&self, name: &str) -> rusqlite::Result<Option<Vec<String>>> {
    items(&self.conn, name)
  }

  /// Marca del archivo copia que se escribio por ultima vez.
  pub fn file_stamp(&self, name: &str) -> rusqlite::Result<Option<String>> {
    Ok(self.conn.query_row("SELECT file_stamp FROM playlists WHERE name = ?1", [name], |r| r.get(0)).optional()?.flatten())
  }

  pub fn set_file_stamp(&self, name: &str, stamp: Option<&str>) -> rusqlite::Result<()> {
    self.conn.execute("UPDATE playlists SET file_stamp = ?2 WHERE name = ?1", params![name, stamp])?;
    Ok(())
  }

  /// Cambia varias playlists juntas, en una transaccion que toma la base
  /// para escribir desde el principio: lo que lee `change` no puede cambiar
  /// por otro lado antes de guardar. `change` recibe las playlists pedidas
  /// (None si no existe) y deja el contenido nuevo; si devuelve error no se
  /// guarda nada.
  pub fn update<T, E>(
    &mut self,
    names: &[&str],
    change: impl FnOnce(&mut Vec<Option<Vec<String>>>) -> Result<T, E>,
  ) -> Result<Result<T, E>, rusqlite::Error> {
    let tx = self.conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let mut lists = names.iter().map(|n| items(&tx, n)).collect::<rusqlite::Result<Vec<_>>>()?;
    let before: Vec<bool> = lists.iter().map(Option::is_some).collect();
    let out = match change(&mut lists) {
      Ok(v) => v,
      Err(e) => return Ok(Err(e)),
    };
    for ((name, list), existed) in names.iter().zip(&lists).zip(before) {
      match list {
        Some(uris) => {
          if !existed {
            tx.execute(
              "INSERT INTO playlists (name, kind, uid, changed_at) VALUES (?1, ?2, ?3, ?4)",
              params![name, kind_of(name), new_uid(), now_ms()],
            )?;
          }
          tx.execute("UPDATE playlists SET changed_at = ?2 WHERE name = ?1", params![name, now_ms()])?;
          let pid: i64 = tx.query_row("SELECT id FROM playlists WHERE name = ?1", [name], |r| r.get(0))?;
          tx.execute("DELETE FROM playlist_items WHERE playlist_id = ?1", [pid])?;
          let mut st = tx.prepare_cached("INSERT INTO playlist_items (playlist_id, position, uri) VALUES (?1, ?2, ?3)")?;
          for (i, uri) in uris.iter().enumerate() {
            st.execute(params![pid, i as i64, uri])?;
          }
        }
        None if existed => {
          // Queda registrado para borrarla tambien en los otros dispositivos.
          let uid: Option<String> = tx.query_row("SELECT uid FROM playlists WHERE name = ?1", [name], |r| r.get(0))?;
          if let Some(uid) = uid {
            tomb(&tx, "playlist", &uid)?;
          }
          tx.execute("DELETE FROM playlists WHERE name = ?1", [name])?;
        }
        None => {}
      }
    }
    tx.commit()?;
    Ok(Ok(out))
  }

  /// Cambia el nombre. False si `from` no existe; error de unicidad si `to`
  /// ya existe.
  pub fn rename(&self, from: &str, to: &str) -> rusqlite::Result<bool> {
    Ok(
      self.conn.execute(
        "UPDATE playlists SET name = ?2, file_stamp = NULL, changed_at = ?3 WHERE name = ?1",
        params![from, to, now_ms()],
      )? > 0,
    )
  }

  /// Pone la playlist en un grupo (None: fuera de todo grupo).
  pub fn set_playlist_group(&self, name: &str, group: Option<&str>) -> Result<bool, GroupError> {
    if let Some(g) = group
      && !self.group_exists(g)?
    {
      return Err(GroupError::NotFound);
    }
    Ok(self.conn.execute("UPDATE playlists SET group_uid = ?2, changed_at = ?3 WHERE name = ?1", params![name, group, now_ms()])? > 0)
  }

  /// Imagen de la playlist (nombre del archivo en la carpeta de imagenes).
  pub fn set_playlist_image(&self, name: &str, image: Option<&str>) -> rusqlite::Result<bool> {
    Ok(self.conn.execute("UPDATE playlists SET image = ?2, changed_at = ?3 WHERE name = ?1", params![name, image, now_ms()])? > 0)
  }

  pub fn playlist_groups(&self) -> rusqlite::Result<Vec<PlaylistGroup>> {
    let mut st = self.conn.prepare_cached("SELECT uid, name, parent_uid, changed_at FROM playlist_groups ORDER BY name COLLATE NOCASE")?;
    st.query_map([], |r| Ok(PlaylistGroup { uid: r.get(0)?, name: r.get(1)?, parent: r.get(2)?, changed_at: r.get(3)? }))?.collect()
  }

  fn group_exists(&self, uid: &str) -> rusqlite::Result<bool> {
    Ok(self.conn.query_row("SELECT 1 FROM playlist_groups WHERE uid = ?1", [uid], |_| Ok(())).optional()?.is_some())
  }

  pub fn create_group(&self, name: &str, parent: Option<&str>) -> Result<String, GroupError> {
    if let Some(p) = parent
      && !self.group_exists(p)?
    {
      return Err(GroupError::NotFound);
    }
    let uid = new_uid();
    self.conn.execute(
      "INSERT INTO playlist_groups (uid, name, parent_uid, changed_at) VALUES (?1, ?2, ?3, ?4)",
      params![uid, name, parent, now_ms()],
    )?;
    Ok(uid)
  }

  pub fn rename_group(&self, uid: &str, name: &str) -> rusqlite::Result<bool> {
    Ok(self.conn.execute("UPDATE playlist_groups SET name = ?2, changed_at = ?3 WHERE uid = ?1", params![uid, name, now_ms()])? > 0)
  }

  /// Mueve el grupo dentro de `parent` (None: arriba de todo).
  pub fn move_group(&self, uid: &str, parent: Option<&str>) -> Result<(), GroupError> {
    if !self.group_exists(uid)? {
      return Err(GroupError::NotFound);
    }
    if let Some(p) = parent {
      if !self.group_exists(p)? {
        return Err(GroupError::NotFound);
      }
      // Subiendo desde el nuevo padre no se puede llegar al grupo mismo.
      let mut at = Some(p.to_string());
      while let Some(g) = at {
        if g == uid {
          return Err(GroupError::Cycle);
        }
        at = self.conn.query_row("SELECT parent_uid FROM playlist_groups WHERE uid = ?1", [&g], |r| r.get(0)).optional()?.flatten();
      }
    }
    self.conn.execute("UPDATE playlist_groups SET parent_uid = ?2, changed_at = ?3 WHERE uid = ?1", params![uid, parent, now_ms()])?;
    Ok(())
  }

  /// Borra el grupo; lo que tenia adentro (playlists y grupos) sube a su
  /// padre, asi no se pierde nada.
  pub fn delete_group(&mut self, uid: &str) -> Result<(), GroupError> {
    let tx = self.conn.transaction()?;
    let parent: Option<String> = tx
      .query_row("SELECT parent_uid FROM playlist_groups WHERE uid = ?1", [uid], |r| r.get(0))
      .optional()?
      .ok_or(GroupError::NotFound)?;
    let now = now_ms();
    tx.execute("UPDATE playlists SET group_uid = ?2, changed_at = ?3 WHERE group_uid = ?1", params![uid, parent, now])?;
    tx.execute("UPDATE playlist_groups SET parent_uid = ?2, changed_at = ?3 WHERE parent_uid = ?1", params![uid, parent, now])?;
    tx.execute("DELETE FROM playlist_groups WHERE uid = ?1", [uid])?;
    tomb(&tx, "group", uid)?;
    tx.commit()?;
    Ok(())
  }

  /// Archivo de la biblioteca con ese contenido (el primero que sigue
  /// existiendo).
  /// Metadatos indexados de un archivo, sin leerlo del disco.
  pub fn info(&self, path: &Path) -> Option<TrackInfo> {
    let mut st = self.conn.prepare_cached("SELECT * FROM tracks WHERE path = ?1").ok()?;
    st.query_row([path_text(path)], entry_from_row).ok().map(|e| e.info)
  }

  pub fn path_for_hash(&self, hash: &str) -> rusqlite::Result<Option<PathBuf>> {
    let mut st = self.conn.prepare_cached("SELECT path FROM file_hashes WHERE hash = ?1")?;
    let paths: Vec<String> = st.query_map([hash], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    Ok(paths.into_iter().map(PathBuf::from).find(|p| p.is_file()))
  }

  /// Deja playlists y grupos como quedaron al unirlos con el telefono, en una
  /// transaccion. `meta` es el resultado de `sync_meta::merge`: lo que no esta
  /// ahi se borro (queda su lapida). Las fechas de cambio son las de `meta`
  /// (no la hora actual), asi los dos lados quedan iguales. Un nombre que ya
  /// usa otra playlist recibe ` (2)`, ` (3)`...; `meta` queda con el nombre
  /// final. `items`: canciones de cada playlist (por uid) que se reemplazan;
  /// `images`: archivo de imagen de cada playlist (por uid). Devuelve los
  /// nombres tocados (viejos y nuevos) para reescribir sus archivos.
  pub fn apply_meta(
    &mut self,
    meta: &mut Meta,
    items: &HashMap<String, Vec<String>>,
    images: &HashMap<String, Option<String>>,
  ) -> rusqlite::Result<Vec<String>> {
    let tx = self.conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let mut touched = Vec::new();
    let deleted_at = |kind: Kind, uid: &str| meta.tombstones.iter().find(|t| t.kind == kind && t.uid == uid).map_or_else(now_ms, |t| t.deleted_at);
    // Grupos.
    let keep: HashSet<&str> = meta.groups.iter().map(|g| g.uid.as_str()).collect();
    let current: Vec<String> = tx.prepare("SELECT uid FROM playlist_groups")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    for uid in current.iter().filter(|u| !keep.contains(u.as_str())) {
      tx.execute("DELETE FROM playlist_groups WHERE uid = ?1", [uid])?;
      tx.execute("INSERT OR REPLACE INTO tombstones (kind, uid, deleted_at) VALUES ('group', ?1, ?2)", params![uid, deleted_at(Kind::Group, uid)])?;
    }
    for g in &meta.groups {
      tx.execute(
        "INSERT OR REPLACE INTO playlist_groups (uid, name, parent_uid, changed_at) VALUES (?1, ?2, ?3, ?4)",
        params![g.uid, g.name, g.parent, g.changed_at],
      )?;
    }
    // Playlists (los favoritos son de la PC y no se tocan).
    let rows: Vec<(String, String)> = tx
      .prepare("SELECT uid, name FROM playlists WHERE kind = 'user' AND uid IS NOT NULL")?
      .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
      .collect::<rusqlite::Result<_>>()?;
    let keep: HashSet<&str> = meta.playlists.iter().map(|p| p.uid.as_str()).collect();
    let mut name_of: HashMap<String, String> = HashMap::new();
    for (uid, name) in rows {
      if keep.contains(uid.as_str()) {
        // Nombre temporal, asi dos playlists pueden cambiarse el nombre.
        tx.execute("UPDATE playlists SET name = ?2 WHERE uid = ?1 AND kind = 'user'", params![uid, format!("\u{1}{uid}")])?;
        name_of.insert(uid, name);
      } else {
        tx.execute("DELETE FROM playlists WHERE uid = ?1 AND kind = 'user'", [&uid])?;
        tx.execute("INSERT OR REPLACE INTO tombstones (kind, uid, deleted_at) VALUES ('playlist', ?1, ?2)", params![uid, deleted_at(Kind::Playlist, &uid)])?;
        touched.push(name);
      }
    }
    let mut used: HashSet<String> = tx
      .prepare("SELECT name FROM playlists WHERE kind != 'user' OR uid IS NULL")?
      .query_map([], |r| r.get(0))?
      .collect::<rusqlite::Result<_>>()?;
    used.insert(FAVORITES.to_string());
    meta.playlists.sort_by(|a, b| a.uid.cmp(&b.uid));
    for p in &mut meta.playlists {
      let mut name = p.name.clone();
      let mut n = 2;
      while used.contains(&name) {
        name = format!("{} ({n})", p.name);
        n += 1;
      }
      used.insert(name.clone());
      p.name = name;
      let image = images.get(&p.uid).cloned().flatten();
      match name_of.get(&p.uid) {
        Some(old) => {
          tx.execute(
            "UPDATE playlists SET name = ?2, group_uid = ?3, image = ?4, changed_at = ?5, file_stamp = NULL WHERE uid = ?1 AND kind = 'user'",
            params![p.uid, p.name, p.group, image, p.changed_at],
          )?;
          touched.push(old.clone());
        }
        None => {
          tx.execute(
            "INSERT INTO playlists (name, kind, uid, group_uid, image, changed_at) VALUES (?1, 'user', ?2, ?3, ?4, ?5)",
            params![p.name, p.uid, p.group, image, p.changed_at],
          )?;
        }
      }
      touched.push(p.name.clone());
      if let Some(uris) = items.get(&p.uid) {
        let pid: i64 = tx.query_row("SELECT id FROM playlists WHERE uid = ?1 AND kind = 'user'", [&p.uid], |r| r.get(0))?;
        tx.execute("DELETE FROM playlist_items WHERE playlist_id = ?1", [pid])?;
        let mut st = tx.prepare_cached("INSERT INTO playlist_items (playlist_id, position, uri) VALUES (?1, ?2, ?3)")?;
        for (i, uri) in uris.iter().enumerate() {
          st.execute(params![pid, i as i64, uri])?;
        }
      }
    }
    for t in &meta.tombstones {
      let kind = match t.kind {
        Kind::Playlist => "playlist",
        Kind::Group => "group",
      };
      tx.execute(
        "INSERT INTO tombstones (kind, uid, deleted_at) VALUES (?1, ?2, ?3)
         ON CONFLICT (kind, uid) DO UPDATE SET deleted_at = max(deleted_at, excluded.deleted_at)",
        params![kind, t.uid, t.deleted_at],
      )?;
    }
    tx.commit()?;
    touched.dedup();
    Ok(touched)
  }

  pub fn tombstones(&self) -> rusqlite::Result<Vec<Tombstone>> {
    let mut st = self.conn.prepare_cached("SELECT kind, uid, deleted_at FROM tombstones ORDER BY deleted_at")?;
    st.query_map([], |r| Ok(Tombstone { kind: r.get(0)?, uid: r.get(1)?, deleted_at: r.get(2)? }))?.collect()
  }

  /// Playlists (sin favoritos) que tienen la URI, y si es favorita.
  pub fn memberships(&self, uri: &str) -> rusqlite::Result<(Vec<String>, bool)> {
    let mut st = self.conn.prepare_cached(
      "SELECT DISTINCT p.name, p.kind FROM playlists p JOIN playlist_items i ON i.playlist_id = p.id WHERE i.uri = ?1 ORDER BY p.name",
    )?;
    let mut names = Vec::new();
    let mut favorite = false;
    for row in st.query_map([uri], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
      let (name, kind) = row?;
      if kind == "favorites" {
        favorite = true;
      } else {
        names.push(name);
      }
    }
    Ok((names, favorite))
  }

  /// Pistas cuyo texto contiene todas las palabras (ya plegadas), ordenadas
  /// por ruta.
  pub fn search(&self, words: &[String], limit: u64) -> rusqlite::Result<Vec<Entry>> {
    let mut sql = String::from("SELECT * FROM tracks WHERE 1");
    for i in 0..words.len() {
      sql.push_str(&format!(" AND instr(search_text, ?{}) > 0", i + 1));
    }
    sql.push_str(&format!(" ORDER BY path LIMIT {limit}"));
    let mut st = self.conn.prepare(&sql)?;
    st.query_map(rusqlite::params_from_iter(words), entry_from_row)?.collect()
  }
}

fn tomb(tx: &Transaction, kind: &str, uid: &str) -> rusqlite::Result<()> {
  tx.execute("INSERT OR REPLACE INTO tombstones (kind, uid, deleted_at) VALUES (?1, ?2, ?3)", params![kind, uid, now_ms()])?;
  Ok(())
}

fn kind_of(name: &str) -> &'static str {
  if name == FAVORITES { "favorites" } else { "user" }
}

fn items(conn: &Connection, name: &str) -> rusqlite::Result<Option<Vec<String>>> {
  let Some(pid) = conn.query_row("SELECT id FROM playlists WHERE name = ?1", [name], |r| r.get::<_, i64>(0)).optional()? else {
    return Ok(None);
  };
  let mut st = conn.prepare_cached("SELECT uri FROM playlist_items WHERE playlist_id = ?1 ORDER BY position")?;
  Ok(Some(st.query_map([pid], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?))
}

fn folder_of(p: &Path) -> Option<String> {
  p.parent().map(path_text)
}

fn path_text(p: &Path) -> String {
  p.to_string_lossy().into_owned()
}

/// Rango de rutas que cuelgan de `folder` (`folder/` hasta `folder0`, el
/// caracter siguiente a `/`). Asi `/m/a` no incluye a `/m/ab`.
fn range(folder: &Path) -> (String, String) {
  let base = path_text(folder).trim_end_matches('/').to_string();
  (format!("{base}/"), format!("{base}0"))
}

fn delete_under(tx: &Transaction, folder: &Path) -> rusqlite::Result<()> {
  let (lo, hi) = range(folder);
  tx.execute("DELETE FROM tracks WHERE path >= ?1 AND path < ?2", params![lo, hi])?;
  Ok(())
}

fn upsert(tx: &Transaction, e: &Entry) -> rusqlite::Result<()> {
  let i = &e.info;
  tx.prepare_cached(
    "INSERT OR REPLACE INTO tracks (path, title, artist, album, album_artist, genre, year, track_number, disc_number,
       duration_ms, has_cover, codec, sample_rate, channels, search_text, folder)
     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
  )?
  .execute(params![
    path_text(&e.path),
    i.title,
    i.artist,
    i.album,
    i.album_artist,
    i.genre,
    i.year,
    i.track_number,
    i.disc_number,
    i.duration_ms,
    i.has_cover,
    i.codec,
    i.sample_rate,
    i.channels,
    library::search_text(e),
    folder_of(&e.path),
  ])?;
  Ok(())
}

fn entry_from_row(r: &rusqlite::Row) -> rusqlite::Result<Entry> {
  Ok(Entry {
    path: PathBuf::from(r.get::<_, String>("path")?),
    info: TrackInfo {
      title: r.get("title")?,
      artist: r.get("artist")?,
      album: r.get("album")?,
      album_artist: r.get("album_artist")?,
      genre: r.get("genre")?,
      year: r.get("year")?,
      track_number: r.get("track_number")?,
      disc_number: r.get("disc_number")?,
      duration_ms: r.get("duration_ms")?,
      has_cover: r.get("has_cover")?,
      codec: r.get("codec")?,
      sample_rate: r.get("sample_rate")?,
      channels: r.get("channels")?,
    },
  })
}


#[cfg(test)]
mod tests {
  use super::*;

  fn store() -> Store {
    Store::open(Path::new(":memory:")).unwrap()
  }

  fn put(s: &mut Store, name: &str, uris: &[&str]) {
    s.update::<_, rusqlite::Error>(&[name], |l| {
      l[0] = Some(uris.iter().map(|u| u.to_string()).collect());
      Ok(())
    })
    .unwrap()
    .unwrap();
  }

  #[test]
  fn playlists_get_a_stable_id_and_the_time_of_their_last_change() {
    let mut s = store();
    put(&mut s, "mix", &["a"]);
    let first = s.playlists().unwrap().into_iter().find(|p| p.name == "mix").unwrap();
    assert_eq!(first.uid.len(), 32);
    assert!(first.changed_at > 0);
    std::thread::sleep(std::time::Duration::from_millis(5));
    put(&mut s, "mix", &["a", "b"]);
    assert!(s.rename("mix", "gym").unwrap());
    let after = s.playlists().unwrap().into_iter().find(|p| p.name == "gym").unwrap();
    assert_eq!(after.uid, first.uid, "renaming keeps the id");
    assert!(after.changed_at > first.changed_at);
  }

  #[test]
  fn applying_merged_meta_keeps_ids_dates_and_never_reuses_a_name() {
    use ketai_core::sync_meta::{MetaGroup, MetaPlaylist, Tomb};
    let mut s = store();
    put(&mut s, "mix", &["a"]);
    put(&mut s, "old", &["b"]);
    put(&mut s, "gym", &["c"]);
    let uid = |s: &Store, n: &str| s.playlists().unwrap().into_iter().find(|p| p.name == n).unwrap().uid;
    let (mix, old, gym) = (uid(&s, "mix"), uid(&s, "old"), uid(&s, "gym"));
    let pl = |uid: &str, name: &str, group: Option<&str>, at: i64| MetaPlaylist { uid: uid.into(), name: name.into(), group: group.map(Into::into), image: None, changed_at: at };
    let mut meta = Meta {
      groups: vec![MetaGroup { uid: "g1".into(), name: "Run".into(), parent: None, changed_at: 50 }],
      // mix y gym se cambian el nombre; "phone" es nueva y choca con gym; old se borro.
      playlists: vec![pl(&mix, "gym", Some("g1"), 100), pl(&gym, "mix", None, 101), pl("p-new", "gym", None, 102)],
      tombstones: vec![Tomb { kind: Kind::Playlist, uid: old.clone(), deleted_at: 90 }],
    };
    let items = HashMap::from([("p-new".to_string(), vec!["x".to_string(), "y".to_string()])]);
    let touched = s.apply_meta(&mut meta, &items, &HashMap::new()).unwrap();
    let after = s.playlists().unwrap();
    let get = |u: &str| after.iter().find(|p| p.uid == u).unwrap();
    assert_eq!((get(&mix).name.as_str(), get(&mix).group.as_deref(), get(&mix).changed_at), ("gym", Some("g1"), 100));
    assert_eq!(get(&gym).name, "mix");
    let new_name = &get("p-new").name;
    // Los uid hexadecimales van antes que "p-new": la nueva llega ultima.
    assert_eq!(new_name, "gym (2)");
    assert_eq!(meta.playlists.iter().find(|p| p.uid == "p-new").unwrap().name, *new_name, "meta has the final name");
    assert_eq!(s.items(new_name).unwrap().unwrap(), ["x", "y"]);
    assert_eq!(s.items("gym").unwrap().unwrap(), ["a"], "songs kept when not given");
    assert!(s.items("old").unwrap().is_none());
    assert!(s.tombstones().unwrap().iter().any(|t| t.uid == old && t.deleted_at == 90));
    assert_eq!(s.playlist_groups().unwrap()[0].changed_at, 50);
    assert!(touched.contains(&"old".to_string()) && touched.contains(new_name));
  }

  #[test]
  fn deleting_a_playlist_leaves_a_tombstone() {
    let mut s = store();
    put(&mut s, "mix", &["a"]);
    let uid = s.playlists().unwrap()[0].uid.clone();
    s.update::<_, rusqlite::Error>(&["mix"], |l| {
      l[0] = None;
      Ok(())
    })
    .unwrap()
    .unwrap();
    let t = s.tombstones().unwrap();
    assert_eq!(t.len(), 1);
    assert_eq!((t[0].kind.as_str(), t[0].uid.as_str()), ("playlist", uid.as_str()));
  }

  #[test]
  fn groups_nest_and_hold_playlists() {
    let mut s = store();
    put(&mut s, "mix", &["a"]);
    let gym = s.create_group("Gym", None).unwrap();
    let cardio = s.create_group("Cardio", Some(&gym)).unwrap();
    assert!(s.set_playlist_group("mix", Some(&cardio)).unwrap());
    let groups = s.playlist_groups().unwrap();
    assert_eq!(groups.len(), 2);
    assert_eq!(groups.iter().find(|g| g.uid == cardio).unwrap().parent.as_deref(), Some(gym.as_str()));
    assert_eq!(s.playlists().unwrap()[0].group.as_deref(), Some(cardio.as_str()));
    // Un grupo no puede quedar dentro de si mismo ni de un hijo suyo.
    assert_eq!(s.move_group(&gym, Some(&cardio)), Err(GroupError::Cycle));
    assert_eq!(s.move_group(&gym, Some("nope")), Err(GroupError::NotFound));
    // Borrar un grupo sube su contenido al padre; nada se pierde.
    s.delete_group(&cardio).unwrap();
    assert_eq!(s.playlists().unwrap()[0].group.as_deref(), Some(gym.as_str()));
    assert!(s.tombstones().unwrap().iter().any(|t| t.kind == "group" && t.uid == cardio));
    assert!(s.rename_group(&gym, "Training").unwrap());
    assert_eq!(s.playlist_groups().unwrap()[0].name, "Training");
  }

  #[test]
  fn a_playlist_image_is_set_and_cleared() {
    let mut s = store();
    put(&mut s, "mix", &["a"]);
    assert!(s.set_playlist_image("mix", Some("abc.jpg")).unwrap());
    assert_eq!(s.playlists().unwrap()[0].image.as_deref(), Some("abc.jpg"));
    assert!(s.set_playlist_image("mix", None).unwrap());
    assert_eq!(s.playlists().unwrap()[0].image, None);
    assert!(!s.set_playlist_image("nope", None).unwrap());
  }
}
