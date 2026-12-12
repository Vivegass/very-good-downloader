//! SQLite persistence foundation. Domain-specific operations live in later modules/contracts.

use rusqlite::{Connection, OptionalExtension};
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::Duration;

pub type Result<T> = std::result::Result<T, DbError>;

#[derive(Debug)]
pub struct DbError(String);

impl DbError {
    fn message(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for DbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for DbError {}

impl From<rusqlite::Error> for DbError {
    fn from(error: rusqlite::Error) -> Self {
        Self(format!("SQLite error: {error}"))
    }
}

impl From<serde_json::Error> for DbError {
    fn from(error: serde_json::Error) -> Self {
        Self(format!("JSON error: {error}"))
    }
}

pub struct Db {
    connection: Mutex<Connection>,
}

static GLOBAL: OnceLock<Db> = OnceLock::new();

impl Db {
    pub fn open_in(dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(dir)
            .map_err(|e| DbError::message(format!("cannot create database directory: {e}")))?;
        let mut connection = Connection::open(dir.join("vgd.db"))?;
        configure(&connection, true)?;
        migrate(&mut connection)?;
        Ok(Self {
            connection: Mutex::new(connection),
        })
    }

    pub fn in_memory() -> Result<Self> {
        let mut connection = Connection::open_in_memory()?;
        configure(&connection, false)?;
        migrate(&mut connection)?;
        Ok(Self {
            connection: Mutex::new(connection),
        })
    }

    pub fn global() -> Result<&'static Self> {
        if let Some(db) = GLOBAL.get() {
            return Ok(db);
        }
        #[cfg(target_os = "android")]
        let dir = crate::appinfo::configured_data_dir()
            .ok_or_else(|| DbError::message("database requested before appinfo::init"))?;
        #[cfg(not(target_os = "android"))]
        let dir = crate::appinfo::data_dir();

        let db = Self::open_in(&dir)?;
        let _ = GLOBAL.set(db);
        Ok(GLOBAL.get().expect("database initialized"))
    }

    /// Persist a track-list payload and return its 32-hex identifier. Expired,
    /// unreferenced lists are swept in the same immediate transaction; a
    /// primary-key collision fails instead of overwriting the existing row.
    pub(crate) fn save_track_list(&self, payload_json: &str, now_seconds: i64) -> Result<String> {
        let mut conn = self.lock()?;
        let transaction =
            conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        sweep_expired_track_lists(&transaction, now_seconds)?;
        transaction.execute(
            "INSERT INTO track_lists(id,payload_json,created_at)
             VALUES(lower(hex(randomblob(16))),?1,?2)",
            rusqlite::params![payload_json, now_seconds],
        )?;
        let id: String = transaction.query_row(
            "SELECT id FROM track_lists WHERE rowid=last_insert_rowid()",
            [],
            |row| row.get(0),
        )?;
        transaction.commit()?;
        Ok(id)
    }

    /// Load a track-list payload by id. Expired, unreferenced lists are swept
    /// first in the same immediate transaction, so a missing id is authoritative.
    pub(crate) fn load_track_list(&self, id: &str, now_seconds: i64) -> Result<Option<String>> {
        let mut conn = self.lock()?;
        let transaction =
            conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        sweep_expired_track_lists(&transaction, now_seconds)?;
        let payload = transaction
            .query_row(
                "SELECT payload_json FROM track_lists WHERE id=?1",
                [id],
                |row| row.get(0),
            )
            .optional()?;
        transaction.commit()?;
        Ok(payload)
    }

    pub(crate) fn lock(&self) -> Result<MutexGuard<'_, Connection>> {
        match self.connection.lock() {
            Ok(guard) => Ok(guard),
            Err(poisoned) => {
                let guard = poisoned.into_inner();
                if !guard.is_autocommit() {
                    if let Err(error) = guard.execute_batch("ROLLBACK") {
                        return Err(DbError::message(format!(
                            "SQLite mutex poisoned; transaction rollback failed: {error}"
                        )));
                    }
                }
                self.connection.clear_poison();
                Ok(guard)
            }
        }
    }
}

/// Track lists older than this are swept unless an exact `vgdlist:db:<id>`
/// URL still points at them from the Android queue.
pub(crate) const TRACK_LIST_TTL_SECONDS: i64 = 30 * 24 * 60 * 60;

fn sweep_expired_track_lists(conn: &Connection, now_seconds: i64) -> Result<()> {
    conn.execute(
        "DELETE FROM track_lists
         WHERE created_at <= ?1
           AND NOT EXISTS (
               SELECT 1 FROM android_queue
               WHERE android_queue.url = 'vgdlist:db:' || track_lists.id
           )",
        [now_seconds.saturating_sub(TRACK_LIST_TTL_SECONDS)],
    )?;
    Ok(())
}

// ---------- Metadata cache / source ledger primitives ----------
//
// These are deliberately untyped: domain modules own JSON shapes and key
// namespaces. Every operation locks only for the duration of one parameterized
// statement. Expired rows are treated as absent on read and are left for the
// owning module to replace or delete.

/// Cached JSON for `cache_key`, or `None` when missing or expired at `now_seconds`.
#[cfg(feature = "p2p")]
pub(crate) fn metadata_cache_get(
    db: &Db,
    cache_key: &str,
    now_seconds: i64,
) -> Result<Option<String>> {
    let conn = db.lock()?;
    conn.query_row(
        "SELECT json FROM metadata_cache WHERE cache_key=?1 AND expires_at>?2",
        rusqlite::params![cache_key, now_seconds],
        |row| row.get(0),
    )
    .optional()
    .map_err(DbError::from)
}

/// Insert or replace one cached JSON value with an absolute expiry.
#[cfg(feature = "p2p")]
pub(crate) fn metadata_cache_put(
    db: &Db,
    cache_key: &str,
    json: &str,
    expires_at: i64,
) -> Result<()> {
    let conn = db.lock()?;
    conn.execute(
        "INSERT INTO metadata_cache(cache_key,json,expires_at) VALUES(?1,?2,?3)
         ON CONFLICT(cache_key) DO UPDATE SET json=excluded.json, expires_at=excluded.expires_at",
        rusqlite::params![cache_key, json, expires_at],
    )?;
    Ok(())
}

/// Delete one cached value. Returns whether a row was removed.
#[cfg(feature = "p2p")]
pub(crate) fn metadata_cache_remove(db: &Db, cache_key: &str) -> Result<bool> {
    let conn = db.lock()?;
    Ok(conn.execute("DELETE FROM metadata_cache WHERE cache_key=?1", [cache_key])? > 0)
}

/// Ledger status for `(track_key, source)`, or `None` when missing or expired.
#[cfg(feature = "p2p")]
pub(crate) fn source_ledger_get(
    db: &Db,
    track_key: &str,
    source: &str,
    now_seconds: i64,
) -> Result<Option<String>> {
    let conn = db.lock()?;
    conn.query_row(
        "SELECT status FROM source_ledger
         WHERE track_key=?1 AND source=?2 AND expires_at>?3",
        rusqlite::params![track_key, source, now_seconds],
        |row| row.get(0),
    )
    .optional()
    .map_err(DbError::from)
}

