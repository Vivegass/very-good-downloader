//! Conservative process-local API rate-limit policy; no request or retry execution.
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ApiFailure {
    Cancelled,
    Deferred { retry_after: Option<u32> },
    Timeout,
    Network,
    Authorization,
    Restricted,
    Expired,
    InvalidRequest,
    Server,
    UnknownRpc { code: i32 },
}

/// Deliberately never interprets these errors as proof of resource absence.
pub(crate) fn classify_rpc(code: i32, name: &str, wait: Option<u32>) -> ApiFailure {
    if matches!(code, 420 | 429) {
        // Only documented rate-wait names carry a reliable duration. For an
        // unknown 420/429, do not treat a numeric suffix as permission to retry.
        let known = matches!(name, "FLOOD_WAIT" | "FLOOD_PREMIUM_WAIT" | "SLOWMODE_WAIT" | "FLOOD_TEST_PHONE_WAIT");
        return ApiFailure::Deferred { retry_after: wait.filter(|s| known && *s > 0) };
    }
    match name {
        "FILE_REFERENCE_EXPIRED" | "FILE_REFERENCE_INVALID" | "AUTH_TOKEN_EXPIRED"
        | "PHONE_CODE_EXPIRED" => ApiFailure::Expired,
        "AUTH_KEY_UNREGISTERED" | "AUTH_KEY_INVALID" | "SESSION_REVOKED" | "SESSION_EXPIRED"
        | "SESSION_PASSWORD_NEEDED" | "AUTH_KEY_DUPLICATED" => ApiFailure::Authorization,
        "CHANNEL_PRIVATE" | "CHAT_WRITE_FORBIDDEN" | "USER_BANNED_IN_CHANNEL"
        | "USER_PRIVACY_RESTRICTED" | "CHAT_ADMIN_REQUIRED" => ApiFailure::Restricted,
        "TIMEOUT" | "RPC_CALL_FAIL_TIMEOUT" => ApiFailure::Timeout,
        _ => match code {
            401 => ApiFailure::Authorization,
            403 => ApiFailure::Restricted,
            400 => ApiFailure::InvalidRequest,
            500..=599 => ApiFailure::Server,
            _ => ApiFailure::UnknownRpc { code },
        },
    }
}

/// The legacy transport zero sentinel means unknown, not zero wait.
pub(crate) fn merge_wait_seconds(a: u32, b: u32) -> u32 {
    if a == 0 || b == 0 { 0 } else { a.max(b) }
}

/// A missing/zero retry-after is not permission to send another request.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) enum Cooldown {
    #[default]
    Clear,
    Until(Instant),
    Unknown,
}
impl Cooldown {
    pub(crate) fn observe(&mut self, now: Instant, retry_after: Option<u32>) {
        let until = retry_after.filter(|s| *s > 0)
            .and_then(|s| now.checked_add(Duration::from_secs(u64::from(s))));
        *self = match (*self, until) {
            (Self::Unknown, _) | (_, None) => Self::Unknown,
            (Self::Until(old), Some(next)) => Self::Until(old.max(next)),
            (Self::Clear, Some(next)) => Self::Until(next),
        };
    }

    /// Admission only: no sleeping, automatic replay or alternate account.
    /// Round remaining seconds upwards so the displayed value never under-waits.
    pub(crate) fn check(self, now: Instant, cancelled: bool) -> Result<(), ApiFailure> {
        if cancelled { return Err(ApiFailure::Cancelled); }
        match self {
            Self::Unknown => Err(ApiFailure::Deferred { retry_after: None }),
            Self::Until(end) if end > now => {
                let left = end.duration_since(now);
                let seconds = left.as_secs().saturating_add(u64::from(left.subsec_nanos() != 0));
                Err(ApiFailure::Deferred { retry_after: Some(seconds.min(u64::from(u32::MAX)) as u32) })
            }
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unknown_aggregation_dominates_known_wait() {
        assert_eq!(merge_wait_seconds(0, 60), 0);
        assert_eq!(merge_wait_seconds(60, 0), 0);
        assert_eq!(merge_wait_seconds(60, 1), 60);
        assert_eq!(merge_wait_seconds(1, 60), 60);
    }

    #[test]
    fn known_cooldown_does_not_admit_early() {
        let now = Instant::now();
        let mut gate = Cooldown::default();
        gate.observe(now, Some(21));
        assert_eq!(gate.check(now + Duration::from_millis(20_999), false), Err(ApiFailure::Deferred { retry_after: Some(1) }));
        assert_eq!(gate.check(now + Duration::from_secs(21), false), Ok(()));
    }
    #[test]
    fn later_short_wait_never_shortens_existing_limit() {
        let now = Instant::now();
        let mut gate = Cooldown::default();
        gate.observe(now, Some(30)); gate.observe(now + Duration::from_secs(1), Some(2));
        assert_eq!(gate.check(now + Duration::from_secs(3), false), Err(ApiFailure::Deferred { retry_after: Some(27) }));
        gate.observe(now + Duration::from_secs(3), Some(50));
        assert_eq!(gate.check(now + Duration::from_secs(4), false), Err(ApiFailure::Deferred { retry_after: Some(49) }));
    }
    #[test]
    fn unknown_wait_stays_deferred_and_cancel_wins() {
        let now = Instant::now();
        let mut gate = Cooldown::default();
        gate.observe(now, Some(0)); gate.observe(now, Some(5));
        assert_eq!(gate.check(now + Duration::from_secs(1000), false), Err(ApiFailure::Deferred { retry_after: None }));
        assert_eq!(gate.check(now, true), Err(ApiFailure::Cancelled));
    }
    #[test]
    fn api_failure_categories_are_not_absence() {
        assert_eq!(classify_rpc(420, "FLOOD_WAIT", Some(30)), ApiFailure::Deferred { retry_after: Some(30) });
        assert_eq!(classify_rpc(420, "FLOOD_WAIT", None), ApiFailure::Deferred { retry_after: None });
        assert_eq!(classify_rpc(420, "FLOOD_PREMIUM_WAIT", Some(7)), ApiFailure::Deferred { retry_after: Some(7) });
        assert_eq!(classify_rpc(420, "SLOWMODE_WAIT", Some(7)), ApiFailure::Deferred { retry_after: Some(7) });
        assert_eq!(classify_rpc(429, "UNKNOWN_RATE_LIMIT", Some(7)), ApiFailure::Deferred { retry_after: None });
        assert_eq!(classify_rpc(401, "SESSION_REVOKED", None), ApiFailure::Authorization);
        assert_eq!(classify_rpc(403, "CHANNEL_PRIVATE", None), ApiFailure::Restricted);
        assert_eq!(classify_rpc(400, "FILE_REFERENCE_EXPIRED", None), ApiFailure::Expired);
        assert_eq!(classify_rpc(408, "TIMEOUT", None), ApiFailure::Timeout);
        assert_eq!(classify_rpc(503, "SERVER_UNKNOWN", None), ApiFailure::Server);
        assert_eq!(classify_rpc(400, "SOME_INVALID", None), ApiFailure::InvalidRequest);
        assert_eq!(classify_rpc(404, "UNKNOWN", None), ApiFailure::UnknownRpc { code: 404 });
        assert_ne!(ApiFailure::Network, ApiFailure::Timeout);
    }
}
