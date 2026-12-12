//! Peer discovery for the public channel preset and the private archive.
//!
//! Public channels are resolved without joining and are cached indefinitely per
//! account (C04). Concurrent misses for the same account/username share one
//! in-flight resolve, and genuinely uncached resolves are paced ~250 ms apart.
//! A cached peer is invalidated only for `CHANNEL_INVALID` /
//! `USERNAME_NOT_OCCUPIED`, and only through the C04 API.
//!
//! The private archive is discovered from the cached numeric id/hash or, as a
//! fallback, from joined dialogs by title. Joining is an explicit action using
//! the archive invite hash; discovery never joins on its own.
//!
//! All RPC work goes through the typed C03 transport (and its detached
//! deadline), while settings/session locations come from C07.

use std::{
    collections::{HashMap, HashSet},
    future::Future,
    pin::Pin,
    sync::Arc,
    time::Duration,
};

use grammers_tl_types::{
    enums::{Chat, InputPeer, Peer, Updates, User},
    functions,
    types::{
        self, InputPeerChannel, InputPeerChat, InputPeerUser, PeerChannel, PeerChat, PeerUser,
    },
};
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

use super::{
    cache::{self, CachedPeer, PeerRpcError, PeerVisibility},
    transport::{OperationDeadline, TelegramTransport, TelegramTransportError},
};
use crate::db::Db;

/// Exact preset usernames, in display order. Lookups normalize them to the
/// case-insensitive form Telegram uses for cache keys.
pub(crate) const PUBLIC_PRESET_CHANNELS: [&str; 8] = [
    "flacradio",
    "musicbox161",
    "tgMonstercat",
    "losslessaudio99",
    "losslessaudiohub",
    "japanese_music_song",
    "losslesselectronicmusic303",
    "losslessaudio",
];

/// Title used to discover the private archive among joined dialogs.
pub(crate) const ARCHIVE_TITLE_FALLBACK: &str = "FLAC Music (Lossless)";
/// Invite hash used only by an explicit archive join.
pub(crate) const ARCHIVE_INVITE_HASH: &str = "znafqvGCHmMyM2Vi";
/// Account-scoped cache key for the archive peer (numeric id + access hash).
pub(crate) const ARCHIVE_PEER_KEY: &str = "archive";
/// Minimum spacing between uncached public resolve requests.
pub(crate) const RESOLVE_PACING: Duration = Duration::from_millis(250);

const DIALOG_PAGE_SIZE: i32 = 100;
const MAX_DIALOG_PAGES: usize = 10;

pub(crate) type PeerFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T, PeerError>> + Send + 'a>>;

/// Opaque peer discovery failure. Upstream text is never surfaced because
/// transport/session errors may contain proxy or account secrets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PeerError {
    Cancelled,
    Timeout,
    Unavailable,
    Session,
    Cache,
    Rpc { name: String },
    NotResolved,
}

impl PeerError {
    fn rpc_name(&self) -> Option<&str> {
        match self {
            Self::Rpc { name } => Some(name),
            _ => None,
        }
    }
}

impl std::fmt::Display for PeerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cancelled => f.write_str("Telegram peer discovery cancelled"),
            Self::Timeout => f.write_str("Telegram peer discovery timed out"),
            Self::Unavailable => f.write_str("Telegram peer discovery unavailable"),
            Self::Session => f.write_str("Telegram session storage error"),
            Self::Cache => f.write_str("Telegram peer cache error"),
            Self::Rpc { name } => write!(f, "Telegram RPC error: {name}"),
            Self::NotResolved => f.write_str("Telegram peer could not be resolved"),
        }
    }
}

impl std::error::Error for PeerError {}

impl From<TelegramTransportError> for PeerError {
    fn from(error: TelegramTransportError) -> Self {
        match error {
            TelegramTransportError::Cancelled => Self::Cancelled,
            TelegramTransportError::Timeout => Self::Timeout,
            TelegramTransportError::Session => Self::Session,
            TelegramTransportError::Rpc { name, .. } => Self::Rpc { name },
            _ => Self::Unavailable,
        }
    }
}

/// Injectable pacing so tests verify the ~250 ms spacing without sleeping.
pub(crate) trait PeerPacing: Send + Sync {
    fn now(&self) -> tokio::time::Instant;
    fn sleep<'a>(&'a self, cancel: &'a CancellationToken, delay: Duration) -> PeerFuture<'a, ()>;
}

/// Production pacing: real monotonic clock, cancellable tokio sleep.
pub(crate) struct TokioPacing;

impl PeerPacing for TokioPacing {
    fn now(&self) -> tokio::time::Instant {
        tokio::time::Instant::now()
    }

    fn sleep<'a>(&'a self, cancel: &'a CancellationToken, delay: Duration) -> PeerFuture<'a, ()> {
        Box::pin(async move {
            tokio::select! {
                biased;
                _ = cancel.cancelled() => Err(PeerError::Cancelled),
                _ = tokio::time::sleep(delay) => Ok(()),
            }
        })
    }
}

/// A dialog entry reduced to the data needed for archive discovery.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DialogChat {
    pub(crate) peer: CachedPeer,
    pub(crate) title: String,
    pub(crate) joined: bool,
}

/// Result of `messages.checkChatInvite`, reduced to the actionable cases.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum InviteState {
    AlreadyJoined(CachedPeer),
    Joinable {
        request_needed: bool,
        preview: Option<CachedPeer>,
    },
}

/// Result of an explicit join request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum JoinOutcome {
    /// `None` means the updates did not identify exactly one peer.
    Joined(Option<CachedPeer>),
    AlreadyJoined,
    ApprovalPending,
}

