//! Profile-local admission journal. No session data or RPC payloads.
use super::transport::TelegramTransportError as Error;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions, TryLockError},
    io,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Hold {
    #[default]
    Clear,
    KnownUntil(u64),
    Unknown,
    NeedsReview,
}

impl Hold {
    pub fn merge(self, other: Self) -> Self {
        use Hold::*;
        match (self, other) {
            (Unknown, _) | (_, Unknown) => Unknown,
            (NeedsReview, _) | (_, NeedsReview) => NeedsReview,
            (KnownUntil(a), KnownUntil(b)) => KnownUntil(a.max(b)),
            (Clear, v) | (v, Clear) => v,
        }
    }

    pub fn after(seconds: Option<u32>) -> Self {
        match (seconds, epoch()) {
            (None | Some(0), _) => Self::Unknown,
            (Some(s), Ok(now)) => {
                Self::KnownUntil(now.as_secs() + u64::from(s) + u64::from(now.subsec_nanos() != 0))
            }
            _ => Self::NeedsReview,
        }
    }

    pub fn remaining(self) -> Option<u32> {
        match self {
            Self::Clear => Some(0),
            Self::KnownUntil(end) => Some(
                end.saturating_sub(epoch().ok()?.as_secs())
                    .min(u32::MAX as u64) as u32,
            ),
            Self::Unknown | Self::NeedsReview => None,
        }
    }

    fn check(self) -> Result<(), Error> {
        match self.remaining() {
            Some(0) => Ok(()),
            None if self != Self::Unknown => Err(Error::ReviewRequired),
            seconds => Err(Error::FloodWait {
                seconds: seconds.unwrap_or(0),
            }),
        }
    }
}

fn epoch() -> io::Result<Duration> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)
}

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct State {
    hold: Hold,
    next: u64,
    pending: Vec<u64>,
}

fn lease_path(dir: &Path, id: u64) -> PathBuf {
    dir.join(format!("telegram-rpc-{id}.lock"))
}

fn file(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path)
}

struct Journal<'a> {
    dir: &'a Path,
    state: State,
    _lock: File,
}