/// Insert or replace one ledger status with an absolute expiry.
#[cfg(feature = "p2p")]
pub(crate) fn source_ledger_put(
    db: &Db,
    track_key: &str,
    source: &str,
    status: &str,
    expires_at: i64,
) -> Result<()> {
    let conn = db.lock()?;
    conn.execute(
        "INSERT INTO source_ledger(track_key,source,status,expires_at) VALUES(?1,?2,?3,?4)
         ON CONFLICT(track_key,source) DO UPDATE SET status=excluded.status, expires_at=excluded.expires_at",
        rusqlite::params![track_key, source, status, expires_at],
    )?;
    Ok(())
}

/// Delete one ledger entry. Returns whether a row was removed.
#[cfg(feature = "p2p")]
pub(crate) fn source_ledger_remove(db: &Db, track_key: &str, source: &str) -> Result<bool> {
    let conn = db.lock()?;
    Ok(conn.execute(
        "DELETE FROM source_ledger WHERE track_key=?1 AND source=?2",
        rusqlite::params![track_key, source],
    )? > 0)
}

fn configure(connection: &Connection, file_backed: bool) -> Result<()> {
    connection.busy_timeout(Duration::from_millis(5000))?;
    connection.execute_batch("PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON;")?;
    let mode: String = if file_backed {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            match connection.query_row("PRAGMA journal_mode=WAL", [], |row| row.get(0)) {
                Ok(mode) => break mode,
                Err(error)
                    if matches!(
                        error,
                        rusqlite::Error::SqliteFailure(ref code, _)
                            if code.code == rusqlite::ErrorCode::DatabaseBusy
                                || code.code == rusqlite::ErrorCode::DatabaseLocked
                    ) && std::time::Instant::now() < deadline =>
                {
                    std::thread::sleep(Duration::from_millis(25));
                }
                Err(error) => return Err(error.into()),
            }
        }
    } else {
        connection.query_row("PRAGMA journal_mode", [], |row| row.get(0))?
    };
    let expected = if file_backed { "wal" } else { "memory" };
    if !mode.eq_ignore_ascii_case(expected) {
        return Err(DbError::message(format!(
            "SQLite journal mode mismatch: expected {expected}, got {mode}"
        )));
    }
    Ok(())
}

fn migrate(connection: &mut Connection) -> Result<()> {
    migrate_with_schema(connection, SCHEMA_V1)
}

fn migrate_with_schema(connection: &mut Connection, schema: &str) -> Result<()> {
    let transaction =
        connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let version: i64 = transaction.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    match version {
        0 => {
            transaction.execute_batch(schema)?;
            transaction.execute_batch("PRAGMA user_version=1")?;
        }
        1 => {}
        newer => {
            return Err(DbError::message(format!(
                "unsupported database schema version {newer}"
            )))
        }
    }
    transaction.commit()?;
    Ok(())
}

const SCHEMA_V1: &str = "
CREATE TABLE migrated_legacy_paths(
    kind TEXT NOT NULL,
    scope_key BLOB NOT NULL,
    PRIMARY KEY(kind,scope_key)
);
CREATE TABLE video_archive(
    row_id INTEGER PRIMARY KEY AUTOINCREMENT,
    dir_key BLOB NOT NULL,
    video_key TEXT NOT NULL,
    file_path BLOB NOT NULL,
    mode TEXT NOT NULL CHECK(mode IN ('legacy','video','audio')),
    target_height INTEGER NOT NULL CHECK(target_height>=0),
    UNIQUE(dir_key,video_key,file_path,mode,target_height)
);
CREATE TABLE music_archive(
    row_id INTEGER PRIMARY KEY AUTOINCREMENT,
    dir_key BLOB NOT NULL,
    track_key TEXT NOT NULL,
    UNIQUE(dir_key,track_key)
);
CREATE TABLE channel_aliases(
    dir_key BLOB NOT NULL,
    channel_id TEXT NOT NULL,
    folder TEXT NOT NULL,
    ordinal INTEGER NOT NULL,
    PRIMARY KEY(dir_key,channel_id),
    UNIQUE(dir_key,ordinal)
);
CREATE TABLE p2p_entries(
    entry_key TEXT PRIMARY KEY NOT NULL,
    locator_json TEXT NOT NULL
);
CREATE TABLE p2p_owners(
    entry_key TEXT NOT NULL REFERENCES p2p_entries(entry_key) ON DELETE CASCADE,
    owner_url TEXT NOT NULL,
    PRIMARY KEY(entry_key,owner_url)
);
CREATE INDEX p2p_owners_by_url ON p2p_owners(owner_url);
CREATE TABLE track_lists(
    id TEXT PRIMARY KEY NOT NULL,
    payload_json TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE INDEX track_lists_by_created_at ON track_lists(created_at);
CREATE TABLE android_queue(
    position INTEGER PRIMARY KEY CHECK(position>=0),
    url TEXT NOT NULL,
    payload_json TEXT NOT NULL
);
CREATE INDEX android_queue_by_url ON android_queue(url);
CREATE TABLE metadata_cache(
    cache_key TEXT PRIMARY KEY NOT NULL,
    json TEXT NOT NULL,
    expires_at INTEGER NOT NULL
);
CREATE INDEX metadata_cache_by_expiry ON metadata_cache(expires_at);
CREATE TABLE source_ledger(
    track_key TEXT NOT NULL,
    source TEXT NOT NULL,
    status TEXT NOT NULL,
    expires_at INTEGER NOT NULL,
    PRIMARY KEY(track_key,source)
);
CREATE INDEX source_ledger_by_expiry ON source_ledger(expires_at);
";

// ---------- Android queue ----------

/// Legacy-import marker kind for the singleton Android queue of this database file.
const ANDROID_QUEUE_KIND: &str = "android_queue";
/// One queue per database file, so the marker scope never depends on an external directory.
const ANDROID_QUEUE_SCOPE: &[u8] = b"android_queue";

/// One persisted Android queue card: its URL identity plus the serialized `SavedJob`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AndroidQueueRow {
    pub url: String,
    pub payload_json: String,
}

impl Db {
    /// `true` once the queue snapshot (or a validated legacy import) has been committed.
    /// Callers must check this before reading the legacy JSON file.
    pub fn android_queue_initialized(&self) -> Result<bool> {
        let conn = self.lock()?;
        legacy_migration_marked(&conn, ANDROID_QUEUE_KIND, ANDROID_QUEUE_SCOPE)
    }
}

/// Committed snapshot in card order, or `None` when the marker is absent (never
/// confuse "not imported" with an authoritative empty queue).
pub fn load_android_queue(db: &Db) -> Result<Option<Vec<AndroidQueueRow>>> {
    let conn = db.lock()?;
    if !legacy_migration_marked(&conn, ANDROID_QUEUE_KIND, ANDROID_QUEUE_SCOPE)? {
        return Ok(None);
    }
    let mut stmt = conn.prepare("SELECT url,payload_json FROM android_queue ORDER BY position")?;
    let rows = stmt.query_map([], |row| {
        Ok(AndroidQueueRow {
            url: row.get(0)?,
            payload_json: row.get(1)?,
        })
    })?;
    rows.collect::<std::result::Result<Vec<_>, _>>()
        .map(Some)
        .map_err(DbError::from)
}