/// The typed RPC surface used by discovery. A fake implements this in tests;
/// [`GrammersPeerBackend`] implements it over the C03 transport.
pub(crate) trait PeerBackend: Send + Sync {
    fn resolve_username<'a>(&'a self, username: &'a str) -> PeerFuture<'a, CachedPeer>;
    fn joined_dialogs<'a>(&'a self) -> PeerFuture<'a, Vec<DialogChat>>;
    fn check_invite<'a>(&'a self, hash: &'a str) -> PeerFuture<'a, InviteState>;
    fn import_invite<'a>(&'a self, hash: &'a str) -> PeerFuture<'a, JoinOutcome>;
}

/// One internal peer target.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PeerSpec {
    PublicChannel(String),
    SavedMessages,
}

/// Public targets plus custom entries that could not be normalized.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PeerPlan {
    pub(crate) specs: Vec<PeerSpec>,
    pub(crate) malformed_custom: Vec<String>,
}

impl PeerPlan {
    /// Presets first, then Saved Messages, then normalized/deduped custom
    /// channels. Invalid custom entries are reported and skipped.
    pub(crate) fn from_channels(custom: &[String]) -> Self {
        let mut specs = Vec::new();
        let mut seen = HashSet::new();
        for preset in PUBLIC_PRESET_CHANNELS {
            let key = normalize_username(preset).expect("preset usernames are valid");
            if seen.insert(key.clone()) {
                specs.push(PeerSpec::PublicChannel(key));
            }
        }
        specs.push(PeerSpec::SavedMessages);

        let mut malformed_custom = Vec::new();
        for raw in custom {
            match normalize_username(raw) {
                Some(key) if seen.insert(key.clone()) => {
                    specs.push(PeerSpec::PublicChannel(key));
                }
                Some(_) => {}
                None => malformed_custom.push(raw.clone()),
            }
        }
        Self {
            specs,
            malformed_custom,
        }
    }

    pub(crate) fn from_settings(settings: &crate::settings::Settings) -> Self {
        Self::from_channels(&settings.telegram_custom_channels)
    }

    pub(crate) fn public_usernames(&self) -> impl Iterator<Item = &str> {
        self.specs.iter().filter_map(|spec| match spec {
            PeerSpec::PublicChannel(username) => Some(username.as_str()),
            PeerSpec::SavedMessages => None,
        })
    }
}

/// A resolved target. Saved Messages is always `InputPeerSelf` and needs no
/// network round-trip or cache entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PeerHandle {
    SavedMessages,
    Peer(CachedPeer),
}

impl PeerHandle {
    pub(crate) fn input_peer(&self) -> InputPeer {
        match self {
            Self::SavedMessages => InputPeer::PeerSelf,
            Self::Peer(peer) => peer.input_peer(),
        }
    }

    pub(crate) fn cached(&self) -> Option<&CachedPeer> {
        match self {
            Self::SavedMessages => None,
            Self::Peer(peer) => Some(peer),
        }
    }
}

/// Normalize a username or `t.me` / `@name` / `tg://resolve` reference to the
/// lowercase form used as the account-scoped cache key.
pub(crate) fn normalize_username(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut candidate = trimmed;
    if let Some(rest) = candidate.strip_prefix("tg://resolve") {
        candidate = rest
            .split(['?', '&'])
            .find_map(|part| part.strip_prefix("domain="))?;
    } else {
        for prefix in ["https://", "http://"] {
            if let Some(rest) = candidate.strip_prefix(prefix) {
                candidate = rest;
            }
        }
        for host in ["www.t.me/", "t.me/", "www.telegram.me/", "telegram.me/"] {
            if let Some(rest) = candidate.strip_prefix(host) {
                candidate = rest;
                break;
            }
        }
    }
    let candidate = candidate.trim_start_matches('@');
    let candidate = candidate.split(['/', '?', '#']).next().unwrap_or("").trim();
    if candidate.is_empty() {
        return None;
    }
    let lower = candidate.to_ascii_lowercase();
    let valid = (5..=32).contains(&lower.len())
        && lower
            .chars()
            .next()
            .is_some_and(|ch| ch.is_ascii_alphabetic())
        && lower
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_');
    valid.then_some(lower)
}

fn load_public(
    db: &Db,
    account_id: i64,
    key: &str,
    now_seconds: i64,
) -> Result<Option<CachedPeer>, PeerError> {
    cache::load_peer(db, account_id, PeerVisibility::Public, key, now_seconds)
        .map_err(|_| PeerError::Cache)
}

fn store_public(
    db: &Db,
    account_id: i64,
    key: &str,
    peer: &CachedPeer,
    now_seconds: i64,
) -> Result<(), PeerError> {
    cache::store_peer(
        db,
        account_id,
        PeerVisibility::Public,
        key,
        peer,
        now_seconds,
    )
    .map_err(|_| PeerError::Cache)
}

fn load_private(
    db: &Db,
    account_id: i64,
    key: &str,
    now_seconds: i64,
) -> Result<Option<CachedPeer>, PeerError> {
    cache::load_peer(db, account_id, PeerVisibility::Private, key, now_seconds)
        .map_err(|_| PeerError::Cache)
}

fn store_private(
    db: &Db,
    account_id: i64,
    key: &str,
    peer: &CachedPeer,
    now_seconds: i64,
) -> Result<(), PeerError> {
    cache::store_peer(
        db,
        account_id,
        PeerVisibility::Private,
        key,
        peer,
        now_seconds,
    )
    .map_err(|_| PeerError::Cache)
}

