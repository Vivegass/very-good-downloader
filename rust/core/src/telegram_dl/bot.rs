//! Account-scoped setup for the internal FLAC bot.
//!
//! The account exchange lock is also the serialization point for later bot
//! searches: do not interleave commands and callback responses in one DM.

mod catalog;

use std::{
    collections::HashMap,
    future::Future,
    pin::Pin,
    sync::{
        atomic::{AtomicI64, Ordering},
        Arc, OnceLock,
    },
    time::Duration,
};

use grammers_tl_types::{
    enums::{messages::Messages, InputPeer, Message, MessageMedia, Peer, ReplyMarkup, User},
    functions, types,
};
use serde_json::Value;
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
const INLINE_BOT_USERNAME: &str = "deezloadapp";
const REQUEST_SEND_INTERVAL: Duration = Duration::from_millis(3500);
const MAX_TRACK_REPLY_CHECKS: usize = 26;
const TRACK_REPLY_PAUSE: Duration = Duration::from_secs(1);
const MAX_SETUP_CHECKS: usize = 12;
const SETUP_CHECK_PAUSE: Duration = Duration::from_millis(500);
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
async fn pace_request_send(
    account_id: i64,
    cancel: &CancellationToken,
    deadline: Option<&OperationDeadline>,
) -> Result<(), BotError> {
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
    } else if let Some(deadline) = deadline {
        let remaining = deadline.remaining().map_err(BotError::from)?;
        tokio::select! {
            biased;
            _ = cancel.cancelled() => return Err(BotError::Cancelled),
            result = tokio::time::timeout(remaining, tokio::time::sleep(wait)) => {
                result.map_err(|_| BotError::Timeout)?;
            }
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
    if let Some(id) = raw.strip_prefix("spotify:track:") {
        return valid_canonical_url(&format!("https://open.spotify.com/track/{id}"));
    }
    let parsed = url::Url::parse(raw).ok()?;
    if parsed.scheme() != "https" || parsed.username() != "" || parsed.password().is_some() {
        return None;
    }
    if parsed.port().is_some() {
        return None;
    }
    let mut segments: Vec<_> = parsed.path_segments()?.collect();
    if segments.last() == Some(&"") {
        segments.pop();
    }
    if let [locale, "track", _] = segments.as_slice() {
        let locale = locale.strip_prefix("intl-").unwrap_or(locale);
        if locale.len() == 2 && locale.bytes().all(|b| b.is_ascii_alphabetic()) {
            segments.remove(0);
        }
    }
    match (parsed.host_str()?, segments.as_slice()) {
        ("open.spotify.com", ["track", id])
            if id.len() == 22 && id.bytes().all(|byte| byte.is_ascii_alphanumeric()) =>
        {
            Some(format!("https://open.spotify.com/track/{id}"))
        }
        ("www.deezer.com" | "deezer.com", ["track", id])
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
    account_exchange_lock_inner(account_id, cancel, None).await
}

async fn account_exchange_lock_until(
    account_id: i64,
    cancel: &CancellationToken,
    deadline: &OperationDeadline,
) -> Result<OwnedMutexGuard<()>, BotError> {
    account_exchange_lock_inner(account_id, cancel, Some(deadline)).await
}

async fn account_exchange_lock_inner(
    account_id: i64,
    cancel: &CancellationToken,
    deadline: Option<&OperationDeadline>,
) -> Result<OwnedMutexGuard<()>, BotError> {
    let lock = {
        let mut locks = account_locks().lock().await;
        locks
            .entry(account_id)
            .or_insert_with(|| Arc::new(Mutex::new(())))
            .clone()
    };
    if let Some(deadline) = deadline {
        let remaining = deadline.remaining().map_err(BotError::from)?;
        tokio::select! {
            biased;
            _ = cancel.cancelled() => Err(BotError::Cancelled),
            guard = tokio::time::timeout(remaining, lock.lock_owned()) => {
                guard.map_err(|_| BotError::Timeout)
            }
        }
    } else {
        tokio::select! {
            biased;
            _ = cancel.cancelled() => Err(BotError::Cancelled),
            guard = tokio::time::timeout(EXCHANGE_LOCK_TIMEOUT, lock.lock_owned()) => {
                guard.map_err(|_| BotError::Timeout)
            }
        }
    }
}

pub(crate) type BotFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T, BotError>> + Send + 'a>>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum BotError {
    Cancelled,
    Timeout,
    ConnectionLost,
    ReviewRequired,
    FloodWait { seconds: u32 },
    Cache,
    Rpc { name: String },
    Unavailable,
}

impl std::fmt::Display for BotError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cancelled => f.write_str(crate::i18n::tr(
                "запрос к боту telegram отменён",
                "telegram bot request cancelled",
            )),
            Self::Timeout => f.write_str(crate::i18n::tr(
                "бот telegram не ответил вовремя",
                "telegram bot request timed out",
            )),
            Self::ConnectionLost => f.write_str(crate::i18n::tr(
                "соединение с ботом telegram потеряно",
                "telegram bot connection lost",
            )),
            Self::ReviewRequired => crate::downloader::DlError::ReviewRequired.fmt(f),
            Self::FloodWait { seconds: 0 } => crate::downloader::DlError::Deferred { retry_after: None }.fmt(f),
            Self::FloodWait { seconds } => f.write_str(&crate::tr_format!(
                "telegram просит подождать {seconds} с",
                "telegram asks to wait {seconds}s"
            )),
            Self::Cache => f.write_str(crate::i18n::tr(
                "ошибка кэша бота telegram",
                "telegram bot cache error",
            )),
            Self::Rpc { .. } => f.write_str(crate::i18n::tr(
                "ошибка запроса к боту telegram",
                "telegram bot rpc error",
            )),
            Self::Unavailable => f.write_str(crate::i18n::tr(
                "бот telegram недоступен",
                "telegram bot unavailable",
            )),
        }
    }
}

impl std::error::Error for BotError {}

impl From<TelegramTransportError> for BotError {
    fn from(error: TelegramTransportError) -> Self {
        match error {
            TelegramTransportError::Cancelled => Self::Cancelled,
            TelegramTransportError::Timeout => Self::Timeout,
            TelegramTransportError::ConnectionLost => Self::ConnectionLost,
            TelegramTransportError::ReviewRequired => Self::ReviewRequired,
            TelegramTransportError::FloodWait { seconds } => Self::FloodWait { seconds },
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
    pub(crate) reply_to: Option<i32>,
    pub(crate) incoming: bool,
    pub(crate) text: String,
    pub(crate) flac: Option<FlacButton>,
    pub(crate) audio_quality: Option<Vec<u8>>,
    pub(crate) document: Option<types::Document>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FlacButton {
    pub(crate) checked: bool,
    pub(crate) callback_data: Vec<u8>,
}

pub(crate) trait BotBackend: Send + Sync {
    fn confirmed(&self, _track: &Track) {}
    fn note(&self, _message: &'static str) {}
    fn alternative<'a>(&'a self, _track: &'a Track, _deadline: &'a OperationDeadline) -> BotFuture<'a, Option<Track>> {
        Box::pin(async { Ok(None) })
    }

    fn search_deezer<'a>(
        &'a self,
        query: &'a str,
        cancel: &'a CancellationToken,
    ) -> BotFuture<'a, Option<Value>>;
    fn resolve_bot<'a>(&'a self, username: &'a str) -> BotFuture<'a, CachedPeer>;
    fn send_settings<'a>(&'a self, peer: &'a InputPeer) -> BotFuture<'a, i32>;
    fn send_track_link<'a>(&'a self, peer: &'a InputPeer, url: &'a str) -> BotFuture<'a, i32>;
    fn recent_replies<'a>(
        &'a self,
        peer: &'a InputPeer,
        bot_id: i64,
        newer_than: i32,
        edited_message: Option<i32>,
    ) -> BotFuture<'a, Vec<BotReply>>;
    fn click_setting<'a>(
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
    Unconfirmed(&'static str),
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
    let deadline = match TelegramTransport::capture_deadline(cancel.clone(), None) {
        Ok(deadline) => deadline,
        Err(error) => return BotTrackOutcome::Error(error.into()),
    };
    request_track_until(
        backend,
        db,
        account_id,
        now_seconds,
        track,
        channel_definitive_empty,
        force,
        cancel,
        deadline,
    )
    .await
}

