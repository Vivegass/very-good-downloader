//! File-backed grammers session storage.

use std::{
    collections::HashMap,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex, MutexGuard,
    },
};

use grammers_session::{
    types::{ChannelState, DcOption, PeerId, PeerInfo, UpdateState, UpdatesState},
    BoxFuture, Session,
};
use serde::{Deserialize, Serialize};

const SESSION_FILE: &str = "telegram.session";
static TEMP_ID: AtomicU64 = AtomicU64::new(0);
// Keep the generation outside the session, so a process holding an old
// FileSession cannot restore it after a local logout in a different process.
fn generation_lock(dir: &Path) -> Result<(File, u64), SessionError> {
    let file = OpenOptions::new().create(true).truncate(false).read(true).write(true)
        .open(dir.join("telegram-session.lock")).map_err(|_| SessionError)?;
    file.lock().map_err(|_| SessionError)?;
    let value = match fs::read(dir.join("telegram-generation")) {
        Ok(v) => u64::from_le_bytes(v.try_into().map_err(|_| SessionError)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => 0,
        Err(_) => return Err(SessionError),
    };
    Ok((file, value))
}

/// Deliberately opaque: filesystem and parser errors can contain private paths or data.
pub(crate) struct SessionError;

impl std::fmt::Debug for SessionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SessionError")
    }
}

impl std::fmt::Display for SessionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Telegram session storage error")
    }
}

impl std::error::Error for SessionError {}

#[derive(Clone, Serialize, Deserialize)]
struct StoredSession {
    version: u32,
    home_dc: i32,
    dc_options: Vec<StoredDc>,
    updates: UpdatesState,
    /// Account identity is distinct from generated/pre-authentication DC keys.
    authorized_user_id: Option<i64>,
    authorized_bot: Option<bool>,
}

#[derive(Clone, Serialize, Deserialize)]
struct StoredDc {
    id: i32,
    ipv4: String,
    ipv6: String,
    auth_key: Option<Vec<u8>>,
}

struct State {
    home_dc: i32,
    dc_options: HashMap<i32, DcOption>,
    updates: UpdatesState,
    peers: HashMap<PeerId, PeerInfo>,
    authorized_user_id: Option<i64>,
    authorized_bot: Option<bool>,
}

impl State {
    fn default() -> Self {
        let defaults = grammers_session::SessionData::default();
        Self {
            home_dc: defaults.home_dc,
            dc_options: defaults.dc_options,
            updates: UpdatesState::default(),
            peers: HashMap::new(),
            authorized_user_id: None,
            authorized_bot: None,
        }
    }

    fn stored(&self) -> StoredSession {
        StoredSession {
            version: 1,
            home_dc: self.home_dc,
            dc_options: self
                .dc_options
                .values()
                .map(|dc| StoredDc {
                    id: dc.id,
                    ipv4: dc.ipv4.to_string(),
                    ipv6: dc.ipv6.to_string(),
                    auth_key: dc.auth_key.map(|key| key.to_vec()),
                })
                .collect(),
            updates: self.updates.clone(),
            authorized_user_id: self.authorized_user_id,
            authorized_bot: self.authorized_bot,
        }
    }

    fn from_stored(stored: StoredSession) -> Result<Self, SessionError> {
        if stored.version != 1 {
            return Err(SessionError);
        }
        let mut state = Self::default();
        state.home_dc = stored.home_dc;
        state.updates = stored.updates;
        state.authorized_user_id = stored.authorized_user_id;
        state.authorized_bot = stored.authorized_bot;
        for dc in stored.dc_options {
            let auth_key = match dc.auth_key {
                Some(key) => Some(key.try_into().map_err(|_| SessionError)?),
                None => None,
            };
            let option = DcOption {
                id: dc.id,
                ipv4: dc.ipv4.parse().map_err(|_| SessionError)?,
                ipv6: dc.ipv6.parse().map_err(|_| SessionError)?,
                auth_key,
            };
            state.dc_options.insert(option.id, option);
        }
        Ok(state)
    }
}

/// Grammers session persisted at `<dir>/telegram.session`.
pub(crate) struct FileSession {
    path: PathBuf,
    generation: u64,
    state: Mutex<State>,
}

