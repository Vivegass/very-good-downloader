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
//! * Прямые источники (deezer/hires/khinsider/ia/netease/zvuk/bandcamp/soulseek/trackers)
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
            other => Err(format!("--format: ожидается flac или as-is, а не «{other}»")),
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
    /// Ключи источников из `accounts::SOURCES` (пусто — все 15).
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
        matches!(self.outcome.as_str(), OUT_OK | OUT_FAKE | OUT_FP)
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
    matches!(codec, "flac" | "wav" | "alac" | "ape" | "wv" | "aiff")
        || codec.starts_with("pcm_")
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
        // GD Studio: лимит публичного API ~50 запросов / 5 мин; поиск + URL потока = 2 запроса.
        // Скользящее окно ≤45 за 300 с (запас) + старт попытки не чаще ~12 с:
        // 22 попытки укладываются в окно без упирания в стену, дальше — редкие паузы.
        "netease" => RatePolicy {
            window_secs: 300,
            max_requests: 45,
            cost: 2,
            min_start_interval_ms: 12_000,
        },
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
        "khinsider" | "zvuk" | "deezer" => RatePolicy {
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
        "hires" => "monochrome-api.samidy.com",
        "deezer" => "api.deezer.com",
        "netease" => "music-api.gdstudio.xyz",
        "ia" => "archive.org",
        "bandcamp" => "bandcamp.com",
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
        "soulseek" => {
            cfg!(feature = "p2p") && !s.slsk_username.trim().is_empty() && !s.slsk_password.trim().is_empty()
        }
        "trackers" => cfg!(feature = "p2p"),
        "zvuk" => accounts::active(s, key),
        "khinsider" => crate::khinsider_dl::state_ready(),
        // Публичные без входа: поиск работает и без аккаунта (аккаунт лишь повышает качество).
        _ => accounts::SOURCES.iter().any(|(k, _)| *k == key),
    }
}

pub fn inactive_reason(s: &Settings, key: &str) -> String {
    match key {
        "vk" => "не выполнен вход VK или поиск VK выключен".to_string(),
        "yandex" => "не выполнен вход Яндекс Музыки или источник выключен".to_string(),
        "zvuk" => "нет токена «Звука» (zvuk_token)".to_string(),
        "khinsider" => "проверка Cloudflare не пройдена (state != ready)".to_string(),
        "soulseek" => {
            if cfg!(feature = "p2p") {
                "нет входа Soulseek (username/password)".to_string()
            } else {
                "P2P нет в этой сборке".to_string()
            }
        }
        "trackers" => "P2P нет в этой сборке".to_string(),
        _ => {
            let _ = s;
            "источник недоступен в этой конфигурации".to_string()
        }
    }
}

/// Разобрать `--sources a,b,c`: валидация по `accounts::SOURCES`, дедуп, порядок сохранить.
pub fn parse_sources(csv: &str) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for k in csv.split(',').map(str::trim).filter(|k| !k.is_empty()) {
        if !accounts::SOURCES.iter().any(|(key, _)| *key == k) {
            return Err(format!(
                "неизвестный источник «{k}»; доступные: {}",
                accounts::SOURCES.iter().map(|(key, _)| *key).collect::<Vec<_>>().join(",")
            ));
        }
        if !out.iter().any(|x| x == k) {
            out.push(k.to_string());
        }
    }
    if out.is_empty() {
        return Err("--sources: список источников пуст".into());
    }
    Ok(out)
}

pub fn all_source_keys() -> Vec<String> {
    accounts::SOURCES.iter().map(|(k, _)| k.to_string()).collect()
}

// ---------------------------------------------------------------------------
// Детектор эффективной разрядности (фейковый 24-bit padding) и апсэмпла
// ---------------------------------------------------------------------------

/// Эффективная разрядность по сэмплам `s32le` (как отдаёт ffmpeg `-f s32le`:
/// 16-bit — левым сдвигом <<16, 24-bit — <<8, 32-bit — как есть).
///
/// Логика: значимые биты ищем снизу. Если все сэмплы кратны 2^16 (младшие 16 бит
/// нули) — реально 16 бит независимо от заявленных 24/32. Если заявлено 32, а
/// младшие 8 бит нули, но бит 8..16 живёт — реальная 24. Тишина (все нули) —
/// неопределённость: возвращаем заявленную без флага padding.
pub fn effective_bit_depth(samples: &[i32], declared: u32) -> (u32, bool) {
    if declared <= 16 || samples.iter().all(|s| *s == 0) {
        return (declared, false);
    }
    let any_low16 = samples.iter().any(|s| s & 0xFFFF != 0);
    if !any_low16 {
        return (16, true);
    }
    if declared >= 32 {
        let any_low8 = samples.iter().any(|s| s & 0xFF != 0);
        if !any_low8 {
            return (24, true);
        }
    }
    (declared, false)
}

