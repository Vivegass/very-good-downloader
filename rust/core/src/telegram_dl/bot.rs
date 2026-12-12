//! Account-scoped setup for the internal FLAC bot.
//!
//! The account exchange lock is also the serialization point for later bot
//! searches: do not interleave commands and callback responses in one DM.

use std::{
    collections::HashMap,
    future::Future,
    pin::Pin,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicI64, Ordering},
    },
    time::Duration,
};

use grammers_tl_types::{
    enums::{InputPeer, Message, MessageMedia, Peer, ReplyMarkup, User, messages::Messages},
    functions, types,
};
use tokio::sync::{Mutex, OwnedMutexGuard};
use tokio_util::sync::CancellationToken;

use super::{
    cache::{self, CachedPeer, PeerVisibility},
    candidate,
    search::SourcedCandidate,
    transport::{OperationDeadline, TelegramTransport, TelegramTransportError},
};
use crate::{db::Db, music::Track};

pub(crate) const BOT_USERNAME: &str = "deezload2bot";
const REQUEST_SEND_INTERVAL: Duration = Duration::from_millis(3500);
const MAX_REPLY_CHECKS: usize = 3;
const REPLY_CHECK_PAUSE: Duration = Duration::from_millis(180);
const EXCHANGE_LOCK_TIMEOUT: Duration = Duration::from_secs(30);

fn account_locks() -> &'static Mutex<HashMap<i64, Arc<Mutex<()>>>> {
    static LOCKS: OnceLock<Mutex<HashMap<i64, Arc<Mutex<()>>>>> = OnceLock::new();
    LOCKS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn account_request_times() -> &'static Mutex<HashMap<i64, tokio::time::Instant>> {
    static TIMES: OnceLock<Mutex<HashMap<i64, tokio::time::Instant>>> = OnceLock::new();
    TIMES.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Pace request sends across both setup and search exchanges for one account.
/// The caller must hold `account_exchange_lock` while invoking this helper.
async fn pace_request_send(account_id: i64, cancel: &CancellationToken) -> Result<(), BotError> {
    let wait = {
        let times = account_request_times().lock().await;
        let now = tokio::time::Instant::now();
        times
            .get(&account_id)
            .map(|last| REQUEST_SEND_INTERVAL.saturating_sub(now.duration_since(*last)))
            .unwrap_or_default()
    };
    if wait.is_zero() {
        if cancel.is_cancelled() {
            return Err(BotError::Cancelled);
        }
    } else {
        tokio::select! {
            biased;
            _ = cancel.cancelled() => return Err(BotError::Cancelled),
            _ = tokio::time::sleep(wait) => {}
        }
    }
    account_request_times()
        .lock()
        .await
        .insert(account_id, tokio::time::Instant::now());
    Ok(())
}

/// Direct canonical metadata links are used only to ask the bot for a match;
/// they are never treated as audio URLs or downloaded directly.
fn canonical_track_url(track: &Track) -> Option<String> {
    let from_source = track.source.as_deref().and_then(valid_canonical_url);
    if from_source.is_some() {
        return from_source;
    }
    if let Some(id) = track.key.strip_prefix("spotify:") {
        if id.len() == 22 && id.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
            return Some(format!("https://open.spotify.com/track/{id}"));
        }
    }
    if let Some(id) = track.key.strip_prefix("deezer:") {
        if !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit()) {
            return Some(format!("https://www.deezer.com/track/{id}"));
        }
    }
    None
}

fn valid_canonical_url(raw: &str) -> Option<String> {
    let parsed = url::Url::parse(raw).ok()?;
    if parsed.scheme() != "https" || parsed.username() != "" || parsed.password().is_some() {
        return None;
    }
    let segments: Vec<_> = parsed.path_segments()?.collect();
    match (parsed.host_str()?, segments.as_slice()) {
        ("open.spotify.com", ["track", id, ..])
            if id.len() == 22 && id.bytes().all(|byte| byte.is_ascii_alphanumeric()) =>
        {
            Some(format!("https://open.spotify.com/track/{id}"))
        }
        ("www.deezer.com" | "deezer.com", ["track", id, ..])
            if !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit()) =>
        {
            Some(format!("https://www.deezer.com/track/{id}"))
        }
        _ => None,
    }
}

fn inline_track_query(track: &Track) -> Option<String> {
    let artist = crate::query::clean_outgoing_query(&track.artist);
    let title = crate::query::clean_outgoing_query(&track.title);
    if artist.trim().is_empty() || title.trim().is_empty() {
        return None;
    }
    Some(format!(".trk {artist} {title}"))
}

fn reply_is_correlated(reply: &BotReply, bot_id: i64, boundary: i32) -> bool {
    reply.sender_id == bot_id && reply.incoming && reply.message_id > boundary
}

/// Serialize setup/search exchanges for this authorized Telegram account.
/// C13 should hold this guard for its complete bot exchange as well.
pub(crate) async fn account_exchange_lock(
    account_id: i64,
    cancel: &CancellationToken,
) -> Result<OwnedMutexGuard<()>, BotError> {
    let lock = {
        let mut locks = account_locks().lock().await;
        locks
            .entry(account_id)
            .or_insert_with(|| Arc::new(Mutex::new(())))
            .clone()
    };
    tokio::select! {
        biased;
        _ = cancel.cancelled() => Err(BotError::Cancelled),
        guard = tokio::time::timeout(EXCHANGE_LOCK_TIMEOUT, lock.lock_owned()) => {
            guard.map_err(|_| BotError::Timeout)
        }
    }
}

pub(crate) type BotFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T, BotError>> + Send + 'a>>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum BotError {
    Cancelled,
    Timeout,
    Cache,
    Rpc { name: String },
    Unavailable,
}

impl std::fmt::Display for BotError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cancelled => f.write_str("Telegram bot setup cancelled"),
            Self::Timeout => f.write_str("Telegram bot setup timed out"),
            Self::Cache => f.write_str("Telegram bot cache error"),
            Self::Rpc { name } => write!(f, "Telegram bot RPC error: {name}"),
            Self::Unavailable => f.write_str("Telegram bot setup unavailable"),
        }
    }
}