pub(crate) async fn request_track_until(
    backend: &dyn BotBackend,
    db: &Db,
    account_id: i64,
    now_seconds: i64,
    track: &Track,
    channel_definitive_empty: bool,
    force: bool,
    cancel: CancellationToken,
    deadline: OperationDeadline,
) -> BotTrackOutcome {
    let gate_session = account_id.to_string();
    if crate::pool_breaker::telegram_bot_gate_is_open(account_id, &gate_session) {
        return user_action_outcome();
    }
    if !force {
        match cache::telegram_hard_miss(db, &track.key, account_id, now_seconds, false) {
            Ok(true) => return BotTrackOutcome::SkippedHardMiss,
            Ok(false) => {}
            Err(_) => return BotTrackOutcome::Error(BotError::Cache),
        }
    }
    match cache::load_bot_flac_configured(db, account_id, now_seconds) {
        Ok(Some(true)) => {}
        Ok(_) => {
            match configure_bot_inner(
                backend,
                db,
                account_id,
                now_seconds,
                false,
                cancel.clone(),
                Some(&deadline),
            )
            .await
            {
                BotSetupOutcome::Configured { .. } | BotSetupOutcome::AlreadyConfigured => {}
                BotSetupOutcome::UserActionRequired => return user_action_outcome(),
                BotSetupOutcome::Error(error) => return BotTrackOutcome::Error(error),
                BotSetupOutcome::NeedsStart | BotSetupOutcome::Unconfirmed => {
                    return BotTrackOutcome::Unconfirmed(crate::i18n::tr(
                        "бот не подтвердил настройку flac",
                        "bot did not confirm flac setup",
                    ))
                }
            }
        }
        Err(_) => return BotTrackOutcome::Error(BotError::Cache),
    }
    let mut confirmed = track.clone();
    if let Some(id) = track
        .key
        .strip_prefix("isrc:")
        .and_then(cache::normalize_isrc)
    {
        confirmed.isrc.get_or_insert(id);
    }
    let mut track_url = canonical_track_url(track);
    if track_url.is_some() {
        backend.note(
            if track_url
                .as_deref()
                .is_some_and(|u| u.contains("open.spotify.com"))
            {
                crate::i18n::tr("spotify: ссылка на трек", "spotify: track link")
            } else {
                crate::i18n::tr("deezer: ссылка на трек", "deezer: track link")
            },
        );
    }
    if track_url.is_none() {
        match resolve_deezer_isrc(db, &confirmed, now_seconds, &cancel, &deadline).await {
            Ok(Some(id)) => {
                backend.note(crate::i18n::tr(
                    "deezer: совпадение по isrc",
                    "deezer: isrc match",
                ));
                track_url = Some(format!("https://www.deezer.com/track/{id}"));
            }
            Ok(None) => {}
            Err(error) => return BotTrackOutcome::Error(error),
        }
    }
    let (inferred_url, catalog_incomplete) = if track_url.is_none() {
        match resolve_deezer_search(backend, &confirmed, &cancel, &deadline).await {
            Ok(CatalogSearch::Found(id)) => {
                (Some(format!("https://www.deezer.com/track/{id}")), false)
            }
            Ok(CatalogSearch::NoMatch) => (None, false),
            Ok(CatalogSearch::Incomplete) => (None, true),
            Err(error) => return BotTrackOutcome::Error(error),
        }
    } else {
        (None, false)
    };
    let mut inferred_url = inferred_url;
    let mut checked_alternative = false;
    if track_url.is_none() && inferred_url.is_none() {
        checked_alternative = true;
        backend.note(if catalog_incomplete {
            crate::i18n::tr(
                "deezer: ответ неполный или неоднозначный",
                "deezer: incomplete or ambiguous result",
            )
        } else {
            crate::i18n::tr("deezer: совпадение не найдено", "deezer: no match")
        });
        match backend.alternative(track, &deadline).await {
            Ok(Some(hit)) => {
                inferred_url = canonical_track_url(&hit);
                confirmed.duration = confirmed.duration.or(hit.duration);
                confirmed.isrc = confirmed.isrc.or(hit.isrc);
            }
            Ok(None) => {}
            Err(error) => return BotTrackOutcome::Error(error),
        }
    } else if inferred_url.is_some() {
        backend.note(crate::i18n::tr(
            "deezer: совпадение по метаданным",
            "deezer: metadata match",
        ));
    }
    let _exchange = match account_exchange_lock_until(account_id, &cancel, &deadline).await {
        Ok(guard) => guard,
        Err(error) => return BotTrackOutcome::Error(error),
    };
    if cancel.is_cancelled() {
        return BotTrackOutcome::Error(BotError::Cancelled);
    }
    if crate::pool_breaker::telegram_bot_gate_is_open(account_id, &gate_session) {
        return user_action_outcome();
    }
    if !force {
        match cache::telegram_hard_miss(db, &track.key, account_id, now_seconds, false) {
            Ok(true) => return BotTrackOutcome::SkippedHardMiss,
            Ok(false) => {}
            Err(_) => return BotTrackOutcome::Error(BotError::Cache),
        }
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
    let exchange = async |url: Option<&str>, track: &Track| {
        exchange_track(
            backend,
            db,
            account_id,
            now_seconds,
            track,
            &peer,
            url,
            &cancel,
            &deadline,
        )
        .await
    };
    let first = track_url.as_deref().or(inferred_url.as_deref());
    if first.is_none() {
        backend.note(crate::i18n::tr(
            "поиск inline с проверкой записи",
            "inline search with recording verification",
        ));
    }
    let mut outcome = exchange(first, &confirmed).await;
    if !checked_alternative
        && first.is_some_and(|url| url.contains("deezer.com"))
        && matches!(outcome, BotTrackOutcome::HardMiss)
    {
        backend.note(crate::i18n::tr(
            "deezer: бот не нашёл запись",
            "deezer: bot could not find recording",
        ));
        match backend.alternative(track, &deadline).await {
            Ok(Some(hit)) => {
                confirmed.duration = confirmed.duration.or(hit.duration);
                let url = canonical_track_url(&hit);
                confirmed.isrc = confirmed.isrc.or(hit.isrc);
                outcome = exchange(url.as_deref(), &confirmed).await;
                inferred_url = url;
            }
            Ok(None) => {}
            Err(error) => return BotTrackOutcome::Error(error),
        }
    }
    if inferred_url.is_some()
        && matches!(
            outcome,
            BotTrackOutcome::Inconclusive
                | BotTrackOutcome::Unconfirmed(_)
                | BotTrackOutcome::HardMiss
        )
    {
        let previous = outcome;
        outcome = exchange(None, &confirmed).await;
        if !matches!(previous, BotTrackOutcome::HardMiss)
            && matches!(
                outcome,
                BotTrackOutcome::HardMiss | BotTrackOutcome::Inconclusive
            )
        {
            outcome = previous;
        }
    }
    if matches!(outcome, BotTrackOutcome::Candidate(_)) {
        backend.confirmed(&confirmed);
    }
    if matches!(outcome, BotTrackOutcome::HardMiss) {
        if catalog_incomplete {
            return BotTrackOutcome::Inconclusive;
        }
        if !channel_definitive_empty {
            return BotTrackOutcome::Unconfirmed(crate::i18n::tr(
                "бот сообщил, что трек недоступен",
                "bot reported track unavailable",
            ));
        }
        if cache::record_telegram_hard_miss(db, &track.key, account_id, now_seconds).is_err() {
            return BotTrackOutcome::Error(BotError::Cache);
        }
    }
    outcome
}

async fn exchange_track(
    backend: &dyn BotBackend,
    db: &Db,
    account_id: i64,
    now_seconds: i64,
    track: &Track,
    peer: &CachedPeer,
    track_url: Option<&str>,
    cancel: &CancellationToken,
    deadline: &OperationDeadline,
) -> BotTrackOutcome {
    let CachedPeer::User { id: bot_id, .. } = *peer else {
        return BotTrackOutcome::Error(BotError::Unavailable);
    };
    let input_peer = peer.input_peer();
    let (boundary, expected_document) = if let Some(url) = track_url {
        if let Err(error) = pace_request_send(account_id, cancel, Some(deadline)).await {
            return BotTrackOutcome::Error(error);
        }
        match backend.send_track_link(&input_peer, url).await {
            Ok(boundary) => (boundary, None),
            Err(error) => return BotTrackOutcome::Error(error),
        }
    } else {
        let Some(query) = inline_track_query(track) else {
            return BotTrackOutcome::Inconclusive;
        };
        let inline_peer = match cache::load_peer(
            db,
            account_id,
            PeerVisibility::Public,
            INLINE_BOT_USERNAME,
            now_seconds,
        ) {
            Ok(Some(peer)) => peer,
            Ok(None) => match backend.resolve_bot(INLINE_BOT_USERNAME).await {
                Ok(peer) => {
                    if cache::store_peer(
                        db,
                        account_id,
                        PeerVisibility::Public,
                        INLINE_BOT_USERNAME,
                        &peer,
                        now_seconds,
                    )
                    .is_err()
                    {
                        return BotTrackOutcome::Error(BotError::Cache);
                    }
                    peer
                }
                Err(error) => return BotTrackOutcome::Error(error),
            },
            Err(_) => return BotTrackOutcome::Error(BotError::Cache),
        };
        let CachedPeer::User {
            id: inline_id,
            access_hash,
        } = inline_peer
        else {
            return BotTrackOutcome::Error(BotError::Unavailable);
        };
        if let Err(error) = pace_request_send(account_id, cancel, Some(deadline)).await {
            return BotTrackOutcome::Error(error);
        }
        let results = match backend
            .inline_results(&input_peer, inline_id, access_hash, &query)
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
                    crate::pool_breaker::open_telegram_bot_gate(
                        account_id,
                        &account_id.to_string(),
                    );
                    return user_action_outcome();
                }
                TextState::NeedsStart => return BotTrackOutcome::Inconclusive,
                TextState::Ordinary => explicit_miss |= is_explicit_unavailable(&item.text),
            }
        }
        let matched = results.items.into_iter().find_map(|item| {
            let document = item.document?;
            let candidate = bot_document(0, &document, track, None).ok()?;
            Some((item.id, candidate))
        });
        let Some((result_id, inline_candidate)) = matched else {
            return if explicit_miss {
                BotTrackOutcome::HardMiss
            } else {
                BotTrackOutcome::Inconclusive
            };
        };

        if let Err(error) = pace_request_send(account_id, cancel, Some(deadline)).await {
            return BotTrackOutcome::Error(error);
        }
        match backend
            .send_inline_result(&input_peer, query_id, &result_id)
            .await
        {
            Ok(boundary) => (boundary, Some(inline_candidate.document_id)),
            Err(error) => return BotTrackOutcome::Error(error),
        }
    };
    let mut cards = std::collections::BTreeMap::new();
    let mut reason = None;
    let mut answered = false;
    let mut checks = MAX_TRACK_REPLY_CHECKS;
    for check in 0..(2 * MAX_TRACK_REPLY_CHECKS) {
        if cancel.is_cancelled() {
            return BotTrackOutcome::Error(BotError::Cancelled);
        }
        let mut replies = match backend
            .recent_replies(&input_peer, bot_id, boundary, None)
            .await
        {
            Ok(replies) => replies,
            Err(error) => return BotTrackOutcome::Error(error),
        };
        replies.retain(|r| reply_is_correlated(r, bot_id, boundary));
        replies.sort_by_key(|r| r.message_id);
        let mut unavailable = false;
        for reply in replies {
            let parent = reply.reply_to.unwrap_or(boundary);
            if parent != boundary && (!cards.contains_key(&parent) || parent >= reply.message_id) {
                continue;
            }
            answered = true;
            if let Some((title, artist)) = caption(&reply.text) {
                let fresh = cards
                    .insert(reply.message_id, (title.to_owned(), artist.to_owned()))
                    .is_none();
                if !same_recording(track, title, artist, None) {
                    reason = Some(crate::i18n::tr(
                        "другая запись, версия или длительность",
                        "different recording, version or duration",
                    ));
                } else if fresh {
                    // Give a late cover a full attachment window, bounded by the step deadline.
                    checks = (check + 1 + MAX_TRACK_REPLY_CHECKS).min(2 * MAX_TRACK_REPLY_CHECKS);
                }
                if reply.document.is_none() {
                    continue;
                }
            }
            if let Some(document) = reply.document {
                if expected_document.is_some_and(|id| document.id != id) {
                    reason = Some(crate::i18n::tr(
                        "другое вложение inline",
                        "different inline attachment",
                    ));
                    continue;
                }
                let card = if parent != boundary {
                    cards.get(&parent)
                } else if reply.reply_to.is_some() {
                    cards.get(&reply.message_id)
                } else {
                    cards.range(..=reply.message_id).next_back().map(|(_, c)| c)
                };
                match bot_document(
                    reply.message_id,
                    &document,
                    track,
                    card.map(|(t, a)| (t.as_str(), a.as_str())),
                ) {
                    Ok(candidate) => {
                        return BotTrackOutcome::Candidate(SourcedCandidate {
                            candidate,
                            source_peer: input_peer,
                            source_peer_key: "bot".to_owned(),
                        })
                    }
                    Err(why) => reason = Some(why),
                }
                continue;
            }
            match classify_text(&reply.text) {
                TextState::UserAction => {
                    crate::pool_breaker::open_telegram_bot_gate(
                        account_id,
                        &account_id.to_string(),
                    );
                    return user_action_outcome();
                }
                TextState::NeedsStart => {
                    return BotTrackOutcome::Unconfirmed(crate::i18n::tr(
                        "бот требует /start",
                        "bot requires /start",
                    ))
                }
                TextState::Ordinary => {
                    // A standalone negative may belong to a delayed previous job.
                    // Give any matching attachment the rest of the response window.
                    unavailable |= is_explicit_unavailable(&reply.text)
                        && (reply.reply_to == Some(boundary) || check + 1 >= checks);
                }
            }
        }
        if unavailable && cards.is_empty() && reason.is_none() {
            return BotTrackOutcome::HardMiss;
        }
        if check + 1 >= checks {
            break;
        }
        let remaining = match deadline.remaining() {
            Ok(remaining) => remaining,
            Err(error) => return BotTrackOutcome::Error(error.into()),
        };
        tokio::select! {
            biased;
            _ = cancel.cancelled() => return BotTrackOutcome::Error(BotError::Cancelled),
            result = tokio::time::timeout(remaining, tokio::time::sleep(TRACK_REPLY_PAUSE)) => {
                if result.is_err() { return BotTrackOutcome::Error(BotError::Timeout); }
            }
        }
    }
    unanswered_track(answered, reason)
}

