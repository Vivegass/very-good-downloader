//! Persistent ownership of P2P cache entries, stored in the shared SQLite database.

use std::collections::HashSet;
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::{SourceLocator, locator_url};

const INDEX_FILE: &str = "cache-index.json";
const LOCK_FILE: &str = ".cache-lock";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct CacheIndex {
    #[serde(default)]
    entries: Vec<CacheEntry>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct CacheEntry {
    locator: SourceLocator,
    #[serde(default)]
    owners: HashSet<String>,
}

fn root() -> PathBuf {
    crate::appinfo::data_dir().join("p2p")
}

type CacheResult<T> = Result<T, super::P2pError>;

fn db_error(error: impl std::fmt::Display) -> super::P2pError {
    super::P2pError::Other(crate::tr_format!(
        "База кэша P2P недоступна: {}",
        "P2P cache database unavailable: {}",
        error
    ))
}

fn scope(root: &Path) -> CacheResult<Vec<u8>> {
    crate::db::dir_key(root).map_err(db_error)
}

fn key(locator: &SourceLocator) -> String {
    let (namespace, identity) = match locator {
        SourceLocator::Torrent { magnet, .. } => ("torrent:", super::torrent_cache_key(magnet)),
        SourceLocator::Soulseek { .. } => ("soulseek:", locator_url(locator)),
    };
    let digest = Sha256::digest(identity.as_bytes());
    format!(
        "{namespace}{}",
        digest
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    )
}

fn checked_locator(entry: &crate::db::P2pEntry) -> CacheResult<SourceLocator> {
    let locator: SourceLocator = serde_json::from_str(&entry.locator_json).map_err(|e| {
        super::P2pError::Other(crate::tr_format!(
            "Некорректный адрес кэша P2P в базе: {}",
            "invalid P2P cache locator in database: {}",
            e
        ))
    })?;
    if key(&locator) != entry.entry_key {
        return Err(super::P2pError::Other(
            crate::i18n::tr(
                "Ключ кэша P2P не соответствует адресу.",
                "P2P cache key does not match its locator.",
            )
            .into(),
        ));
    }
    Ok(locator)
}

/// Import the legacy JSON only after validating the database marker and the entire file.
pub(crate) fn import_legacy_in(db: &crate::db::Db, root: &Path) -> CacheResult<bool> {
    let scope = scope(root)?;
    if crate::db::p2p_legacy_imported(db, &scope).map_err(db_error)? {
        return Ok(true);
    }
    let path = root.join(INDEX_FILE);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(super::P2pError::Io(e)),
    };
    let legacy: CacheIndex = serde_json::from_slice(&bytes).map_err(|e| {
        super::P2pError::Other(crate::tr_format!(
            "Некорректный индекс кэша P2P: {}",
            "invalid P2P cache index: {}",
            e
        ))
    })?;
    let entries = legacy
        .entries
        .into_iter()
        .map(|entry| {
            let json = serde_json::to_string(&entry.locator).map_err(|e| {
                super::P2pError::Other(crate::tr_format!(
                    "Не удалось сериализовать адрес кэша P2P: {}",
                    "could not serialize P2P cache locator: {}",
                    e
                ))
            })?;
            Ok((
                crate::db::P2pEntry {
                    entry_key: key(&entry.locator),
                    locator_json: json,
                },
                entry.owners.into_iter().collect::<Vec<_>>(),
            ))
        })
        .collect::<CacheResult<Vec<_>>>()?;
    crate::db::import_p2p_cache(db, &scope, &entries).map_err(db_error)?;
    Ok(true)
}

/// Register before any transfer/cache access. Failure must stop that transfer.
pub(crate) fn register_in(
    db: &crate::db::Db,
    root: &Path,
    owner: &str,
    locator: &SourceLocator,
    cancel: Option<&tokio_util::sync::CancellationToken>,
) -> CacheResult<()> {
    if owner.trim().is_empty() {
        return Err(super::P2pError::Other(
            crate::i18n::tr("Пустой владелец кэша P2P.", "P2P cache owner is empty.").into(),
        ));
    }
    let _lifecycle = lifecycle_lock_at(root, cancel)?;
    if cancel.is_some_and(tokio_util::sync::CancellationToken::is_cancelled) {
        return Err(super::P2pError::Cancelled);
    }
    import_legacy_in(db, root)?;
    let locator_json = serde_json::to_string(locator).map_err(|e| {
        super::P2pError::Other(crate::tr_format!(
            "Не удалось сериализовать адрес кэша P2P: {}",
            "could not serialize P2P cache locator: {}",
            e
        ))
    })?;
    crate::db::register_p2p_owner(db, &key(locator), &locator_json, owner).map_err(db_error)
}