/// Helper for the upcoming search layer: invalidate a cached peer only when an
/// RPC proves the mapping stale. It is intentionally explicit (never a retry on
/// every request) and delegates to the C04 invalidation API.
pub(crate) fn invalidate_peer_for_search_error(
    db: &Db,
    account_id: i64,
    visibility: PeerVisibility,
    peer_key: &str,
    rpc_error: &str,
) -> Result<bool, PeerError> {
    cache::invalidate_peer_for_rpc_error(
        db,
        account_id,
        visibility,
        peer_key,
        PeerRpcError::from_rpc_name(rpc_error),
    )
    .map_err(|_| PeerError::Cache)
}

fn invalidate_for_error(
    db: &Db,
    account_id: i64,
    visibility: PeerVisibility,
    peer_key: &str,
    error: &PeerError,
) -> Result<bool, PeerError> {
    match error.rpc_name() {
        Some(name) => invalidate_peer_for_search_error(db, account_id, visibility, peer_key, name),
        None => Ok(false),
    }
}

/// Serializes public resolves per account/username, coalesces concurrent
/// misses, reuses the C04 cache and paces only genuinely uncached requests.
pub(crate) struct PeerResolver {
    pub(crate) backend: Arc<dyn PeerBackend>,
    pacing: Arc<dyn PeerPacing>,
    cancel: CancellationToken,
    flights: Mutex<HashMap<String, Arc<Mutex<()>>>>,
    last_resolve: Mutex<Option<tokio::time::Instant>>,
}

impl PeerResolver {
    pub(crate) fn new(
        backend: Arc<dyn PeerBackend>,
        pacing: Arc<dyn PeerPacing>,
        cancel: CancellationToken,
    ) -> Self {
        Self {
            backend,
            pacing,
            cancel,
            flights: Mutex::new(HashMap::new()),
            last_resolve: Mutex::new(None),
        }
    }

    pub(crate) async fn resolve_spec(
        &self,
        db: &Db,
        account_id: i64,
        spec: &PeerSpec,
        now_seconds: i64,
    ) -> Result<PeerHandle, PeerError> {
        match spec {
            PeerSpec::SavedMessages => Ok(PeerHandle::SavedMessages),
            PeerSpec::PublicChannel(username) => self
                .resolve_public(db, account_id, username, now_seconds)
                .await
                .map(PeerHandle::Peer),
        }
    }

    pub(crate) async fn resolve_plan(
        &self,
        db: &Db,
        account_id: i64,
        plan: &PeerPlan,
        now_seconds: i64,
    ) -> Vec<(PeerSpec, Result<PeerHandle, PeerError>)> {
        let mut resolved = Vec::with_capacity(plan.specs.len());
        for spec in &plan.specs {
            let result = self.resolve_spec(db, account_id, spec, now_seconds).await;
            resolved.push((spec.clone(), result));
        }
        resolved
    }

    /// Resolve the optional private archive using C08's typed cache/discovery
    /// path. It is separate from the public username plan.
    pub(crate) async fn resolve_archive(
        &self,
        db: &Db,
        account_id: i64,
        now_seconds: i64,
    ) -> Result<Option<CachedPeer>, PeerError> {
        resolve_archive_peer(self.backend.as_ref(), db, account_id, now_seconds).await
    }

    pub(crate) async fn resolve_public(
        &self,
        db: &Db,
        account_id: i64,
        username: &str,
        now_seconds: i64,
    ) -> Result<CachedPeer, PeerError> {
        let key = normalize_username(username).ok_or(PeerError::NotResolved)?;
        if let Some(peer) = load_public(db, account_id, &key, now_seconds)? {
            return Ok(peer);
        }

        let flight_key = format!("{account_id}:{key}");
        let flight = {
            let mut flights = self.flights.lock().await;
            flights
                .entry(flight_key.clone())
                .or_insert_with(|| Arc::new(Mutex::new(())))
                .clone()
        };
        let guard = flight.lock().await;

        let result = async {
            // A concurrent resolve may have filled the cache while we waited.
            if let Some(peer) = load_public(db, account_id, &key, now_seconds)? {
                return Ok(peer);
            }
            self.pace().await?;
            match self.backend.resolve_username(&key).await {
                Ok(peer) => {
                    store_public(db, account_id, &key, &peer, now_seconds)?;
                    Ok(peer)
                }
                Err(error) => {
                    invalidate_for_error(db, account_id, PeerVisibility::Public, &key, &error)?;
                    Err(error)
                }
            }
        }
        .await;

        drop(guard);
        {
            let mut flights = self.flights.lock().await;
            if flights
                .get(&flight_key)
                .is_some_and(|entry| Arc::ptr_eq(entry, &flight))
            {
                flights.remove(&flight_key);
            }
        }
        result
    }

    async fn pace(&self) -> Result<(), PeerError> {
        let mut last = self.last_resolve.lock().await;
        let now = self.pacing.now();
        if let Some(previous) = *last {
            let elapsed = now.saturating_duration_since(previous);
            if elapsed < RESOLVE_PACING {
                self.pacing
                    .sleep(&self.cancel, RESOLVE_PACING - elapsed)
                    .await?;
            }
        }
        *last = Some(self.pacing.now());
        Ok(())
    }
}

/// Resolve the archive peer without joining: cached numeric id/hash first, then
/// joined dialogs matching [`ARCHIVE_TITLE_FALLBACK`].
pub(crate) async fn resolve_archive_peer(
    backend: &dyn PeerBackend,
    db: &Db,
    account_id: i64,
    now_seconds: i64,
) -> Result<Option<CachedPeer>, PeerError> {
    if let Some(peer) = load_private(db, account_id, ARCHIVE_PEER_KEY, now_seconds)? {
        return Ok(Some(peer));
    }
    let dialogs = backend.joined_dialogs().await?;
    let Some(peer) = archive_from_dialogs(&dialogs) else {
        return Ok(None);
    };
    store_private(db, account_id, ARCHIVE_PEER_KEY, &peer, now_seconds)?;
    Ok(Some(peer))
}

