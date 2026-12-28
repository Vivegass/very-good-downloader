//! Настоящие lossless-источники без аккаунтов: Tidal и Qobuz через публичные прокси-API
//! (Monochrome / hifi-api / squid-совместимые JSON-шлюзы). Подключён к каскаду музыки
//! как источник `hires` (см. `music_dl.rs`).
//!
//! Как это работает:
//! 1. `GatewayPool` держит список адресов шлюзов: переменная окружения
//!    `VGD_LOSSLESS_GATEWAYS` через запятую (она — истина, списки не трогаем), иначе —
//!    встроенный список, который сам пополняется из машиночитаемых фидов (см. `FEED_URLS`):
//!    инстанты сообщества мигрируют, зашитые адресы живут неделями. Больной шлюз (403/429/5xx,
//!    страница Cloudflare или таймаут) уходит на кулдаун с ростом при повторах, запрос
//!    мгновенно идёт к следующему.
//! 2. Поддержаны оба поколения диалекта: новое Monochrome (`/search/?s=`, `/search/?i=`,
//!    `/trackManifests/?…`, `/track/?…`, обёртка `data`) и прежнее hifi-api
//!    (`/search?q=`, `/track/isrc/…`, `/track/{id}/playbackinfopostpaywall`).
//! 3. Трек разрешается по ISRC (если известен), иначе поиском «исполнитель + название»;
//!    кандидаты жёстко фильтруются по совпадению имени/названия и длительности (±4 с),
//!    чтобы не взять живую версию, ремикс или чужую запись.
//! 4. Поток запрашивается сначала в высшем lossless-качестве (Tidal `HI_RES_LOSSLESS`,
//!    Qobuz format_id 27 — 24-бит FLAC), затем в LOSSLESS / 6 (16 бит, 44,1 кГц).
//!    AAC/MP3 этот модуль не принимает никогда. Ответом может быть прямая ссылка
//!    или base64-манифест Tidal (`urls: [...]`, mime заявлен или опущен — Monochrome);
//!    файл стримится в целевой `.flac` и до `Ok` проверяется по магии `fLaC`
//!    (или MP4-контейнер с ALAC внутри).

use base64::Engine as _;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::http;
use crate::net::is_network_error;
use crate::i18n::tr;

/// Переменная окружения со списком шлюзов: через запятую или с новой строки.
pub const ENV_GATEWAYS: &str = "VGD_LOSSLESS_GATEWAYS";
/// MIME base64-манифеста Tidal с ссылками на поток.
pub const MANIFEST_MIME: &str = "application/vnd.tidal.bts";
/// Допуск по длительности, секунды (живая версия или ремикс всегда дальше).
pub const DUR_TOLERANCE: f64 = 4.0;

/// Таймауты: соединение 5 с, чтение ответа 25 с.
const CONNECT_SECS: u64 = 5;
const READ_SECS: u64 = 25;
/// Сколько секунд больной шлюз не трогаем (с каждой новой неудачей вдвое дольше, до 16-кратного).
const COOLDOWN: Duration = Duration::from_secs(60);
/// Максимальное число экземпляров в пуле.
const MAX_GATEWAYS: usize = 64;
/// magic-заголовок FLAC.
const FLAC_MAGIC: &[u8; 4] = b"fLaC";
/// Заголовок запросов к шлюзам: пустой или «урлек» у некоторых экземпляров вызывает 403.
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36";

/// Машиночитаемые списки инстантов: официальный JSON Monochrome (обновляется сообществом)
/// и общественный gist FLACidal. Проверяются по порядку, первый удачный ответ используется.
const FEED_URLS: &[&str] = &[
    "https://raw.githubusercontent.com/monochrome-music/monochrome/main/public/instances.json",
    "https://gist.githubusercontent.com/kushiemoon-dev/91914420f2d4378737dd9f1f1ac3dfc9/raw",
];
/// Как часто тянуть списки инстантов (в памяти; после перезапуска — при первом обращении).
const FEED_TTL: Duration = Duration::from_secs(24 * 3600);

/// Встроенные экземпляры (проверены 2026-12: часть старых доменов пропала из DNS,
/// vercel-деплой отключён — потому живые адреса приходят из `FEED_URLS`, а список ниже
/// лишь стартовая точка). Свой список — `VGD_LOSSLESS_GATEWAYS`.
#[cfg(test)]
const BUILTIN_GATEWAYS: &[&str] = &[
    "https://monochrome-api.samidy.com",
    "https://tracks.monochrome.st",
    "https://dabmusic.xyz",
];

/// Мёртвые домены (DNS `os error 11001`): в боевом логе снова всплывали из
/// старых кэшей/фидов. Отфильтровываются принудительно из любого списка —
/// встроенного, фидов, env и уже собранного пула.
const DEAD_GATEWAY_HOSTS: &[&str] = &["qobuz.squid.wtf", "tidal.monochrome.to"];

/// Шлюз на мёртвом домене — в пул не попадает никогда.
fn is_dead_gateway(base: &str) -> bool {
    let b = base.to_ascii_lowercase();
    DEAD_GATEWAY_HOSTS.iter().any(|h| b.contains(h))
}

/// Слова-отметки варианта записи в названии: совпадением не считаются.
const VARIANT_WORDS: &[&str] = &[
    "remix",
    "remixes",
    "mix",
    "live",
    "bootleg",
    "cover",
    "karaoke",
    "instrumental",
    "rework",
    "flip",
];
/// Слова-мусор изданий (ремастеры, издания) — на совпадение не влияют.
const NOISE_WORDS: &[&str] = &[
    "remaster",
    "remastered",
    "remasterizado",
    "version",
    "edition",
    "deluxe",
    "reissue",
    "anniversary",
    "explicit",
    "single",
];

// ---------- шлюзы ----------

/// Какому API подражает шлюз: Tidal-подобный (Monochrome / hifi-api / squid) или
/// Qobuz-подобный (squid / qobuz-dl).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApiKind {
    Tidal,
    Qobuz,
}

impl ApiKind {
    /// Ступени качества по убыванию: 27 — 24-бит FLAC (HI_RES_LOSSLESS), 6 — 16 бит 44,1 кГц (LOSSLESS).
    pub fn qualities(self) -> &'static [u32] {
        &[27, 6]
    }

    /// Значение параметра качества для запроса этого API.
    pub fn quality_param(self, quality: u32) -> String {
        match self {
            ApiKind::Tidal if quality >= 27 => "HI_RES_LOSSLESS".into(),
            ApiKind::Tidal => "LOSSLESS".into(),
            ApiKind::Qobuz => quality.to_string(),
        }
    }
}

/// Один экземпляр шлюза и его состояние (кулдаун в памяти, наружу не выходит).
#[derive(Clone, Debug)]
pub struct Gateway {
    pub base: String,
    pub kind: ApiKind,
    /// не пробовать до этого момента (после 403/429/5xx, Cloudflare или таймаута)
    cool_until: Option<Instant>,
    /// подряд идущие неудачи — кулдаун растёт вдвое с каждой
    fails: u32,
}

/// Итог одной попытки через шлюз.
#[derive(Clone, Debug, PartialEq)]
pub enum TryError {
    /// Network/reset, timeout, 5xx or Cloudflare death; cool it and exclude this
    /// hostname for the current track.
    Cooldown(String),
    /// 403/429 retain the gateway's global cooldown without track-local host exclusion.
    CooldownNoTrack(String),
    /// Здесь трека нет (404, пустой поиск, несовместимый ответ) — следующая точка без кулдауна.
    Skip(String),
}
#[derive(Debug)]
enum TrackPoolError {
    Excluded,
    NoMatch,
    Failed(String),
}

/// Пул шлюзов: перебор по порядку, кулдаун больным экземплярам, мгновенный переезд к следующему.
pub struct GatewayPool {
    gateways: Mutex<Vec<Gateway>>,
    cooldown: Duration,
    /// когда последний раз тянули списки инстантов (in-memory)
    feed_at: Mutex<Option<Instant>>,
    /// пул из встроенного списка (без пользовательского override) — фиды пополняют его сами
    feeds_enabled: bool,
}

impl GatewayPool {
    /// Only explicitly configured gateways. No automatic third-party feeds.
    pub fn from_env() -> Self {
        match std::env::var(ENV_GATEWAYS).ok().and_then(|s| {
            let v = parse_gateways(&s);
            (!v.is_empty()).then_some(v)
        }) {
            Some(bases) => Self::new(bases),
            None => Self::new(Vec::new()),
        }
    }

    /// Встроенный список с включённым автообновлением из фидов.
    #[cfg(test)]
    fn default_feeds() -> Self {
        let mut pool = Self::new(BUILTIN_GATEWAYS.iter().map(|s| s.to_string()).collect());
        pool.feeds_enabled = true;
        pool
    }

