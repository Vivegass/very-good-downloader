//! NetEase Cloud Music без аккаунта. Подключён к каскаду музыки как источник
//! `netease` (см. `downloader/music_dl.rs`).
//!
//! Как это работает:
//! 1. Основной бэкенд — GD Studio Music API (`https://music-api.gdstudio.xyz/api.php`):
//!    поиск и поток идут
//!    через один бесплатный шлюз (`source=netease`, фоллбэк — `source=joox`).
//!    Кандидаты жёстко фильтруются по совпадению названия/исполнителя и
//!    длительности (±4 с), поток принимается только настоящим FLAC: ответ
//!    обязан заявить br ≥ 740, а скачанный файл — начаться магией `fLaC`.
//!    Все запросы к GD короткие (8 с, без повторов): ответ или ошибка мгновенно
//!    уводит источник вниз каскада.
//! 2. Override: переменная окружения `VGD_NETEASE_GATEWAYS` (через запятую, она —
//!    истина, списки не трогаем) включает старый пул шлюзов, совместимых с Meting API
//!    (metowolf/Meting v1/v2) и NeteaseCloudMusicApi (NCMA). Поиск song_id тогда идёт
//!    через открытый JSON-поиск NetEase (`music.163.com/api/search/get`), а поток и
//!    .lrc отдаёт `NeteaseGatewayPool`. Больной шлюз (403/429/5xx, сетевой сбой или
//!    таймаут) уходит на кулдаун с ростом при повторах, запрос мгновенно идёт к следующему.
//! 3. Поддержаны реальные диалекты обоих поколений, без выдуманных полей:
//!    * NCMA: `search?keywords=…` / `cloudsearch?keywords=…` (ответ `{result:{songs:[…]}}`),
//!      `song/url/v1?id=…&level=…` (ответ `{data:[{url,type,level,encodeType,…}]}`),
//!      `lyric?id=…` (ответ `{lrc:{lyric}}`);
//!    * Meting v2: `?types=search&source=netease&…` (массив `{id,name,artist,…}`),
//!      `?types=url&source=netease&id=…&br=999000` (объект `{url,br,size,md5,codec?}`);
//!      старые инстанты принимают и единственное число `type=`.
//!    Неизвестный диалект — «здесь нет», без кулдауна.
//! 4. Поиск начинается с «исполнитель + название»; у трека часто есть несколько написаний
//!    исполнителя («ヨルシカ / Yorushika», «LUKE (卢克)») — из строки исполнителя собираются
//!    псевдонимы, и ими поиск повторяется. Кандидаты жёстко фильтруются по совпадению
//!    имени/названия и длительности (±4 с), чтобы не взять ремикс, кавер или sped-up.
//!    Поиск делает открытый JSON NetEase; без cookie тоже работает, cookie лишь расширяет доступ.
//! 5. Поток запрашивается по убыванию качества: `jymaster` → `sky` → `hires` → `lossless`.
//!    Говорящий «mp3/aac» ответ отбрасывается сразу (подмена lossless MP3 не принимается),
//!    после скачивания до `Ok` проверяется магия `fLaC` — html-страница шлюза, mp4 или
//!    MP3, подменённый на FLAC-ссылку, не пройдут.
//! 6. Резерв после GD/пула: опциональная VIP-cookie `MUSIC_U` из Settings — прямые запросы
//!    к `music.163.com/api/…` с этой кукой. Пусто — резерва нет.

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::http;
use crate::net::is_network_error;
use crate::i18n::tr;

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
/// У GD Studio свои «килобиты» (999/740) — см. `GD_MIN_BR`.
pub const FLAC_BR: f64 = 999_000.0;

// ---------- GD Studio Music API (основной бэкенд) ----------

