//! Account-scoped Telegram metadata caches.
//!
//! Rows live in the schema-v1 `metadata_cache` and `source_ledger` tables and
//! are reached through the injected [`Db`], so callers decide whether storage is
//! on disk or in memory. Every entry point takes an explicit `now_seconds`:
//! expiry is deterministic in tests and never depends on the wall clock.
//!
//! Interface contract for successors (C08/C13/C14):
//! - `account_id` is the authorized Telegram user id of the session that
//!   produced the answer. Every key is account-scoped, so one account can never
//!   read another account's peers, bot flag, or hard miss.
//! - Peer mappings (public and private archive) and the bot FLAC flag are
//!   indefinite ([`INDEFINITE_EXPIRY`]). C08 invalidates a peer only for
//!   `CHANNEL_INVALID` / `USERNAME_NOT_OCCUPIED` through
//!   [`invalidate_peer_for_rpc_error`]; the flag is invalidated explicitly.
//! - ISRC -> Deezer id entries expire after [`ISRC_TTL_SECONDS`] and only
//!   successful resolutions are stored.
//! - Telegram hard misses use `source='telegram'`, `status='hard_miss'` and
//!   expire after [`HARD_MISS_TTL_SECONDS`]. C13 owns all writes and may record
//!   one only for a definite empty channel or a definite bot miss. The `force`
//!   argument bypasses lookup for one probe; it never writes or deletes a row.

use crate::db::{self, Db, Result};
use grammers_tl_types::{
    enums::InputPeer,
    types::{InputPeerChannel, InputPeerChat, InputPeerUser},
};
use serde::{Deserialize, Serialize};

/// Sentinel expiry for mappings that must never expire on their own.
pub(crate) const INDEFINITE_EXPIRY: i64 = i64::MAX;
/// Successful ISRC -> Deezer id resolutions are trusted for 90 days.
pub(crate) const ISRC_TTL_SECONDS: i64 = 90 * 24 * 60 * 60;
/// A definite Telegram miss suppresses retries for 10 days.
pub(crate) const HARD_MISS_TTL_SECONDS: i64 = 10 * 24 * 60 * 60;

pub(crate) const TELEGRAM_SOURCE: &str = "telegram";
pub(crate) const HARD_MISS_STATUS: &str = "hard_miss";

/// Namespace discriminator for cached peer mappings. Public username lookups
/// and private archive lookups never share an entry even for the same key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PeerVisibility {
    Public,
    Private,
}

impl PeerVisibility {
    fn as_str(self) -> &'static str {
        match self {
            Self::Public => "public",
            Self::Private => "private",
        }
    }
}

/// Typed peer identity stored as JSON. `access_hash` is omitted for basic
/// chats because Telegram's `InputPeerChat` has no hash.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum CachedPeer {
    User { id: i64, access_hash: i64 },
    Chat { id: i64 },
    Channel { id: i64, access_hash: i64 },
}

impl CachedPeer {
    /// Raw `InputPeer` for grammers calls that accept one.
    pub(crate) fn input_peer(&self) -> InputPeer {
        match *self {
            Self::User { id, access_hash } => InputPeer::User(InputPeerUser {
                user_id: id,
                access_hash,
            }),
            Self::Chat { id } => InputPeer::Chat(InputPeerChat { chat_id: id }),
            Self::Channel { id, access_hash } => InputPeer::Channel(InputPeerChannel {
                channel_id: id,
                access_hash,
            }),
        }
    }
}

fn peer_cache_key(account_id: i64, visibility: PeerVisibility, peer_key: &str) -> String {
    if visibility == PeerVisibility::Private && peer_key == super::peers::ARCHIVE_PEER_KEY {
        return format!("tg:v1:{account_id}:archive:flac_music");
    }
    format!(
        "telegram:peer:v1:{account_id}:{}:{peer_key}",
        visibility.as_str()
    )
}