impl std::error::Error for BotError {}

impl From<TelegramTransportError> for BotError {
    fn from(error: TelegramTransportError) -> Self {
        match error {
            TelegramTransportError::Cancelled => Self::Cancelled,
            TelegramTransportError::Timeout => Self::Timeout,
            TelegramTransportError::Rpc { name, .. } => Self::Rpc { name },
            _ => Self::Unavailable,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum BotSetupOutcome {
    AlreadyConfigured,
    Configured { muted: bool, archived: bool },
    NeedsStart,
    UserActionRequired,
    Unconfirmed,
    Error(BotError),
}

/// Reduced bot message data. Callback bytes are held only while the current
/// exchange is active and are never formatted or logged.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BotReply {
    pub(crate) message_id: i32,
    pub(crate) sender_id: i64,
    pub(crate) incoming: bool,
    pub(crate) text: String,
    pub(crate) flac: Option<FlacButton>,
    pub(crate) document: Option<types::Document>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FlacButton {
    pub(crate) checked: bool,
    pub(crate) callback_data: Vec<u8>,
}

pub(crate) trait BotBackend: Send + Sync {
    fn resolve_bot<'a>(&'a self, username: &'a str) -> BotFuture<'a, CachedPeer>;
    fn send_settings<'a>(&'a self, peer: &'a InputPeer) -> BotFuture<'a, i32>;
    fn recent_replies<'a>(
        &'a self,
        peer: &'a InputPeer,
        bot_id: i64,
        newer_than: i32,
        edited_message: Option<i32>,
    ) -> BotFuture<'a, Vec<BotReply>>;
    fn click_flac<'a>(
        &'a self,
        peer: &'a InputPeer,
        message_id: i32,
        callback_data: &'a [u8],
    ) -> BotFuture<'a, ()>;
    fn mute_and_archive<'a>(&'a self, peer: &'a InputPeer) -> BotFuture<'a, (bool, bool)>;
    fn inline_results<'a>(
        &'a self,
        _peer: &'a InputPeer,
        _bot_id: i64,
        _access_hash: i64,
        _query: &'a str,
    ) -> BotFuture<'a, BotInlineResults> {
        Box::pin(async { Err(BotError::Unavailable) })
    }
    fn send_inline_result<'a>(
        &'a self,
        _peer: &'a InputPeer,
        _query_id: i64,
        _result_id: &'a str,
    ) -> BotFuture<'a, i32> {
        Box::pin(async { Err(BotError::Unavailable) })
    }
}

#[derive(Clone, Debug)]
pub(crate) struct BotInlineResults {
    pub(crate) query_id: i64,
    pub(crate) items: Vec<BotInlineItem>,
}

#[derive(Clone, Debug)]
pub(crate) struct BotInlineItem {
    pub(crate) id: String,
    pub(crate) document: Option<types::Document>,
    pub(crate) text: String,
}

