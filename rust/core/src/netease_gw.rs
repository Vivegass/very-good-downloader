//! NetEase Cloud Music без аккаунта. Подключён к каскаду музыки как источник
//! `netease` (см. `downloader/music_dl.rs`).
//!
//! Как это работает:
//! 1. Настроенный пул шлюзов Meting/NCMA выполняет поиск и загрузку.
//!    `VGD_NETEASE_GATEWAYS` (через запятую) поддерживает совместимые с Meting API
//!    (metowolf/Meting v1/v2) и NeteaseCloudMusicApi (NCMA). Поиск song_id тогда идёт
//!    через открытый JSON-поиск NetEase (`music.163.com/api/search/get`), а поток и
//!    .lrc отдаёт `NeteaseGatewayPool`. Больной шлюз (403/429/5xx, сетевой сбой или
//!    таймаут) уходит на кулдаун с ростом при повторах, запрос мгновенно идёт к следующему.
//! 2. Поддержаны реальные диалекты обоих поколений, без выдуманных полей:
//!    * NCMA: `search?keywords=…` / `cloudsearch?keywords=…` (ответ `{result:{songs:[…]}}`),
//!      `song/url/v1?id=…&level=…` (ответ `{data:[{url,type,level,encodeType,…}]}`),
//!      `lyric?id=…` (ответ `{lrc:{lyric}}`);
//!    * Meting v2: `?types=search&source=netease&…` (массив `{id,name,artist,…}`),
//!      `?types=url&source=netease&id=…&br=999000` (объект `{url,br,size,md5,codec?}`);
//!      старые инстанты принимают и единственное число `type=`.
//!    Неизвестный диалект — «здесь нет», без кулдауна.
//! 3. Поиск начинается с «исполнитель + название»; у трека часто есть несколько написаний
//!    исполнителя («ヨルシカ / Yorushika», «LUKE (卢克)») — из строки исполнителя собираются
//!    псевдонимы, и ими поиск повторяется. Кандидаты жёстко фильтруются по совпадению
//!    имени/названия и длительности (±4 с), чтобы не взять ремикс, кавер или sped-up.
//!    Поиск делает открытый JSON NetEase; без cookie тоже работает, cookie лишь расширяет доступ.
//! 4. Поток запрашивается по убыванию качества: `jymaster` → `sky` → `hires` → `lossless`.
//!    Говорящий «mp3/aac» ответ отбрасывается сразу (подмена lossless MP3 не принимается),
//!    после скачивания до `Ok` проверяется магия `fLaC` — html-страница шлюза, mp4 или
//!    MP3, подменённый на FLAC-ссылку, не пройдут.
//! 5. При настроенном пуле `MUSIC_U` — официальный резерв на промах, сбой или cooldown.
//!    Без пула cookie используется только официальным аудиомаршрутом.

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::http;
use crate::i18n::tr;
use crate::net::is_network_error;

/// Переменная окружения со списком шлюзов (override старого пула Meting/NCMA):
/// через запятую или с новой строки.
pub const ENV_GATEWAYS: &str = "VGD_NETEASE_GATEWAYS";
/// Ступени качества по убыванию: супермастер-лента, «пространственный» звук,
/// Hi-Res и обычный FLAC.
pub const LEVELS: [&str; 4] = ["jymaster", "sky", "hires", "lossless"];
/// Допуск по длительности, секунды (спед-апы и ремиксы всегда дальше).
pub const DUR_TOLERANCE: f64 = 4.0;

/// Таймауты: соединение 5 с, чтение ответа 25 с.
const CONNECT_SECS: u64 = 5;
const READ_SECS: u64 = 25;
/// Публичные NetEase-шлюзы бывают мёртвыми/тормозными: 8 секунд на запрос,
/// чтобы каскад не подвисал на китайских инстансах.
const GATEWAY_SECS: u64 = 8;
/// Сколько секунд больной шлюз не трогаем (с каждой новой неудачей вдвое дольше, до 16-кратного).
const COOLDOWN: Duration = Duration::from_secs(60);
/// Максимальное число экземпляров в пуле.
const MAX_GATEWAYS: usize = 64;
/// magic-заголовок FLAC — единственный контейнер, который источник принимает.
const FLAC_MAGIC: &[u8; 4] = b"fLaC";
/// Заголовок запросов к шлюзам.
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36";
/// Прямые запросы с MUSIC_U — резерв после пула шлюзов.
const OFFICIAL: &str = "https://music.163.com";
/// Метка кода FLAC в ответах Meting-пула (bitrate 999000) и NCMA (`encodeType`/`type`).
pub const FLAC_BR: f64 = 999_000.0;

// ---------- шлюзы ----------

/// Один экземпляр шлюза и его состояние (кулдаун в памяти, наружу не выходит).
#[derive(Clone, Debug)]
pub struct Gateway {
    pub base: String,
    /// не пробовать до этого момента (после 403/429/5xx, Cloudflare или таймаута)
    cool_until: Option<Instant>,
    /// подряд идущие неудачи — кулдаун растёт вдвое с каждой
    fails: u32,
}

/// Итог одной попытки через шлюз.
#[derive(Clone, Debug, PartialEq)]
pub enum TryError {
    /// Шлюз временно болен (403/429/5xx, Cloudflare, таймаут) — кулдаун и следующая точка.
    Cooldown(String),
    /// Здесь трека нет (404, пустой поиск, несовместимый ответ) — следующая точка без кулдауна.
    Skip(String),
}

/// Пул шлюзов: перебор по порядку, кулдаун больным экземплярам, мгновенный переезд к следующему.
pub struct NeteaseGatewayPool {
    gateways: Mutex<Vec<Gateway>>,
    cooldown: Duration,
}

impl NeteaseGatewayPool {
    /// Пул из переменной окружения; без неё пул пустой.
    pub fn from_env() -> Self {
        let bases = std::env::var(ENV_GATEWAYS)
            .ok()
            .map(|s| parse_gateways(&s))
            .unwrap_or_default();
        Self::new(bases)
    }

