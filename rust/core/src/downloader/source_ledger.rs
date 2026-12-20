//! Persistent, best-effort observations about a recording's download sources.

use super::{vk_audio_id_from_key, TournamentAudioVerdict, Track};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum HardMiss {
    CatalogAbsent,
    FakeSpectrum,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Skip {
    CatalogAbsent,
    FakeSpectrum,
    Ceiling,
}

#[derive(Default, Serialize, Deserialize)]
struct Entry {
    hard_miss: Option<HardMiss>,
    best_rank: Option<u8>,
}

type Sources = BTreeMap<String, Entry>;

pub(super) struct TrackLedger {
    path: Option<PathBuf>,
    prior: Sources,
}

impl TrackLedger {
    pub(super) fn open_in(dir: &Path, track: &Track) -> Self {
        let path = recording_key(track).map(|key| {
            let digest: String = Sha256::digest(key.as_bytes())
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            dir.join(format!("{digest}.json"))
        });
        let mut ledger = Self {
            path,
            prior: Sources::new(),
        };
        ledger.reload();
        ledger
    }

    pub(super) fn skip(&self, source: &str, lossless: bool, best: Option<u8>) -> Option<Skip> {
        // Observations made during this attempt apply to subsequent attempts.
        // They must not block other queries or candidates in the current one.
        let entry = self.prior.get(source)?;
        match entry.hard_miss {
            Some(HardMiss::CatalogAbsent) => return Some(Skip::CatalogAbsent),
            Some(HardMiss::FakeSpectrum) if lossless => return Some(Skip::FakeSpectrum),
            _ => {}
        }
        best.zip(entry.best_rank)
            .filter(|(best, ceiling)| best >= ceiling)
            .map(|_| Skip::Ceiling)
    }

    pub(super) fn record_spectrum(&self, source: &str, verdict: &TournamentAudioVerdict) {
        if !source.is_empty() && matches!(verdict, TournamentAudioVerdict::Fake) {
            self.record_miss(source, HardMiss::FakeSpectrum);
        }
    }

    pub(super) fn record_quality(&self, source: &str, rank: u8) {
        self.update(|entries| {
            let entry = entries.entry(source.into()).or_default();
            if entry.best_rank.is_some_and(|best| best >= rank) {
                return false;
            }
            entry.best_rank = Some(rank);
            true
        });
    }

    fn record_miss(&self, source: &str, miss: HardMiss) {
        self.update(|entries| {
            let entry = entries.entry(source.into()).or_default();
            if matches!(entry.hard_miss, Some(HardMiss::CatalogAbsent))
                || entry.hard_miss == Some(miss)
            {
                return false;
            }
            entry.hard_miss = Some(miss);
            true
        });
    }

    pub(super) fn reset_if_forced(&mut self, force: bool) {
        if force {
            self.prior.clear();
            self.update(|entries| {
                entries.clear();
                true
            });
        }
    }

    pub(super) fn reload(&mut self) {
        self.prior = self
            .path
            .as_deref()
            .and_then(|path| read(path).ok())
            .unwrap_or_default();
    }

    fn update(&self, change: impl FnOnce(&mut Sources) -> bool) {
        if let Some(path) = &self.path {
            let _ = update(path, change);
        }
    }
}

pub(super) fn effective_force(requested: bool, sub_run: bool) -> bool {
    requested && !sub_run
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CatalogReply {
    Empty,
    HasResults,
    Inconclusive,
}

/// A miss requires at least one definitive answer and no other outcome across
/// all applicable queries. A partial, skipped or failed query vetoes the miss.
#[derive(Default)]
pub(super) struct CatalogChecks {
    saw_empty: bool,
    saw_other: bool,
}

impl CatalogChecks {
    pub(super) fn observe(&mut self, reply: CatalogReply) {
        self.saw_empty |= reply == CatalogReply::Empty;
        self.saw_other |= reply != CatalogReply::Empty;
    }

    pub(super) fn finish(self, ledger: &TrackLedger, source: &str) {
        if self.saw_empty && !self.saw_other {
            ledger.record_miss(source, HardMiss::CatalogAbsent);
        }
    }
}

pub(super) fn recording_key(track: &Track) -> Option<String> {
    // Archive keys can also be generated from artist/title. Only accept shapes
    // used for recording IDs; prefer a catalog ID over cross-catalog guesses.
    if let Some((kind, id)) = track.key.split_once(':') {
        let digits = !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit());
        match kind {
            "spotify" if id.len() == 22 && id.bytes().all(|b| b.is_ascii_alphanumeric()) => {
                return Some(track.key.clone());
            }
            "apple" | "yandex" | "deezer" | "tidal" | "qobuz" | "netease" | "zvuk"
            | "soundcloud"
                if digits =>
            {
                return Some(track.key.clone());
            }
            "youtube" | "youtubemusic" | "ytmusic"
                if id.len() == 11
                    && id
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-')) =>
            {
                return Some(format!("youtube:{id}"));
            }
            "vk" => {
                if let Some(id) = vk_audio_id_from_key(&track.key) {
                    let mut parts = id.split('_');
                    let (owner, audio) = (parts.next()?, parts.next()?);
                    return Some(format!("vk:{owner}_{audio}"));
                }
            }
            "ia" | "khinsider"
                if id
                    .split_once(':')
                    .is_some_and(|(a, b)| !a.is_empty() && !b.is_empty()) =>
            {
                return Some(track.key.clone());
            }
            "bandcamp"
                if id.starts_with("https://")
                    && crate::net::host_matches(&crate::net::url_host(id), "bandcamp.com")
                    && id.contains("/track/") =>
            {
                return id
                    .split(['?', '#'])
                    .next()
                    .map(|page| format!("bandcamp:{page}"));
            }
            _ => {}
        }
    }
    let isrc = track
        .isrc
        .as_deref()?
        .trim()
        .to_ascii_uppercase()
        .replace('-', "");
    let bytes = isrc.as_bytes();
    (bytes.len() == 12
        && bytes[..2].iter().all(u8::is_ascii_uppercase)
        && bytes[2..5].iter().all(u8::is_ascii_alphanumeric)
        && bytes[5..].iter().all(u8::is_ascii_digit))
    .then(|| format!("isrc:{isrc}"))
}

fn read(path: &Path) -> io::Result<Sources> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Sources::new()),
        Err(e) => return Err(e),
    };
    // One small entry per source; bound reads even if the cache is damaged.
    let mut bytes = Vec::new();
    file.take(64 * 1024).read_to_end(&mut bytes)?;
    Ok(serde_json::from_slice(&bytes).unwrap_or_default())
}