#[derive(Clone, Debug)]
pub(crate) enum BotTrackOutcome {
    Candidate(SourcedCandidate),
    HardMiss,
    SkippedHardMiss,
    UserActionRequired { guidance: &'static str },
    Inconclusive,
    Error(BotError),
}

fn user_action_outcome() -> BotTrackOutcome {
    BotTrackOutcome::UserActionRequired {
        guidance: crate::i18n::tr(
            "бот просит пройти проверку или открыть спонсорское сообщение вручную",
            "the bot requests verification or a sponsor interaction; complete it manually",
        ),
    }
}

/// Request one matched lossless track from the already-configured C12 bot.
/// `channel_definitive_empty` is supplied by C10/C14; it is never inferred here
/// from errors or partial searches.
pub(crate) async fn request_track(
    backend: &dyn BotBackend,
    db: &Db,
    account_id: i64,
    now_seconds: i64,
    track: &Track,
    channel_definitive_empty: bool,
    force: bool,
    cancel: CancellationToken,
) -> BotTrackOutcome {
    let gate_session = account_id.to_string();
    if crate::pool_breaker::telegram_bot_gate_is_open(account_id, &gate_session) {
        return user_action_outcome();
    }
    let _exchange = match account_exchange_lock(account_id, &cancel).await {
        Ok(guard) => guard,
        Err(error) => return BotTrackOutcome::Error(error),
    };
    if cancel.is_cancelled() {
        return BotTrackOutcome::Error(BotError::Cancelled);
    }
    if !force {
        match cache::telegram_hard_miss(db, &track.key, account_id, now_seconds, false) {
            Ok(true) => return BotTrackOutcome::SkippedHardMiss,
            Ok(false) => {}
            Err(_) => return BotTrackOutcome::Error(BotError::Cache),
        }
    }
    if !matches!(
        cache::load_bot_flac_configured(db, account_id, now_seconds),
        Ok(Some(true))
    ) {
        return BotTrackOutcome::Error(BotError::Unavailable);
    }

    let peer = match cache::load_peer(
        db,
        account_id,
        PeerVisibility::Public,
        BOT_USERNAME,
        now_seconds,
    ) {
        Ok(Some(peer @ CachedPeer::User { .. })) => peer,
        Ok(Some(_)) => return BotTrackOutcome::Error(BotError::Unavailable),
        Ok(None) => match backend.resolve_bot(BOT_USERNAME).await {
            Ok(peer @ CachedPeer::User { .. }) => {
                if cache::store_peer(
                    db,
                    account_id,
                    PeerVisibility::Public,
                    BOT_USERNAME,
                    &peer,
                    now_seconds,
                )
                .is_err()
                {
                    return BotTrackOutcome::Error(BotError::Cache);
                }
                peer
            }
            Ok(_) => return BotTrackOutcome::Error(BotError::Unavailable),
            Err(error) => return BotTrackOutcome::Error(error),
        },
        Err(_) => return BotTrackOutcome::Error(BotError::Cache),
    };
    let CachedPeer::User {
        id: bot_id,
        access_hash,
    } = peer
    else {
        return BotTrackOutcome::Error(BotError::Unavailable);
    };
    let input_peer = peer.input_peer();

    let track_url = match canonical_track_url(track) {
        Some(url) => Some(url),
        None => match resolve_deezer_isrc(db, track, now_seconds, cancel.clone()).await {
            Ok(Some(id)) => Some(format!("https://www.deezer.com/track/{id}")),
            Ok(None) => None,
            Err(BotError::Cancelled) => return BotTrackOutcome::Error(BotError::Cancelled),
            Err(BotError::Cache) => return BotTrackOutcome::Error(BotError::Cache),
            Err(_) => None, // Metadata resolution is best-effort, never a miss.
        },
    };
    let Some(query) = track_url.or_else(|| inline_track_query(track)) else {
        return BotTrackOutcome::Inconclusive;
    };
    if let Err(error) = pace_request_send(account_id, &cancel).await {
        return BotTrackOutcome::Error(error);
    }
    let results = match backend
        .inline_results(&input_peer, bot_id, access_hash, &query)
        .await
    {
        Ok(results) => results,
        Err(error) => return BotTrackOutcome::Error(error),
    };
    let query_id = results.query_id;
    let mut explicit_miss = false;
    for item in &results.items {
        match classify_text(&item.text) {
            TextState::UserAction => {
                crate::pool_breaker::open_telegram_bot_gate(account_id, &gate_session);
                return user_action_outcome();
            }
            TextState::NeedsStart => return BotTrackOutcome::Inconclusive,
            TextState::Ordinary => explicit_miss |= is_explicit_unavailable(&item.text),
        }
    }
    let matched = results.items.into_iter().find_map(|item| {
        let document = item.document?;
        if !is_flac_mime(&document.mime_type) {
            return None;
        }
        let candidate = candidate::candidate_from_document(0, &document).ok()?;
        candidate
            .matches_job(false, false, track)
            .then_some((item.id, candidate))
    });
    let Some((result_id, inline_candidate)) = matched else {
        if explicit_miss && channel_definitive_empty {
            if cache::record_telegram_hard_miss(db, &track.key, account_id, now_seconds).is_err() {
                return BotTrackOutcome::Error(BotError::Cache);
            }
            return BotTrackOutcome::HardMiss;
        }
        return BotTrackOutcome::Inconclusive;
    };

    if let Err(error) = pace_request_send(account_id, &cancel).await {
        return BotTrackOutcome::Error(error);
    }
    let boundary = match backend
        .send_inline_result(&input_peer, query_id, &result_id)
        .await
    {
        Ok(boundary) => boundary,
        Err(error) => return BotTrackOutcome::Error(error),
    };
    for check in 0..MAX_REPLY_CHECKS {
        if cancel.is_cancelled() {
            return BotTrackOutcome::Error(BotError::Cancelled);
        }
        let replies = match backend
            .recent_replies(&input_peer, bot_id, boundary, None)
            .await
        {
            Ok(replies) => replies,
            Err(error) => return BotTrackOutcome::Error(error),
        };
        for reply in replies {
            if !reply_is_correlated(&reply, bot_id, boundary) {
                continue;
            }
            match classify_text(&reply.text) {
                TextState::UserAction => {
                    crate::pool_breaker::open_telegram_bot_gate(account_id, &gate_session);
                    return user_action_outcome();
                }
                TextState::NeedsStart => return BotTrackOutcome::Inconclusive,
                TextState::Ordinary => {}
            }
            let Some(document) = reply.document else {
                continue;
            };
            if document.id != inline_candidate.document_id || !is_flac_mime(&document.mime_type) {
                continue;
            }
            if let Ok(candidate) = candidate::candidate_from_document(reply.message_id, &document) {
                if candidate.matches_job(false, false, track) {
                    return BotTrackOutcome::Candidate(SourcedCandidate {
                        candidate,
                        source_peer: input_peer,
                        source_peer_key: "bot".to_owned(),
                    });
                }
            }
        }
        if check + 1 < MAX_REPLY_CHECKS {
            tokio::select! {
                biased;
                _ = cancel.cancelled() => return BotTrackOutcome::Error(BotError::Cancelled),
                _ = tokio::time::sleep(REPLY_CHECK_PAUSE) => {}
            }
        }
    }
    BotTrackOutcome::Inconclusive
}

fn is_flac_mime(mime: &str) -> bool {
    mime.split(';')
        .next()
        .is_some_and(|mime| mime.trim().eq_ignore_ascii_case("audio/flac"))
}

fn is_explicit_unavailable(text: &str) -> bool {
    let text = text.to_ascii_lowercase();
    [
        "track unavailable",
        "track not found",
        "no results",
        "nothing found",
        "трек недоступен",
        "трек не найден",
        "ничего не найдено",
    ]
    .iter()
    .any(|needle| text.contains(needle))
}

async fn resolve_deezer_isrc(
    db: &Db,
    track: &Track,
    now_seconds: i64,
    cancel: CancellationToken,
) -> Result<Option<i64>, BotError> {
    let Some(isrc) = track.isrc.as_deref().and_then(cache::normalize_isrc) else {
        return Ok(None);
    };
    if let Some(id) =
        cache::load_deezer_id_for_isrc(db, &isrc, now_seconds).map_err(|_| BotError::Cache)?
    {
        return Ok(Some(id));
    }
    let url = format!("https://api.deezer.com/track/isrc:{isrc}");
    let request = tokio::task::spawn_blocking(move || {
        crate::http::get(&url)
            .timeout(8)
            .connect_timeout(4)
            .retries(0)
            .json()
            .ok()
            .and_then(|json| json.get("id").and_then(|id| id.as_i64()))
            .filter(|id| *id > 0)
    });
    let id = tokio::select! {
        biased;
        _ = cancel.cancelled() => return Err(BotError::Cancelled),
        result = tokio::time::timeout(Duration::from_secs(9), request) => {
            result.ok().and_then(Result::ok).flatten()
        }
    };
    if let Some(id) = id {
        cache::store_deezer_id_for_isrc(db, &isrc, id, now_seconds).map_err(|_| BotError::Cache)?;
    }
    Ok(id)
}

/// Cache-first setup. `force` is reserved for an explicit configure action and
/// revalidates the bot setting instead of trusting a previous affirmative row.
pub(crate) async fn configure_bot(
    backend: &dyn BotBackend,
    db: &Db,
    account_id: i64,
    now_seconds: i64,
    force: bool,
    cancel: CancellationToken,
) -> BotSetupOutcome {
    let gate_session = account_id.to_string();
    if crate::pool_breaker::telegram_bot_gate_is_open(account_id, &gate_session) {
        return BotSetupOutcome::UserActionRequired;
    }
    let _exchange = match account_exchange_lock(account_id, &cancel).await {
        Ok(guard) => guard,
        Err(error) => return BotSetupOutcome::Error(error),
    };
    if cancel.is_cancelled() {
        return BotSetupOutcome::Error(BotError::Cancelled);
    }

    match cache::load_bot_flac_configured(db, account_id, now_seconds) {
        Ok(Some(true)) if !force => return BotSetupOutcome::AlreadyConfigured,
        Ok(_) => {}
        Err(_) => return BotSetupOutcome::Error(BotError::Cache),
    }
    if force && cache::invalidate_bot_flac_configured(db, account_id).is_err() {
        return BotSetupOutcome::Error(BotError::Cache);
    }

    let peer = if let Some(peer) = match cache::load_peer(
        db,
        account_id,
        PeerVisibility::Public,
        BOT_USERNAME,
        now_seconds,
    ) {
        Ok(peer) => peer,
        Err(_) => return BotSetupOutcome::Error(BotError::Cache),
    } {
        peer
    } else {
        match backend.resolve_bot(BOT_USERNAME).await {
            Ok(peer @ CachedPeer::User { .. }) => {
                if cache::store_peer(
                    db,
                    account_id,
                    PeerVisibility::Public,
                    BOT_USERNAME,
                    &peer,
                    now_seconds,
                )
                .is_err()
                {
                    return BotSetupOutcome::Error(BotError::Cache);
                }
                peer
            }
            Ok(_) => return BotSetupOutcome::Error(BotError::Unavailable),
            Err(error) => return BotSetupOutcome::Error(error),
        }
    };
    let CachedPeer::User { id: bot_id, .. } = peer else {
        return BotSetupOutcome::Error(BotError::Unavailable);
    };
    let input_peer = peer.input_peer();

    if let Err(error) = pace_request_send(account_id, &cancel).await {
        return BotSetupOutcome::Error(error);
    }
    let command_boundary = match backend.send_settings(&input_peer).await {
        Ok(id) => id,
        Err(error) => return BotSetupOutcome::Error(error),
    };

    let mut selected: Option<(i32, Vec<u8>)> = None;
    let mut confirmed = false;
    for check in 0..MAX_REPLY_CHECKS {
        if cancel.is_cancelled() {
            return BotSetupOutcome::Error(BotError::Cancelled);
        }
        let replies = match backend
            .recent_replies(
                &input_peer,
                bot_id,
                command_boundary,
                selected.as_ref().map(|x| x.0),
            )
            .await
        {
            Ok(replies) => replies,
            Err(error) => return BotSetupOutcome::Error(error),
        };
        let reply = replies.into_iter().find(|reply| {
            reply_is_correlated(reply, bot_id, command_boundary)
                || (reply.sender_id == bot_id
                    && reply.incoming
                    && selected
                        .as_ref()
                        .is_some_and(|(id, _)| *id == reply.message_id))
        });
        if let Some(reply) = reply {
            match classify_text(&reply.text) {
                TextState::NeedsStart => return BotSetupOutcome::NeedsStart,
                TextState::UserAction => {
                    crate::pool_breaker::open_telegram_bot_gate(account_id, &gate_session);
                    return BotSetupOutcome::UserActionRequired;
                }
                TextState::Ordinary => {}
            }
            if let Some(button) = reply.flac {
                if button.checked {
                    confirmed = true;
                    break;
                }
                if selected.is_none() {
                    if let Err(error) = backend
                        .click_flac(&input_peer, reply.message_id, &button.callback_data)
                        .await
                    {
                        return BotSetupOutcome::Error(error);
                    }
                    selected = Some((reply.message_id, button.callback_data));
                }
            }
        }
        if check + 1 < MAX_REPLY_CHECKS {
            tokio::select! {
                biased;
                _ = cancel.cancelled() => return BotSetupOutcome::Error(BotError::Cancelled),
                _ = tokio::time::sleep(REPLY_CHECK_PAUSE) => {}
            }
        }
    }
    if !confirmed {
        return BotSetupOutcome::Unconfirmed;
    }

    let (muted, archived) = match backend.mute_and_archive(&input_peer).await {
        Ok(result) => result,
        Err(error) => return BotSetupOutcome::Error(error),
    };
    if cache::store_bot_flac_configured(db, account_id, true, now_seconds).is_err() {
        return BotSetupOutcome::Error(BotError::Cache);
    }
    BotSetupOutcome::Configured { muted, archived }
}

enum TextState {
    NeedsStart,
    UserAction,
    Ordinary,
}

fn classify_text(text: &str) -> TextState {
    let text = text.to_ascii_lowercase();
    if text.contains("/start") || text.contains("press start") || text.contains("start the bot") {
        return TextState::NeedsStart;
    }
    if [
        "captcha",
        "sponsor",
        "human verification",
        "verify that you are human",
    ]
    .iter()
    .any(|needle| text.contains(needle))
    {
        return TextState::UserAction;
    }
    TextState::Ordinary
}

/// Parse only an unambiguous FLAC inline button. Checkbox glyphs, rather than
/// button position or callback payload, determine the selected state.
pub(crate) fn flac_button(text: &str, data: &[u8]) -> Option<FlacButton> {
    let label = text.trim().to_ascii_lowercase();
    if !label.contains("flac") {
        return None;
    }
    let checked = ["✅", "☑", "✓", "✔", "[x]", "(x)"]
        .iter()
        .any(|mark| label.contains(mark));
    let unchecked = ["☐", "□", "⬜", "❌", "[ ]", "( )"]
        .iter()
        .any(|mark| label.contains(mark));
    (checked != unchecked).then(|| FlacButton {
        checked,
        callback_data: data.to_vec(),
    })
}

/// Production backend; every RPC has an explicit C03 deadline and errors are
/// reduced before reaching callers.
pub(crate) struct GrammersBotBackend {
    transport: TelegramTransport,
    cancel: CancellationToken,
}

impl GrammersBotBackend {
    pub(crate) fn new(transport: TelegramTransport, cancel: CancellationToken) -> Self {
        Self { transport, cancel }
    }