fn unanswered_track(answered: bool, reason: Option<&'static str>) -> BotTrackOutcome {
    BotTrackOutcome::Unconfirmed(reason.unwrap_or_else(|| {
        if answered {
            crate::i18n::tr(
                "ответ получен, время ожидания аудиовложения истекло",
                "reply received, audio attachment timed out",
            )
        } else {
            crate::i18n::tr("нет ответа на запрос трека", "no reply to track request")
        }
    }))
}

// Telegram often delivers the cover caption and audio as separate messages.
// Keep version words, even inside brackets. Only move explicit guest credits.
fn recording(title: &str, artist: &str) -> (String, String) {
    let title = catalog_name(title);
    let artist = catalog_name(artist);
    let mut credits = artist
        .split_whitespace()
        .filter(|w| !matches!(*w, "feat" | "ft" | "featuring"))
        .collect::<Vec<_>>()
        .join(" ");
    for marker in [" feat ", " ft ", " featuring "] {
        if let Some((base, guest)) = title.split_once(marker) {
            if credits != guest && !credits.ends_with(&format!(" {guest}")) {
                credits.push(' ');
                credits.push_str(guest);
            }
            return (base.to_owned(), credits);
        }
    }
    (title, credits)
}

pub(crate) fn same_isrc(a: &str, b: &str) -> bool {
    cache::normalize_isrc(a).zip(cache::normalize_isrc(b)).is_some_and(|(x,y)| x == y)
}