    /// Пул из адресов.
    pub fn new(bases: Vec<String>) -> Self {
        let gateways = bases
            .into_iter()
            .filter_map(|b| {
                valid_gateway_base(&b).then(|| Gateway {
                    base: normalize_base(&b),
                    cool_until: None,
                    fails: 0,
                })
            })
            .take(MAX_GATEWAYS)
            .collect();
        Self {
            gateways: Mutex::new(gateways),
            cooldown: COOLDOWN,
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

    /// Адреса шлюзов по порядку (для журнала и тестов).
    pub fn bases(&self) -> Vec<String> {
        self.lock().iter().map(|g| g.base.clone()).collect()
    }

    /// Конфигурация пула не зависит от временного cooldown его шлюзов.
    pub fn is_configured(&self) -> bool {
        !self.lock().is_empty()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<Gateway>> {
        self.gateways.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Пометить экземпляр больным: кулдаун с ростом при повторах (1, 2, 4, 8, 16-кратный).
    pub fn cool(&self, idx: usize, now: Instant) {
        let mut gws = self.lock();
        let Some(g) = gws.get_mut(idx) else {
            return;
        };
        g.fails = g.fails.saturating_add(1);
        let mult = 1u32 << (g.fails.saturating_sub(1)).min(4);
        g.cool_until = Some(now + self.cooldown * mult);
    }

    /// Экземпляр ответил — счетчик неудач обнуляется.
    pub fn heal(&self, idx: usize) {
        let mut gws = self.lock();
        if let Some(g) = gws.get_mut(idx) {
            g.fails = 0;
            g.cool_until = None;
        }
    }

    /// Через сколько больной экземпляр снова в строю (для тестов кулдауна).
    pub fn cool_for(&self, idx: usize) -> Option<Duration> {
        let gws = self.lock();
        gws.get(idx)?
            .cool_until?
            .checked_duration_since(Instant::now())
    }

    /// Операция по очереди на каждом доступном шлюзе. Первый `Ok` — итог;
    /// `Cooldown` кладёт шлюз на паузу и сразу переходит к следующему, `Skip` — просто дальше.
    pub fn try_each<T>(
        &self,
        mut op: impl FnMut(&str) -> Result<T, TryError>,
    ) -> Result<T, String> {
        let now = Instant::now();
        let empty = {
            let gws = self.lock();
            gws.is_empty()
        };
        if empty {
            return Err(tr("шлюзы netease не заданы", "NetEase gateways not configured").into());
        }
        let snap: Vec<(usize, String)> = {
            let gws = self.lock();
            gws.iter()
                .enumerate()
                .filter(|(_, g)| g.cool_until.is_none_or(|t| now >= t))
                .map(|(i, g)| (i, g.base.clone()))
                .collect()
        };
        if snap.is_empty() {
            return Err(tr(
                "все шлюзы netease на кулдауне — позже попробую снова",
                "all NetEase gateways are on cooldown — will retry later",
            )
            .into());
        }
        let mut last = tr("ни один шлюз не ответил", "none of the gateways responded").to_string();
        for (idx, base) in snap {
            match op(&base) {
                Ok(v) => {
                    self.heal(idx);
                    return Ok(v);
                }
                Err(TryError::Cooldown(m)) => {
                    self.cool(idx, now);
                    last = format!("{base}: {m}");
                }
                Err(TryError::Skip(m)) => last = format!("{base}: {m}"),
            }
        }
        Err(last)
    }

    fn try_each_optional<T>(
        &self,
        should_continue: &dyn Fn() -> bool,
        mut op: impl FnMut(&str) -> Result<Option<T>, TryError>,
    ) -> Result<Option<T>, String> {
        let now = Instant::now();
        let gateways = self.lock();
        if gateways.is_empty() {
            return Err(tr("шлюзы netease не заданы", "NetEase gateways not configured").into());
        }
        let snap: Vec<_> = gateways
            .iter()
            .enumerate()
            .filter(|(_, g)| g.cool_until.is_none_or(|until| now >= until))
            .map(|(i, g)| (i, g.base.clone()))
            .collect();
        drop(gateways);
        if snap.is_empty() {
            return Err(tr(
                "все шлюзы netease на кулдауне — позже попробую снова",
                "all NetEase gateways are on cooldown — will retry later",
            )
            .into());
        }
        let mut last_network_error = None;
        for (idx, base) in snap {
            if !should_continue() {
                return Ok(None);
            }
            let result = op(&base);
            if !should_continue() {
                return Ok(None);
            }
            match result {
                Ok(Some(value)) => {
                    self.heal(idx);
                    return Ok(Some(value));
                }
                Ok(None) => self.heal(idx),
                Err(TryError::Cooldown(error)) => {
                    self.cool(idx, now);
                    last_network_error = Some(format!("{base}: {error}"));
                }
                Err(TryError::Skip(_)) => {}
            }
        }
        match last_network_error {
            Some(error) => Err(error),
            None => Ok(None),
        }
    }

    fn has_available_gateway(&self) -> bool {
        let now = Instant::now();
        self.lock()
            .iter()
            .any(|gateway| gateway.cool_until.is_none_or(|until| now >= until))
    }

    fn global_cell() -> &'static OnceLock<NeteaseGatewayPool> {
        static POOL: OnceLock<NeteaseGatewayPool> = OnceLock::new();
        &POOL
    }

    /// Общий пул процесса: список шлюзов читается из окружения один раз.
    pub fn global() -> &'static NeteaseGatewayPool {
        Self::global_cell().get_or_init(NeteaseGatewayPool::from_env)
    }
}

/// Список адресов из строки окружения: запятые, точки с запятой и переводы строк.
pub fn parse_gateways(s: &str) -> Vec<String> {
    s.split([',', ';', '\n'])
        .map(|p| p.trim().trim_matches('"').trim())
        .filter(|p| valid_gateway_base(p))
        .map(String::from)
        .collect()
}

fn valid_gateway_base(base: &str) -> bool {
    let base = base.trim();
    if base.is_empty() || base.contains(['"', '\'']) {
        return false;
    }
    let candidate = if base.contains("://") {
        base.to_string()
    } else {
        format!("https://{base}")
    };
    let Ok(uri) = ureq::http::Uri::try_from(candidate.as_str()) else {
        return false;
    };
    if !matches!(uri.scheme_str(), Some("http" | "https")) {
        return false;
    }
    let Some(authority) = uri.authority() else {
        return false;
    };
    let host = authority.host();
    if host.is_empty() {
        return false;
    }
    if host.starts_with('[')
        && !host
            .strip_prefix('[')
            .and_then(|host| host.strip_suffix(']'))
            .is_some_and(|host| host.parse::<std::net::Ipv6Addr>().is_ok())
    {
        return false;
    }
    // `Uri` rejects malformed ports during parsing; verify any explicit port
    // also fits the TCP u16 range.
    let authority_text = authority.as_str();
    let has_port = if host.starts_with('[') {
        authority_text
            .strip_prefix(host)
            .is_some_and(|tail| tail.starts_with(':'))
    } else {
        authority_text[host.len()..].starts_with(':')
    };
    !has_port || authority.port_u16().is_some()
}

/// Адрес без лишнего: схема добавлена, хвостовой «/» убран.
fn normalize_base(base: &str) -> String {
    let b = base.trim();
    let b = if b.starts_with("http://") || b.starts_with("https://") {
        b.to_string()
    } else {
        format!("https://{b}")
    };
    b.trim_end_matches('/').to_string()
}

// ---------- запрос трека ----------

/// Данные трека для поиска: сводка `music::Track` (та же, что у lossless-шлюза).
pub use crate::lossless_gw::TrackQuery;

/// Кандидат трека (название/исполнитель/длительность ещё не сверены).
#[derive(Clone, Debug)]
pub struct Candidate {
    pub id: String,
    pub title: String,
    pub artist: String,
    /// секунды (у Meting-выдачи длительности часто нет вовсе)
    pub duration: Option<f64>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum AudioRoute {
    Gateway,
    Official,
}

/// Найти и скачать настоящий FLAC трека. Пул Meting/NCMA пробуется первым,
/// официальный маршрут с MUSIC_U — только резерв; при cookie-only используется
/// только официальный маршрут.
/// `Ok(true)` — файл готов и проверен; `Ok(false)` — lossless не нашёлся;
/// `Err` — сеть/шлюзы недоступны (каскад уходит ниже).
pub fn download_lossless(
    q: &TrackQuery,
    dst: &Path,
    music_u: Option<&str>,
) -> Result<bool, String> {
    download_lossless_controlled(q, dst, music_u, || true).map(|route| route.is_some())
}

pub(crate) fn download_lossless_controlled(
    q: &TrackQuery,
    dst: &Path,
    music_u: Option<&str>,
    continue_route: impl Fn() -> bool,
) -> Result<Option<AudioRoute>, String> {
    let cookie = music_u.map(str::trim).filter(|c| !c.is_empty());
    let pool = NeteaseGatewayPool::global();
    if !pool.is_configured() && cookie.is_none() {
        return Ok(None);
    }
    let partial = create_partial_path(dst).map_err(|error| error.to_string())?;
    let result = run_audio_routes_checked(
        pool.is_configured(),
        cookie.is_some(),
        &continue_route,
        || {
            if !continue_route() || !pool.has_available_gateway() {
                return Err(tr(
                    "все шлюзы netease на кулдауне — позже попробую снова",
                    "all NetEase gateways are on cooldown — will retry later",
                )
                .into());
            }
            let candidates = resolve_candidates_controlled(q, None, &continue_route)?;
            if candidates.is_empty() {
                return Ok(None);
            }
            pool.try_each_optional(&continue_route, |base| {
                attempt_controlled(base, &candidates, &partial, &continue_route)
            })
        },
        || {
            let _ = std::fs::remove_file(&partial);
            attempt_music_u(cookie.unwrap_or_default(), q, &partial, &continue_route)
        },
    );
    match result {
        Ok(Some((route, _))) => match publish_staged_file(&partial, dst, &continue_route) {
            Ok(true) => Ok(Some(route)),
            Ok(false) => {
                let _ = std::fs::remove_file(&partial);
                Ok(None)
            }
            Err(error) => {
                let _ = std::fs::remove_file(&partial);
                Err(error)
            }
        },
        Ok(None) => {
            let _ = std::fs::remove_file(&partial);
            Ok(None)
        }
        Err(error) => {
            let _ = std::fs::remove_file(&partial);
            Err(error)
        }
    }
}

fn publish_staged_file(
    staged: &Path,
    dst: &Path,
    continue_route: &dyn Fn() -> bool,
) -> Result<bool, String> {
    if !continue_route() {
        return Ok(false);
    }
    std::fs::rename(staged, dst)
        .map(|()| true)
        .map_err(|error| error.to_string())
}

/// Пул-first с official fallback. Сохраняет ошибку сети, если ни один путь не удался.
#[cfg(test)]
fn run_audio_routes<T>(
    has_pool: bool,
    has_cookie: bool,
    pool: impl FnMut() -> Result<Option<T>, String>,
    official: impl FnMut() -> Result<Option<T>, String>,
) -> Result<Option<(AudioRoute, T)>, String> {
    run_audio_routes_checked(has_pool, has_cookie, &|| true, pool, official)
}

fn run_audio_routes_checked<T>(
    has_pool: bool,
    has_cookie: bool,
    continue_route: &dyn Fn() -> bool,
    mut pool: impl FnMut() -> Result<Option<T>, String>,
    mut official: impl FnMut() -> Result<Option<T>, String>,
) -> Result<Option<(AudioRoute, T)>, String> {
    if !has_pool && !has_cookie {
        return Ok(None);
    }
    if !continue_route() {
        return Ok(None);
    }
    let mut pool_result = if has_pool { Some(pool()) } else { None };
    pool_result = match pool_result {
        Some(Ok(Some(value))) => return Ok(Some((AudioRoute::Gateway, value))),
        other => other,
    };
    if has_cookie {
        if !continue_route() {
            return Ok(None);
        }
        match official() {
            Ok(Some(value)) => return Ok(Some((AudioRoute::Official, value))),
            Ok(None) => {}
            Err(error) => {
                if let Some(Err(pool_error)) = pool_result.take() {
                    return Err(pool_error);
                }
                return Err(error);
            }
        }
    }
    match pool_result.take() {
        Some(Err(error)) => Err(error),
        _ => Ok(None),
    }
}

/// Один шлюз: скачать первый подходящий поток для уже найденных кандидатов.
/// `Ok(None)` — здесь подходящего lossless нет, пробовать следующий шлюз.
fn attempt_controlled(
    base: &str,
    cands: &[Candidate],
    dst: &Path,
    continue_route: &dyn Fn() -> bool,
) -> Result<Option<PathBuf>, TryError> {
    for cand in cands.iter().take(6) {
        for level in LEVELS {
            let urls = playback_urls(base, &cand.id, level);
            for u in urls {
                if !continue_route() {
                    let _ = std::fs::remove_file(dst);
                    return Ok(None);
                }
                let fetched = fetch_playback(&u, dst);
                if !continue_route() {
                    let _ = std::fs::remove_file(dst);
                    return Ok(None);
                }
                match fetched {
                    // Метинг v1 отдал сразу аудио настоящим FLAC.
                    Ok(Fetched::Flac) if continue_route() => {
                        return Ok(Some(dst.to_path_buf()));
                    }
                    Ok(Fetched::Flac) => {
                        let _ = std::fs::remove_file(dst);
                        return Ok(None);
                    }
                    Ok(Fetched::Json) => {
                        if !continue_route() {
                            let _ = std::fs::remove_file(dst);
                            return Ok(None);
                        }
                        let text = std::fs::read_to_string(dst).unwrap_or_default();
                        let Ok(v) =
                            serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}'))
                        else {
                            let _ = std::fs::remove_file(dst);
                            continue;
                        };
                        if response_is_lossy(&v) {
                            let _ = std::fs::remove_file(dst);
                            continue; // заявили mp3/aac — подмену не принимаем
                        }
                        let urls = match extract_stream_urls(&v) {
                            Ok(u) => u,
                            Err(TryError::Cooldown(m)) => {
                                let _ = std::fs::remove_file(dst);
                                return Err(TryError::Cooldown(m));
                            }
                            Err(TryError::Skip(_)) => {
                                let _ = std::fs::remove_file(dst);
                                continue;
                            }
                        };
                        let _ = std::fs::remove_file(dst);
                        for u in urls.iter().take(2) {
                            if !continue_route() {
                                return Ok(None);
                            }
                            match download_stream(u, dst) {
                                Ok(()) if continue_route() => {
                                    return Ok(Some(dst.to_path_buf()));
                                }
                                Ok(()) => {
                                    let _ = std::fs::remove_file(dst);
                                    return Ok(None);
                                }
                                Err(TryError::Cooldown(m)) => return Err(TryError::Cooldown(m)),
                                Err(TryError::Skip(_)) => continue,
                            }
                        }
                    }
                    Err(TryError::Cooldown(m)) => {
                        let _ = std::fs::remove_file(dst);
                        return Err(TryError::Cooldown(m));
                    }
                    Err(TryError::Skip(_)) => {
                        let _ = std::fs::remove_file(dst);
                        continue; // этой ступени/диалекта у шлюза нет
                    }
                }
            }
        }
    }
    let _ = std::fs::remove_file(dst);
    Ok(None)
}

fn create_partial_path(dst: &Path) -> std::io::Result<PathBuf> {
    static NEXT_PART: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let name = dst.file_name().unwrap_or_default().to_string_lossy();
    loop {
        let id = NEXT_PART.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = dst.with_file_name(format!("{name}.netease-part-{}-{id}", std::process::id()));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(_) => return Ok(path),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
}

/// Что скачал шлюз по адресу потока: готовый FLAC или JSON со ссылкой.
enum Fetched {
    Flac,
    Json,
}

/// Скачать ответ шлюза в файл и определить его вид. Метинг v1 (`server=…&type=url`)
/// отдаёт сразу аудио, NCMA/Meting v2 — JSON. MP3/HTML отбрасываются до `Ok`.
fn fetch_playback(url: &str, dst: &Path) -> Result<Fetched, TryError> {
    let code = http::get(url)
        .ua(UA)
        .header("Referer", "https://music.163.com/")
        .timeout(GATEWAY_SECS)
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
        let _ = std::fs::remove_file(dst);
        return Err(classify_status(code));
    }
    let mut head = [0u8; 32];
    let n = std::fs::File::open(dst)
        .and_then(|mut f| std::io::Read::read(&mut f, &mut head))
        .unwrap_or(0);
    let head = &head[..n];
    if head.starts_with(FLAC_MAGIC) {
        return Ok(Fetched::Flac);
    }
    let trimmed = head
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .map(|i| &head[i..])
        .unwrap_or(head);
    if trimmed.starts_with(b"{") || trimmed.starts_with(b"[") {
        return Ok(Fetched::Json);
    }
    let _ = std::fs::remove_file(dst);
    Err(TryError::Skip(
        "шлюз отдал не звук и не json (mp3 или страница)".into(),
    ))
}

/// Резерв с пользовательской cookie: официальный API `music.163.com`.
/// Неготовый ответ (не тот трек, нет FLAC-ссылки) — `Ok(None)` без ошибки.
fn attempt_music_u(
    cookie: &str,
    q: &TrackQuery,
    dst: &Path,
    continue_route: &dyn Fn() -> bool,
) -> Result<Option<PathBuf>, String> {
    let mut cands = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut last_error = None;
    for query in alias_queries(q.artist, q.title).into_iter().take(2) {
        if !continue_route() {
            let _ = std::fs::remove_file(dst);
            return Ok(None);
        }
        match fetch_json_cookie(&official_search_url(&query), cookie) {
            Ok(value) => {
                for candidate in collect_candidates(&value, q) {
                    if seen.insert(candidate.id.clone()) {
                        cands.push(candidate);
                    }
                }
            }
            Err(error) => last_error = Some(error),
        }
        if !cands.is_empty() {
            break;
        }
    }
    for cand in cands.iter().take(6) {
        if !continue_route() {
            let _ = std::fs::remove_file(dst);
            return Ok(None);
        }
        let url = format!(
            "{OFFICIAL}/api/song/enhance/player/url?id={}&br=999000&os=pc",
            safe_id(&cand.id)
        );
        let v = match fetch_json_cookie(&url, cookie) {
            Ok(v) => v,
            Err(error) => {
                last_error = Some(error);
                continue;
            }
        };
        if response_is_lossy(&v) {
            continue;
        }
        let Ok(urls) = extract_stream_urls(&v) else {
            continue;
        };
        for u in urls.iter().take(2) {
            if !continue_route() {
                let _ = std::fs::remove_file(dst);
                return Ok(None);
            }
            match download_stream(u, dst) {
                Ok(()) if continue_route() => return Ok(Some(dst.to_path_buf())),
                Ok(()) => {
                    let _ = std::fs::remove_file(dst);
                    return Ok(None);
                }
                Err(TryError::Cooldown(error)) => last_error = Some(error),
                Err(TryError::Skip(_)) => {}
            }
        }
    }
    if let Some(error) = last_error {
        Err(error)
    } else {
        Ok(None)
    }
}

/// Кандидаты трека: открытый JSON-поиск NetEase (163.com) по «исполнитель + название»,
/// затем псевдонимами (CJK/ромадзи). Шлюзы в поиске не участвуют.
#[allow(dead_code)]
fn resolve_candidates(q: &TrackQuery, cookie: Option<&str>) -> Result<Vec<Candidate>, String> {
    resolve_candidates_controlled(q, cookie, &|| true)
}

fn resolve_candidates_controlled(
    q: &TrackQuery,
    cookie: Option<&str>,
    should_continue: &dyn Fn() -> bool,
) -> Result<Vec<Candidate>, String> {
    let mut out: Vec<Candidate> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut last_err = String::new();
    for query in alias_queries(q.artist, q.title).iter().take(3) {
        if !should_continue() {
            break;
        }
        match official_search(query, cookie) {
            Ok(v) => {
                for c in collect_candidates(&v, q) {
                    if seen.insert(c.id.clone()) {
                        out.push(c);
                    }
                }
            }
            Err(e) => last_err = e,
        }
        if !out.is_empty() {
            break;
        }
    }
    if out.is_empty() && !last_err.is_empty() {
        return Err(format!("поиск NetEase: {last_err}"));
    }
    Ok(out)
}

/// Открытый JSON-поиск NetEase: `music.163.com/api/search/get` (без входа; с cookie
/// MUSIC_U — тот же адрес от имени пользователя). `/web`-вариант отдаёт шифртекст
/// и поэтому не используется.
fn official_search(query: &str, cookie: Option<&str>) -> Result<Value, String> {
    let url = official_search_url(query);
    match cookie {
        Some(c) => fetch_json_cookie(&url, c),
        None => fetch_json_public(&url),
    }
}

/// Адрес открытого поиска (чистая функция для тестов).
fn official_search_url(query: &str) -> String {
    format!(
        "{OFFICIAL}/api/search/get?s={}&type=1&limit=16",
        urlencode(query)
    )
}

/// GET JSON без cookie: браузерный UA и Referer сайта.
fn fetch_json_public(url: &str) -> Result<Value, String> {
    let r = http::get(url)
        .ua(UA)
        .header("Referer", "https://music.163.com/")
        .header("Accept", "application/json, text/plain, */*")
        .timeout(READ_SECS)
        .connect_timeout(CONNECT_SECS)
        .send()?;
    if !(200..300).contains(&r.status) {
        return Err(format!("music.163.com ответил кодом {}", r.status));
    }
    let text = r.text();
    if text.trim_start().starts_with('<') {
        return Err("music.163.com отдал html вместо json".into());
    }
    serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("не json: {e}"))
}

// ---------- разбор ответов ----------

/// Треки из ответа поиска: NCMA/Music.163 оборачивают в `result.songs`,
/// Meting отдаёт массив объектов. Прочие формы — «здесь нет».
fn track_array<'a>(v: &'a Value) -> Vec<&'a Value> {
    if let Some(a) = v.as_array() {
        return a.iter().collect();
    }
    let result = v.get("result").unwrap_or(v);
    for key in ["songs", "tracks", "items", "data"] {
        if let Some(a) = result.get(key).and_then(Value::as_array) {
            return a.iter().collect();
        }
    }
    Vec::new()
}