    fn deadline(&self) -> Result<OperationDeadline, BotError> {
        TelegramTransport::capture_deadline(self.cancel.clone(), None).map_err(BotError::from)
    }
}

impl BotBackend for GrammersBotBackend {
    fn resolve_bot<'a>(&'a self, username: &'a str) -> BotFuture<'a, CachedPeer> {
        Box::pin(async move {
            let request = functions::contacts::ResolveUsername {
                username: username.to_owned(),
                referer: None,
            };
            let resolved = self
                .transport
                .invoke(&request, self.deadline()?)
                .await
                .map_err(BotError::from)?;
            let grammers_tl_types::enums::contacts::ResolvedPeer::Peer(resolved) = resolved;
            match resolved.peer {
                Peer::User(user_peer) => resolved.users.iter().find_map(|user| match user {
                    User::User(user) if user.id == user_peer.user_id => Some(CachedPeer::User {
                        id: user.id,
                        access_hash: user.access_hash?,
                    }),
                    _ => None,
                }),
                _ => None,
            }
            .ok_or(BotError::Unavailable)
        })
    }

    fn send_settings<'a>(&'a self, peer: &'a InputPeer) -> BotFuture<'a, i32> {
        Box::pin(async move {
            // Use the prior high-water mark to accept only a bot-authored reply
            // created after this command, without trusting update ordering.
            let before = self.history(peer, 1, None).await?;
            let boundary = before
                .iter()
                .map(|reply| reply.message_id)
                .max()
                .unwrap_or(0);
            static RANDOM_ID: AtomicI64 = AtomicI64::new(0);
            let sequence = RANDOM_ID.fetch_add(1, Ordering::Relaxed);
            let timestamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_micros() as i64;
            let request = functions::messages::SendMessage {
                no_webpage: true,
                silent: false,
                background: false,
                clear_draft: false,
                noforwards: false,
                update_stickersets_order: false,
                invert_media: false,
                allow_paid_floodskip: false,
                peer: peer.clone(),
                reply_to: None,
                message: "/settings".to_owned(),
                random_id: timestamp ^ sequence,
                reply_markup: None,
                entities: None,
                schedule_date: None,
                schedule_repeat_period: None,
                send_as: None,
                quick_reply_shortcut: None,
                effect: None,
                allow_paid_stars: None,
                suggested_post: None,
                rich_message: None,
            };
            self.transport
                .invoke(&request, self.deadline()?)
                .await
                .map_err(BotError::from)?;
            Ok(boundary)
        })
    }