/// Import already-validated legacy rows once. The marker is rechecked under the
/// write lock; rows and marker commit together, so a failed import stays retryable.
pub fn import_android_queue(db: &Db, rows: &[AndroidQueueRow]) -> Result<bool> {
    let mut conn = db.lock()?;
    let transaction =
        conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    if legacy_migration_marked(&transaction, ANDROID_QUEUE_KIND, ANDROID_QUEUE_SCOPE)? {
        transaction.commit()?;
        return Ok(false);
    }
    {
        let mut insert = transaction.prepare(
            "INSERT OR IGNORE INTO android_queue(position,url,payload_json) VALUES(?1,?2,?3)",
        )?;
        for (position, row) in rows.iter().enumerate() {
            insert.execute(rusqlite::params![
                position as i64,
                row.url,
                row.payload_json
            ])?;
        }
    }
    transaction.execute(
        "INSERT OR IGNORE INTO migrated_legacy_paths(kind,scope_key) VALUES(?1,?2)",
        rusqlite::params![ANDROID_QUEUE_KIND, ANDROID_QUEUE_SCOPE],
    )?;
    transaction.commit()?;
    Ok(true)
}

/// Authoritative snapshot write: delete + insert + marker in one immediate
/// transaction. An empty snapshot is a valid committed state and marks the queue
/// initialized so removed cards can never be resurrected from the legacy file.
pub fn replace_android_queue(db: &Db, rows: &[AndroidQueueRow]) -> Result<()> {
    let mut conn = db.lock()?;
    let transaction =
        conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    transaction.execute("DELETE FROM android_queue", [])?;
    {
        let mut insert = transaction.prepare(
            "INSERT INTO android_queue(position,url,payload_json) VALUES(?1,?2,?3)",
        )?;
        for (position, row) in rows.iter().enumerate() {
            insert.execute(rusqlite::params![
                position as i64,
                row.url,
                row.payload_json
            ])?;
        }
    }
    transaction.execute(
        "INSERT OR IGNORE INTO migrated_legacy_paths(kind,scope_key) VALUES(?1,?2)",
        rusqlite::params![ANDROID_QUEUE_KIND, ANDROID_QUEUE_SCOPE],
    )?;
    transaction.commit()?;
    Ok(())
}

// ---------- video archive ----------

pub(crate) const VIDEO_ARCHIVE_KIND: &str = "video_archive";
const MUSIC_ARCHIVE_KIND: &str = "music_archive";
pub(crate) const VIDEO_ARCHIVE_MODE_LEGACY: &str = "legacy";
pub(crate) const VIDEO_ARCHIVE_MODE_VIDEO: &str = "video";
pub(crate) const VIDEO_ARCHIVE_MODE_AUDIO: &str = "audio";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct VideoArchiveEntry {
    pub(crate) row_id: i64,
    pub(crate) file_path: Vec<u8>,
    pub(crate) mode: String,
    pub(crate) target_height: i64,
}

/// Canonical scope key for an existing directory. Native path units are stored
/// verbatim: UTF-16LE on Windows and raw bytes on Unix.
pub(crate) fn dir_key(out_dir: &Path) -> Result<Vec<u8>> {
    let canonical = std::fs::canonicalize(out_dir).map_err(|e| {
        DbError::message(format!(
            "cannot canonicalize directory {}: {e}",
            out_dir.display()
        ))
    })?;
    Ok(encode_os(canonical.as_os_str()))
}

/// Losslessly encode an operating-system string for a BLOB column.
#[cfg(unix)]
pub(crate) fn encode_os(value: &OsStr) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    value.as_bytes().to_vec()
}

/// Losslessly encode an operating-system string for a BLOB column.
#[cfg(windows)]
pub(crate) fn encode_os(value: &OsStr) -> Vec<u8> {
    use std::os::windows::ffi::OsStrExt;
    value
        .encode_wide()
        .flat_map(|unit| unit.to_le_bytes())
        .collect()
}

/// Recover an operating-system string encoded by [`encode_os`].
#[cfg(unix)]
pub(crate) fn decode_os(value: &[u8]) -> Option<OsString> {
    use std::os::unix::ffi::OsStringExt;
    Some(OsString::from_vec(value.to_vec()))
}

/// Recover an operating-system string encoded by [`encode_os`].
#[cfg(windows)]
pub(crate) fn decode_os(value: &[u8]) -> Option<OsString> {
    use std::os::windows::ffi::OsStringExt;
    if value.len() % 2 != 0 {
        return None;
    }
    let mut units = Vec::with_capacity(value.len() / 2);
    for pair in value.chunks_exact(2) {
        units.push(u16::from_le_bytes([pair[0], pair[1]]));
    }
    Some(OsString::from_wide(&units))
}

/// Join an encoded relative file to an encoded directory scope without changing
/// the platform's native `Path::join` separator semantics.
pub(crate) fn scope_file_path(scope_key: &[u8], file_path: &[u8]) -> Option<PathBuf> {
    let dir = PathBuf::from(decode_os(scope_key)?);
    let file = PathBuf::from(decode_os(file_path)?);
    Some(dir.join(file))
}

pub(crate) fn video_archive_entries(
    db: &Db,
    dir_key: &[u8],
    video_key: &str,
) -> Result<Vec<VideoArchiveEntry>> {
    let conn = db.lock()?;
    let mut stmt = conn.prepare(
        "SELECT row_id,file_path,mode,target_height
         FROM video_archive
         WHERE dir_key=?1 AND video_key=?2",
    )?;
    let rows = stmt.query_map(rusqlite::params![dir_key, video_key], |row| {
        Ok(VideoArchiveEntry {
            row_id: row.get(0)?,
            file_path: row.get(1)?,
            mode: row.get(2)?,
            target_height: row.get(3)?,
        })
    })?;
    rows.collect::<std::result::Result<Vec<_>, _>>()
        .map_err(DbError::from)
}

pub(crate) fn video_archive_insert(
    db: &Db,
    dir_key: &[u8],
    video_key: &str,
    file_path: &[u8],
    mode: &str,
    target_height: i64,
) -> Result<()> {
    let conn = db.lock()?;
    conn.execute(
        "INSERT OR REPLACE INTO video_archive(
             dir_key,video_key,file_path,mode,target_height
         ) VALUES(?1,?2,?3,?4,?5)",
        rusqlite::params![dir_key, video_key, file_path, mode, target_height],
    )?;
    Ok(())
}

pub(crate) fn video_archive_remove(db: &Db, row_ids: &[i64]) -> Result<()> {
    if row_ids.is_empty() {
        return Ok(());
    }
    let mut conn = db.lock()?;
    let transaction =
        conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    {
        let mut stmt = transaction.prepare("DELETE FROM video_archive WHERE row_id=?1")?;
        for row_id in row_ids {
            stmt.execute([*row_id])?;
        }
    }
    transaction.commit()?;
    Ok(())
}

fn legacy_migration_marked(conn: &Connection, kind: &str, dir_key: &[u8]) -> Result<bool> {
    conn.query_row(
        "SELECT 1 FROM migrated_legacy_paths WHERE kind=?1 AND scope_key=?2",
        rusqlite::params![kind, dir_key],
        |_| Ok(()),
    )
    .optional()
    .map(|value| value.is_some())
    .map_err(DbError::from)
}