impl FileSession {
    pub(crate) fn open_in(dir: &Path) -> Result<Self, SessionError> {
        fs::create_dir_all(dir).map_err(|_| SessionError)?;
        let directory = fs::canonicalize(dir).map_err(|_| SessionError)?;
        let path = directory.join(SESSION_FILE);
        let (_lock, generation) = generation_lock(&directory)?;
        let state = match File::open(&path) {
            Ok(mut file) => {
                let mut bytes = Vec::new();
                file.read_to_end(&mut bytes).map_err(|_| SessionError)?;
                let stored: StoredSession =
                    serde_json::from_slice(&bytes).map_err(|_| SessionError)?;
                State::from_stored(stored)?
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => State::default(),
            Err(_) => return Err(SessionError),
        };
        Ok(Self {
            path,
            generation,
            state: Mutex::new(state),
        })
    }

    /// Remove the session file for an explicitly supplied data directory.
    pub(crate) fn logout_in(dir: &Path) -> Result<(), SessionError> {
        fs::create_dir_all(dir).map_err(|_| SessionError)?;
        let directory = fs::canonicalize(dir).map_err(|_| SessionError)?;
        let epoch = generation_lock(&directory);
        let advanced = match &epoch {
            Ok((_, current)) => crate::settings::atomic_profile_write(
                &directory.join("telegram-generation"), &current.wrapping_add(1).to_le_bytes()
            ).is_ok(),
            Err(_) => false,
        };
        // Always attempt local removal, even if the epoch cannot be written.
        let removed = match fs::remove_file(directory.join(SESSION_FILE)) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(_) => Err(SessionError),
        };
        if !advanced { return Err(SessionError); }
        removed
    }

    pub(super) fn ensure_current(&self) -> Result<(), SessionError> {
        self.current_lock().map(drop)
    }

    fn current_lock(&self) -> Result<File, SessionError> {
        let (lock, generation) = generation_lock(self.path.parent().ok_or(SessionError)?)?;
        if generation != self.generation { return Err(SessionError); }
        Ok(lock)
    }

    fn lock(&self) -> Result<MutexGuard<'_, State>, SessionError> {
        self.state.lock().map_err(|_| SessionError)
    }

    fn save(&self, state: &State) -> Result<(), SessionError> {
        let bytes = serde_json::to_vec(&state.stored()).map_err(|_| SessionError)?;
        let _lock = self.current_lock()?;
        atomic_replace(&self.path, &bytes)
    }
}

