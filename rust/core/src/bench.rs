//! Глубокий бенчмарк источников и пайплайна (`vgd bench`): каждый трек принудительно
//! прогоняется через КАЖДЫЙ источник по отдельности (мимо каскадного раннего выхода),
//! фазы замеряются изолированно (`Instant`), ожидание рейт-лимитера и базовый RTT сети
//! вынесены за скобки, сырые записи пишутся в `bench_raw.jsonl` (resume после обрывов),
//! сводка — в `bench_summary.md` / `bench_summary.json`.
//!
//! Методика и допущения (честно):
//! * yt-dlp-источники (vk/yandex/ytmusic/soundcloud/audius/youtube) идут тем же путём,
//!   что и каскад: поиск+info измеряются отдельно от скачивания; берётся первый кандидат,
//!   который скачался (антифейк и фингерпринт меряет раннер уже после, одинаково для всех).
//! * Прямые источники (deezer/hires/khinsider/ia/netease/zvuk/bandcamp/hitmoz/soulseek/trackers)
//!   зовут существующие `music_*_track`: их внутренняя граница «поиск/скачивание» одним
//!   вызовом не видна, поэтому раннер ставит поллинг-поток на каталог попытки — момент
//!   появления первого байта на диске ≈ конец поиска (разрешение ~5 мс). Ремукс/теги
//!   внутри таких вызовов (ia/khinsider/bandcamp) остаются внутри `t_download_ms`.
//! * Глубина звука и апсэмпл замеряются ДО удаления файла; антифейк — штатный
//!   `media::is_authentic_lossless`, но вердикт применяется только к lossless-файлам
//!   (как в каскаде `anti_fake_ok`), время анализа пишется всегда.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::accounts;
use crate::music::Track;
use crate::settings::Settings;
use crate::i18n::tr;
use crate::tr_format;

pub mod verification;

// ---------------------------------------------------------------------------
// Конфигурация и фазы
// ---------------------------------------------------------------------------

/// Режим запроса к источнику: `flac` — строгий lossless (lossy-источники всё равно
/// отдадут нативный максимум: так меряет их `music_download`), `as-is` — «как есть».
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BenchFormat {
    Flac,
    AsIs,
}

impl BenchFormat {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "flac" => Ok(Self::Flac),
            "as-is" | "best" | "asis" => Ok(Self::AsIs),
            other => Err(tr_format!("--format: ожидается flac или as-is, а не «{other}»", "--format: expected flac or as-is, not «{other}»"
            )),
        }
    }
    /// Значение `Settings.music_format`.
    pub fn settings_value(self) -> &'static str {
        match self {
            Self::Flac => "flac",
            Self::AsIs => "best",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Flac => "flac",
            Self::AsIs => "as-is",
        }
    }
}

pub struct BenchOptions {
    /// Папка артефактов (`bench_raw.jsonl`, `bench_summary.*`, `tmp/`, `files/`).
    pub out_dir: PathBuf,
    /// Ограничение числа треков (None — все).
    pub limit: Option<usize>,
    /// Ключи источников из `accounts::SOURCES` (пусто — все 16).
    pub sources: Vec<String>,
    pub format: BenchFormat,
    /// Не удалять скачанные файлы (по умолчанию удаляются сразу после замеров).
    pub keep_files: bool,
    /// Дописывать в существующий `bench_raw.jsonl`, пропуская готовые пары (по умолчанию вкл).
    pub resume: bool,
    /// Подпись прогона (URL/путь списка) — в сводку.
    pub label: String,
}

/// Фазы одной попытки, которые заполняет `music_dl::bench_try_source`
/// (антифейк и фингерпринт досчитывает раннер одинаково для всех источников).
#[derive(Clone, Copy, Debug, Default)]
pub struct PhaseTimings {
    pub search_ms: u64,
    pub download_ms: u64,
    pub remux_ms: u64,
    pub tagging_ms: u64,
}

impl PhaseTimings {
    pub fn add_search(&mut self, d: Duration) {
        self.search_ms += d.as_millis() as u64;
    }
    pub fn add_download(&mut self, d: Duration) {
        self.download_ms += d.as_millis() as u64;
    }
    pub fn total_active(&self) -> u64 {
        self.search_ms + self.download_ms + self.remux_ms + self.tagging_ms
    }
}