/// Основной бесплатный шлюз: поиск и поток на одном хосте.
pub const GD_BASE: &str = "https://music-api.gdstudio.xyz/api.php";
/// Все запросы к GD — короткие (8 с, соединение 5 с, без повторов): ответ или
/// ошибка мгновенно уводит источник netease вниз каскада, каскад не подвисает.
pub const GD_SECS: u64 = 8;
/// Минимальный битрейт lossless у GD (пересчёт в «килобитах»): 740 — 16-битный
/// FLAC, 999 — 24-битный. Меньше (128/192/320) — mp3, подмена не принимается.
pub const GD_MIN_BR: f64 = 740.0;
/// Запрашиваемые ступени GD по убыванию: сначала 24-битный, повтор — 16-битный.
pub const GD_BR_STEPS: [&str; 2] = ["999", "740"];
/// Источники GD по порядку: netease — основной, joox — фоллбэк на том же шлюзе.
pub const GD_SOURCES: [&str; 2] = ["netease", "joox"];
/// Сколько кандидатов запрашивается у поиска GD.
pub const GD_SEARCH_COUNT: usize = 5;
/// Псевдонимов исполнителя в поиске GD (CJK/ромадзи — как у официального поиска).
const GD_SEARCH_TRIES: usize = 3;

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
    /// Пул из переменной окружения; без неё пул пустой — основной бэкенд GD Studio
    /// работает без пула, а переменная включают старый Meting/NCMA-пул (override).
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
            .map(|b| Gateway {
                base: normalize_base(&b),
                cool_until: None,
                fails: 0,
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
            return Err(tr("все шлюзы netease на кулдауне — позже попробую снова", "all NetEase gateways are on cooldown — will retry later").into());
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
        .filter(|p| !p.is_empty())
        .map(String::from)
        .collect()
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

/// Найти и скачать настоящий FLAC трека. Порядок попыток:
/// 1. `VGD_NETEASE_GATEWAYS` (override): старый пул шлюзов Meting/NCMA с открытым
///    поиском NetEase — вся прежняя логика пула/диалектов сохранена;
/// 2. GD Studio Music API: `source=netease`, фоллбэк `source=joox` на том же шлюзе;
/// 3. резерв — прямые запросы с пользовательской cookie `MUSIC_U` (если задана).
/// `Ok(true)` — файл готов и проверен; `Ok(false)` — lossless не нашёлся;
/// `Err` — сеть/шлюзы недоступны (каскад уходит ниже).
pub fn download_lossless(
    q: &TrackQuery,
    dst: &Path,
    music_u: Option<&str>,
) -> Result<bool, String> {
    let cookie = music_u.map(str::trim).filter(|c| !c.is_empty());
    let override_gw = std::env::var(ENV_GATEWAYS)
        .map(|g| !g.trim().is_empty())
        .unwrap_or(false);
    // Личная конфигурация (своя cookie или свой список шлюзов) breaker не открывает.
    let personal = cookie.is_some() || override_gw;
    // Публичный GD мёртв (серия 5xx (в т.ч. Cloudflare 520–526)/429/таймаутов):
    // мгновенный пропуск без сети.
    if !personal && crate::pool_breaker::netease_is_open() {
        return Err("публичный NetEase (gdstudio) недоступен — пропускаю источник".into());
    }
    let result = if override_gw {
        // Свой список — истина: поиск song_id через открытый JSON NetEase (163.com),
        // поток отдаёт пул шлюзов с кулдаунами.
        let cands = resolve_candidates(q, cookie)?;
        if cands.is_empty() {
            Ok(false)
        } else {
            NeteaseGatewayPool::global()
                .try_each(|base| attempt(base, &cands, dst))
                .map(|f| f.is_some())
        }
    } else {
        // GD Studio: основной бесплатный бэкенд (netease → joox).
        gd_download(q, dst)
    };
    match &result {
        Ok(true) => crate::pool_breaker::record_netease_success(),
        Err(e) => crate::pool_breaker::record_netease_failure(e, personal),
        Ok(false) => {}
    }
    // Резерв: VIP-cookie даёт прямой доступ к официальному API без шлюзов —
    // и когда GD/пул ничего не нашёл, и когда всё упало/на кулдауне.
    if result != Ok(true) {
        if let Some(cookie) = cookie {
            if attempt_music_u(cookie, q, dst)? == Some(dst.to_path_buf()) {
                return Ok(true);
            }
        }
    }
    result
}

// ---------- GD Studio: основной бэкенд ----------

/// GD Studio: `source=netease`, joox — фоллбэк, выбирается только после неудачи
/// netease. `Err` (сеть/шлюз) не ретраится и мгновенно уводит источник вниз каскада.
fn gd_download(q: &TrackQuery, dst: &Path) -> Result<bool, String> {
    Ok(try_gd_sources(|source| gd_source_stream(source, q, dst))?.is_some())
}

/// Пройти источники GD по порядку: `Ok(Some)` — готово, `Ok(None)` — источник не
/// дал lossless (следующий — joox-фоллбэк), `Err` — сеть/шлюз, сразу вниз каскада.
fn try_gd_sources<T>(
    mut op: impl FnMut(&str) -> Result<Option<T>, String>,
) -> Result<Option<T>, String> {
    for source in GD_SOURCES {
        match op(source)? {
            Some(v) => return Ok(Some(v)),
            None => continue,
        }
    }
    Ok(None)
}

/// Один источник GD: поиск «исполнитель + название» (псевдонимами, как у
/// официального поиска) и поток первого подходящего кандидата.
fn gd_source_stream(source: &str, q: &TrackQuery, dst: &Path) -> Result<Option<PathBuf>, String> {
    for query in alias_queries(q.artist, q.title)
        .into_iter()
        .take(GD_SEARCH_TRIES)
    {
        let v = gd_json(&gd_search_url(source, &query))?;
        let cands = collect_candidates(&v, q);
        for cand in cands.iter().take(GD_SEARCH_COUNT) {
            if let Some(p) = gd_fetch_stream(source, &cand.id, dst)? {
                return Ok(Some(p));
            }
        }
    }
    Ok(None)
}

/// Адрес поиска GD (чистая функция для тестов).
fn gd_search_url(source: &str, query: &str) -> String {
    format!(
        "{GD_BASE}?types=search&source={source}&name={}&count={GD_SEARCH_COUNT}&pages=1",
        urlencode(query)
    )
}

/// Адрес потока GD (чистая функция для тестов).
fn gd_stream_url(source: &str, id: &str, br: &str) -> String {
    format!(
        "{GD_BASE}?types=url&source={source}&id={}&br={br}",
        safe_id(id)
    )
}

/// Адрес синхронного текста GD.
fn gd_lyric_url(id: &str) -> String {
    format!("{GD_BASE}?types=lyric&source=netease&id={}", safe_id(id))
}

/// GET JSON у GD: короткий таймаут, без повторов; html вместо json — ошибка шлюза.
fn gd_json(url: &str) -> Result<Value, String> {
    let r = http::get(url)
        .ua(UA)
        .header("Accept", "application/json, text/json, */*")
        .timeout(GD_SECS)
        .connect_timeout(CONNECT_SECS)
        .retries(0)
        .send()?;
    if !(200..300).contains(&r.status) {
        return Err(format!("gdstudio ответил кодом {}", r.status));
    }
    let text = r.text();
    if text.trim_start().starts_with('<') {
        return Err("gdstudio отдал html вместо json".into());
    }
    serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("не json: {e}"))
}

/// Ответ GD обещает lossless: br не ниже 740 («килобиты» GD, не метки Meting).
fn gd_br_is_lossless(v: &Value) -> bool {
    f_of(v, &["br"]).unwrap_or(0.0) >= GD_MIN_BR
}

/// Поток кандидата у GD: `br=999` (24-бит), при `br < 740` или без ссылки —
/// повтор с `br=740` (16-бит). br в ответе GD — «килобиты» (999/740/320), не
/// метки Meting (999000). Файл валиден только с magic `fLaC` до `Ok`.
fn gd_fetch_stream(source: &str, id: &str, dst: &Path) -> Result<Option<PathBuf>, String> {
    let id = safe_id(id);
    for br in GD_BR_STEPS {
        let v = gd_json(&gd_stream_url(source, &id, br))?;
        let url = s_of(&v, &["url"]).filter(|u| u.starts_with("http"));
        let Some(url) = url else {
            continue; // нет ссылки — повтор со следующей ступенью
        };
        if !gd_br_is_lossless(&v) {
            continue; // заявили mp3 (br < 740) — повтор с br=740
        }
        if gd_download_file(&url, dst).is_ok() {
            return Ok(Some(dst.to_path_buf()));
        }
    }
    // ни 999, ни 740 не дали настоящего FLAC — netease/joox-ветка не удалась
    Ok(None)
}

/// Скачивание файла потока GD (обычно CDN-ссылка, не сам gdstudio): без повторов,
/// до `Ok` — строгая проверка magic `fLaC` (validate_file). Частичный файл убирается.
fn gd_download_file(url: &str, dst: &Path) -> Result<(), String> {
    let result = (|| -> Result<(), String> {
        let code = http::get(url)
            .ua(UA)
            .timeout(READ_SECS)
            .connect_timeout(CONNECT_SECS)
            .retries(0)
            .download(dst)?;
        if !(200..300).contains(&code) {
            return Err(format!("код {code}"));
        }
        validate_file(dst).map_err(|e| match e {
            TryError::Cooldown(m) | TryError::Skip(m) => m,
        })
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(dst);
    }
    result
}

/// Синхронный текст GD: `?types=lyric&source=netease&id={id}` (поле `lyric`).
fn gd_lyric(id: &str) -> Option<String> {
    let v = gd_json(&gd_lyric_url(id)).ok()?;
    let text = s_of(&v, &["lyric"]).or_else(|| {
        v.get("lrc")
            .and_then(|l| l.get("lyric"))
            .and_then(Value::as_str)
            .map(String::from)
    })?;
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// Один шлюз: скачать первый подходящий поток для уже найденных кандидатов.
/// `Ok(None)` — здесь подходящего lossless нет, пробовать следующий шлюз.
fn attempt(base: &str, cands: &[Candidate], dst: &Path) -> Result<Option<PathBuf>, TryError> {
    for cand in cands.iter().take(6) {
        for level in LEVELS {
            let urls = playback_urls(base, &cand.id, level);
            for u in urls {
                match fetch_playback(&u, dst) {
                    // Метинг v1 отдал сразу аудио настоящим FLAC.
                    Ok(Fetched::Flac) => return Ok(Some(dst.to_path_buf())),
                    Ok(Fetched::Json) => {
                        let text = std::fs::read_to_string(dst).unwrap_or_default();
                        let Ok(v) =
                            serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}'))
                        else {
                            continue;
                        };
                        if response_is_lossy(&v) {
                            continue; // заявили mp3/aac — подмену не принимаем
                        }
                        let urls = match extract_stream_urls(&v) {
                            Ok(u) => u,
                            Err(TryError::Cooldown(m)) => return Err(TryError::Cooldown(m)),
                            Err(TryError::Skip(_)) => continue,
                        };
                        for u in urls.iter().take(2) {
                            match download_stream(u, dst) {
                                Ok(()) => return Ok(Some(dst.to_path_buf())),
                                Err(TryError::Cooldown(m)) => return Err(TryError::Cooldown(m)),
                                Err(TryError::Skip(_)) => continue,
                            }
                        }
                    }
                    Err(TryError::Cooldown(m)) => return Err(TryError::Cooldown(m)),
                    Err(TryError::Skip(_)) => continue, // этой ступени/диалекта у шлюза нет
                }
            }
        }
    }
    Ok(None)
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
fn attempt_music_u(cookie: &str, q: &TrackQuery, dst: &Path) -> Result<Option<PathBuf>, String> {
    let search = |query: &str| -> Result<Vec<Candidate>, String> {
        let url = official_search_url(query);
        let v = fetch_json_cookie(&url, cookie)?;
        Ok(collect_candidates(&v, q))
    };
    let mut cands = Vec::new();
    for query in alias_queries(q.artist, q.title).into_iter().take(2) {
        cands = search(&query)?;
        if !cands.is_empty() {
            break;
        }
    }
    for cand in cands.iter().take(6) {
        let url = format!(
            "{OFFICIAL}/api/song/enhance/player/url?id={}&br=999000&os=pc",
            safe_id(&cand.id)
        );
        let Ok(v) = fetch_json_cookie(&url, cookie) else {
            continue;
        };
        if response_is_lossy(&v) {
            continue;
        }
        let Ok(urls) = extract_stream_urls(&v) else {
            continue;
        };
        for u in urls.iter().take(2) {
            if download_stream(u, dst).is_ok() {
                return Ok(Some(dst.to_path_buf()));
            }
        }
    }
    Ok(None)
}

/// Кандидаты трека: открытый JSON-поиск NetEase (163.com) по «исполнитель + название»,
/// затем псевдонимами (CJK/ромадзи). Шлюзы в поиске не участвуют.
fn resolve_candidates(q: &TrackQuery, cookie: Option<&str>) -> Result<Vec<Candidate>, String> {
    let mut out: Vec<Candidate> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut last_err = String::new();
    for query in alias_queries(q.artist, q.title).iter().take(3) {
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
    let r = http::get(url)
        .ua(UA)
        .header("Cookie", &format!("MUSIC_U={cookie}"))
        .header("Referer", "https://music.163.com/")
        .header("Accept", "application/json, text/json, */*")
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

/// Первый удачный JSON из вариантов адреса; 404 у варианта — пробуем следующий.
fn fetch_json_any(urls: &[String]) -> Result<Value, TryError> {
    let mut last = TryError::Skip("нет адресов запроса".into());
    for u in urls {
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

/// Синхронный текст песни NetEase — запасной источник `.lrc` (метки времени в
/// миллисекундах), когда LRCLIB ничего не нашёл. Идёт поиском по исполнителю и
/// названию; порядок текста: GD → шлюзы (если заданы `VGD_NETEASE_GATEWAYS`) →
/// cookie `MUSIC_U` как резерв.
/// `Ok(None)`-случай — «не нашлось»: у вызывающего просто нет .lrc.
pub fn lyrics_lrc(t: &crate::music::Track, music_u: Option<&str>) -> Option<String> {
    let q = TrackQuery {
        artist: t.artist.split(',').next().unwrap_or("").trim(),
        title: t.title.as_str(),
        duration: t.duration,
        isrc: None,
    };
    let cookie = music_u.map(str::trim).filter(|c| !c.is_empty());
    // song_id ищется тем же открытым JSON-поиском NetEase; текст отдаёт GD,
    // затем шлюзы (если заданы), затем официальный API с cookie.
    let id = resolve_candidates(&q, cookie).ok()?.first()?.id.clone();
    fetch_lyric(&id, music_u)
}

/// Текст по id: сначала GD (быстрый бесплатный шлюз), затем шлюзы (если заданы),
/// потом официальный API с cookie MUSIC_U.
fn fetch_lyric(id: &str, music_u: Option<&str>) -> Option<String> {
    if let Some(text) = gd_lyric(id) {
        return Some(text);
    }
    let pool = NeteaseGatewayPool::global();
    if let Ok(text) = pool.try_each(|base| {
        let urls = lyric_urls(base, id);
        let v = fetch_json_any(&urls)?;
        let text = s_of(&v, &["lyric"])
            .or_else(|| {
                v.get("lrc")
                    .and_then(|l| l.get("lyric"))
                    .and_then(Value::as_str)
                    .map(String::from)
            })
            .unwrap_or_default();
        if text.trim().is_empty() {
            Err(TryError::Skip("в ответе нет текста".into()))
        } else {
            Ok(text)
        }
    }) {
        return Some(text);
    }
    let cookie = music_u.map(str::trim).filter(|c| !c.is_empty())?;
    let url = format!("{OFFICIAL}/api/song/lyric?id={}&lv=-1&tv=-1", safe_id(id));
    let v = fetch_json_cookie(&url, cookie).ok()?;
    v.get("lrc")
        .and_then(|l| l.get("lyric"))
        .and_then(Value::as_str)
        .map(String::from)
        .filter(|t| !t.trim().is_empty())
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

    // ---------- GD Studio: ответы поиска ----------

    const GD_Q: TrackQuery<'static> = TrackQuery {
        artist: "Chanmina",
        title: "TEST ME",
        duration: None,
        isrc: None,
    };

    #[test]
    fn gd_search_shapes_url_id_and_id() {
        // GD: `url_id` строкой и `id` числом, исполнитель массивом строк
        let v = json!([
            {"url_id":"3336542475","id":3336542475i64,"name":"TEST ME","artist":["ちゃんみな"],"album":"TEST ME"},
            {"id":"2","name":"TEST ME (sped up)","artist":["ちゃんみな"]}
        ]);
        let c = collect_candidates(&v, &GD_Q);
        // письменность исполнителя разная с запросом — длительности у GD нет,
        // но вариант записи (sped up) отсекается по слову-метке
        assert_eq!(c.len(), 1, "спед-ап отсекается по названию");
        assert_eq!(c[0].id, "3336542475");
        assert_eq!(c[0].artist, "ちゃんみな");
        // `id` без `url_id` (другой источник GD) — берётся id
        let v = json!([{"id":"777","name":"TEST ME","artist":"Chanmina"}]);
        let c = collect_candidates(&v, &GD_Q);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].id, "777");
        // несколько артистов массивом — все попадают в строку исполнителя
        let v = json!([{"url_id":"9","name":"TEST ME","artist":["Chanmina","AKLO"]}]);
        let c = collect_candidates(&v, &GD_Q);
        assert_eq!(c[0].artist, "Chanmina, AKLO");
        // запись без id — мимо
        let v = json!([{"name":"TEST ME","artist":"Chanmina"}]);
        assert!(collect_candidates(&v, &GD_Q).is_empty());
    }

    // ---------- GD Studio: gate по br и источники ----------

    #[test]
    fn gd_br_gate_rejects_mp3_and_accepts_flac() {
        // «килобиты» GD: 999 (24-бит) и 740 (16-бит) — lossless; 320/128 — mp3
        assert!(gd_br_is_lossless(
            &json!({"url":"https://cdn/x.flac","br":999,"size":1})
        ));
        assert!(gd_br_is_lossless(
            &json!({"url":"https://cdn/x.flac","br":740,"size":1})
        ));
        assert!(!gd_br_is_lossless(
            &json!({"url":"https://cdn/x.mp3","br":320,"size":1})
        ));
        assert!(!gd_br_is_lossless(
            &json!({"url":"https://cdn/x.mp3","br":128})
        ));
        // нет br в ответе — не lossless
        assert!(!gd_br_is_lossless(&json!({"url":"https://cdn/x","size":1})));
    }

    #[test]
    fn gd_stream_url_missing_means_no() {
        // url есть — годится; нет url (или не http) — «здесь нет», повтор с br=740
        assert_eq!(
            urls_from_value(&json!({"url":"https://cdn/x.flac","br":999})),
            ["https://cdn/x.flac"]
        );
        assert!(urls_from_value(&json!({"br":999,"size":100})).is_empty());
    }

    #[test]
    fn gd_joox_fallback_only_after_netease_fails() {
        // netease удался — joox не трогается
        let mut seen: Vec<String> = Vec::new();
        let r = try_gd_sources(|source| {
            seen.push(source.to_string());
            if source == "netease" {
                Ok(Some(1u32))
            } else {
                Ok(None)
            }
        });
        assert_eq!(r, Ok(Some(1)));
        assert_eq!(seen, ["netease"]);
        // netease не дал lossless — идёт joox-фоллбэк на том же шлюзе
        seen.clear();
        let r = try_gd_sources(|source| {
            seen.push(source.to_string());
            Ok::<Option<u32>, String>(None)
        });
        assert_eq!(r, Ok(None));
        assert_eq!(seen, ["netease", "joox"]);
        // сеть/шлюз упали — сразу Err вниз каскада, joox не трогается
        seen.clear();
        let r = try_gd_sources(|source| {
            seen.push(source.to_string());
            if source == "netease" {
                Err("сеть".into())
            } else {
                Ok::<Option<u32>, String>(None)
            }
        });
        assert_eq!(r, Err("сеть".to_string()));
        assert_eq!(seen, ["netease"]);
        assert_eq!(GD_SOURCES, ["netease", "joox"]);
    }

    /// Запросы к GD короткие: 8 с на ответ, 5 с на соединение, без повторов —
    /// каскад не подвисает, источник мгновенно уводится вниз.
    #[test]
    fn gd_timeout_constants() {
        assert_eq!(GD_SECS, 8);
        assert_eq!(CONNECT_SECS, 5);
        assert_eq!(GD_BR_STEPS, ["999", "740"]);
        assert!((GD_MIN_BR - 740.0).abs() < f64::EPSILON);
        assert_eq!(GD_SEARCH_COUNT, 5);
    }

    #[test]
    fn gd_urls_shapes() {
        let u = gd_search_url("netease", "Yorushika 花に亡霊");
        assert!(
            u.starts_with(
                "https://music-api.gdstudio.xyz/api.php?types=search&source=netease&name="
            ),
            "{u}"
        );
        assert!(u.contains("count=5") && u.contains("pages=1"), "{u}");
        assert!(u.contains("%E8%8A%B1"), "CJK кодируется: {u}");
        // joox — тот же шлюз, другой source
        let u = gd_search_url("joox", "test");
        assert!(u.contains("source=joox"), "{u}");
        let u = gd_stream_url("netease", "3336542475", "999");
        assert_eq!(
            u,
            "https://music-api.gdstudio.xyz/api.php?types=url&source=netease&id=3336542475&br=999"
        );
        let u = gd_lyric_url("123");
        assert_eq!(
            u,
            "https://music-api.gdstudio.xyz/api.php?types=lyric&source=netease&id=123"
        );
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
        assert_eq!(
            normalize_base("api.example.com/"),
            "https://api.example.com"
        );
        // Встроенного списка больше нет: без VGD_NETEASE_GATEWAYS пул пустой,
        // основной бэкенд — GD Studio, а переменная включают старый Meting/NCMA-пул.
        assert!(NeteaseGatewayPool::new(Vec::new()).bases().is_empty());
        let r: Result<u32, String> = NeteaseGatewayPool::new(Vec::new()).try_each(|_| Ok(1));
        assert_eq!(
            r,
            Err(tr("шлюзы netease не заданы", "NetEase gateways not configured").to_string())
        );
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