    /// Пул из адресов: вид API определяется по адресам (`qobuz…` — Qobuz, остальное — Tidal).
    pub fn new(bases: Vec<String>) -> Self {
        let gateways = bases
            .into_iter()
            .filter(|b| !is_dead_gateway(b))
            .map(|b| {
                let base = normalize_base(&b);
                Gateway {
                    kind: infer_kind(&b),
                    base,
                    cool_until: None,
                    fails: 0,
                }
            })
            .take(MAX_GATEWAYS)
            .collect();
        Self {
            gateways: Mutex::new(gateways),
            cooldown: COOLDOWN,
            feed_at: Mutex::new(None),
            feeds_enabled: false,
        }
    }

    /// Пул с коротким кулдауном (для проверки порядка перебора).
    pub fn with_cooldown<'a, I: IntoIterator<Item = &'a str>>(
        bases: I,
        cooldown: Duration,
    ) -> Self {
        let mut pool = Self::new(bases.into_iter().map(String::from).collect());
        pool.cooldown = cooldown;
        pool
    }

    /// Потянуть машиночитаемые списки инстантов (не чаще `FEED_TTL`) и добавить новые.
    /// Список пользователя (`VGD_LOSSLESS_GATEWAYS`) — истина: фиды отключены.
    pub fn refresh_from_feeds(&self) {
        if !self.feeds_enabled {
            return;
        }
        {
            let mut at = self.feed_at.lock().unwrap();
            if at.map(|t| t.elapsed() < FEED_TTL).unwrap_or(false) {
                return;
            }
            // отмечаем до запросов: упавший фид не должен долбиться при каждом скачивании
            *at = Some(Instant::now());
        }
        let mut found: Vec<String> = Vec::new();
        for url in FEED_URLS {
            match fetch_text(url) {
                Ok(text) => found.extend(parse_instance_feed(&text)),
                Err(_) => continue,
            }
        }
        self.add_missing(found);
    }

    /// Добавить неизвестные экземпляры (нормализация, вид API по адресу; предел `MAX_GATEWAYS`).
    fn add_missing(&self, bases: Vec<String>) {
        let mut gateways = self.gateways.lock().unwrap();
        for b in bases {
            if is_dead_gateway(&b) {
                continue;
            }
            let gw = Gateway {
                kind: infer_kind(&b),
                base: normalize_base(&b),
                cool_until: None,
                fails: 0,
            };
            if gateways.len() >= MAX_GATEWAYS || gateways.iter().any(|g| g.base == gw.base) {
                continue;
            }
            gateways.push(gw);
        }
    }

    /// Адреса шлюзов по порядку (для журнала и тестов).
    pub fn bases(&self) -> Vec<String> {
        self.lock().iter().map(|g| g.base.clone()).collect()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<Gateway>> {
        self.gateways.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Пометить экземпляр больным: кулдаун с ростом при повторах.
    fn cool(&self, idx: usize, now: Instant) {
        let mut gws = self.lock();
        let Some(g) = gws.get_mut(idx) else {
            return;
        };
        g.fails = g.fails.saturating_add(1);
        let mult = 1u32 << (g.fails.saturating_sub(1)).min(4); // 1, 2, 4, 8, 16
        g.cool_until = Some(now + self.cooldown * mult);
    }

    /// Экземпляр ответил — счетчик неудач обнуляется.
    fn heal(&self, idx: usize) {
        let mut gws = self.lock();
        if let Some(g) = gws.get_mut(idx) {
            g.fails = 0;
            g.cool_until = None;
        }
    }

    /// Операция по очереди на каждом доступном шлюзе. Первый `Ok` — итог;
    /// `Cooldown` кладёт шлюз на паузу и сразу переходит к следующему, `Skip` — просто дальше.
    pub fn try_each<T>(
        &self,
        op: impl FnMut(&str, ApiKind) -> Result<T, TryError>,
    ) -> Result<T, String> {
        self.try_each_track(&mut std::collections::HashSet::new(), op)
    }

    /// Like `try_each`, but remembers failed hostnames for the caller's full
    /// track scope. Aliases on that host are not separately requested.
    pub fn try_each_track<T>(
        &self,
        dead_hosts: &mut std::collections::HashSet<String>,
        op: impl FnMut(&str, ApiKind) -> Result<T, TryError>,
    ) -> Result<T, String> {
        match self.try_each_track_until(dead_hosts, op, |_| true) {
            Ok(value) => Ok(value),
            Err(TrackPoolError::Excluded) => Err(tr(
                "все шлюзы исключены для этого трека",
                "all gateways are excluded for this track",
            )
            .into()),
            Err(TrackPoolError::NoMatch) => Err(tr(
                "ни один шлюз не ответил",
                "none of the gateways responded",
            )
            .into()),
            Err(TrackPoolError::Failed(error)) => Err(error),
        }
    }

    fn try_each_track_until<T>(
        &self,
        dead_hosts: &mut std::collections::HashSet<String>,
        mut op: impl FnMut(&str, ApiKind) -> Result<T, TryError>,
        is_done: impl Fn(&T) -> bool,
    ) -> Result<T, TrackPoolError> {
        let now = Instant::now();
        let all: Vec<(usize, String, ApiKind, bool)> = {
            let gws = self.lock();
            gws.iter()
                .enumerate()
                .map(|(i, g)| {
                    (
                        i,
                        g.base.clone(),
                        g.kind,
                        g.cool_until.is_none_or(|t| now >= t),
                    )
                })
                .collect()
        };
        if all.is_empty() {
            return Err(TrackPoolError::Failed(
                tr("шлюзы lossless не заданы", "lossless gateways not configured").into(),
            ));
        }
        if all.iter().all(|(_, base, _, _)| dead_hosts.contains(&gateway_host(base))) {
            return Err(TrackPoolError::Excluded);
        }
        let snap: Vec<_> = all
            .into_iter()
            .filter(|(_, base, _, available)| {
                *available && !dead_hosts.contains(&gateway_host(base))
            })
            .collect();
        if snap.is_empty() {
            return Err(TrackPoolError::Failed(
                tr(
                    "все шлюзы lossless на кулдауне — позже попробую снова",
                    "all lossless gateways are on cooldown — will retry later",
                )
                .into(),
            ));
        }
        let mut last = tr("ни один шлюз не ответил", "none of the gateways responded").to_string();
        let mut saw_soft_miss = false;
        let mut saw_cooldown = false;
        for (idx, base, kind, _) in snap {
            let host = gateway_host(&base);
            if dead_hosts.contains(&host) {
                continue;
            }
            match op(&base, kind) {
                Ok(v) => {
                    self.heal(idx);
                    if is_done(&v) {
                        return Ok(v);
                    }
                    saw_soft_miss = true;
                }
                Err(TryError::Cooldown(m)) => {
                    self.cool(idx, now);
                    dead_hosts.insert(host);
                    saw_cooldown = true;
                    last = format!("{base}: {m}");
                }
                Err(TryError::CooldownNoTrack(m)) => {
                    self.cool(idx, now);
                    saw_cooldown = true;
                    last = format!("{base}: {m}");
                }
                Err(TryError::Skip(m)) => {
                    saw_soft_miss = true;
                    last = format!("{base}: {m}");
                }
            }
        }
        if saw_cooldown {
            Err(TrackPoolError::Failed(last))
        } else if saw_soft_miss {
            Err(TrackPoolError::NoMatch)
        } else {
            Err(TrackPoolError::Failed(last))
        }
    }

    fn global_cell() -> &'static OnceLock<GatewayPool> {
        static POOL: OnceLock<GatewayPool> = OnceLock::new();
        &POOL
    }

    /// Общий пул процесса: список шлюзов читается из окружения один раз.
    pub fn global() -> &'static GatewayPool {
        Self::global_cell().get_or_init(GatewayPool::from_env)
    }
}

fn gateway_host(base: &str) -> String {
    let authority = base
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or(base)
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .rsplit('@')
        .next()
        .unwrap_or("");
    let host = if authority.starts_with('[') {
        authority.split(']').next().unwrap_or(authority)
    } else {
        authority.split(':').next().unwrap_or(authority)
    };
    host.to_ascii_lowercase()
}

/// Список адресов из строки окружения: запятые, точки с запятой и переводы строк.
pub fn parse_gateways(s: &str) -> Vec<String> {
    s.split([',', ';', '\n'])
        .map(|p| p.trim().trim_matches('"').trim())
        .filter(|p| !p.is_empty())
        .map(String::from)
        .collect()
}