pub(crate) fn music_archive_keys(
    db: &Db,
    dir_key: &[u8],
    keys: &[String],
) -> Result<Vec<(String, i64)>> {
    let conn = db.lock()?;
    let mut stmt = conn.prepare(
        "SELECT track_key,row_id FROM music_archive WHERE dir_key=?1 AND track_key=?2",
    )?;
    let mut entries = Vec::new();
    for key in keys {
        let rows = stmt.query_map(rusqlite::params![dir_key, key], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?;
        entries.extend(rows.collect::<std::result::Result<Vec<_>, _>>()?);
    }
    Ok(entries)
}

pub(crate) fn music_archive_insert(db: &Db, dir_key: &[u8], keys: &[String]) -> Result<()> {
    if keys.is_empty() {
        return Ok(());
    }
    let mut conn = db.lock()?;
    let transaction = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    {
        let mut stmt = transaction.prepare(
            "INSERT OR REPLACE INTO music_archive(dir_key,track_key) VALUES(?1,?2)",
        )?;
        for key in keys {
            stmt.execute(rusqlite::params![dir_key, key])?;
        }
    }
    transaction.commit()?;
    Ok(())
}

pub(crate) fn music_archive_remove(db: &Db, row_ids: &[i64]) -> Result<()> {
    if row_ids.is_empty() {
        return Ok(());
    }
    let mut conn = db.lock()?;
    let transaction = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    {
        let mut stmt = transaction.prepare("DELETE FROM music_archive WHERE row_id=?1")?;
        for row_id in row_ids {
            stmt.execute([*row_id])?;
        }
    }
    transaction.commit()?;
    Ok(())
}

pub(crate) fn music_archive_migrate_legacy(db: &Db, dir_key: &[u8], path: &Path) -> Result<()> {
    {
        let conn = db.lock()?;
        if legacy_migration_marked(&conn, MUSIC_ARCHIVE_KIND, dir_key)? {
            return Ok(());
        }
    }
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(DbError::message(format!("cannot read legacy music archive {}: {error}", path.display()))),
    };
    let mut conn = db.lock()?;
    let transaction = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    if legacy_migration_marked(&transaction, MUSIC_ARCHIVE_KIND, dir_key)? {
        transaction.commit()?;
        return Ok(());
    }
    {
        let mut insert = transaction.prepare(
            "INSERT OR IGNORE INTO music_archive(dir_key,track_key) VALUES(?1,?2)",
        )?;
        for key in text.lines().map(str::trim).filter(|key| !key.is_empty()) {
            insert.execute(rusqlite::params![dir_key, key])?;
        }
    }
    transaction.execute(
        "INSERT OR IGNORE INTO migrated_legacy_paths(kind,scope_key) VALUES(?1,?2)",
        rusqlite::params![MUSIC_ARCHIVE_KIND, dir_key],
    )?;
    transaction.commit()?;
    Ok(())
}

// ---------- channel aliases ----------

pub(crate) const CHANNEL_ALIASES_KIND: &str = "channel_aliases";

pub(crate) fn channel_alias_folder(
    db: &Db,
    dir_key: &[u8],
    channel_id: &str,
) -> Result<Option<String>> {
    let conn = db.lock()?;
    conn.query_row(
        "SELECT folder FROM channel_aliases WHERE dir_key=?1 AND channel_id=?2",
        rusqlite::params![dir_key, channel_id],
        |row| row.get(0),
    )
    .optional()
    .map_err(DbError::from)
}

/// Known alias folders, first appearance in `ordinal`, one per folder.
pub(crate) fn channel_alias_folders(db: &Db, dir_key: &[u8]) -> Result<Vec<String>> {
    let conn = db.lock()?;
    let mut stmt = conn
        .prepare("SELECT folder FROM channel_aliases WHERE dir_key=?1 ORDER BY ordinal")?;
    let rows = stmt.query_map(rusqlite::params![dir_key], |row| row.get::<_, String>(0))?;
    let mut folders = Vec::new();
    for folder in rows {
        let folder = folder?;
        if !folders.contains(&folder) {
            folders.push(folder);
        }
    }
    Ok(folders)
}

/// (channel_id, folder) in original `ordinal`, for readable in-memory fallback.
#[cfg(test)]
pub(crate) fn channel_alias_list(db: &Db, dir_key: &[u8]) -> Result<Vec<(String, String)>> {
    let conn = db.lock()?;
    let mut stmt = conn.prepare(
        "SELECT channel_id,folder FROM channel_aliases WHERE dir_key=?1 ORDER BY ordinal",
    )?;
    let rows = stmt.query_map(rusqlite::params![dir_key], |row| {
        Ok((row.get(0)?, row.get(1)?))
    })?;
    rows.collect::<std::result::Result<Vec<_>, _>>()
        .map_err(DbError::from)
}

/// Insert `candidate_folder` unless `channel_id` is already taken; return the
/// folder actually committed (first insert wins), checked inside the transaction.
pub(crate) fn channel_alias_insert_or_get(
    db: &Db,
    dir_key: &[u8],
    channel_id: &str,
    candidate_folder: &str,
) -> Result<String> {
    let mut conn = db.lock()?;
    let transaction =
        conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    if let Some(existing) = transaction
        .query_row(
            "SELECT folder FROM channel_aliases WHERE dir_key=?1 AND channel_id=?2",
            rusqlite::params![dir_key, channel_id],
            |row| row.get(0),
        )
        .optional()?
    {
        transaction.commit()?;
        return Ok(existing);
    }
    let max_ordinal: i64 = transaction.query_row(
        "SELECT COALESCE(MAX(ordinal), -1) FROM channel_aliases WHERE dir_key=?1",
        rusqlite::params![dir_key],
        |row| row.get(0),
    )?;
    transaction.execute(
        "INSERT OR IGNORE INTO channel_aliases(dir_key,channel_id,folder,ordinal)
         VALUES(?1,?2,?3,?4)",
        rusqlite::params![dir_key, channel_id, candidate_folder, max_ordinal + 1],
    )?;
    let folder = transaction.query_row(
        "SELECT folder FROM channel_aliases WHERE dir_key=?1 AND channel_id=?2",
        rusqlite::params![dir_key, channel_id],
        |row| row.get(0),
    )?;
    transaction.commit()?;
    Ok(folder)
}

fn parse_legacy_channel_aliases(text: &str) -> Result<Vec<(String, String)>> {
    let value: serde_json::Value = serde_json::from_str(text)
        .map_err(|e| DbError::message(format!("invalid legacy channel aliases JSON: {e}")))?;
    let root = value
        .as_object()
        .ok_or_else(|| DbError::message("legacy channel aliases: root is not an object"))?;
    let channels = root
        .get("channels")
        .and_then(serde_json::Value::as_object)
        .ok_or_else(|| DbError::message("legacy channel aliases: `channels` is not an object"))?;
    Ok(channels
        .iter()
        .filter_map(|(id, folder)| {
            folder
                .as_str()
                .map(|folder| (id.clone(), folder.to_string()))
        })
        .collect())
}