fn lock(path: &Path) -> io::Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path.with_extension("lock"))?;
    let deadline = Instant::now() + Duration::from_millis(250);
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(TryLockError::WouldBlock) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(e) => return Err(e.into()),
        }
    }
}

fn update(path: &Path, change: impl FnOnce(&mut Sources) -> bool) -> io::Result<()> {
    fs::create_dir_all(path.parent().expect("ledger path has a directory"))?;
    // The lock file is never replaced. Independently opened ledgers and
    // processes serialize their read/modify/write on the same recording.
    let _lock = lock(path)?;
    let mut entries = read(path)?;
    if !change(&mut entries) {
        return Ok(());
    }
    let temp = path.with_extension("tmp");
    let result = (|| {
        let mut file = File::create(&temp)?;
        serde_json::to_writer(&mut file, &entries)?;
        file.flush()?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::super::{classify_tournament_audio, parse_yandex_catalog, CatalogSearch};
    use super::*;
    use crate::downloader::DlError;
    use std::cell::Cell;

    struct TestDir(PathBuf);

    impl TestDir {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "vgd-source-ledger-{}-{}",
                std::process::id(),
                crate::downloader::rand_u64()
            ));
            std::fs::create_dir(&path).unwrap();
            Self(path)
        }

        fn open(&self, id: &str) -> TrackLedger {
            TrackLedger::open_in(
                &self.0,
                &Track {
                    key: format!("yandex:{id}"),
                    ..Default::default()
                },
            )
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn query(
        ledger: &TrackLedger,
        source: &str,
        calls: &Cell<usize>,
        replies: impl IntoIterator<Item = CatalogReply>,
    ) {
        if ledger.skip(source, false, None).is_some() {
            return;
        }
        let mut checks = CatalogChecks::default();
        for reply in replies {
            calls.set(calls.get() + 1);
            checks.observe(reply);
            if reply == CatalogReply::HasResults {
                break;
            }
        }
        checks.finish(ledger, source);
    }

    #[test]
    fn source_ledger_catalog_absence_skips_only_that_pair() {
        let dir = TestDir::new();
        let calls = Cell::new(0);
        let empty =
            parse_yandex_catalog(&serde_json::json!({"result":{"tracks":{"results":[]}}})).reply;
        let hit = parse_yandex_catalog(
            &serde_json::json!({"result":{"tracks":{"results":[{"id":123}]}}}),
        )
        .reply;
        let malformed = parse_yandex_catalog(&serde_json::json!({"result":{}})).reply;
        assert_eq!(malformed, CatalogReply::Inconclusive);
        query(&dir.open("1"), "yandex", &calls, [empty; 2]);
        assert_eq!(calls.replace(0), 2);
        query(&dir.open("1"), "yandex", &calls, [hit]);
        assert_eq!(calls.get(), 0);
        query(&dir.open("2"), "yandex", &calls, [hit]);
        query(
            &dir.open("1"),
            "youtube",
            &calls,
            [CatalogReply::HasResults],
        );
        assert_eq!(calls.replace(0), 2);
        query(&dir.open("3"), "yandex", &calls, [empty, hit]);
        assert_eq!(calls.replace(0), 2);
        query(&dir.open("3"), "yandex", &calls, [hit]);
        assert_eq!(calls.get(), 1);
        let anonymous = TrackLedger::open_in(
            &dir.0,
            &Track {
                key: "spotify:artist - title".into(),
                ..Default::default()
            },
        );
        assert!(anonymous.path.is_none());
    }

    #[test]
    fn source_ledger_fake_spectrum_blocks_lossless_only() {
        let dir = TestDir::new();
        let ledger = dir.open("1");
        let calls = Cell::new(0);
        let pick =
            |ledger: &TrackLedger, source, lossless, candidates: Vec<Result<bool, String>>| {
                if ledger.skip(source, lossless, None).is_some() {
                    return None;
                }
                candidates.into_iter().position(|result| {
                    calls.set(calls.get() + 1);
                    let verdict = classify_tournament_audio(result);
                    ledger.record_spectrum(source, &verdict);
                    verdict.accepted(true)
                })
            };
        assert_eq!(
            pick(&ledger, "yandex", true, vec![Ok(false), Ok(true)]),
            Some(1)
        );
        assert_eq!(calls.replace(0), 2);
        assert_eq!(pick(&dir.open("1"), "yandex", true, vec![Ok(true)]), None);
        assert_eq!(calls.get(), 0);
        assert_eq!(
            pick(&dir.open("1"), "yandex", false, vec![Ok(true)]),
            Some(0)
        );
        assert_eq!(calls.replace(0), 1);
        assert_eq!(
            pick(&ledger, "deezer", true, vec![Err("unreadable".into())]),
            None
        );
        assert_eq!(
            pick(&dir.open("1"), "deezer", true, vec![Ok(true)]),
            Some(0)
        );
        assert_eq!(calls.get(), 2);
    }

    #[test]
    fn source_ledger_quality_ceiling_prunes_only_non_improving_sources() {
        let dir = TestDir::new();
        let calls = Cell::new(0);
        let attempt = |best, rank| {
            let ledger = dir.open("1");
            if ledger.skip("zvuk", true, best).is_none() {
                calls.set(calls.get() + 1);
                ledger.record_quality("zvuk", rank);
            }
        };
        attempt(None, 2);
        attempt(Some(2), 4);
        assert_eq!(calls.get(), 1);
        attempt(None, 1);
        assert_eq!(calls.get(), 2);
        attempt(Some(2), 4);
        assert_eq!(calls.get(), 2);
        attempt(Some(1), 3);
        attempt(Some(2), 4);
        attempt(Some(4), 4);
        assert_eq!(calls.get(), 4);
    }

    #[test]
    fn source_ledger_503_and_timeout_are_retried() {
        let dir = TestDir::new();
        for (id, error) in [("1", "HTTP Error 503"), ("2", "Read timed out")] {
            let calls = Cell::new(0);
            let failed = Err(DlError::Failed(error.into()));
            let reply = CatalogSearch::reply(&failed);
            query(
                &dir.open(id),
                "ytmusic",
                &calls,
                [CatalogReply::Empty, reply],
            );
            assert_eq!(calls.replace(0), 2);
            query(&dir.open(id), "ytmusic", &calls, [CatalogReply::HasResults]);
            assert_eq!(calls.get(), 1, "{error}");
        }
    }

    #[test]
    fn source_ledger_force_resets_only_requested_track() {
        let dir = TestDir::new();
        let ledger = dir.open("1");
        let calls = Cell::new(0);
        query(&ledger, "ytmusic", &calls, [CatalogReply::Empty]);
        ledger.record_spectrum("yandex", &TournamentAudioVerdict::Fake);
        ledger.record_quality("zvuk", 2);
        query(&dir.open("2"), "ytmusic", &calls, [CatalogReply::Empty]);
        calls.set(0);
        dir.open("1").reset_if_forced(effective_force(true, true));
        query(
            &dir.open("1"),
            "ytmusic",
            &calls,
            [CatalogReply::HasResults],
        );
        assert_eq!(calls.get(), 0);
        assert_eq!(
            dir.open("1").skip("yandex", true, None),
            Some(Skip::FakeSpectrum)
        );
        assert!(dir.open("1").skip("zvuk", true, Some(2)).is_some());
        dir.open("1").reset_if_forced(effective_force(true, false));
        assert_eq!(dir.open("1").skip("yandex", true, None), None);
        assert_eq!(dir.open("1").skip("zvuk", true, Some(2)), None);
        query(
            &dir.open("1"),
            "ytmusic",
            &calls,
            [CatalogReply::HasResults],
        );
        query(
            &dir.open("2"),
            "ytmusic",
            &calls,
            [CatalogReply::HasResults],
        );
        assert_eq!(calls.get(), 1);
        dir.open("1").record_quality("ytmusic", 3);
        assert_eq!(
            dir.open("1").skip("ytmusic", true, Some(3)),
            Some(Skip::Ceiling)
        );
    }

    #[test]
    fn source_ledger_concurrent_updates_survive_reopen() {
        let dir = TestDir::new();
        let calls = Cell::new(0);
        let barrier = std::sync::Barrier::new(2);
        std::thread::scope(|scope| {
            for source in ["ytmusic", "soundcloud"] {
                let dir = &dir;
                let barrier = &barrier;
                scope.spawn(move || {
                    let ledger = dir.open("1");
                    barrier.wait();
                    query(&ledger, source, &Cell::new(0), [CatalogReply::Empty]);
                });
            }
        });
        for source in ["ytmusic", "soundcloud"] {
            query(&dir.open("1"), source, &calls, [CatalogReply::HasResults]);
        }
        assert_eq!(calls.get(), 0);
        let ledger = dir.open("1");
        std::fs::write(ledger.path.as_ref().unwrap(), b"{damaged").unwrap();
        query(&dir.open("1"), "ytmusic", &calls, [CatalogReply::Empty]);
        assert_eq!(calls.get(), 1);
        assert_eq!(
            dir.open("1").skip("ytmusic", false, None),
            Some(Skip::CatalogAbsent)
        );
    }
}