/// Слова-отметки варианта записи в названии: между разными письменностями тоже не совпадение.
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
    "sped",
    "slowed",
    "nightcore",
    "8d",
    "reverb",
];

/// Строгий фильтр кандидата. Прямое сравнение слов не работает, когда запрос и каталог
/// написаны разными письменностями (ромадзи «Hana ni Bourei» ↔ кана «花に亡霊»):
/// такой кандидат держат длительность (±4 с, если известна обеим сторонам) и запрет
/// вариантов записи (ремикс, спед-ап) — те же правила, что у lossless-шлюза.
fn candidate_ok(q: &TrackQuery, title: &str, artist: &str, dur: Option<f64>) -> bool {
    if crate::lossless_gw::candidate_matches(q, title, artist, dur) {
        return true;
    }
    let mixed = cjk(q.title) != cjk(title) || cjk(q.artist) != cjk(artist);
    if !mixed {
        return false;
    }
    if let (Some(w), Some(c)) = (q.duration, dur) {
        if (c - w).abs() > DUR_TOLERANCE {
            return false;
        }
    }
    !has_variant(q.title, title)
}

/// У строки есть иероглифы/кана/хангыль?
fn cjk(s: &str) -> bool {
    s.chars().any(|c| {
        let c = c as u32;
        (0x3040..=0x30FF).contains(&c)      // хирагана/катакана
            || (0x3400..=0x9FFF).contains(&c) // CJK-иероглифы
            || (0xAC00..=0xD7AF).contains(&c) // хангыль
    })
}

