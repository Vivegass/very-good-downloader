//! Collection checkpoints. One row per requested occurrence, never per provider.
use crate::{
    db::{Db, Result},
    i18n::tr,
    music::{MusicList, Track},
};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    io::Read,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    Pending,
    Saved,
    Verified,
    Missing,
    Timeout,
    Denied,
    Mismatch,
    Failed,
    Skipped,
    Cancelled,
    Review,
}
impl Status {
    pub fn ok(self) -> bool {
        matches!(self, Self::Saved | Self::Verified)
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Pending => tr("в ожидании", "pending"),
            Self::Saved => tr("скачано", "saved"),
            Self::Verified => tr("уже проверено", "verified"),
            Self::Missing => tr("не найдено", "not found"),
            Self::Timeout => tr("отложено · тайм-аут", "deferred · timeout"),
            Self::Denied => tr("доступ запрещён · 403", "access denied · 403"),
            Self::Mismatch => tr("не совпало", "mismatch"),
            Self::Failed => tr("ошибка", "error"),
            Self::Skipped => tr("пропущено", "skipped"),
            Self::Cancelled => tr("отменено", "cancelled"),
            Self::Review => tr("проверить файл", "check file"),
        }
    }
    pub(crate) fn failure(msg: &str) -> Self {
        let m = msg.to_lowercase();
        let has = |words: &[&str]| words.iter().any(|w| m.contains(w));
        if has(&["403", "forbidden"]) {
            Self::Denied
        } else if has(&["timed out", "timeout", "тайм-аут", "истекло время"]) {
            Self::Timeout
        } else if has(&["mismatch", "не совп", "didn't match", "does not match"]) {
            Self::Mismatch
        } else if has(&[
            "not found",
            "не найден",
            "не наш",
            "couldn't find",
            "no match",
        ]) {
            Self::Missing
        } else {
            Self::Failed
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Attempt {
    pub at: u64,
    pub status: Status,
    pub source: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeferredInfo {
    pub retry_after: Option<u32>,
    #[serde(default)]
    pub review_required: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    key: String,
    pub title: String,
    pub status: Status,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deferred: Option<DeferredInfo>,
    pub source: String,
    pub attempts: u32,
    #[serde(default)]
    pub updated: u64,
    #[serde(default)]
    pub history: Vec<Attempt>,
    #[serde(default)]
    file: Option<(PathBuf, Vec<u8>)>,
}
#[derive(Default, Clone, Copy, Debug, Serialize, PartialEq, Eq)]
pub struct Totals {
    pub total: usize,
    pub processed: usize,
    pub successful: usize,
    pub missing: usize,
    pub pending: usize,
}
impl Totals {
    pub fn add(&mut self, b: Self) {
        self.total += b.total;
        self.processed += b.processed;
        self.successful += b.successful;
        self.missing += b.missing;
        self.pending += b.pending;
    }
    fn update(&mut self, old: Status, new: Status) {
        self.pending = self.pending - usize::from(old == Status::Pending)
            + usize::from(new == Status::Pending);
        self.processed = self.total - self.pending;
        self.successful = self.successful - usize::from(old.ok()) + usize::from(new.ok());
        self.missing = self.processed - self.successful;
    }
    pub fn partial(self) -> bool {
        self.successful > 0 && self.successful < self.total
    }
}
#[derive(Default, Debug)]
struct Snapshot {
    rows: Vec<Item>,
    totals: Totals,
    dirty: bool,
}
// Only the same live queue admission shares this checkpoint. The resolved list
// is bound before planning journal rows/paths; the view can reset independently.
// Never serialize it or print catalog/source URLs through Batch's Debug.
struct MusicAdmission {
    binding: [u8; 32],
    force: bool,
    list: MusicList,
}

impl std::fmt::Debug for MusicAdmission {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MusicAdmission").field("tracks", &self.list.tracks.len()).finish_non_exhaustive()
    }
}

#[derive(Clone, Debug)]
pub struct Batch(Arc<Mutex<Snapshot>>, pub(crate) String, Arc<Mutex<Option<MusicAdmission>>>);

impl Default for Batch {
    fn default() -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let seq = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        Self(Default::default(), format!("{}-{seq}-{}", std::process::id(), now.as_nanos()), Default::default())
    }
}

impl Batch {
    pub(crate) fn retry_view(&self) -> Self {
        Self(Default::default(), self.1.clone(), self.2.clone())
    }

    /// Bind an ordered list to the first admission and restore only the volatile
    /// identity metadata that R3 used in its publication and journal hashes.
    /// A retry never changes the requested recording/occurrence or policy. A
    /// changed source, stable ID, display/album, shape or policy must be a new
    /// explicit admission, not silently mapped to somebody else's receipt.
    pub(crate) fn freeze_music(&self, binding: &str, list: &mut MusicList, force: bool,
                              stable: impl Fn(&Track) -> bool) -> bool {
        let binding: [u8; 32] = Sha256::digest(binding.as_bytes()).into();
        let mut checkpoint = self.2.lock().unwrap();
        let Some(old) = checkpoint.as_ref() else {
            // Cover/preview are transport metadata, not receipt identity. Keep
            // the first identity fields in memory, but do not retain expiring
            // preview/cover URLs in the checkpoint.
            let mut first = list.clone();
            for track in &mut first.tracks {
                track.preview_url = None;
                track.cover = None;
            }
            *checkpoint = Some(MusicAdmission { binding, force, list: first });
            return true;
        };
        if old.binding != binding || (force && !old.force)
            || old.list.name != list.name || old.list.service != list.service
            || old.list.single != list.single || old.list.by_album != list.by_album
            || old.list.tracks.len() != list.tracks.len() {
            return false;
        }
        // Validate the entire ordered occurrence list before mutating any row.
        // Never merge separate explicit sources/versions on matching titles.
        for (admitted, current) in old.list.tracks.iter().zip(&list.tracks) {
            if admitted.key != current.key || admitted.source != current.source
                || admitted.isrc != current.isrc || admitted.artist != current.artist
                || admitted.title != current.title || admitted.album != current.album {
                return false;
            }
            let drift = admitted.duration.map(f64::to_bits) != current.duration.map(f64::to_bits)
                || admitted.year != current.year || admitted.track_number != current.track_number;
            if drift && (!stable(admitted) || !stable(current)) {
                return false;
            }
        }
        // Use the exact original values for BOTH the journal row and worker
        // Publication keys, including numbered occurrences and replacement/copy.
        for (admitted, current) in old.list.tracks.iter().zip(&mut list.tracks) {
            current.duration = admitted.duration;
            current.year = admitted.year;
            current.track_number = admitted.track_number;
        }
        true
    }
}
impl From<Vec<Item>> for Batch {
    fn from(rows: Vec<Item>) -> Self {
        let batch = Self::default();
        batch.install(rows);
        batch
    }
}
impl Batch {
    pub fn totals(&self) -> Option<Totals> {
        let t = self.0.lock().unwrap().totals;
        (t.total > 0).then_some(t)
    }
    pub fn page(
        &self,
        page: usize,
        size: usize,
        filter: impl Fn(&Item) -> bool,
    ) -> (usize, Vec<Item>) {
        let s = self.0.lock().unwrap();
        let mut count = 0;
        let mut rows = vec![];
        for item in &s.rows {
            if filter(item) {
                if count >= page * size && rows.len() < size {
                    rows.push(item.clone());
                }
                count += 1;
            }
        }
        (count, rows)
    }
    pub fn folder(&self) -> Option<PathBuf> {
        self.0.lock().unwrap().rows.iter().find_map(|r| {
            let (path, _) = r.file.as_ref()?;
            path.parent().map(Path::to_owned)
        })
    }
    pub fn rows(&self) -> Vec<Item> {
        self.0.lock().unwrap().rows.clone()
    }
    pub fn unsaved(&self) -> bool {
        self.0.lock().unwrap().dirty
    }
    fn install(&self, rows: Vec<Item>) {
        let total = rows.len();
        let mut totals = Totals {
            total,
            pending: total,
            ..Default::default()
        };
        for r in &rows {
            totals.update(Status::Pending, r.status);
        }
        *self.0.lock().unwrap() = Snapshot {
            rows,
            totals,
            dirty: false,
        };
    }
    pub fn recent(db: &Db) -> Result<Vec<(String, Batch)>> {
        let c = db.lock()?;
        schema(&c)?;
        let mut stmt =
            c.prepare("SELECT scope,name FROM batch_runs ORDER BY stamp DESC LIMIT 10")?;
        let mut out = vec![];
        for row in stmt.query_map([], |r| {
            Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, String>(1)?))
        })? {
            let (scope, name) = row?;
            let b = Batch::from(load(&c, &scope)?);
            out.push((name, b));
        }
        drop(stmt);
        drop(c);
        // Never hold the shared SQLite connection while checking the filesystem.
        for (_, batch) in &out {
            let mut rows = batch.rows();
            for r in &mut rows {
                if r.status.ok() && !r.file.as_ref().is_some_and(|(path, _)| path.is_file()) {
                    r.status = Status::Review;
                }
            }
            batch.install(rows);
        }
        Ok(out)
    }
}
fn schema(c: &rusqlite::Connection) -> Result<()> {
    c.execute_batch("CREATE TABLE IF NOT EXISTS batch_runs(scope BLOB PRIMARY KEY,name TEXT NOT NULL, stamp INTEGER);
 CREATE TABLE IF NOT EXISTS batch_items(scope BLOB,position INTEGER,payload TEXT NOT NULL,PRIMARY KEY(scope,position));")?;
    Ok(())
}
fn load(c: &rusqlite::Connection, scope: &[u8]) -> Result<Vec<Item>> {
    let mut stmt = c.prepare("SELECT payload FROM batch_items WHERE scope=? ORDER BY position")?;
    let mut rows = vec![];
    for value in stmt.query_map([scope], |r| r.get::<_, String>(0))? {
        rows.push(serde_json::from_str(&value?)?);
    }
    Ok(rows)
}
fn journal_digest(p: &Path) -> Option<Vec<u8>> {
    if !p.symlink_metadata().ok()?.is_file() { return None; }
    let mut hash = digest(p)?;
    let lrc = p.with_extension("lrc");
    match lrc.symlink_metadata() {
        Ok(meta) if meta.is_file() => hash.extend(digest(&lrc)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        _ => return None,
    }
    Some(hash)
}

pub(crate) fn digest(p: &Path) -> Option<Vec<u8>> {
    digest_checked(p, || true)
}

pub(crate) fn digest_checked(p: &Path, mut proceed: impl FnMut() -> bool) -> Option<Vec<u8>> {
    let mut f = std::fs::File::open(p).ok()?;
    let mut h = Sha256::new();
    let mut buf = [0u8; 65536];
    if f.metadata().ok()?.len() == 0 {
        return None;
    }
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        if !proceed() { return None; }
    }
    Some(h.finalize().to_vec())
}
/// One writer per collection, including across independent database handles.
/// Like source_ledger::lock, never unlink the lock file: another waiter may
/// already have opened it. The OS releases ownership on exit or a crash.
pub(crate) struct ScopeLock {
    key: Vec<u8>,
    _file: std::fs::File,
}

impl ScopeLock {
    pub fn acquire_in(
        profile: &Path,
        scope: &str,
        mut check_cancel: impl FnMut() -> std::result::Result<(), crate::downloader::DlError>,
    ) -> std::result::Result<Self, crate::downloader::DlError> {
        use crate::downloader::DlError;
        use std::fs::{OpenOptions, TryLockError};
        let key = Sha256::digest(scope.as_bytes()).to_vec();
        let name: String = key.iter().map(|b| format!("{b:02x}")).collect();
        let dir = profile.join("batch-locks");
        let failure = |e: std::io::Error| {
            DlError::Failed(format!(
                "{}: {e}",
                tr(
                    "не удалось заблокировать историю коллекции",
                    "could not lock collection history"
                )
            ))
        };
        std::fs::create_dir_all(&dir).map_err(failure)?;
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(dir.join(format!("{name}.lock")))
            .map_err(failure)?;
        loop {
            check_cancel()?;
            match file.try_lock() {
                Ok(()) => return Ok(Self { key, _file: file }),
                Err(TryLockError::WouldBlock) => {
                    std::thread::sleep(std::time::Duration::from_millis(100))
                }
                Err(TryLockError::Error(e)) => return Err(failure(e)),
            }
        }
    }
}

pub(crate) struct Journal<'a> {
    db: &'a Db,
    scope: ScopeLock,
    view: Batch,
    pub known: std::collections::HashSet<PathBuf>,
}
impl<'a> Journal<'a> {
    pub fn begin(
        db: &'a Db,
        view: Batch,
        lease: ScopeLock,
        name: &str,
        tracks: &[Track],
        force: bool,
    ) -> Result<Self> {
        let scope = &lease.key;
        let mut c = db.lock()?;
        schema(&c)?;
        let tx = c.transaction()?;
        let mut old: HashMap<_, _> = load(&tx, scope)?
            .into_iter()
            .map(|r| (r.key.clone(), r))
            .collect();
        tx.execute(
            "INSERT OR REPLACE INTO batch_runs VALUES(?,?,unixepoch())",
            params![scope, name],
        )?;
        tx.execute("DELETE FROM batch_items WHERE scope=?", [scope])?;
        let mut seen = HashMap::new();
        let mut rows = vec![];
        for (i, t) in tracks.iter().enumerate() {
            let id = format!(
                "{:?}",
                (
                    &t.key,
                    t.source.as_deref().map(|src| Sha256::digest(src.as_bytes()).to_vec()),
                    &t.isrc,
                    &t.artist,
                    &t.title,
                    &t.album,
                    t.duration,
                    t.year,
                    t.track_number
                )
            );
            let occurrence = seen.entry(id.clone()).or_insert(0);
            *occurrence += 1;
            let key = format!(
                "{:?}",
                Sha256::digest(format!("{id}#{occurrence}").as_bytes())
            );
            let mut row = old.remove(&key).unwrap_or(Item {
                key,
                title: t.display(),
                status: Status::Pending,
                deferred: None,
                source: String::new(),
                attempts: 0,
                updated: 0,
                history: vec![],
                file: None,
            });
            row.status = Status::Pending;
            row.deferred = None;
            if force {
                row.file = None;
            }
            tx.execute(
                "INSERT INTO batch_items VALUES(?,?,?)",
                params![scope, i as i64, serde_json::to_string(&row)?],
            )?;
            rows.push(row);
        }
        tx.commit()?;
        let known = rows
            .iter()
            .filter_map(|r| r.file.as_ref().map(|(p, _)| p.clone()))
            .collect();
        view.install(rows);
        Ok(Self {
            db,
            scope: lease,
            view,
            known,
        })
    }
    fn save(&self, i: usize, status: Status, change: impl FnOnce(&mut Item)) {
        let row = {
            let mut s = self.view.0.lock().unwrap();
            let old = s.rows[i].status;
            s.totals.update(old, status);
            let row = &mut s.rows[i];
            row.status = status;
            row.deferred = None;
            row.updated = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            change(row);
            row.clone()
        };
        let persist = || -> Result<()> {
            self.db.lock()?.execute(
                "UPDATE batch_items SET payload=? WHERE scope=? AND position=?",
                params![serde_json::to_string(&row)?, self.scope.key, i as i64],
            )?;
            Ok(())
        };
        if persist().is_err() {
            self.view.0.lock().unwrap().dirty = true;
        }
    }
    pub fn reuse(&self, i: usize) -> bool {
        let file = self.view.0.lock().unwrap().rows[i].file.clone();
        let Some((path, hash)) = file else {
            return false;
        };
        if !path.exists() {
            self.save(i, Status::Review, |_| {});
            return false;
        }
        let valid = journal_digest(&path).as_ref() == Some(&hash);
        self.save(
            i,
            if valid {
                Status::Verified
            } else {
                Status::Review
            },
            |_| {},
        );
        // Even a changed file must not be fetched again by ordinary retry.
        true
    }
    pub fn record_deferred(&self, i: usize, retry_after: Option<u32>) {
        self.record_hold(i, retry_after, false);
    }
    pub fn record_hold(&self, i: usize, retry_after: Option<u32>, review_required: bool) {
        self.save(i, Status::Pending, |row| {
            row.source = "telegram".into();
            row.attempts += 1;
            row.deferred = Some(DeferredInfo { retry_after, review_required });
        });
    }