fn archive_from_dialogs(dialogs: &[DialogChat]) -> Option<CachedPeer> {
    let matches = |dialog: &&DialogChat| {
        dialog.joined
            && dialog
                .title
                .trim()
                .eq_ignore_ascii_case(ARCHIVE_TITLE_FALLBACK)
    };
    dialogs
        .iter()
        .filter(matches)
        .find(|dialog| matches!(dialog.peer, CachedPeer::Channel { .. }))
        .or_else(|| dialogs.iter().filter(matches).next())
        .map(|dialog| dialog.peer.clone())
}

/// Explicit archive join. Uses the invite hash, handles already-joined and
/// approval-pending answers, and prefers the peer returned by the join.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ArchiveJoin {
    Joined(CachedPeer),
    AlreadyJoined(Option<CachedPeer>),
    ApprovalPending,
}

pub(crate) async fn join_archive(
    backend: &dyn PeerBackend,
    db: &Db,
    account_id: i64,
    now_seconds: i64,
) -> Result<ArchiveJoin, PeerError> {
    match backend.check_invite(ARCHIVE_INVITE_HASH).await? {
        InviteState::AlreadyJoined(peer) => {
            store_private(db, account_id, ARCHIVE_PEER_KEY, &peer, now_seconds)?;
            Ok(ArchiveJoin::AlreadyJoined(Some(peer)))
        }
        InviteState::Joinable {
            request_needed: true,
            ..
        } => Ok(ArchiveJoin::ApprovalPending),
        InviteState::Joinable {
            request_needed: false,
            preview,
        } => match backend.import_invite(ARCHIVE_INVITE_HASH).await {
            Ok(JoinOutcome::Joined(Some(peer))) => {
                store_private(db, account_id, ARCHIVE_PEER_KEY, &peer, now_seconds)?;
                Ok(ArchiveJoin::Joined(peer))
            }
            Ok(JoinOutcome::Joined(None)) => {
                match resolve_archive_peer(backend, db, account_id, now_seconds).await? {
                    Some(peer) => Ok(ArchiveJoin::AlreadyJoined(Some(peer))),
                    None => Err(PeerError::NotResolved),
                }
            }
            Ok(JoinOutcome::AlreadyJoined) => Ok(ArchiveJoin::AlreadyJoined(preview)),
            Ok(JoinOutcome::ApprovalPending) => Ok(ArchiveJoin::ApprovalPending),
            Err(error) if error.rpc_name() == Some("INVITE_REQUEST_SENT") => {
                Ok(ArchiveJoin::ApprovalPending)
            }
            Err(error) if error.rpc_name() == Some("USER_ALREADY_PARTICIPANT") => {
                Ok(ArchiveJoin::AlreadyJoined(preview))
            }
            Err(error) => Err(error),
        },
    }
}

fn cached_peer_from_chat(chat: Chat) -> Option<CachedPeer> {
    match chat {
        Chat::Channel(channel) => Some(CachedPeer::Channel {
            id: channel.id,
            access_hash: channel.access_hash?,
        }),
        Chat::Chat(chat) => Some(CachedPeer::Chat { id: chat.id }),
        _ => None,
    }
}

fn dialog_chat(chat: Chat) -> Option<DialogChat> {
    match chat {
        Chat::Channel(channel) => Some(DialogChat {
            peer: CachedPeer::Channel {
                id: channel.id,
                access_hash: channel.access_hash?,
            },
            title: channel.title,
            joined: !channel.left,
        }),
        Chat::Chat(chat) => Some(DialogChat {
            peer: CachedPeer::Chat { id: chat.id },
            title: chat.title,
            joined: !chat.left,
        }),
        _ => None,
    }
}

fn cached_peer_from_resolved(resolved: &types::contacts::ResolvedPeer) -> Option<CachedPeer> {
    match resolved.peer {
        Peer::Channel(PeerChannel { channel_id }) => {
            resolved.chats.iter().find_map(|chat| match chat {
                Chat::Channel(channel) if channel.id == channel_id => Some(CachedPeer::Channel {
                    id: channel.id,
                    access_hash: channel.access_hash?,
                }),
                _ => None,
            })
        }
        Peer::Chat(PeerChat { chat_id }) => Some(CachedPeer::Chat { id: chat_id }),
        Peer::User(PeerUser { user_id }) => resolved.users.iter().find_map(|user| match user {
            User::User(user) if user.id == user_id => Some(CachedPeer::User {
                id: user.id,
                access_hash: user.access_hash?,
            }),
            _ => None,
        }),
    }
}

fn input_peer_for(peer: &Peer, chats: &[Chat], users: &[User]) -> Option<InputPeer> {
    match peer {
        Peer::Channel(PeerChannel { channel_id }) => chats.iter().find_map(|chat| match chat {
            Chat::Channel(channel) if channel.id == *channel_id => {
                Some(InputPeer::Channel(InputPeerChannel {
                    channel_id: channel.id,
                    access_hash: channel.access_hash?,
                }))
            }
            _ => None,
        }),
        Peer::Chat(PeerChat { chat_id }) => {
            Some(InputPeer::Chat(InputPeerChat { chat_id: *chat_id }))
        }
        Peer::User(PeerUser { user_id }) => users.iter().find_map(|user| match user {
            User::User(user) if user.id == *user_id => Some(InputPeer::User(InputPeerUser {
                user_id: user.id,
                access_hash: user.access_hash?,
            })),
            _ => None,
        }),
    }
}