impl<'a> Journal<'a> {
    fn open(dir: &'a Path) -> io::Result<Self> {
        let lock = file(&dir.join("telegram-gate.lock"))?;
        // Never hold the journal lock while polling a future or waiting on a peer.
        let start = std::time::Instant::now();
        loop {
            match lock.try_lock() {
                Ok(()) => break,
                Err(TryLockError::WouldBlock) if start.elapsed() < Duration::from_secs(2) => {
                    std::thread::sleep(Duration::from_millis(5))
                }
                Err(e) => return Err(e.into()),
            }
        }
        let state = match fs::read(dir.join("telegram-gate.json")) {
            Ok(raw) => serde_json::from_slice::<State>(&raw)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => State::default(),
            Err(e) => return Err(e),
        };
        let mut j = Self {
            dir,
            state,
            _lock: lock,
        };
        let old = j.state.hold;
        // Import R1 deadlines without removing them (also protects mixed deployments).
        match fs::read_dir(dir.join("telegram-waits")) {
            Ok(entries) => {
                for entry in entries {
                    let name = entry?.file_name();
                    let end = name
                        .to_str()
                        .and_then(|v| v.parse().ok())
                        .ok_or(io::ErrorKind::InvalidData)?;
                    j.state.hold = j.state.hold.merge(Hold::KnownUntil(end));
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        let count = j.state.pending.len();
        j.state.pending.retain(|id| {
            let Ok(lease) = OpenOptions::new()
                .read(true)
                .write(true)
                .open(lease_path(dir, *id))
            else {
                return false;
            };
            matches!(lease.try_lock(), Err(TryLockError::WouldBlock))
        });
        if count != j.state.pending.len() {
            j.state.hold = j.state.hold.merge(Hold::NeedsReview);
        }
        if old != j.state.hold || count != j.state.pending.len() {
            j.save()?;
        }
        Ok(j)
    }

    fn save(&self) -> io::Result<()> {
        #[cfg(test)]
        if FAIL_WRITE.with(|flag| flag.replace(false)) {
            return Err(io::ErrorKind::StorageFull.into());
        }
        crate::settings::atomic_profile_write(
            &self.dir.join("telegram-gate.json"),
            &serde_json::to_vec(&self.state)?,
        )
    }
}

pub fn profile_hold(dir: &Path) -> Hold {
    Journal::open(dir)
        .map(|j| j.state.hold)
        .unwrap_or(Hold::NeedsReview)
}

pub(super) fn check(dir: &Path) -> Result<(), Error> {
    profile_hold(dir).check()
}

fn blocked(_: io::Error) -> Error {
    Error::ReviewRequired
}

/// An unmatched, unlocked lease means the process died or failed to persist
/// the outcome. Drop only releases ownership; it must never erase evidence.
pub(super) struct Permit {
    dir: PathBuf,
    id: u64,
    lease: File,
}

impl Permit {
    pub(super) fn begin(dir: &Path) -> Result<Self, Error> {
        let mut journal = Journal::open(dir).map_err(blocked)?;
        journal.state.hold.check()?;
        let id = journal
            .state
            .next
            .checked_add(1)
            .ok_or(Error::ReviewRequired)?;
        let lease = file(&lease_path(dir, id)).map_err(blocked)?;
        lease
            .try_lock()
            .map_err(|_| Error::ReviewRequired)?;
        journal.state.next = id;
        journal.state.pending.push(id);
        journal.save().map_err(blocked)?;
        Ok(Self {
            dir: dir.to_owned(),
            id,
            lease,
        })
    }

    pub(super) fn finish(self, seconds: Option<u32>) -> Result<(), Error> {
        let result = self.finish_hold(seconds, false);
        // Keep a confirmed indefinite wait even if reopening the journal failed.
        if seconds == Some(0) { Err(Error::FloodWait { seconds: 0 }) } else { result }
    }

    pub(super) fn finish_ambiguous(self) -> Result<(), Error> {
        self.finish_hold(None, true)
    }

    fn finish_hold(self, seconds: Option<u32>, ambiguous: bool) -> Result<(), Error> {
        let mut journal = Journal::open(&self.dir).map_err(blocked)?;
        if !journal.state.pending.contains(&self.id) {
            return Err(Error::ReviewRequired);
        }
        if ambiguous {
            journal.state.hold = journal.state.hold.merge(Hold::NeedsReview);
        } else if let Some(s) = seconds {
            journal.state.hold = journal.state.hold.merge(Hold::after(Some(s)));
        }
        journal.state.pending.retain(|&id| id != self.id);
        journal.save().map_err(|e| if journal.state.hold == Hold::Unknown {
            Error::FloodWait { seconds: 0 }
        } else { blocked(e) })?;
        drop(self.lease);
        let _ = fs::remove_file(lease_path(&self.dir, self.id));
        if ambiguous || seconds.is_some() {
            journal.state.hold.check()?;
        }
        Ok(())
    }
}

#[cfg(test)]
thread_local! { pub(super) static FAIL_WRITE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "vgd-gate-{}-{}",
                std::process::id(),
                epoch().unwrap().as_nanos()
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }

        fn child(&self, mode: &str) -> i32 {
            Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "telegram_dl::gate::tests::telegram_gate_worker",
                    "--nocapture",
                ])
                .current_dir(&self.0)
                .env("VGD_GATE_TEST_CHILD", mode)
                .status()
                .unwrap()
                .code()
                .unwrap()
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn telegram_gate_worker() {
        let Ok(mode) = std::env::var("VGD_GATE_TEST_CHILD") else {
            return;
        };
        let dir = std::env::current_dir().unwrap();
        assert!(dir
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("vgd-gate-"));
        match mode.as_str() {
            "crash" => {
                let _live = Permit::begin(&dir).unwrap();
                std::process::exit(86);
            }
            "known" => assert!(Permit::begin(&dir).unwrap().finish(Some(200)).is_err()),
            "unknown" => assert!(Permit::begin(&dir).unwrap().finish(Some(0)).is_err()),
            "review" => assert_eq!(profile_hold(&dir), Hold::NeedsReview),
            "blocked" => assert_eq!(profile_hold(&dir), Hold::Unknown),
            "logout" => super::super::TelegramFacade::new_in(&dir)
                .unwrap()
                .logout()
                .unwrap(),
            _ => panic!("unexpected mode"),
        }
        if mode != "logout" {
            assert!(Permit::begin(&dir).is_err());
        }
        println!("synthetic {mode} child {}", std::process::id());
    }

    #[test]
    fn telegram_gate_crash_and_io_failure_require_review() {
        let dir = Fixture::new();
        assert_eq!(dir.child("crash"), 86);
        assert_eq!(dir.child("review"), 0);
        assert!(Permit::begin(&dir.0).is_err());

        let dir = Fixture::new();
        let p = Permit::begin(&dir.0).unwrap();
        FAIL_WRITE.with(|flag| flag.set(true));
        assert_eq!(p.finish(Some(120)), Err(Error::ReviewRequired));
        assert_eq!(dir.child("review"), 0);
        assert_eq!(profile_hold(&dir.0), Hold::NeedsReview);
        let other = Fixture::new();
        Permit::begin(&other.0).unwrap().finish(None).unwrap();
        fs::write(other.0.join("telegram-gate.json"), b"{").unwrap();
        assert!(Permit::begin(&other.0).is_err());
        let lost = Fixture::new();
        let pending = Permit::begin(&lost.0).unwrap();
        fs::write(lost.0.join("telegram-gate.json"), b"{").unwrap();
        assert_eq!(pending.finish(Some(0)), Err(Error::FloodWait { seconds: 0 }));
        assert_eq!(check(&lost.0), Err(Error::ReviewRequired));
    }

    #[test]
    fn telegram_gate_overlapping_processes_merge_and_local_logout() {
        for (child, parent) in [("known", 0), ("unknown", 120), ("known", 1)] {
            let dir = Fixture::new();
            let pending = Permit::begin(&dir.0).unwrap();
            assert_eq!(dir.child(child), 0);
            assert!(pending.finish(Some(parent)).is_err());
            let hold = profile_hold(&dir.0);
            if parent == 1 {
                assert!(hold.remaining().unwrap() >= 190);
            } else {
                assert_eq!(hold, Hold::Unknown);
                assert_eq!(dir.child("blocked"), 0);
            }
            let old = super::super::session::FileSession::open_in(&dir.0).unwrap();
            fs::write(
                dir.0.join("telegram.session"),
                b"synthetic unreadable session",
            )
            .unwrap();
            assert_eq!(dir.child("logout"), 0);
            assert!(!dir.0.join("telegram.session").exists());
            assert!(old.ensure_current().is_err());
            assert_eq!(profile_hold(&dir.0), hold);
            assert!(Permit::begin(&dir.0).is_err());
        }
    }

    #[test]
    fn telegram_gate_ambiguous_completion_survives_restart_and_merges() {
        let dir = Fixture::new();
        let pending = Permit::begin(&dir.0).unwrap();
        assert_eq!(dir.child("known"), 0);
        assert_eq!(pending.finish_ambiguous(), Err(Error::ReviewRequired));
        assert_eq!(dir.child("review"), 0);
        assert!(Permit::begin(&dir.0).is_err());
        assert_eq!(dir.child("logout"), 0);
        assert_eq!(dir.child("review"), 0);

        let dir = Fixture::new();
        let pending = Permit::begin(&dir.0).unwrap();
        assert_eq!(dir.child("unknown"), 0);
        assert_eq!(pending.finish_ambiguous(), Err(Error::FloodWait { seconds: 0 }));
        assert_eq!(dir.child("blocked"), 0);
    }

    #[test]
    fn telegram_gate_expiry_and_legacy_import() {
        let dir = Fixture::new();
        let legacy = dir.0.join("telegram-waits");
        fs::create_dir(&legacy).unwrap();
        fs::write(legacy.join("1"), []).unwrap();
        Permit::begin(&dir.0).unwrap().finish(None).unwrap();
        let future = epoch().unwrap().as_secs() + 120;
        fs::write(legacy.join(future.to_string()), []).unwrap();
        assert_eq!(profile_hold(&dir.0), Hold::KnownUntil(future));
        assert!(Permit::begin(&dir.0).is_err());
    }
}