/// У кандидата отмечен вариант записи, которого нет в запросе?
fn has_variant(want: &str, cand: &str) -> bool {
    let words = |s: &str| -> Vec<String> {
        s.to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .map(str::to_string)
            .collect()
    };
    let w = words(want);
    words(cand)
        .iter()
        .any(|t| VARIANT_WORDS.contains(&t.as_str()) && !w.iter().any(|x| x == t))
}

/// Кандидаты, прошедшие строгий фильтр (исполнитель, название, длительность ±4 с).
pub fn collect_candidates(v: &Value, q: &TrackQuery) -> Vec<Candidate> {
    let mut out = Vec::new();
    let push = |t: &Value, out: &mut Vec<Candidate>| {
        // Идентификатор потока — `id` (числом или строкой; устаревший `url_id` —
        // только запасной вариант, когда `id` в ответе нет).
        let id = s_of(t, &["id", "url_id", "trackId", "track_id"]).unwrap_or_default();
        let title = s_of(t, &["name", "title", "trackName"]).unwrap_or_default();
        if id.is_empty() || title.is_empty() {
            return;
        }
        let artist = artist_of(t);
        // NCMA отдаёт миллисекунды (`duration`/`dt`), Meting — ничего.
        let duration = f_of(t, &["duration", "dt", "length"]).map(ms_to_sec);
        if !candidate_ok(q, &title, &artist, duration) {
            return;
        }
        out.push(Candidate {
            id,
            title,
            artist,
            duration,
        });
    };
    for t in track_array(v) {
        push(t, &mut out);
    }
    out
}

/// 150000 мс → 150.0 с; значения меньше 10000 считаются секундами (запас на целые формы).
fn ms_to_sec(v: f64) -> f64 {
    if v > 10_000.0 {
        v / 1000.0
    } else {
        v
    }
}

/// Первая непустая строка из полей (числа тоже читаются: id приходит и числом).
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

/// Исполнитель из любых форм: строка, `{name}`, массив [{name}] / [{title}] / ["имя"],
/// NCMA-ключи `ar`/`artists`.
fn artist_of(v: &Value) -> String {
    for k in ["artist", "ar", "artists", "artistName", "singer"] {
        let Some(n) = v.get(k) else { continue };
        if let Some(s) = n.as_str() {
            if !s.trim().is_empty() {
                return s.to_string();
            }
            continue;
        }
        if let Some(list) = n.as_array() {
            // GD отдаёт массив имён-строк — склеиваем, чтобы совпал любой из артистов.
            let names: Vec<&str> = list
                .iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .collect();
            if !names.is_empty() {
                return names.join(", ");
            }
        }
        if let Some(s) = n.get("name").and_then(Value::as_str) {
            if !s.trim().is_empty() {
                return s.to_string();
            }
            continue;
        }
        if let Some(s) = n.get("title").and_then(Value::as_str) {
            if !s.trim().is_empty() {
                return s.to_string();
            }
            continue;
        }
        if let Some(first) = n.get(0) {
            if let Some(s) = first
                .get("name")
                .and_then(Value::as_str)
                .or_else(|| first.get("title").and_then(Value::as_str))
            {
                if !s.trim().is_empty() {
                    return s.to_string();
                }
            }
        }
    }
    String::new()
}

// ---------- псевдонимы поиска (CJK / ромадзи) ----------

/// Варианты поискового запроса: основная «исполнитель — название» и псевдонимы
/// исполнителя. У CJK-треков в поле исполнителя часто несколько написаний
/// («ヨルシカ / Yorushika», «FR³D»), разделённых слэшем, «、», «·», «×», «＋» —
/// каждое написание это свой поиск, поскольку NetEase индексирует их по отдельности.
pub fn alias_queries(artist: &str, title: &str) -> Vec<String> {
    let title = title.trim();
    let mut out: Vec<String> = Vec::new();
    if title.is_empty() {
        return out;
    }
    let mut push = |q: String| {
        let q = q.trim().to_string();
        if !q.is_empty() && !out.iter().any(|x| x.eq_ignore_ascii_case(&q)) {
            out.push(q);
        }
    };
    let artist = artist.trim();
    let artist1 = artist.split(',').next().unwrap_or("").trim();
    if !artist1.is_empty() {
        push(format!("{artist1} {title}"));
        if !artist.eq_ignore_ascii_case(artist1) && !artist.is_empty() {
            push(format!("{artist} {title}"));
        }
    }
    for sep in ['/', '、', '·', '×', '＋', '+', '&'] {
        if !artist.contains(sep) {
            continue;
        }
        for part in artist.split(sep) {
            let part = part.trim();
            if part.is_empty() || part.eq_ignore_ascii_case(artist1) {
                continue;
            }
            push(format!("{part} {title}"));
        }
    }
    if artist1.is_empty() {
        push(title.to_string());
    }
    out.truncate(4);
    out
}

// ---------- поток: lossless или подмена ----------