/// Инстанты из тела фида: ключи `api`/`streaming`/`tidal` — Tidal-диалект, `qobuz` — Qobuz
/// (адресам без слова «qobuz» добавляется префикс-пометка вида API), верхний массив строк
/// тоже допустим. Прочие ключи (например `amazon`) не берём: их диалект модуль не знает.
pub fn parse_instance_feed(text: &str) -> Vec<String> {
    let Ok(v) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) else {
        return Vec::new();
    };
    let clean = |out: Vec<String>| out.into_iter().filter(|u| !is_dead_gateway(u)).collect();
    if let Some(a) = v.as_array() {
        return clean(
            a.iter()
                .filter_map(Value::as_str)
                .map(String::from)
                .collect(),
        );
    }
    let mut out: Vec<String> = Vec::new();
    for key in ["api", "streaming", "tidal", "qobuz"] {
        let Some(a) = v.get(key).and_then(Value::as_array) else {
            continue;
        };
        for u in a.iter().filter_map(Value::as_str) {
            if key == "qobuz" && !u.to_ascii_lowercase().contains("qobuz") {
                out.push(format!("qobuz:{u}"));
            } else {
                out.push(u.to_string());
            }
        }
    }
    clean(out)
}

/// Адрес без лишнего: префиксы `tidal:`/`qobuz:` сняты, схема добавлена, хвостовой «/» убран.
fn normalize_base(base: &str) -> String {
    let b = base
        .trim()
        .trim_start_matches("tidal:")
        .trim_start_matches("qobuz:")
        .trim();
    let b = if b.starts_with("http://") || b.starts_with("https://") {
        b.to_string()
    } else {
        format!("https://{b}")
    };
    b.trim_end_matches('/').to_string()
}

/// Вид API по адресу: у Qobuz-совместимых в адресе «qobuz», у остальных — Tidal-диалект.
fn infer_kind(base: &str) -> ApiKind {
    let b = base.to_ascii_lowercase();
    if b.starts_with("qobuz") || b.contains("qobuz") {
        ApiKind::Qobuz
    } else {
        ApiKind::Tidal
    }
}

// ---------- запрос трека ----------

/// Данные трека для поиска (сводка `music::Track`).
pub struct TrackQuery<'a> {
    pub artist: &'a str,
    pub title: &'a str,
    /// длительность в секундах, если известна — участвует в фильтре совпадений
    pub duration: Option<f64>,
    /// ISRC, если известен — разрешение начинается с него
    pub isrc: Option<&'a str>,
}

impl<'a> TrackQuery<'a> {
    pub fn new(artist: &'a str, title: &'a str) -> Self {
        Self {
            artist,
            title,
            duration: None,
            isrc: None,
        }
    }
}

/// Кандидат трека на шлюзе (название/исполнитель/длительность уже сверены при отборе).
struct Candidate {
    id: String,
    bit_depth: f64,
    sample_rate: f64,
}

/// Скачать настоящий FLAC трека через общий пул шлюзов; список шлюзов при этом
/// сам пополняется из машиночитаемых фидов (не чаще раза в сутки).
/// `Ok(true)` — файл готов и проверен; `Ok(false)` — lossless не нашёлся ни на одном шлюзе;
/// `Err` — все шлюзы недоступны (сеть, кулдауны).
pub fn download_lossless_gateway(q: &TrackQuery, dst: &Path) -> Result<bool, String> {
    download_lossless_gateway_track(q, dst, &mut std::collections::HashSet::new())
}

/// Track-scoped gateway entry point. The caller retains `dead_hosts` over
/// same-track recovery attempts so aliases are not retried after a network death.
pub fn download_lossless_gateway_track(
    q: &TrackQuery,
    dst: &Path,
    dead_hosts: &mut std::collections::HashSet<String>,
) -> Result<bool, String> {
    let pool = GatewayPool::global();
    require_configured(pool)?;
    download_with_pool_track(pool, q, dst, dead_hosts)
}

fn require_configured(pool: &GatewayPool) -> Result<(), String> {
    if pool.gateways.lock().unwrap_or_else(std::sync::PoisonError::into_inner).is_empty() {
        return Err(crate::i18n::tr("публичные шлюзы Hi-Res отключены: нет официального API",
            "public Hi-Res gateways disabled: no official API").into());
    }
    Ok(())
}

#[test]
fn public_gateway_disabled_without_configuration() {
    assert!(require_configured(&GatewayPool::new(Vec::new())).is_err());
    assert!(require_configured(&GatewayPool::new(vec!["https://fixture.example".into()])).is_ok());
}

/// То же с явным пулом (для проверок и отдельных списков шлюзов).
pub fn download_with_pool(pool: &GatewayPool, q: &TrackQuery, dst: &Path) -> Result<bool, String> {
    download_with_pool_track(pool, q, dst, &mut std::collections::HashSet::new())
}

pub fn download_with_pool_track(
    pool: &GatewayPool,
    q: &TrackQuery,
    dst: &Path,
    dead_hosts: &mut std::collections::HashSet<String>,
) -> Result<bool, String> {
    let result = pool.try_each_track_until(
        dead_hosts,
        |base, kind| {
            attempt(
                &Gateway {
                    base: base.to_string(),
                    kind,
                    cool_until: None,
                    fails: 0,
                },
                q,
                dst,
            )
        },
        Option::is_some,
    );
    match result {
        Ok(Some(_)) => Ok(true),
        Ok(None) | Err(TrackPoolError::Excluded | TrackPoolError::NoMatch) => Ok(false),
        Err(TrackPoolError::Failed(error)) => Err(error),
    }
}

/// Один шлюз: найти кандидатов и скачать первый подходящий поток.
/// `Ok(None)` — здесь подходящего lossless нет, пробовать следующий шлюз.
fn attempt(gw: &Gateway, q: &TrackQuery, dst: &Path) -> Result<Option<PathBuf>, TryError> {
    let cands = resolve_candidates(gw, q)?;
    for cand in cands.iter().take(6) {
        for quality in gw.kind.qualities() {
            // Ступень качества: 24-бит → 16 бит, AAC/MP3 не запрашиваем вовсе.
            let urls = playback_urls(gw.kind, &gw.base, &cand.id, *quality);
            let v = match fetch_json_any(&urls) {
                Ok(v) => v,
                Err(TryError::Cooldown(m)) => return Err(TryError::Cooldown(m)),
                Err(TryError::CooldownNoTrack(m)) => return Err(TryError::CooldownNoTrack(m)),
                Err(TryError::Skip(_)) => continue, // этой ступени у шлюза нет — следующая
            };
            if response_is_lossy(&v) {
                continue; // кодек заявил aac/mp3 — не наш профиль, пробуем ниже ступенью
            }
            let urls = match extract_stream_urls(&v) {
                Ok(u) => u,
                Err(TryError::Cooldown(m)) => return Err(TryError::Cooldown(m)),
                Err(TryError::CooldownNoTrack(m)) => return Err(TryError::CooldownNoTrack(m)),
                Err(TryError::Skip(_)) => continue,
            };
            for u in urls.iter().take(2) {
                match download_stream(u, dst) {
                    Ok(()) => return Ok(Some(dst.to_path_buf())),
                    Err(TryError::Cooldown(m)) => return Err(TryError::Cooldown(m)),
                    Err(TryError::CooldownNoTrack(m)) => return Err(TryError::CooldownNoTrack(m)),
                    Err(TryError::Skip(_)) => continue,
                }
            }
        }
    }
    Ok(None)
}

/// Кандидаты трека на шлюзе: сначала ISRC (если шлюз умеет), затем поиск по названию.
fn resolve_candidates(gw: &Gateway, q: &TrackQuery) -> Result<Vec<Candidate>, TryError> {
    let mut out: Vec<Candidate> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    if let Some(isrc) = q.isrc.map(str::trim).filter(|s| !s.is_empty()) {
        let isrc = isrc.to_ascii_uppercase().replace(['-', ' '], "");
        let urls = isrc_urls(gw.kind, &gw.base, &isrc);
        if !urls.is_empty() {
            match fetch_json_any(&urls) {
                Ok(v) => {
                    for c in collect_candidates(&v, q) {
                        if seen.insert(c.id.clone()) {
                            out.push(c);
                        }
                    }
                }
                Err(TryError::Cooldown(m)) => return Err(TryError::Cooldown(m)),
                Err(TryError::CooldownNoTrack(m)) => return Err(TryError::CooldownNoTrack(m)),
                Err(TryError::Skip(_)) => {} // ISRC-пути нет — обычный поиск
            }
        }
    }
    if out.is_empty() {
        let query = format!("{} {}", q.artist.trim(), q.title.trim())
            .trim()
            .to_string();
        let v = fetch_json_any(&search_urls(gw.kind, &gw.base, &query))?;
        for c in collect_candidates(&v, q) {
            if seen.insert(c.id.clone()) {
                out.push(c);
            }
        }
    }
    Ok(out)
}

// ---------- разбор ответов ----------