/// Успешная попытка одного источника: путь к скачанному файлу и происхождение.
pub struct BenchAttempt {
    pub path: PathBuf,
    pub from: String,
    pub url: String,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct TelegramBenchAnalysis {
    pub fft: verification::FftVerdict,
    pub similarity: Option<f32>,
    pub reference_available: bool,
    pub fft_ms: u64,
    pub fingerprint_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TelegramBenchFailure {
    NoMatch,
    ReviewRequired,
    FloodWait { seconds: u32 },
    Cancelled,
    Paused,
    Network,
    Access,
    RejectedCandidate,
    Other,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct TelegramBenchEvidence {
    pub analysis: Option<TelegramBenchAnalysis>,
    pub failure: Option<TelegramBenchFailure>,
}

impl TelegramBenchEvidence {
    #[cfg(feature = "p2p")]
    pub(crate) fn set_analysis(&mut self, analysis: TelegramBenchAnalysis) {
        self.analysis = Some(analysis);
    }

    pub(crate) fn set_failure(&mut self, failure: TelegramBenchFailure) {
        self.failure = match (self.failure, failure) {
            (_, TelegramBenchFailure::Cancelled) => Some(TelegramBenchFailure::Cancelled),
            (Some(TelegramBenchFailure::Cancelled), _) => self.failure,
            (Some(TelegramBenchFailure::FloodWait { seconds: 0 }), _) => self.failure,
            (_, TelegramBenchFailure::FloodWait { seconds: 0 }) => Some(failure),
            (Some(TelegramBenchFailure::ReviewRequired), _) | (_, TelegramBenchFailure::ReviewRequired) => Some(TelegramBenchFailure::ReviewRequired),
            (
                Some(TelegramBenchFailure::FloodWait { seconds: old }),
                TelegramBenchFailure::FloodWait { seconds },
            ) => Some(TelegramBenchFailure::FloodWait {
                seconds: if old == 0 || seconds == 0 { 0 } else { old.max(seconds) },
            }),
            (_, flood @ TelegramBenchFailure::FloodWait { .. }) => Some(flood),
            (Some(existing), _) => Some(existing),
            (_, failure) => Some(failure),
        };
    }

    pub(crate) fn outcome(self) -> &'static str {
        match self.failure {
            Some(TelegramBenchFailure::ReviewRequired) => "review_required",
            Some(TelegramBenchFailure::FloodWait { .. }) => OUT_RATE,
            Some(TelegramBenchFailure::Cancelled) => "cancelled",
            Some(TelegramBenchFailure::Paused) => "paused",
            Some(TelegramBenchFailure::Network) => OUT_NET,
            Some(TelegramBenchFailure::Access) => "access_error",
            Some(TelegramBenchFailure::RejectedCandidate) => "rejected_candidate",
            Some(TelegramBenchFailure::NoMatch) => OUT_NOT_FOUND,
            Some(TelegramBenchFailure::Other) | None => "source_error",
        }
    }

    pub(crate) fn fail_reason(self) -> String {
        match self.failure {
            Some(TelegramBenchFailure::ReviewRequired) => crate::downloader::DlError::ReviewRequired.to_string(),
            Some(TelegramBenchFailure::FloodWait { seconds: 0 }) => crate::downloader::DlError::Deferred { retry_after: None }.to_string(),
            Some(TelegramBenchFailure::FloodWait { seconds }) => tr_format!("FLOOD_WAIT: Telegram, подождите {seconds} с", "FLOOD_WAIT: Telegram, wait {seconds}s"),
            Some(TelegramBenchFailure::Cancelled) => tr("отменено", "cancelled").into(),
            Some(TelegramBenchFailure::Paused) => tr("источник приостановлен", "source paused").into(),
            Some(TelegramBenchFailure::Network) => tr("ошибка сети Telegram", "Telegram network error").into(),
            Some(TelegramBenchFailure::Access) => tr("нет доступа к Telegram", "Telegram access unavailable").into(),
            Some(TelegramBenchFailure::RejectedCandidate) => tr("кандидат не прошёл проверку", "candidate failed verification").into(),
            Some(TelegramBenchFailure::NoMatch) => tr("подходящий трек не найден", "no matching track found").into(),
            Some(TelegramBenchFailure::Other) => tr("ошибка источника Telegram", "Telegram source error").into(),
            None => String::new(),
        }
    }

}

#[derive(Default)]
pub(crate) struct TelegramCooldown {
    unknown: bool,
    deadline: Option<Instant>,
}

impl TelegramCooldown {
    pub(crate) fn defer(&mut self, seconds: u32, now: Instant) {
        if seconds == 0 { self.unknown = true; return; }
        let deadline = now + Duration::from_secs(u64::from(seconds));
        if self.deadline.is_none_or(|current| deadline > current) {
            self.deadline = Some(deadline);
        }
    }

    pub(crate) fn remaining(&self, now: Instant) -> Duration {
        if self.unknown { return Duration::MAX; }
        self.deadline
            .map(|deadline| deadline.saturating_duration_since(now))
            .unwrap_or_default()
    }
}

fn telegram_deferred_record(
    track: &Track,
    track_idx: usize,
    remaining: Duration,
    reference_available: bool,
    reference_build_ms: u64,
    reference_source: &str,
) -> BenchRecord {
    let mut record = BenchRecord::new(track, track_idx, "telegram");
    let mut pause = TelegramBenchEvidence::default();
    pause.set_failure(TelegramBenchFailure::Paused);
    record.outcome = pause.outcome().into();
    record.fail_reason = if remaining == Duration::MAX {
        crate::downloader::DlError::Deferred { retry_after: None }.to_string()
    } else { tr_format!(
        "Telegram отложен на {} с после FLOOD_WAIT",
        "Telegram deferred for {}s after FLOOD_WAIT",
        remaining.as_secs_f64().ceil() as u64
    ) };
    record.baseline_rtt_ms = None;
    record.t_ref_build_ms = reference_build_ms;
    record.ref_source = reference_source.to_string();
    record.reference_available = Some(reference_available);
    record
}

pub(crate) fn analyze_telegram_candidate(
    fft: impl FnOnce() -> verification::FftVerdict,
    fingerprint: impl FnOnce() -> (Option<f32>, bool),
) -> TelegramBenchAnalysis {
    let fft_started = Instant::now();
    let fft = fft();
    let fft_ms = fft_started.elapsed().as_millis() as u64;
    let fingerprint_started = Instant::now();
    let (similarity, reference_available) = fingerprint();
    let fingerprint_ms = fingerprint_started.elapsed().as_millis() as u64;
    TelegramBenchAnalysis {
        fft,
        similarity,
        reference_available,
        fft_ms,
        fingerprint_ms,
    }
}

pub(crate) fn telegram_candidate_should_replace<T: Ord>(
    candidate_score: T,
    current_best: Option<T>,
) -> bool {
    current_best.is_none_or(|best| candidate_score > best)
}

pub(crate) fn telegram_should_use_bot(channel_match: bool, bot_enabled: bool) -> bool {
    bot_enabled && !channel_match
}

pub(crate) fn telegram_attempt_should_stop(failure: Option<TelegramBenchFailure>) -> bool {
    matches!(
        failure,
        Some(TelegramBenchFailure::ReviewRequired | TelegramBenchFailure::FloodWait { .. } | TelegramBenchFailure::Cancelled)
    )
}

// ---------------------------------------------------------------------------
// Запись бенчмарка (строка bench_raw.jsonl)
// ---------------------------------------------------------------------------

pub const OUT_OK: &str = "ok_authentic";
pub const OUT_FAKE: &str = "rejected_fake_spectrum";
pub const OUT_FP: &str = "rejected_wrong_audio_fp";
pub const OUT_NOT_FOUND: &str = "not_found";
pub const OUT_PAID: &str = "skipped_paid";
pub const OUT_RATE: &str = "rate_limited_cooldown";
pub const OUT_NET: &str = "net_error";
pub const OUT_INACTIVE: &str = "inactive_unconfigured";
pub const OUT_UNVERIFIED: &str = "unverified";
pub const OUT_UNREADABLE: &str = "rejected_unreadable";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VerificationState {
    Pending,
    Confirmed,
    Unverified,
    Rejected,
    #[default]
    Historical,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BenchRecord {
    /// 1-based индекс трека; 0 — служебная запись неактивного источника (один раз).
    pub track_idx: usize,
    pub artist: String,
    pub title: String,
    pub isrc: Option<String>,
    pub want_duration_s: Option<f64>,
    pub source: String,
    /// Построение эталона (один раз на трек; в `t_total_active_ms` не входит).
    pub t_ref_build_ms: u64,
    pub ref_source: String,
    pub baseline_rtt_ms: Option<u64>,
    pub t_throttle_wait_ms: u64,
    pub t_search_ms: u64,
    /// `max(0, t_search_ms - baseline_rtt_ms)`.
    pub t_search_net_adjusted_ms: u64,
    pub t_download_ms: u64,
    /// Задел под TTFB (сейчас не измеряется отдельно — `null`).
    pub ttfb_ms: Option<u64>,
    /// МБ/с по `file_size_bytes / t_download`.
    pub download_mbps: Option<f64>,
    pub t_remux_encode_ms: u64,
    pub t_anti_fake_ms: u64,
    pub t_fingerprint_ms: u64,
    pub t_tagging_ms: u64,
    /// Сумма активных фаз без `t_throttle_wait_ms` и без `t_ref_build_ms`.
    pub t_total_active_ms: u64,
    pub outcome: String,
    pub fail_reason: String,
    #[serde(default)]
    pub verification_state: VerificationState,
    #[serde(default)]
    pub downloaded_file: bool,
    #[serde(default)]
    pub reference_available: Option<bool>,
    #[serde(default)]
    pub verification_reasons: Vec<String>,
    pub container_codec: Option<String>,
    pub file_size_bytes: Option<u64>,
    pub actual_duration_s: Option<f64>,
    pub sample_rate_hz: Option<u32>,
    pub declared_bit_depth: Option<u32>,
    pub effective_bit_depth: Option<u32>,
    pub is_padded_24bit: bool,
    pub is_upsampled_hires: bool,
    pub fingerprint_similarity: Option<f32>,
}

impl BenchRecord {
    pub fn new(track: &Track, track_idx: usize, source: &str) -> Self {
        Self {
            track_idx,
            artist: track.artist.clone(),
            title: track.title.clone(),
            isrc: track.isrc.clone(),
            want_duration_s: track.duration,
            source: source.to_string(),
            t_ref_build_ms: 0,
            ref_source: "none".into(),
            baseline_rtt_ms: None,
            t_throttle_wait_ms: 0,
            t_search_ms: 0,
            t_search_net_adjusted_ms: 0,
            t_download_ms: 0,
            ttfb_ms: None,
            download_mbps: None,
            t_remux_encode_ms: 0,
            t_anti_fake_ms: 0,
            t_fingerprint_ms: 0,
            t_tagging_ms: 0,
            t_total_active_ms: 0,
            outcome: OUT_NOT_FOUND.into(),
            fail_reason: String::new(),
            verification_state: VerificationState::Pending,
            downloaded_file: false,
            reference_available: None,
            verification_reasons: Vec::new(),
            container_codec: None,
            file_size_bytes: None,
            actual_duration_s: None,
            sample_rate_hz: None,
            declared_bit_depth: None,
            effective_bit_depth: None,
            is_padded_24bit: false,
            is_upsampled_hires: false,
            fingerprint_similarity: None,
        }
    }

    pub fn downloaded(&self) -> bool {
        self.downloaded_file
            || (self.verification_state == VerificationState::Historical
                && matches!(self.outcome.as_str(), OUT_OK | OUT_FAKE | OUT_FP))
    }

    pub fn is_lossless_file(&self) -> bool {
        match self.container_codec.as_deref() {
            Some(c) => media_lossless_codec(c),
            None => false,
        }
    }
}

fn media_lossless_codec(codec: &str) -> bool {
    // container_codec в записи уже нормализован (flac/wav — lossless; m4a может быть
    // и AAC, и ALAC — ALAC нормализуется в "flac" только если кодек именно flac;
    // для m4a-ALAC считаем lossless по расширению в пользу источника не рискуем:
    // точный кодек смотрел `probe_downloaded`, см. поле container_codec там же).
    matches!(codec, "flac" | "wav" | "alac" | "ape" | "wv" | "aiff") || codec.starts_with("pcm_")
}

/// Чистое время поиска за вычетом пинга сети; троттл сюда не входит (он отдельное поле).
pub fn adjusted_search_ms(search_ms: u64, baseline_rtt_ms: Option<u64>) -> u64 {
    search_ms.saturating_sub(baseline_rtt_ms.unwrap_or(0))
}

// ---------------------------------------------------------------------------
// Rate limiter (скользящее окно + минимальный интервал стартов)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
pub struct RatePolicy {
    /// Окно подсчёта запросов, сек.
    pub window_secs: u64,
    /// Максимум запросов за окно (0 — без ограничения окна).
    pub max_requests: usize,
    /// Сколько запросов «стоит» одна попытка источника.
    pub cost: usize,
    /// Минимальный интервал между стартами попыток одного источника, мс.
    pub min_start_interval_ms: u64,
}

impl RatePolicy {
    fn window(self) -> Duration {
        Duration::from_secs(self.window_secs)
    }
}

pub fn default_policy_for(source: &str) -> RatePolicy {
    match source {
        // Вежливые интервалы к чужим хостам (1–2 с между стартами к одному хосту).
        "ia" | "soulseek" => RatePolicy {
            window_secs: 0,
            max_requests: 0,
            cost: 1,
            min_start_interval_ms: 2_000,
        },
        "bandcamp" | "hires" => RatePolicy {
            window_secs: 0,
            max_requests: 0,
            cost: 1,
            min_start_interval_ms: 1_500,
        },
        "khinsider" | "zvuk" | "deezer" | "hitmoz" => RatePolicy {
            window_secs: 0,
            max_requests: 0,
            cost: 1,
            min_start_interval_ms: 1_000,
        },
        _ => RatePolicy {
            window_secs: 0,
            max_requests: 0,
            cost: 1,
            min_start_interval_ms: 0,
        },
    }
}

/// Скользящее окно запросов по источникам. Часы подставляются вызывающим
/// (`Instant` параметром) — логика честно тестируется без сна.
#[derive(Default)]
pub struct SourceRateLimiter {
    history: HashMap<String, VecDeque<Instant>>,
    last_start: HashMap<String, Instant>,
    policies: HashMap<String, RatePolicy>,
}

impl SourceRateLimiter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_policy(mut self, source: &str, policy: RatePolicy) -> Self {
        self.policies.insert(source.to_string(), policy);
        self
    }

    fn policy(&self, source: &str) -> RatePolicy {
        self.policies
            .get(source)
            .copied()
            .unwrap_or_else(|| default_policy_for(source))
    }

    /// Сколько ждать от `now`, чтобы старт попытки не нарушил окно и интервал.
    pub fn wait_for(&self, source: &str, now: Instant) -> Duration {
        let pol = self.policy(source);
        let mut t = now;
        if pol.min_start_interval_ms > 0 {
            if let Some(last) = self.last_start.get(source) {
                let earliest = *last + Duration::from_millis(pol.min_start_interval_ms);
                if earliest > t {
                    t = earliest;
                }
            }
        }
        if pol.max_requests > 0 && pol.cost > 0 && pol.window_secs > 0 {
            let window = pol.window();
            loop {
                let Some(hist) = self.history.get(source) else {
                    break;
                };
                let in_window: Vec<Instant> = hist
                    .iter()
                    .copied()
                    .filter(|x| *x + window > t && *x <= t)
                    .collect();
                let cnt = in_window.len();
                if cnt + pol.cost <= pol.max_requests {
                    break;
                }
                // Устаревание самых старых запросов из окна по одному.
                let excess = cnt + pol.cost - pol.max_requests;
                let expire_at = in_window[excess - 1] + window;
                if expire_at <= t {
                    break;
                }
                t = expire_at;
            }
        }
        t.duration_since(now)
    }

    /// Зафиксировать старт попытки в момент `at` (вызывать после ожидания).
    pub fn acquire(&mut self, source: &str, at: Instant) {
        let pol = self.policy(source);
        self.last_start.insert(source.to_string(), at);
        if pol.max_requests > 0 {
            let hist = self.history.entry(source.to_string()).or_default();
            for _ in 0..pol.cost.max(1) {
                hist.push_back(at);
            }
            // Подрезаем давно устаревшее, чтобы история не росла на 100 треках.
            if pol.window_secs > 0 {
                let window = pol.window();
                while hist.front().is_some_and(|x| *x + window <= at) {
                    hist.pop_front();
                }
            }
        }
    }

    /// Реальное ожидание + фиксация; возвращает, сколько проспали.
    pub fn wait_and_acquire(&mut self, source: &str) -> Duration {
        let wait = self.wait_for(source, Instant::now());
        if wait > Duration::ZERO {
            std::thread::sleep(wait);
        }
        self.acquire(source, Instant::now());
        wait
    }
}

// ---------------------------------------------------------------------------
// Базовая задержка сети (RTT) по хостам источников
// ---------------------------------------------------------------------------

/// Хост для RTT-замера источника (TCP-connect к 443 ×3, медиана).
pub fn baseline_host(source: &str) -> &'static str {
    match source {
        "telegram" | "netease" => "N/A",
        "hires" => "N/A",
        "deezer" => "api.deezer.com",
        "ia" => "archive.org",
        "bandcamp" => "bandcamp.com",
        "hitmoz" => "hitmoz.org",
        "khinsider" => "downloads.khinsider.com",
        "yandex" => "music.yandex.ru",
        "vk" => "vk.com",
        "zvuk" => "zvuk.com",
        "ytmusic" => "music.youtube.com",
        "youtube" => "youtube.com",
        "soundcloud" => "soundcloud.com",
        "audius" => "audius.co",
        _ => "apple.com",
    }
}

pub fn measure_baseline_rtt_ms(source: &str) -> Option<u64> {
    let host = baseline_host(source);
    if host == "N/A" {
        return None;
    }
    let addr = format!("{host}:443");
    let mut samples: Vec<u64> = Vec::new();
    for _ in 0..3 {
        let sock = match std::net::ToSocketAddrs::to_socket_addrs(&addr.as_str()) {
            Ok(mut it) => it.next(),
            Err(_) => None,
        };
        let Some(sock) = sock else { continue };
        let t0 = Instant::now();
        if std::net::TcpStream::connect_timeout(&sock, Duration::from_secs(5)).is_ok() {
            samples.push(t0.elapsed().as_millis() as u64);
        }
    }
    if samples.is_empty() {
        return None;
    }
    samples.sort_unstable();
    Some(samples[samples.len() / 2])
}

// ---------------------------------------------------------------------------
// Доступность источников (inactive_unconfigured без пустых прогонов)
// ---------------------------------------------------------------------------

pub fn source_available(s: &Settings, key: &str) -> bool {
    match key {
        // Аккаунтные: вход + настройка поиска (как в каскаде).
        "vk" | "yandex" => accounts::active(s, key),
        "netease" => accounts::netease_ready(s),
        "soulseek" => {
            cfg!(feature = "p2p")
                && !s.slsk_username.trim().is_empty()
                && !s.slsk_password.trim().is_empty()
        }
        "trackers" => cfg!(feature = "p2p"),
        "zvuk" => accounts::active(s, key),
        "khinsider" => crate::khinsider_dl::state_ready(),
        // Публичные без входа: поиск работает и без аккаунта (аккаунт лишь повышает качество).
        _ => accounts::SOURCES.iter().any(|(k, _)| *k == key),
    }
}

fn telegram_bench_available(s: &Settings, injected_session_ready: Option<bool>) -> bool {
    if !cfg!(feature = "p2p") {
        return false;
    }
    if !telegram_auth_configured(s) {
        return false;
    }
    if !s.telegram_channels_enabled && !s.telegram_bot_enabled {
        return false;
    }
    if s.effective_music_preset() == crate::settings::MusicPreset::Medium {
        return false;
    }
    injected_session_ready.unwrap_or_else(|| accounts::active(s, "telegram"))
}

#[cfg(feature = "p2p")]
fn telegram_auth_configured(s: &Settings) -> bool {
    crate::telegram_dl::auth::AuthCredentials::for_settings(s).is_some()
}

#[cfg(not(feature = "p2p"))]
fn telegram_auth_configured(_: &Settings) -> bool {
    false
}

fn source_available_for_bench(
    s: &Settings,
    key: &str,
    format: BenchFormat,
    injected_telegram_session_ready: Option<bool>,
) -> bool {
    if key == "telegram" {
        format == BenchFormat::Flac
            && telegram_bench_available(s, injected_telegram_session_ready)
    } else {
        source_available(s, key)
    }
}

fn partition_bench_sources(
    s: &Settings,
    requested: &[String],
    format: BenchFormat,
) -> (Vec<String>, Vec<String>) {
    requested
        .iter()
        .cloned()
        .partition(|key| source_available_for_bench(s, key, format, None))
}

pub fn inactive_reason(s: &Settings, key: &str) -> String {
    match key {
        "netease" => tr(
            "нужна настройка cookie NetEase или пула шлюзов",
            "NetEase cookie or gateway pool configuration required",
        )
        .to_string(),
        "telegram" => tr("Telegram не настроен для этого пресета, сборки или формата", "Telegram is unavailable for this preset, build, or format").to_string(),
        "vk" => tr("не выполнен вход VK или поиск VK выключен", "not signed in to VK or VK search is off").to_string(),
        "yandex" => tr("не выполнен вход Яндекс Музыки или источник выключен", "not signed in to Yandex Music or source is off").to_string(),
        "zvuk" => tr("нет токена «Звука» (zvuk_token)", "no «Zvuk» token (zvuk_token)").to_string(),
        "khinsider" => tr("проверка Cloudflare не пройдена (state != ready)", "Cloudflare check incomplete (state != ready)").to_string(),
        "soulseek" => {
            if cfg!(feature = "p2p") {
                tr("нет входа Soulseek (username/password)", "not signed in to Soulseek (username/password)").to_string()
            } else {
                tr("P2P нет в этой сборке", "P2P unavailable in this build").to_string()
            }
        }
        "trackers" => tr("P2P нет в этой сборке", "P2P unavailable in this build").to_string(),
        _ => {
            let _ = s;
            tr("источник недоступен в этой конфигурации", "source unavailable in this configuration").to_string()
        }
    }
}

fn inactive_reason_for_bench(s: &Settings, key: &str, format: BenchFormat) -> String {
    if key == "telegram" && format != BenchFormat::Flac {
        tr("Telegram в бенчмарке поддерживает только формат flac", "Telegram benchmark supports only the flac format").to_string()
    } else {
        inactive_reason(s, key)
    }
}

/// Разобрать `--sources a,b,c`: валидация по `accounts::SOURCES`, дедуп, порядок сохранить.
pub fn parse_sources(csv: &str) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for k in csv.split(',').map(str::trim).filter(|k| !k.is_empty()) {
        if !accounts::SOURCES.iter().any(|(key, _)| *key == k) {
            return Err(tr_format!("неизвестный источник «{k}»; доступные: {}", "unknown source «{k}»; available: {}",
                accounts::SOURCES
                    .iter()
                    .map(|(key, _)| *key)
                    .collect::<Vec<_>>()
                    .join(",")
            ));
        }
        if !out.iter().any(|x| x == k) {
            out.push(k.to_string());
        }
    }
    if out.is_empty() {
        return Err(tr("--sources: список источников пуст", "--sources: empty source list").into());
    }
    Ok(out)
}

pub fn all_source_keys() -> Vec<String> {
    accounts::SOURCES
        .iter()
        .map(|(k, _)| k.to_string())
        .collect()
}

// ---------------------------------------------------------------------------
// Детектор эффективной разрядности (фейковый 24-bit padding) и апсэмпла
// ---------------------------------------------------------------------------

/// Эффективная разрядность по сэмплам `s32le` и детектор апсэмпла живут в
/// `media.rs` (общий модуль, им пользуется и турнир Hi-Res в загрузчике).
pub use crate::media::{
    decode_f32_middle, decode_s32_middle, effective_bit_depth, is_upsampled_hires,
};

/// Старое имя спектрального апсэмпл-чека — теперь обёртка над `media`.
pub fn is_upsampled(samples: &[f32], sample_rate: u32) -> bool {
    is_upsampled_hires(samples, sample_rate)
}

// ---------------------------------------------------------------------------
// Зонд скачанного файла (глубина до удаления)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct AudioProbe {
    pub container_codec: String,
    pub file_size_bytes: u64,
    pub actual_duration_s: f64,
    pub sample_rate_hz: u32,
    pub declared_bit_depth: u32,
    /// Сырой кодек ffmpeg (`flac`, `pcm_s24le`, `aac`, `opus`…) — для lossless-решения.
    pub raw_codec: String,
}