pub(crate) fn register(owner: &str, locator: &SourceLocator) -> CacheResult<()> {
    let root = root();
    let db = crate::db::Db::global().map_err(db_error)?;
    register_in(db, &root, owner, locator, None)
}

pub(crate) fn release(db: &crate::db::Db, owner: &str) -> CacheResult<Vec<crate::db::P2pEntry>> {
    crate::db::release_p2p_owner(db, owner).map_err(db_error)
}

pub(crate) fn unowned(db: &crate::db::Db, key: &str) -> CacheResult<Option<crate::db::P2pEntry>> {
    crate::db::p2p_unowned_entry(db, key).map_err(db_error)
}

#[cfg(target_os = "android")]
pub(crate) fn retained(db: &crate::db::Db) -> CacheResult<Vec<crate::db::P2pEntry>> {
    crate::db::p2p_retained_entries(db).map_err(db_error)
}

#[cfg(any(target_os = "android", test))]
pub(crate) fn release_orphans(
    db: &crate::db::Db,
    active: &[String],
) -> CacheResult<Vec<crate::db::P2pEntry>> {
    crate::db::release_p2p_orphans(db, active).map_err(db_error)
}

pub(crate) fn forget(db: &crate::db::Db, key: &str) -> CacheResult<bool> {
    crate::db::forget_unowned_p2p_entry(db, key).map_err(db_error)
}

pub(crate) fn entry_key(locator: &SourceLocator) -> String {
    key(locator)
}

pub(crate) fn checked_locator_for_cleanup(
    entry: &crate::db::P2pEntry,
) -> CacheResult<SourceLocator> {
    checked_locator(entry)
}

pub(crate) fn lock_unowned_in(
    db: &crate::db::Db,
    root: &Path,
    entry_key: &str,
) -> CacheResult<Option<(File, SourceLocator)>> {
    let guard = lifecycle_lock_at(root, None)?;
    import_legacy_in(db, root)?;
    let Some(entry) = unowned(db, entry_key)? else {
        return Ok(None);
    };
    let locator = checked_locator_for_cleanup(&entry)?;
    Ok(Some((guard, locator)))
}

/// Cross-process lifecycle lock. The zero-byte lockfile is deliberately retained.
pub(crate) fn lifecycle_lock_in(
    root: &Path,
    cancel: Option<&tokio_util::sync::CancellationToken>,
) -> CacheResult<File> {
    lifecycle_lock_at(root, cancel)
}

fn lifecycle_lock_at(
    root: &Path,
    cancel: Option<&tokio_util::sync::CancellationToken>,
) -> CacheResult<File> {
    std::fs::create_dir_all(root)?;
    let file = std::fs::OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .open(root.join(LOCK_FILE))?;
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if cancel.is_some_and(tokio_util::sync::CancellationToken::is_cancelled) {
            return Err(super::P2pError::Cancelled);
        }
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(std::fs::TryLockError::WouldBlock) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(std::fs::TryLockError::WouldBlock) => {
                return Err(super::P2pError::Io(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "P2P cache lifecycle lock timed out",
                )));
            }
            Err(std::fs::TryLockError::Error(e)) => return Err(super::P2pError::Io(e)),
        }
    }
}

pub(crate) fn cache_path(root: &Path, locator: &SourceLocator) -> PathBuf {
    match locator {
        SourceLocator::Soulseek {
            username,
            remote_filename,
            size,
        } => soulseek_path(&root.join("soulseek"), username, remote_filename, *size),
        SourceLocator::Torrent { magnet, .. } => {
            root.join("torrent").join(super::torrent_cache_key(magnet))
        }
    }
}