pub(crate) fn read_legacy_channel_aliases(path: &Path) -> Result<Vec<(String, String)>> {
    let text = std::fs::read_to_string(path).map_err(|e| {
        DbError::message(format!(
            "cannot read legacy channel aliases {}: {e}",
            path.display()
        ))
    })?;
    parse_legacy_channel_aliases(&text)
}

/// One-time import of per-directory `.ytdl_index.json` `channels`. The source
/// is only read; `INSERT OR IGNORE`, new `ordinal`s and the marker share one
/// immediate transaction. Non-string aliases are skipped, original order kept.
pub(crate) fn channel_aliases_migrate_legacy(db: &Db, dir_key: &[u8], path: &Path) -> Result<()> {
    {
        let conn = db.lock()?;
        if legacy_migration_marked(&conn, CHANNEL_ALIASES_KIND, dir_key)? {
            return Ok(());
        }
    }

    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => {
            return Err(DbError::message(format!(
                "cannot read legacy channel aliases {}: {error}",
                path.display()
            )))
        }
    };
    let aliases = parse_legacy_channel_aliases(&text)?;

    let mut conn = db.lock()?;
    let transaction =
        conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    if legacy_migration_marked(&transaction, CHANNEL_ALIASES_KIND, dir_key)? {
        transaction.commit()?;
        return Ok(());
    }

    let mut ordinal: i64 = transaction.query_row(
        "SELECT COALESCE(MAX(ordinal), -1) FROM channel_aliases WHERE dir_key=?1",
        rusqlite::params![dir_key],
        |row| row.get::<_, i64>(0),
    )? + 1;
    {
        let mut insert = transaction.prepare(
            "INSERT OR IGNORE INTO channel_aliases(dir_key,channel_id,folder,ordinal)
             VALUES(?1,?2,?3,?4)",
        )?;
        for (channel_id, folder) in aliases {
            if insert.execute(rusqlite::params![dir_key, channel_id, folder, ordinal])? == 1 {
                ordinal += 1;
            }
        }
    }
    transaction.execute(
        "INSERT OR IGNORE INTO migrated_legacy_paths(kind,scope_key) VALUES(?1,?2)",
        rusqlite::params![CHANNEL_ALIASES_KIND, dir_key],
    )?;
    transaction.commit()?;
    Ok(())
}

fn insert_legacy_video_archive(
    conn: &Connection,
    dir_key: &[u8],
    video_key: &str,
    file_path: &[u8],
    mode: &str,
    target_height: i64,
) -> Result<()> {
    conn.execute(
        "INSERT OR IGNORE INTO video_archive(
             dir_key,video_key,file_path,mode,target_height
         ) VALUES(?1,?2,?3,?4,?5)",
        rusqlite::params![dir_key, video_key, file_path, mode, target_height],
    )?;
    Ok(())
}

fn legacy_height(height: u64) -> i64 {
    height.min(i64::MAX as u64) as i64
}

/// One-time import of the old per-directory `.ytdl_archive.txt`. The source is
/// only read; a marker and all inserted rows share one immediate transaction.
pub(crate) fn video_archive_migrate_legacy(
    db: &Db,
    dir_key: &[u8],
    legacy_path: &Path,
) -> Result<()> {
    {
        let conn = db.lock()?;
        if legacy_migration_marked(&conn, VIDEO_ARCHIVE_KIND, dir_key)? {
            return Ok(());
        }
    }

    let text = match std::fs::read_to_string(legacy_path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => {
            return Err(DbError::message(format!(
                "cannot read legacy video archive {}: {error}",
                legacy_path.display()
            )))
        }
    };

    let mut conn = db.lock()?;
    let transaction =
        conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    if legacy_migration_marked(&transaction, VIDEO_ARCHIVE_KIND, dir_key)? {
        transaction.commit()?;
        return Ok(());
    }

    for line in text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
    {
        let (video_key, extra) = split_archive_line(line);
        if video_key.is_empty() {
            continue;
        }
        match extra {
            None => insert_legacy_video_archive(
                &transaction,
                dir_key,
                &video_key,
                &[],
                VIDEO_ARCHIVE_MODE_LEGACY,
                0,
            )?,
            Some((file, height)) => {
                let mode = if is_audio_ext(&file) {
                    VIDEO_ARCHIVE_MODE_AUDIO
                } else {
                    VIDEO_ARCHIVE_MODE_VIDEO
                };
                insert_legacy_video_archive(
                    &transaction,
                    dir_key,
                    &video_key,
                    &encode_os(OsStr::new(&file)),
                    mode,
                    legacy_height(height),
                )?;
            }
        }
    }
    transaction.execute(
        "INSERT OR IGNORE INTO migrated_legacy_paths(kind,scope_key) VALUES(?1,?2)",
        rusqlite::params![VIDEO_ARCHIVE_KIND, dir_key],
    )?;
    transaction.commit()?;
    Ok(())
}

/// Keep the historical archive-line parser used by legacy `.txt` imports.
pub(crate) fn split_archive_line(line: &str) -> (String, Option<(String, u64)>) {
    match line.split_once(" | ") {
        Some((key, rest)) => {
            let (file, height) = match rest.rsplit_once(" | ") {
                Some((f, h)) => (f.trim().to_string(), h.trim().parse::<u64>().unwrap_or(0)),
                None => (rest.trim().to_string(), 0),
            };
            (key.trim().to_string(), Some((file, height)))
        }
        None => (line.trim().to_string(), None),
    }
}

pub(crate) fn is_audio_ext(file: &str) -> bool {
    let ext = Path::new(file)
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    ["mp3", "m4a", "opus", "flac", "wav", "ogg", "aac", "aiff", "aif", "ape", "wv"]
        .contains(&ext.as_str())
}

// ---------- P2P cache ----------

#[cfg(feature = "p2p")]
pub(crate) const P2P_CACHE_KIND: &str = "p2p_cache";

#[cfg(feature = "p2p")]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct P2pEntry {
    pub(crate) entry_key: String,
    pub(crate) locator_json: String,
}

#[cfg(feature = "p2p")]
pub(crate) fn p2p_legacy_imported(db: &Db, scope_key: &[u8]) -> Result<bool> {
    let conn = db.lock()?;
    legacy_migration_marked(&conn, P2P_CACHE_KIND, scope_key)
}

/// Import already-parsed legacy cache data once for `scope_key`. Existing
/// locators are never replaced; owners are unioned, and ownerless entries are
/// allowed. The recheck, inserts, and marker commit in one immediate transaction.
#[cfg(feature = "p2p")]
pub(crate) fn import_p2p_cache(
    db: &Db,
    scope_key: &[u8],
    entries_and_owners: &[(P2pEntry, Vec<String>)],
) -> Result<()> {
    let mut conn = db.lock()?;
    let transaction =
        conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    if legacy_migration_marked(&transaction, P2P_CACHE_KIND, scope_key)? {
        transaction.commit()?;
        return Ok(());
    }

    for (entry, owners) in entries_and_owners {
        transaction.execute(
            "INSERT OR IGNORE INTO p2p_entries(entry_key,locator_json) VALUES(?1,?2)",
            rusqlite::params![entry.entry_key, entry.locator_json],
        )?;
        for owner_url in owners {
            transaction.execute(
                "INSERT OR IGNORE INTO p2p_owners(entry_key,owner_url) VALUES(?1,?2)",
                rusqlite::params![entry.entry_key, owner_url],
            )?;
        }
    }
    transaction.execute(
        "INSERT OR IGNORE INTO migrated_legacy_paths(kind,scope_key) VALUES(?1,?2)",
        rusqlite::params![P2P_CACHE_KIND, scope_key],
    )?;
    transaction.commit()?;
    Ok(())
}