/// Есть ли реальная энергия выше 23 кГц (иначе полка ресемплера из 44,1 кГц).
/// `samples` — моно в нативной частоте файла. Порог: верх тише полосы 16–20 кГц
/// больше чем на 55 дБ — считаем апсэмплом (настоящий Hi-Res мастер шум верхов имеет).
pub fn is_upsampled(samples: &[f32], sample_rate: u32) -> bool {
    if sample_rate < 88_200 || samples.len() < 8192 {
        return false;
    }
    let nyq = sample_rate as f64 / 2.0;
    let n = 8192usize;
    let half = n / 2;
    let hann: Vec<f32> = (0..n)
        .map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / (n - 1) as f32).cos())
        .collect();
    let mut psd = vec![0f64; half + 1];
    let mut frames = 0usize;
    let mut pos = 0usize;
    while pos + n <= samples.len() && frames < 64 {
        let mut re: Vec<f32> = samples[pos..pos + n]
            .iter()
            .zip(&hann)
            .map(|(s, w)| s * w)
            .collect();
        let mut im = vec![0f32; n];
        crate::fingerprint::fft(&mut re, &mut im);
        for (k, v) in psd.iter_mut().enumerate() {
            *v += (re[k] * re[k] + im[k] * im[k]) as f64;
        }
        frames += 1;
        pos += half;
    }
    if frames == 0 {
        return false;
    }
    let bin = |f: f64| ((f / nyq) * half as f64).round() as usize;
    let band = |lo: f64, hi: f64| -> f64 {
        let (a, b) = (bin(lo).min(half), bin(hi).min(half));
        if b <= a {
            0.0
        } else {
            psd[a..b].iter().sum::<f64>() / (b - a) as f64
        }
    };
    let reference = band(16_000.0, 20_000.0);
    let highs = band(23_000.0, nyq - 500.0);
    if reference <= 0.0 {
        return false;
    }
    let db = 10.0 * (highs.max(1e-300) / reference).log10();
    db < -55.0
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
    let audio_line = text
        .lines()
        .find(|l| l.contains(": Audio:"))
        .unwrap_or("");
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

/// Декодировать 10 секунд из середины в s32le (все каналы, без микса: микс вниз
/// в моно добавит младшие биты и убьёт детектор padding).
pub fn decode_s32_middle(path: &Path, duration_s: f64) -> Option<Vec<i32>> {
    let start = ((duration_s - 10.0) / 2.0).max(0.0);
    let out = crate::appinfo::command(crate::appinfo::tool("ffmpeg"))
        .args(["-v", "error", "-nostdin", "-ss", &format!("{start:.3}"), "-i"])
        .arg(path)
        .args(["-t", "10", "-vn", "-f", "s32le", "-"])
        .output()
        .ok()?;
    if !out.status.success() || out.stdout.len() < 16 {
        return None;
    }
    Some(
        out.stdout
            .chunks_exact(4)
            .map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .collect(),
    )
}

/// Моно в нативной частоте для спектрального апсэмпл-чека.
pub fn decode_f32_middle(path: &Path, duration_s: f64) -> Option<Vec<f32>> {
    let start = ((duration_s - 10.0) / 2.0).max(0.0);
    let out = crate::appinfo::command(crate::appinfo::tool("ffmpeg"))
        .args(["-v", "error", "-nostdin", "-ss", &format!("{start:.3}"), "-i"])
        .arg(path)
        .args(["-t", "10", "-vn", "-ac", "1", "-f", "f32le", "-"])
        .output()
        .ok()?;
    if !out.status.success() || out.stdout.len() < 16 {
        return None;
    }
    Some(
        out.stdout
            .chunks_exact(4)
            .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .collect(),
    )
}

// ---------------------------------------------------------------------------
// Resume: чтение bench_raw.jsonl
// ---------------------------------------------------------------------------

pub struct LoadedRaw {
    pub records: Vec<BenchRecord>,
    pub done: HashSet<(usize, String)>,
}