pub(crate) fn same_recording(
    want: &Track,
    title: &str,
    artist: &str,
    duration: impl Into<Option<f64>>,
) -> bool {
    let expected = recording(&want.title, &want.artist);
    !expected.0.is_empty()
        && !expected.1.is_empty()
        && expected == recording(title, artist)
        && want
            .duration
            .zip(duration.into())
            .is_none_or(|(d, actual)| d <= 0.0 || (d - actual).abs() <= 3.0)
}

fn caption(text: &str) -> Option<(&str, &str)> {
    let field = |key: &str| {
        text.lines().find_map(|line| {
            let (label, value) = line.split_once(':')?;
            (label
                .trim_matches(|c: char| !c.is_alphanumeric())
                .eq_ignore_ascii_case(key)
                && !value.trim().is_empty())
            .then_some(value.trim())
        })
    };
    Some((field("Track")?, field("Artist")?))
}

fn bot_document(
    id: i32,
    document: &types::Document,
    track: &Track,
    card: Option<(&str, &str)>,
) -> Result<candidate::TgCandidate, &'static str> {
    use crate::i18n::tr;
    use candidate::CandidateReject::*;
    let mut file = candidate::bot_candidate(id, document).map_err(|why| match why {
        MissingDuration | MissingSize => tr(
            "нет длительности или размера вложения",
            "missing attachment duration or size",
        ),
        _ => tr(
            "неподходящий формат вложения для flac",
            "unsuitable attachment format for flac",
        ),
    })?;
    if file.extension != "flac" {
        return Err(tr(
            "ожидался flac, получен другой формат",
            "expected flac, received another format",
        ));
    }
    let duration = (file.duration != 0).then_some(f64::from(file.duration));
    let wrong = tr(
        "другая запись, версия или длительность",
        "different recording, version or duration",
    );
    if let Some((title, artist)) = card {
        if !same_recording(track, title, artist, duration) {
            return Err(wrong);
        }
        if file.title.is_empty() || file.duration == 0 {
            file.title = title.into();
        }
        if file.performer.is_empty() || file.duration == 0 {
            file.performer = artist.into();
        }
    }
    if file.title.is_empty() || file.performer.is_empty() {
        return Err(tr(
            "нет названия или исполнителя вложения",
            "missing attachment title or artist",
        ));
    }
    if !same_recording(track, &file.title, &file.performer, duration) {
        return Err(wrong);
    }
    Ok(file)
}

fn is_explicit_unavailable(text: &str) -> bool {
    let text = text.to_lowercase();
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
    .any(|needle| text.trim_matches(|c: char| !c.is_alphanumeric()) == *needle)
}