/// Заявлен ли в ответе lossless (`flac`) / lossy (`mp3`, `aac`). `None` — сведений нет,
/// решит проверка файла. Поля реальные: NCMA — `type`/`encodeType`/`level`,
/// Meting — `codec`/`br`.
pub fn codec_is_lossless(v: &Value) -> Option<bool> {
    // Явная метка кодека: точнее ступени.
    if let Some(codec) = s_of(
        v,
        &["codec", "type", "encodeType", "encode_type", "mimeType"],
    ) {
        let codec = codec.to_ascii_lowercase();
        if codec.contains("flac") || codec.contains("ape") || codec.contains("wav") {
            return Some(true);
        }
        if codec.contains("mp3") || codec.contains("aac") || codec.contains("m4a") {
            return Some(false);
        }
    }
    // Ступень качества из ответа song/url/v1: standard/higher/exhigh — lossy.
    if let Some(level) = s_of(v, &["level", "audioLevel"]).map(|s| s.to_ascii_lowercase()) {
        match level.as_str() {
            "standard" | "higher" | "exhigh" => return Some(false),
            "lossless" | "hires" | "hires1" | "jyeffect" | "sky" | "jymaster" => return Some(true),
            _ => {}
        }
    }
    // Bitrate: у Meting FLAC помечен 999000, у MP3 — 128000/192000/320000.
    if let Some(br) = f_of(v, &["br", "bitrate", "bit_rate"]) {
        if br >= FLAC_BR {
            return Some(true);
        }
        if br > 0.0 && br < FLAC_BR {
            return Some(false);
        }
    }
    None
}

/// Ответ в целом обещает lossy-поток (учитываем и вложенный первый элемент `data`).
pub fn response_is_lossy(v: &Value) -> bool {
    let first = v
        .get("data")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .unwrap_or(&Value::Null);
    codec_is_lossless(&v) == Some(false)
        || (!first.is_null() && codec_is_lossless(first) == Some(false))
}
/// Ссылки на поток из ответа: NCMA `{data:[{url,…}]}` (url бывает null, когда
/// песни нет в этой ступени), Meting `{url:…}`, обёртки `data` спускаются внутрь.
pub fn extract_stream_urls(v: &Value) -> Result<Vec<String>, TryError> {
    // обёртка {"data": …} (объект или массив) — спускаемся внутрь
    let mut v = v;
    for _ in 0..3 {
        match v.get("data") {
            Some(d) if d.is_object() => v = d,
            Some(d) if d.is_array() => return extract_stream_urls(d),
            _ => break,
        }
    }
    // массив записей (NCMA song/url/v1): первая запись со ссылкой
    if let Some(arr) = v.as_array() {
        for e in arr {
            match extract_stream_urls(e) {
                Ok(u) if !u.is_empty() => return Ok(u),
                Ok(_) => {}
                Err(TryError::Skip(_)) => continue,
                Err(m) => return Err(m),
            }
        }
        return Err(TryError::Skip("в массиве ответа нет ссылок".into()));
    }
    // доступность: NCMA отдаёт `code`/`freeTrialInfo`, Meting — пустой url
    let urls: Vec<String> = urls_from_value(v);
    if urls.is_empty() {
        Err(TryError::Skip("в ответе нет ссылки на поток".into()))
    } else {
        Ok(urls)
    }
}

/// Ссылки из полей `url`/`urls` (NCMA и Meting).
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
    if let Some(u) = s_of(v, &["url", "audioUrl", "flacUrl"]) {
        if u.starts_with("http") {
            out.push(u);
        }
    }
    out
}

// ---------- скачивание ----------

/// Стриминг в целевой файл со строгой проверкой `fLaC` до `Ok`. Частичный файл убирается.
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

/// Первые байты скачанного: настоящий FLAC, а не страница ошибки, mp4 или MP3.
pub fn file_is_flac(head: &[u8]) -> bool {
    head.starts_with(FLAC_MAGIC)
}

/// Проверка готового файла: `fLaC` на месте — иначе это html-страница шлюза или MP3,
/// подменённый на FLAC-ссылку.
fn validate_file(path: &Path) -> Result<(), TryError> {
    let Ok(mut f) = std::fs::File::open(path) else {
        return Err(TryError::Skip("скачанный файл не открылся".into()));
    };
    let mut head = [0u8; 4];
    let mut n = 0usize;
    while n < head.len() {
        match std::io::Read::read(&mut f, &mut head[n..]) {
            Ok(0) => break,
            Ok(k) => n += k,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
    if file_is_flac(&head[..n]) {
        return Ok(());
    }
    if head[..n].starts_with(b"<!") || head[..n].starts_with(b"<h") || head[..n].starts_with(b"<HT")
    {
        Err(TryError::Skip(
            "шлюз отдал html-страницу вместо звука".into(),
        ))
    } else {
        Err(TryError::Skip("это не FLAC (магии fLaC нет)".into()))
    }
}

// ---------- HTTP ----------

/// Код ответа: 403/429/5xx — шлюз болен, остальное — «здесь нет».
fn classify_status(code: u16) -> TryError {
    match code {
        403 | 429 => TryError::Cooldown(format!("шлюз отказал ({code})")),
        c if c >= 500 => TryError::Cooldown(format!("ошибка шлюза ({c})")),
        404 | 410 => TryError::Skip(format!("нет данных ({code})")),
        c => TryError::Skip(format!("код {c}")),
    }
}

/// GET JSON с таймаутами; 200 с html вместо json — это Cloudflare, шлюз болен.
fn fetch_json(url: &str) -> Result<Value, TryError> {
    let r = http::get(url)
        .ua(UA)
        .header("Accept", "application/json, text/json, */*")
        .timeout(GATEWAY_SECS)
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
                // Посадочная страница шлюза или Cloudflare — это не болезнь сети:
                // не кулдауним весь шлюз, просто пробуем следующий диалект/адрес.
                return Err(TryError::Skip(format!(
                    "html вместо json у {}",
                    http::host(url)
                )));
            }
            let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))
                .map_err(|e| TryError::Skip(format!("не json: {e}")))?;
            // NCMA/Music.163 сигнализируют отказ полем code (400/401/…) при HTTP 200.
            match v.get("code").and_then(Value::as_i64) {
                Some(200) | Some(0) | None => Ok(v),
                Some(c) if (500..600).contains(&c) => {
                    Err(TryError::Cooldown(format!("ошибка шлюза (code {c})")))
                }
                Some(c) => Err(TryError::Skip(format!("отказ шлюза (code {c})"))),
            }
        }
        s => Err(classify_status(s)),
    }
}

/// То же с пользовательской cookie (резерв MUSIC_U).
fn fetch_json_cookie(url: &str, cookie: &str) -> Result<Value, String> {
    let response = cookie_json_request_with(url, cookie, is_official_https_url)?.send()?;
    if !(200..300).contains(&response.status) {
        return Err(format!("music.163.com ответил кодом {}", response.status));
    }
    let text = response.text();
    if text.trim_start().starts_with('<') {
        return Err("music.163.com отдал html вместо json".into());
    }
    serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("не json: {e}"))
}

fn cookie_json_request_with(
    url: &str,
    cookie: &str,
    allowed_host: impl FnOnce(&str) -> bool,
) -> Result<http::Request, String> {
    if !allowed_host(url) {
        return Err(tr(
            "недопустимый адрес официального API NetEase",
            "invalid NetEase official API URL",
        )
        .into());
    }
    Ok(http::get(url)
        .ua(UA)
        .header("Cookie", &format!("MUSIC_U={cookie}"))
        .header("Referer", "https://music.163.com/")
        .header("Accept", "application/json, text/json, */*")
        .timeout(READ_SECS)
        .connect_timeout(CONNECT_SECS)
        .no_follow())
}

fn is_official_https_url(url: &str) -> bool {
    ureq::http::Uri::try_from(url).ok().is_some_and(|uri| {
        uri.scheme_str() == Some("https")
            && uri
                .host()
                .is_some_and(|host| host.eq_ignore_ascii_case("music.163.com"))
    })
}