pub(crate) fn soulseek_path(
    cache_dir: &Path,
    username: &str,
    filename: &str,
    size: u64,
) -> PathBuf {
    let hash = Sha256::digest(format!("{username}\0{filename}\0{size}").as_bytes());
    cache_dir
        .join("stream-cache")
        .join(format!("{}.flac.part", hex(&hash[..16])))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn temp_root(name: &str) -> PathBuf {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "vgd-p2p-cache-{name}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    fn locator(file_index: usize) -> SourceLocator {
        SourceLocator::Torrent {
            magnet: "magnet:?xt=urn:btih:0123456789012345678901234567890123456789".into(),
            file_index,
            torrent_url: None,
        }
    }

    fn test_db(root: &Path) -> crate::db::Db {
        crate::db::Db::open_in(&root.join("db")).unwrap()
    }

    #[test]
    fn shared_cache_survives_until_last_owner_leaves() {
        let root = temp_root("owners");
        let db = test_db(&root);
        register_in(&db, &root, "card-a", &locator(0), None).unwrap();
        register_in(&db, &root, "card-b", &locator(1), None).unwrap();
        assert!(release(&db, "card-a").unwrap().is_empty());
        let retained = crate::db::p2p_retained_entries(&db).unwrap();
        assert_eq!(retained.len(), 1);
        assert_eq!(checked_locator(&retained[0]).unwrap(), locator(0));
        let released = release(&db, "card-b").unwrap();
        assert_eq!(released.len(), 1);
        assert_eq!(checked_locator(&released[0]).unwrap(), locator(0));
        assert!(unowned(&db, &key(&locator(0))).unwrap().is_some());
        let _guard = lifecycle_lock_in(&root, None).unwrap();
        assert!(forget(&db, &key(&locator(0))).unwrap());
        assert!(unowned(&db, &key(&locator(0))).unwrap().is_none());
        drop(_guard);
        drop(db);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn orphan_cleanup_keeps_only_saved_queue_urls() {
        let root = temp_root("orphans");
        let db = test_db(&root);
        let deleted = SourceLocator::Torrent {
            magnet: "magnet:?xt=urn:btih:abcdefabcdefabcdefabcdefabcdefabcdefabcd".into(),
            file_index: 1,
            torrent_url: None,
        };
        register_in(&db, &root, "active", &locator(0), None).unwrap();
        register_in(&db, &root, "deleted", &deleted, None).unwrap();
        let released = release_orphans(&db, &["active".into()]).unwrap();
        assert_eq!(released.len(), 1);
        assert_eq!(checked_locator(&released[0]).unwrap(), deleted);
        assert!(unowned(&db, &key(&locator(0))).unwrap().is_none());
        let retained = crate::db::p2p_retained_entries(&db).unwrap();
        assert_eq!(retained.len(), 1);
        assert_eq!(checked_locator(&retained[0]).unwrap(), locator(0));
        drop(db);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn re_registration_protects_cache_before_guarded_recheck() {
        let root = temp_root("reregister");
        let db = test_db(&root);
        let locator = locator(0);
        register_in(&db, &root, "old", &locator, None).unwrap();
        let unowned_rows = release(&db, "old").unwrap();
        let path = cache_path(&root, &locator);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"cache").unwrap();
        register_in(&db, &root, "new", &locator, None).unwrap();
        assert!(
            lock_unowned_in(&db, &root, &unowned_rows[0].entry_key)
                .unwrap()
                .is_none()
        );
        assert!(path.exists());
        drop(db);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn malformed_legacy_index_fails_closed_without_deleting_cache() {
        let root = temp_root("malformed");
        let db = test_db(&root);
        register_in(&db, &root, "old-owner", &locator(0), None).unwrap();
        let released = release(&db, "old-owner").unwrap();
        let path = cache_path(&root, &locator(0));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"cache").unwrap();
        std::fs::write(root.join(INDEX_FILE), b"{bad").unwrap();
        assert!(lock_unowned_in(&db, &root, &released[0].entry_key).is_err());
        assert!(path.exists());
        assert_eq!(std::fs::read(root.join(INDEX_FILE)).unwrap(), b"{bad");
        drop(db);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn paused_owner_is_retained_until_explicit_release() {
        let root = temp_root("paused");
        let db = test_db(&root);
        let url = "magnet:?xt=urn:btih:0123456789012345678901234567890123456789";
        register_in(&db, &root, url, &locator(0), None).unwrap();
        let mut queue = crate::queue::Queue::new(
            crate::settings::Settings::default(),
            std::sync::Arc::new(|_| {}),
        );
        let id = queue.add(url.into(), Default::default(), None, None);
        queue.pause(id);
        assert_eq!(queue.job(id).unwrap().state, crate::queue::State::Paused);
        assert!(release_orphans(&db, &[url.into()]).unwrap().is_empty());
        assert!(unowned(&db, &key(&locator(0))).unwrap().is_none());
        drop(db);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn soulseek_path_is_unique_and_stable() {
        let root = Path::new("cache");
        let a = soulseek_path(root, "user", "a.flac", 42);
        assert_eq!(a, soulseek_path(root, "user", "a.flac", 42));
        assert_ne!(a, soulseek_path(root, "user", "b.flac", 42));
        assert!(a.to_string_lossy().ends_with(".flac.part"));
    }
}