/// Unlike the shared fuzzy audio-search matcher, this comparison keeps
/// parenthesized parts and version labels: e.g. Inference (I) vs Inference (II).
pub(super) fn catalog_name(value: &str) -> String {
    value
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Err means several distinct IDs matched equally well. The caller falls back
/// to the bot's own search rather than guessing which release was requested.
fn deezer_catalog_match(track: &Track, rows: &[Value]) -> Result<Option<i64>, ()> {
    let isrc = track.isrc.as_deref().and_then(cache::normalize_isrc);
    let album = catalog_name(&track.album);
    let mut matches: Vec<_> = rows
        .iter()
        .filter_map(|row| {
            let id = row["id"].as_i64().filter(|id| *id > 0)?;
            let duration = row["duration"]
                .as_f64()
                .filter(|duration| *duration > 0.0)?;
            if !same_recording(
                track,
                row["title"].as_str()?,
                row["artist"]["name"].as_str()?,
                duration,
            ) {
                return None;
            }
            if let Some(version) = row["title_version"]
                .as_str()
                .filter(|v| !v.trim().is_empty())
            {
                let marked = catalog_name(version);
                if !catalog_name(&track.title).ends_with(&marked) {
                    return None;
                }
            }
            let exact = match (isrc.as_deref(), row["isrc"].as_str()) {
                (Some(a), Some(b)) if same_isrc(a, b) => true,
                (Some(_), _) => return None,
                _ => false,
            };
            let matching_album = !album.is_empty()
                && row["album"]["title"]
                    .as_str()
                    .is_some_and(|value| catalog_name(value) == album);
            Some(((exact, matching_album), id))
        })
        .collect();
    matches.sort_unstable_by(|a, b| b.cmp(a));
    let Some(&(album_matches, id)) = matches.first() else {
        return Ok(None);
    };
    if matches
        .iter()
        .skip(1)
        .any(|&(album, other)| album == album_matches && other != id)
    {
        return Err(());
    }
    Ok(Some(id))
}

enum CatalogSearch {
    Found(i64),
    NoMatch,
    Incomplete,
}

async fn resolve_deezer_search(
    backend: &dyn BotBackend,
    track: &Track,
    cancel: &CancellationToken,
    deadline: &OperationDeadline,
) -> Result<CatalogSearch, BotError> {
    let artist = track.artist.trim();
    let title = track.title.trim();
    if catalog_name(artist).is_empty() || catalog_name(title).is_empty() {
        return Ok(CatalogSearch::NoMatch);
    }
    let exact = format!(
        "artist:\"{}\" track:\"{}\"",
        artist.replace('"', ""),
        title.replace('"', "")
    );
    // Deezer's fielded query can omit catalog hits that the plain query returns.
    let mut incomplete = false;
    for query in [exact, format!("{artist} {title}")] {
        deadline.ensure_active().map_err(BotError::from)?;
        let reply = backend.search_deezer(&query, cancel).await?;
        let Some(rows) = reply.as_ref().and_then(|value| value["data"].as_array()) else {
            incomplete = true;
            continue;
        };
        match deezer_catalog_match(track, rows) {
            Ok(Some(id)) => return Ok(CatalogSearch::Found(id)),
            Err(()) => return Ok(CatalogSearch::Incomplete),
            Ok(None) => {}
        }
    }
    if incomplete {
        Ok(CatalogSearch::Incomplete)
    } else {
        Ok(CatalogSearch::NoMatch)
    }
}

async fn catalog_metadata(
    url: String,
    timeout: u64,
    cancel: &CancellationToken,
    deadline: Option<&OperationDeadline>,
) -> Result<Option<Value>, BotError> {
    if cancel.is_cancelled() {
        return Err(BotError::Cancelled);
    }
    let request = tokio::task::spawn_blocking(crate::net::inherit_proxy(move || {
        let response = crate::http::get(&url)
            .timeout(timeout)
            .connect_timeout(timeout.min(4))
            .retries(0)
            .send_limited(512 * 1024)
            .ok()?;
        (200..300)
            .contains(&response.status)
            .then(|| serde_json::from_slice(&response.body).ok())
            .flatten()
    }));
    let timeout = Duration::from_secs(timeout);
    let timeout = if let Some(deadline) = deadline {
        timeout.min(deadline.remaining().map_err(BotError::from)?)
    } else {
        timeout
    };
    tokio::select! {
        biased;
        _ = cancel.cancelled() => Err(BotError::Cancelled),
        result = tokio::time::timeout(timeout, request) => {
            match result {
                Ok(Ok(value)) => Ok(value),
                Ok(Err(_)) => Ok(None),
                Err(_) if deadline.is_some_and(|deadline| deadline.remaining().is_err()) => {
                    Err(BotError::Timeout)
                }
                Err(_) => Ok(None),
            }
        }
    }
}

async fn resolve_deezer_isrc(
    db: &Db,
    track: &Track,
    now_seconds: i64,
    cancel: &CancellationToken,
    deadline: &OperationDeadline,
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
    let id = catalog_metadata(url, 8, cancel, Some(deadline))
        .await?
        .filter(|json| json["isrc"].as_str().is_some_and(|v| same_isrc(v, &isrc)))
        .and_then(|json| deezer_catalog_match(track, &[json]).ok().flatten())
        .filter(|id| *id > 0);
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
    configure_bot_inner(backend, db, account_id, now_seconds, force, cancel, None).await
}

async fn configure_bot_inner(
    backend: &dyn BotBackend,
    db: &Db,
    account_id: i64,
    now_seconds: i64,
    force: bool,
    cancel: CancellationToken,
    deadline: Option<&OperationDeadline>,
) -> BotSetupOutcome {
    let gate_session = account_id.to_string();
    if crate::pool_breaker::telegram_bot_gate_is_open(account_id, &gate_session) {
        return BotSetupOutcome::UserActionRequired;
    }
    let lock = match deadline {
        Some(deadline) => account_exchange_lock_until(account_id, &cancel, deadline).await,
        None => account_exchange_lock(account_id, &cancel).await,
    };
    let _exchange = match lock {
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

    if let Err(error) = pace_request_send(account_id, &cancel, None).await {
        return BotSetupOutcome::Error(error);
    }
    let command_boundary = match backend.send_settings(&input_peer).await {
        Ok(id) => id,
        Err(error) => return BotSetupOutcome::Error(error),
    };

    let mut clicked_message = None;
    let mut quality_opened = false;
    let mut flac_selected = false;
    let mut confirmed = false;
    for check in 0..MAX_SETUP_CHECKS {
        if cancel.is_cancelled() {
            return BotSetupOutcome::Error(BotError::Cancelled);
        }
        let replies = match backend
            .recent_replies(&input_peer, bot_id, command_boundary, clicked_message)
            .await
        {
            Ok(replies) => replies,
            Err(error) => return BotSetupOutcome::Error(error),
        };
        let reply = replies
            .into_iter()
            .filter(|reply| {
                reply_is_correlated(reply, bot_id, command_boundary)
                    && clicked_message.is_none_or(|id| reply.message_id >= id)
                    && (reply.flac.is_some()
                        || (!quality_opened && !flac_selected && reply.audio_quality.is_some())
                        || !matches!(classify_text(&reply.text), TextState::Ordinary))
            })
            .max_by_key(|reply| reply.message_id);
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
                if !flac_selected {
                    if let Err(error) = backend
                        .click_setting(&input_peer, reply.message_id, &button.callback_data)
                        .await
                    {
                        return BotSetupOutcome::Error(error);
                    }
                    clicked_message = Some(reply.message_id);
                    flac_selected = true;
                }
            } else if let Some(callback_data) = reply
                .audio_quality
                .filter(|_| !quality_opened && !flac_selected)
            {
                if let Err(error) = backend
                    .click_setting(&input_peer, reply.message_id, &callback_data)
                    .await
                {
                    return BotSetupOutcome::Error(error);
                }
                clicked_message = Some(reply.message_id);
                quality_opened = true;
            }
        }
        if check + 1 < MAX_SETUP_CHECKS {
            tokio::select! {
                biased;
                _ = cancel.cancelled() => return BotSetupOutcome::Error(BotError::Cancelled),
                _ = tokio::time::sleep(SETUP_CHECK_PAUSE) => {}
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

/// A plain FLAC label is selectable; only a check mark confirms the setting.
pub(crate) fn flac_button(text: &str, data: &[u8]) -> Option<FlacButton> {
    let label = text.trim().to_ascii_lowercase();
    if !label.contains("flac") || data.is_empty() {
        return None;
    }
    let checked = ["✅", "☑", "✓", "✔", "[x]", "(x)"]
        .iter()
        .any(|mark| label.contains(mark));
    let unchecked = ["☐", "□", "⬜", "❌", "[ ]", "( )"]
        .iter()
        .any(|mark| label.contains(mark));
    (!(checked && unchecked)).then(|| FlacButton {
        checked,
        callback_data: data.to_vec(),
    })
}

/// Production backend; every RPC has an explicit C03 deadline and errors are
/// reduced before reaching callers.
pub(crate) struct GrammersBotBackend {
    pub(crate) confirmed: OnceLock<Track>,
    spotify: Option<(String, String)>,
    log: Option<crate::downloader::LogFn>,
    transport: TelegramTransport,
    cancel: CancellationToken,
    deadline: Option<OperationDeadline>,
}

impl GrammersBotBackend {
    pub(crate) fn new(transport: TelegramTransport, cancel: CancellationToken) -> Self {
        Self { transport, cancel, deadline: None, spotify: None, log: None, confirmed: OnceLock::new() }
    }

    pub(crate) fn new_with_deadline(
        transport: TelegramTransport,
        cancel: CancellationToken,
        deadline: OperationDeadline,
    ) -> Self {
        Self { transport, cancel, deadline: Some(deadline), spotify: None, log: None, confirmed: OnceLock::new() }
    }

    pub(crate) fn with_catalog(mut self, settings: &crate::settings::Settings, log: crate::downloader::LogFn) -> Self {
        if !settings.spotify_id.trim().is_empty() && !settings.spotify_secret.trim().is_empty() {
            self.spotify = Some((settings.spotify_id.clone(), settings.spotify_secret.clone()));
        }
        self.log = Some(log);
        self
    }

    fn deadline(&self) -> Result<OperationDeadline, BotError> {
        if let Some(deadline) = &self.deadline {
            deadline.ensure_active().map_err(BotError::from)?;
            Ok(deadline.clone())
        } else {
            TelegramTransport::capture_deadline(self.cancel.clone(), None).map_err(BotError::from)
        }
    }
}

impl BotBackend for GrammersBotBackend {
    fn confirmed(&self, track: &Track) { let _ = self.confirmed.set(track.clone()); }
    fn note(&self, message: &'static str) {
        if let Some(log) = &self.log { log(format!("Telegram (DeezLoad): {message}")); }
    }

    fn alternative<'a>(&'a self, track: &'a Track, deadline: &'a OperationDeadline) -> BotFuture<'a, Option<Track>> {
        Box::pin(catalog::lookup(self, track, deadline))
    }
    fn search_deezer<'a>(
        &'a self,
        query: &'a str,
        cancel: &'a CancellationToken,
    ) -> BotFuture<'a, Option<Value>> {
        let url = format!(
            "https://api.deezer.com/search?q={}&limit=15",
            crate::music::qenc(query)
        );
        Box::pin(catalog_metadata(url, 4, cancel, self.deadline.as_ref()))
    }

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
        self.send_track_link(peer, "/settings")
    }

    fn send_track_link<'a>(&'a self, peer: &'a InputPeer, url: &'a str) -> BotFuture<'a, i32> {
        Box::pin(async move {
            // Use the prior high-water mark to accept only a bot-authored reply
            // created after this command, without trusting update ordering.
            let InputPeer::User(user) = peer else {
                return Err(BotError::Unavailable);
            };
            let before = self.history(peer, user.user_id, None).await?;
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
                message: url.to_owned(),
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
            let response = self
                .transport
                .invoke(&request, self.deadline()?)
                .await
                .map_err(BotError::from)?;
            match response {
                grammers_tl_types::enums::Updates::UpdateShortSentMessage(message) => {
                    Ok(message.id)
                }
                grammers_tl_types::enums::Updates::Updates(updates) => {
                    Ok(sent_message_id(&updates.updates, request.random_id).unwrap_or(boundary))
                }
                grammers_tl_types::enums::Updates::Combined(updates) => {
                    Ok(sent_message_id(&updates.updates, request.random_id).unwrap_or(boundary))
                }
                _ => Ok(boundary),
            }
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

    fn click_setting<'a>(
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
            match self.transport.invoke(&request, self.deadline()?).await {
                Ok(_) => Ok(()),
                // A bot can edit the message without answering the callback.
                Err(TelegramTransportError::Rpc { name, .. }) if name == "BOT_RESPONSE_TIMEOUT" => {
                    Ok(())
                }
                Err(error) => Err(BotError::from(error)),
            }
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
                folder_peers: vec![types::InputFolderPeer {
                    peer: peer.clone(),
                    folder_id: 1,
                }
                .into()],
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

fn sent_message_id(updates: &[grammers_tl_types::enums::Update], random_id: i64) -> Option<i32> {
    updates.iter().find_map(|update| match update {
        grammers_tl_types::enums::Update::MessageId(id) if id.random_id == random_id => Some(id.id),
        _ => None,
    })
}

impl GrammersBotBackend {
    async fn history(
        &self,
        peer: &InputPeer,
        bot_id: i64,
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
                        None if !message.out && matches!(&message.peer_id, Peer::User(user) if user.user_id == bot_id) => bot_id,
                        _ => return None,
                    };
                    let (flac, audio_quality) = message.reply_markup.as_ref()
                        .map(parse_settings_markup).unwrap_or_default();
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
                        reply_to: match message.reply_to {
                            Some(grammers_tl_types::enums::MessageReplyHeader::Header(h))
                                if h.reply_to_peer_id.is_none() => h.reply_to_msg_id,
                            Some(_) => Some(-1), // foreign peer or story
                            None => None,
                        },
                        incoming: !message.out,
                        text: message.message,
                        flac,
                        audio_quality,
                        document,
                    })
                }
                _ => None,
            })
            .collect())
    }
}