fn unique_peer_from_updates(updates: &Updates) -> Option<CachedPeer> {
    let chats = match updates {
        Updates::Updates(updates) => &updates.chats,
        Updates::Combined(updates) => &updates.chats,
        _ => return None,
    };
    let mut peers = chats
        .iter()
        .filter_map(|chat| cached_peer_from_chat(chat.clone()));
    let first = peers.next()?;
    peers.next().is_none().then_some(first)
}

/// Production backend over the C03 typed transport.
pub(crate) struct GrammersPeerBackend {
    transport: TelegramTransport,
    cancel: CancellationToken,
}

impl GrammersPeerBackend {
    pub(crate) fn new(transport: TelegramTransport, cancel: CancellationToken) -> Self {
        Self { transport, cancel }
    }

    fn deadline(&self) -> Result<OperationDeadline, PeerError> {
        TelegramTransport::capture_deadline(self.cancel.clone(), None).map_err(PeerError::from)
    }
}

impl PeerBackend for GrammersPeerBackend {
    fn resolve_username<'a>(&'a self, username: &'a str) -> PeerFuture<'a, CachedPeer> {
        Box::pin(async move {
            let request = functions::contacts::ResolveUsername {
                username: username.to_owned(),
                referer: None,
            };
            let deadline = self.deadline()?;
            let resolved = self
                .transport
                .invoke(&request, deadline)
                .await
                .map_err(PeerError::from)?;
            let grammers_tl_types::enums::contacts::ResolvedPeer::Peer(resolved) = resolved;
            cached_peer_from_resolved(&resolved).ok_or(PeerError::NotResolved)
        })
    }