    fn recent_replies<'a>(
        &'a self,
        peer: &'a InputPeer,
        bot_id: i64,
        newer_than: i32,
        edited_message: Option<i32>,
    ) -> BotFuture<'a, Vec<BotReply>> {
        Box::pin(async move {
            Ok(self
                .history(peer, bot_id, edited_message)
                .await?
                .into_iter()
                .filter(|reply| {
                    reply.sender_id == bot_id
                        && reply.incoming
                        && (reply.message_id > newer_than
                            || edited_message == Some(reply.message_id))
                })
                .collect())
        })
    }

    fn click_flac<'a>(
        &'a self,
        peer: &'a InputPeer,
        message_id: i32,
        callback_data: &'a [u8],
    ) -> BotFuture<'a, ()> {
        Box::pin(async move {
            let request = functions::messages::GetBotCallbackAnswer {
                game: false,
                peer: peer.clone(),
                msg_id: message_id,
                data: Some(callback_data.to_vec()),
                password: None,
            };
            self.transport
                .invoke(&request, self.deadline()?)
                .await
                .map_err(BotError::from)?;
            Ok(())
        })
    }

    fn mute_and_archive<'a>(&'a self, peer: &'a InputPeer) -> BotFuture<'a, (bool, bool)> {
        Box::pin(async move {
            let notify = functions::account::UpdateNotifySettings {
                peer: types::InputNotifyPeer { peer: peer.clone() }.into(),
                settings: types::InputPeerNotifySettings {
                    show_previews: None,
                    silent: Some(true),
                    mute_until: Some(i32::MAX),
                    sound: None,
                    stories_muted: None,
                    stories_hide_sender: None,
                    stories_sound: None,
                }
                .into(),
            };
            let muted = self
                .transport
                .invoke(&notify, self.deadline()?)
                .await
                .map_err(BotError::from)?;
            let archive = functions::folders::EditPeerFolders {
                folder_peers: vec![
                    types::InputFolderPeer {
                        peer: peer.clone(),
                        folder_id: 1,
                    }
                    .into(),
                ],
            };
            self.transport
                .invoke(&archive, self.deadline()?)
                .await
                .map_err(BotError::from)?;
            Ok((muted, true))
        })
    }

    fn inline_results<'a>(
        &'a self,
        peer: &'a InputPeer,
        bot_id: i64,
        access_hash: i64,
        query: &'a str,
    ) -> BotFuture<'a, BotInlineResults> {
        Box::pin(async move {
            let request = functions::messages::GetInlineBotResults {
                bot: types::InputUser {
                    user_id: bot_id,
                    access_hash,
                }
                .into(),
                peer: peer.clone(),
                geo_point: None,
                query: query.to_owned(),
                offset: String::new(),
            };
            let response = self
                .transport
                .invoke(&request, self.deadline()?)
                .await
                .map_err(BotError::from)?;
            let grammers_tl_types::enums::messages::BotResults::Results(response) = response;
            let items = response
                .results
                .into_iter()
                .filter_map(|result| {
                    let grammers_tl_types::enums::BotInlineResult::BotInlineMediaResult(result) =
                        result
                    else {
                        return None;
                    };
                    let document = result.document.and_then(|document| match document {
                        grammers_tl_types::enums::Document::Document(document) => Some(document),
                        _ => None,
                    });
                    Some(BotInlineItem {
                        id: result.id,
                        document,
                        text: [
                            result.title.unwrap_or_default(),
                            result.description.unwrap_or_default(),
                        ]
                        .into_iter()
                        .filter(|text| !text.trim().is_empty())
                        .collect::<Vec<_>>()
                        .join(" "),
                    })
                })
                .collect();
            Ok(BotInlineResults {
                query_id: response.query_id,
                items,
            })
        })
    }

    fn send_inline_result<'a>(
        &'a self,
        peer: &'a InputPeer,
        query_id: i64,
        result_id: &'a str,
    ) -> BotFuture<'a, i32> {
        Box::pin(async move {
            let before = self.history(peer, 1, None).await?;
            let boundary = before
                .iter()
                .map(|reply| reply.message_id)
                .max()
                .unwrap_or(0);
            static RANDOM_ID: AtomicI64 = AtomicI64::new(1);
            let sequence = RANDOM_ID.fetch_add(1, Ordering::Relaxed);
            let timestamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_micros() as i64;
            let request = functions::messages::SendInlineBotResult {
                silent: false,
                background: false,
                clear_draft: false,
                hide_via: false,
                peer: peer.clone(),
                reply_to: None,
                random_id: timestamp ^ sequence,
                query_id,
                id: result_id.to_owned(),
                schedule_date: None,
                send_as: None,
                quick_reply_shortcut: None,
                allow_paid_stars: None,
            };
            self.transport
                .invoke(&request, self.deadline()?)
                .await
                .map_err(BotError::from)?;
            Ok(boundary)
        })
    }
}