    pub fn record(&self, i: usize, status: Status, source: &str, path: Option<&Path>) {
        let file = path.and_then(|p| Some((p.to_owned(), journal_digest(p)?)));
        let status = if status.ok() && file.is_none() {
            Status::Review
        } else {
            status
        };
        self.save(i, status, |r| {
            if !matches!(status, Status::Skipped | Status::Review) {
                r.attempts += 1;
            }
            r.source = if source.contains("://") || source.contains(['/', '\\', '?']) {
                String::new()
            } else {
                source.chars().take(64).collect()
            };
            if !matches!(status, Status::Skipped | Status::Review) {
                r.history.push(Attempt {
                    at: r.updated,
                    status,
                    source: r.source.clone(),
                });
            }
            if file.is_some() || !status.ok() {
                r.file = file;
            }
        });
    }
    pub fn cancel(&self) {
        for (i, row) in self.view.rows().iter().enumerate() {
            if row.status == Status::Pending {
                self.save(i, Status::Cancelled, |_| {});
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn telegram_deferred_journal_is_backward_compatible_and_cancel_clears_metadata() {
        let db = Db::in_memory().unwrap();
        let view = Batch::default();
        let scope = format!("vgd-qa-deferred-{}", std::process::id());
        let journal = Journal::begin(
            &db, view.clone(), lease(&std::env::temp_dir(), &scope),
            "synthetic fixture", &tracks(2), false,
        ).unwrap();
        journal.record_deferred(0, Some(12));
        journal.record_deferred(1, None);
        let totals = view.totals().unwrap();
        assert_eq!((totals.total, totals.pending, totals.missing), (2, 2, 0));
        let stored = Batch::recent(&db).unwrap()[0].1.rows();
        assert_eq!(stored[0].status, Status::Pending);
        assert_eq!(stored[0].deferred, Some(DeferredInfo { review_required: false, retry_after: Some(12) }));
        assert_eq!(stored[1].deferred, Some(DeferredInfo { review_required: false, retry_after: None }));
        let persisted = serde_json::to_value(&stored[0]).unwrap();
        assert_eq!(persisted["status"], "Pending");
        let legacy: DeferredInfo = serde_json::from_str(r#"{"retry_after":null}"#).unwrap();
        assert_eq!(stored[1].deferred, Some(legacy));
        journal.record_hold(0, None, true);
        let reopened = Batch::recent(&db).unwrap()[0].1.rows();
        assert!(reopened[0].deferred.unwrap().review_required);
        journal.cancel();
        assert!(view.rows().iter().all(|row| row.status == Status::Cancelled && row.deferred.is_none()));
    }

    #[test]
    fn telegram_deferred_status_is_pending_not_missing() {
        let mut t = Totals { total: 1, pending: 1, ..Default::default() };
        t.update(Status::Pending, Status::Pending);
        assert_eq!((t.pending, t.processed, t.missing), (1, 0, 0));
        t.update(Status::Pending, Status::Saved);
        let mut row: Item = serde_json::from_value(serde_json::json!({
            "key": "fixture", "title": "Synthetic", "status": "Pending", "source": "telegram", "attempts": 0
        })).unwrap();
        assert_eq!(row.deferred, None);
        row.deferred = Some(DeferredInfo { review_required: false, retry_after: None });
        let value = serde_json::to_value(&row).unwrap();
        assert_eq!(value["status"], "Pending");
        assert_eq!(serde_json::from_value::<Item>(value).unwrap().deferred, row.deferred);
        assert_eq!((t.pending, t.processed, t.successful, t.missing), (0, 1, 1, 0));
    }
    fn lease(dir: &Path, scope: &str) -> ScopeLock {
        ScopeLock::acquire_in(dir, scope, || Ok(())).unwrap()
    }
    fn tracks(n: usize) -> Vec<Track> {
        (0..n)
            .map(|i| Track {
                key: format!("fixture:{i}"),
                artist: "artist".into(),
                title: "same title".into(),
                album: format!("release {i}"),
                ..Default::default()
            })
            .collect()
    }
    #[test]
    fn batch_partial_restart_idempotent() {
        let dir = std::env::temp_dir().join(format!(
            "vgd-queue-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&dir).unwrap();
        let file = |i| dir.join(format!("fixture-{i}"));
        let mut list = tracks(2959);
        let view = Batch::default();
        {
            let db = Db::open_in(&dir).unwrap();
            let journal = Journal::begin(
                &db,
                view.clone(),
                lease(&dir, "scope"),
                "fixture",
                &list,
                false,
            )
            .unwrap();
            for i in 0..2389 {
                std::fs::write(file(i), format!("local synthetic payload {i}")).unwrap();
                journal.record(i, Status::Saved, "fallback", Some(&file(i)));
            }
            for i in 2389..2959 {
                journal.record(i, Status::Missing, "", None);
            }
            journal.record(0, Status::Saved, "fallback", Some(&file(0)));
            assert_eq!(
                view.totals().unwrap(),
                Totals {
                    total: 2959,
                    processed: 2959,
                    successful: 2389,
                    missing: 570,
                    pending: 0
                }
            );
            assert!(view.totals().unwrap().partial());
            assert_eq!(view.page(1, 12, |r| !r.status.ok()).0, 570);
        }
        {
            let db = Db::open_in(&dir).unwrap();
            assert_eq!(Batch::recent(&db).unwrap()[0].1.totals(), view.totals());
            list.reverse();
            list.push(tracks(2960).pop().unwrap());
            let j = Journal::begin(
                &db,
                view.clone(),
                lease(&dir, "scope"),
                "fixture",
                &list,
                false,
            )
            .unwrap();
            assert_eq!((0..2960).filter(|i| !j.reuse(*i)).count(), 571);
            assert_eq!(view.totals().unwrap().successful, 2389);
            assert_eq!(
                Batch::recent(&db).unwrap()[0].1.totals().unwrap().pending,
                571
            );
            j.cancel();
            assert_eq!(view.totals().unwrap().missing, 571);
            assert_eq!(view.rows()[0].status, Status::Cancelled);
            std::fs::write(file(2388), b"local synthetic payloae 2388").unwrap();
            assert!(j.reuse(570));
            assert_eq!(view.rows()[570].status, Status::Review);
            std::fs::remove_file(file(2387)).unwrap();
            assert!(!j.reuse(571));
            assert_eq!(view.rows()[571].status, Status::Review);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn batch_mixed_terminal_outcomes() {
        let db = Db::in_memory().unwrap();
        let view = Batch::default();
        let j = Journal::begin(
            &db,
            view.clone(),
            lease(&std::env::temp_dir(), "vgd-qa-mixed"),
            "fixture",
            &tracks(5),
            false,
        )
        .unwrap();
        for (i, (message, status)) in [
            ("HTTP 403", Status::Denied),
            ("timed out", Status::Timeout),
            ("не найдено", Status::Missing),
            ("mismatch", Status::Mismatch),
        ]
        .iter()
        .enumerate()
        {
            assert_eq!(Status::failure(message), *status);
            j.record(i, *status, "", None);
        }
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        j.record(4, Status::Timeout, "first", None);
        j.record(4, Status::Saved, "fallback", Some(&fixture));
        assert_eq!(view.totals().unwrap().missing, 4);
        let rows = Batch::recent(&db).unwrap()[0].1.rows();
        assert_eq!(rows[4].history.len(), 2);
        assert_eq!(rows[4].history[0].status, Status::Timeout);
        assert_eq!(rows[4].history[1].source, "fallback");
        assert!(rows[4].updated > 0);
        for i in 0..4 {
            j.record(i, Status::Saved, "fallback", Some(&fixture));
        }
        assert_eq!(
            view.totals().unwrap(),
            Totals {
                total: 5,
                processed: 5,
                successful: 5,
                pending: 0,
                missing: 0
            }
        );
        assert!(!view.totals().unwrap().partial());
    }
}