/// Прочитать уже готовые записи; битые строки пропускаются (обрыв мог оставить хвост).
pub fn load_existing(raw_path: &Path) -> LoadedRaw {
    let mut out = LoadedRaw {
        records: Vec::new(),
        done: HashSet::new(),
    };
    let Ok(text) = std::fs::read_to_string(raw_path) else {
        return out;
    };
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Ok(rec) = serde_json::from_str::<BenchRecord>(line) {
            out.done.insert((rec.track_idx, rec.source.clone()));
            out.records.push(rec);
        }
    }
    out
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
    let ok: Vec<&&BenchRecord> = attempts.iter().filter(|r| r.outcome == OUT_OK).collect();
    let downloaded = attempts.iter().filter(|r| r.downloaded()).count();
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
    let search_adj: Vec<f64> = attempts.iter().map(|r| r.t_search_net_adjusted_ms as f64).collect();
    let mbps: Vec<f64> = attempts.iter().filter_map(|r| r.download_mbps).collect();
    let totals: Vec<f64> = attempts.iter().map(|r| r.t_total_active_ms as f64).collect();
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
        .filter(|r| r.track_idx >= 1 && r.outcome == OUT_OK)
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
        .filter(|s| s["attempts"].as_u64().unwrap_or(0) > 0)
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
    md.push_str(&format!(
        "- Список: `{}`\n- Режим запроса: **{}**\n- Треков в прогоне: {}\n- Записей: {}\n\n",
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
                let ms = v.as_u64().map(|x| x.to_string()).unwrap_or_else(|| "—".into());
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
    md.push_str("| Источник | Находок (Hit %) | Честный Lossless (%) | Реальный Hi-Res 24-bit (%) | Фейки спектра / Padding (%) | Промах звука FP (%) | Медиана Search − RTT (мс) | Медиана Download (МБ/с) | Полное время p50 (мс) | p90 (мс) | Ошибки сети/503 (%) |\n");
    md.push_str("|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|\n");
    if let Some(rows) = summary["sources"].as_array() {
        for s in rows {
            md.push_str(&format!(
                "| {} | {} ({}) | {} ({}) | {} ({}) | {} | {} | {} | {} | {} | {} | {} |\n",
                s["source"].as_str().unwrap_or(""),
                fmt_num(&s["hits"]),
                format!("{:.1}", s["hit_pct"].as_f64().unwrap_or(0.0)),
                fmt_num(&s["honest_lossless"]),
                format!("{:.1}", s["honest_lossless_pct_of_attempts"].as_f64().unwrap_or(0.0)),
                fmt_num(&s["hires_real"]),
                format!("{:.1}", s["hires_real_pct_of_attempts"].as_f64().unwrap_or(0.0)),
                format!("{:.1}%", s["fake_or_padding_pct_of_downloaded"].as_f64().unwrap_or(0.0)),
                format!("{:.1}%", s["fp_miss_pct_of_downloaded"].as_f64().unwrap_or(0.0)),
                fmt_ms(&s["median_search_net_adj_ms"]),
                s["median_download_mbps"].as_f64().map(|f| format!("{f:.1}")).unwrap_or_else(|| "—".into()),
                fmt_ms(&s["p50_total_active_ms"]),
                fmt_ms(&s["p90_total_active_ms"]),
                format!("{:.1}%", s["net_error_pct"].as_f64().unwrap_or(0.0)),
            ));
        }
    }
    md.push_str("\nЗнаменатели: Hit/Lossless/Hi-Res/сеть — от числа попыток источника; фейки/Padding и FP — от числа скачанных файлов.\n\n");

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
        ("Спектральная анти-фейк проверка", "anti_fake"),
        ("Сверка отпечатка кандидата", "fingerprint"),
        ("Перекодирование/ремукс ffmpeg", "remux_encode"),
        ("Вшивание тегов и .lrc", "tagging"),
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
    md.push_str(&format!(
        "\nДоля CPU-постобработки от активного времени скачанных файлов: **{:.1}%** (сеть и поиск — остальное).\n\n",
        cpu["cpu_share_pct_of_downloaded"].as_f64().unwrap_or(0.0)
    ));

    let ex = &summary["exclusivity"];
    md.push_str("## 3. Эксклюзивность и пересечения (Exclusivity & Tournament)\n\n");
    md.push_str(&format!(
        "- Треков, найденных хотя бы где-то честно: **{}** из {}\n- Треков, где источники отдали разное качество (разные битность/частота): **{}** — турнирный режим Hi-Res здесь окупается.\n",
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
    md.push_str(&format!(
        "- **Пресет «Высокий» (`music_order`)** — сортировка по `AuthenticHitRate / p50_active_sec`:\n\n  `{}`\n",
        join_keys(&rec["high_order"])
    ));
    md.push_str(&format!(
        "- **Пресет «Средний»** (преимущественно lossy-источники с ненулевым hit, до 6):\n\n  `{}`\n",
        join_keys(&rec["medium_pool"])
    ));
    if rec["hires_fallback_lossless_only"].as_bool().unwrap_or(false) {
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

pub fn write_summary(out_dir: &Path, summary: &Value, records: &[BenchRecord]) -> Result<(), String> {
    let md = render_markdown(summary, records);
    std::fs::write(out_dir.join("bench_summary.md"), md)
        .map_err(|e| format!("bench_summary.md: {e}"))?;
    let json = serde_json::to_string_pretty(summary)
        .map_err(|e| format!("bench_summary.json: {e}"))?;
    std::fs::write(out_dir.join("bench_summary.json"), json)
        .map_err(|e| format!("bench_summary.json: {e}"))?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Классификация ошибок
// ---------------------------------------------------------------------------

pub fn classify_error(msg: &str) -> &'static str {
    let m = msg.to_ascii_lowercase();
    if msg.contains(crate::bandcamp_dl::PAID_SKIP_REASON)
        || msg.contains("нет прямого скачивания")
        || m.contains("paid")
    {
        return OUT_PAID;
    }
    if msg.contains("не совпал с оригиналом") || msg.contains("звук не совпал") {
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
    if crate::net::is_network_error(msg) || m.contains("сеть:") || m.contains("timed out") || m.contains("timeout") {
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
    let total_s = rec.t_total_active_ms as f64 / 1000.0;
    let mut tail = format!("({total_s:.1}s");
    if rec.t_throttle_wait_ms > 0 {
        tail.push_str(&format!(" + {:.1}s wait", rec.t_throttle_wait_ms as f64 / 1000.0));
    }
    tail.push(')');
    match rec.outcome.as_str() {
        OUT_OK => {
            let bits = rec.effective_bit_depth.unwrap_or(rec.declared_bit_depth.unwrap_or(0));
            let rate = rec.sample_rate_hz.unwrap_or(0);
            format!("{bits}/{} OK {tail}", rate / 1000)
        }
        OUT_FAKE => format!("fake-spectrum {tail}"),
        OUT_FP => format!("wrong-audio {tail}"),
        OUT_PAID => format!("paid-skip {tail}"),
        OUT_RATE => format!("429/cooldown {tail}"),
        OUT_NET => format!("net-err {tail}"),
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
        return Err("в списке нет треков".into());
    }
    std::fs::create_dir_all(&opts.out_dir).map_err(|e| format!("--out: {e}"))?;
    let tmp_root = opts.out_dir.join("tmp");
    let files_dir = opts.out_dir.join("files");
    let _ = std::fs::create_dir_all(&tmp_root);
    if opts.keep_files {
        let _ = std::fs::create_dir_all(&files_dir);
    }
    let raw_path = opts.out_dir.join("bench_raw.jsonl");

    // Источники: запрос или все 15; неактивные — по одной служебной записи.
    let requested = if opts.sources.is_empty() {
        all_source_keys()
    } else {
        opts.sources.clone()
    };
    let (active_sources, inactive_sources): (Vec<String>, Vec<String>) = requested
        .iter()
        .cloned()
        .partition(|k| source_available(settings, k));

    let loaded = if opts.resume && raw_path.exists() {
        load_existing(&raw_path)
    } else {
        LoadedRaw {
            records: Vec::new(),
            done: HashSet::new(),
        }
    };
    let mut records: Vec<BenchRecord> = loaded.records;
    let mut done: HashSet<(usize, String)> = loaded.done;
    let resumed_count = records
        .iter()
        .filter(|r| r.track_idx >= 1)
        .count();

    // Дописывание сырого файла; каждая запись — сразу на диск (resume после обрыва).
    let mut raw_file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&raw_path)
        .map_err(|e| format!("bench_raw.jsonl: {e}"))?;
    let mut append_record = |rec: &BenchRecord, records: &mut Vec<BenchRecord>| {
        if let Ok(line) = serde_json::to_string(rec) {
            let _ = writeln!(raw_file, "{line}");
            let _ = raw_file.flush();
        }
        records.push(rec.clone());
    };

    for key in &inactive_sources {
        if done.contains(&(0, key.clone())) {
            continue;
        }
        let dummy = Track::default();
        let mut rec = BenchRecord::new(&dummy, 0, key);
        rec.outcome = OUT_INACTIVE.into();
        rec.fail_reason = inactive_reason(settings, key);
        append_record(&rec, &mut records);
        done.insert((0, key.clone()));
        log(format!("[bench] {key}: inactive_unconfigured — {}", rec.fail_reason));
    }

    // Базовые RTT по активным источникам (3 TCP-подключения, медиана).
    let mut baselines: HashMap<String, Option<u64>> = HashMap::new();
    for key in &active_sources {
        let rtt = measure_baseline_rtt_ms(key);
        baselines.insert(key.clone(), rtt);
        log(format!(
            "[bench] baseline RTT {key} ({}): {} мс",
            baseline_host(key),
            rtt.map(|v| v.to_string()).unwrap_or_else(|| "—".into())
        ));
    }

    // Настройки для попыток: формат запроса; лирика выключена (не сеть источника
    // и не качает смысл в замеры), строгий порядок = наши источники по очереди.
    let mut bench_settings = settings.clone();
    bench_settings.music_format = opts.format.settings_value().to_string();
    bench_settings.lyrics = false;
    bench_settings.music_verify = true;
    bench_settings.custom_source_priority = true;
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

    for (idx, track) in tracks.iter().enumerate() {
        let track_idx = idx + 1;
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

        let mut pending: Vec<String> = active_sources
            .iter()
            .filter(|k| !done.contains(&(track_idx, (*k).clone())))
            .cloned()
            .collect();
        let mut throttle_acc: HashMap<String, u64> = HashMap::new();
        let mut track_notes: Vec<String> = Vec::new();

        // Планировщик по треку: пока один источник ждёт окно рейт-лимитера,
        // остальные тестируются; спим только когда ждать осталось всем.
        while !pending.is_empty() {
            let now = Instant::now();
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
            rec.baseline_rtt_ms = baselines.get(&source).copied().flatten();
            rec.t_throttle_wait_ms = throttle_acc.remove(&source).unwrap_or(0);

            let mut phases = crate::bench::PhaseTimings::default();
            let num = track_idx;
            let result = dl.bench_try_source(&want, &source, &attempt_dir, num, &mut phases);
            rec.t_search_ms = phases.search_ms;
            rec.t_download_ms = phases.download_ms;
            rec.t_remux_encode_ms = phases.remux_ms;
            rec.t_tagging_ms = phases.tagging_ms;

            match result {
                Ok(attempt) => {
                    let path = attempt.path;
                    // Глубокая экспертиза ДО удаления файла (и до тарификации антифейка,
                    // чтобы его удаление не мешало зондам).
                    let probe = probe_downloaded(&path);
                    rec.container_codec = Some(probe.container_codec.clone());
                    rec.file_size_bytes = Some(probe.file_size_bytes);
                    rec.actual_duration_s = Some(probe.actual_duration_s);
                    rec.sample_rate_hz = (probe.sample_rate_hz > 0).then_some(probe.sample_rate_hz);
                    rec.declared_bit_depth = (probe.declared_bit_depth > 0)
                        .then_some(probe.declared_bit_depth);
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

                    // Антифейк: время — всегда, вердикт — только для lossless (как каскад).
                    let af_started = Instant::now();
                    let af = crate::media::is_authentic_lossless(
                        &crate::appinfo::tool("ffmpeg"),
                        &path,
                    );
                    rec.t_anti_fake_ms = af_started.elapsed().as_millis() as u64;
                    let fake = matches!(&af, Ok(false)) && probe.raw_codec_lossless();

                    // Отпечаток против уже построенного эталона (эталон отдельно не тарифицируется).
                    let fp_started = Instant::now();
                    let sim = reference.compare_candidate(&path);
                    rec.t_fingerprint_ms = if reference.frames().is_some() {
                        fp_started.elapsed().as_millis() as u64
                    } else {
                        0
                    };
                    rec.fingerprint_similarity = sim;

                    if fake {
                        rec.outcome = OUT_FAKE.into();
                        rec.fail_reason = "flac пережат из lossy (спектр)".into();
                    } else if sim.is_some_and(|s| s < crate::fingerprint::SAME_MIN) {
                        rec.outcome = OUT_FP.into();
                        rec.fail_reason = format!(
                            "звук не совпал с оригиналом (сходство {:.0}%)",
                            sim.unwrap() * 100.0
                        );
                    } else {
                        rec.outcome = OUT_OK.into();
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
                    rec.outcome = classify_error(&msg).to_string();
                    rec.fail_reason = first_line(&msg);
                }
            }

            rec.t_search_net_adjusted_ms =
                adjusted_search_ms(rec.t_search_ms, rec.baseline_rtt_ms);
            rec.t_total_active_ms = rec.t_search_ms
                + rec.t_download_ms
                + rec.t_remux_encode_ms
                + rec.t_anti_fake_ms
                + rec.t_fingerprint_ms
                + rec.t_tagging_ms;

            append_record(&rec, &mut records);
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
        log(format!(
            "[Трек {track_idx}/{total_tracks}: {}] {}{eta_part}",
            want.display(),
            track_notes.join(" | ")
        ));

        if track_idx % 10 == 0 {
            let summary = summarize(&records, &baselines, &opts.label, opts.format, total_tracks);
            let _ = write_summary(&opts.out_dir, &summary, &records);
        }
    }

    let summary = summarize(&records, &baselines, &opts.label, opts.format, total_tracks);
    write_summary(&opts.out_dir, &summary, &records)?;
    Ok(summary)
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

    fn rec(source: &str, outcome: &str) -> BenchRecord {
        let t = Track {
            artist: "Artist".into(),
            title: "Title".into(),
            ..Default::default()
        };
        let mut r = BenchRecord::new(&t, 1, source);
        r.outcome = outcome.into();
        r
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
            "netease",
            RatePolicy { window_secs: 300, max_requests: 45, cost: 2, min_start_interval_ms: 12_000 },
        );
        assert_eq!(lim.wait_for("netease", t0), Duration::ZERO);
        let mut lim = lim;
        lim.acquire("netease", t0);
        // Минимальный интервал стартов: +12 с.
        assert_eq!(lim.wait_for("netease", t0 + Duration::from_secs(1)), Duration::from_secs(11));

        // Окно: максимум 4 запроса / 60 с, цена попытки 2.
        let mut lim2 = SourceRateLimiter::new().with_policy(
            "x",
            RatePolicy { window_secs: 60, max_requests: 4, cost: 2, min_start_interval_ms: 0 },
        );
        lim2.acquire("x", t0);
        lim2.acquire("x", t0 + Duration::from_secs(10));
        // Окно полно (4/4): ждать устаревания первого запроса — до t0+60.
        assert_eq!(
            lim2.wait_for("x", t0 + Duration::from_secs(20)),
            Duration::from_secs(40)
        );
        // После окна свободно.
        assert_eq!(lim2.wait_for("x", t0 + Duration::from_secs(61)), Duration::ZERO);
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
            r.t_search_ms + r.t_download_ms + r.t_remux_encode_ms + r.t_anti_fake_ms + r.t_fingerprint_ms + r.t_tagging_ms,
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
        let loaded = load_existing(&path);
        assert_eq!(loaded.records.len(), 2);
        assert!(loaded.done.contains(&(1, "hires".to_string())));
        assert!(loaded.done.contains(&(2, "ia".to_string())));
        assert!(!loaded.done.contains(&(1, "ia".to_string())));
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
        // Эксклюзив по hires на всех треках; ia — 0 попаданий.
        let mut inactive = rec("zvuk", OUT_INACTIVE);
        inactive.track_idx = 0;
        inactive.fail_reason = "нет токена «Звука» (zvuk_token)".into();
        records.push(inactive);

        let baselines: HashMap<String, Option<u64>> =
            [("hires".to_string(), Some(50)), ("ia".to_string(), Some(80))]
                .into_iter()
                .collect();
        let summary = summarize(&records, &baselines, "https://example.test/pl", BenchFormat::Flac, 4);
        let md = render_markdown(&summary, &records);
        assert!(md.contains("| hires | 4 (100.0) |"), "md:\n{md}");
        assert!(md.contains("inactive_unconfigured"), "md:\n{md}");
        assert!(md.contains("Пресет «Высокий»"), "md:\n{md}");
        assert!(md.contains("Эксклюзивность и пересечения"), "md:\n{md}");
        assert!(md.contains("hires"), "md:\n{md}");
        let parsed: Value = serde_json::from_str(&serde_json::to_string(&summary).unwrap()).unwrap();
        assert_eq!(parsed["recommendations"]["high_order"][0], "hires");
        assert_eq!(parsed["format"], "flac");
    }

    #[test]
    fn percentiles() {
        assert_eq!(median(&[]), None);
        assert_eq!(median(&[10.0, 20.0, 30.0]), Some(20.0));
        assert_eq!(percentile(vec![1.0, 2.0, 3.0, 4.0], 90.0), Some(4.0));
    }
}