fn parse_settings_markup(markup: &ReplyMarkup) -> (Option<FlacButton>, Option<Vec<u8>>) {
    let ReplyMarkup::ReplyInlineMarkup(markup) = markup else {
        return (None, None);
    };
    let mut quality = None;
    for row in &markup.rows {
        let grammers_tl_types::enums::KeyboardInlineButtonRow::Row(row) = row;
        for button in &row.buttons {
            let grammers_tl_types::enums::KeyboardInlineButton::Button(button) = button;
            let grammers_tl_types::enums::InlineButtonType::Callback(callback) = &button.r#type
            else {
                continue;
            };
            if let Some(flac) = flac_button(&button.text, &callback.data) {
                return (Some(flac), None);
            }
            if quality.is_none()
                && !callback.data.is_empty()
                && button.text.to_ascii_lowercase().contains("quality")
            {
                quality = Some(callback.data.clone());
            }
        }
    }
    (None, quality)
}

#[cfg(test)]
mod tests {
    use super::*;
    use grammers_tl_types::enums::DocumentAttribute;
    use std::sync::{
        Mutex as StdMutex,
        atomic::{AtomicBool, Ordering},
    };

    struct FakeBot {
        skip_first_history_read: AtomicBool,
        replies: StdMutex<Vec<BotReply>>,
        clicked: StdMutex<Vec<Vec<u8>>>,
        muted_archived: StdMutex<usize>,
        after_click: Vec<BotReply>,
        inline: Option<BotInlineResults>,
        inline_sent: StdMutex<Vec<String>>,
        links_sent: StdMutex<Vec<String>>,
        catalog: StdMutex<std::collections::VecDeque<Option<Value>>>,
        alternative: Option<Track>,
        catalog_queries: StdMutex<Vec<String>>,
    }