fn declared_bits(codec: &str, audio_line: &str) -> u32 {
    let line = audio_line.to_ascii_lowercase();
    for bits in [32u32, 24, 16] {
        if line.contains(&format!("({bits} bit)")) || line.contains(&format!("({bits}bit)")) {
            return bits;
        }
    }
    let c = codec.trim().to_ascii_lowercase();
    if c.contains("s24") || c.contains("24le") || c.contains("_24") {
        return 24;
    }
    if c.contains("s16") || c.contains("16le") || c.contains("_16") {
        return 16;
    }
    if c.contains("s32") || c.contains("32le") || c.contains("fltp") || c.contains("f32") {
        return 32;
    }
    if line.contains("s24") {
        return 24;
    }
    if line.contains("s32") {
        return 32;
    }
    if line.contains("s16") {
        return 16;
    }
    // Без явного указания (lossy) разрядность контейнера не заявляем.
    0
}

/// Сведения о файле по `ffmpeg -i` (без ffprobe, как остальная программа).
pub fn probe_downloaded(path: &Path) -> AudioProbe {
    let mut probe = AudioProbe {
        file_size_bytes: std::fs::metadata(path).map(|m| m.len()).unwrap_or(0),
        ..Default::default()
    };
    let info = crate::media::probe(path);
    probe.actual_duration_s = info.duration;
    probe.raw_codec.clone_from(&info.audio_codec);
    let text = crate::appinfo::command(crate::appinfo::tool("ffmpeg"))
        .args(["-hide_banner", "-nostdin", "-i"])
        .arg(path)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stderr).into_owned())
        .unwrap_or_default();
    let audio_line = text.lines().find(|l| l.contains(": Audio:")).unwrap_or("");
    // Частота: сегмент «44100 Hz» после запятой.
    probe.sample_rate_hz = audio_line
        .split(',')
        .find_map(|seg| {
            let mut parts = seg.trim().split_whitespace();
            let hz: u32 = parts.next()?.parse().ok()?;
            (parts.next().unwrap_or("") == "Hz").then_some(hz)
        })
        .unwrap_or(0);
    let codec = if probe.raw_codec.is_empty() {
        audio_line
            .split_once(": Audio:")
            .map(|(_, r)| {
                r.trim()
                    .split([',', ' ', '('])
                    .next()
                    .unwrap_or("")
                    .to_ascii_lowercase()
            })
            .unwrap_or_default()
    } else {
        probe.raw_codec.clone()
    };
    probe.declared_bit_depth = declared_bits(&codec, audio_line);
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    probe.container_codec = normalize_container_codec(&codec, &ext);
    probe
}

pub fn normalize_container_codec(codec: &str, ext: &str) -> String {
    let c = codec.trim().to_ascii_lowercase();
    let e = ext.trim_start_matches('.').to_ascii_lowercase();
    if c == "flac" {
        return "flac".into();
    }
    if c.starts_with("pcm_") || e == "wav" {
        return "wav".into();
    }
    if c == "opus" || e == "opus" || e == "ogg" && c == "opus" {
        return "opus".into();
    }
    if c == "mp3" || e == "mp3" {
        return "mp3".into();
    }
    if matches!(c.as_str(), "aac" | "alac") || matches!(e.as_str(), "m4a" | "mp4") {
        return "m4a".into();
    }
    if !e.is_empty() {
        return e;
    }
    c
}

// ---------------------------------------------------------------------------
// Resume: чтение bench_raw.jsonl
// ---------------------------------------------------------------------------

#[derive(Debug)]
pub struct LoadedRaw {
    pub records: Vec<BenchRecord>,
    pub done: HashSet<(usize, String)>,
    /// Последняя строка файла оборвана (нет завершающего перевода строки).
    pub torn_tail: bool,
}

impl LoadedRaw {
    pub fn empty() -> Self {
        Self {
            records: Vec::new(),
            done: HashSet::new(),
            torn_tail: false,
        }
    }
}

/// Накопленные идентификаторы сохранённых строк одного трека: первая строка могла
/// не иметь ISRC или длительности, поэтому сравниваются все доступные значения.
#[derive(Default)]
struct SavedIdentity {
    isrc: Option<String>,
    duration: Option<f64>,
}

impl SavedIdentity {
    fn from_track(t: &Track) -> Self {
        Self {
            isrc: t.isrc.clone(),
            duration: t.duration,
        }
    }

    /// Сверить строку с накопленным. Деталь противоречия нейтральна к языку (данные).
    fn merge(&mut self, rec: &BenchRecord) -> Result<(), String> {
        if let Some(isrc) = rec.isrc.as_deref() {
            match self.isrc.as_deref() {
                Some(prev) if prev != isrc => {
                    return Err(identity_conflict(
                        rec.track_idx,
                        format!("ISRC «{prev}» / «{isrc}»"),
                    ))
                }
                Some(_) => {}
                None => self.isrc = Some(isrc.to_string()),
            }
        }
        if let Some(dur) = rec.want_duration_s {
            match self.duration {
                Some(prev) if (prev - dur).abs() > 0.5 => {
                    return Err(identity_conflict(
                        rec.track_idx,
                        format!("{prev:.1} s / {dur:.1} s"),
                    ))
                }
                Some(_) => {}
                None => self.duration = Some(dur),
            }
        }
        Ok(())
    }
}

fn identity_conflict(track_idx: usize, detail: String) -> String {
    tr_format!(
        "bench_raw.jsonl: идентификаторы трека №{} противоречат друг другу или текущему списку ({}) — raw смешан или повреждён; укажите новый --out",
        "bench_raw.jsonl: track #{} identifiers contradict each other or the current list ({}) — the raw is mixed or damaged; pass a new --out",
        track_idx,
        detail
    )
}

/// Сверить сохранённую строку с текущим списком треков (уже после `--limit`).
fn check_saved_record(rec: &BenchRecord, tracks: &[Track]) -> Result<(), String> {
    if rec.track_idx == 0 {
        return Ok(());
    }
    if tracks
        .get(rec.track_idx - 1)
        .is_none_or(|t| t.artist != rec.artist || t.title != rec.title)
    {
        return Err(tr_format!(
            "bench_raw.jsonl: трек №{} не совпадает с текущим списком (треков: {}) — другой список или --limit; укажите новый --out",
            "bench_raw.jsonl: track #{} doesn't match the current list (tracks: {}) — a different list or --limit; pass a new --out",
            rec.track_idx,
            tracks.len()
        ));
    }
    Ok(())
}

/// Прочитать уже готовые записи; битые строки пропускаются (обрыв мог оставить хвост).
/// Каждая строка сверяется с текущими треками (после `--limit`) ДО дедупликации; повтор
/// пары (трек, источник) учитывается один раз (остаётся последняя).
/// Ошибка, если сохранённые данные несовместимы с текущим прогоном: продолжать нельзя.
pub fn load_existing(raw_path: &Path, tracks: &[Track]) -> Result<LoadedRaw, String> {
    let bytes = match std::fs::read(raw_path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(LoadedRaw::empty()),
        Err(e) => return Err(format!("bench_raw.jsonl: {e}")),
    };
    let torn_tail = !bytes.is_empty() && !bytes.ends_with(b"\n");
    let mut parsed: Vec<BenchRecord> = Vec::new();
    for line in bytes.split(|b| *b == b'\n') {
        let line = line.trim_ascii();
        if line.is_empty() {
            continue;
        }
        if let Ok(rec) = serde_json::from_slice::<BenchRecord>(line) {
            parsed.push(rec);
        }
    }
    // Совместимость проверяется по каждой строке до дедупликации: индекс в пределах
    // текущего списка и идентификаторы трека. ISRC и длительность накапливаются:
    // в первой строке их могло не быть, а поздние могут противоречить.
    let mut identities: HashMap<usize, SavedIdentity> = HashMap::new();
    for rec in &parsed {
        check_saved_record(rec, tracks)?;
        if rec.track_idx == 0 {
            continue;
        }
        let id = identities
            .entry(rec.track_idx)
            .or_insert_with(|| SavedIdentity::from_track(&tracks[rec.track_idx - 1]));
        id.merge(rec)?;
    }
    // Дедупликация пар: на диске может быть повтор, а в памяти и сводке пара
    // должна учитываться один раз (как и в `done`).
    let mut index: HashMap<(usize, String), usize> = HashMap::new();
    let mut records: Vec<BenchRecord> = Vec::new();
    for rec in parsed {
        let key = (rec.track_idx, rec.source.clone());
        match index.get(&key) {
            Some(&pos) => records[pos] = rec,
            None => {
                index.insert(key, records.len());
                records.push(rec);
            }
        }
    }
    let done = index.into_keys().collect();
    Ok(LoadedRaw {
        records,
        done,
        torn_tail,
    })
}

/// Проверить каталог вывода до разрешения плейлиста (CLI) и до запросов источников (ядро).
/// `resume == false` (`--no-resume`) означает новый запуск: старые raw/сводка НЕ удаляются
/// и не затираются, прогон останавливается с предложением указать новый `--out`.
pub fn check_bench_output(out_dir: &Path, resume: bool) -> Result<(), String> {
    if resume {
        // Продолжение файлы не трогает; raw сверяется с текущими треками и
        // источниками в ядре (load_existing) — лишних чтений и preflight в CLI нет.
        return Ok(());
    }
    let existing: Vec<&str> = ["bench_raw.jsonl", "bench_summary.md", "bench_summary.json"]
        .into_iter()
        .filter(|name| out_dir.join(name).exists())
        .collect();
    if existing.is_empty() {
        return Ok(());
    }
    Err(tr_format!(
        "в «{}» уже есть {}: --no-resume начинает новый прогон. Укажите новый --out (старые файлы не тронуты)",
        "«{}» already contains {}: --no-resume starts a fresh run. Pass a new --out (old files are untouched)",
        out_dir.display(),
        existing.join(", ")
    ))
}

/// Открыть `bench_raw.jsonl` на дописывание.
/// Новый запуск создаёт файл атомарно (`create_new`), а не по одному `exists()`:
/// гонка двух процессов не затрёт чужие данные. Продолжение дописывает после обрыва
/// с новой строки, чтобы неполный хвост не склеился с новой записью.
fn open_raw_append(raw_path: &Path, resume: bool, torn_tail: bool) -> Result<std::fs::File, String> {
    if !resume {
        return std::fs::OpenOptions::new()
            .create_new(true)
            .append(true)
            .open(raw_path)
            .map_err(|e| {
                if e.kind() == std::io::ErrorKind::AlreadyExists {
                    tr(
                        "bench_raw.jsonl уже существует: укажите новый --out",
                        "bench_raw.jsonl already exists: pass a new --out",
                    )
                    .to_string()
                } else {
                    format!("bench_raw.jsonl: {e}")
                }
            });
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(raw_path)
        .map_err(|e| format!("bench_raw.jsonl: {e}"))?;
    if torn_tail {
        writeln!(file).map_err(|e| format!("bench_raw.jsonl: {e}"))?;
        file.flush().map_err(|e| format!("bench_raw.jsonl: {e}"))?;
    }
    Ok(file)
}

// ---------------------------------------------------------------------------
// Статистика и сводка
// ---------------------------------------------------------------------------

pub fn percentile(mut values: Vec<f64>, p: f64) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let rank = (p / 100.0 * values.len() as f64).ceil() as usize;
    let idx = rank.saturating_sub(1).min(values.len() - 1);
    Some(values[idx])
}

pub fn median(values: &[f64]) -> Option<f64> {
    percentile(values.to_vec(), 50.0)
}

fn pct(num: usize, den: usize) -> f64 {
    if den == 0 {
        0.0
    } else {
        num as f64 * 100.0 / den as f64
    }
}

fn source_stats(records: &[BenchRecord], source: &str) -> Value {
    let attempts: Vec<&BenchRecord> = records
        .iter()
        .filter(|r| r.source == source && r.track_idx >= 1)
        .collect();
    let n = attempts.len();
    let ok: Vec<&&BenchRecord> = attempts
        .iter()
        .filter(|r| r.outcome == OUT_OK && r.verification_state == VerificationState::Confirmed)
        .collect();
    let downloaded = attempts.iter().filter(|r| r.downloaded()).count();
    let unverified = attempts.iter().filter(|r| r.outcome == OUT_UNVERIFIED).count();
    let unreadable = attempts.iter().filter(|r| r.outcome == OUT_UNREADABLE).count();
    let reference_available = attempts.iter().filter(|r| r.reference_available == Some(true)).count();
    let reference_unavailable = attempts.iter().filter(|r| r.reference_available == Some(false)).count();
    let fake = attempts.iter().filter(|r| r.outcome == OUT_FAKE).count();
    let fp = attempts.iter().filter(|r| r.outcome == OUT_FP).count();
    let net = attempts
        .iter()
        .filter(|r| r.outcome == OUT_NET || r.outcome == OUT_RATE)
        .count();
    let honest_lossless = ok.iter().filter(|r| r.is_lossless_file()).count();
    let hires_real = ok
        .iter()
        .filter(|r| {
            r.effective_bit_depth.unwrap_or(0) >= 24
                && r.sample_rate_hz.unwrap_or(0) >= 88_200
                && !r.is_upsampled_hires
        })
        .count();
    let padded = ok.iter().filter(|r| r.is_padded_24bit).count();
    // Throughput and active-time ranking describe confirmed results only. The
    // hit-rate denominator remains all attempts, including unverified ones.
    let confirmed: Vec<&&BenchRecord> = ok.clone();
    let search_adj: Vec<f64> = confirmed
        .iter()
        .map(|r| r.t_search_net_adjusted_ms as f64)
        .collect();
    let mbps: Vec<f64> = confirmed.iter().filter_map(|r| r.download_mbps).collect();
    let totals: Vec<f64> = confirmed
        .iter()
        .map(|r| r.t_total_active_ms as f64)
        .collect();
    let hit_rate = pct(ok.len(), n);
    let p50_active_s = median(&totals).map(|v| v / 1000.0);
    let score = match p50_active_s {
        Some(sec) if sec > 0.0 && hit_rate > 0.0 => hit_rate / 100.0 / sec,
        _ => 0.0,
    };
    let lossless_share_of_ok = if ok.is_empty() {
        0.0
    } else {
        honest_lossless as f64 / ok.len() as f64
    };
    json!({
        "source": source,
        "attempts": n,
        "hits": ok.len(),
        "hit_pct": hit_rate,
        "downloaded": downloaded,
        "unverified": unverified,
        "unreadable": unreadable,
        "reference_available": reference_available,
        "reference_unavailable": reference_unavailable,
        "historical": attempts.iter().filter(|r| r.verification_state == VerificationState::Historical).count(),
        "honest_lossless": honest_lossless,
        "honest_lossless_pct_of_attempts": pct(honest_lossless, n),
        "hires_real": hires_real,
        "hires_real_pct_of_attempts": pct(hires_real, n),
        "fake_spectrum": fake,
        "padded": padded,
        "fake_or_padding_pct_of_downloaded": pct(fake + padded, downloaded),
        "fp_miss": fp,
        "fp_miss_pct_of_downloaded": pct(fp, downloaded),
        "net_errors": net,
        "net_error_pct": pct(net, n),
        "median_search_net_adj_ms": median(&search_adj),
        "median_download_mbps": median(&mbps),
        "p50_total_active_ms": percentile(totals.clone(), 50.0),
        "p90_total_active_ms": percentile(totals, 90.0),
        "lossless_share_of_ok": lossless_share_of_ok,
        "score": score,
    })
}