/// Треки из ответа поиска: массив под любым из известных ключей (или сам ответ).
fn track_array<'a>(v: &'a Value) -> Vec<&'a Value> {
    if let Some(a) = v.as_array() {
        return a.iter().collect();
    }
    for key in ["tracks", "items", "data", "results"] {
        let Some(node) = v.get(key) else {
            continue;
        };
        if let Some(a) = node.as_array() {
            return a.iter().collect();
        }
        if let Some(a) = node.get("items").and_then(Value::as_array) {
            return a.iter().collect();
        }
    }
    Vec::new()
}

/// Кандидаты, прошедшие строгий фильтр, — сначала самый «высокий» мастер (24 бит, 192 кГц).
fn collect_candidates(v: &Value, q: &TrackQuery) -> Vec<Candidate> {
    // некоторые шлюзы заворачивают одиночный трек в {"track": {…}}
    let v = match v.get("track") {
        Some(t) if t.is_object() => t,
        _ => v,
    };
    let mut out = Vec::new();
    let push = |t: &Value, out: &mut Vec<Candidate>| {
        let id = s_of(t, &["id", "trackId", "track_id", "uuid"]).unwrap_or_default();
        let title = s_of(t, &["title", "name", "trackName"]).unwrap_or_default();
        if id.is_empty() || title.is_empty() {
            return;
        }
        let artist = artist_of(t);
        let duration = f_of(t, &["duration", "length", "durationSec"]);
        if !candidate_matches(q, &title, &artist, duration) {
            return;
        }
        out.push(Candidate {
            id,
            bit_depth: f_of(
                t,
                &[
                    "maximumBitDepth",
                    "maximum_bit_depth",
                    "bitDepth",
                    "bit_depth",
                ],
            )
            .unwrap_or(0.0),
            sample_rate: f_of(
                t,
                &[
                    "maximumSamplingRate",
                    "maximum_sampling_rate",
                    "sampleRate",
                    "sampling_rate",
                ],
            )
            .unwrap_or(0.0),
        });
    };
    // одиночный объект (ответ ISRC-поиска)…
    if v.get("id").is_some() && (v.get("title").is_some() || v.get("name").is_some()) {
        push(v, &mut out);
    }
    // …или массив кандидатов из поиска
    for t in track_array(v) {
        push(t, &mut out);
    }
    // hi-res выше: 24 бит 192 кГц раньше 16 бит 44,1 кГц (порядок поиска сохраняется при равенстве)
    out.sort_by(|a, b| {
        b.bit_depth
            .partial_cmp(&a.bit_depth)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(
                b.sample_rate
                    .partial_cmp(&a.sample_rate)
                    .unwrap_or(std::cmp::Ordering::Equal),
            )
    });
    out
}

/// Первая непустая строка из полей.
fn s_of(v: &Value, keys: &[&str]) -> Option<String> {
    for k in keys {
        let Some(n) = v.get(k) else { continue };
        if let Some(s) = n.as_str() {
            if !s.trim().is_empty() {
                return Some(s.trim().to_string());
            }
        } else if let Some(i) = n.as_i64() {
            return Some(i.to_string());
        } else if let Some(f) = n.as_f64() {
            if f.fract() == 0.0 {
                return Some((f as i64).to_string());
            }
            return Some(f.to_string());
        }
    }
    None
}

/// Первое число из полей.
fn f_of(v: &Value, keys: &[&str]) -> Option<f64> {
    for k in keys {
        if let Some(n) = v.get(k) {
            if let Some(f) = n.as_f64() {
                return Some(f);
            }
        }
    }
    None
}

/// Исполнитель из любых форм: строка, {name}, массив [{name}], «performer».
fn artist_of(v: &Value) -> String {
    for k in ["artist", "artistName", "performer", "composer", "artists"] {
        let Some(n) = v.get(k) else { continue };
        if let Some(s) = n.as_str() {
            if !s.trim().is_empty() {
                return s.to_string();
            }
            continue;
        }
        if let Some(s) = n.get("name").and_then(Value::as_str) {
            if !s.trim().is_empty() {
                return s.to_string();
            }
            continue;
        }
        if let Some(first) = n.get(0) {
            if let Some(s) = first.get("name").and_then(Value::as_str) {
                if !s.trim().is_empty() {
                    return s.to_string();
                }
            }
        }
    }
    String::new()
}

/// Строгий фильтр: совпадение исполнителя и названия плюс допуск по длительности.
pub(crate) fn candidate_matches(
    q: &TrackQuery,
    title: &str,
    artist: &str,
    cand_dur: Option<f64>,
) -> bool {
    if q.title.trim().is_empty() || title.trim().is_empty() {
        return false;
    }
    artist_matches(q.artist, artist)
        && title_matches(q.title, title)
        && duration_ok(q.duration, cand_dur)
}

/// Совпадение названий: нормализованные слова пересекаются достаточно, а лишние слова
/// кандидата не отмечают вариант (ремикс, живая запись, кавер). Используется также
/// в жёсткой сверке файлов Internet Archive (`ia_dl`).
pub(crate) fn title_matches(want: &str, cand: &str) -> bool {
    let w = tokens(want);
    let c = tokens(cand);
    if w.is_empty() || c.is_empty() {
        return false;
    }
    let inter = w.iter().filter(|t| c.contains(t)).count();
    if (inter as f32) / (w.len() as f32) < 0.8 {
        return false;
    }
    let extras: Vec<&String> = c.iter().filter(|t| !w.contains(t)).collect();
    !extras.iter().any(|t| VARIANT_WORDS.contains(&t.as_str()))
}

/// Совпадение исполнителей: главное слово первое, полное вхождение — тоже совпадение.
/// Пустой запрос не судим; используется также в `ia_dl`.
pub(crate) fn artist_matches(want: &str, cand: &str) -> bool {
    let mut w = tokens(want);
    let mut c = tokens(cand);
    // определённый артикль в начале не считается («The Prodigy» = «Prodigy»)
    if w.first().map(String::as_str) == Some("the") && w.len() > 1 {
        w.remove(0);
    }
    if c.first().map(String::as_str) == Some("the") && c.len() > 1 {
        c.remove(0);
    }
    if w.is_empty() {
        return true; // исполнителя не знаем — не судим
    }
    if c.is_empty() {
        return false;
    }
    w[0] == c[0] || w.iter().all(|t| c.contains(t))
}

/// Длительность: известны обе — разрыв не больше `DUR_TOLERANCE`; иначе не судим.
fn duration_ok(want: Option<f64>, cand: Option<f64>) -> bool {
    match (want, cand) {
        (Some(w), Some(c)) => (c - w).abs() <= DUR_TOLERANCE,
        _ => true,
    }
}

/// Слова для сравнения: нижний регистр, только буквы/цифры; «feat…» и далее отрезано,
/// слова ремастеров/изданий и годы выброшены (они не отличают записи).
fn tokens(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    for raw in s.to_lowercase().split(|c: char| !c.is_alphanumeric()) {
        let t = raw.trim();
        if t.is_empty() {
            continue;
        }
        match t {
            // приглашённые исполнители — не часть названия
            "feat" | "ft" | "featuring" => break,
            t if NOISE_WORDS.contains(&t) => {}
            // год издания/ремастера — не отличает записи
            t if t.len() == 4
                && t.bytes().all(|b| b.is_ascii_digit())
                && (1900..=2099).contains(&t.parse::<u32>().unwrap_or(0)) => {}
            _ => out.push(t.to_string()),
        }
    }
    out
}

// ---------- ссылка на поток ----------

/// Поток заявлен lossless (flac/alac)? `None` — сведений нет, решит проверка контейнера.
pub fn codec_is_lossless(v: &Value) -> Option<bool> {
    if let Some(codec) = s_of(v, &["codecs", "codec", "mimeType", "mime_type", "mime"]) {
        let codec = codec.to_ascii_lowercase();
        if codec.contains("flac") || codec.contains("alac") {
            return Some(true);
        }
        if codec.contains("aac")
            || codec.contains("mp3")
            || codec.contains("mpeg")
            || codec.contains("mp4a")
        {
            return Some(false);
        }
    }
    let quality = s_of(v, &["audioQuality", "audio_quality", "quality"])?.to_ascii_uppercase();
    if quality.contains("LOSSLESS") {
        Some(true)
    } else if quality == "HIGH" || quality == "LOW" {
        Some(false)
    } else {
        None
    }
}

/// Ответ шлюза в целом обещает lossy-поток (учитываем и вложенные format/manifest).
fn response_is_lossy(v: &Value) -> bool {
    let nested = ["format", "manifest"]
        .iter()
        .any(|k| v.get(k).filter(|n| n.is_object()).map(codec_is_lossless) == Some(Some(false)));
    codec_is_lossless(&v) == Some(false) || nested
}