    impl BotBackend for FakeBot {
        fn alternative<'a>(&'a self, _: &'a Track, _: &'a OperationDeadline) -> BotFuture<'a, Option<Track>> {
            Box::pin(async move { Ok(self.alternative.clone()) })
        }
        fn search_deezer<'a>(
            &'a self,
            query: &'a str,
            cancel: &'a CancellationToken,
        ) -> BotFuture<'a, Option<Value>> {
            Box::pin(async move {
                if cancel.is_cancelled() {
                    return Err(BotError::Cancelled);
                }
                self.catalog_queries.lock().unwrap().push(query.to_owned());
                Ok(self.catalog.lock().unwrap().pop_front().flatten())
            })
        }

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

        fn send_track_link<'a>(&'a self, _: &'a InputPeer, url: &'a str) -> BotFuture<'a, i32> {
            Box::pin(async move {
                self.links_sent.lock().unwrap().push(url.to_owned());
                Ok(10)
            })
        }

        fn recent_replies<'a>(
            &'a self,
            _: &'a InputPeer,
            _: i64,
            _: i32,
            edited_message: Option<i32>,
        ) -> BotFuture<'a, Vec<BotReply>> {
            Box::pin(async move {
                if self.skip_first_history_read.swap(false, Ordering::Relaxed) {
                    return Ok(Vec::new());
                }
                let clicks = self.clicked.lock().unwrap().len();
                if let Some(reply) = clicks.checked_sub(1).and_then(|i| self.after_click.get(i)) {
                    if edited_message.is_some() {
                        return Ok(vec![reply.clone()]);
                    }
                }
                Ok(self.replies.lock().unwrap().clone())
            })
        }

        fn click_setting<'a>(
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
            reply_to: None,
            incoming: true,
            text: String::new(),
            flac: Some(FlacButton {
                checked,
                callback_data: b"flac-action".to_vec(),
            }),
            audio_quality: None,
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

    #[test]
    fn telegram_bot_fixture_recordings_keep_versions_and_guest() {
        for (requested, shown, artist, duration) in [
            (
                "Signal - Ending: North",
                "Signal (Ending: North)",
                "Test Performer",
                170.0,
            ),
            (
                "Rain and Static - Ending: Death",
                "Rain and Static (Ending: Death)",
                "Test Performer",
                102.0,
            ),
            ("moss", "moss (feat. gr3en)", "i've waited, gr3en", 140.0),
        ] {
            let want = Track {
                title: requested.into(),
                artist: artist.into(),
                duration: Some(duration),
                ..Default::default()
            };
            assert!(same_recording(&want, shown, artist, duration));
            assert!(!same_recording(&want, shown, "Other", duration));
            assert!(!same_recording(&want, shown, artist, duration + 12.0));
            for suffix in [" (remix)", " (cover)", " (live)"] {
                assert!(!same_recording(
                    &want,
                    &format!("{shown}{suffix}"),
                    artist,
                    duration
                ));
            }
            if requested == "moss" {
                assert!(same_recording(&want, shown, "i've waited", duration));
                assert!(!same_recording(
                    &want,
                    "moss (feat. stranger)",
                    artist,
                    duration
                ));
            }
        }
        let want = Track {
            title: "Signal - Ending: North".into(),
            artist: "Test Performer".into(),
            ..Default::default()
        };
        assert!(!same_recording(
            &want,
            "Signal (Ending: South)",
            "Test Performer",
            170.0
        ));
        let mut bare = flac_document();
        bare.attributes.clear();
        bare.mime_type = "application/flac".into();
        assert!(bot_document(11, &bare, &want, None).is_err());
        let candidate = bot_document(
            11,
            &bare,
            &want,
            Some(("Signal (Ending: North)", "Test Performer")),
        )
        .unwrap();
        assert_eq!(candidate.duration, 0);
        assert!(candidate::candidate_from_document(11, &bare).is_err());
    }

    #[tokio::test]
    async fn telegram_bot_fixture_late_audio_after_card_and_foreign_reply() {
        let db = db();
        cache::store_bot_flac_configured(&db, 9201, true, 1000).unwrap();
        let want = Track {
            key: "spotify:1234567890123456789012".into(),
            artist: "Test Performer".into(),
            title: "Signal - Ending: North".into(),
            duration: Some(170.0),
            ..Default::default()
        };
        let mut doc = flac_document();
        doc.mime_type = "application/octet-stream".into();
        for attr in &mut doc.attributes {
            if let DocumentAttribute::Audio(a) = attr {
                a.title = Some("Signal (Ending: North)".into());
                a.performer = None;
                a.duration = 170;
            }
        }
        let bot = fake(
            BotReply {
                text: "🎧 Track: Signal (Ending: North)\n👤 Artist: Test Performer\nAlbum: OST".into(),
                ..reply(11, false)
            },
            None,
        );
        bot.replies.lock().unwrap().push(BotReply {
            document: Some(doc.clone()),
            reply_to: Some(8),
            ..reply(12, false)
        });
        let (outcome, _) = tokio::join!(
            request_track(
                &bot,
                &db,
                9201,
                1000,
                &want,
                true,
                false,
                CancellationToken::new()
            ),
            async {
                tokio::time::sleep(Duration::from_millis(100)).await;
                bot.replies.lock().unwrap().insert(
                    0,
                    BotReply {
                        document: Some(doc),
                        reply_to: Some(11),
                        ..reply(13, false)
                    },
                );
            }
        );
        let BotTrackOutcome::Candidate(source) = outcome else {
            panic!("{outcome:?}")
        };
        assert_eq!(source.candidate.message_id, 13);
        assert_eq!(source.candidate.performer, "Test Performer");
        assert!(!cache::telegram_hard_miss(&db, &want.key, 9201, 1001, false).unwrap());
    }

    #[tokio::test]
    async fn telegram_bot_fixture_incomplete_reply_times_out_without_caching() {
        let db = db();
        let want = Track {
            key: "deezer:4321".into(),
            artist: "The Artist".into(),
            title: "Meaningful Title".into(),
            ..Default::default()
        };
        let BotTrackOutcome::Unconfirmed(silent) = unanswered_track(false, None) else {
            panic!()
        };
        let BotTrackOutcome::Unconfirmed(no_file) = unanswered_track(true, None) else {
            panic!()
        };
        assert_ne!(silent, no_file);
        assert!(matches!(
            unanswered_track(true, Some("wrong")),
            BotTrackOutcome::Unconfirmed("wrong")
        ));
        assert!(!is_explicit_unavailable("track not found yet, retrying"));
        assert!(!BotError::Rpc {
            name: "private-token".into()
        }
        .to_string()
        .contains("private-token"));
        let mut doc = flac_document();
        doc.mime_type = "audio/aac".into();
        assert!(bot_document(11, &doc, &want, None).is_err());
        let bot = fake(
            BotReply {
                document: Some(doc),
                ..reply(11, false)
            },
            None,
        );
        cache::store_bot_flac_configured(&db, 9202, true, 1000).unwrap();
        let token = CancellationToken::new();
        let deadline =
            OperationDeadline::capture(token.clone(), Some(Duration::from_millis(100))).unwrap();
        let outcome =
            request_track_until(&bot, &db, 9202, 1000, &want, true, false, token, deadline).await;
        assert!(matches!(outcome, BotTrackOutcome::Error(BotError::Timeout)));
        assert!(!cache::telegram_hard_miss(&db, &want.key, 9202, 1001, false).unwrap());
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

    #[test]
    fn telegram_bot_catalog_rejects_ambiguous_names_and_wrong_versions() {
        let track = Track {
            artist: "Fog Lake".into(),
            title: "Inference (I)".into(),
            duration: Some(134.2),
            ..Default::default()
        };
        let row = |id, title, album, duration| {
            serde_json::json!({
                "id": id, "title": title, "artist": {"name": "Fog Lake"},
                "album": {"title": album}, "duration": duration,
            })
        };
        let data = serde_json::json!({"data": [
            row(1, "Inference (II)", "Inference 3", 134),
            row(2, "Inference (I)", "Inference 3", 151),
            row(3, "Inference (I)", "Inference 3", 134),
            row(4, "Inference (I)", "Compilation", 134),
            row(3, "Inference (I)", "Inference 3", 134),
        ]});
        let rows = data["data"].as_array().unwrap();
        assert_eq!(deezer_catalog_match(&track, rows), Err(()));
        let track = Track {
            album: "Inference 3".into(),
            ..track
        };
        assert_eq!(deezer_catalog_match(&track, rows), Ok(Some(3)));
    }

    #[tokio::test]
    async fn telegram_catalog_uses_verified_spotify_after_deezer_miss() {
        let db = db();
        cache::store_bot_flac_configured(&db, 9301, true, 1000).unwrap();
        let mut bot = fake(
            BotReply {
                document: Some(flac_document()),
                ..reply(11, false)
            },
            None,
        );
        bot.catalog.lock().unwrap().extend([
            Some(serde_json::json!({"data":[]})),
            Some(serde_json::json!({"data":[]})),
        ]);
        let track = Track {
            key: "apple:120".into(),
            artist: "The Artist".into(),
            title: "Meaningful Title".into(),
            duration: Some(180.0),
            ..Default::default()
        };
        bot.alternative = Some(Track {
            key: "spotify:1234567890123456789012".into(),
            ..track.clone()
        });
        let result = request_track(
            &bot,
            &db,
            9301,
            1000,
            &track,
            true,
            false,
            CancellationToken::new(),
        )
        .await;
        assert!(matches!(result, BotTrackOutcome::Candidate(_)));
        assert_eq!(
            *bot.links_sent.lock().unwrap(),
            ["https://open.spotify.com/track/1234567890123456789012"]
        );
        assert!(bot.inline_sent.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn telegram_bot_resolves_catalog_link_for_title_only_request() {
        let db = db();
        let account_id = 881;
        cache::store_bot_flac_configured(&db, account_id, true, 1000).unwrap();
        let bot = fake(
            BotReply {
                document: Some(flac_document()),
                ..reply(11, false)
            },
            None,
        );
        bot.catalog.lock().unwrap().extend([
            None,
            Some(serde_json::json!({"data": [{
                "id": 1234, "title": "Meaningful Title", "artist": {"name": "The Artist"},
                "duration": 245,
            }]})),
        ]);
        let track = Track {
            key: "spotify:the artist - meaningful title".into(),
            artist: "The Artist".into(),
            title: "Meaningful Title".into(),
            ..Default::default()
        };
        let result = request_track(
            &bot,
            &db,
            account_id,
            1000,
            &track,
            false,
            false,
            CancellationToken::new(),
        )
        .await;
        assert!(matches!(result, BotTrackOutcome::Candidate(_)));
        assert_eq!(
            *bot.catalog_queries.lock().unwrap(),
            [
                r#"artist:"The Artist" track:"Meaningful Title""#,
                "The Artist Meaningful Title",
            ]
        );
        assert_eq!(
            *bot.links_sent.lock().unwrap(),
            ["https://www.deezer.com/track/1234"]
        );
        assert!(bot.inline_sent.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn telegram_bot_catalog_failure_does_not_cache_inline_miss() {
        let db = db();
        let account_id = 882;
        cache::store_bot_flac_configured(&db, account_id, true, 1000).unwrap();
        let mut bot = fake(reply(11, false), None);
        bot.inline = Some(BotInlineResults {
            query_id: 1,
            items: vec![BotInlineItem {
                id: "unavailable".into(),
                document: None,
                text: "track not found".into(),
            }],
        });
        let track = Track {
            key: "spotify:the artist - meaningful title".into(),
            artist: "The Artist".into(),
            title: "Meaningful Title".into(),
            ..Default::default()
        };
        let result = request_track(
            &bot,
            &db,
            account_id,
            1000,
            &track,
            true,
            false,
            CancellationToken::new(),
        )
        .await;
        assert!(matches!(result, BotTrackOutcome::Inconclusive));
        assert!(bot.links_sent.lock().unwrap().is_empty());
        assert!(!cache::telegram_hard_miss(&db, &track.key, account_id, 1000, false).unwrap());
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

        let account_id = 770;
        account_request_times().lock().await.remove(&account_id);
        pace_request_send(account_id, &cancel, None).await.unwrap();
        let sent_at = tokio::time::Instant::now();
        pace_request_send(account_id, &cancel, None).await.unwrap();
        assert!(
            tokio::time::Instant::now().duration_since(sent_at) >= REQUEST_SEND_INTERVAL,
            "bot sends must be paced by the full 3.5 seconds"
        );
        account_request_times().lock().await.remove(&account_id);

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
        let mut document = flac_document();
        document.mime_type = "audio/x-flac".into();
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
                assert_eq!(sourced.candidate.mime_type, "audio/x-flac");
                assert_eq!(sourced.candidate.message_id, 11);
                assert_eq!(sourced.source_peer_key, "bot");
            }
            other => panic!("expected correlated FLAC candidate, got {other:?}"),
        }
        assert_eq!(
            *bot.links_sent.lock().unwrap(),
            vec!["https://open.spotify.com/track/5XuU9htN358NTMCcqRvfDV"]
        );
        assert!(bot.inline_sent.lock().unwrap().is_empty());
        let track = Track {
            key: String::new(),
            ..track
        };
        cache::store_bot_flac_configured(&db, account_id + 1, true, 1000).unwrap();
        assert!(matches!(
            request_track(
                &bot,
                &db,
                account_id + 1,
                1000,
                &track,
                false,
                false,
                CancellationToken::new()
            )
            .await,
            BotTrackOutcome::Candidate(_),
        ));
        assert_eq!(*bot.inline_sent.lock().unwrap(), vec!["flac-result"]);
        account_request_times().lock().await.remove(&account_id);
    }

    #[tokio::test]
    async fn telegram_bot_account_queue_bounds_expired_and_cancelled_waiters() {
        let account_id = 769;
        let head = account_exchange_lock(account_id, &CancellationToken::new())
            .await
            .unwrap();
        let first = tokio::spawn({
            let cancel = CancellationToken::new();
            async move {
                let deadline = TelegramTransport::capture_deadline(
                    cancel.clone(),
                    Some(Duration::from_secs(2)),
                )
                .unwrap();
                account_exchange_lock_until(account_id, &cancel, &deadline).await
            }
        });
        let expired = tokio::spawn({
            let cancel = CancellationToken::new();
            async move {
                let deadline = TelegramTransport::capture_deadline(
                    cancel.clone(),
                    Some(Duration::from_millis(35)),
                )
                .unwrap();
                account_exchange_lock_until(account_id, &cancel, &deadline).await
            }
        });
        let cancelled_token = CancellationToken::new();
        let cancelled = tokio::spawn({
            let cancel = cancelled_token.clone();
            async move {
                let deadline = TelegramTransport::capture_deadline(
                    cancel.clone(),
                    Some(Duration::from_secs(2)),
                )
                .unwrap();
                account_exchange_lock_until(account_id, &cancel, &deadline).await
            }
        });
        let fourth = tokio::spawn({
            let cancel = CancellationToken::new();
            async move {
                let deadline = TelegramTransport::capture_deadline(
                    cancel.clone(),
                    Some(Duration::from_secs(2)),
                )
                .unwrap();
                account_exchange_lock_until(account_id, &cancel, &deadline).await
            }
        });
        tokio::task::yield_now().await;
        tokio::time::sleep(Duration::from_millis(45)).await;
        cancelled_token.cancel();
        drop(head);

        assert!(first.await.unwrap().is_ok());
        assert_eq!(expired.await.unwrap().err(), Some(BotError::Timeout));
        assert_eq!(cancelled.await.unwrap().err(), Some(BotError::Cancelled));
        assert!(fourth.await.unwrap().is_ok());
    }

    #[tokio::test]
    async fn telegram_bot_four_queued_requests_receive_their_own_files() {
        let db = db();
        let account_id = 765;
        cache::store_bot_flac_configured(&db, account_id, true, 1000).unwrap();
        let jobs: Vec<_> = ["Prelude", "Overture", "Interlude", "Finale"]
            .into_iter()
            .zip(701..)
            .map(|(title, document_id)| {
                let mut document = flac_document();
                document.id = document_id;
                for attr in &mut document.attributes {
                    match attr {
                        DocumentAttribute::Filename(attr) => {
                            attr.file_name = format!("{title}.flac");
                        }
                        DocumentAttribute::Audio(attr) => attr.title = Some(title.into()),
                        _ => {}
                    }
                }
                let backend = fake(BotReply { document: Some(document), ..reply(11, false) }, None);
                backend.skip_first_history_read.store(true, Ordering::Relaxed);
                let track = Track {
                    key: format!("deezer:{document_id}"),
                    artist: "The Artist".into(),
                    title: title.into(),
                    ..Default::default()
                };
                (backend, track, document_id)
            })
            .collect();
        let start = tokio::time::Instant::now();
        let results = futures::future::join_all(jobs.iter().map(|(backend, track, _)| {
            let cancel = CancellationToken::new();
            let deadline = OperationDeadline::capture(cancel.clone(), Some(Duration::from_secs(60)))
                .unwrap();
            request_track_until(backend, &db, account_id, 1000, track, false, false, cancel, deadline)
        }))
        .await;
        for ((_, track, document_id), outcome) in jobs.iter().zip(results) {
            let BotTrackOutcome::Candidate(sourced) = outcome else {
                panic!("{}: {outcome:?}", track.title);
            };
            assert_eq!(sourced.candidate.document_id, *document_id);
        }
        assert!(start.elapsed() >= 3 * REQUEST_SEND_INTERVAL);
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
            skip_first_history_read: AtomicBool::new(false),
            replies: StdMutex::new(vec![initial.clone()]),
            clicked: StdMutex::new(Vec::new()),
            muted_archived: StdMutex::new(0),
            after_click: after_click.into_iter().collect(),
            inline: None,
            inline_sent: StdMutex::new(Vec::new()),
            links_sent: StdMutex::new(Vec::new()),
            catalog: StdMutex::new(Default::default()),
            alternative: None,
            catalog_queries: StdMutex::new(Vec::new()),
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
    async fn telegram_bot_setup_opens_quality_submenu() {
        let db = db();
        let mut menu = reply(11, false);
        menu.flac = None;
        menu.audio_quality = Some(b"quality-action".to_vec());
        let mut choice = reply(11, false);
        choice.flac = flac_button("FLAC", b"flac-action");
        let mut confirmed = reply(12, true);
        confirmed.flac = flac_button("FLAC ✅", b"flac-action");
        let mut backend = fake(menu, Some(choice));
        backend.after_click.push(confirmed);

        assert_eq!(
            configure_bot(&backend, &db, 104, 1000, false, CancellationToken::new()).await,
            BotSetupOutcome::Configured {
                muted: true,
                archived: true
            },
        );
        assert_eq!(
            *backend.clicked.lock().unwrap(),
            vec![b"quality-action".to_vec(), b"flac-action".to_vec()],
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