fn phase_stats(records: &[BenchRecord], field: fn(&BenchRecord) -> u64) -> Value {
    let vals: Vec<f64> = records
        .iter()
        .filter(|r| r.downloaded())
        .map(|r| field(r) as f64)
        .collect();
    json!({
        "p50_ms": percentile(vals.clone(), 50.0),
        "p90_ms": percentile(vals.clone(), 90.0),
        "max_ms": vals.iter().copied().fold(None::<f64>, |a, b| Some(a.map_or(b, |x| x.max(b)))),
    })
}

pub fn summarize(
    records: &[BenchRecord],
    baselines: &HashMap<String, Option<u64>>,
    label: &str,
    format: BenchFormat,
    track_total: usize,
) -> Value {
    // Источники: все из SOURCES в исходном порядке + служебные неактивные.
    let mut per_source: Vec<Value> = Vec::new();
    for (key, _name) in accounts::SOURCES {
        per_source.push(source_stats(records, key));
    }
    let inactive: Vec<Value> = records
        .iter()
        .filter(|r| r.track_idx == 0)
        .map(|r| json!({"source": r.source, "reason": r.fail_reason}))
        .collect();

    // CPU: эталоны дедуплицируем по треку (значение одно на трек, не на источник).
    let mut ref_by_track: HashMap<usize, &BenchRecord> = HashMap::new();
    for r in records.iter().filter(|r| r.track_idx >= 1) {
        ref_by_track.entry(r.track_idx).or_insert(r);
    }
    let mut ref_groups: HashMap<String, Vec<f64>> = HashMap::new();
    for r in ref_by_track.values() {
        ref_groups
            .entry(r.ref_source.clone())
            .or_default()
            .push(r.t_ref_build_ms as f64);
    }
    let ref_table: Vec<Value> = ref_groups
        .iter()
        .map(|(k, v)| {
            json!({
                "ref_source": k,
                "tracks": v.len(),
                "p50_ms": percentile(v.clone(), 50.0),
                "p90_ms": percentile(v.clone(), 90.0),
                "max_ms": v.iter().copied().fold(None::<f64>, |a, b| Some(a.map_or(b, |x| x.max(b)))),
            })
        })
        .collect();

    let downloaded: Vec<&BenchRecord> = records.iter().filter(|r| r.downloaded()).collect();
    let cpu_sum: u64 = downloaded
        .iter()
        .map(|r| r.t_remux_encode_ms + r.t_anti_fake_ms + r.t_fingerprint_ms + r.t_tagging_ms)
        .sum();
    let total_sum: u64 = downloaded.iter().map(|r| r.t_total_active_ms).sum();
    let cpu_share_pct = if total_sum > 0 {
        cpu_sum as f64 * 100.0 / total_sum as f64
    } else {
        0.0
    };

    // Эксклюзивность и расхождение качества.
    let mut by_track: HashMap<usize, Vec<&BenchRecord>> = HashMap::new();
    for r in records
        .iter()
        .filter(|r| r.track_idx >= 1 && r.outcome == OUT_OK && r.verification_state == VerificationState::Confirmed)
    {
        by_track.entry(r.track_idx).or_default().push(r);
    }
    let mut exclusive: HashMap<String, usize> = HashMap::new();
    let mut divergent_tracks = 0usize;
    for (_track, oks) in &by_track {
        if oks.len() == 1 {
            *exclusive.entry(oks[0].source.clone()).or_insert(0) += 1;
        }
        let qualities: HashSet<(Option<u32>, Option<u32>)> = oks
            .iter()
            .map(|r| (r.effective_bit_depth, r.sample_rate_hz))
            .collect();
        if qualities.len() > 1 {
            divergent_tracks += 1;
        }
    }
    let tracks_with_any = by_track.len();

    // Рекомендации.
    let scored: Vec<Value> = per_source
        .iter()
        .filter(|s| s["hits"].as_u64().unwrap_or(0) > 0)
        .cloned()
        .collect();
    let mut high_order: Vec<Value> = scored.clone();
    high_order.sort_by(|a, b| {
        b["score"]
            .as_f64()
            .unwrap_or(0.0)
            .partial_cmp(&a["score"].as_f64().unwrap_or(0.0))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let high_keys: Vec<String> = high_order
        .iter()
        .filter_map(|s| s["source"].as_str().map(String::from))
        .collect();

    let mut medium: Vec<Value> = scored
        .iter()
        .cloned()
        .filter(|s| {
            s["hit_pct"].as_f64().unwrap_or(0.0) > 0.0
                && s["lossless_share_of_ok"].as_f64().unwrap_or(0.0) < 0.9
        })
        .collect();
    medium.sort_by(|a, b| {
        b["hit_pct"]
            .as_f64()
            .unwrap_or(0.0)
            .partial_cmp(&a["hit_pct"].as_f64().unwrap_or(0.0))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    if medium.is_empty() {
        medium = high_order.iter().take(3).cloned().collect();
    }
    let medium_keys: Vec<String> = medium
        .iter()
        .take(6)
        .filter_map(|s| s["source"].as_str().map(String::from))
        .collect();

    let mut hires: Vec<Value> = scored
        .iter()
        .cloned()
        .filter(|s| s["hires_real"].as_u64().unwrap_or(0) > 0)
        .collect();
    hires.sort_by(|a, b| {
        let share = |s: &Value| {
            let ok = s["hits"].as_u64().unwrap_or(0) as f64;
            if ok > 0.0 {
                s["hires_real"].as_u64().unwrap_or(0) as f64 / ok
            } else {
                0.0
            }
        };
        share(b)
            .partial_cmp(&share(a))
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| {
                b["score"]
                    .as_f64()
                    .unwrap_or(0.0)
                    .partial_cmp(&a["score"].as_f64().unwrap_or(0.0))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    });
    let mut hires_fallback = false;
    if hires.is_empty() {
        hires_fallback = true;
        hires = scored
            .iter()
            .cloned()
            .filter(|s| s["honest_lossless"].as_u64().unwrap_or(0) > 0)
            .take(4)
            .collect();
    }
    let hires_keys: Vec<String> = hires
        .iter()
        .filter_map(|s| s["source"].as_str().map(String::from))
        .collect();

    json!({
        "generated_at_unix": SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
        "label": label,
        "format": format.label(),
        "tracks_total": track_total,
        "baselines_rtt_ms": baselines.iter().map(|(k, v)| (k.clone(), *v)).collect::<HashMap<_, _>>(),
        "inactive_unconfigured": inactive,
        "sources": per_source,
        "integrity": {
            "downloaded": records.iter().filter(|r| r.track_idx >= 1 && r.downloaded()).count(),
            "ok_authentic": records.iter().filter(|r| r.track_idx >= 1 && r.outcome == OUT_OK && r.verification_state == VerificationState::Confirmed).count(),
            "unverified": records.iter().filter(|r| r.track_idx >= 1 && r.outcome == OUT_UNVERIFIED).count(),
            "unreadable": records.iter().filter(|r| r.track_idx >= 1 && r.outcome == OUT_UNREADABLE).count(),
            "historical": records.iter().filter(|r| r.track_idx >= 1 && r.verification_state == VerificationState::Historical).count(),
            "rejected_fake": records.iter().filter(|r| r.track_idx >= 1 && r.outcome == OUT_FAKE).count(),
            "rejected_fingerprint": records.iter().filter(|r| r.track_idx >= 1 && r.outcome == OUT_FP).count(),
            "reference_available": records.iter().filter(|r| r.track_idx >= 1 && r.reference_available == Some(true)).count(),
            "reference_unavailable": records.iter().filter(|r| r.track_idx >= 1 && r.reference_available == Some(false)).count(),
        },
        "cpu": {
            "reference_by_source": ref_table,
            "anti_fake": phase_stats(records, |r| r.t_anti_fake_ms),
            "fingerprint": phase_stats(records, |r| r.t_fingerprint_ms),
            "remux_encode": phase_stats(records, |r| r.t_remux_encode_ms),
            "tagging": phase_stats(records, |r| r.t_tagging_ms),
            "cpu_share_pct_of_downloaded": cpu_share_pct,
        },
        "exclusivity": {
            "tracks_with_any_ok": tracks_with_any,
            "tracks_with_divergent_quality": divergent_tracks,
            "exclusive_by_source": exclusive,
        },
        "recommendations": {
            "high_order": high_keys,
            "medium_pool": medium_keys,
            "hires_pool": hires_keys,
            "hires_fallback_lossless_only": hires_fallback,
        },
    })
}

fn fmt_num(v: &Value) -> String {
    match v {
        Value::Null => "—".into(),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                i.to_string()
            } else if let Some(f) = n.as_f64() {
                if f.fract() == 0.0 && f.abs() < 1e15 {
                    format!("{}", f as i64)
                } else {
                    format!("{f:.1}")
                }
            } else {
                n.to_string()
            }
        }
        _ => v.to_string(),
    }
}

fn fmt_ms(v: &Value) -> String {
    match v.as_f64() {
        Some(f) => format!("{f:.0}"),
        None => "—".into(),
    }
}

/// Человекочитаемая сводка (`bench_summary.md`).
pub fn render_markdown(summary: &Value, records: &[BenchRecord]) -> String {
    let mut md = String::new();
    md.push_str("# Бенчмарк источников Very Good Downloader\n\n");
    md.push_str(&tr_format!("- Список: `{}`\\n- Режим запроса: **{}**\\n- Треков в прогоне: {}\\n- Записей: {}\\n\\n", "- List: `{}`\\n- Requested format: **{}**\\n- Tracks tested: {}\\n- Records: {}\\n\\n",
        summary["label"].as_str().unwrap_or(""),
        summary["format"].as_str().unwrap_or(""),
        fmt_num(&summary["tracks_total"]),
        records.len(),
    ));

    if let Some(base) = summary["baselines_rtt_ms"].as_object() {
        if !base.is_empty() {
            md.push_str("## Базовая задержка сети (baseline RTT, медиана 3 TCP-подключений)\n\n");
            md.push_str("| Источник | Хост | RTT (мс) |\n|---|---|---|\n");
            let mut keys: Vec<&String> = base.keys().collect();
            keys.sort();
            for k in keys {
                let v = &base[k];
                let ms = v
                    .as_u64()
                    .map(|x| x.to_string())
                    .unwrap_or_else(|| "N/A".into());
                md.push_str(&format!("| {k} | {} | {ms} |\n", baseline_host(k)));
            }
            md.push('\n');
        }
    }

    if let Some(inact) = summary["inactive_unconfigured"].as_array() {
        if !inact.is_empty() {
            md.push_str("## Неактивные источники (inactive_unconfigured, по одному разу)\n\n");
            for row in inact {
                md.push_str(&format!(
                    "- **{}** — {}\n",
                    row["source"].as_str().unwrap_or(""),
                    row["reason"].as_str().unwrap_or("")
                ));
            }
            md.push('\n');
        }
    }

    md.push_str("## 1. Эффективность источников\n\n");
    if let Some(integrity) = summary["integrity"].as_object() {
        md.push_str(&tr_format!(
            "### Проверка целостности\n\n- Загружено: {}\n- Подтверждено: {}\n- Не проверено: {}\n- Файл не прочитан: {}\n- Отклонено как фейк: {}\n- Несовпадение отпечатка: {}\n- Исторические записи: {}\n- Эталон доступен: {}\n- Эталон недоступен: {}\n\n",
            "### Integrity verification\n\n- Downloaded: {}\n- Confirmed: {}\n- Unverified: {}\n- File unreadable: {}\n- Rejected as fake: {}\n- Fingerprint mismatch: {}\n- Historical records: {}\n- Reference available: {}\n- Reference unavailable: {}\n\n",
            fmt_num(&integrity.get("downloaded").cloned().unwrap_or(Value::Null)),
            fmt_num(&integrity.get("ok_authentic").cloned().unwrap_or(Value::Null)),
            fmt_num(&integrity.get("unverified").cloned().unwrap_or(Value::Null)),
            fmt_num(&integrity.get("unreadable").cloned().unwrap_or(Value::Null)),
            fmt_num(&integrity.get("rejected_fake").cloned().unwrap_or(Value::Null)),
            fmt_num(&integrity.get("rejected_fingerprint").cloned().unwrap_or(Value::Null)),
            fmt_num(&integrity.get("historical").cloned().unwrap_or(Value::Null)),
            fmt_num(&integrity.get("reference_available").cloned().unwrap_or(Value::Null)),
            fmt_num(&integrity.get("reference_unavailable").cloned().unwrap_or(Value::Null)),
        ));
    }
    md.push_str(tr(
        "| Источник | Находок (Hit %) | Загружено | Не проверено | Эталон доступен | Эталон недоступен | Честный Lossless (%) | Реальный Hi-Res 24-bit (%) | Фейки спектра / Padding (%) | Промах звука FP (%) | Медиана Search − RTT (мс) | Медиана Download (МБ/с) | Полное время p50 (мс) | p90 (мс) | Ошибки сети/503 (%) |\n",
        "| Source | Hits (Hit %) | Downloaded | Unverified | Reference available | Reference unavailable | Genuine Lossless (%) | Real Hi-Res 24-bit (%) | Fake spectrum / Padding (%) | Fingerprint mismatch (%) | Median Search − RTT (ms) | Median Download (MB/s) | Total p50 (ms) | p90 (ms) | Network/503 errors (%) |\n",
    ));
    md.push_str("|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|\n");
    if let Some(rows) = summary["sources"].as_array() {
        for s in rows {
            md.push_str(&format!(
                "| {} | {} ({}) | {} | {} | {} | {} | {} ({}) | {} ({}) | {} | {} | {} | {} | {} | {} | {} |\n",
                s["source"].as_str().unwrap_or(""),
                fmt_num(&s["hits"]),
                format!("{:.1}", s["hit_pct"].as_f64().unwrap_or(0.0)),
                fmt_num(&s["downloaded"]),
                fmt_num(&s["unverified"]),
                fmt_num(&s["reference_available"]),
                fmt_num(&s["reference_unavailable"]),
                fmt_num(&s["honest_lossless"]),
                format!(
                    "{:.1}",
                    s["honest_lossless_pct_of_attempts"].as_f64().unwrap_or(0.0)
                ),
                fmt_num(&s["hires_real"]),
                format!(
                    "{:.1}",
                    s["hires_real_pct_of_attempts"].as_f64().unwrap_or(0.0)
                ),
                format!(
                    "{:.1}%",
                    s["fake_or_padding_pct_of_downloaded"]
                        .as_f64()
                        .unwrap_or(0.0)
                ),
                format!(
                    "{:.1}%",
                    s["fp_miss_pct_of_downloaded"].as_f64().unwrap_or(0.0)
                ),
                fmt_ms(&s["median_search_net_adj_ms"]),
                s["median_download_mbps"]
                    .as_f64()
                    .map(|f| format!("{f:.1}"))
                    .unwrap_or_else(|| "—".into()),
                fmt_ms(&s["p50_total_active_ms"]),
                fmt_ms(&s["p90_total_active_ms"]),
                format!("{:.1}%", s["net_error_pct"].as_f64().unwrap_or(0.0)),
            ));
        }
    }
    md.push_str(tr(
        "\nЗнаменатели: Hit/Lossless/Hi-Res/сеть — от числа попыток источника; скорость и активное время — только подтверждённые находки; фейки/Padding и FP — от числа скачанных файлов.\n\n",
        "\nDenominators: Hit/Lossless/Hi-Res/network use all source attempts; speed and active time use confirmed hits only; fake/Padding and fingerprint mismatch use downloaded files.\n\n",
    ));

    let cpu = &summary["cpu"];
    md.push_str("## 2. Стоимость этапов постобработки на CPU (p50 / p90 / max, мс)\n\n");
    if let Some(rows) = cpu["reference_by_source"].as_array() {
        if !rows.is_empty() {
            md.push_str("### Построение эталона ReferenceCache (один раз на трек)\n\n");
            md.push_str("| Тип эталона | Треков | p50 | p90 | max |\n|---|---:|---:|---:|---:|\n");
            for r in rows {
                md.push_str(&format!(
                    "| {} | {} | {} | {} | {} |\n",
                    r["ref_source"].as_str().unwrap_or(""),
                    fmt_num(&r["tracks"]),
                    fmt_ms(&r["p50_ms"]),
                    fmt_ms(&r["p90_ms"]),
                    fmt_ms(&r["max_ms"]),
                ));
            }
            md.push('\n');
        }
    }
    md.push_str("| Фаза | p50 | p90 | max |\n|---|---:|---:|---:|\n");
    for (label, key) in [
        (tr("Спектральная анти-фейк проверка", "Spectrum check"), "anti_fake"),
        (tr("Сверка отпечатка кандидата", "Verify candidate fingerprint"), "fingerprint"),
        (tr("Перекодирование/ремукс ffmpeg", "ffmpeg encode/remux"), "remux_encode"),
        (tr("Вшивание тегов и .lrc", "Embed tags and .lrc"), "tagging"),
    ] {
        let p = &cpu[key];
        md.push_str(&format!(
            "| {} | {} | {} | {} |\n",
            label,
            fmt_ms(&p["p50_ms"]),
            fmt_ms(&p["p90_ms"]),
            fmt_ms(&p["max_ms"]),
        ));
    }
    md.push_str(&tr_format!("\\nДоля CPU-постобработки от активного времени скачанных файлов: **{:.1}%** (сеть и поиск — остальное).\\n\\n", "\\nCPU post-processing share of active time for downloaded files: **{:.1}%** (the rest is network and search time — combined).\\n\\n",
        cpu["cpu_share_pct_of_downloaded"].as_f64().unwrap_or(0.0)
    ));

    let ex = &summary["exclusivity"];
    md.push_str("## 3. Эксклюзивность и пересечения (Exclusivity & Tournament)\n\n");
    md.push_str(&tr_format!("- Треков, найденных хотя бы где-то честно: **{}** из {}\\n- Треков, где источники отдали разное качество (разные битность/частота): **{}** — турнирный режим Hi-Res здесь окупается.\\n", "- Tracks with a genuine match, on at least one source: **{}** of {}\\n- Tracks where quality varied, depending on the source (bit depth/sample rate): **{}** — the Hi-Res shootout pays off here.\\n",
        fmt_num(&ex["tracks_with_any_ok"]),
        fmt_num(&summary["tracks_total"]),
        fmt_num(&ex["tracks_with_divergent_quality"]),
    ));
    if let Some(map) = ex["exclusive_by_source"].as_object() {
        if !map.is_empty() {
            md.push_str("\nТреки, найденные ТОЛЬКО на одном источнике:\n\n");
            md.push_str("| Источник | Эксклюзивных треков |\n|---|---:|\n");
            let mut rows: Vec<(&String, &Value)> = map.iter().collect();
            rows.sort_by(|a, b| b.1.as_u64().unwrap_or(0).cmp(&a.1.as_u64().unwrap_or(0)));
            for (k, v) in rows {
                md.push_str(&format!("| {k} | {} |\n", fmt_num(v)));
            }
            md.push('\n');
        }
    }

    let rec = &summary["recommendations"];
    let join_keys = |v: &Value| -> String {
        v.as_array()
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join(" → ")
            })
            .unwrap_or_default()
    };
    md.push_str("## 4. Рекомендации по каскаду (по цифрам прогона)\n\n");
    md.push_str(&tr_format!("- **Пресет «Высокий» (`music_order`)** — сортировка по `AuthenticHitRate / p50_active_sec`:\\n\\n  `{}`\\n", "- **«high» preset (`music_order`)** — ranked by `AuthenticHitRate / p50_active_sec`:\\n\\n  `{}`\\n",
        join_keys(&rec["high_order"])
    ));
    md.push_str(&tr_format!("- **Пресет «Средний»** (преимущественно lossy-источники с ненулевым hit, до 6):\\n\\n  `{}`\\n", "- **«medium» preset** (mostly lossy sources with at least one hit, up to 6):\\n\\n  `{}`\\n",
        join_keys(&rec["medium_pool"])
    ));
    if rec["hires_fallback_lossless_only"]
        .as_bool()
        .unwrap_or(false)
    {
        md.push_str("- **Пресет «Hi-Res»**: настоящего честного 24-bit ≥88,2 кГц в прогоне не встретилось — пул собран из lossless-источников по скорингу:\n\n");
    } else {
        md.push_str("- **Пресет «Hi-Res»** (источники с честным 24-bit ≥88,2 кГц, по доле таких находок):\n\n");
    }
    md.push_str(&format!("  `{}`\n\n", join_keys(&rec["hires_pool"])));

    md.push_str("## Методология\n\n");
    md.push_str("- Каждый источник гоняется отдельно и до конца (без каскадного раннего выхода); yt-dlp-источники — первый скачавшийся кандидат, прямые — штатный `music_*_track`.\n");
    md.push_str("- Граница «поиск/скачивание» у прямых источников — первый байт файла на диске (поллинг каталога попытки, ~5 мс); у yt-dlp — реальные вызовы поиска/info и скачивания.\n");
    md.push_str("- `t_throttle_wait_ms` (ожидание локального рейт-лимитера) и базовый RTT в активные фазы не входят; `t_search_net_adjusted_ms = max(0, t_search − RTT)`.\n");
    md.push_str("- Эффективная разрядность — по младшим битам s32le-декода середины трека; апсэмпл Hi-Res — по энергии выше 23 кГц.\n");
    md
}

pub fn write_summary(
    out_dir: &Path,
    summary: &Value,
    records: &[BenchRecord],
) -> Result<(), String> {
    let md = render_markdown(summary, records);
    std::fs::write(out_dir.join("bench_summary.md"), md)
        .map_err(|e| format!("bench_summary.md: {e}"))?;
    let json =
        serde_json::to_string_pretty(summary).map_err(|e| format!("bench_summary.json: {e}"))?;
    std::fs::write(out_dir.join("bench_summary.json"), json)
        .map_err(|e| format!("bench_summary.json: {e}"))?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Классификация ошибок
// ---------------------------------------------------------------------------

pub fn classify_error(msg: &str) -> &'static str {
    let m = msg.to_ascii_lowercase();
    if msg.contains(crate::bandcamp_dl::paid_skip_reason())
        || msg.contains("нет прямого скачивания")
        || m.contains("paid")
    {
        return OUT_PAID;
    }
    if msg.contains("не совпал с оригиналом") || msg.contains("звук не совпал")
    {
        return OUT_FP;
    }
    if m.contains("429")
        || m.contains("too many")
        || m.contains("rate")
        || msg.contains("лимит")
        || msg.contains("слишком много запросов")
    {
        return OUT_RATE;
    }
    if crate::net::is_network_error(msg)
        || m.contains("сеть:")
        || m.contains("timed out")
        || m.contains("timeout")
    {
        return OUT_NET;
    }
    OUT_NOT_FOUND
}

// ---------------------------------------------------------------------------
// Раннер
// ---------------------------------------------------------------------------

fn first_line(s: &str) -> String {
    s.lines().next().unwrap_or("").trim().to_string()
}

fn short_result(rec: &BenchRecord) -> String {
    if rec.verification_state == VerificationState::Historical {
        return format!("{} ({:.1}s)", tr("историческая запись", "historical record"), rec.t_total_active_ms as f64 / 1000.0);
    }
    let total_s = rec.t_total_active_ms as f64 / 1000.0;
    let mut tail = format!("({total_s:.1}s");
    if rec.t_throttle_wait_ms > 0 {
        tail.push_str(&format!(
            " + {:.1}s wait",
            rec.t_throttle_wait_ms as f64 / 1000.0
        ));
    }
    tail.push(')');
    if let Some(available) = rec.reference_available {
        let label = if available {
            tr("эталон есть", "reference available")
        } else {
            tr("эталона нет", "no reference")
        };
        tail.push_str(&format!(" · {label}"));
    }
    match rec.outcome.as_str() {
        OUT_OK => {
            let bits = rec
                .effective_bit_depth
                .unwrap_or(rec.declared_bit_depth.unwrap_or(0));
            let rate = rec.sample_rate_hz.unwrap_or(0);
            format!("{bits}/{} OK {tail}", rate / 1000)
        }
        OUT_FAKE => format!("fake-spectrum {tail}"),
        OUT_FP => format!("wrong-audio {tail}"),
        OUT_UNVERIFIED => format!("{} {tail}", tr("не проверено", "unverified")),
        OUT_UNREADABLE => format!("{} {tail}", tr("не удалось прочитать файл", "couldn't read the file")),
        OUT_PAID => format!("paid-skip {tail}"),
        OUT_RATE if rec.source == "telegram" && !rec.fail_reason.trim().is_empty() => {
            format!("{} {tail}", rec.fail_reason)
        }
        OUT_RATE => format!("429/cooldown {tail}"),
        OUT_NET if rec.source == "telegram" && !rec.fail_reason.trim().is_empty() => {
            format!("{} {tail}", rec.fail_reason)
        }
        OUT_NET => format!("net-err {tail}"),
        "rejected_candidate" | "source_error" | "access_error" | "cancelled" | "paused" => {
            if rec.fail_reason.trim().is_empty() {
                format!("{} {tail}", tr("ошибка источника", "source error"))
            } else {
                format!("{} {tail}", rec.fail_reason)
            }
        }
        _ => format!("miss {tail}"),
    }
}

/// Прогон бенчмарка. `log` — куда писать живой прогресс и журнал загрузчика.
pub fn run_bench(
    settings: &Settings,
    tracks: &[Track],
    opts: &BenchOptions,
    log: &dyn Fn(String),
) -> Result<Value, String> {
    let mut tracks: Vec<Track> = tracks.to_vec();
    if let Some(lim) = opts.limit {
        tracks.truncate(lim);
    }
    if tracks.is_empty() {
        return Err(tr("в списке нет треков", "no tracks in the list").into());
    }
    std::fs::create_dir_all(&opts.out_dir).map_err(|e| format!("--out: {e}"))?;
    let tmp_root = opts.out_dir.join("tmp");
    let files_dir = opts.out_dir.join("files");
    let _ = std::fs::create_dir_all(&tmp_root);
    if opts.keep_files {
        let _ = std::fs::create_dir_all(&files_dir);
    }
    let raw_path = opts.out_dir.join("bench_raw.jsonl");
    // До запросов источников: новый запуск не смешивается с готовым каталогом.
    check_bench_output(&opts.out_dir, opts.resume)?;

    // Одно чтение raw ДО источников: сверка сохранённого с tracks (после --limit).
    // Отсутствующий файл уже обрабатывается как пустой (NotFound в load_existing).
    let loaded = if opts.resume {
        load_existing(&raw_path, &tracks)?
    } else {
        LoadedRaw::empty()
    };
    let torn_tail = loaded.torn_tail;
    let mut records: Vec<BenchRecord> = loaded.records;
    let mut done: HashSet<(usize, String)> = loaded.done;
    let resumed_count = records.iter().filter(|r| r.track_idx >= 1).count();

    // Настройки готовим до partition: аккаунтная готовность должна учитывать
    // эффективный пресет именно этого прогона, не исходное UI-состояние.
    let requested = if opts.sources.is_empty() {
        all_source_keys()
    } else {
        opts.sources.clone()
    };
    let mut bench_settings = settings.clone();
    bench_settings.music_format = opts.format.settings_value().to_string();
    bench_settings.lyrics = false;
    bench_settings.music_verify = true;
    bench_settings.custom_source_priority = true;
    bench_settings.music_order = requested.clone();

    // Источники: запрос или все; неактивные — по одной служебной записи.
    let (active_sources, inactive_sources) =
        partition_bench_sources(&bench_settings, &requested, opts.format);

    // Дописывание сырого файла; каждая запись — сразу на диск (resume после обрыва).
    // Ошибка записи останавливает прогон: успешной сводки из памяти быть не должно.
    let mut raw_file = open_raw_append(&raw_path, opts.resume, torn_tail)?;
    let mut append_record = |rec: &BenchRecord,
                             records: &mut Vec<BenchRecord>|
     -> Result<(), String> {
        let line = serde_json::to_string(rec).map_err(|e| format!("bench_raw.jsonl: {e}"))?;
        writeln!(raw_file, "{line}").map_err(|e| format!("bench_raw.jsonl: {e}"))?;
        raw_file
            .flush()
            .map_err(|e| format!("bench_raw.jsonl: {e}"))?;
        records.push(rec.clone());
        Ok(())
    };

    for key in &inactive_sources {
        if done.contains(&(0, key.clone())) {
            continue;
        }
        let dummy = Track::default();
        let mut rec = BenchRecord::new(&dummy, 0, key);
        rec.outcome = OUT_INACTIVE.into();
        rec.fail_reason = inactive_reason_for_bench(settings, key, opts.format);
        append_record(&rec, &mut records)?;
        done.insert((0, key.clone()));
        log(format!(
            "[bench] {key}: inactive_unconfigured — {}",
            rec.fail_reason
        ));
    }

    let pairs_already_done = tracks.iter().enumerate().all(|(index, _)| {
        active_sources
            .iter()
            .all(|source| done.contains(&(index + 1, source.clone())))
    });
    if active_sources.is_empty() || pairs_already_done {
        let summary = summarize(&records, &HashMap::new(), &opts.label, opts.format, tracks.len());
        write_summary(&opts.out_dir, &summary, &records)?;
        return Ok(summary);
    }

    // Базовые RTT по активным источникам (3 TCP-подключения, медиана).
    let mut baselines: HashMap<String, Option<u64>> = HashMap::new();
    for key in &active_sources {
        if baseline_host(key) == "N/A" {
            baselines.insert(key.clone(), None);
            log(tr_format!(
                "[bench] baseline RTT {key}: N/A",
                "[bench] baseline RTT {key}: N/A"
            ));
            continue;
        }
        let rtt = measure_baseline_rtt_ms(key);
        baselines.insert(key.clone(), rtt);
        log(tr_format!("[bench] baseline RTT {key} ({}): {} мс", "[bench] baseline RTT {key} ({}): {} ms",
            baseline_host(key),
            rtt.map(|v| v.to_string()).unwrap_or_else(|| "—".into())
        ));
    }

    // Strict order = requested sources one at a time.
    bench_settings.music_order = active_sources.clone();

    let progress_noop = std::sync::Arc::new(|_: &crate::downloader::Progress| {});
    // Журнал загрузчика глушим: `log` вызывающего — не 'static Arc, а весь видимый
    // вывод раннер даёт сам (прогресс по трекам, baseline, inactive).
    let mut dl = crate::downloader::Downloader::new(
        bench_settings,
        progress_noop,
        std::sync::Arc::new(|_: String| {}),
    );

    let mut limiter = SourceRateLimiter::new();
    let total_tracks = tracks.len();
    let total_attempts_planned = total_tracks * active_sources.len().max(1);
    let mut completed_attempts = resumed_count;
    let run_started = Instant::now();
    let mut telegram_review = false;
    let mut telegram_cooldown = TelegramCooldown::default();

    for (idx, track) in tracks.iter().enumerate() {
        let track_idx = idx + 1;
        let mut pending: Vec<String> = active_sources
            .iter()
            .filter(|k| !done.contains(&(track_idx, (*k).clone())))
            .cloned()
            .collect();
        if pending.is_empty() {
            continue;
        }
        // ISRC один раз на трек (как в каскаде: без него точное совпадение реже);
        // время подготовки в фазы источников не входит.
        let mut want = track.clone();
        if want.isrc.is_none() && !want.artist.is_empty() {
            want.isrc = if let Some(id) = want
                .key
                .strip_prefix("deezer:")
                .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
            {
                crate::music::deezer_track_isrc(id)
            } else {
                crate::music::deezer_isrc(&want)
            };
        }

        // Эталон один раз на трек; его время — справочно в каждой записи трека.
        let ref_started = Instant::now();
        let (frames, ref_source) = dl.bench_build_reference(&want);
        let t_ref_build_ms = ref_started.elapsed().as_millis() as u64;
        let raw_track = tracks[idx].clone();
        let mut reference = crate::fingerprint::ReferenceCache::new();
        reference.set(frames);

        let mut throttle_acc: HashMap<String, u64> = HashMap::new();
        let mut track_notes: Vec<String> = Vec::new();

        // Планировщик по треку: пока один источник ждёт окно рейт-лимитера,
        // остальные тестируются; спим только когда ждать осталось всем.
        while !pending.is_empty() {
            let now = Instant::now();
            let cooldown = telegram_cooldown.remaining(now);
            if (telegram_review || cooldown > Duration::ZERO) && pending.iter().any(|key| key == "telegram") {
                let mut deferred = telegram_deferred_record(
                    &raw_track,
                    track_idx,
                    cooldown,
                    reference.frames().is_some(),
                    t_ref_build_ms,
                    ref_source,
                );
                if telegram_review && cooldown != Duration::MAX {
                    deferred.outcome = "review_required".into();
                    deferred.fail_reason = crate::downloader::DlError::ReviewRequired.to_string();
                }
                append_record(&deferred, &mut records)?;
                done.insert((track_idx, "telegram".into()));
                completed_attempts += 1;
                track_notes.push(format!("telegram: {}", short_result(&deferred)));
                pending.retain(|key| key != "telegram");
                continue;
            }
            let mut best: Option<(String, Duration)> = None;
            for key in &pending {
                let w = limiter.wait_for(key, now);
                if best.as_ref().is_none_or(|(_, bw)| w < *bw) {
                    best = Some((key.clone(), w));
                }
            }
            let (source, wait) = best.expect("pending не пуст");
            if wait > Duration::ZERO {
                std::thread::sleep(wait);
                *throttle_acc.entry(source.clone()).or_insert(0) += wait.as_millis() as u64;
            }
            limiter.acquire(&source, Instant::now());

            let attempt_dir = tmp_root.join(format!("t{track_idx}-{source}"));
            let _ = std::fs::remove_dir_all(&attempt_dir);
            let _ = std::fs::create_dir_all(&attempt_dir);

            let mut rec = BenchRecord::new(&raw_track, track_idx, &source);
            rec.isrc = want.isrc.clone();
            rec.t_ref_build_ms = t_ref_build_ms;
            rec.ref_source = ref_source.to_string();
            rec.reference_available = Some(reference.frames().is_some());
            rec.baseline_rtt_ms = baselines.get(&source).copied().flatten();
            rec.t_throttle_wait_ms = throttle_acc.remove(&source).unwrap_or(0);

            let mut phases = crate::bench::PhaseTimings::default();
            let num = track_idx;
            let ledger_dir = attempt_dir.join("ledger");
            let mut telegram_evidence = TelegramBenchEvidence::default();
            let result = dl.bench_try_source(
                &want,
                &source,
                &attempt_dir,
                num,
                &mut phases,
                &mut reference,
                &ledger_dir,
                &mut telegram_evidence,
            );
            rec.t_search_ms = phases.search_ms;
            rec.t_download_ms = phases.download_ms;
            rec.t_remux_encode_ms = phases.remux_ms;
            rec.t_tagging_ms = phases.tagging_ms;
            if source == "telegram" {
                if let Some(analysis) = telegram_evidence.analysis {
                    rec.t_download_ms = rec
                        .t_download_ms
                        .saturating_sub(analysis.fft_ms + analysis.fingerprint_ms);
                }
            }

            match result {
                Ok(attempt) => {
                    let path = attempt.path;
                    rec.downloaded_file = true;
                    // Глубокая экспертиза ДО удаления файла (и до тарификации антифейка,
                    // чтобы его удаление не мешало зондам).
                    let probe = probe_downloaded(&path);
                    rec.container_codec = Some(probe.container_codec.clone());
                    rec.file_size_bytes = Some(probe.file_size_bytes);
                    rec.actual_duration_s = Some(probe.actual_duration_s);
                    rec.sample_rate_hz = (probe.sample_rate_hz > 0).then_some(probe.sample_rate_hz);
                    rec.declared_bit_depth =
                        (probe.declared_bit_depth > 0).then_some(probe.declared_bit_depth);
                    if probe.declared_bit_depth >= 24 {
                        if let Some(samples) = decode_s32_middle(&path, probe.actual_duration_s) {
                            let (eff, padded) =
                                effective_bit_depth(&samples, probe.declared_bit_depth);
                            rec.effective_bit_depth = Some(eff);
                            rec.is_padded_24bit = padded;
                        }
                    } else if probe.declared_bit_depth > 0 {
                        rec.effective_bit_depth = Some(probe.declared_bit_depth);
                    }
                    if probe.sample_rate_hz >= 88_200 {
                        if let Some(samples) = decode_f32_middle(&path, probe.actual_duration_s) {
                            rec.is_upsampled_hires = is_upsampled(&samples, probe.sample_rate_hz);
                        }
                    }

                    let is_lossless = probe.raw_codec_lossless();
                    let readable = probe.file_size_bytes > 0
                        && probe.actual_duration_s.is_finite()
                        && probe.actual_duration_s > 0.0
                        && !probe.raw_codec.is_empty();

                    if source == "telegram" {
                        if let Some(analysis) = telegram_evidence.analysis {
                            apply_telegram_analysis(&mut rec, analysis, readable, is_lossless);
                        } else {
                            apply_telegram_failure(&mut rec, telegram_evidence);
                        }
                    } else {
                        // FFT/fingerprint are measured once here for non-Telegram sources.
                        let af_started = Instant::now();
                        let af =
                            crate::media::is_authentic_lossless(&crate::appinfo::tool("ffmpeg"), &path);
                        rec.t_anti_fake_ms = af_started.elapsed().as_millis() as u64;
                        let fp_started = Instant::now();
                        let sim = reference.compare_candidate(&path);
                        rec.t_fingerprint_ms = if reference.frames().is_some() {
                            fp_started.elapsed().as_millis() as u64
                        } else {
                            0
                        };
                        rec.fingerprint_similarity = sim;
                        let fft = match af {
                            Ok(true) => verification::FftVerdict::Authentic,
                            Ok(false) => verification::FftVerdict::Fake,
                            Err(_) if readable => verification::FftVerdict::Error,
                            Err(_) => verification::FftVerdict::NotRun,
                        };
                        let verdict = verification::classify(
                            readable,
                            is_lossless,
                            fft,
                            rec.reference_available == Some(true),
                            sim,
                        );
                        apply_verification(&mut rec, verdict, sim);
                    }

                    if rec.t_download_ms > 0 && probe.file_size_bytes > 0 {
                        rec.download_mbps = Some(
                            probe.file_size_bytes as f64
                                / (rec.t_download_ms as f64 / 1000.0)
                                / 1_000_000.0,
                        );
                    }

                    if opts.keep_files {
                        let name = path
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        let dst = files_dir.join(format!("t{track_idx:03}-{source}-{name}"));
                        let _ = std::fs::copy(&path, &dst);
                        let lrc = path.with_extension("lrc");
                        if lrc.exists() {
                            let _ = std::fs::copy(&lrc, dst.with_extension("lrc"));
                        }
                    }
                }
                Err(msg) => {
                    if source == "telegram" {
                        apply_telegram_failure(&mut rec, telegram_evidence);
                    } else {
                        rec.outcome = classify_error(&msg).to_string();
                        rec.fail_reason = first_line(&msg);
                    }
                }
            }
            if source == "telegram" {
                telegram_review |= matches!(telegram_evidence.failure, Some(TelegramBenchFailure::ReviewRequired));
                if let Some(TelegramBenchFailure::FloodWait { seconds }) = telegram_evidence.failure {
                    telegram_cooldown.defer(seconds, Instant::now());
                }
            }

            rec.t_search_net_adjusted_ms = adjusted_search_ms(rec.t_search_ms, rec.baseline_rtt_ms);
            rec.t_total_active_ms = rec.t_search_ms
                + rec.t_download_ms
                + rec.t_remux_encode_ms
                + rec.t_anti_fake_ms
                + rec.t_fingerprint_ms
                + rec.t_tagging_ms;

            append_record(&rec, &mut records)?;
            done.insert((track_idx, source.clone()));
            completed_attempts += 1;
            track_notes.push(format!("{source}: {}", short_result(&rec)));
            let _ = std::fs::remove_dir_all(&attempt_dir);
            pending.retain(|k| k != &source);
        }

        // Живой прогресс по треку + ETA.
        let elapsed = run_started.elapsed().as_secs_f64();
        let eta = if completed_attempts > 0 && completed_attempts < total_attempts_planned {
            let per = elapsed / completed_attempts as f64;
            let left = (total_attempts_planned - completed_attempts) as f64 * per;
            crate::media::fmt_eta(left)
        } else {
            String::new()
        };
        let eta_part = if eta.is_empty() {
            String::new()
        } else {
            format!(" | ETA {eta}")
        };
        log(tr_format!("[Трек {track_idx}/{total_tracks}: {}] {}{eta_part}", "[track {track_idx}/{total_tracks}: {}] {}{eta_part}",
            want.display(),
            track_notes.join(" | ")
        ));

        if track_idx % 10 == 0 {
            let summary = summarize(&records, &baselines, &opts.label, opts.format, total_tracks);
            write_summary(&opts.out_dir, &summary, &records)?;
        }
    }

    let summary = summarize(&records, &baselines, &opts.label, opts.format, total_tracks);
    write_summary(&opts.out_dir, &summary, &records)?;
    Ok(summary)
}

fn apply_verification(
    rec: &mut BenchRecord,
    verdict: verification::Verification,
    similarity: Option<f32>,
) {
    rec.verification_reasons = verdict
        .reasons
        .iter()
        .map(|reason| format!("{reason:?}").to_ascii_lowercase())
        .collect();
    rec.fail_reason = verdict
        .reasons
        .iter()
        .map(|reason| match reason {
            verification::VerificationReason::NoReference => {
                tr("эталон недоступен", "reference unavailable").to_string()
            }
            verification::VerificationReason::CompareFailed => {
                tr("не удалось сравнить отпечаток", "fingerprint comparison failed").to_string()
            }
            verification::VerificationReason::Unreadable => {
                tr("не удалось прочитать файл", "couldn't read the file").to_string()
            }
            verification::VerificationReason::FftError => {
                tr("ошибка FFT-проверки", "FFT check failed").to_string()
            }
            verification::VerificationReason::FakeSpectrum => {
                tr("фейковый lossless: обнаружен спектральный срез", "fake lossless: spectral cutoff detected")
                    .to_string()
            }
            verification::VerificationReason::FingerprintMismatch => tr_format!(
                "звук не совпал с оригиналом (сходство {:.0}%)",
                "audio didn't match the original (similarity {:.0}%)",
                similarity.unwrap_or(0.0) * 100.0
            ),
        })
        .collect::<Vec<_>>()
        .join("; ");
    match verdict.outcome {
        verification::VerificationOutcome::OkAuthentic => {
            rec.outcome = OUT_OK.into();
            rec.verification_state = VerificationState::Confirmed;
        }
        verification::VerificationOutcome::Unverified => {
            rec.outcome = OUT_UNVERIFIED.into();
            rec.verification_state = VerificationState::Unverified;
        }
        verification::VerificationOutcome::RejectedFake => {
            rec.outcome = OUT_FAKE.into();
            rec.verification_state = VerificationState::Rejected;
        }
        verification::VerificationOutcome::RejectedFingerprint => {
            rec.outcome = OUT_FP.into();
            rec.verification_state = VerificationState::Rejected;
        }
        verification::VerificationOutcome::RejectedUnreadable => {
            rec.outcome = OUT_UNREADABLE.into();
            rec.verification_state = VerificationState::Rejected;
        }
    }
}

pub(crate) fn apply_telegram_analysis(
    rec: &mut BenchRecord,
    analysis: TelegramBenchAnalysis,
    readable: bool,
    lossless: bool,
) {
    rec.downloaded_file = true;
    rec.reference_available = Some(analysis.reference_available);
    rec.fingerprint_similarity = analysis.similarity;
    rec.t_anti_fake_ms = analysis.fft_ms;
    rec.t_fingerprint_ms = analysis.fingerprint_ms;
    let verdict = verification::classify(
        readable,
        lossless,
        analysis.fft,
        analysis.reference_available,
        analysis.similarity,
    );
    apply_verification(rec, verdict, analysis.similarity);
}

pub(crate) fn apply_telegram_failure(rec: &mut BenchRecord, evidence: TelegramBenchEvidence) {
    rec.outcome = evidence.outcome().into();
    rec.fail_reason = evidence.fail_reason();
}

trait RawCodecLossless {
    fn raw_codec_lossless(&self) -> bool;
}

impl RawCodecLossless for AudioProbe {
    fn raw_codec_lossless(&self) -> bool {
        crate::media::is_lossless_codec(&self.raw_codec)
            || matches!(self.container_codec.as_str(), "flac" | "wav")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track() -> Track {
        Track {
            artist: "Artist".into(),
            title: "Title".into(),
            ..Default::default()
        }
    }

    fn rec(source: &str, outcome: &str) -> BenchRecord {
        let mut r = BenchRecord::new(&track(), 1, source);
        r.outcome = outcome.into();
        r.verification_state = match outcome {
            OUT_OK => VerificationState::Confirmed,
            OUT_FAKE | OUT_FP | OUT_UNREADABLE => VerificationState::Rejected,
            OUT_UNVERIFIED => VerificationState::Unverified,
            _ => VerificationState::Pending,
        };
        r.downloaded_file = matches!(outcome, OUT_OK | OUT_FAKE | OUT_FP | OUT_UNVERIFIED | OUT_UNREADABLE);
        r
    }

    #[test]
    fn c02_bench_inactive_run_resumes_once_and_no_resume_preserves_raw() {
        let dir = TestDir::new("c02-inactive-run");
        let options = |out_dir: PathBuf, resume| BenchOptions {
            out_dir,
            limit: None,
            sources: vec!["netease".into()],
            format: BenchFormat::Flac,
            keep_files: false,
            resume,
            label: "fixture".into(),
        };
        let settings = Settings::default();
        let tracks = [track()];
        let logs = std::cell::RefCell::new(Vec::new());

        let first = run_bench(
            &settings,
            &tracks,
            &options(dir.0.clone(), true),
            &|line| logs.borrow_mut().push(line),
        )
        .unwrap();
        assert_eq!(first["inactive_unconfigured"].as_array().unwrap().len(), 1);
        assert!(logs.borrow().iter().all(|line| {
            let line = line.to_ascii_lowercase();
            !line.contains("baseline") && !line.contains("reference") && !line.contains("эталон")
        }));
        let raw_path = dir.0.join("bench_raw.jsonl");
        let loaded = load_existing(&raw_path, &tracks).unwrap();
        assert_eq!(loaded.records.len(), 1);
        assert_eq!(loaded.records[0].track_idx, 0);
        assert_eq!(loaded.records[0].source, "netease");
        assert_eq!(loaded.records[0].outcome, OUT_INACTIVE);
        assert_eq!(loaded.records[0].t_search_ms, 0);
        assert_eq!(loaded.records[0].t_download_ms, 0);
        assert!(loaded.done.contains(&(0, "netease".into())));
        assert!(loaded.records.iter().all(|record| record.track_idx == 0));

        run_bench(&settings, &tracks, &options(dir.0.clone(), true), &|_| {}).unwrap();
        assert_eq!(load_existing(&raw_path, &tracks).unwrap().records.len(), 1);

        let protected_files = [
            "bench_raw.jsonl",
            "bench_summary.md",
            "bench_summary.json",
        ]
        .map(|name| (name, std::fs::read(dir.0.join(name)).unwrap()));
        let err =
            run_bench(&settings, &tracks, &options(dir.0.clone(), false), &|_| {}).unwrap_err();
        assert!(err.contains("--out"));
        for (name, before) in protected_files {
            assert_eq!(std::fs::read(dir.0.join(name)).unwrap(), before, "{name}");
        }
    }

    #[test]
    fn c02_bench_netease_readiness_formats_mixed_split_and_default_policy() {
        let settings = Settings::default();
        for format in [BenchFormat::Flac, BenchFormat::AsIs] {
            assert!(!source_available_for_bench(&settings, "netease", format, None));
            assert_eq!(parse_sources("netease").unwrap(), ["netease"]);
            let (active, inactive) =
                partition_bench_sources(&settings, &["deezer".into(), "netease".into()], format);
            assert_eq!(active, vec!["deezer".to_string()]);
            assert_eq!(inactive, vec!["netease".to_string()]);

            let configured = Settings {
                netease_music_u: "fixture-cookie".into(),
                ..Settings::default()
            };
            assert!(source_available_for_bench(
                &configured,
                "netease",
                format,
                None
            ));
            let (active, inactive) = partition_bench_sources(
                &configured,
                &["deezer".into(), "netease".into()],
                format,
            );
            assert_eq!(active, vec!["deezer".to_string(), "netease".to_string()]);
            assert!(inactive.is_empty());
        }
        assert!(!source_available(&settings, "netease"));
        let policy = default_policy_for("netease");
        assert_eq!(policy.window_secs, 0);
        assert_eq!(policy.max_requests, 0);
        assert_eq!(policy.min_start_interval_ms, 0);
        // Other direct sources keep their normal pacing policy.
        assert_eq!(default_policy_for("ia").min_start_interval_ms, 2_000);
    }

    #[test]
    fn c02_bench_netease_rtt_is_none_and_rendered_without_foreign_adjustment() {
        assert_eq!(baseline_host("netease"), "N/A");
        assert_eq!(baseline_host("hires"), "N/A");
        assert_eq!(measure_baseline_rtt_ms("netease"), None);
        let mut row = rec("netease", OUT_OK);
        row.t_search_ms = 500;
        row.t_search_net_adjusted_ms = adjusted_search_ms(row.t_search_ms, None);
        row.baseline_rtt_ms = None;
        let baselines = HashMap::from([
            ("netease".to_string(), None),
            ("deezer".to_string(), Some(80)),
        ]);
        let summary = summarize(&[row.clone()], &baselines, "fixture", BenchFormat::Flac, 1);
        assert_eq!(summary["baselines_rtt_ms"]["netease"], Value::Null);
        let netease = summary["sources"]
            .as_array()
            .unwrap()
            .iter()
            .find(|source| source["source"] == "netease")
            .unwrap();
        assert_eq!(netease["median_search_net_adj_ms"], 500.0);
        let markdown = render_markdown(&summary, &[row]);
        assert!(markdown.contains("| netease | N/A | N/A |"), "{markdown}");
        assert!(
            markdown.contains("| deezer | api.deezer.com | 80 |"),
            "{markdown}"
        );
    }

    #[test]
    fn bench_integrity_telegram_readiness_uses_bench_mode_and_injected_session() {
        let settings = Settings {
            telegram_channels_enabled: true,
            music_preset: crate::settings::MusicPreset::High,
            telegram_api_id: Some(123),
            telegram_api_hash: "test-api-hash".into(),
            ..Settings::default()
        };
        assert_eq!(telegram_bench_available(&settings, Some(true)), cfg!(feature = "p2p"));
        assert!(!source_available_for_bench(
            &settings,
            "telegram",
            BenchFormat::AsIs,
            Some(true),
        ));
        assert_eq!(
            source_available_for_bench(&settings, "telegram", BenchFormat::Flac, Some(true)),
            cfg!(feature = "p2p")
        );
        assert!(!telegram_bench_available(&settings, Some(false)));
        let disabled = Settings {
            telegram_channels_enabled: false,
            telegram_bot_enabled: false,
            ..settings
        };
        assert!(!telegram_bench_available(&disabled, Some(true)));
    }

    #[test]
    fn bench_integrity_telegram_evidence_is_typed_and_secret_free() {
        // Mock the channel-success and no-channel-match/bot-fallback paths. Both call
        // the production analysis seam exactly once for the candidate they select.
        for channel_scores in [vec![7, 11], vec![]] {
            let fft_calls = std::cell::Cell::new(0);
            let fp_calls = std::cell::Cell::new(0);
            let mut selected_channel_score = None;
            for score in channel_scores {
                if telegram_candidate_should_replace(score, selected_channel_score) {
                    selected_channel_score = Some(score);
                }
            }
            let selected_source = if telegram_should_use_bot(selected_channel_score.is_some(), true) {
                "bot"
            } else {
                "channel"
            };
            if selected_source == "channel" {
                assert_eq!(selected_channel_score, Some(11));
            }
            let analysis = analyze_telegram_candidate(
                || {
                    fft_calls.set(fft_calls.get() + 1);
                    verification::FftVerdict::Authentic
                },
                || {
                    fp_calls.set(fp_calls.get() + 1);
                    (Some(0.99), true)
                },
            );
            let mut success = BenchRecord::new(&track(), 1, "telegram");
            apply_telegram_analysis(&mut success, analysis, true, true);
            let json = serde_json::to_string(&success).unwrap();
            assert_eq!(success.source, "telegram");
            assert_eq!(success.outcome, OUT_OK, "selected via {selected_source}");
            assert_eq!(fft_calls.get(), 1);
            assert_eq!(fp_calls.get(), 1);
            assert!(!json.contains("telegram://"));
            assert!(!json.contains("session"));
            // B2 applies the captured verdict; it must not invoke either analyzer again.
            assert_eq!(fft_calls.get(), 1);
            assert_eq!(fp_calls.get(), 1);
        }
        let safe_failure = TelegramBenchEvidence {
            analysis: None,
            failure: Some(TelegramBenchFailure::FloodWait { seconds: 17 }),
        };
        assert!(safe_failure.fail_reason().contains("FLOOD_WAIT"));
        let reason = safe_failure.fail_reason();
        assert!(!reason.contains("telegram://"));
        assert!(!reason.contains("session"));
    }

    #[test]
    fn bench_integrity_telegram_no_candidate_is_not_not_found_for_deferred_errors() {
        for (failure, expected) in [
            (TelegramBenchFailure::FloodWait { seconds: 17 }, OUT_RATE),
            (TelegramBenchFailure::Cancelled, "cancelled"),
            (TelegramBenchFailure::Paused, "paused"),
            (TelegramBenchFailure::NoMatch, OUT_NOT_FOUND),
            (TelegramBenchFailure::RejectedCandidate, "rejected_candidate"),
            (TelegramBenchFailure::Other, "source_error"),
        ] {
            let evidence = TelegramBenchEvidence {
                analysis: None,
                failure: Some(failure),
            };
            assert_eq!(evidence.outcome(), expected);
        }
        let now = Instant::now();
        let mut cooldown = TelegramCooldown::default();
        let mut unknown = TelegramCooldown::default();
        unknown.defer(0, now);
        unknown.defer(17, now);
        assert_eq!(unknown.remaining(now), Duration::MAX);
        cooldown.defer(17, now);
        assert_eq!(cooldown.remaining(now), Duration::from_secs(17));
        let deferred = telegram_deferred_record(
            &track(),
            2,
            cooldown.remaining(now),
            false,
            0,
            "none",
        );
        assert_eq!(deferred.outcome, "paused");
        assert_eq!(deferred.t_throttle_wait_ms, 0);
        assert!(deferred.fail_reason.contains("17"));
        let baselines = HashMap::from([("telegram".to_string(), None)]);
        let rows = [deferred.clone()];
        let summary = summarize(&rows, &baselines, "fixture", BenchFormat::Flac, 2);
        assert!(render_markdown(&summary, &rows).contains("| telegram | N/A | N/A |"));
        assert!(short_result(&deferred).contains(&deferred.fail_reason));
        assert_eq!(cooldown.remaining(now + Duration::from_secs(17)), Duration::ZERO);
        let mut cancelled = TelegramBenchEvidence::default();
        cancelled.set_failure(TelegramBenchFailure::Network);
        cancelled.set_failure(TelegramBenchFailure::Access);
        cancelled.set_failure(TelegramBenchFailure::FloodWait { seconds: 17 });
        assert!(telegram_attempt_should_stop(cancelled.failure));
        cancelled.set_failure(TelegramBenchFailure::FloodWait { seconds: 29 });
        assert_eq!(
            cancelled.failure,
            Some(TelegramBenchFailure::FloodWait { seconds: 29 })
        );
        cancelled.set_failure(TelegramBenchFailure::Access);
        assert_eq!(
            cancelled.failure,
            Some(TelegramBenchFailure::FloodWait { seconds: 29 })
        );
        cancelled.set_failure(TelegramBenchFailure::Cancelled);
        assert_eq!(cancelled.failure, Some(TelegramBenchFailure::Cancelled));
        assert!(telegram_attempt_should_stop(cancelled.failure));
        assert!(!telegram_attempt_should_stop(Some(TelegramBenchFailure::Network)));
        let rejected = TelegramBenchEvidence {
            analysis: None,
            failure: Some(TelegramBenchFailure::RejectedCandidate),
        };
        let mut rejected_record = BenchRecord::new(&track(), 1, "telegram");
        apply_telegram_failure(&mut rejected_record, rejected);
        let rejected_summary = short_result(&rejected_record);
        assert!(rejected_summary.contains(&rejected_record.fail_reason));
        assert!(!rejected_summary.contains("miss"));
    }

    #[test]
    fn padded_24_detected_as_16() {
        // 16-bit данные, левым сдвигом в s32: младшие 16 бит нули.
        let samples: Vec<i32> = (0..5000)
            .map(|i| ((i * 37 % 20000) - 10000) << 16)
            .collect();
        let (eff, padded) = effective_bit_depth(&samples, 24);
        assert_eq!(eff, 16);
        assert!(padded);
    }

    #[test]
    fn genuine_24_has_low_bytes_alive() {
        // Настоящий 24-bit: шум в младшем значимом байте (бит 8..16 в s32).
        let mut x = 88172645463325252u64;
        let samples: Vec<i32> = (0..5000)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                (x as i32) << 8
            })
            .collect();
        let (eff, padded) = effective_bit_depth(&samples, 24);
        assert_eq!(eff, 24);
        assert!(!padded);
    }

    #[test]
    fn declared_16_and_silence_untouched() {
        assert_eq!(effective_bit_depth(&[1 << 16, 2 << 16], 16), (16, false));
        assert_eq!(effective_bit_depth(&[0, 0, 0], 24), (24, false));
        // 32 заявлен, данные 24-битные: младший байт s32 ноль, байт 8..16 живой.
        let s32_as_24: Vec<i32> = (0..1000).map(|i| ((i * 91) % 50000) << 8).collect();
        assert_eq!(effective_bit_depth(&s32_as_24, 32), (24, true));
    }

    #[test]
    fn limiter_window_and_min_interval() {
        let t0 = Instant::now();
        let lim = SourceRateLimiter::new().with_policy(
            "limited",
            RatePolicy {
                window_secs: 300,
                max_requests: 45,
                cost: 2,
                min_start_interval_ms: 12_000,
            },
        );
        assert_eq!(lim.wait_for("limited", t0), Duration::ZERO);
        let mut lim = lim;
        lim.acquire("limited", t0);
        // Минимальный интервал стартов: +12 с.
        assert_eq!(
            lim.wait_for("limited", t0 + Duration::from_secs(1)),
            Duration::from_secs(11)
        );

        // Окно: максимум 4 запроса / 60 с, цена попытки 2.
        let mut lim2 = SourceRateLimiter::new().with_policy(
            "x",
            RatePolicy {
                window_secs: 60,
                max_requests: 4,
                cost: 2,
                min_start_interval_ms: 0,
            },
        );
        lim2.acquire("x", t0);
        lim2.acquire("x", t0 + Duration::from_secs(10));
        // Окно полно (4/4): ждать устаревания первого запроса — до t0+60.
        assert_eq!(
            lim2.wait_for("x", t0 + Duration::from_secs(20)),
            Duration::from_secs(40)
        );
        // После окна свободно.
        assert_eq!(
            lim2.wait_for("x", t0 + Duration::from_secs(61)),
            Duration::ZERO
        );
    }

    #[test]
    fn adjusted_search_excludes_throttle_and_rtt() {
        assert_eq!(adjusted_search_ms(1000, Some(200)), 800);
        assert_eq!(adjusted_search_ms(150, Some(200)), 0);
        assert_eq!(adjusted_search_ms(150, None), 150);
        // Троттл пишется отдельным полем и в активные фазы не входит.
        let mut r = rec("netease", OUT_OK);
        r.t_search_ms = 800;
        r.t_download_ms = 500;
        r.t_throttle_wait_ms = 12_000;
        assert_eq!(
            r.t_search_ms
                + r.t_download_ms
                + r.t_remux_encode_ms
                + r.t_anti_fake_ms
                + r.t_fingerprint_ms
                + r.t_tagging_ms,
            1300
        );
    }

    struct TestDir(PathBuf);
    impl TestDir {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "vgd-bench-{name}-{}",
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or(0)
            ));
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn resume_reads_pairs_and_skips_garbage() {
        let dir = TestDir::new("resume");
        let path = dir.0.join("bench_raw.jsonl");
        let mut a = rec("hires", OUT_OK);
        a.track_idx = 1;
        let mut b = rec("ia", OUT_NOT_FOUND);
        b.track_idx = 2;
        let text = format!(
            "{}\n{{битая строка\n{}\n\n",
            serde_json::to_string(&a).unwrap(),
            serde_json::to_string(&b).unwrap()
        );
        std::fs::write(&path, text).unwrap();
        let loaded = load_existing(&path, &[track(), track()]).unwrap();
        assert_eq!(loaded.records.len(), 2);
        assert!(loaded.done.contains(&(1, "hires".to_string())));
        assert!(loaded.done.contains(&(2, "ia".to_string())));
        assert!(!loaded.done.contains(&(1, "ia".to_string())));
    }

    #[test]
    fn bench_integrity_output_no_resume_refuses_existing() {
        let dir = TestDir::new("output-refuse");
        // Пустой каталог: новый запуск и продолжение разрешены.
        assert!(check_bench_output(&dir.0, false).is_ok());
        assert!(check_bench_output(&dir.0, true).is_ok());

        // Новый запуск создаёт raw атомарно (create_new): повторное открытие отказано.
        let raw = dir.0.join("bench_raw.jsonl");
        let mut f = open_raw_append(&raw, false, false).unwrap();
        writeln!(f, "old raw").unwrap();
        f.flush().unwrap();
        let err = open_raw_append(&raw, false, false).unwrap_err();
        assert!(err.contains("--out"), "{err}");
        let raw_before = std::fs::read(&raw).unwrap();

        let md = dir.0.join("bench_summary.md");
        std::fs::write(&md, b"old summary\n").unwrap();
        let md_before = std::fs::read(&md).unwrap();

        let err = check_bench_output(&dir.0, false).unwrap_err();
        assert!(err.contains("--out"), "{err}");
        assert!(err.contains("bench_raw.jsonl"), "{err}");
        // Ничего не удалено и не затёрто.
        assert_eq!(std::fs::read(&raw).unwrap(), raw_before);
        assert_eq!(std::fs::read(&md).unwrap(), md_before);
        // Продолжение поверх существующих файлов разрешено (raw читается в ядре).
        assert!(check_bench_output(&dir.0, true).is_ok());

        // Даже одна сводка (raw нет) блокирует новый запуск в этом каталоге.
        let only = TestDir::new("output-summary-only");
        std::fs::write(only.0.join("bench_summary.json"), b"{}\n").unwrap();
        let err = check_bench_output(&only.0, false).unwrap_err();
        assert!(err.contains("bench_summary.json"), "{err}");
        assert!(check_bench_output(&only.0, true).is_ok());
    }

    #[test]
    fn bench_integrity_output_resume_counts_pair_once() {
        let dir = TestDir::new("output-resume");
        let path = dir.0.join("bench_raw.jsonl");
        let tracks = [track(), track()];
        let mut a = rec("hires", OUT_OK);
        a.track_idx = 1;
        a.download_mbps = Some(20.0);
        let mut a2 = a.clone();
        a2.download_mbps = Some(21.0);
        // Две записи одной пары + оборванный хвост без перевода строки.
        let text = format!(
            "{}\n{}\n{{битый хвост",
            serde_json::to_string(&a).unwrap(),
            serde_json::to_string(&a2).unwrap()
        );
        std::fs::write(&path, text).unwrap();

        let loaded = load_existing(&path, &tracks).unwrap();
        assert_eq!(loaded.records.len(), 1, "пара учтена один раз");
        assert_eq!(loaded.records[0].download_mbps, Some(21.0), "осталась последняя");
        assert!(loaded.done.contains(&(1, "hires".to_string())));
        assert!(loaded.torn_tail);

        // Дописываем недостающую пару: оборванный хвост не склеивается с новой строкой.
        let mut b = rec("ia", OUT_NOT_FOUND);
        b.track_idx = 2;
        let mut f = open_raw_append(&path, true, loaded.torn_tail).unwrap();
        writeln!(f, "{}", serde_json::to_string(&b).unwrap()).unwrap();
        f.flush().unwrap();

        let raw = std::fs::read(&path).unwrap();
        assert!(
            !String::from_utf8_lossy(&raw).contains("битый хвост{"),
            "хвост склеился: {}",
            String::from_utf8_lossy(&raw)
        );
        let again = load_existing(&path, &tracks).unwrap();
        assert_eq!(again.records.len(), 2);
        assert!(again.done.contains(&(1, "hires".to_string())));
        assert!(again.done.contains(&(2, "ia".to_string())));
        assert!(!again.torn_tail);
    }

    #[test]
    fn bench_integrity_output_resume_rejects_other_run() {
        let dir = TestDir::new("output-mismatch");
        let path = dir.0.join("bench_raw.jsonl");
        let mut a = rec("hires", OUT_OK);
        a.track_idx = 1;
        let text = format!("{}\n", serde_json::to_string(&a).unwrap());
        std::fs::write(&path, text.clone()).unwrap();
        // Один корректный сохранённый трек читается.
        assert!(load_existing(&path, &[track()]).is_ok());

        // Текущий список содержит другой трек: отказ до сети и записи.
        let mut other = track();
        other.title = "Другой трек".into();
        let err = load_existing(&path, &[other]).unwrap_err();
        assert!(err.contains("--out"), "{err}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text, "raw переписан");

        // Индекс за границами текущего списка (другой список или --limit).
        let mut b = rec("ia", OUT_OK);
        b.track_idx = 2;
        std::fs::write(&path, format!("{}\n", serde_json::to_string(&b).unwrap())).unwrap();
        let err = load_existing(&path, &[track()]).unwrap_err();
        assert!(err.contains("--out"), "{err}");

        // Первая строка без ISRC, поздние строки того же трека противоречат по ISRC.
        let tracks = [track()];
        let first = rec("hires", OUT_OK);
        assert!(first.isrc.is_none());
        let mut late_a = first.clone();
        late_a.isrc = Some("USAAA0000001".into());
        let mut late_b = first.clone();
        late_b.isrc = Some("USAAA0000002".into());
        std::fs::write(
            &path,
            format!(
                "{}\n{}\n{}\n",
                serde_json::to_string(&first).unwrap(),
                serde_json::to_string(&late_a).unwrap(),
                serde_json::to_string(&late_b).unwrap()
            ),
        )
        .unwrap();
        let err = load_existing(&path, &tracks).unwrap_err();
        assert!(err.contains("ISRC"), "{err}");
    }

    #[test]
    fn summary_markdown_and_json_from_records() {
        let mut records = Vec::new();
        for idx in 1..=4 {
            let mut ok = rec("hires", OUT_OK);
            ok.track_idx = idx;
            ok.container_codec = Some("flac".into());
            ok.effective_bit_depth = Some(24);
            ok.sample_rate_hz = Some(96_000);
            ok.t_search_ms = 300;
            ok.t_search_net_adjusted_ms = 250;
            ok.t_download_ms = 1000;
            ok.download_mbps = Some(20.0);
            ok.t_total_active_ms = 1500;
            records.push(ok);
            let mut miss = rec("ia", OUT_NOT_FOUND);
            miss.track_idx = idx;
            miss.t_search_ms = 200;
            miss.t_total_active_ms = 200;
            records.push(miss);
        }
        let mut unverified = rec("hires", OUT_UNVERIFIED);
        unverified.track_idx = 5;
        unverified.download_mbps = Some(999.0);
        unverified.reference_available = Some(false);
        records.push(unverified);
        // Old JSONL rows have no verification fields: readable, but historical
        // and not promoted back into confirmed hits.
        let mut historical_json = serde_json::to_value(rec("youtube", OUT_OK)).unwrap();
        historical_json.as_object_mut().unwrap().remove("verification_state");
        historical_json.as_object_mut().unwrap().remove("downloaded_file");
        historical_json.as_object_mut().unwrap().remove("reference_available");
        historical_json.as_object_mut().unwrap().remove("verification_reasons");
        let historical: BenchRecord = serde_json::from_value(historical_json).unwrap();
        records.push(historical);
        // Эксклюзив по hires на всех треках; ia — 0 попаданий.
        let mut inactive = rec("zvuk", OUT_INACTIVE);
        inactive.track_idx = 0;
        inactive.fail_reason = "нет токена «Звука» (zvuk_token)".into();
        records.push(inactive);

        let baselines: HashMap<String, Option<u64>> = [
            ("hires".to_string(), Some(50)),
            ("ia".to_string(), Some(80)),
        ]
        .into_iter()
        .collect();
        let summary = summarize(
            &records,
            &baselines,
            "https://example.test/pl",
            BenchFormat::Flac,
            4,
        );
        let md = render_markdown(&summary, &records);
        assert!(md.contains("| hires | 4 (80.0) |"), "md:\n{md}");
        assert!(md.contains("inactive_unconfigured"), "md:\n{md}");
        assert!(md.contains(crate::i18n::tr("Пресет «Высокий»", "«high» preset")), "md:\n{md}");
        assert!(md.contains("Эксклюзивность и пересечения"), "md:\n{md}");
        assert!(md.contains("hires"), "md:\n{md}");
        let parsed: Value =
            serde_json::from_str(&serde_json::to_string(&summary).unwrap()).unwrap();
        assert_eq!(parsed["recommendations"]["high_order"][0], "hires");
        assert_eq!(parsed["format"], "flac");
        assert_eq!(parsed["integrity"]["downloaded"], 6);
        assert_eq!(parsed["integrity"]["ok_authentic"], 4);
        assert_eq!(parsed["integrity"]["unverified"], 1);
        assert_eq!(parsed["integrity"]["historical"], 1);
        assert_eq!(parsed["integrity"]["reference_unavailable"], 1);
        let hires = parsed["sources"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["source"] == "hires")
            .unwrap();
        assert_eq!(hires["hits"], 4, "unverified must not increase hits/rating");
        assert_eq!(hires["downloaded"], 5);
        assert!(
            md.contains(crate::i18n::tr("- Загружено: 6\n- Подтверждено: 4\n- Не проверено: 1", "- Downloaded: 6\n- Confirmed: 4\n- Unverified: 1")),
            "Markdown counters diverged from JSON:\n{md}"
        );
        assert!(md.contains(crate::i18n::tr("- Исторические записи: 1", "- Historical records: 1")));
    }

    #[test]
    fn percentiles() {
        assert_eq!(median(&[]), None);
        assert_eq!(median(&[10.0, 20.0, 30.0]), Some(20.0));
        assert_eq!(percentile(vec![1.0, 2.0, 3.0, 4.0], 90.0), Some(4.0));
    }
}