/// Load a peer mapping. `peer_key` must already be normalized by the caller
/// (lowercase username, or a stable archive key such as `channel:<id>`).
pub(crate) fn load_peer(
    db: &Db,
    account_id: i64,
    visibility: PeerVisibility,
    peer_key: &str,
    now_seconds: i64,
) -> Result<Option<CachedPeer>> {
    let key = peer_cache_key(account_id, visibility, peer_key);
    let mut entry = db::metadata_cache_get(db, &key, now_seconds)?;
    if entry.is_none() && visibility == PeerVisibility::Private && peer_key == super::peers::ARCHIVE_PEER_KEY {
        entry = db::metadata_cache_get(db, &format!("telegram:peer:v1:{account_id}:private:archive"), now_seconds)?;
    }
    match entry {
        Some(json) => Ok(Some(serde_json::from_str(&json)?)),
        None => Ok(None),
    }
}

/// Store a peer mapping indefinitely. Re-storing the same key replaces it.
pub(crate) fn store_peer(
    db: &Db,
    account_id: i64,
    visibility: PeerVisibility,
    peer_key: &str,
    peer: &CachedPeer,
    _now_seconds: i64,
) -> Result<()> {
    let key = peer_cache_key(account_id, visibility, peer_key);
    db::metadata_cache_put(db, &key, &serde_json::to_string(peer)?, INDEFINITE_EXPIRY)
}

/// Explicit invalidation for one account-scoped peer mapping.
pub(crate) fn invalidate_peer(
    db: &Db,
    account_id: i64,
    visibility: PeerVisibility,
    peer_key: &str,
) -> Result<bool> {
    let removed = db::metadata_cache_remove(db, &peer_cache_key(account_id, visibility, peer_key))?;
    if visibility == PeerVisibility::Private && peer_key == super::peers::ARCHIVE_PEER_KEY {
        let legacy = db::metadata_cache_remove(db, &format!("telegram:peer:v1:{account_id}:private:archive"))?;
        return Ok(removed || legacy);
    }
    Ok(removed)
}

/// RPC outcomes which may prove a cached peer mapping stale.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PeerRpcError {
    ChannelInvalid,
    UsernameNotOccupied,
    Other,
}

impl PeerRpcError {
    pub(crate) fn from_rpc_name(name: &str) -> Self {
        match name {
            "CHANNEL_INVALID" => Self::ChannelInvalid,
            "USERNAME_NOT_OCCUPIED" => Self::UsernameNotOccupied,
            _ => Self::Other,
        }
    }
}

/// Invalidate only on errors that prove the mapping is wrong. Any other RPC
/// failure (flood wait, network, auth) keeps the cache intact.
pub(crate) fn invalidate_peer_for_rpc_error(
    db: &Db,
    account_id: i64,
    visibility: PeerVisibility,
    peer_key: &str,
    error: PeerRpcError,
) -> Result<bool> {
    match error {
        PeerRpcError::ChannelInvalid | PeerRpcError::UsernameNotOccupied => {
            invalidate_peer(db, account_id, visibility, peer_key)
        }
        PeerRpcError::Other => Ok(false),
    }
}

fn bot_flac_key(account_id: i64) -> String {
    format!("telegram:bot-flac:v1:{account_id}")
}

/// Whether the FLAC-capable bot was already configured for this account.
pub(crate) fn load_bot_flac_configured(
    db: &Db,
    account_id: i64,
    now_seconds: i64,
) -> Result<Option<bool>> {
    match db::metadata_cache_get(db, &bot_flac_key(account_id), now_seconds)? {
        Some(json) => Ok(Some(serde_json::from_str(&json)?)),
        None => Ok(None),
    }
}

/// Remember the bot FLAC flag indefinitely for this account.
pub(crate) fn store_bot_flac_configured(
    db: &Db,
    account_id: i64,
    configured: bool,
    _now_seconds: i64,
) -> Result<()> {
    db::metadata_cache_put(
        db,
        &bot_flac_key(account_id),
        &serde_json::to_string(&configured)?,
        INDEFINITE_EXPIRY,
    )
}