/// Atomically add one owner without replacing the locator recorded first.
/// Blank owners neither create entries nor create links.
#[cfg(feature = "p2p")]
pub(crate) fn register_p2p_owner(
    db: &Db,
    key: &str,
    locator_json: &str,
    owner_url: &str,
) -> Result<()> {
    if owner_url.trim().is_empty() {
        return Ok(());
    }

    let mut conn = db.lock()?;
    let transaction =
        conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    transaction.execute(
        "INSERT OR IGNORE INTO p2p_entries(entry_key,locator_json) VALUES(?1,?2)",
        rusqlite::params![key, locator_json],
    )?;
    transaction.execute(
        "INSERT OR IGNORE INTO p2p_owners(entry_key,owner_url) VALUES(?1,?2)",
        rusqlite::params![key, owner_url],
    )?;
    transaction.commit()?;
    Ok(())
}

/// Remove every link for `owner_url`, returning entries which are now unowned.
/// Physical cache cleanup happens only after the caller confirms it succeeded.
#[cfg(feature = "p2p")]
pub(crate) fn release_p2p_owner(db: &Db, owner_url: &str) -> Result<Vec<P2pEntry>> {
    let mut conn = db.lock()?;
    let transaction =
        conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    transaction.execute(
        "DELETE FROM p2p_owners WHERE owner_url=?1",
        [owner_url],
    )?;
    let unowned = collect_unowned(&transaction)?;
    transaction.commit()?;
    Ok(unowned)
}

/// Retain links only for `active_urls`, returning entries which are now unowned.
/// `active_urls` is serialized as one JSON array; an explicitly empty list means
/// no owner is active. No entries are removed from `p2p_entries`.
#[cfg(feature = "p2p")]
pub(crate) fn release_p2p_orphans(
    db: &Db,
    active_urls: &[String],
) -> Result<Vec<P2pEntry>> {
    let active_json = serde_json::to_string(active_urls)
        .map_err(|e| DbError::message(format!("cannot serialize active P2P owners: {e}")))?;

    let mut conn = db.lock()?;
    let transaction =
        conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    transaction.execute(
        "DELETE FROM p2p_owners
         WHERE NOT EXISTS (
             SELECT 1 FROM json_each(?1) WHERE value = owner_url
         )",
        [active_json],
    )?;
    let unowned = collect_unowned(&transaction)?;
    transaction.commit()?;
    Ok(unowned)
}

/// Android startup sweep: keep only P2P owners referenced by the committed
/// Android queue snapshot. `None` means the queue was never imported, so cleanup
/// must be skipped instead of treating it as an authoritative empty queue.
/// Marker check, owner prune and unowned collection share one transaction.
#[cfg(all(feature = "p2p", any(target_os = "android", test)))]
pub(crate) fn release_android_p2p_orphans(db: &Db) -> Result<Option<Vec<P2pEntry>>> {
    let mut conn = db.lock()?;
    let transaction =
        conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    if !legacy_migration_marked(&transaction, ANDROID_QUEUE_KIND, ANDROID_QUEUE_SCOPE)? {
        transaction.commit()?;
        return Ok(None);
    }
    transaction.execute(
        "DELETE FROM p2p_owners
         WHERE NOT EXISTS (
             SELECT 1 FROM android_queue WHERE android_queue.url = p2p_owners.owner_url
         )",
        [],
    )?;
    let unowned = collect_unowned(&transaction)?;
    transaction.commit()?;
    Ok(Some(unowned))
}

#[cfg(feature = "p2p")]
fn collect_unowned(conn: &Connection) -> Result<Vec<P2pEntry>> {
    let mut stmt = conn.prepare(
        "SELECT e.entry_key,e.locator_json
         FROM p2p_entries e
         WHERE NOT EXISTS (
             SELECT 1 FROM p2p_owners o WHERE o.entry_key=e.entry_key
         )
         ORDER BY e.entry_key",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(P2pEntry {
            entry_key: row.get(0)?,
            locator_json: row.get(1)?,
        })
    })?;
    rows.collect::<std::result::Result<Vec<_>, _>>()
        .map_err(DbError::from)
}

/// Return an unowned entry only if it is still unowned, for rechecking under an
/// external lifecycle guard immediately before physical cleanup.
#[cfg(feature = "p2p")]
pub(crate) fn p2p_unowned_entry(db: &Db, key: &str) -> Result<Option<P2pEntry>> {
    let conn = db.lock()?;
    conn.query_row(
        "SELECT e.entry_key,e.locator_json
         FROM p2p_entries e
         WHERE e.entry_key=?1
           AND NOT EXISTS (
               SELECT 1 FROM p2p_owners o WHERE o.entry_key=e.entry_key
           )",
        [key],
        |row| {
            Ok(P2pEntry {
                entry_key: row.get(0)?,
                locator_json: row.get(1)?,
            })
        },
    )
    .optional()
    .map_err(DbError::from)
}

/// Entries which still have at least one owner.
#[cfg(feature = "p2p")]
pub(crate) fn p2p_retained_entries(db: &Db) -> Result<Vec<P2pEntry>> {
    let conn = db.lock()?;
    let mut stmt = conn.prepare(
        "SELECT e.entry_key,e.locator_json
         FROM p2p_entries e
         WHERE EXISTS (
             SELECT 1 FROM p2p_owners o WHERE o.entry_key=e.entry_key
         )
         ORDER BY e.entry_key",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(P2pEntry {
            entry_key: row.get(0)?,
            locator_json: row.get(1)?,
        })
    })?;
    rows.collect::<std::result::Result<Vec<_>, _>>()
        .map_err(DbError::from)
}