/// Расшифровать base64-манифест Tidal (`application/vnd.tidal.bts`) и достать URL потоков.
pub fn decode_manifest(mime: &str, manifest: &str) -> Result<Vec<String>, String> {
    let mime = mime.split(';').next().unwrap_or("").trim();
    if !mime.eq_ignore_ascii_case(MANIFEST_MIME) {
        return Err(crate::tr_format!(
            "неизвестный тип манифеста: {}",
            "unknown manifest type: {}",
            mime
        ));
    }
    let raw = b64_decode(manifest)
        .map_err(|e| crate::tr_format!("манифест не в base64: {}", "manifest is not base64: {}", e))?;
    let text = String::from_utf8_lossy(&raw);
    let v: Value = serde_json::from_str(text.trim())
        .map_err(|e| crate::tr_format!("манифест не json: {}", "manifest is not json: {}", e))?;
    let urls = v
        .get("urls")
        .and_then(Value::as_array)
        .ok_or_else(|| tr("в манифесте нет urls", "manifest has no urls").to_string())?;
    Ok(urls
        .iter()
        .filter_map(Value::as_str)
        .map(String::from)
        .filter(|u| u.starts_with("http"))
        .collect())
}

/// base64 в стандартной и url-safe записи, с паддингом и без.
fn b64_decode(s: &str) -> Result<Vec<u8>, String> {
    let cleaned: String = s.trim().replace(['\n', '\r', ' '], "");
    for e in [
        base64::engine::general_purpose::STANDARD,
        base64::engine::general_purpose::STANDARD_NO_PAD,
        base64::engine::general_purpose::URL_SAFE,
        base64::engine::general_purpose::URL_SAFE_NO_PAD,
    ] {
        if let Ok(v) = e.decode(cleaned.as_bytes()) {
            return Ok(v);
        }
    }
    Err(tr("не распознана base64-запись", "unrecognized base64 data").into())
}

/// URL-ы потока из ответа шлюза: base64-манифест, распакованный манифест или прямая ссылка.
/// Некоторые шлюзы заворачивают ответ в объект `data` или массив записей (Monochrome).
fn extract_stream_urls(v: &Value) -> Result<Vec<String>, TryError> {
    // обёртка {"data": …} (объект или массив) — спускаемся внутрь
    let mut v = v;
    if let Some(d) = v.get("data") {
        if d.is_array() {
            return extract_stream_urls(d);
        }
    }
    for _ in 0..3 {
        match v.get("data") {
            Some(d) if d.is_object() => v = d,
            _ => break,
        }
    }
    // массив записей (сведения трека + playback): побеждает первая со ссылкой
    if let Some(arr) = v.as_array() {
        let mut last = TryError::Skip(tr("в массиве ответа нет ссылок", "response array has no links").into());
        for e in arr {
            match extract_stream_urls(e) {
                Ok(u) if !u.is_empty() => return Ok(u),
                Ok(_) => {}
                Err(m) => last = m,
            }
        }
        return Err(last);
    }
    // манифест Tidal: строка base64; mime заявляют не все шлюзы (Monochrome) — тогда
    // пробуем разобрать как стандартный манифест без проверки типа
    if let Some(man) = s_of(v, &["manifest"]) {
        let mime = s_of(v, &["manifestMimeType", "manifest_mime_type"]).unwrap_or_default();
        let ok_mime = mime
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .eq_ignore_ascii_case(MANIFEST_MIME);
        return match decode_manifest(if ok_mime { &mime } else { MANIFEST_MIME }, &man) {
            Ok(urls) if !urls.is_empty() => Ok(urls),
            Ok(_) => Err(TryError::Skip(tr("в манифесте нет ссылок", "manifest has no links").into())),
            Err(m) => Err(TryError::Skip(m)),
        };
    }
    // манифест пришёл уже распакованным объектом
    if let Some(m) = v.get("manifest") {
        if m.is_object() {
            let urls = urls_from_value(m);
            if !urls.is_empty() {
                return Ok(urls);
            }
        }
    }
    let urls = urls_from_value(v);
    if urls.is_empty() {
        Err(TryError::Skip(tr("в ответе нет ссылки на поток", "response has no stream link").into()))
    } else {
        Ok(urls)
    }
}

/// Ссылки из полей `urls`/`url` и друзей.
fn urls_from_value(v: &Value) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(a) = v.get("urls").and_then(Value::as_array) {
        out.extend(
            a.iter()
                .filter_map(Value::as_str)
                .map(String::from)
                .filter(|u| u.starts_with("http")),
        );
    }
    for k in ["url", "audioUrl", "flacUrl", "playUrl"] {
        if let Some(u) = s_of(v, &[k]) {
            if u.starts_with("http") {
                out.push(u);
            }
        }
    }
    out
}

// ---------- скачивание ----------