/// Explicit invalidation after the bot capability changes.
pub(crate) fn invalidate_bot_flac_configured(db: &Db, account_id: i64) -> Result<bool> {
    db::metadata_cache_remove(db, &bot_flac_key(account_id))
}

/// Canonical ISRC: uppercase, no separators or whitespace, exactly 12
/// alphanumeric characters. Anything else is not cacheable.
pub(crate) fn normalize_isrc(raw: &str) -> Option<String> {
    let normalized: String = raw
        .chars()
        .filter(|ch| !ch.is_ascii_whitespace() && *ch != '-')
        .map(|ch| ch.to_ascii_uppercase())
        .collect();
    let bytes = normalized.as_bytes();
    (bytes.len() == 12 && bytes[..2].iter().all(u8::is_ascii_uppercase)
        && bytes[2..5].iter().all(u8::is_ascii_alphanumeric)
        && bytes[5..].iter().all(u8::is_ascii_digit))
        .then_some(normalized)
}

fn isrc_cache_key(isrc: &str) -> Option<String> {
    normalize_isrc(isrc).map(|normalized| format!("telegram:isrc-deezer:v2:{normalized}"))
}

/// Previous successful Deezer id for this ISRC, or `None` when missing/expired.
pub(crate) fn load_deezer_id_for_isrc(
    db: &Db,
    isrc: &str,
    now_seconds: i64,
) -> Result<Option<i64>> {
    let Some(key) = isrc_cache_key(isrc) else {
        return Ok(None);
    };
    match db::metadata_cache_get(db, &key, now_seconds)? {
        Some(json) => Ok(Some(serde_json::from_str(&json)?)),
        None => Ok(None),
    }
}

/// Cache a successful Deezer resolution for [`ISRC_TTL_SECONDS`]. Returns
/// `false` for an invalid ISRC or a non-positive id; nothing is written then.
pub(crate) fn store_deezer_id_for_isrc(
    db: &Db,
    isrc: &str,
    deezer_id: i64,
    now_seconds: i64,
) -> Result<bool> {
    let Some(key) = isrc_cache_key(isrc) else {
        return Ok(false);
    };
    if deezer_id <= 0 {
        return Ok(false);
    }
    db::metadata_cache_put(
        db,
        &key,
        &serde_json::to_string(&deezer_id)?,
        now_seconds.saturating_add(ISRC_TTL_SECONDS),
    )?;
    Ok(true)
}

/// Stable account-scoped key for Telegram hard misses.
///
/// `source_ledger` is keyed by `(track_key, source)`, so the account scope must
/// live inside `track_key`. C13 must use this exact function for both lookup and
/// write; C14 must treat the result as opaque. A negative answer from one
/// account can then never suppress another account.
pub(crate) fn hard_miss_recording_key(track_key: &str, account_id: i64) -> String {
    // Older misses were recorded before trying the Deezer catalog.
    format!("{track_key}\u{1f}telegram-account-v2:{account_id}")
}

/// Whether a definite Telegram miss is cached for this account.
///
/// `force` is for an explicit user retry: it bypasses lookup only and leaves the
/// stored row untouched.
pub(crate) fn telegram_hard_miss(
    db: &Db,
    track_key: &str,
    account_id: i64,
    now_seconds: i64,
    force: bool,
) -> Result<bool> {
    if force {
        return Ok(false);
    }
    let key = hard_miss_recording_key(track_key, account_id);
    Ok(
        db::source_ledger_get(db, &key, TELEGRAM_SOURCE, now_seconds)?.as_deref()
            == Some(HARD_MISS_STATUS),
    )
}