fn atomic_replace(path: &Path, bytes: &[u8]) -> Result<(), SessionError> {
    let parent = path.parent().ok_or(SessionError)?;
    let name = path.file_name().ok_or(SessionError)?.to_string_lossy();
    let (temp, backup) = loop {
        let id = TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let temp = parent.join(format!(".{name}.{id}.tmp"));
        let backup = parent.join(format!(".{name}.{id}.bak"));
        match OpenOptions::new().write(true).create_new(true).open(&temp) {
            Ok(mut file) => {
                if file
                    .write_all(bytes)
                    .and_then(|_| file.flush())
                    .and_then(|_| file.sync_all())
                    .is_err()
                {
                    let _ = fs::remove_file(&temp);
                    return Err(SessionError);
                }
                drop(file);
                break (temp, backup);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => return Err(SessionError),
        }
    };

    match fs::rename(&temp, path) {
        Ok(()) => Ok(()),
        Err(_) if path.exists() => {
            // Windows std::fs::rename cannot replace an existing destination.
            // Move the old file aside, install the synced sibling, and restore on failure.
            if fs::rename(path, &backup).is_err() {
                let _ = fs::remove_file(&temp);
                return Err(SessionError);
            }
            match fs::rename(&temp, path) {
                Ok(()) => {
                    let _ = fs::remove_file(backup);
                    Ok(())
                }
                Err(_) => {
                    let _ = fs::rename(&backup, path);
                    let _ = fs::remove_file(&temp);
                    Err(SessionError)
                }
            }
        }
        Err(_) => {
            let _ = fs::remove_file(&temp);
            Err(SessionError)
        }
    }
}

impl Session for FileSession {
    type Error = SessionError;

    fn home_dc_id(&self) -> Result<i32, Self::Error> {
        Ok(self.lock()?.home_dc)
    }

    fn set_home_dc_id(&self, dc_id: i32) -> BoxFuture<'_, Result<(), Self::Error>> {
        Box::pin(async move {
            let mut state = self.lock()?;
            let old = state.home_dc;
            state.home_dc = dc_id;
            if let Err(error) = self.save(&state) {
                state.home_dc = old;
                return Err(error);
            }
            Ok(())
        })
    }

    fn dc_option(&self, dc_id: i32) -> Result<Option<DcOption>, Self::Error> {
        let state = self.lock()?;
        Ok(state.dc_options.get(&dc_id).cloned().or_else(|| {
            grammers_session::SessionData::default()
                .dc_options
                .remove(&dc_id)
        }))
    }

    fn set_dc_option(&self, dc_option: &DcOption) -> BoxFuture<'_, Result<(), Self::Error>> {
        let dc_option = dc_option.clone();
        Box::pin(async move {
            let mut state = self.lock()?;
            let old = state.dc_options.insert(dc_option.id, dc_option.clone());
            if let Err(error) = self.save(&state) {
                match old {
                    Some(value) => {
                        state.dc_options.insert(dc_option.id, value);
                    }
                    None => {
                        state.dc_options.remove(&dc_option.id);
                    }
                }
                return Err(error);
            }
            Ok(())
        })
    }

    fn peer(&self, peer: PeerId) -> BoxFuture<'_, Result<Option<PeerInfo>, Self::Error>> {
        Box::pin(async move {
            let state = self.lock()?;
            Ok(state.peers.get(&peer).cloned().or_else(|| {
                (peer == PeerId::self_user())
                    .then(|| {
                        state.authorized_user_id.map(|id| PeerInfo::User {
                            id,
                            auth: None,
                            bot: state.authorized_bot,
                            is_self: Some(true),
                        })
                    })
                    .flatten()
            }))
        })
    }

    fn cache_peer(&self, peer: PeerInfo) -> BoxFuture<'_, Result<(), Self::Error>> {
        Box::pin(async move {
            let mut state = self.lock()?;
            if let PeerInfo::User {
                id,
                is_self: Some(true),
                bot,
                ..
            } = &peer
            {
                let old = (state.authorized_user_id, state.authorized_bot);
                state.authorized_user_id = Some(*id);
                state.authorized_bot = *bot;
                if let Err(error) = self.save(&state) {
                    (state.authorized_user_id, state.authorized_bot) = old;
                    return Err(error);
                }
            }
            state
                .peers
                .entry(peer.id())
                .and_modify(|stored| {
                    stored.extend_info(&peer);
                })
                .or_insert(peer);
            Ok(())
        })
    }

    fn updates_state(&self) -> BoxFuture<'_, Result<UpdatesState, Self::Error>> {
        Box::pin(async move { Ok(self.lock()?.updates.clone()) })
    }

    fn set_update_state(&self, update: UpdateState) -> BoxFuture<'_, Result<(), Self::Error>> {
        Box::pin(async move {
            let mut state = self.lock()?;
            let old = state.updates.clone();
            match update {
                UpdateState::All(updates) => state.updates = updates,
                UpdateState::Primary { pts, date, seq } => {
                    state.updates.pts = pts;
                    state.updates.date = date;
                    state.updates.seq = seq;
                }
                UpdateState::Secondary { qts } => state.updates.qts = qts,
                UpdateState::Channel { id, pts } => {
                    state.updates.channels.retain(|channel| channel.id != id);
                    state.updates.channels.push(ChannelState { id, pts });
                }
            }
            if let Err(error) = self.save(&state) {
                state.updates = old;
                return Err(error);
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        future::Future,
        sync::atomic::{AtomicU64, Ordering},
        task::{Context, Poll, Wake, Waker},
    };

    struct NoopWake;
    impl Wake for NoopWake {
        fn wake(self: std::sync::Arc<Self>) {}
    }
    fn block_on<F: Future>(future: F) -> F::Output {
        let waker = Waker::from(std::sync::Arc::new(NoopWake));
        let mut context = Context::from_waker(&waker);
        let mut future = Box::pin(future);
        loop {
            if let Poll::Ready(value) = future.as_mut().poll(&mut context) {
                return value;
            }
        }
    }
    fn temp_dir() -> PathBuf {
        static ID: AtomicU64 = AtomicU64::new(0);
        std::env::temp_dir().join(format!(
            "vgd-telegram-session-{}-{}",
            std::process::id(),
            ID.fetch_add(1, Ordering::Relaxed)
        ))
    }

    #[test]
    fn telegram_session_roundtrip_in() {
        let dir = temp_dir();
        let session = FileSession::open_in(&dir).unwrap();
        block_on(session.set_home_dc_id(4)).unwrap();
        let mut dc = session.dc_option(2).unwrap().unwrap();
        dc.auth_key = Some([42; 256]);
        block_on(session.set_dc_option(&dc)).unwrap();
        block_on(session.set_update_state(UpdateState::All(UpdatesState {
            pts: 11,
            qts: 12,
            date: 13,
            seq: 14,
            channels: vec![ChannelState { id: 15, pts: 16 }],
        })))
        .unwrap();
        drop(session);
        let reopened = FileSession::open_in(&dir).unwrap();
        assert_eq!(reopened.home_dc_id().unwrap(), 4);
        assert_eq!(
            reopened.dc_option(2).unwrap().unwrap().auth_key,
            Some([42; 256])
        );
        assert_eq!(block_on(reopened.updates_state()).unwrap().pts, 11);
        FileSession::logout_in(&dir).unwrap();
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn telegram_session_atomic_replacement() {
        let dir = temp_dir();
        let session = FileSession::open_in(&dir).unwrap();
        block_on(session.set_home_dc_id(2)).unwrap();
        block_on(session.set_home_dc_id(5)).unwrap();
        drop(session);
        assert_eq!(FileSession::open_in(&dir).unwrap().home_dc_id().unwrap(), 5);
        let files = fs::read_dir(&dir).unwrap().filter(|e| e.as_ref().unwrap().file_name() != "telegram-session.lock").count();
        assert_eq!(files, 1, "temporary siblings should be cleaned up");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn telegram_session_corrupt_and_logout() {
        let dir = temp_dir();
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(SESSION_FILE), b"not a session").unwrap();
        assert!(FileSession::open_in(&dir).is_err());
        FileSession::logout_in(&dir).unwrap();
        assert!(FileSession::open_in(&dir).unwrap().home_dc_id().is_ok());
        let _ = fs::remove_dir_all(dir);
    }
}