/// Первый удачный JSON из вариантов адреса; 404 у варианта — пробуем следующий.
fn fetch_json_any_controlled(
    urls: &[String],
    should_continue: &dyn Fn() -> bool,
) -> Result<Value, TryError> {
    let mut last = TryError::Skip("нет адресов запроса".into());
    for u in urls {
        if !should_continue() {
            return Err(TryError::Skip("маршрут остановлен".into()));
        }
        match fetch_json(u) {
            Ok(v) => return Ok(v),
            Err(TryError::Cooldown(m)) => return Err(TryError::Cooldown(m)),
            Err(TryError::Skip(m)) => last = TryError::Skip(m),
        }
    }
    Err(last)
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

/// Поток в ступени качества. Метинг v1 (`server=…&type=url`) отдаёт аудио сразу и
/// пробуется первым; затем JSON-диалекты Meting (только 999000 — его метка FLAC) и
/// NCMA `song/url/v1?level=`. И аудио, и JSON проверяются на fLaC до `Ok`.
fn playback_urls(base: &str, id: &str, level: &str) -> Vec<String> {
    let id = safe_id(id);
    // Проверенный живой диалект (Метинг v1) первым: он отвечает быстро аудио.
    // Остальные формы поддерживаются, но не у всех инстансов и могут висеть.
    vec![
        api(base, &format!("?server=netease&type=url&id={id}&br=999000")),
        api(
            base,
            &format!("?types=url&source=netease&id={id}&br=999000"),
        ),
        api(base, &format!("?type=url&source=netease&id={id}&br=999000")),
        api(base, &format!("song/url/v1?id={id}&level={level}")),
        api(base, &format!("song/url?id={id}&br=999000")),
    ]
}

/// Синхронный текст песни: NCMA `lyric?id=` (lrc с метками в мс), Meting `types=lyric`.
fn lyric_urls(base: &str, id: &str) -> Vec<String> {
    let id = safe_id(id);
    vec![
        api(base, &format!("lyric?id={id}")),
        api(base, &format!("?types=lyric&source=netease&id={id}")),
        api(base, &format!("?type=lyric&source=netease&id={id}")),
        api(base, &format!("?server=netease&type=lyric&id={id}")),
    ]
}

/// Идентификатор в адресе — только буквы, цифры и дефисы.
fn safe_id(id: &str) -> String {
    id.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect()
}

// ---------- текст песни (запасной .lrc) ----------

/// Синхронный текст песни NetEase — независимый запасной источник `.lrc`, когда
/// LRCLIB ничего не нашёл. Порядок: поиск ID, настроенные шлюзы, официальный API.
/// `Ok(None)`-случай — «не нашлось»: у вызывающего просто нет .lrc.
pub fn lyrics_lrc(t: &crate::music::Track, music_u: Option<&str>) -> Option<String> {
    lyrics_lrc_controlled(t, music_u, &|| true)
}

pub(crate) fn lyrics_lrc_controlled(
    t: &crate::music::Track,
    music_u: Option<&str>,
    should_continue: &dyn Fn() -> bool,
) -> Option<String> {
    let q = TrackQuery {
        artist: t.artist.split(',').next().unwrap_or("").trim(),
        title: t.title.as_str(),
        duration: t.duration,
        isrc: None,
    };
    let cookie = music_u.map(str::trim).filter(|c| !c.is_empty());
    // LRC всегда начинает с открытого поиска; cookie не требуется для текста.
    let id = resolve_candidates_controlled(&q, None, should_continue)
        .ok()?
        .first()?
        .id
        .clone();
    let pool = NeteaseGatewayPool::global();
    fetch_lyric_with(
        pool.is_configured(),
        should_continue,
        || {
            pool.try_each_optional(should_continue, |base| {
                let urls = lyric_urls(base, &id);
                let v = fetch_json_any_controlled(&urls, should_continue)?;
                let text = lyric_text(&v).unwrap_or_default();
                if text.trim().is_empty() {
                    Err(TryError::Skip("в ответе нет текста".into()))
                } else {
                    Ok(Some(text))
                }
            })
            .ok()
            .flatten()
        },
        || official_lyric(&id, cookie),
    )
}

fn lyric_text(v: &Value) -> Option<String> {
    s_of(v, &["lyric"])
        .or_else(|| {
            v.get("lrc")
                .and_then(|l| l.get("lyric"))
                .and_then(Value::as_str)
                .map(String::from)
        })
        .filter(|text| !text.trim().is_empty())
}

fn official_lyric(id: &str, cookie: Option<&str>) -> Option<String> {
    let url = official_lyric_url(id);
    let v = match cookie {
        Some(cookie) => fetch_json_cookie(&url, cookie).ok()?,
        None => fetch_json_public(&url).ok()?,
    };
    lyric_text(&v)
}

fn official_lyric_url(id: &str) -> String {
    format!("{OFFICIAL}/api/song/lyric?id={}&lv=-1&tv=-1", safe_id(id))
}

fn fetch_lyric_with(
    has_pool: bool,
    should_continue: &dyn Fn() -> bool,
    mut pool: impl FnMut() -> Option<String>,
    official: impl FnMut() -> Option<String>,
) -> Option<String> {
    if has_pool && should_continue() {
        if let Some(text) = pool().filter(|text| !text.trim().is_empty()) {
            return Some(text);
        }
    }
    should_continue()
        .then(official)
        .flatten()
        .filter(|text| !text.trim().is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const Q: TrackQuery<'static> = TrackQuery {
        artist: "Yorushika",
        title: "Hana ni Bourei",
        duration: Some(230.0),
        isrc: None,
    };

    // ---------- кандидаты: реальные формы ответов ----------

    #[test]
    fn ncma_search_result_songs() {
        // cloudsearch: `ar` и `dt` (мс)
        let v = json!({"code":200,"result":{"songs":[
            {"id":976924,"name":"花に亡霊","ar":[{"id":1,"name":"ヨルシカ"}],"dt":230000},
            {"id":2,"name":"花に亡霊 (sped up)","ar":[{"name":"другой"}],"dt":200000}
        ]}});
        let c = collect_candidates(&v, &Q);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].id, "976924");
        assert_eq!(c[0].duration, Some(230.0));
        assert_eq!(c[0].artist, "ヨルシカ");
    }

    #[test]
    fn music163_search_get_web_shape() {
        // старый API music.163.com: `artists` и `duration` (мс)
        let v = json!({"code":200,"result":{"songs":[
            {"id":976924,"name":"花に亡霊","artists":[{"name":"Yorushika"}],"duration":230000}
        ]}});
        let c = collect_candidates(&v, &Q);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].artist, "Yorushika");
    }

    #[test]
    fn meting_search_array_shape() {
        // Meting v2: массив объектов, исполнителя строкой, длительности нет
        let v = json!([
            {"id":"976924","name":"花に亡霊","artist":"ヨルシカ","album":"creep"},
            {"id":"2","name":"花に亡霊 (remix)","artist":"Yorushika"}
        ]);
        let c = collect_candidates(&v, &Q);
        // длительности нет — фильтр не судит, но ремикс отсекается по названию
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].id, "976924");
    }

    #[test]
    fn cjk_and_romaji_aliases() {
        let q = alias_queries("ヨルシカ / Yorushika", "花に亡霊");
        assert!(q.contains(&"ヨルシカ / Yorushika 花に亡霊".to_string()));
        assert!(q.contains(&"ヨルシカ 花に亡霊".to_string()));
        assert!(q.contains(&"Yorushika 花に亡霊".to_string()));
        assert_eq!(q.len(), 3, "первый alias = вся строка исполнителя");
        // «+» и «&» — тоже разделители псевдонимов
        let q = alias_queries("Mili + Cass", "Gaia");
        assert!(q.contains(&"Mili Gaia".to_string()));
        assert!(q.contains(&"Cass Gaia".to_string()));
        // без исполнителя — название само
        assert_eq!(alias_queries("", "花に亡霊"), vec!["花に亡霊".to_string()]);
        // без названия — пусто
        assert!(alias_queries("Yorushika", "").is_empty());
    }

    #[test]
    fn mixed_script_candidates_pass_with_duration_guard() {
        // запрос ромадзи — каталог кана: слова не сравнить, держит длительность
        let q = TrackQuery {
            artist: "Yorushika",
            title: "Hana ni Bourei",
            duration: Some(230.0),
            isrc: None,
        };
        assert!(candidate_ok(&q, "花に亡霊", "ヨルシカ", Some(230.0)));
        // спед-ап — другая длительность: мимо
        assert!(!candidate_ok(
            &q,
            "花に亡霊 (sped up)",
            "ヨルシカ",
            Some(200.0)
        ));
        // у Meting-выдачи длительности нет — берём, но вариант записи отсекаем
        assert!(candidate_ok(&q, "花に亡霊", "ヨルシカ", None));
        assert!(!candidate_ok(&q, "花に亡霊 (remix)", "ヨルシカ", None));
        // у записи нет длительности, запрос её знает: вариант не судим (нет слова-метки)
        assert!(candidate_ok(&q, "花に亡霊", "ヨルシカ", None));
        // одна письменность — обычные правила (ремикс мимо даже с той же длительностью)
        assert!(!candidate_ok(
            &q,
            "Hana ni Bourei (remix)",
            "Yorushika",
            Some(230.0)
        ));
        // CJK-исполнитель, ромадзи-название в каталоге: письменность исполнителя разная
        let q2 = TrackQuery {
            artist: "ヨルシカ",
            title: "Hana ni Bourei",
            duration: None,
            isrc: None,
        };
        assert!(candidate_ok(&q2, "Hana ni Bourei", "Yorushika", None));
    }

    // ---------- ступени качества и подмена MP3 ----------

    #[test]
    fn quality_levels_in_order() {
        assert_eq!(LEVELS, ["jymaster", "sky", "hires", "lossless"]);
    }

    #[test]
    fn ncma_stream_urls_and_levels() {
        let urls = playback_urls("https://gw.example", "976924", "hires");
        // Проверенный живой диалект v1 первым, дальше JSON-формы и NCMA.
        assert!(urls[0].contains("server=netease&type=url&id=976924"));
        assert!(urls
            .iter()
            .any(|u| u.contains("types=url&source=netease&id=976924")));
        assert!(urls
            .iter()
            .any(|u| u.contains("type=url&source=netease&id=976924")));
        assert!(urls
            .iter()
            .any(|u| u == "https://gw.example/song/url/v1?id=976924&level=hires"));
        assert!(urls
            .iter()
            .any(|u| u.contains("song/url?id=976924&br=999000")));
    }

    #[test]
    fn mp3_substitution_is_refused() {
        // NCMA: запросили hires, отдали mp3-файл — подмена lossless не принимается
        let v = json!({"code":200,"data":[{"id":1,"url":"https://cdn/x.mp3","type":"mp3","level":"exhigh","encodeType":"mp3","br":320000}]});
        assert!(response_is_lossy(&v));
        // настоящая lossless-ступень
        let v = json!({"code":200,"data":[{"id":1,"url":"https://cdn/x.flac","type":"flac","level":"hires","encodeType":"flac","br":1700000}]});
        assert!(!response_is_lossy(&v));
        // Meting: codec отсутствует, но br 999000 — метка FLAC
        let v = json!({"url":"https://cdn/x.flac","br":999000,"size":34567890,"md5":"…"});
        assert_eq!(codec_is_lossless(&v), Some(true));
        assert!(!response_is_lossy(&v));
        // Meting mp3: br 320000
        let v = json!({"url":"https://cdn/x.mp3","br":320000,"size":7000000,"md5":"…"});
        assert_eq!(codec_is_lossless(&v), Some(false));
        // сведений нет — решит проверка файла
        let v = json!({"url":"https://cdn/x","size":1000});
        assert_eq!(codec_is_lossless(&v), None);
        assert!(!response_is_lossy(&v));
        // вложенный data-элемент тоже проверяется
        let v = json!({"code":200,"data":[{"type":"aac","url":"https://cdn/x"}]});
        assert!(response_is_lossy(&v));
    }

    #[test]
    fn stream_url_extraction_real_shapes() {
        // NCMA song/url/v1
        let v = json!({"code":200,"data":[{"id":1,"url":"https://cdn/x.flac","type":"flac"}]});
        assert_eq!(extract_stream_urls(&v).unwrap(), ["https://cdn/x.flac"]);
        // url null — песни в этой ступени нет
        let v = json!({"code":200,"data":[{"id":1,"url":null,"type":"flac"}]});
        assert!(extract_stream_urls(&v).is_err());
        // Meting
        let v = json!({"url":"https://cdn/x.flac","br":999000,"size":100});
        assert_eq!(extract_stream_urls(&v).unwrap(), ["https://cdn/x.flac"]);
        // Meting без url
        let v = json!({"br":999000,"size":100});
        assert!(extract_stream_urls(&v).is_err());
        // обёртка data
        let v = json!({"data":{"url":"https://cdn/x.flac"}});
        assert_eq!(extract_stream_urls(&v).unwrap(), ["https://cdn/x.flac"]);
    }

    // ---------- строгая проверка файла ----------

    #[test]
    fn container_check_is_strict_flac() {
        assert!(file_is_flac(b"fLaC\x00\x00\x00\x22"));
        assert!(!file_is_flac(
            b"<!DOCTYPE html><html>Just a moment...</html>"
        ));
        assert!(!file_is_flac(b"<html>"));
        assert!(!file_is_flac(b"{\"userFacingMessage\":\"error\"}"));
        // mp4/ALAC netease не принимает (в отличие от lossless-шлюза)
        assert!(!file_is_flac(b"\x00\x00\x00\x20ftypM4A \x00\x00\x00\x00"));
        assert!(!file_is_flac(b"ID3\x03"));
        assert!(!file_is_flac(b"fLa"));
        assert!(!file_is_flac(b""));
    }

    // ---------- кулдаун и порядок перебора ----------

    #[test]
    fn failover_skips_cooled_endpoints() {
        let pool = NeteaseGatewayPool::with_cooldown(
            ["https://a", "https://b", "https://c"],
            Duration::from_millis(40),
        );
        let mut log: Vec<String> = Vec::new();
        let r: Result<Option<u32>, String> = pool.try_each(|base| {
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
        let r: Result<Option<u32>, String> = pool.try_each(|base| {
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
        let r: Result<Option<u32>, String> = pool.try_each(|base| {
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
    fn cooldown_grows_exponentially() {
        let pool = NeteaseGatewayPool::with_cooldown(["a", "b"], Duration::from_millis(50));
        let now = Instant::now();
        pool.cool(0, now);
        assert!(pool.cool_for(0).is_some());
        pool.cool(0, now);
        let second = pool.cool_for(0).unwrap();
        pool.cool(0, now);
        let third = pool.cool_for(0).unwrap();
        assert!(second > Duration::ZERO);
        assert!(third > second, "каждая новая неудача — вдвое дольше");
        // heal снимает кулдаун и счётчик
        pool.heal(0);
        assert!(pool.cool_for(0).is_none());
    }

    #[test]
    fn all_endpoints_cooled_means_error() {
        let pool = NeteaseGatewayPool::with_cooldown(["a", "b"], Duration::from_secs(60));
        let mut calls = 0;
        let r: Result<u32, String> = pool.try_each(|_| {
            calls += 1;
            Err(TryError::Cooldown("429".into()))
        });
        assert!(r.is_err());
        assert_eq!(calls, 2);
        // оба на кулдауне — попыток нет
        calls = 0;
        let r: Result<u32, String> = pool.try_each(|_| {
            calls += 1;
            Ok(1)
        });
        assert!(r.is_err());
        assert_eq!(calls, 0);
    }

    /// Запросы к публичным шлюзам ограничены 8 секундами (каскад не висит на мёртвых).
    #[test]
    fn gateway_timeout_is_short() {
        assert_eq!(GATEWAY_SECS, 8);
    }

    #[test]
    fn gateway_list_parsing() {
        assert_eq!(
            parse_gateways("https://a.x, https://b.y\n\"https://c.z\"; ,"),
            ["https://a.x", "https://b.y", "https://c.z"]
        );
        assert!(parse_gateways("  ,  ").is_empty());
        assert!(parse_gateways("\"\"; https://; ftp://gateway.example; /path").is_empty());
        assert!(parse_gateways("https://[not-ipv6]/, http://host:99999").is_empty());
        assert_eq!(
            parse_gateways("localhost:1234/api, http://127.0.0.1:8080"),
            ["localhost:1234/api", "http://127.0.0.1:8080"]
        );
        assert_eq!(
            normalize_base("api.example.com/"),
            "https://api.example.com"
        );
        // Пустой и явно непригодный пул не считается конфигурацией.
        assert!(NeteaseGatewayPool::new(Vec::new()).bases().is_empty());
        assert!(!NeteaseGatewayPool::new(vec!["".into(), "ftp://invalid".into()]).is_configured());
        let r: Result<u32, String> = NeteaseGatewayPool::new(Vec::new()).try_each(|_| Ok(1));
        assert_eq!(
            r,
            Err(tr("шлюзы netease не заданы", "NetEase gateways not configured").to_string())
        );
    }

    #[test]
    fn c02_ready_pool_ignores_cooldown_but_rejects_empty_or_invalid() {
        let empty = NeteaseGatewayPool::new(vec!["".into(), "https://".into()]);
        assert!(!empty.is_configured());

        let pool = NeteaseGatewayPool::with_cooldown(
            ["http://localhost:1234/api"],
            Duration::from_secs(60),
        );
        assert!(pool.is_configured());
        pool.cool(0, Instant::now());
        assert!(pool.cool_for(0).is_some());
        assert!(pool.is_configured());
    }

    /// Поиск song_id идёт через открытый JSON NetEase (163.com), а не через шлюзы.
    #[test]
    fn official_search_url_is_open_json_api() {
        let u = official_search_url("Yorushika 花に亡霊");
        assert!(
            u.starts_with("https://music.163.com/api/search/get?"),
            "{u}"
        );
        assert!(u.contains("type=1") && u.contains("limit=16"), "{u}");
        assert!(!u.contains("/web"), "шифрованный /web не используется: {u}");
        assert!(u.contains("%E8%8A%B1"), "CJK кодируется: {u}");
    }

    #[test]
    fn c02_route_audio_matrix_fallback_and_errors() {
        let calls = std::cell::RefCell::new(Vec::new());
        let no_config: Result<Option<(AudioRoute, u8)>, String> = run_audio_routes(
            false,
            false,
            || {
                calls.borrow_mut().push("pool");
                Ok(Some(1))
            },
            || {
                calls.borrow_mut().push("official");
                Ok(Some(2))
            },
        );
        assert_eq!(no_config, Ok(None));
        assert!(calls.borrow().is_empty());

        calls.borrow_mut().clear();
        let cookie_only = run_audio_routes(
            false,
            true,
            || {
                calls.borrow_mut().push("pool");
                Ok::<_, String>(None)
            },
            || {
                calls.borrow_mut().push("official");
                Ok(Some(2u8))
            },
        );
        assert_eq!(cookie_only, Ok(Some((AudioRoute::Official, 2))));
        assert_eq!(*calls.borrow(), ["official"]);

        calls.borrow_mut().clear();
        let pool_wins = run_audio_routes(
            true,
            true,
            || {
                calls.borrow_mut().push("pool");
                Ok::<_, String>(Some(1u8))
            },
            || {
                calls.borrow_mut().push("official");
                Ok(Some(2))
            },
        );
        assert_eq!(pool_wins, Ok(Some((AudioRoute::Gateway, 1))));
        assert_eq!(*calls.borrow(), ["pool"]);

        calls.borrow_mut().clear();
        let fallback = run_audio_routes(
            true,
            true,
            || {
                calls.borrow_mut().push("pool");
                Err::<Option<u8>, _>("pool network".into())
            },
            || {
                calls.borrow_mut().push("official");
                Ok(Some(2))
            },
        );
        assert_eq!(fallback, Ok(Some((AudioRoute::Official, 2))));
        assert_eq!(*calls.borrow(), ["pool", "official"]);

        let failed: Result<Option<(AudioRoute, u8)>, String> =
            run_audio_routes(true, true, || Err("pool network".into()), || Ok(None));
        assert_eq!(failed, Err("pool network".into()));

        let pool = NeteaseGatewayPool::new(vec![
            "http://first.local".into(),
            "http://second.local".into(),
            "http://third.local".into(),
        ]);
        let mut order = Vec::new();
        let transitioned = pool.try_each_optional(&|| true, |base| {
            order.push(base.to_owned());
            match base {
                "http://first.local" => Err(TryError::Cooldown("network".into())),
                "http://second.local" => Ok(None),
                _ => Ok(Some(7)),
            }
        });
        assert_eq!(transitioned, Ok(Some(7)));
        assert_eq!(
            order,
            [
                "http://first.local",
                "http://second.local",
                "http://third.local"
            ]
        );
        assert!(pool.cool_for(0).is_some());

        let pool = NeteaseGatewayPool::new(vec![
            "http://failed.local".into(),
            "http://missed.local".into(),
        ]);
        let preserved: Result<Option<u8>, String> = pool.try_each_optional(&|| true, |base| {
            if base == "http://failed.local" {
                Err(TryError::Cooldown("network".into()))
            } else {
                Ok(None)
            }
        });
        assert_eq!(preserved, Err("http://failed.local: network".into()));

        let cancelled_pool = NeteaseGatewayPool::new(vec!["http://cancelled.local".into()]);
        let cancelled_calls = std::cell::Cell::new(0);
        assert_eq!(
            cancelled_pool.try_each_optional(&|| false, |_| {
                cancelled_calls.set(cancelled_calls.get() + 1);
                Err::<Option<u8>, _>(TryError::Cooldown("must not be reached".into()))
            }),
            Ok(None)
        );
        assert_eq!(cancelled_calls.get(), 0);
        assert!(cancelled_pool.cool_for(0).is_none());

        calls.borrow_mut().clear();
        let cancelled = run_audio_routes_checked(
            true,
            true,
            &|| false,
            || {
                calls.borrow_mut().push("pool");
                Ok(Some(1u8))
            },
            || {
                calls.borrow_mut().push("official");
                Ok(Some(2u8))
            },
        );
        assert_eq!(cancelled, Ok(None));
        assert!(
            calls.borrow().is_empty(),
            "cancelled route performs no requests"
        );

        let exhausted = run_audio_routes_checked(
            true,
            true,
            &{
                let checks = std::cell::Cell::new(0);
                move || {
                    checks.get() == 0 && {
                        checks.set(1);
                        true
                    }
                }
            },
            || Ok::<_, String>(None),
            || Ok(Some(2u8)),
        );
        assert_eq!(
            exhausted,
            Ok(None),
            "budget expiry stops before official fallback"
        );

        static NEXT_FIXTURE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let fixture = std::env::temp_dir().join(format!(
            "vgd-netease-commit-{}-{}",
            std::process::id(),
            NEXT_FIXTURE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::create_dir(&fixture).unwrap();
        let dst = fixture.join("track.flac");
        let staged = fixture.join("track.flac.partial");
        std::fs::write(&dst, b"old published file").unwrap();
        std::fs::write(&staged, b"new staged file").unwrap();
        assert_eq!(publish_staged_file(&staged, &dst, &|| true), Ok(true));
        assert_eq!(std::fs::read(&dst).unwrap(), b"new staged file");

        std::fs::write(&dst, b"keep existing file").unwrap();
        std::fs::write(&staged, b"uncommitted file").unwrap();
        assert_eq!(publish_staged_file(&staged, &dst, &|| false), Ok(false));
        assert_eq!(std::fs::read(&dst).unwrap(), b"keep existing file");
        assert_eq!(std::fs::read(&staged).unwrap(), b"uncommitted file");
        std::fs::remove_dir_all(fixture).unwrap();
    }

    #[test]
    fn c02_route_lrc_pool_then_single_official_and_soft_miss() {
        assert_eq!(
            official_lyric_url("42?redirect=evil"),
            "https://music.163.com/api/song/lyric?id=42redirectevil&lv=-1&tv=-1"
        );
        let calls = std::cell::RefCell::new(Vec::new());
        let found = fetch_lyric_with(
            true,
            &|| true,
            || {
                calls.borrow_mut().push("pool");
                None
            },
            || {
                calls.borrow_mut().push("official");
                Some("[00:01.000]line".into())
            },
        );
        assert_eq!(found, Some("[00:01.000]line".into()));
        assert_eq!(*calls.borrow(), ["pool", "official"]);

        calls.borrow_mut().clear();
        let anonymous = fetch_lyric_with(
            false,
            &|| true,
            || {
                calls.borrow_mut().push("pool");
                Some("unused".into())
            },
            || {
                calls.borrow_mut().push("official");
                Some(" ".into())
            },
        );
        assert_eq!(anonymous, None);
        assert_eq!(*calls.borrow(), ["official"]);
    }

    #[test]
    fn c02_route_cookie_is_limited_to_exact_official_https_host() {
        for allowed in [
            "https://music.163.com/api/search/get",
            "https://MUSIC.163.com/api/song/lyric",
        ] {
            assert!(is_official_https_url(allowed), "{allowed}");
        }
        for denied in [
            "http://music.163.com/api/search/get",
            "https://music.163.com.evil.example/api",
            "https://evil.example/music.163.com/api",
            "https://cdn.example/audio.flac",
            "//music.163.com/api",
        ] {
            assert!(!is_official_https_url(denied), "{denied}");
        }

        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            use std::io::{Read, Write};
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0u8; 2048];
            let n = stream.read(&mut request).unwrap();
            stream
                .write_all(
                    b"HTTP/1.1 302 Found\r\nLocation: /redirected\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                )
                .unwrap();
            String::from_utf8_lossy(&request[..n]).into_owned()
        });
        let request =
            cookie_json_request_with(&format!("http://{addr}/start"), "fixture-cookie", |_| true)
                .unwrap();
        let response = request.send().unwrap();
        assert_eq!(
            response.status, 302,
            "the cookie request must not follow redirects"
        );
        assert!(server.join().unwrap().contains("MUSIC_U=fixture-cookie"));
    }

    // ---------- текст песни ----------

    #[test]
    fn lyric_response_shapes() {
        // NCMA lyric?id=
        let v =
            json!({"code":200,"lrc":{"version":1,"lyric":"[00:00.000]музыка\n[00:12.340]текст"}});
        let text = v
            .get("lrc")
            .and_then(|l| l.get("lyric"))
            .and_then(Value::as_str)
            .unwrap();
        assert!(text.contains("[00:12.340]"));
        // Meting types=lyric отдаёт текст прямо полем lyric
        let v = json!({"lyric":"[00:01.000]строка"});
        assert_eq!(s_of(&v, &["lyric"]).unwrap(), "[00:01.000]строка");
    }

    #[test]
    fn netease_ms_timestamps_shape() {
        // у NetEase метки в миллисекундах — три знака после точки; LRCLIB даёт сотые
        let lrc = "[00:12.340]строка\n[01:02.040]ещё";
        let lines: Vec<&str> = lrc.lines().collect();
        assert!(lines[0].starts_with("[00:12.340]"));
        assert!(lines[1].starts_with("[01:02.040]"));
    }
}