/// Record a definite Telegram miss. C13 must call this only after a definite
/// empty channel or a definite bot miss, never after an inconclusive answer.
pub(crate) fn record_telegram_hard_miss(
    db: &Db,
    track_key: &str,
    account_id: i64,
    now_seconds: i64,
) -> Result<()> {
    let key = hard_miss_recording_key(track_key, account_id);
    db::source_ledger_put(
        db,
        &key,
        TELEGRAM_SOURCE,
        HARD_MISS_STATUS,
        now_seconds.saturating_add(HARD_MISS_TTL_SECONDS),
    )
}

/// Explicit invalidation of a cached Telegram hard miss (for example after a
/// channel gained content or a bot was reconfigured).
pub(crate) fn clear_telegram_hard_miss(db: &Db, track_key: &str, account_id: i64) -> Result<bool> {
    db::source_ledger_remove(
        db,
        &hard_miss_recording_key(track_key, account_id),
        TELEGRAM_SOURCE,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    fn memory_db() -> Db {
        Db::in_memory().unwrap()
    }

    #[test]
    fn telegram_cache_peer_account_isolation() {
        let db = memory_db();
        let now = 1_700_000_000;
        let public = CachedPeer::Channel {
            id: 42,
            access_hash: 777,
        };

        // Account isolation: the same lookup key is invisible to another account.
        store_peer(&db, 111, PeerVisibility::Public, "durov", &public, now).unwrap();
        assert_eq!(
            load_peer(&db, 111, PeerVisibility::Public, "durov", now).unwrap(),
            Some(public.clone())
        );
        assert!(matches!(
            public.input_peer(),
            InputPeer::Channel(InputPeerChannel {
                channel_id: 42,
                access_hash: 777
            })
        ));
        assert_eq!(
            load_peer(&db, 222, PeerVisibility::Public, "durov", now).unwrap(),
            None
        );

        // Public mappings are indefinite: still present just below i64::MAX.
        assert_eq!(
            load_peer(
                &db,
                111,
                PeerVisibility::Public,
                "durov",
                INDEFINITE_EXPIRY - 1
            )
            .unwrap(),
            Some(public.clone())
        );

        // Private archive mappings are a separate namespace and also indefinite.
        let private = CachedPeer::User {
            id: 7,
            access_hash: 9,
        };
        store_peer(
            &db,
            111,
            PeerVisibility::Private,
            "archive:7",
            &private,
            now,
        )
        .unwrap();
        assert_eq!(
            load_peer(
                &db,
                111,
                PeerVisibility::Private,
                "archive:7",
                INDEFINITE_EXPIRY - 1
            )
            .unwrap(),
            Some(private.clone())
        );
        assert_eq!(
            load_peer(&db, 111, PeerVisibility::Public, "archive:7", now).unwrap(),
            None
        );

        // Bot FLAC flag: account-scoped, indefinite, explicitly invalidated.
        store_bot_flac_configured(&db, 111, true, now).unwrap();
        assert_eq!(
            load_bot_flac_configured(&db, 111, INDEFINITE_EXPIRY - 1).unwrap(),
            Some(true)
        );
        assert_eq!(load_bot_flac_configured(&db, 222, now).unwrap(), None);
        assert!(invalidate_bot_flac_configured(&db, 111).unwrap());
        assert_eq!(load_bot_flac_configured(&db, 111, now).unwrap(), None);
        assert_eq!(load_bot_flac_configured(&db, 222, now).unwrap(), None);

        // Explicit peer invalidation only follows stale-mapping RPC errors and
        // never crosses account boundaries.
        store_peer(&db, 222, PeerVisibility::Public, "durov", &public, now).unwrap();
        assert!(!invalidate_peer_for_rpc_error(
            &db,
            111,
            PeerVisibility::Public,
            "durov",
            PeerRpcError::Other
        )
        .unwrap());
        assert!(load_peer(&db, 111, PeerVisibility::Public, "durov", now)
            .unwrap()
            .is_some());
        assert!(invalidate_peer_for_rpc_error(
            &db,
            111,
            PeerVisibility::Public,
            "durov",
            PeerRpcError::from_rpc_name("CHANNEL_INVALID")
        )
        .unwrap());
        assert_eq!(
            load_peer(&db, 111, PeerVisibility::Public, "durov", now).unwrap(),
            None
        );
        assert_eq!(
            load_peer(&db, 222, PeerVisibility::Public, "durov", now).unwrap(),
            Some(public)
        );
        assert!(invalidate_peer_for_rpc_error(
            &db,
            222,
            PeerVisibility::Public,
            "durov",
            PeerRpcError::from_rpc_name("USERNAME_NOT_OCCUPIED")
        )
        .unwrap());
        assert_eq!(
            load_peer(&db, 222, PeerVisibility::Public, "durov", now).unwrap(),
            None
        );
    }

    #[test]
    fn telegram_cache_isrc_ttl() {
        let db = memory_db();
        let now = 1_000_000;

        assert_eq!(
            normalize_isrc(" us-abc-12-34567 "),
            Some("USABC1234567".to_string())
        );
        assert_eq!(normalize_isrc("too-short"), None);
        assert_eq!(
            load_deezer_id_for_isrc(&db, "US-ABC-12-34567", now).unwrap(),
            None
        );

        assert!(store_deezer_id_for_isrc(&db, "us-abc-12-34567", 12_345, now).unwrap());
        assert_eq!(
            load_deezer_id_for_isrc(&db, "USABC1234567", now + ISRC_TTL_SECONDS - 1).unwrap(),
            Some(12_345)
        );
        assert_eq!(
            load_deezer_id_for_isrc(&db, "USABC1234567", now + ISRC_TTL_SECONDS).unwrap(),
            None
        );

        // Invalid ISRCs and non-positive ids are never written; the existing
        // successful entry stays untouched.
        assert!(!store_deezer_id_for_isrc(&db, "not-an-isrc", 1, now).unwrap());
        assert_eq!(
            load_deezer_id_for_isrc(&db, "not-an-isrc", now).unwrap(),
            None
        );
        assert!(!store_deezer_id_for_isrc(&db, "USABC1234567", 0, now).unwrap());
        assert_eq!(
            load_deezer_id_for_isrc(&db, "USABC1234567", now).unwrap(),
            Some(12_345)
        );
    }

    #[test]
    fn telegram_cache_hard_miss_force_expiry() {
        let db = memory_db();
        let now = 2_000_000;
        let track = "deezer:123";

        assert!(!telegram_hard_miss(&db, track, 111, now, false).unwrap());
        record_telegram_hard_miss(&db, track, 111, now).unwrap();
        assert!(telegram_hard_miss(&db, track, 111, now, false).unwrap());

        // force bypasses lookup only; the row survives for the next probe.
        assert!(!telegram_hard_miss(&db, track, 111, now, true).unwrap());
        assert!(telegram_hard_miss(&db, track, 111, now, false).unwrap());

        // 10-day TTL, checked at the exact boundary.
        assert!(
            telegram_hard_miss(&db, track, 111, now + HARD_MISS_TTL_SECONDS - 1, false).unwrap()
        );
        assert!(!telegram_hard_miss(&db, track, 111, now + HARD_MISS_TTL_SECONDS, false).unwrap());

        // Account-scoped recording key: a miss for one account never hides the
        // track from another account.
        record_telegram_hard_miss(&db, track, 111, now).unwrap();
        assert!(!telegram_hard_miss(&db, track, 222, now, false).unwrap());
        let key = hard_miss_recording_key(track, 111);
        assert!(key.starts_with(track));
        assert_eq!(
            db::source_ledger_get(&db, &key, TELEGRAM_SOURCE, now)
                .unwrap()
                .as_deref(),
            Some(HARD_MISS_STATUS)
        );

        assert!(clear_telegram_hard_miss(&db, track, 111).unwrap());
        assert!(!telegram_hard_miss(&db, track, 111, now, false).unwrap());
    }
}