/// Forget `key` only if no owner was added since it was observed as unowned.
#[cfg(feature = "p2p")]
pub(crate) fn forget_unowned_p2p_entry(db: &Db, key: &str) -> Result<bool> {
    let conn = db.lock()?;
    let changed = conn.execute(
        "DELETE FROM p2p_entries
         WHERE entry_key=?1
           AND NOT EXISTS (
               SELECT 1 FROM p2p_owners o WHERE o.entry_key=p2p_entries.entry_key
           )",
        [key],
    )?;
    Ok(changed > 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::panic::{catch_unwind, AssertUnwindSafe};
    use std::sync::Arc;
    use std::thread;

    fn temp_dir(label: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "vgd-db-{label}-{}-{:?}",
            std::process::id(),
            thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn db_open_disk_concurrent_reopen_and_pragmas() {
        let dir = temp_dir("concurrent");
        let barrier = Arc::new(std::sync::Barrier::new(3));
        let mut threads = Vec::new();
        for _ in 0..2 {
            let dir = dir.clone();
            let barrier = barrier.clone();
            threads.push(thread::spawn(move || {
                barrier.wait();
                Db::open_in(&dir).unwrap()
            }));
        }
        barrier.wait();
        let db1 = threads.remove(0).join().unwrap();
        let db2 = threads.remove(0).join().unwrap();
        drop((db1, db2));
        let db = Db::open_in(&dir).unwrap();
        let conn = db.lock().unwrap();
        let journal: String = conn
            .query_row("PRAGMA journal_mode", [], |r| r.get(0))
            .unwrap();
        let sync: i64 = conn
            .query_row("PRAGMA synchronous", [], |r| r.get(0))
            .unwrap();
        let fk: i64 = conn
            .query_row("PRAGMA foreign_keys", [], |r| r.get(0))
            .unwrap();
        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(journal, "wal");
        assert_eq!(sync, 1);
        assert_eq!(fk, 1);
        assert_eq!(version, 1);
        assert_eq!(
            conn.query_row("PRAGMA busy_timeout", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            5000
        );
        drop(conn);
        drop(db);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn db_open_migration_rollback_and_newer_rejection() {
        let mut connection = Connection::open_in_memory().unwrap();
        assert!(
            migrate_with_schema(&mut connection, "CREATE TABLE partial(x); THIS IS INVALID;")
                .is_err()
        );
        let version: i64 = connection
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        let table: Option<String> = connection
            .query_row(
                "SELECT name FROM sqlite_master WHERE type='table' AND name='partial'",
                [],
                |r| r.get(0),
            )
            .optional()
            .unwrap();
        assert_eq!(version, 0);
        assert_eq!(table, None);

        connection.execute_batch("PRAGMA user_version=2").unwrap();
        assert!(migrate(&mut connection)
            .unwrap_err()
            .to_string()
            .contains("version 2"));
        assert_eq!(
            connection
                .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            2
        );
    }

    #[test]
    fn db_open_poison_rolls_back_and_recovers() {
        let db = Db::in_memory().unwrap();
        let panic = catch_unwind(AssertUnwindSafe(|| {
            let conn = db.lock().unwrap();
            conn.execute_batch("BEGIN; CREATE TABLE poison_probe(value INTEGER); INSERT INTO poison_probe VALUES(7);").unwrap();
            panic!("leave transaction open");
        }));
        assert!(panic.is_err());
        assert!(db.connection.is_poisoned());
        let conn = db.lock().unwrap();
        assert!(!db.connection.is_poisoned());
        assert!(conn.is_autocommit());
        let exists: Option<String> = conn
            .query_row(
                "SELECT name FROM sqlite_master WHERE type='table' AND name='poison_probe'",
                [],
                |r| r.get(0),
            )
            .optional()
            .unwrap();
        assert_eq!(exists, None);
        conn.execute_batch(
            "CREATE TABLE recovered(value INTEGER); BEGIN; INSERT INTO recovered VALUES(9); COMMIT;",
        )
        .unwrap();
        assert_eq!(
            conn.query_row("SELECT value FROM recovered", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            9
        );
    }

    #[cfg(feature = "p2p")]
    #[test]
    fn p2p_sqlite_shared_duplicate_owners_and_cascade() {
        let db = Db::in_memory().unwrap();
        let key = "shared";

        register_p2p_owner(&db, key, "first-locator", "card-a").unwrap();
        register_p2p_owner(&db, key, "replacement-locator", "card-b").unwrap();
        register_p2p_owner(&db, key, "replacement-locator", "card-b").unwrap();
        register_p2p_owner(&db, key, "replacement-locator", "card-a").unwrap();
        register_p2p_owner(&db, "blank-owner", "locator", " \t\n").unwrap();
        register_p2p_owner(&db, "blank-owner", "locator", "").unwrap();

        let retained = p2p_retained_entries(&db).unwrap();
        let shared = retained.iter().find(|entry| entry.entry_key == key).unwrap();
        assert_eq!(shared.locator_json, "first-locator");
        assert!(!retained.iter().any(|entry| entry.entry_key == "blank-owner"));
        {
            let conn = db.lock().unwrap();
            let blank_entries: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM p2p_entries WHERE entry_key='blank-owner'",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(blank_entries, 0);
        }

        assert!(release_p2p_owner(&db, "card-a").unwrap().is_empty());
        assert!(p2p_unowned_entry(&db, key).unwrap().is_none());
        assert!(p2p_retained_entries(&db)
            .unwrap()
            .iter()
            .any(|entry| entry.entry_key == key && entry.locator_json == "first-locator"));

        let unowned = P2pEntry {
            entry_key: key.to_string(),
            locator_json: "first-locator".to_string(),
        };
        assert_eq!(release_p2p_owner(&db, "card-b").unwrap(), vec![unowned]);
        assert_eq!(
            p2p_unowned_entry(&db, key).unwrap(),
            Some(P2pEntry {
                entry_key: key.to_string(),
                locator_json: "first-locator".to_string(),
            })
        );
        assert!(!p2p_retained_entries(&db)
            .unwrap()
            .iter()
            .any(|entry| entry.entry_key == key));

        register_p2p_owner(&db, key, "new-locator", "card-c").unwrap();
        assert!(!forget_unowned_p2p_entry(&db, key).unwrap());
        let retained = p2p_retained_entries(&db).unwrap();
        let shared = retained.iter().find(|entry| entry.entry_key == key).unwrap();
        assert_eq!(shared.locator_json, "first-locator");
        assert!(release_p2p_owner(&db, "card-c").unwrap().iter().any(|entry| entry.entry_key == key));
        assert!(forget_unowned_p2p_entry(&db, key).unwrap());
        assert!(p2p_unowned_entry(&db, key).unwrap().is_none());

        register_p2p_owner(&db, "cascade", "cascade-locator", "cascade-owner").unwrap();
        {
            let conn = db.lock().unwrap();
            conn.execute("DELETE FROM p2p_entries WHERE entry_key='cascade'", [])
                .unwrap();
            let owner_count: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM p2p_owners WHERE entry_key='cascade'",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(owner_count, 0);
        }
    }

    #[cfg(feature = "p2p")]
    #[test]
    fn p2p_sqlite_release_orphans_active_set_and_special_urls() {
        let db = Db::in_memory().unwrap();
        let special_owner = "https://example.test/a?x=1&y=two%20three&q=\"x\"'y'\\z_ä";
        let mut active = vec![
            special_owner.to_string(),
            "https://example.test/keep?a=1&b=two".to_string(),
            "mixed-active".to_string(),
        ];

        register_p2p_owner(&db, "special", "special-locator", special_owner).unwrap();
        register_p2p_owner(&db, "keep", "keep-locator", &active[1]).unwrap();
        register_p2p_owner(&db, "mixed", "mixed-locator", "mixed-active").unwrap();
        register_p2p_owner(&db, "mixed", "ignored-locator", "mixed-inactive").unwrap();
        register_p2p_owner(&db, "inactive", "inactive-locator", "inactive-owner").unwrap();

        for index in 0..2_000 {
            active.push(format!(
                "https://example.test/{index}?a=1&b=two%20three&q=\"x\"'y'\\z"
            ));
        }

        let unowned = release_p2p_orphans(&db, &active).unwrap();
        assert!(unowned.iter().any(|entry| entry.entry_key == "inactive"));
        assert!(!unowned.iter().any(|entry| entry.entry_key == "mixed"));
        assert!(p2p_retained_entries(&db)
            .unwrap()
            .iter()
            .any(|entry| entry.entry_key == "special"));
        {
            let conn = db.lock().unwrap();
            let special_count: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM p2p_owners WHERE owner_url=?1",
                    [special_owner],
                    |row| row.get(0),
                )
                .unwrap();
            let mixed_active_count: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM p2p_owners WHERE owner_url='mixed-active'",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            let mixed_inactive_count: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM p2p_owners WHERE owner_url='mixed-inactive'",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(special_count, 1);
            assert_eq!(mixed_active_count, 1);
            assert_eq!(mixed_inactive_count, 0);
        }

        let retained_before_empty = p2p_retained_entries(&db).unwrap();
        assert!(!retained_before_empty.is_empty());
        let total_entries = {
            let conn = db.lock().unwrap();
            conn.query_row("SELECT COUNT(*) FROM p2p_entries", [], |row| {
                row.get::<_, i64>(0)
            })
            .unwrap()
        };

        release_p2p_orphans(&db, &[]).unwrap();
        {
            let conn = db.lock().unwrap();
            let owner_count: i64 = conn
                .query_row("SELECT COUNT(*) FROM p2p_owners", [], |row| row.get(0))
                .unwrap();
            let entry_count: i64 = conn
                .query_row("SELECT COUNT(*) FROM p2p_entries", [], |row| row.get(0))
                .unwrap();
            assert_eq!(owner_count, 0);
            assert_eq!(entry_count, total_entries);
        }
        assert!(p2p_retained_entries(&db).unwrap().is_empty());
        assert_eq!(
            p2p_unowned_entry(&db, "special").unwrap(),
            Some(P2pEntry {
                entry_key: "special".to_string(),
                locator_json: "special-locator".to_string(),
            })
        );
    }

    #[cfg(feature = "p2p")]
    #[test]
    fn p2p_sqlite_legacy_import_merge_scope_and_marker() {
        let db = Db::in_memory().unwrap();
        let scope_a: &[u8] = b"scope-a";
        let scope_b: &[u8] = b"scope-b";
        assert!(!p2p_legacy_imported(&db, scope_a).unwrap());
        assert!(!p2p_legacy_imported(&db, scope_b).unwrap());

        let legacy = vec![
            (
                P2pEntry {
                    entry_key: "shared".to_string(),
                    locator_json: "first-locator".to_string(),
                },
                vec!["owner-a".to_string()],
            ),
            (
                P2pEntry {
                    entry_key: "shared".to_string(),
                    locator_json: "duplicate-locator".to_string(),
                },
                vec!["owner-a".to_string(), "owner-b".to_string()],
            ),
            (
                P2pEntry {
                    entry_key: "ownerless".to_string(),
                    locator_json: "ownerless-locator".to_string(),
                },
                Vec::new(),
            ),
        ];

        import_p2p_cache(&db, scope_a, &legacy).unwrap();
        assert!(p2p_legacy_imported(&db, scope_a).unwrap());
        assert!(!p2p_legacy_imported(&db, scope_b).unwrap());

        let shared = p2p_retained_entries(&db)
            .unwrap()
            .into_iter()
            .find(|entry| entry.entry_key == "shared")
            .unwrap();
        assert_eq!(shared.locator_json, "first-locator");
        let ownerless = p2p_unowned_entry(&db, "ownerless").unwrap().unwrap();
        assert_eq!(ownerless.locator_json, "ownerless-locator");
        {
            let conn = db.lock().unwrap();
            let mut stmt = conn
                .prepare("SELECT owner_url FROM p2p_owners WHERE entry_key='shared' ORDER BY owner_url")
                .unwrap();
            let owners = stmt
                .query_map([], |row| row.get::<_, String>(0))
                .unwrap()
                .collect::<std::result::Result<Vec<_>, _>>()
                .unwrap();
            assert_eq!(owners, vec!["owner-a".to_string(), "owner-b".to_string()]);
        }

        import_p2p_cache(
            &db,
            scope_b,
            &[(
                P2pEntry {
                    entry_key: "shared".to_string(),
                    locator_json: "scope-b-locator".to_string(),
                },
                vec!["owner-c".to_string()],
            )],
        )
        .unwrap();
        assert!(p2p_legacy_imported(&db, scope_b).unwrap());
        let shared = p2p_retained_entries(&db)
            .unwrap()
            .into_iter()
            .find(|entry| entry.entry_key == "shared")
            .unwrap();
        assert_eq!(shared.locator_json, "first-locator");
        {
            let conn = db.lock().unwrap();
            let owner_c_count: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM p2p_owners WHERE entry_key='shared' AND owner_url='owner-c'",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(owner_c_count, 1);
            conn.execute("DELETE FROM p2p_entries WHERE entry_key='ownerless'", [])
                .unwrap();
        }

        import_p2p_cache(&db, scope_a, &legacy).unwrap();
        assert!(p2p_unowned_entry(&db, "ownerless").unwrap().is_none());
        let shared = p2p_retained_entries(&db)
            .unwrap()
            .into_iter()
            .find(|entry| entry.entry_key == "shared")
            .unwrap();
        assert_eq!(shared.locator_json, "first-locator");
    }

    #[cfg(feature = "p2p")]
    #[test]
    fn p2p_sqlite_android_queue_orphan_release() {
        let db = Db::in_memory().unwrap();
        register_p2p_owner(&db, "keep", "keep-locator", "https://queue.test/keep").unwrap();
        register_p2p_owner(&db, "gone", "gone-locator", "https://queue.test/gone").unwrap();

        // Never imported: not the same as an authoritative empty queue.
        assert_eq!(release_android_p2p_orphans(&db).unwrap(), None);
        assert!(p2p_retained_entries(&db)
            .unwrap()
            .iter()
            .any(|entry| entry.entry_key == "gone"));

        replace_android_queue(
            &db,
            &[
                AndroidQueueRow {
                    url: "https://queue.test/keep".to_string(),
                    payload_json: "{}".to_string(),
                },
                // Duplicate URL by position must still preserve the owner.
                AndroidQueueRow {
                    url: "https://queue.test/keep".to_string(),
                    payload_json: "{}".to_string(),
                },
            ],
        )
        .unwrap();
        let released = release_android_p2p_orphans(&db).unwrap().unwrap();
        assert!(released.iter().any(|entry| entry.entry_key == "gone"));
        assert!(!released.iter().any(|entry| entry.entry_key == "keep"));
        assert!(p2p_retained_entries(&db)
            .unwrap()
            .iter()
            .any(|entry| entry.entry_key == "keep"));

        // A confirmed empty snapshot releases every owner in the same transaction.
        replace_android_queue(&db, &[]).unwrap();
        let released = release_android_p2p_orphans(&db).unwrap().unwrap();
        assert!(released.iter().any(|entry| entry.entry_key == "keep"));
        assert!(p2p_retained_entries(&db).unwrap().is_empty());
    }
}