impl GrammersBotBackend {
    async fn history(
        &self,
        peer: &InputPeer,
        _bot_id: i64,
        _edited_message: Option<i32>,
    ) -> Result<Vec<BotReply>, BotError> {
        let request = functions::messages::GetHistory {
            peer: peer.clone(),
            offset_id: 0,
            offset_date: 0,
            add_offset: 0,
            limit: 30,
            max_id: 0,
            min_id: 0,
            hash: 0,
        };
        let response = self
            .transport
            .invoke(&request, self.deadline()?)
            .await
            .map_err(BotError::from)?;
        let messages = match response {
            Messages::Messages(value) => value.messages,
            Messages::Slice(value) => value.messages,
            Messages::ChannelMessages(value) => value.messages,
            Messages::NotModified(_) => return Ok(Vec::new()),
        };
        Ok(messages
            .into_iter()
            .filter_map(|message| match message {
                Message::Message(message) => {
                    let sender_id = match message.from_id.as_ref() {
                        Some(Peer::User(user)) => user.user_id,
                        _ => return None,
                    };
                    let flac = message.reply_markup.as_ref().and_then(parse_flac_markup);
                    let document = match message.media {
                        Some(MessageMedia::Document(media)) => {
                            media.document.and_then(|document| match document {
                                grammers_tl_types::enums::Document::Document(document) => {
                                    Some(document)
                                }
                                _ => None,
                            })
                        }
                        _ => None,
                    };
                    Some(BotReply {
                        message_id: message.id,
                        sender_id,
                        incoming: !message.out,
                        text: message.message,
                        flac,
                        document,
                    })
                }
                _ => None,
            })
            .collect())
    }
}