    fn joined_dialogs<'a>(&'a self) -> PeerFuture<'a, Vec<DialogChat>> {
        Box::pin(async move {
            let mut offset_peer = InputPeer::Empty;
            let mut offset_id = 0;
            let mut offset_date = 0;
            let mut seen = HashSet::new();
            let mut result = Vec::new();

            for _ in 0..MAX_DIALOG_PAGES {
                let request = functions::messages::GetDialogs {
                    exclude_pinned: true,
                    folder_id: None,
                    offset_date,
                    offset_id,
                    offset_peer: offset_peer.clone(),
                    limit: DIALOG_PAGE_SIZE,
                    hash: 0,
                };
                let deadline = self.deadline()?;
                let response = self
                    .transport
                    .invoke(&request, deadline)
                    .await
                    .map_err(PeerError::from)?;
                let (dialogs, chats, users) = match response {
                    grammers_tl_types::enums::messages::Dialogs::Dialogs(dialogs) => {
                        (dialogs.dialogs, dialogs.chats, dialogs.users)
                    }
                    grammers_tl_types::enums::messages::Dialogs::Slice(dialogs) => {
                        (dialogs.dialogs, dialogs.chats, dialogs.users)
                    }
                    grammers_tl_types::enums::messages::Dialogs::NotModified(_) => break,
                };

                for chat in chats.iter().cloned() {
                    if let Some(entry) = dialog_chat(chat) {
                        let key = format!("{:?}", entry.peer);
                        if seen.insert(key) {
                            result.push(entry);
                        }
                    }
                }

                if dialogs.len() < DIALOG_PAGE_SIZE as usize {
                    break;
                }
                let Some((peer, top_message)) =
                    dialogs.iter().rev().find_map(|dialog| match dialog {
                        grammers_tl_types::enums::Dialog::Dialog(dialog) => {
                            Some((&dialog.peer, dialog.top_message))
                        }
                        grammers_tl_types::enums::Dialog::Folder(folder) => {
                            Some((&folder.peer, folder.top_message))
                        }
                        grammers_tl_types::enums::Dialog::Community(_) => None,
                    })
                else {
                    break;
                };
                let Some(next_peer) = input_peer_for(peer, &chats, &users) else {
                    break;
                };
                if next_peer == offset_peer && top_message == offset_id {
                    break;
                }
                offset_peer = next_peer;
                offset_id = top_message;
                offset_date = 0;
            }
            Ok(result)
        })
    }

    fn check_invite<'a>(&'a self, hash: &'a str) -> PeerFuture<'a, InviteState> {
        Box::pin(async move {
            let request = functions::messages::CheckChatInvite {
                hash: hash.to_owned(),
            };
            let deadline = self.deadline()?;
            match self
                .transport
                .invoke(&request, deadline)
                .await
                .map_err(PeerError::from)?
            {
                grammers_tl_types::enums::ChatInvite::Already(already) => {
                    cached_peer_from_chat(already.chat)
                        .map(InviteState::AlreadyJoined)
                        .ok_or(PeerError::NotResolved)
                }
                grammers_tl_types::enums::ChatInvite::Invite(invite) => Ok(InviteState::Joinable {
                    request_needed: invite.request_needed,
                    preview: None,
                }),
                grammers_tl_types::enums::ChatInvite::Peek(peek) => Ok(InviteState::Joinable {
                    request_needed: false,
                    preview: cached_peer_from_chat(peek.chat),
                }),
            }
        })
    }

    fn import_invite<'a>(&'a self, hash: &'a str) -> PeerFuture<'a, JoinOutcome> {
        Box::pin(async move {
            let request = functions::messages::ImportChatInvite {
                hash: hash.to_owned(),
            };
            let deadline = self.deadline()?;
            match self
                .transport
                .invoke(&request, deadline)
                .await
                .map_err(PeerError::from)?
            {
                grammers_tl_types::enums::messages::ChatInviteJoinResult::Ok(ok) => {
                    Ok(JoinOutcome::Joined(unique_peer_from_updates(&ok.updates)))
                }
                grammers_tl_types::enums::messages::ChatInviteJoinResult::WebView(_) => {
                    Err(PeerError::NotResolved)
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use tokio::sync::{Barrier, Notify};

    use super::*;

    const NOW: i64 = 1_700_000_000;

    fn memory_db() -> Db {
        Db::in_memory().unwrap()
    }

    fn fake_peer(username: &str) -> CachedPeer {
        let id = username.bytes().map(i64::from).sum::<i64>();
        CachedPeer::Channel {
            id,
            access_hash: id * 2,
        }
    }

    /// Records requested delays and advances a synthetic clock instead of
    /// sleeping, so pacing assertions are deterministic.
    struct RecordingPacing {
        clock: std::sync::Mutex<tokio::time::Instant>,
        delays: std::sync::Mutex<Vec<Duration>>,
    }

    impl RecordingPacing {
        fn new() -> Self {
            Self {
                clock: std::sync::Mutex::new(tokio::time::Instant::now()),
                delays: std::sync::Mutex::new(Vec::new()),
            }
        }

        fn delays(&self) -> Vec<Duration> {
            self.delays.lock().unwrap().clone()
        }
    }

    impl PeerPacing for RecordingPacing {
        fn now(&self) -> tokio::time::Instant {
            *self.clock.lock().unwrap()
        }

        fn sleep<'a>(
            &'a self,
            cancel: &'a CancellationToken,
            delay: Duration,
        ) -> PeerFuture<'a, ()> {
            Box::pin(async move {
                if cancel.is_cancelled() {
                    return Err(PeerError::Cancelled);
                }
                self.delays.lock().unwrap().push(delay);
                *self.clock.lock().unwrap() += delay;
                Ok(())
            })
        }
    }

    struct FakeBackend {
        resolves: AtomicUsize,
        in_flight: AtomicUsize,
        max_in_flight: AtomicUsize,
        entered: Notify,
        release: Notify,
        hold: std::sync::Mutex<Option<String>>,
        fail: std::sync::Mutex<HashMap<String, String>>,
        requested: std::sync::Mutex<Vec<String>>,
        dialogs: std::sync::Mutex<Vec<DialogChat>>,
        dialog_calls: AtomicUsize,
        invite: std::sync::Mutex<InviteState>,
        invite_checks: AtomicUsize,
        join: std::sync::Mutex<JoinOutcome>,
        joins: AtomicUsize,
    }

    impl FakeBackend {
        fn new() -> Self {
            Self {
                resolves: AtomicUsize::new(0),
                in_flight: AtomicUsize::new(0),
                max_in_flight: AtomicUsize::new(0),
                entered: Notify::new(),
                release: Notify::new(),
                hold: std::sync::Mutex::new(None),
                fail: std::sync::Mutex::new(HashMap::new()),
                requested: std::sync::Mutex::new(Vec::new()),
                dialogs: std::sync::Mutex::new(Vec::new()),
                dialog_calls: AtomicUsize::new(0),
                invite: std::sync::Mutex::new(InviteState::Joinable {
                    request_needed: true,
                    preview: None,
                }),
                invite_checks: AtomicUsize::new(0),
                join: std::sync::Mutex::new(JoinOutcome::ApprovalPending),
                joins: AtomicUsize::new(0),
            }
        }

        fn hold(&self, username: &str) {
            *self.hold.lock().unwrap() = Some(username.to_owned());
        }

        fn fail(&self, username: &str, rpc_name: &str) {
            self.fail
                .lock()
                .unwrap()
                .insert(username.to_owned(), rpc_name.to_owned());
        }

        fn set_dialogs(&self, dialogs: Vec<DialogChat>) {
            *self.dialogs.lock().unwrap() = dialogs;
        }

        fn set_invite(&self, invite: InviteState) {
            *self.invite.lock().unwrap() = invite;
        }

        fn set_join(&self, join: JoinOutcome) {
            *self.join.lock().unwrap() = join;
        }
    }

    impl PeerBackend for FakeBackend {
        fn resolve_username<'a>(&'a self, username: &'a str) -> PeerFuture<'a, CachedPeer> {
            Box::pin(async move {
                self.requested.lock().unwrap().push(username.to_owned());
                self.resolves.fetch_add(1, Ordering::SeqCst);
                let current = self.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
                self.max_in_flight.fetch_max(current, Ordering::SeqCst);

                let failure = self.fail.lock().unwrap().get(username).cloned();
                if let Some(name) = failure {
                    self.in_flight.fetch_sub(1, Ordering::SeqCst);
                    return Err(PeerError::Rpc { name });
                }

                let hold = self.hold.lock().unwrap().as_deref() == Some(username);
                if hold {
                    self.entered.notify_one();
                    self.release.notified().await;
                }
                self.in_flight.fetch_sub(1, Ordering::SeqCst);
                Ok(fake_peer(username))
            })
        }

        fn joined_dialogs<'a>(&'a self) -> PeerFuture<'a, Vec<DialogChat>> {
            Box::pin(async move {
                self.dialog_calls.fetch_add(1, Ordering::SeqCst);
                Ok(self.dialogs.lock().unwrap().clone())
            })
        }

        fn check_invite<'a>(&'a self, _hash: &'a str) -> PeerFuture<'a, InviteState> {
            Box::pin(async move {
                self.invite_checks.fetch_add(1, Ordering::SeqCst);
                Ok(self.invite.lock().unwrap().clone())
            })
        }

        fn import_invite<'a>(&'a self, _hash: &'a str) -> PeerFuture<'a, JoinOutcome> {
            Box::pin(async move {
                self.joins.fetch_add(1, Ordering::SeqCst);
                Ok(self.join.lock().unwrap().clone())
            })
        }
    }

    #[tokio::test]
    async fn telegram_peers_public_preset_and_custom() {
        assert_eq!(
            PUBLIC_PRESET_CHANNELS,
            [
                "flacradio",
                "musicbox161",
                "tgMonstercat",
                "losslessaudio99",
                "losslessaudiohub",
                "japanese_music_song",
                "losslesselectronicmusic303",
                "losslessaudio",
            ]
        );

        let custom = vec![
            "  @Extra_Music ".to_string(),
            "https://t.me/extra_music".to_string(),
            "t.me/Another_One?x=1".to_string(),
            "FLACRadio".to_string(),
            "not a username".to_string(),
            String::new(),
            "https://t.me/".to_string(),
            "@ab".to_string(),
        ];
        let plan = PeerPlan::from_channels(&custom);
        let publics: Vec<&str> = plan.public_usernames().collect();
        assert_eq!(
            publics,
            [
                "flacradio",
                "musicbox161",
                "tgmonstercat",
                "losslessaudio99",
                "losslessaudiohub",
                "japanese_music_song",
                "losslesselectronicmusic303",
                "losslessaudio",
                "extra_music",
                "another_one",
            ]
        );
        assert_eq!(
            plan.specs
                .iter()
                .filter(|spec| matches!(spec, PeerSpec::SavedMessages))
                .count(),
            1
        );
        assert_eq!(
            plan.malformed_custom,
            ["not a username", "", "https://t.me/", "@ab"]
        );

        let backend = Arc::new(FakeBackend::new());
        let pacing = Arc::new(RecordingPacing::new());
        let resolver = PeerResolver::new(backend.clone(), pacing.clone(), CancellationToken::new());
        let db = memory_db();

        for spec in &plan.specs {
            let handle = resolver.resolve_spec(&db, 111, spec, NOW).await.unwrap();
            if matches!(spec, PeerSpec::SavedMessages) {
                assert_eq!(handle, PeerHandle::SavedMessages);
                assert!(matches!(handle.input_peer(), InputPeer::PeerSelf));
            }
        }

        // Public peers are resolved without joining; malformed entries never
        // reach the network.
        assert_eq!(backend.resolves.load(Ordering::SeqCst), publics.len());
        assert_eq!(backend.joins.load(Ordering::SeqCst), 0);
        assert_eq!(backend.invite_checks.load(Ordering::SeqCst), 0);
        let requested = backend.requested.lock().unwrap().clone();
        assert_eq!(requested.len(), publics.len());
        assert_eq!(
            requested.iter().collect::<HashSet<_>>().len(),
            requested.len()
        );
        assert!(requested.iter().any(|name| name == "tgmonstercat"));

        // One ~250 ms gap between each pair of uncached public resolves.
        let delays = pacing.delays();
        assert_eq!(delays.len(), publics.len() - 1);
        assert!(delays.iter().all(|delay| *delay == RESOLVE_PACING));
    }

    #[tokio::test]
    async fn telegram_peers_cached_resolution() {
        let backend = Arc::new(FakeBackend::new());
        let pacing = Arc::new(RecordingPacing::new());
        let resolver = Arc::new(PeerResolver::new(
            backend.clone(),
            pacing.clone(),
            CancellationToken::new(),
        ));
        let db = Arc::new(memory_db());

        let first = resolver
            .resolve_public(&db, 111, "flacradio", NOW)
            .await
            .unwrap();
        assert_eq!(backend.resolves.load(Ordering::SeqCst), 1);
        assert!(pacing.delays().is_empty());

        // Case-insensitive cache reuse: no second RPC, no pacing.
        let again = resolver
            .resolve_public(&db, 111, "FLACRadio", NOW)
            .await
            .unwrap();
        assert_eq!(first, again);
        assert_eq!(backend.resolves.load(Ordering::SeqCst), 1);
        assert!(pacing.delays().is_empty());

        // Account scoping: another account has its own cache and is paced.
        let other = resolver
            .resolve_public(&db, 222, "flacradio", NOW)
            .await
            .unwrap();
        assert_eq!(other, first);
        assert_eq!(backend.resolves.load(Ordering::SeqCst), 2);
        assert_eq!(pacing.delays(), vec![RESOLVE_PACING]);

        // Concurrent misses coalesce onto one in-flight resolve.
        backend.hold("tgmonstercat");
        let tasks = 5;
        let barrier = Arc::new(Barrier::new(tasks + 1));
        let mut handles = Vec::new();
        for _ in 0..tasks {
            let resolver = resolver.clone();
            let db = db.clone();
            let barrier = barrier.clone();
            handles.push(tokio::spawn(async move {
                barrier.wait().await;
                resolver.resolve_public(&db, 111, "tgmonstercat", NOW).await
            }));
        }
        barrier.wait().await;
        backend.entered.notified().await;
        for _ in 0..8 {
            tokio::task::yield_now().await;
        }
        assert_eq!(backend.resolves.load(Ordering::SeqCst), 3);
        assert_eq!(backend.max_in_flight.load(Ordering::SeqCst), 1);
        backend.release.notify_waiters();
        for handle in handles {
            assert!(handle.await.unwrap().is_ok());
        }
        assert_eq!(backend.resolves.load(Ordering::SeqCst), 3);
        assert_eq!(backend.max_in_flight.load(Ordering::SeqCst), 1);

        resolver
            .resolve_public(&db, 111, "tgmonstercat", NOW)
            .await
            .unwrap();
        assert_eq!(backend.resolves.load(Ordering::SeqCst), 3);

        // Explicit invalidation helper: only stale-mapping RPC errors.
        let peer = fake_peer("stale");
        cache::store_peer(&db, 111, PeerVisibility::Public, "stale", &peer, NOW).unwrap();
        assert!(!invalidate_peer_for_search_error(
            &db,
            111,
            PeerVisibility::Public,
            "stale",
            "FLOOD_WAIT"
        )
        .unwrap());
        assert!(
            cache::load_peer(&db, 111, PeerVisibility::Public, "stale", NOW)
                .unwrap()
                .is_some()
        );
        assert!(invalidate_peer_for_search_error(
            &db,
            111,
            PeerVisibility::Public,
            "stale",
            "CHANNEL_INVALID"
        )
        .unwrap());
        assert!(
            cache::load_peer(&db, 111, PeerVisibility::Public, "stale", NOW)
                .unwrap()
                .is_none()
        );

        cache::store_peer(&db, 111, PeerVisibility::Public, "stale2", &peer, NOW).unwrap();
        assert!(invalidate_peer_for_search_error(
            &db,
            111,
            PeerVisibility::Public,
            "stale2",
            "USERNAME_NOT_OCCUPIED"
        )
        .unwrap());
        assert!(
            cache::load_peer(&db, 111, PeerVisibility::Public, "stale2", NOW)
                .unwrap()
                .is_none()
        );

        // A failed resolve invalidates the mapping but never retries inside one
        // request.
        backend.fail("missingchannel", "CHANNEL_INVALID");
        let before = backend.resolves.load(Ordering::SeqCst);
        assert_eq!(
            resolver
                .resolve_public(&db, 111, "missingchannel", NOW)
                .await,
            Err(PeerError::Rpc {
                name: "CHANNEL_INVALID".to_owned()
            })
        );
        assert_eq!(backend.resolves.load(Ordering::SeqCst), before + 1);
        assert!(
            cache::load_peer(&db, 111, PeerVisibility::Public, "missingchannel", NOW)
                .unwrap()
                .is_none()
        );
    }

    #[tokio::test]
    async fn telegram_peers_private_dialog_fallback() {
        let backend = Arc::new(FakeBackend::new());
        let db = memory_db();
        let archive = CachedPeer::Channel {
            id: 222,
            access_hash: 22,
        };
        backend.set_dialogs(vec![
            DialogChat {
                peer: CachedPeer::Channel {
                    id: 111,
                    access_hash: 11,
                },
                title: "Unrelated".to_owned(),
                joined: true,
            },
            DialogChat {
                peer: CachedPeer::Channel {
                    id: 999,
                    access_hash: 99,
                },
                title: ARCHIVE_TITLE_FALLBACK.to_owned(),
                joined: false,
            },
            DialogChat {
                peer: archive.clone(),
                title: "FLAC Music (Lossless)".to_owned(),
                joined: true,
            },
        ]);

        // Resolve-only: title fallback stores the stable numeric id/hash and
        // never joins.
        assert_eq!(
            resolve_archive_peer(backend.as_ref(), &db, 111, NOW)
                .await
                .unwrap(),
            Some(archive.clone())
        );
        assert_eq!(backend.dialog_calls.load(Ordering::SeqCst), 1);
        assert_eq!(backend.joins.load(Ordering::SeqCst), 0);
        assert_eq!(backend.invite_checks.load(Ordering::SeqCst), 0);
        assert_eq!(
            cache::load_peer(&db, 111, PeerVisibility::Private, ARCHIVE_PEER_KEY, NOW).unwrap(),
            Some(archive.clone())
        );

        // Cached numeric id/hash short-circuits dialog discovery.
        assert_eq!(
            resolve_archive_peer(backend.as_ref(), &db, 111, NOW)
                .await
                .unwrap(),
            Some(archive.clone())
        );
        assert_eq!(backend.dialog_calls.load(Ordering::SeqCst), 1);

        // The cache is account-scoped.
        assert_eq!(
            resolve_archive_peer(backend.as_ref(), &db, 222, NOW)
                .await
                .unwrap(),
            Some(archive.clone())
        );
        assert_eq!(backend.dialog_calls.load(Ordering::SeqCst), 2);

        // Explicit join prefers the peer returned by the join.
        let joined = CachedPeer::Channel {
            id: 333,
            access_hash: 33,
        };
        backend.set_invite(InviteState::Joinable {
            request_needed: false,
            preview: None,
        });
        backend.set_join(JoinOutcome::Joined(Some(joined.clone())));
        assert_eq!(
            join_archive(backend.as_ref(), &db, 333, NOW).await.unwrap(),
            ArchiveJoin::Joined(joined.clone())
        );
        assert_eq!(backend.invite_checks.load(Ordering::SeqCst), 1);
        assert_eq!(backend.joins.load(Ordering::SeqCst), 1);
        assert_eq!(
            cache::load_peer(&db, 333, PeerVisibility::Private, ARCHIVE_PEER_KEY, NOW).unwrap(),
            Some(joined)
        );

        // Approval-pending invite is not joined and stores nothing.
        backend.set_invite(InviteState::Joinable {
            request_needed: true,
            preview: None,
        });
        assert_eq!(
            join_archive(backend.as_ref(), &db, 444, NOW).await.unwrap(),
            ArchiveJoin::ApprovalPending
        );
        assert_eq!(backend.joins.load(Ordering::SeqCst), 1);
        assert_eq!(
            cache::load_peer(&db, 444, PeerVisibility::Private, ARCHIVE_PEER_KEY, NOW).unwrap(),
            None
        );

        // Already-joined invite reuses the peer from checkChatInvite.
        let already = CachedPeer::Channel {
            id: 555,
            access_hash: 55,
        };
        backend.set_invite(InviteState::AlreadyJoined(already.clone()));
        assert_eq!(
            join_archive(backend.as_ref(), &db, 555, NOW).await.unwrap(),
            ArchiveJoin::AlreadyJoined(Some(already.clone()))
        );
        assert_eq!(backend.joins.load(Ordering::SeqCst), 1);
        assert_eq!(
            cache::load_peer(&db, 555, PeerVisibility::Private, ARCHIVE_PEER_KEY, NOW).unwrap(),
            Some(already)
        );
    }
}
