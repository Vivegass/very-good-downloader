//! Persistent ownership of P2P cache entries.
//!
//! Queue URLs are stable across Android process restarts (unlike in-memory job IDs).
//! An entry may be shared by duplicate cards; physical data is removed only after
//! its last owner disappears. Pausing never changes this index.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::{locator_url, SourceLocator};

const INDEX_FILE: &str = "cache-index.json";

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

fn lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

fn load(root: &Path) -> CacheIndex {
    std::fs::read(root.join(INDEX_FILE))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn save(root: &Path, index: &CacheIndex) {
    if let Err(e) = std::fs::create_dir_all(root) {
        tracing::warn!(error = %e, "P2P cache index directory creation failed");
        return;
    }
    match serde_json::to_vec(index) {
        Ok(bytes) => {
            if let Err(e) = std::fs::write(root.join(INDEX_FILE), bytes) {
                tracing::warn!(error = %e, "P2P cache index write failed");
            }
        }
        Err(e) => tracing::warn!(error = %e, "P2P cache index serialization failed"),
    }
}

fn same_cache(a: &SourceLocator, b: &SourceLocator) -> bool {
    match (a, b) {
        (SourceLocator::Torrent { magnet: a, .. }, SourceLocator::Torrent { magnet: b, .. }) => {
            super::torrent_cache_key(a) == super::torrent_cache_key(b)
        }
        _ => locator_url(a) == locator_url(b),
    }
}

pub(crate) fn register(owner: &str, locator: &SourceLocator) {
    register_at(&root(), owner, locator);
}

fn register_at(root: &Path, owner: &str, locator: &SourceLocator) {
    if owner.trim().is_empty() {
        return;
    }
    let _guard = lock();
    let mut index = load(root);
    if let Some(entry) = index
        .entries
        .iter_mut()
        .find(|entry| same_cache(&entry.locator, locator))
    {
        // Keep the first file index: all files of one torrent share the same cache.
        entry.owners.insert(owner.to_string());
    } else {
        index.entries.push(CacheEntry {
            locator: locator.clone(),
            owners: HashSet::from([owner.to_string()]),
        });
    }
    save(root, &index);
}

/// Remove one owner and return entries which no longer have any owner.
pub(crate) fn release(owner: &str) -> Vec<SourceLocator> {
    release_at(&root(), owner)
}

fn release_at(root: &Path, owner: &str) -> Vec<SourceLocator> {
    let _guard = lock();
    let mut index = load(root);
    let mut released = Vec::new();
    for entry in &mut index.entries {
        entry.owners.remove(owner);
        if entry.owners.is_empty() {
            released.push(entry.locator.clone());
        }
    }
    index.entries.retain(|entry| !entry.owners.is_empty());
    save(root, &index);
    released
}

/// Forget a completed cache entry. For torrents this covers every selected file.
pub(crate) fn remove(locator: &SourceLocator) {
    remove_at(&root(), locator);
}

fn remove_at(root: &Path, locator: &SourceLocator) {
    let _guard = lock();
    let mut index = load(root);
    index
        .entries
        .retain(|entry| !same_cache(&entry.locator, locator));
    save(root, &index);
}

/// Detach owners absent from the saved active queue and return orphaned entries.
#[cfg(target_os = "android")]
pub(crate) fn release_orphans(active: &HashSet<String>) -> Vec<SourceLocator> {
    release_orphans_at(&root(), active)
}

#[cfg(any(target_os = "android", test))]
fn release_orphans_at(root: &Path, active: &HashSet<String>) -> Vec<SourceLocator> {
    let _guard = lock();
    let mut index = load(root);
    let mut orphaned = Vec::new();
    for entry in &mut index.entries {
        entry.owners.retain(|owner| active.contains(owner));
        if entry.owners.is_empty() {
            orphaned.push(entry.locator.clone());
        }
    }
    index.entries.retain(|entry| !entry.owners.is_empty());
    save(root, &index);
    orphaned
}

/// Files and directories which are still owned by active queue cards.
#[cfg(target_os = "android")]
pub(crate) fn retained_paths() -> HashSet<PathBuf> {
    let root = root();
    let _guard = lock();
    load(&root)
        .entries
        .iter()
        .map(|entry| cache_path(&root, &entry.locator))
        .collect()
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

    #[test]
    fn shared_cache_survives_until_last_owner_leaves() {
        let root = temp_root("owners");
        register_at(&root, "card-a", &locator(0));
        register_at(&root, "card-b", &locator(1));
        assert!(release_at(&root, "card-a").is_empty());
        assert_eq!(load(&root).entries.len(), 1);
        assert_eq!(release_at(&root, "card-b"), vec![locator(0)]);
        assert!(load(&root).entries.is_empty());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn orphan_cleanup_keeps_only_saved_queue_urls() {
        let root = temp_root("orphans");
        let deleted = SourceLocator::Torrent {
            magnet: "magnet:?xt=urn:btih:abcdefabcdefabcdefabcdefabcdefabcdefabcd".into(),
            file_index: 1,
            torrent_url: None,
        };
        register_at(&root, "active", &locator(0));
        register_at(&root, "deleted", &deleted);
        let active = HashSet::from(["active".to_string()]);
        assert_eq!(release_orphans_at(&root, &active), vec![deleted]);
        let index = load(&root);
        assert_eq!(index.entries.len(), 1);
        assert!(index.entries[0].owners.contains("active"));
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