/// Стриминг в целевой файл с проверкой контейнера до `Ok`. Частичный файл убирается.
fn download_stream(url: &str, dst: &Path) -> Result<(), TryError> {
    let result = (|| -> Result<(), TryError> {
        let code = http::get(url)
            .ua(UA)
            .timeout(READ_SECS)
            .connect_timeout(CONNECT_SECS)
            .download(dst)
            .map_err(|e| {
                if is_network_error(&e) {
                    TryError::Cooldown(e)
                } else {
                    TryError::Skip(e)
                }
            })?;
        if !(200..300).contains(&code) {
            return Err(classify_status(code));
        }
        validate_file(dst)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(dst);
    }
    result
}

/// Первые байты скачанного: настоящий FLAC или MP4-контейнер, а не страница ошибки/мусор.
pub fn container_is_lossless(head: &[u8]) -> bool {
    head.starts_with(FLAC_MAGIC) || (head.len() >= 12 && &head[4..8] == b"ftyp")
    // mp4: alac проверяется при чтении
}

/// Проверка готового файла: `fLaC` на месте; MP4 принимается только с ALAC внутри
/// (иначе это AAC, который модуль не принимает). Файл не трогается — уборка в `download_stream`.
fn validate_file(path: &Path) -> Result<(), TryError> {
    let Ok(mut f) = std::fs::File::open(path) else {
        return Err(TryError::Skip(tr("скачанный файл не открылся", "downloaded file didn't open").into()));
    };
    let mut head = [0u8; 12];
    let got = fill(&mut f, &mut head);
    if got < 12 {
        return Err(TryError::Skip(crate::tr_format!(
            "файл короче 12 байт ({})",
            "file is shorter than 12 bytes ({})",
            got
        )));
    }
    if head[..4] == *FLAC_MAGIC {
        return Ok(());
    }
    if &head[4..8] == b"ftyp" {
        // в первых 64 КБ mp4-файла должен найтись кодек ALAC
        let mut probe = vec![0u8; 64 << 10];
        probe[..12].copy_from_slice(&head);
        let n = fill(&mut f, &mut probe[12..]) + 12;
        if window_find(&probe[..n], b"alac").is_some() {
            return Ok(());
        }
        return Err(TryError::Skip(
            tr("mp4-контейнер без alac — это aac", "mp4 container without alac is aac").into(),
        ));
    }
    Err(TryError::Skip(
        tr(
            "это не FLAC (html-страница шлюза или другой контейнер)",
            "this isn't FLAC (gateway html page or another container)",
        )
        .into(),
    ))
}

/// Читать до заполнения буфера или конца потока; сколько байт получилось.
fn fill(f: &mut std::fs::File, buf: &mut [u8]) -> usize {
    let mut n = 0usize;
    while n < buf.len() {
        match std::io::Read::read(f, &mut buf[n..]) {
            Ok(0) => break,
            Ok(k) => n += k,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
    n
}

fn window_find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

// ---------- HTTP ----------

/// Код ответа: 403/429/5xx — шлюз болен, остальное — «здесь нет».
fn classify_status(code: u16) -> TryError {
    match code {
        403 | 429 => TryError::CooldownNoTrack(crate::tr_format!(
            "шлюз отказал ({})",
            "gateway refused ({})",
            code
        )),
        c if c >= 500 => TryError::Cooldown(crate::tr_format!(
            "ошибка шлюза ({})",
            "gateway error ({})",
            c
        )),
        404 | 410 => TryError::Skip(crate::tr_format!("нет данных ({})", "no data ({})", code)),
        c => TryError::Skip(crate::tr_format!("код {}", "code {}", c)),
    }
}

/// GET JSON с таймаутами; 200 с html вместо json — это Cloudflare, шлюз болен.
fn fetch_json(url: &str) -> Result<Value, TryError> {
    let r = http::get(url)
        .ua(UA)
        .header("Accept", "application/json, text/json, */*")
        .timeout(READ_SECS)
        .connect_timeout(CONNECT_SECS)
        .send()
        .map_err(|e| {
            if is_network_error(&e) {
                TryError::Cooldown(e)
            } else {
                TryError::Skip(e)
            }
        })?;
    match r.status {
        200..=299 => {
            let text = r.text();
            if text.trim_start().starts_with('<') {
                return Err(TryError::Cooldown(crate::tr_format!(
                    "html вместо json — Cloudflare у {}",
                    "html instead of json — Cloudflare at {}",
                    http::host(url)
                )));
            }
            serde_json::from_str(text.trim_start_matches('\u{feff}'))
                .map_err(|e| TryError::Skip(crate::tr_format!("не json: {}", "not json: {}", e)))
        }
        404 | 410 => Err(classify_status(r.status)),
        s => Err(classify_status(s)),
    }
}

/// Первый удачный JSON из вариантов адреса; 404 у варианта — пробуем следующий.
fn fetch_json_any(urls: &[String]) -> Result<Value, TryError> {
    let mut last = TryError::Skip(tr("нет адресов запроса", "no request addresses").into());
    for u in urls {
        match fetch_json(u) {
            Ok(v) => return Ok(v),
            Err(TryError::Cooldown(m)) => return Err(TryError::Cooldown(m)),
            Err(TryError::CooldownNoTrack(m)) => return Err(TryError::CooldownNoTrack(m)),
            Err(TryError::Skip(m)) => last = TryError::Skip(m),
        }
    }
    Err(last)
}

/// GET текста (для фидов со списками инстантов); html не считаем ошибкой фида — парсер
/// сам вернёт пустой список.
fn fetch_text(url: &str) -> Result<String, String> {
    let r = http::get(url)
        .ua(UA)
        .header("Accept", "application/json, text/plain, */*")
        .timeout(READ_SECS)
        .connect_timeout(CONNECT_SECS)
        .send()
        .map_err(|e| e)?;
    if !(200..300).contains(&r.status) {
        return Err(crate::tr_format!(
            "фид вернул код {}",
            "feed returned code {}",
            r.status
        ));
    }
    Ok(r.text())
}

// ---------- адреса API ----------

/// `{base}/{path}`.
fn api(base: &str, path: &str) -> String {
    format!("{}/{}", base.trim_end_matches('/'), path)
}

/// Кодировать параметр запроса.
fn urlencode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Поиск по названию: сначала новое поколение диалекта (Monochrome: `search/?s=` — треки,
/// `search/?q=` — общий поиск), затем прежний hifi-api (`search?q=`). У Qobuz два варианта
/// пути (catalog/search, затем track/search).
fn search_urls(kind: ApiKind, base: &str, query: &str) -> Vec<String> {
    let q = urlencode(query);
    match kind {
        ApiKind::Tidal => vec![
            api(base, &format!("search/?s={q}&limit=16")),
            api(base, &format!("search/?q={q}")),
            api(base, &format!("search?q={q}&limit=16")),
        ],
        ApiKind::Qobuz => vec![
            api(base, &format!("catalog/search?q={q}&limit=16")),
            api(base, &format!("track/search?q={q}&limit=16")),
        ],
    }
}

/// Разрешение по ISRC: Monochrome ищет параметром `search/?i=`, у старых шлюзов путь
/// `track/isrc/{isrc}`; Qobuz текстом (ISRC-пути у него нет).
fn isrc_urls(kind: ApiKind, base: &str, isrc: &str) -> Vec<String> {
    match kind {
        ApiKind::Tidal => vec![
            api(base, &format!("search/?i={isrc}")),
            api(base, &format!("track/isrc/{isrc}")),
        ],
        ApiKind::Qobuz => Vec::new(),
    }
}

/// Запрос потока в ступени качества: Monochrome (`trackManifests/?…`, затем `track/?…`),
/// затем прежние hifi-api-пути.
fn playback_urls(kind: ApiKind, base: &str, id: &str, quality: u32) -> Vec<String> {
    let id = safe_id(id);
    match kind {
        ApiKind::Tidal => {
            let q = kind.quality_param(quality);
            vec![
                api(
                    base,
                    &format!("trackManifests/?id={id}&quality={q}&adaptive=false"),
                ),
                api(base, &format!("track/?id={id}&quality={q}")),
                api(
                    base,
                    &format!(
                        "track/{id}/playbackinfopostpaywall?audioquality={q}&playbackmode=STREAM&assetpresentation=FULL"
                    ),
                ),
                api(base, &format!("playbackinfo/{id}?audioquality={q}")),
            ]
        }
        ApiKind::Qobuz => vec![
            api(
                base,
                &format!("track/getFileUrl?track_id={id}&format_id={quality}"),
            ),
            api(base, &format!("track/{id}/getFileUrl?format_id={quality}")),
        ],
    }
}

/// Идентификатор в адресе — только буквы, цифры и дефисы.
fn safe_id(id: &str) -> String {
    id.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // ---------- (a) манифест Tidal и извлечение ссылок ----------

    #[test]
    fn tidal_manifest_decodes_to_stream_urls() {
        let manifest = r#"{"codecs":"flac","sampleRate":192000,"bitDepth":24,"urls":["https://cdn.example/a.flac","https://cdn.example/b.flac"]}"#;
        let std = base64::engine::general_purpose::STANDARD.encode(manifest);
        let urls = decode_manifest(MANIFEST_MIME, &std).unwrap();
        assert_eq!(
            urls,
            ["https://cdn.example/a.flac", "https://cdn.example/b.flac"]
        );
        // url-safe запись без паддинга тоже читается
        let urlsafe = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(manifest);
        assert_eq!(decode_manifest(MANIFEST_MIME, &urlsafe).unwrap(), urls);
        // чужой mime — не манифест Tidal
        assert!(decode_manifest("application/json", &std).is_err());
        // мусор вместо base64
        assert!(decode_manifest(MANIFEST_MIME, "не-base64!!!").is_err());
        // манифест без urls
        let empty = base64::engine::general_purpose::STANDARD.encode(r#"{"codecs":"flac"}"#);
        assert!(decode_manifest(MANIFEST_MIME, &empty).is_err());
    }

    #[test]
    fn stream_url_extraction_direct_and_manifest() {
        let b64 =
            base64::engine::general_purpose::STANDARD.encode(r#"{"urls":["https://cdn/x.flac"]}"#);
        // playbackinfo с base64-манифестом
        let v: Value = serde_json::from_str(&format!(
            r#"{{"manifestMimeType":"{MANIFEST_MIME}","manifest":"{b64}","codecs":"flac"}}"#
        ))
        .unwrap();
        assert_eq!(extract_stream_urls(&v).unwrap(), ["https://cdn/x.flac"]);
        // прямая ссылка
        let v: Value =
            serde_json::from_str(r#"{"url":"https://cdn/y.flac","mimeType":"audio/flac"}"#)
                .unwrap();
        assert_eq!(extract_stream_urls(&v).unwrap(), ["https://cdn/y.flac"]);
        // манифест уже распакован объектом
        let v: Value =
            serde_json::from_str(r#"{"manifest":{"urls":["https://cdn/z.flac"]}}"#).unwrap();
        assert_eq!(extract_stream_urls(&v).unwrap(), ["https://cdn/z.flac"]);
        // ответ без ссылок
        let v: Value = serde_json::from_str(r#"{"error":"nothing"}"#).unwrap();
        assert!(extract_stream_urls(&v).is_err());
    }

    #[test]
    fn stream_url_extraction_monochrome_shapes() {
        let b64 =
            base64::engine::general_purpose::STANDARD.encode(r#"{"urls":["https://cdn/m.flac"]}"#);
        // ответ завёрнут в объект data, манифест без заявленного mime
        let v: Value =
            serde_json::from_str(&format!(r#"{{"data":{{"manifest":"{b64}"}}}}"#)).unwrap();
        assert_eq!(extract_stream_urls(&v).unwrap(), ["https://cdn/m.flac"]);
        // data — массив записей: ссылка в одной из них
        let v: Value = serde_json::from_str(&format!(
            r#"{{"data":[{{"id":1,"duration":200}},{{"manifest":"{b64}"}}]}}"#
        ))
        .unwrap();
        assert_eq!(extract_stream_urls(&v).unwrap(), ["https://cdn/m.flac"]);
        // сам ответ — массив записей (trackManifests)
        let v: Value = serde_json::from_str(&format!(
            r#"[{{"id":7,"duration":180}},{{"manifestMimeType":"{MANIFEST_MIME}","manifest":"{b64}"}}]"#
        ))
        .unwrap();
        assert_eq!(extract_stream_urls(&v).unwrap(), ["https://cdn/m.flac"]);
        // data без ссылок
        let v: Value = serde_json::from_str(r#"{"data":{"status":"nope"}}"#).unwrap();
        assert!(extract_stream_urls(&v).is_err());
    }

    // ---------- диалект Monochrome и фиды инстансов ----------

    #[test]
    fn monochrome_dialect_urls_first() {
        // поиск: новое поколение раньше прежнего hifi-api
        let urls = search_urls(ApiKind::Tidal, "https://gw.example", "Daft Punk");
        assert_eq!(
            urls[0], "https://gw.example/search/?s=Daft%20Punk&limit=16",
            "поиск Monochrome первым"
        );
        assert!(urls.contains(&"https://gw.example/search/?q=Daft%20Punk".to_string()));
        assert!(urls.contains(&"https://gw.example/search?q=Daft%20Punk&limit=16".to_string()));
        // ISRC: параметр поиска Monochrome раньше пути hifi-api
        let urls = isrc_urls(ApiKind::Tidal, "https://gw.example", "FRZ2174600570");
        assert_eq!(urls[0], "https://gw.example/search/?i=FRZ2174600570");
        assert_eq!(urls[1], "https://gw.example/track/isrc/FRZ2174600570");
        // поток: trackManifests и track/? раньше playbackinfopostpaywall
        let urls = playback_urls(ApiKind::Tidal, "https://gw.example", "12345", 27);
        assert!(urls[0].starts_with("https://gw.example/trackManifests/?id=12345"));
        assert!(urls[1].starts_with("https://gw.example/track/?id=12345"));
        assert!(urls[2].contains("track/12345/playbackinfopostpaywall"));
        assert!(urls[3].contains("playbackinfo/12345"));
    }

    #[test]
    fn parse_instance_feed_shapes() {
        // официальный JSON Monochrome: api + streaming
        let monochrome = r#"{
            "api": ["https://eu-central.example", "https://us-west.example"],
            "streaming": ["https://stream.example"]
        }"#;
        let v = parse_instance_feed(monochrome);
        assert_eq!(v.len(), 3);
        assert!(v.contains(&"https://stream.example".to_string()));
        // gist FLACidal: tidal/qobuz/amazon — amazon пропускаем, qobuz без метки получает префикс
        let flacidal = r#"{
            "tidal": ["https://t1.example", "https://t2.example"],
            "qobuz": ["https://qobuz.example/api", "https://plain.example"],
            "amazon": ["https://lucida.to"]
        }"#;
        let v = parse_instance_feed(flacidal);
        assert!(v.contains(&"https://t1.example".to_string()));
        assert!(v.contains(&"qobuz:https://plain.example".to_string()));
        assert!(v.contains(&"https://qobuz.example/api".to_string()));
        assert!(!v.iter().any(|u| u.contains("lucida")), "amazon не берём");
        // верхний массив строк
        assert_eq!(
            parse_instance_feed(r#"["https://a.example","https://b.example"]"#).len(),
            2
        );
        // мусор и html — пусто, не паника
        assert!(parse_instance_feed("not json").is_empty());
        assert!(parse_instance_feed("<html>instance list</html>").is_empty());
    }

    #[test]
    fn feed_refresh_enabled_only_for_default_pool_and_dedupes() {
        // встроенный пул — фиды включены, свой список — нет
        let default = GatewayPool::default_feeds();
        assert!(default.feeds_enabled);
        let own = GatewayPool::new(vec!["https://my.example".into()]);
        assert!(!own.feeds_enabled);
        // новые инстанты добавляются, повторы и предел соблюдаются, вид API — по адресу
        default.add_missing(vec![
            "https://fresh.example".into(),             // новый
            default_first_base().to_string(),           // повтор (нормализованное имя)
            "qobuz:https://plain-qobuz.example".into(), // помеченный qobuz
        ]);
        {
            let gateways = default.gateways.lock().unwrap();
            assert!(gateways.iter().any(|g| g.base == "https://fresh.example"));
            assert!(gateways
                .iter()
                .any(|g| g.base == "https://plain-qobuz.example" && g.kind == ApiKind::Qobuz));
            assert!(
                gateways
                    .iter()
                    .filter(|g| g.base == default_first_base())
                    .count()
                    == 1,
                "повтор не дублируется"
            );
        }
    }

    /// Нормализованный адрес первого встроенного шлюза (для проверки дедупликации).
    fn default_first_base() -> String {
        normalize_base(BUILTIN_GATEWAYS[0])
    }

    // ---------- (b) проверка контейнера против html/ошибок ----------

    #[test]
    fn container_check_rejects_error_pages() {
        assert!(container_is_lossless(b"fLaC\x00\x00\x00\x22"));
        assert!(container_is_lossless(
            b"\x00\x00\x00\x20ftypM4A \x00\x00\x00\x00"
        ));
        assert!(!container_is_lossless(
            b"<!DOCTYPE html><html>Just a moment...</html>"
        ));
        assert!(!container_is_lossless(b"<html>"));
        assert!(!container_is_lossless(b"{\"userFacingMessage\":\"error\"}"));
        assert!(!container_is_lossless(b"GIF89a"));
        assert!(!container_is_lossless(b"fLa")); // короче magic
        assert!(!container_is_lossless(b""));
    }

    // ---------- (c) допуск по длительности и строгий фильтр ----------

    #[test]
    fn duration_tolerance() {
        assert!(duration_ok(Some(215.0), Some(219.0))); // ровно 4 с — на грани, берём
        assert!(duration_ok(Some(215.0), Some(211.0)));
        assert!(!duration_ok(Some(215.0), Some(220.0))); // 5 с — живая версия/ремикс
        assert!(!duration_ok(Some(215.0), Some(209.9)));
        assert!(duration_ok(Some(215.0), None)); // у кандидата нет длительности — не судим
        assert!(duration_ok(None, Some(215.0))); // у трека нет — тоже
        assert!(duration_ok(None, None));
    }

    #[test]
    fn match_filter_skips_live_and_remix() {
        let q = TrackQuery {
            artist: "Daft Punk",
            title: "One More Time",
            duration: Some(230.0),
            isrc: None,
        };
        assert!(candidate_matches(
            &q,
            "One More Time",
            "Daft Punk",
            Some(230.0)
        ));
        assert!(candidate_matches(
            &q,
            "One More Time (Radio Edit)",
            "Daft Punk",
            Some(228.0)
        ));
        // живая версия другой длительности — мимо
        assert!(!candidate_matches(
            &q,
            "One More Time (Live)",
            "Daft Punk",
            Some(301.0)
        ));
        // ремикс — мимо даже с той же длительностью
        assert!(!candidate_matches(
            &q,
            "One More Time (Brodsky Remix)",
            "Daft Punk",
            Some(230.0)
        ));
        // другой исполнитель — мимо
        assert!(!candidate_matches(
            &q,
            "One More Time",
            "Justice",
            Some(230.0)
        ));
        // у кандидата нет длительности, название и исполнитель совпали — берём
        assert!(candidate_matches(&q, "One More Time", "Daft Punk", None));
    }

    #[test]
    fn title_and_artist_overlap_rules() {
        assert!(title_matches("breathe", "Breathe (In The Air)"));
        assert!(title_matches("breathe (2011 remaster)", "Breathe"));
        assert!(title_matches(
            "one more time",
            "One More Time (feat. Romanthony)"
        ));
        assert!(title_matches(
            "another brick in the wall",
            "Another Brick in the Wall, Pt. 2"
        ));
        assert!(!title_matches("hyperballad", "Hyperballad (Brodsky Remix)"));
        assert!(!title_matches("one more time", "Digital Love"));
        assert!(!title_matches("one more time (live)", "One More Time"));
        assert!(artist_matches("The Prodigy", "Prodigy"));
        assert!(artist_matches("AC/DC", "AC/DC & Guns N' Roses"));
        assert!(!artist_matches("Daft Punk", "Justice"));
    }

    #[test]
    fn candidates_filtered_and_hires_first() {
        let v: Value = serde_json::from_str(
            r#"{"tracks":[
                {"id":"1","title":"One More Time","artist":{"name":"Daft Punk"},"duration":230},
                {"id":"2","title":"One More Time","artist":{"name":"Daft Punk"},"duration":230,"maximum_bit_depth":24,"maximum_sampling_rate":192},
                {"id":"3","title":"One More Time (Live)","artist":{"name":"Daft Punk"},"duration":300},
                {"id":"4","title":"Digital Love","artist":{"name":"Daft Punk"},"duration":230}
            ]}"#,
        )
        .unwrap();
        let q = TrackQuery {
            artist: "Daft Punk",
            title: "One More Time",
            duration: Some(230.0),
            isrc: None,
        };
        let c = collect_candidates(&v, &q);
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].id, "2"); // 24 бит/192 кГц первым
        assert_eq!(c[1].id, "1");
    }

    // ---------- aac/mp3 не проходят ----------

    #[test]
    fn aac_streams_are_refused() {
        assert_eq!(codec_is_lossless(&json!({"codecs":"flac"})), Some(true));
        assert_eq!(codec_is_lossless(&json!({"codecs":"alac"})), Some(true));
        assert_eq!(
            codec_is_lossless(&json!({"codecs":"mp4a.40.2"})),
            Some(false)
        );
        assert_eq!(
            codec_is_lossless(&json!({"audioQuality":"HIGH"})),
            Some(false)
        );
        assert_eq!(
            codec_is_lossless(&json!({"audioQuality":"HI_RES_LOSSLESS"})),
            Some(true)
        );
        assert_eq!(
            codec_is_lossless(&json!({"mimeType":"audio/mpeg"})),
            Some(false)
        );
        assert_eq!(codec_is_lossless(&json!({"mimeType":"audio/mp4"})), None);
        assert!(response_is_lossy(
            &json!({"format":{"mime_type":"audio/mpeg"}})
        ));
        assert!(!response_is_lossy(
            &json!({"format":{"mime_type":"audio/flac"}})
        ));
    }

    // ---------- (d) кулдаун и порядок перебора ----------

    #[test]
    fn dead_gateway_host_skips_aliases_but_keeps_other_hosts_and_track_scope() {
        let pool = GatewayPool::new(vec![
            "https://Example.test/api".into(),
            "https://example.test/other".into(),
            "https://alternate.test/api".into(),
        ]);
        let mut dead = std::collections::HashSet::new();
        let mut calls = Vec::new();
        let r: Result<u32, String> = pool.try_each_track(&mut dead, |base, _| {
            calls.push(base.to_string());
            if base.contains("Example.test") || base.contains("example.test") {
                Err(TryError::Cooldown("timeout".into()))
            } else {
                Ok(9)
            }
        });
        assert_eq!(r, Ok(9));
        assert_eq!(calls.len(), 2);
        assert_eq!(dead, ["example.test".to_string()].into());
        // The per-track blacklist is not inherited by a new track, even while
        // ordinary global breaker state remains unchanged by this local skip.
        calls.clear();
        let fresh = GatewayPool::new(vec![
            "https://Example.test/api".into(),
            "https://example.test/other".into(),
            "https://alternate.test/api".into(),
        ]);
        let r: Result<u32, String> =
            fresh.try_each_track(&mut std::collections::HashSet::new(), |base, _| {
            calls.push(base.to_string());
            Err(TryError::Skip("ordinary miss".into()))
        });
        assert!(r.is_err());
        assert_eq!(calls.len(), 3);
    }

    #[test]
    fn dead_gateway_host_preserves_403_429_alias_behavior() {
        let pool = GatewayPool::new(vec![
            "https://same.test/first".into(),
            "https://SAME.test/second".into(),
            "https://other.test/api".into(),
        ]);
        let mut dead = std::collections::HashSet::new();
        let mut calls = Vec::new();
        let r: Result<u32, String> = pool.try_each_track(&mut dead, |base, _| {
            calls.push(base.to_string());
            if base.ends_with("/first") {
                Err(TryError::CooldownNoTrack("429".into()))
            } else {
                Ok(1)
            }
        });
        assert_eq!(r, Ok(1));
        assert_eq!(calls.len(), 2);
        assert!(dead.is_empty());
    }

    #[test]
    fn dead_gateway_host_exclusions_override_global_cooldown() {
        let pool = GatewayPool::with_cooldown(
            ["https://first.test/api", "https://second.test/api"],
            Duration::from_secs(60),
        );
        let mut dead = ["first.test".into(), "second.test".into()]
            .into_iter()
            .collect();
        let mut calls = 0;
        let result = pool.try_each_track_until(
            &mut dead,
            |_, _| {
                calls += 1;
                Ok::<_, TryError>(())
            },
            |_| true,
        );
        assert!(matches!(result, Err(TrackPoolError::Excluded)));
        assert_eq!(calls, 0);
    }

    #[test]
    fn dead_gateway_host_ordinary_miss_continues_to_alternate() {
        let pool = GatewayPool::new(vec![
            "https://first.test/api".into(),
            "https://second.test/api".into(),
        ]);
        let mut dead = std::collections::HashSet::new();
        let mut calls = Vec::new();
        let result = pool.try_each_track_until(
            &mut dead,
            |base, _| {
                calls.push(base.to_string());
                if base.contains("first") {
                    Ok(None)
                } else {
                    Ok(Some(7))
                }
            },
            Option::is_some,
        );
        assert_eq!(result.unwrap(), Some(7));
        assert_eq!(calls.len(), 2);
    }

    #[test]
    fn failover_skips_cooled_endpoints() {
        let pool = GatewayPool::with_cooldown(
            ["https://a", "https://b", "https://c"],
            Duration::from_millis(40),
        );
        let mut log: Vec<String> = Vec::new();
        let r: Result<Option<u32>, String> = pool.try_each(|base, _| {
            log.push(base.to_string());
            match base {
                "https://a" => Err(TryError::Cooldown("403".into())),
                "https://b" => Err(TryError::Skip("404".into())),
                _ => Ok(Some(7)),
            }
        });
        assert_eq!(r, Ok(Some(7)));
        assert_eq!(log, ["https://a", "https://b", "https://c"]);

        // второй прогон: «a» на кулдауне, порядок b, c; Skip не кладёт «b» на паузу
        log.clear();
        let r: Result<Option<u32>, String> = pool.try_each(|base, _| {
            log.push(base.to_string());
            match base {
                "https://b" => Err(TryError::Skip("404".into())),
                _ => Ok(Some(1)),
            }
        });
        assert_eq!(r, Ok(Some(1)));
        assert_eq!(log, ["https://b", "https://c"]);

        // кулдаун истёк — «a» вернулась в строй первой
        std::thread::sleep(Duration::from_millis(60));
        log.clear();
        let r: Result<Option<u32>, String> = pool.try_each(|base, _| {
            log.push(base.to_string());
            match base {
                "https://a" | "https://b" => Err(TryError::Skip("нет данных".into())),
                _ => Ok(Some(2)),
            }
        });
        assert_eq!(r, Ok(Some(2)));
        assert_eq!(log, ["https://a", "https://b", "https://c"]);
    }

    #[test]
    fn all_endpoints_cooled_means_error() {
        let pool = GatewayPool::with_cooldown(["a", "b"], Duration::from_secs(60));
        let mut calls = 0;
        let r: Result<u32, String> = pool.try_each(|_, _| {
            calls += 1;
            Err(TryError::Cooldown("429".into()))
        });
        assert!(r.is_err());
        assert_eq!(calls, 2);
        // оба на кулдауне — попыток нет
        calls = 0;
        let r: Result<u32, String> = pool.try_each(|_, _| {
            calls += 1;
            Ok(1)
        });
        assert!(r.is_err());
        assert_eq!(calls, 0);
    }

    #[test]
    fn gateway_list_parsing_and_kinds() {
        assert_eq!(
            parse_gateways("https://a.x, https://b.y\n\"https://c.z\"; ,"),
            ["https://a.x", "https://b.y", "https://c.z"]
        );
        assert!(parse_gateways("  ,  ").is_empty());
        // Мёртвые хосты (DNS os error 11001) из встроенного списка убраны.
        assert!(
            !BUILTIN_GATEWAYS
                .iter()
                .any(|g| g.contains("qobuz.squid.wtf") || g.contains("tidal.monochrome.to")),
            "{BUILTIN_GATEWAYS:?}"
        );
        // Санитизация: мёртвые домены не проходят ни в пул, ни из фидов.
        let pool = GatewayPool::new(vec![
            "https://qobuz.squid.wtf/api".into(),
            "https://tidal.monochrome.to".into(),
            "qobuz:https://qobuz.squid.wtf".into(),
            "https://alive.example".into(),
        ]);
        assert_eq!(pool.bases(), ["https://alive.example"]);
        let feed = parse_instance_feed(
            r#"{"api":["https://qobuz.squid.wtf","https://ok.example"],"tidal":["https://tidal.monochrome.to"]}"#,
        );
        assert_eq!(feed, ["https://ok.example"]);
        let arr = parse_instance_feed(r#"["https://tidal.monochrome.to/x","https://a.example"]"#);
        assert_eq!(arr, ["https://a.example"]);
        pool.add_missing(vec!["https://tidal.monochrome.to".into()]);
        assert_eq!(pool.bases(), ["https://alive.example"]);
        assert_eq!(infer_kind("https://qobuz.example.org"), ApiKind::Qobuz);
        assert_eq!(infer_kind("qobuz:example.org"), ApiKind::Qobuz);
        assert_eq!(infer_kind("https://hifi-api.vercel.app"), ApiKind::Tidal);
        assert_eq!(normalize_base("qobuz:example.org/"), "https://example.org");
        assert_eq!(ApiKind::Tidal.quality_param(27), "HI_RES_LOSSLESS");
        assert_eq!(ApiKind::Tidal.quality_param(6), "LOSSLESS");
        assert_eq!(ApiKind::Qobuz.quality_param(27), "27");
        assert_eq!(ApiKind::Tidal.qualities(), &[27, 6]);
    }
}