fn parse_flac_markup(markup: &ReplyMarkup) -> Option<FlacButton> {
    let ReplyMarkup::ReplyInlineMarkup(markup) = markup else {
        return None;
    };
    markup.rows.iter().find_map(|row| {
        let grammers_tl_types::enums::KeyboardInlineButtonRow::Row(row) = row;
        row.buttons.iter().find_map(|button| {
            let grammers_tl_types::enums::KeyboardInlineButton::Button(button) = button;
            let grammers_tl_types::enums::InlineButtonType::Callback(callback) = &button.r#type
            else {
                return None;
            };
            flac_button(&button.text, &callback.data)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex as StdMutex;

    struct FakeBot {
        replies: StdMutex<Vec<BotReply>>,
        clicked: StdMutex<Vec<Vec<u8>>>,
        muted_archived: StdMutex<usize>,
        after_click: Option<BotReply>,
        inline: Option<BotInlineResults>,
        inline_sent: StdMutex<Vec<String>>,
    }

    impl BotBackend for FakeBot {
        fn resolve_bot<'a>(&'a self, _: &'a str) -> BotFuture<'a, CachedPeer> {
            Box::pin(async move {
                Ok(CachedPeer::User {
                    id: 22,
                    access_hash: 9,
                })
            })
        }

        fn send_settings<'a>(&'a self, _: &'a InputPeer) -> BotFuture<'a, i32> {
            Box::pin(async { Ok(10) })
        }

        fn recent_replies<'a>(
            &'a self,
            _: &'a InputPeer,
            _: i64,
            _: i32,
            edited_message: Option<i32>,
        ) -> BotFuture<'a, Vec<BotReply>> {
            Box::pin(async move {
                if let Some(reply) = &self.after_click {
                    if edited_message.is_some() {
                        return Ok(vec![reply.clone()]);
                    }
                }
                Ok(self.replies.lock().unwrap().clone())
            })
        }

        fn click_flac<'a>(
            &'a self,
            _: &'a InputPeer,
            _: i32,
            callback_data: &'a [u8],
        ) -> BotFuture<'a, ()> {
            Box::pin(async move {
                self.clicked.lock().unwrap().push(callback_data.to_vec());
                Ok(())
            })
        }

        fn mute_and_archive<'a>(&'a self, _: &'a InputPeer) -> BotFuture<'a, (bool, bool)> {
            Box::pin(async move {
                *self.muted_archived.lock().unwrap() += 1;
                Ok((true, true))
            })
        }

        fn inline_results<'a>(
            &'a self,
            _: &'a InputPeer,
            _: i64,
            _: i64,
            _: &'a str,
        ) -> BotFuture<'a, BotInlineResults> {
            Box::pin(async move { self.inline.clone().ok_or(BotError::Unavailable) })
        }

        fn send_inline_result<'a>(
            &'a self,
            _: &'a InputPeer,
            _: i64,
            result_id: &'a str,
        ) -> BotFuture<'a, i32> {
            Box::pin(async move {
                self.inline_sent.lock().unwrap().push(result_id.to_owned());
                Ok(10)
            })
        }
    }

    fn reply(id: i32, checked: bool) -> BotReply {
        BotReply {
            message_id: id,
            sender_id: 22,
            incoming: true,
            text: String::new(),
            flac: Some(FlacButton {
                checked,
                callback_data: b"flac-action".to_vec(),
            }),
            document: None,
        }
    }

    fn flac_document() -> types::Document {
        types::Document {
            id: 700,
            access_hash: 701,
            file_reference: vec![1, 2],
            date: 1,
            mime_type: "audio/flac".into(),
            size: 2_000_000,
            thumbs: None,
            video_thumbs: None,
            dc_id: 2,
            attributes: vec![
                grammers_tl_types::enums::DocumentAttribute::Filename(
                    types::DocumentAttributeFilename {
                        file_name: "Meaningful Title.flac".into(),
                    },
                ),
                grammers_tl_types::enums::DocumentAttribute::Audio(types::DocumentAttributeAudio {
                    voice: false,
                    duration: 180,
                    title: Some("Meaningful Title".into()),
                    performer: Some("The Artist".into()),
                    waveform: None,
                }),
            ],
        }
    }

    fn db() -> Db {
        Db::in_memory().unwrap()
    }

    #[test]
    fn telegram_bot_request_url_isrc_inline() {
        let spotify = Track {
            key: "spotify:5XuU9htN358NTMCcqRvfDV".into(),
            artist: "The Artist".into(),
            title: "Meaningful Title".into(),
            isrc: Some("USABC1234567".into()),
            ..Default::default()
        };
        assert_eq!(
            canonical_track_url(&spotify).as_deref(),
            Some("https://open.spotify.com/track/5XuU9htN358NTMCcqRvfDV")
        );
        assert_eq!(
            inline_track_query(&spotify).as_deref(),
            Some(".trk The Artist Meaningful Title")
        );
        assert_eq!(
            valid_canonical_url("https://www.deezer.com/track/123?utm_source=x").as_deref(),
            Some("https://www.deezer.com/track/123")
        );
        assert_eq!(valid_canonical_url("https://evil.example/track/123"), None);
        assert_eq!(
            canonical_track_url(&Track {
                key: "other:123".into(),
                ..Default::default()
            }),
            None
        );
        let db = db();
        assert!(cache::store_deezer_id_for_isrc(&db, "us-abc-12-34567", 449, 1000).unwrap());
        assert_eq!(
            cache::load_deezer_id_for_isrc(&db, "USABC1234567", 1001).unwrap(),
            Some(449)
        );
        assert_eq!(
            cache::load_deezer_id_for_isrc(&db, "USABC1234567", 1000 + cache::ISRC_TTL_SECONDS)
                .unwrap(),
            None
        );
    }

    #[tokio::test]
    async fn telegram_bot_request_rate_and_reply_isolation() {
        let cancel = CancellationToken::new();
        let now = tokio::time::Instant::now();
        {
            let mut times = account_request_times().lock().await;
            times.insert(771, now);
            times.insert(772, now - REQUEST_SEND_INTERVAL);
        }
        let wait_771 = {
            let times = account_request_times().lock().await;
            REQUEST_SEND_INTERVAL
                .saturating_sub(tokio::time::Instant::now().duration_since(times[&771]))
        };
        let wait_772 = {
            let times = account_request_times().lock().await;
            REQUEST_SEND_INTERVAL
                .saturating_sub(tokio::time::Instant::now().duration_since(times[&772]))
        };
        assert!(wait_771 > Duration::from_secs(3));
        assert!(wait_772.is_zero());
        assert!(reply_is_correlated(&reply(11, false), 22, 10));
        assert!(!reply_is_correlated(&reply(10, false), 22, 10));
        let mut stale = reply(12, false);
        stale.sender_id = 23;
        assert!(!reply_is_correlated(&stale, 22, 10));
        account_request_times().lock().await.remove(&771);
        account_request_times().lock().await.remove(&772);
        assert!(!cancel.is_cancelled());

        let db = db();
        let account_id = 781;
        cache::store_bot_flac_configured(&db, account_id, true, 1000).unwrap();
        cache::store_peer(
            &db,
            account_id,
            PeerVisibility::Public,
            BOT_USERNAME,
            &CachedPeer::User {
                id: 22,
                access_hash: 9,
            },
            1000,
        )
        .unwrap();
        let document = flac_document();
        let mut bot = fake(
            BotReply {
                document: Some(document.clone()),
                ..reply(11, false)
            },
            None,
        );
        let mut stale_document = flac_document();
        stale_document.id = 699;
        bot.replies.lock().unwrap().push(BotReply {
            document: Some(stale_document),
            ..reply(9, false)
        });
        bot.inline = Some(BotInlineResults {
            query_id: 55,
            items: vec![BotInlineItem {
                id: "flac-result".into(),
                document: Some(document),
                text: String::new(),
            }],
        });
        let track = Track {
            key: "spotify:5XuU9htN358NTMCcqRvfDV".into(),
            artist: "The Artist".into(),
            title: "Meaningful Title".into(),
            ..Default::default()
        };
        match request_track(
            &bot,
            &db,
            account_id,
            1000,
            &track,
            false,
            false,
            CancellationToken::new(),
        )
        .await
        {
            BotTrackOutcome::Candidate(sourced) => {
                assert_eq!(sourced.candidate.mime_type, "audio/flac");
                assert_eq!(sourced.candidate.message_id, 11);
                assert_eq!(sourced.source_peer_key, "bot");
            }
            other => panic!("expected correlated FLAC candidate, got {other:?}"),
        }
        assert_eq!(*bot.inline_sent.lock().unwrap(), vec!["flac-result"]);
        account_request_times().lock().await.remove(&account_id);
    }

    #[tokio::test]
    async fn telegram_bot_request_gate_vs_hard_miss() {
        let db = db();
        let account_id = 791;
        let track = Track {
            key: "deezer:123".into(),
            artist: "Artist".into(),
            title: "Title".into(),
            ..Default::default()
        };
        cache::record_telegram_hard_miss(&db, &track.key, account_id, 1000).unwrap();
        assert!(cache::telegram_hard_miss(&db, &track.key, account_id, 1001, false).unwrap());
        assert!(!cache::telegram_hard_miss(&db, &track.key, account_id + 1, 1001, false).unwrap());
        let mut bot = fake(reply(1, false), None);
        bot.inline = Some(BotInlineResults {
            query_id: 1,
            items: Vec::new(),
        });
        let result = request_track(
            &bot,
            &db,
            account_id,
            1001,
            &track,
            true,
            false,
            CancellationToken::new(),
        )
        .await;
        assert!(matches!(result, BotTrackOutcome::SkippedHardMiss));
        assert!(bot.inline_sent.lock().unwrap().is_empty());

        let session = account_id.to_string();
        crate::pool_breaker::open_telegram_bot_gate(account_id, &session);
        assert!(matches!(
            request_track(
                &bot,
                &db,
                account_id,
                1001,
                &track,
                true,
                true,
                CancellationToken::new(),
            )
            .await,
            BotTrackOutcome::UserActionRequired { .. }
        ));
        account_request_times().lock().await.remove(&account_id);

        for (miss_account, definitive_empty, expected_hard_miss) in
            [(792, false, false), (793, true, true)]
        {
            cache::store_bot_flac_configured(&db, miss_account, true, 1000).unwrap();
            cache::store_peer(
                &db,
                miss_account,
                PeerVisibility::Public,
                BOT_USERNAME,
                &CachedPeer::User {
                    id: 22,
                    access_hash: 9,
                },
                1000,
            )
            .unwrap();
            let mut unavailable = fake(
                BotReply {
                    text: "track not found".into(),
                    ..reply(20, false)
                },
                None,
            );
            unavailable.inline = Some(BotInlineResults {
                query_id: miss_account,
                items: vec![BotInlineItem {
                    id: "unavailable".into(),
                    document: None,
                    text: "track not found".into(),
                }],
            });
            let outcome = request_track(
                &unavailable,
                &db,
                miss_account,
                1001,
                &track,
                definitive_empty,
                false,
                CancellationToken::new(),
            )
            .await;
            assert_eq!(
                matches!(outcome, BotTrackOutcome::HardMiss),
                expected_hard_miss
            );
            assert_eq!(
                cache::telegram_hard_miss(&db, &track.key, miss_account, 1001, false).unwrap(),
                expected_hard_miss
            );
            account_request_times().lock().await.remove(&miss_account);
        }
    }

    fn fake(initial: BotReply, after_click: Option<BotReply>) -> FakeBot {
        FakeBot {
            replies: StdMutex::new(vec![initial.clone()]),
            clicked: StdMutex::new(Vec::new()),
            muted_archived: StdMutex::new(0),
            after_click,
            inline: None,
            inline_sent: StdMutex::new(Vec::new()),
        }
    }

    #[tokio::test]
    async fn telegram_bot_setup_selects_flac_once() {
        let db = db();
        let backend = fake(reply(11, false), Some(reply(11, true)));
        let result = configure_bot(&backend, &db, 101, 1000, false, CancellationToken::new()).await;
        assert_eq!(
            result,
            BotSetupOutcome::Configured {
                muted: true,
                archived: true
            }
        );
        assert_eq!(
            *backend.clicked.lock().unwrap(),
            vec![b"flac-action".to_vec()]
        );
        assert_eq!(*backend.muted_archived.lock().unwrap(), 1);
        assert_eq!(
            cache::load_bot_flac_configured(&db, 101, 1000).unwrap(),
            Some(true)
        );
        assert_eq!(
            cache::load_peer(&db, 101, PeerVisibility::Public, BOT_USERNAME, 1000).unwrap(),
            Some(CachedPeer::User {
                id: 22,
                access_hash: 9
            })
        );
    }

    #[tokio::test]
    async fn telegram_bot_setup_already_checked() {
        let db = db();
        let backend = fake(reply(11, true), None);
        let result = configure_bot(&backend, &db, 102, 1000, false, CancellationToken::new()).await;
        assert_eq!(
            result,
            BotSetupOutcome::Configured {
                muted: true,
                archived: true
            }
        );
        assert!(backend.clicked.lock().unwrap().is_empty());
        assert_eq!(
            cache::load_bot_flac_configured(&db, 102, 1000).unwrap(),
            Some(true)
        );
    }

    #[tokio::test]
    async fn telegram_bot_setup_unconfirmed_not_cached() {
        let db = db();
        let backend = fake(reply(11, false), None);
        let result = configure_bot(&backend, &db, 103, 1000, false, CancellationToken::new()).await;
        assert_eq!(result, BotSetupOutcome::Unconfirmed);
        assert_eq!(backend.clicked.lock().unwrap().len(), 1);
        assert_eq!(
            cache::load_bot_flac_configured(&db, 103, 1000).unwrap(),
            None
        );
    }
}
