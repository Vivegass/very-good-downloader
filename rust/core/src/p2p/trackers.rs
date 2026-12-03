//! Поиск музыки на торрент-индексаторах и публичных трекерах.
//!
//! Источники (все необязательные, сбой любого — «пусто», а не ошибка сети):
//! - apibay (зеркала PirateBay, категория Music) — базовый;
//! - Nyaa (`2_1` Audio-Lossless) — японская/J-music FLAC, нулевая настройка;
//! - Torznab (Prowlarr/Jackett) — RuTracker и приватные трекеры, настройка
//!   в настройках приложения (поля `torznab_url` / `torznab_api_key`,
//!   несколько endpoint'ов через запятую/новую строку); переменные
//!   `VGD_TORZNAB_URL` / `VGD_TORZNAB_KEY` полностью переопределяют их;
//! - MusicBrainz — не индексатор, а расширение запроса: алиасы нативного
//!   скрипта (Romaji «Aoi Eir» ↔ «藍井エイル», латиница ↔ кириллица), когда
//!   результат слабый или запрос в CJK/кириллице.
//!
//! Трекер ищет по названию раздачи и отдаёт info_hash — magnet строим сами,
//! файл качает [`super::torrent::TorrentProvider`] выборочно, только FLAC.
//!
//! Текстовый запрос — это имя раздачи «Artist - Album» либо «Artist - Track».
//! Трекер ищёт по вхождению слов, поэтому отдаёт «раздачи, где-то внутри
//! которых» есть подходящие файлы; финальный выбор — по именам файлов
//! метаданных (эвристика в [`pick_track_file`]).

use std::collections::HashSet;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::Value;
use tracing::debug;

use super::{P2pError, SearchQuery, SourceLocator};
use crate::settings::Settings;

/// Каталог «Music» у apibay (PirateBay).
const TPB_CATEGORY_MUSIC: u64 = 100;

/// UA для внешних индексаторов; MusicBrainz требует осмысленный User-Agent.
const USER_AGENT: &str = concat!("vgd-core/", env!("CARGO_PKG_VERSION"), " (FLAC P2P search)");

/// Nyaa: основной сайт и зеркала (порядок = приоритет).
const NYAA_MIRRORS: [&str; 4] = [
    "https://nyaa.si",
    "https://nyaa.iss.ink",
    "https://nyaa.iss.one",
    "https://nyaa.land",
];
const NYAA_TIMEOUT: Duration = Duration::from_secs(8);

/// Публичные трекеры для magnet'ов, построенных из info_hash: у Nyaa-раздач
/// своего announce в magnet нет, без них живость зависит только от DHT.
const TORRENT_TRACKERS: [&str; 5] = [
    "udp://tracker.opentrackr.org:1337/announce",
    "udp://open.demonii.com:1337/announce",
    "udp://tracker.openbittorrent.com:6969/announce",
    "udp://exodus.desync.com:6969/announce",
    "udp://tracker.torrent.eu.org:451/announce",
];

const APIBAY_TIMEOUT: Duration = Duration::from_secs(8);
const TORZNAB_TIMEOUT: Duration = Duration::from_secs(6);
/// Бюджет одного Torznab-endpoint'а (оба варианта запроса: `t=music` и
/// `t=search`); несколько endpoint'ов обходятся в рамках общего бюджета поиска.
const TORZNAB_BUDGET: Duration = Duration::from_secs(12);

/// «Короткий таймаут» MusicBrainz из задачи: один запрос.
const MB_TIMEOUT: Duration = Duration::from_secs(5);
/// MusicBrainz просит не чаще ~1 запроса в секунду на клиента.
const MB_INTERVAL: Duration = Duration::from_millis(1100);
/// Сколько вариантов запроса собираем из MusicBrainz.
const MB_VARIANTS: usize = 6;
/// Сколько из них реально ищем на трекерах (бюджет).
const MB_VARIANTS_TRIED: usize = 3;

/// Ответ apibay `/q.php` (поля как у TPB).
#[derive(Debug, Deserialize)]
struct ApibayHit {
    name: String,
    info_hash: String,
    seeders: String,
    #[allow(dead_code)]
    leechers: String,
    size: String,
    #[allow(dead_code)]
    num_files: String,
}

/// Раздача с magnet и именем.
#[derive(Clone, Debug)]
pub struct TrackerHit {
    pub name: String,
    pub magnet: String,
    /// Прямая HTTPS-ссылка на .torrent (Nyaa `<link>`, Torznab `<link>`):
    /// метаданные приходят мгновенно, без BEP-9 по magnet.
    pub torrent_url: Option<String>,
    pub seeders: i64,
    pub size: u64,
}

impl TrackerHit {
    /// Кандидат для докачки: magnet + нулевой файл. Реальный выбор файла
    /// происходит после получения метаданных — по [`pick_track_file`].
    pub fn to_locator(&self) -> SourceLocator {
        SourceLocator::Torrent {
            magnet: self.magnet.clone(),
            file_index: 0,
            torrent_url: self.torrent_url.clone(),
        }
    }
}

/// Кандидат из Torznab-индексатора (Prowlarr/Jackett): magnet, сиды, размер
/// и источник. Этого достаточно, чтобы свести к [`TrackerHit`] и докачке.
#[derive(Clone, Debug)]
pub struct TorrentCandidate {
    pub name: String,
    pub magnet: String,
    /// Прямая HTTP(S)-ссылка на .torrent (индексатор сам отдаёт байты
    /// со своими куками — для приватных трекеров это единственный путь).
    pub torrent_url: Option<String>,
    pub seeders: i64,
    pub size: u64,
    /// Индексатор-источник («Rutracker», host endpoint'а) — для логов.
    pub indexer: String,
    /// Дата публикации как в RSS (не парсим — таймзоны).
    pub pub_date: Option<String>,
}

impl TorrentCandidate {
    /// Кандидат для докачки: magnet + нулевой файл, как у [`TrackerHit`].
    pub fn to_locator(&self) -> SourceLocator {
        SourceLocator::Torrent {
            magnet: self.magnet.clone(),
            file_index: 0,
            torrent_url: self.torrent_url.clone(),
        }
    }
}

impl From<TorrentCandidate> for TrackerHit {
    fn from(candidate: TorrentCandidate) -> Self {
        TrackerHit {
            name: candidate.name,
            magnet: candidate.magnet,
            torrent_url: candidate.torrent_url,
            seeders: candidate.seeders,
            size: candidate.size,
        }
    }
}

/// Поиск FLAC по запросу «artist title» на всех настроенных индексаторах:
/// Torznab (настройки или `VGD_TORZNAB_URL`), Nyaa (Audio-Lossless) и apibay.
/// Offline-тесты не ходят в сеть; сетевые — под флагом `live` в тестах.
///
/// `timeout` — общий бюджет на все источники, а не на один запрос: каждый
/// запрос ограничен и этим бюджетом, и собственным потолком.
///
/// Любой сбой источника (провайдер рвёт TCP RST, таймаут, битый ответ) — это
/// «пусто», а не ошибка сети: P2P-каскад просто идёт к следующему источнику,
/// а очередь загрузки не решает, что у пользователя пропал интернет.
pub fn search_trackers(query: &str, timeout: Duration) -> Result<Vec<TrackerHit>, P2pError> {
    let text = clean_outgoing_query(query);
    if text.is_empty() {
        return Ok(vec![]);
    }
    let deadline = Instant::now() + timeout;
    let mut hits = Vec::new();
    // 1. Torznab (Prowlarr/Jackett): RuTracker и приватные трекеры — там
    //    русские и японские релизы в FLAC, которых нет на публичных.
    //    Все настроенные endpoint'ы обходятся в рамках общего бюджета.
    for (endpoint, key) in torznab_sources() {
        let Some(budget) = remaining(deadline).map(|left| left.min(TORZNAB_BUDGET)) else {
            break; // бюджет исчерпан
        };
        hits.extend(
            search_torznab_blocking(&endpoint, &key, &text, budget)
                .into_iter()
                .map(TrackerHit::from),
        );
    }
    // 2. Nyaa, категория Audio-Lossless: японские релизы часто только тут.
    hits.extend(search_nyaa(&text, deadline, false));
    // 3. apibay (зеркала PirateBay), категория Music.
    hits.extend(search_apibay(&text, deadline));
    // 4. Необязательный DHT-fallback (Bitsearch): включается флагом настроек,
    //    любые ошибки (403, капча, таймаут) — тихо «пусто».
    if dht_fallback_enabled() {
        hits.extend(search_bitsearch(&text, deadline));
    }

    let mut out = rank(dedupe(hits));

    // 4. Слабый результат либо нативный скрипт (CJK/кириллица) в запросе —
    //    расширяем запрос алиасами MusicBrainz: Romaji «Aoi Eir» ↔ «藍井エイル»,
    //    латиница ↔ кириллица. Ромадзи — это латиница, поэтому общий триггер
    //    «слабый результат» покрывает и её.
    if (is_weak(&out) || has_native_script(&text)) && remaining(deadline).is_some() {
        let original_key = normalize_query(&text);
        for variant in musicbrainz_variants(&text, deadline)
            .into_iter()
            .take(MB_VARIANTS_TRIED)
        {
            let variant = clean_outgoing_query(&variant);
            // Одиночное слово без нативного скрипта («MEMORIA») — шум.
            if variant.is_empty()
                || !(variant.contains(' ') || has_native_script(&variant))
                || normalize_query(&variant) == original_key
            {
                continue;
            }
            if remaining(deadline).is_none() {
                break; // бюджет исчерпан
            }
            debug!(variant = %variant, "запрос расширен через MusicBrainz");
            out.extend(search_nyaa(&variant, deadline, true));
            out.extend(search_apibay(&variant, deadline));
        }
        out = rank(dedupe(out));
    }
    Ok(out)
}

/// Остаток бюджета; `None` — время вышло.
fn remaining(deadline: Instant) -> Option<Duration> {
    let now = Instant::now();
    (deadline > now).then(|| deadline - now)
}

/// Таймаут одного запроса: собственный потолок, но не дольше общего бюджета.
/// Меньше 300 мс — уже не запускаемся.
fn request_timeout(deadline: Instant, cap: Duration) -> Option<Duration> {
    remaining(deadline)
        .filter(|left| *left >= Duration::from_millis(300))
        .map(|left| left.min(cap))
}

/// Слабый результат: пусто, мало раздач или все почти мёртвые.
fn is_weak(hits: &[TrackerHit]) -> bool {
    hits.len() < 3 || hits.iter().all(|h| h.seeders < 2)
}

/// Убрать дубликаты по info_hash (одна раздача на разных индексаторах).
fn dedupe(hits: Vec<TrackerHit>) -> Vec<TrackerHit> {
    let mut seen = HashSet::new();
    hits.into_iter()
        .filter(|h| seen.insert(hits_key(&h.magnet)))
        .collect()
}

/// Ключ дедупликации: info_hash из magnet, сам magnet как запасной вариант.
fn hits_key(magnet: &str) -> String {
    super::magnet_param(magnet, "xt")
        .map(|xt| xt.to_ascii_lowercase())
        .unwrap_or_else(|| magnet.to_string())
}

/// Lossless-раздачи раньше прочих, внутри — живее сиды.
fn rank(hits: Vec<TrackerHit>) -> Vec<TrackerHit> {
    let mut hits = hits;
    hits.sort_by(|a, b| {
        lossless_rank(&b.name)
            .cmp(&lossless_rank(&a.name))
            .then(b.seeders.cmp(&a.seeders))
    });
    hits
}

/// FLAC/Hi-Res/24bit/WAV в названии — признак lossless-раздачи.
fn lossless_rank(name: &str) -> u8 {
    let name = name.to_ascii_lowercase();
    let keywords = [
        "flac", "hires", "hi-res", "24bit", "24-bit", "wav", "lossless",
    ];
    u8::from(keywords.iter().any(|k| name.contains(k)))
}

/// apibay ищет по названию раздачи и отдаёт info_hash; magnet строим сами.
fn search_apibay(query: &str, deadline: Instant) -> Vec<TrackerHit> {
    let url = format!(
        "https://apibay.org/q.php?q={}&cat={}",
        encode_query_component(query),
        TPB_CATEGORY_MUSIC
    );
    // 3 секунды на соединение: заблокированный хост рвётся RST или молчит —
    // и то и другое отпускает поиск почти сразу, не дожидаясь общего таймаута.
    let Some(timeout) = request_timeout(deadline, APIBAY_TIMEOUT) else {
        return vec![];
    };
    let response = crate::http::get(&url)
        .connect_timeout(3)
        .timeout(timeout.as_secs().max(1))
        .text();
    let text = match response {
        Ok(t) => t,
        Err(e) => {
            debug!(error = %e, "apibay unavailable, continuing without trackers");
            return vec![];
        }
    };
    let hits: Vec<ApibayHit> = match serde_json::from_str(&text) {
        Ok(h) => h,
        Err(e) => {
            debug!(error = %e, "apibay response is not JSON, continuing without trackers");
            return vec![];
        }
    };
    hits.into_iter()
        .filter(|h| h.seeders.parse::<i64>().unwrap_or(0) > 0 && h.info_hash.len() >= 40)
        .map(|h| TrackerHit {
            magnet: format!("magnet:?xt=urn:btih:{}", &h.info_hash[..40]),
            torrent_url: None,
            seeders: h.seeders.parse().unwrap_or(0),
            size: h.size.parse().unwrap_or(0),
            name: h.name,
        })
        .collect()
}

/// Nyaa (категория `2_1` Audio-Lossless): RSS отдаёт `nyaa:infoHash`,
/// `nyaa:seeders`, `nyaa:size` — magnet строим сами с публичными трекерами.
/// Зеркала перебираются по очереди при сбое основного сайта.
/// `primary_only` — не гонять зеркала (для расширенных запросов, чтобы не
/// съесть бюджет на три зеркала разом).
fn search_nyaa(query: &str, deadline: Instant, primary_only: bool) -> Vec<TrackerHit> {
    let mirrors: &[&str] = if primary_only {
        &NYAA_MIRRORS[..1]
    } else {
        &NYAA_MIRRORS
    };
    for mirror in mirrors {
        let Some(timeout) = request_timeout(deadline, NYAA_TIMEOUT) else {
            break;
        };
        let url = format!(
            "{mirror}/?page=rss&f=0&c=2_1&q={}",
            encode_query_component(query)
        );
        match crate::http::get(&url)
            .ua(USER_AGENT)
            .connect_timeout(4)
            .timeout(timeout.as_secs().max(1))
            .send()
        {
            Ok(response) if response.status == 200 => {
                let body = response.text();
                if body.contains("<item") {
                    return parse_nyaa_rss(&body);
                }
                debug!(mirror = %mirror, "nyaa: ответ без <item>");
            }
            Ok(response) => debug!(mirror = %mirror, status = response.status, "nyaa: не RSS"),
            Err(e) => debug!(mirror = %mirror, error = %e, "nyaa unavailable"),
        }
    }
    vec![]
}

/// Разбор RSS Nyaa: `<item>` → [`TrackerHit`]. Мёртвые (0 сидов) отфильтрованы,
/// lossless-раздачи (FLAC/Hi-Res/24bit/WAV) впереди, внутри — по сидам.
fn parse_nyaa_rss(xml: &str) -> Vec<TrackerHit> {
    let mut out = Vec::new();
    for item in xml_items(xml) {
        let Some(title) = xml_tag_text(item, "title").map(xml_text_value) else {
            continue;
        };
        if title.is_empty() {
            continue;
        }
        let seeders = xml_tag_text(item, "seeders")
            .and_then(|s| xml_text_value(s).trim().parse().ok())
            .unwrap_or(0);
        if seeders <= 0 {
            continue; // мёртвая раздача
        }
        let Some(hash) = xml_tag_text(item, "infohash")
            .map(|s| xml_text_value(s).trim().to_ascii_lowercase())
            .filter(|h| valid_info_hash(h))
        else {
            continue;
        };
        let size = xml_tag_text(item, "size")
            .map(|s| parse_size_text(&xml_text_value(s)))
            .unwrap_or(0);
        // <link> — готовый .torrent по HTTPS (https://nyaa.si/download/N.torrent):
        // это метаданные мгновенно вместо таймаутов ut_metadata по magnet.
        let torrent_url = xml_tag_text(item, "link")
            .map(|s| xml_text_value(s))
            .filter(|link| link.starts_with("https://") || link.starts_with("http://"));
        let magnet = magnet_for(&hash, &title);
        out.push(TrackerHit {
            name: title,
            magnet,
            torrent_url,
            seeders,
            size,
        });
    }
    rank(out)
}

/// magnet из info_hash: `dn` — название раздачи, `tr` — публичные трекеры.
fn magnet_for(info_hash: &str, name: &str) -> String {
    let mut magnet = format!("magnet:?xt=urn:btih:{}", info_hash.to_ascii_lowercase());
    if !name.is_empty() {
        magnet.push_str("&dn=");
        magnet.push_str(&encode_query_component(name));
    }
    for tracker in TORRENT_TRACKERS {
        magnet.push_str("&tr=");
        magnet.push_str(&encode_query_component(tracker));
    }
    magnet
}

/// Info hash: 40 hex-символов (sha1) либо 32 буквенно-цифровых (base32).
fn valid_info_hash(hash: &str) -> bool {
    (hash.len() == 40 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
        || (hash.len() == 32 && hash.bytes().all(|b| b.is_ascii_alphanumeric()))
}

/// «1.2 GiB» / «500 MiB» / «456 B» / «123» → байты.
fn parse_size_text(value: &str) -> u64 {
    let trimmed = value.trim();
    let mut parts = trimmed.split_whitespace();
    let Some(number) = parts.next() else {
        return 0;
    };
    let Some(unit) = parts.next() else {
        return number.parse().unwrap_or(0); // чистое число — уже байты
    };
    let number: f64 = number.replace(',', ".").parse().unwrap_or(0.0);
    let multiplier = match unit.to_ascii_lowercase().as_str() {
        "b" => 1.0,
        "kb" => 1e3,
        "kib" => 1024.0,
        "mb" => 1e6,
        "mib" => 1_048_576.0,
        "gb" => 1e9,
        "gib" => 1_073_741_824.0,
        "tb" => 1e12,
        "tib" => 1_099_511_627_776.0,
        _ => 0.0,
    };
    (number * multiplier) as u64
}

// ===== MusicBrainz: алиасы нативного скрипта для расширения запроса =====

/// Время последнего запроса к MusicBrainz — лимит ~1 rps.
static MB_LAST_REQUEST: Mutex<Option<Instant>> = Mutex::new(None);

/// Поддержать лимит MusicBrainz (иначе ответ — 503, и расширение пропадает).
fn mb_rate_limit() {
    let Ok(mut last) = MB_LAST_REQUEST.lock() else {
        return; // отравленный лок — лимит не критичен
    };
    if let Some(at) = *last {
        let elapsed = at.elapsed();
        if elapsed < MB_INTERVAL {
            std::thread::sleep(MB_INTERVAL - elapsed);
        }
    }
    *last = Some(Instant::now());
}

/// Запрос к MusicBrainz (ws/2, JSON). Любой сбой — `None`, поиск продолжается.
fn mb_get(path_and_query: &str, deadline: Instant) -> Option<Value> {
    let Some(timeout) = request_timeout(deadline, MB_TIMEOUT) else {
        return None;
    };
    mb_rate_limit();
    let url = format!("https://musicbrainz.org/ws/2/{path_and_query}");
    let response = crate::http::get(&url)
        .ua(USER_AGENT)
        .connect_timeout(3)
        .timeout(timeout.as_secs().max(1))
        .send()
        .ok()?;
    if response.status != 200 {
        debug!(status = response.status, "musicbrainz: не 200");
        return None;
    }
    serde_json::from_slice(&response.body).ok()
}

/// Текстовые варианты запроса из MusicBrainz: MB ищет по алиасам и отдаёт
/// канонические имена в нативном скрипте — «Aoi Eir» → «藍井エイル» и обратно.
fn musicbrainz_variants(query: &str, deadline: Instant) -> Vec<String> {
    let encoded = encode_query_component(query);
    let mut names = Vec::new();

    // Записи: «артист + название» в нативном скрипте + сами названия.
    if let Some(found) = mb_get(
        &format!("recording?query={encoded}&fmt=json&limit=5"),
        deadline,
    ) {
        names.extend(mb_names_from_json(&found));
    }

    // Артист: алиасы (Romaji ↔ Kanji/Cyrillic) из детального lookup.
    if let Some(found) = mb_get(
        &format!("artist?query={encoded}&fmt=json&limit=2"),
        deadline,
    ) {
        if let Some(id) = found["artists"][0]["id"].as_str() {
            if let Some(details) = mb_get(&format!("artist/{id}?inc=aliases&fmt=json"), deadline) {
                names.extend(mb_names_from_json(&details));
            }
        }
    }

    build_variants(query, names)
}

/// Имена из ответов MusicBrainz (fmt=json): поиск записей, поиск артистов и
/// lookup артиста с `inc=aliases` — три формы, поля совпадают по смыслу.
fn mb_names_from_json(value: &Value) -> Vec<String> {
    let mut names = Vec::new();
    if let Some(recordings) = value["recordings"].as_array() {
        for recording in recordings {
            let title = recording["title"].as_str().unwrap_or_default().trim();
            let artist = recording["artist-credit"]
                .as_array()
                .and_then(|credit| credit.first())
                .map(|credit| {
                    credit["artist"]["name"]
                        .as_str()
                        .or(credit["name"].as_str())
                        .unwrap_or_default()
                        .trim()
                        .to_string()
                });
            if let Some(artist) = artist.filter(|a| !a.is_empty()) {
                if !title.is_empty() {
                    names.push(format!("{artist} {title}"));
                }
                names.push(artist);
            }
            if !title.is_empty() {
                names.push(title.to_string());
            }
        }
    }
    if let Some(artists) = value["artists"].as_array() {
        for artist in artists {
            if let Some(name) = artist["name"].as_str() {
                names.push(name.trim().to_string());
            }
        }
    }
    if let Some(name) = value["name"].as_str() {
        // lookup артиста: каноническое имя
        names.push(name.trim().to_string());
    }
    if let Some(aliases) = value["aliases"].as_array() {
        for alias in aliases {
            if let Some(name) = alias["name"].as_str() {
                names.push(name.trim().to_string());
            }
        }
    }
    names
}

/// Отобрать варианты запроса: без повтора оригинала, без дубликатов,
/// нативный скрипт впереди (для Nyaa/трекеров он и нужен).
fn build_variants(original: &str, names: Vec<String>) -> Vec<String> {
    let original_key = normalize_query(original);
    let mut variants: Vec<String> = Vec::new();
    for name in names {
        let name = clean_outgoing_query(&name);
        if name.is_empty() || normalize_query(&name) == original_key {
            continue;
        }
        if !variants.contains(&name) {
            variants.push(name);
        }
    }
    variants.sort_by_key(|variant| std::cmp::Reverse(variant_score(variant)));
    variants.truncate(MB_VARIANTS);
    variants
}

/// Нативный скрипт ценнее, «артист + название» ценнее одиночного имени.
fn variant_score(variant: &str) -> usize {
    usize::from(has_native_script(variant)) * 2 + usize::from(variant.contains(' '))
}

// ===== Torznab (Prowlarr / Jackett): RuTracker и приватные трекеры =====

/// Настройки Torznab из окружения (временное решение до интеграции настроек):
/// `VGD_TORZNAB_URL` — адрес Torznab API (обычно заканчивается на `/api`),
/// `VGD_TORZNAB_KEY` — ключ; у Jackett ключ может быть уже внутри адреса.
pub fn torznab_from_env() -> Option<(String, String)> {
    let endpoint = std::env::var("VGD_TORZNAB_URL").ok()?;
    let endpoint = endpoint.trim().to_string();
    if endpoint.is_empty() {
        return None;
    }
    let key = std::env::var("VGD_TORZNAB_KEY")
        .unwrap_or_default()
        .trim()
        .to_string();
    Some((endpoint, key))
}

/// Все настроенные endpoint'ы Torznab (Prowlarr/Jackett): env
/// (`VGD_TORZNAB_URL`, полный override, тоже допускает список через
/// запятую/новую строку) → Settings (`torznab_url`/`torznab_api_key`).
pub fn torznab_sources() -> Vec<(String, String)> {
    if let Some((url, key)) = torznab_from_env() {
        return crate::settings::split_torznab_urls(&url, &key);
    }
    Settings::load().torznab_endpoints()
}

/// Включён ли необязательный DHT-fallback (Bitsearch) из настроек.
fn dht_fallback_enabled() -> bool {
    Settings::load().dht_fallback_enabled
}

/// Поиск на Torznab-индексаторе (Prowlarr/Jackett): сначала `t=music`,
/// при пустом ответе — фолбэк `t=search&cat=3000,3040` (3040 = Audio/Lossless).
/// Блокирующая часть вынесена в поток, чтобы не стопорить async-воркера.
pub async fn search_torznab(
    endpoint_url: &str,
    api_key: &str,
    query: &str,
) -> Result<Vec<TorrentCandidate>, P2pError> {
    if endpoint_url.trim().is_empty() {
        return Err(P2pError::InvalidInput("пустой адрес Torznab".into()));
    }
    let endpoint = endpoint_url.to_string();
    let key = api_key.to_string();
    let query = query.to_string();
    tokio::task::spawn_blocking(move || {
        Ok(search_torznab_blocking(
            &endpoint,
            &key,
            &query,
            TORZNAB_BUDGET,
        ))
    })
    .await
    .map_err(|e| P2pError::Other(format!("Torznab: поток поиска: {e}")))?
}

fn search_torznab_blocking(
    endpoint: &str,
    api_key: &str,
    query: &str,
    budget: Duration,
) -> Vec<TorrentCandidate> {
    let deadline = Instant::now() + budget;
    let fallback_indexer = crate::http::host(endpoint).to_string();
    let mut out = Vec::new();
    for url in torznab_urls(endpoint, api_key, query) {
        let Some(timeout) = request_timeout(deadline, TORZNAB_TIMEOUT) else {
            break;
        };
        match crate::http::get(&url)
            .ua(USER_AGENT)
            .connect_timeout(4)
            .timeout(timeout.as_secs().max(1))
            .send()
        {
            Ok(response) if response.status == 200 => {
                let body = response.text();
                let found = parse_torznab_xml(&body, &fallback_indexer);
                if !found.is_empty() {
                    out.extend(found);
                    break; // первый непустой вариант запроса достаточен
                }
            }
            Ok(response) => debug!(status = response.status, "torznab: не 200"),
            Err(e) => debug!(error = %e, "torznab недоступен"),
        }
    }
    out
}

/// Два варианта запроса: `t=music` и общий поиск по аудио-категориям.
/// Пустой ключ не добавляется — у Jackett ключ может быть внутри адреса.
fn torznab_urls(endpoint: &str, api_key: &str, query: &str) -> Vec<String> {
    let base = endpoint.trim().trim_end_matches('/');
    let separator = if base.contains('?') { '&' } else { '?' };
    let encoded = encode_query_component(query);
    let key = if api_key.trim().is_empty() {
        String::new()
    } else {
        format!("apikey={}&", encode_query_component(api_key.trim()))
    };
    vec![
        format!("{base}{separator}{key}t=music&q={encoded}"),
        format!("{base}{separator}{key}t=search&cat=3000,3040&q={encoded}"),
    ]
}

/// Разбор Torznab XML: `<item>` → [`TorrentCandidate`]. Мёртвые (0 сидов)
/// отфильтрованы. magnet — из `torznab:attr name="magneturl"`, `<enclosure>`
/// либо info_hash; размер — из `<size>`, атрибута `size` или `length`.
fn parse_torznab_xml(xml: &str, fallback_indexer: &str) -> Vec<TorrentCandidate> {
    let mut out = Vec::new();
    for item in xml_items(xml) {
        let Some(title) = xml_tag_text(item, "title").map(xml_text_value) else {
            continue;
        };
        if title.is_empty() {
            continue;
        }
        let mut magnet: Option<String> = None;
        let mut seeders: Option<i64> = None;
        let mut size: Option<u64> = None;
        let mut info_hash: Option<String> = None;
        let mut indexer: Option<String> = None;
        for tag in xml_tags(item, "attr") {
            let (Some(name), Some(value)) =
                (xml_attr_value(tag, "name"), xml_attr_value(tag, "value"))
            else {
                continue;
            };
            match name.to_ascii_lowercase().as_str() {
                "magneturl" | "magnet" => magnet = Some(value),
                "seeders" => seeders = value.parse().ok(),
                "peers" if seeders.is_none() => seeders = value.parse().ok(),
                "size" => size = value.parse().ok(),
                "infohash" | "info_hash" => info_hash = Some(value),
                "indexer" => indexer = Some(value),
                _ => {}
            }
        }
        // Нет атрибута сидов — индексатор не отдаёт: не считаем раздачу мёртвой.
        let seeders = seeders.unwrap_or(-1);
        if seeders == 0 {
            continue; // мёртвая раздача
        }
        if magnet.is_none() {
            if let Some(enclosure) = xml_tags(item, "enclosure").into_iter().next() {
                if let Some(url) = xml_attr_value(enclosure, "url") {
                    if url
                        .trim_start()
                        .get(..7)
                        .is_some_and(|s| s.eq_ignore_ascii_case("magnet:"))
                    {
                        magnet = Some(url);
                    }
                }
            }
        }
        if magnet.is_none() {
            if let Some(hash) = info_hash
                .as_deref()
                .map(|h| h.trim().to_ascii_lowercase())
                .filter(|h| valid_info_hash(h))
            {
                magnet = Some(magnet_for(&hash, &title));
            }
        }
        let Some(magnet) = magnet else {
            continue; // без magnet докачка невозможна
        };
        let size = size
            .or_else(|| {
                xml_tag_text(item, "size").and_then(|s| xml_text_value(s).trim().parse().ok())
            })
            .or_else(|| {
                xml_tags(item, "enclosure")
                    .into_iter()
                    .next()
                    .and_then(|tag| xml_attr_value(tag, "length"))
                    .and_then(|length| length.parse().ok())
            })
            .unwrap_or(0);
        // <link> не-magnet — прямая .torrent-ссылка (Prowlarr/Jackett отдаст
        // байты приватного трекера со своими куками).
        let torrent_url = xml_tag_text(item, "link")
            .map(|s| xml_text_value(s))
            .filter(|link| link.starts_with("https://") || link.starts_with("http://"));
        let indexer = indexer
            .or_else(|| {
                xml_tag_text(item, "jackettindexer").map(|s| xml_text_value(s).trim().to_string())
            })
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| fallback_indexer.to_string());
        let pub_date = xml_tag_text(item, "pubdate").map(|s| xml_text_value(s));
        out.push(TorrentCandidate {
            name: title,
            magnet,
            torrent_url,
            seeders,
            size,
            indexer,
            pub_date,
        });
    }
    out
}

// ===== DHT-fallback: Bitsearch =====

/// DHT-индекс Bitsearch — необязательный fallback, когда настроенные
/// индексаторы и Nyaa/apibay ничего не дали. Кап на запрос 4 секунды,
/// любая ошибка (403, капча, разметка изменилась) — тихо «пусто».
const BITSEARCH_URL: &str = "https://bitsearch.to";
const BITSEARCH_TIMEOUT: Duration = Duration::from_secs(4);

fn search_bitsearch(query: &str, deadline: Instant) -> Vec<TrackerHit> {
    let Some(timeout) = request_timeout(deadline, BITSEARCH_TIMEOUT) else {
        return vec![];
    };
    let url = format!("{BITSEARCH_URL}/search?q={}", encode_query_component(query));
    let Ok(response) = crate::http::get(&url)
        .ua(USER_AGENT)
        .connect_timeout(3)
        .timeout(timeout.as_secs().max(1))
        .send()
    else {
        debug!("bitsearch недоступен — fallback пропущен");
        return vec![];
    };
    if response.status != 200 {
        debug!(
            status = response.status,
            "bitsearch: не 200 — fallback пропущен"
        );
        return vec![];
    }
    parse_bitsearch_magnets(&response.text())
}

/// magnet-ссылки из HTML-страницы (или JSON) DHT-индекса: `magnet:?xt=…&dn=…`
/// в атрибутах href. Сидов и размер индекс не отдаёт — 0; дедупликация,
/// ранжирование и отсев мёртвых раздач общие (`search_trackers`).
fn parse_bitsearch_magnets(html: &str) -> Vec<TrackerHit> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(rel) = html[from..].find("magnet:?") {
        let start = from + rel;
        let rest = &html[start..];
        let end = rest
            .find(|c: char| c == '"' || c == '\'' || c == '<' || c == '>' || c.is_whitespace())
            .unwrap_or(rest.len());
        from = start + end;
        let magnet = &rest[..end];
        // Валидация общая: xt → info_hash, название из dn.
        let Some(hash) = super::magnet_param(magnet, "xt")
            .and_then(|xt| xt.rsplit(':').next().map(str::to_string))
            .map(|h| h.to_ascii_lowercase())
            .filter(|h| valid_info_hash(h))
        else {
            continue;
        };
        let name = super::magnet_param(magnet, "dn").unwrap_or_else(|| hash.clone());
        if name.trim().is_empty() {
            continue;
        }
        out.push(TrackerHit {
            name: name.trim().to_string(),
            magnet: magnet_for(&hash, &name.trim()),
            torrent_url: None,
            seeders: 0,
            size: 0,
        });
    }
    out
}

// ===== Проверка endpoint'а Torznab (кнопка «проверить» в настройках) =====

/// Проверить endpoint'ы Torznab запросом `t=caps` (короткий таймаут).
/// `url` — один адрес или список через запятую/новую строку; ок — краткое
/// описание («название, категорий N») по каждому, иначе Err с короткой
/// причиной без секретов. Долго — вызывать вне UI-нити.
pub fn torznab_check_caps(endpoint_url: &str, api_key: &str) -> Result<String, P2pError> {
    const CHECK_TIMEOUT: Duration = Duration::from_secs(8);
    let endpoints = crate::settings::split_torznab_urls(endpoint_url, api_key);
    if endpoints.is_empty() {
        return Err(P2pError::InvalidInput("пустой адрес Torznab".into()));
    }
    let mut ok = Vec::new();
    let mut bad = Vec::new();
    for (endpoint, key) in endpoints {
        match torznab_caps_once(&endpoint, &key, CHECK_TIMEOUT) {
            Ok(text) => ok.push(text),
            Err(text) => bad.push(text),
        }
    }
    if ok.is_empty() {
        return Err(P2pError::Other(bad.join("; ")));
    }
    let mut out = ok;
    if !bad.is_empty() {
        out.push(format!("не отвечает: {}", bad.join("; ")));
    }
    Ok(out.join("; "))
}

/// Один endpoint: `t=caps`, разбор `<server title=…>` и числа категорий.
fn torznab_caps_once(endpoint: &str, api_key: &str, timeout: Duration) -> Result<String, String> {
    let base = endpoint.trim().trim_end_matches('/');
    let separator = if base.contains('?') { '&' } else { '?' };
    let key = if api_key.trim().is_empty() {
        String::new()
    } else {
        format!("apikey={}&", encode_query_component(api_key.trim()))
    };
    let url = format!("{base}{separator}{key}t=caps");
    let host = crate::http::host(endpoint).to_string();
    let response = crate::http::get(&url)
        .ua(USER_AGENT)
        .connect_timeout(4)
        .timeout(timeout.as_secs().max(1))
        .send()
        .map_err(|e| format!("{host}: нет ответа ({e})"))?;
    if response.status != 200 {
        return Err(format!("{host}: HTTP {}", response.status));
    }
    let body = response.text();
    caps_summary(&body, &host).ok_or_else(|| format!("{host}: это не ответ Torznab (t=caps)"))
}

/// Краткое описание из XML `t=caps`: title/version у `<server …>` и число
/// категорий. HTML-страница капчи или JSON-ошибки дают `None`.
fn caps_summary(xml: &str, host: &str) -> Option<String> {
    let tag = xml_tags(xml, "server").into_iter().next()?;
    if !tag.starts_with("</") {
        let title = xml_attr_value(&tag, "title").filter(|t| !t.trim().is_empty());
        let version = xml_attr_value(&tag, "version").filter(|v| !v.trim().is_empty());
        let categories = xml_tags(xml, "category")
            .iter()
            .filter(|t| !t.starts_with("</"))
            .count();
        let what = match (title, version) {
            (Some(title), Some(version)) => format!("{title} {version}"),
            (Some(title), None) => title,
            (None, Some(version)) => version,
            (None, None) => host.to_string(),
        };
        return Some(format!("{what}, категорий {categories}"));
    }
    None
}

// ===== Нормализация запросов (CJK / кириллица / полноширинные символы) =====

/// Свернуть полноширинные символы (японские вводы дают `ＦＬＡＣ`, `　`).
fn fold_char(c: char) -> char {
    match c {
        '\u{3000}' => ' ', // идеографический пробел
        '\u{FF01}'..='\u{FF5E}' => {
            // полноширинный ASCII → обычный ASCII
            char::from_u32(c as u32 - 0xFEE0).unwrap_or(c)
        }
        other => other,
    }
}

/// Запрос для отправки индексаторам: полноширинные → ASCII, пробелы свёрнуты.
/// Регистр и пунктуация сохраняются — поиск трекеров по словам не меняется.
pub(crate) fn clean_outgoing_query(value: &str) -> String {
    let folded: String = value.chars().map(fold_char).collect();
    folded.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Ключ сравнения запросов/вариантов: полноширинные → ASCII, нижний регистр,
/// пунктуация → пробел, пробелы свёрнуты. CJK и кириллица сохраняются.
pub(crate) fn normalize_query(value: &str) -> String {
    let folded: String = value.chars().map(fold_char).collect();
    let mut out = String::with_capacity(folded.len());
    for c in folded.chars() {
        if c.is_whitespace() {
            out.push(' ');
        } else if c.is_alphanumeric() {
            out.extend(c.to_lowercase());
        } else {
            out.push(' ');
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Японский текст: кана и CJK-иероглифы.
fn has_cjk(value: &str) -> bool {
    value.chars().any(|c| {
        matches!(
            c,
            '\u{3040}'..='\u{30FF}' // хирагана + катакана
                | '\u{31F0}'..='\u{31FF}' // катаканские расширения
                | '\u{3400}'..='\u{4DBF}' // CJK, расширение A
                | '\u{4E00}'..='\u{9FFF}' // CJK, базовый блок
                | '\u{F900}'..='\u{FAFF}' // CJK-совместимые иероглифы
                | '\u{FF66}'..='\u{FF9F}' // полуширинная катакана
        )
    })
}

/// Кириллица.
fn has_cyrillic(value: &str) -> bool {
    value.chars().any(|c| matches!(c, '\u{0400}'..='\u{04FF}'))
}

/// «Нативный скрипт» — японский или русский: триггер расширения запроса.
fn has_native_script(value: &str) -> bool {
    has_cjk(value) || has_cyrillic(value)
}

// ===== Мини-парсер XML (RSS Nyaa / Torznab) без внешних крейтов =====

/// Все `<item>…</item>` — тексты между открывающим и закрывающим тегами.
fn xml_items(xml: &str) -> Vec<&str> {
    let mut items = Vec::new();
    let mut from = 0;
    while let Some(rel) = xml[from..].find("<item") {
        let open_start = from + rel;
        let Some(gt_rel) = xml[open_start..].find('>') else {
            break;
        };
        let body_start = open_start + gt_rel + 1;
        let Some(close_rel) = xml[body_start..].find("</item") else {
            break;
        };
        let body_end = body_start + close_rel;
        items.push(&xml[body_start..body_end]);
        from = body_end;
    }
    items
}

/// Все теги с локальным именем `local` (namespace отрезается:
/// `<nyaa:infoHash>`, `<torznab:attr …/>`), вместе с угловыми скобками.
fn xml_tags<'a>(xml: &'a str, local: &str) -> Vec<&'a str> {
    let mut tags = Vec::new();
    let mut from = 0;
    while let Some(rel) = xml[from..].find('<') {
        let start = from + rel;
        let Some(end_rel) = xml[start..].find('>') else {
            break;
        };
        let end = start + end_rel;
        let tag = &xml[start..=end];
        if tag_name(tag)
            .rsplit(':')
            .next()
            .is_some_and(|name| name.eq_ignore_ascii_case(local))
        {
            tags.push(tag);
        }
        from = end + 1;
    }
    tags
}

/// Имя тега до namespace/атрибутов: `<torznab:attr name="x"/>` → `torznab:attr`,
/// закрывающий `</nyaa:seeders>` → `nyaa:seeders`.
fn tag_name(tag: &str) -> &str {
    let Some(inner) = tag.strip_prefix('<').and_then(|t| t.strip_suffix('>')) else {
        return "";
    };
    // Закрывающий тег начинается с '/', самозакрывающийся заканчивается им:
    // у закрывающего срезаем ведущий, у открывающего отсекаем по хвосту.
    let inner = inner.strip_prefix('/').unwrap_or(inner);
    let end = inner
        .find(|c: char| c.is_whitespace() || c == '/')
        .unwrap_or(inner.len());
    &inner[..end]
}

/// Внутренний текст первого тега с локальным именем `local`:
/// `<nyaa:size>1.2 GiB</nyaa:size>` → `1.2 GiB`.
fn xml_tag_text<'a>(xml: &'a str, local: &str) -> Option<&'a str> {
    let open = xml_tags(xml, local).into_iter().next()?;
    if open.ends_with("/>") {
        return Some("");
    }
    let inner_start = xml.find(open)? + open.len();
    let mut from = inner_start;
    while let Some(rel) = xml[from..].find("</") {
        let close_start = from + rel;
        let Some(end_rel) = xml[close_start..].find('>') else {
            break;
        };
        let close = &xml[close_start..close_start + end_rel + 1];
        if tag_name(close)
            .rsplit(':')
            .next()
            .is_some_and(|name| name.eq_ignore_ascii_case(local))
        {
            return Some(&xml[inner_start..close_start]);
        }
        from = close_start + end_rel + 1;
    }
    None
}

/// Значение атрибута в строке тега: `<enclosure url="magnet:…">` → url.
fn xml_attr_value(tag: &str, name: &str) -> Option<String> {
    for quote in ['"', '\''] {
        let pattern = format!("{name}={quote}");
        if let Some(rel) = tag.find(&pattern) {
            let rest = &tag[rel + pattern.len()..];
            let end = rest.find(quote)?;
            return Some(xml_unescape(&rest[..end]));
        }
    }
    None
}

/// Текст тега: CDATA-обёртка срезается, entities разворачиваются.
fn xml_text_value(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("<![CDATA[") {
        if let Some(end) = rest.find("]]>") {
            return rest[..end].to_string();
        }
    }
    xml_unescape(trimmed)
}

/// Развернуть `&amp;`, `&#39;`, `&#x27;` и другие XML entities.
fn xml_unescape(value: &str) -> String {
    if !value.contains('&') {
        return value.to_string();
    }
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(rel) = rest.find('&') {
        out.push_str(&rest[..rel]);
        let tail = &rest[rel..];
        match tail.find(';') {
            Some(end) if end <= 10 && end >= 2 => {
                let entity = &tail[..=end];
                match decode_entity(entity) {
                    Some(decoded) => out.push(decoded),
                    None => out.push_str(entity),
                }
                rest = &tail[end + 1..];
            }
            _ => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Одна entity (`&amp;`, числовая) → символ; неизвестная — `None`.
fn decode_entity(entity: &str) -> Option<char> {
    let named = match entity {
        "&amp;" => Some('&'),
        "&lt;" => Some('<'),
        "&gt;" => Some('>'),
        "&quot;" => Some('"'),
        "&apos;" => Some('\''),
        "&#39;" => Some('\''),
        _ => None,
    };
    if named.is_some() {
        return named;
    }
    let number = entity.strip_prefix("&#")?.strip_suffix(';')?;
    let code = if let Some(hex) = number
        .strip_prefix('x')
        .or_else(|| number.strip_prefix('X'))
    {
        u32::from_str_radix(hex, 16).ok()?
    } else {
        number.parse::<u32>().ok()?
    };
    char::from_u32(code)
}

/// URL-кодирование компонента запроса (пробел → `%20`, кириллица → UTF-8 %).
pub(crate) fn encode_query_component(value: &str) -> String {
    let mut out = String::new();
    for byte in value.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*byte as char)
            }
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

/// Выбрать файл трека из списка файлов раздачи по названию запроса.
/// FLAC только: без потерь P2P не имеет смысла, сервисы дают сжатое сами.
pub fn pick_track_file(query: &SearchQuery, files: &[super::TorrentFile]) -> Option<usize> {
    let norm = |s: &str| {
        s.to_lowercase()
            .chars()
            .filter(|c| c.is_alphanumeric() || *c == ' ')
            .collect::<String>()
    };
    let artist = norm(&query.artist);
    let title = norm(&query.title);
    let mut best: Option<(usize, usize, u64)> = None; // (индекс, score, размер)
    for f in files {
        let name = f
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let name = norm(&name);
        let is_flac = f
            .path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("flac"));
        if !is_flac || f.size == 0 {
            continue;
        }
        let artist_ok = !artist.is_empty() && name.contains(&artist);
        let title_ok = !title.is_empty() && name.contains(&title);
        // Название трека важнее артиста: раздача уже найдена по нему.
        let score = title_ok as usize * 2 + artist_ok as usize;
        if score == 0 {
            continue;
        }
        // Не обложка и не лог/плейлист.
        if name.contains("cover") || name.contains("scan") || name.contains("cue") {
            continue;
        }
        let smaller_is_better = f.size;
        if best.is_none()
            || score > best.unwrap().1
            || (score == best.unwrap().1 && smaller_is_better < best.unwrap().2)
        {
            best = Some((f.index, score, f.size));
        }
    }
    best.map(|(index, _, _)| index)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn file(index: usize, name: &str, size: u64) -> super::super::TorrentFile {
        super::super::TorrentFile {
            index,
            path: PathBuf::from(name),
            size,
            absolute_path: PathBuf::from(name),
        }
    }

    /// Формат — как у живого RSS Nyaa (категория 2_1, CDATA в description).
    const NYAA_RSS_SAMPLE: &str = r#"<rss xmlns:nyaa="https://nyaa.si/xmlns/nyaa" version="2.0">
<channel><title>Nyaa - Audio - Lossless</title>
<item>
    <title>[JMAX] 藍井エイル - MEMORIA [FLAC 48kHz/24bit]</title>
    <link>https://nyaa.si/download/1.torrent</link>
    <pubDate>Wed, 01 Dec 2021 00:00:00 -0000</pubDate>
    <nyaa:seeders>15</nyaa:seeders>
    <nyaa:leechers>2</nyaa:leechers>
    <nyaa:infoHash>0123456789ABCDEF0123456789ABCDEF01234567</nyaa:infoHash>
    <nyaa:categoryId>2_1</nyaa:categoryId>
    <nyaa:category>Audio - Lossless</nyaa:category>
    <nyaa:size>1.2 GiB</nyaa:size>
    <description><![CDATA[<a href="https://nyaa.si/view/1">#1 | 藍井エイル - MEMORIA</a> | 1.2 GiB]]></description>
</item>
<item>
    <title>[Wave] Artist - Album [WAV]</title>
    <nyaa:seeders>40</nyaa:seeders>
    <nyaa:infoHash>89ABCDEF0123456789ABCDEF0123456789ABCDEF</nyaa:infoHash>
    <nyaa:size>500 MiB</nyaa:size>
</item>
<item>
    <title>[Dead] Release - FLAC</title>
    <nyaa:seeders>0</nyaa:seeders>
    <nyaa:infoHash>FEDCBA9876543210FEDCBA9876543210FEDCBA98</nyaa:infoHash>
    <nyaa:size>300 MiB</nyaa:size>
</item>
</channel></rss>"#;

    /// Формат — как у Prowlarr/Jackett: torznab:attr, enclosure, CDATA.
    const TORZNAB_RSS_SAMPLE: &str = r#"<rss version="2.0" xmlns:torznab="http://torznab.com/schemas/2015/feed">
<channel><title>Prowlarr</title>
<item>
    <title><![CDATA[Мельница - Дорога сна (FLAC) [RuTracker]]]></title>
    <pubDate>Tue, 01 Dec 2020 00:00:00 +0300</pubDate>
    <size>538217123</size>
    <torznab:attr name="magneturl" value="magnet:?xt=urn:btih:AAAA1111AAAA1111AAAA1111AAAA1111AAAA1111&amp;dn=test"/>
    <torznab:attr name="seeders" value="7"/>
    <torznab:attr name="infohash" value="AAAA1111AAAA1111AAAA1111AAAA1111AAAA1111"/>
</item>
<item>
    <title>Fallback Enclosure FLAC</title>
    <enclosure url="magnet:?xt=urn:btih:BBBB2222BBBB2222BBBB2222BBBB2222BBBB2222" length="1000" type="application/x-bittorrent+x-magnet"/>
    <torznab:attr name="seeders" value="2"/>
</item>
<item>
    <title>Dead FLAC release</title>
    <torznab:attr name="magneturl" value="magnet:?xt=urn:btih:CCCC3333CCCC3333CCCC3333CCCC3333CCCC3333"/>
    <torznab:attr name="seeders" value="0"/>
</item>
</channel></rss>"#;

    #[test]
    fn encodes_query_component() {
        assert_eq!(
            encode_query_component("daft punk one more time"),
            "daft%20punk%20one%20more%20time"
        );
        assert_eq!(encode_query_component("ä ö"), "%C3%A4%20%C3%B6");
    }

    #[test]
    fn parses_nyaa_rss_and_builds_magnet() {
        let hits = parse_nyaa_rss(NYAA_RSS_SAMPLE);
        assert_eq!(hits.len(), 2, "мёртвый (0 сидов) отфильтрован: {hits:?}");
        // lossless впереди, внутри — живее сиды
        assert!(hits[0].name.contains("WAV"), "{:?}", hits[0].name);
        assert_eq!(hits[0].seeders, 40);
        assert_eq!(hits[0].size, 524_288_000, "500 MiB");
        assert!(hits[1].name.contains("FLAC"), "{:?}", hits[1].name);
        // magnet: info_hash + dn + публичные трекеры
        let magnet = &hits[1].magnet;
        assert!(
            magnet.starts_with("magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567"),
            "{magnet}"
        );
        assert!(magnet.contains("&dn="), "{magnet}");
        assert!(magnet.contains("tracker.opentrackr.org"), "{magnet}");
        assert_eq!(hits[1].size, 1_288_490_188, "1.2 GiB");
        assert!(matches!(
            hits[1].to_locator(),
            super::super::SourceLocator::Torrent { .. }
        ));
    }

    #[test]
    fn parses_torznab_attrs() {
        let candidates = parse_torznab_xml(TORZNAB_RSS_SAMPLE, "Prowlarr");
        assert_eq!(
            candidates.len(),
            2,
            "мёртвый (0 сидов) отфильтрован: {candidates:?}"
        );
        let first = &candidates[0];
        // CDATA в названии развернут, magneturl-атрибут — источник magnet
        assert!(first.name.contains("Мельница"), "{}", first.name);
        assert_eq!(first.seeders, 7);
        assert_eq!(first.size, 538_217_123);
        assert_eq!(first.indexer, "Prowlarr");
        assert_eq!(
            first.pub_date.as_deref(),
            Some("Tue, 01 Dec 2020 00:00:00 +0300")
        );
        assert!(
            first
                .magnet
                .starts_with("magnet:?xt=urn:btih:AAAA1111AAAA1111AAAA1111AAAA1111AAAA1111"),
            "{}",
            first.magnet
        );
        assert!(first.magnet.contains("&dn=test"), "{}", first.magnet);
        // второй: magnet из <enclosure>, размер из length
        let second = &candidates[1];
        assert_eq!(second.seeders, 2);
        assert!(
            second
                .magnet
                .starts_with("magnet:?xt=urn:btih:BBBB2222BBBB2222BBBB2222BBBB2222BBBB2222"),
            "{}",
            second.magnet
        );
        assert_eq!(second.size, 1_000);
        assert!(matches!(
            second.to_locator(),
            super::super::SourceLocator::Torrent { .. }
        ));
    }

    #[test]
    fn torznab_urls_music_then_search() {
        let urls = torznab_urls("http://127.0.0.1:9117/api", "KEY", "daft punk");
        assert_eq!(urls.len(), 2);
        assert!(urls[0].contains("t=music&q=daft%20punk"), "{}", urls[0]);
        assert!(urls[0].contains("apikey=KEY"), "{}", urls[0]);
        assert!(
            urls[1].contains("t=search&cat=3000,3040&q=daft%20punk"),
            "{}",
            urls[1]
        );
        // endpoint с query-строкой: параметры добавляются через &
        let urls = torznab_urls("http://x/api?extra=1", "", "q");
        assert!(urls[0].starts_with("http://x/api?extra=1&"), "{}", urls[0]);
        assert!(!urls[0].contains("apikey"), "пустой ключ не добавляется");
    }

    #[test]
    fn normalizes_cjk_and_cyrillic_queries() {
        // полноширинные латиница/цифры и идеографический пробел → ASCII
        assert_eq!(normalize_query("ＡＯＩ　ＥＩＲ"), "aoi eir");
        assert_eq!(clean_outgoing_query("ＡＯＩ　ＥＩＲ"), "AOI EIR");
        // кириллица сохраняется, пунктуация выпадает
        assert_eq!(
            normalize_query("Мельница — Дорога сна"),
            "мельница дорога сна"
        );
        assert_eq!(normalize_query("Don't Stop"), "don t stop");
        // пробелы схлопываются
        assert_eq!(normalize_query("  a   b  "), "a b");
        assert_eq!(clean_outgoing_query("  a   b  "), "a b");
        assert_eq!(
            clean_outgoing_query("Daft Punk - Discovery"),
            "Daft Punk - Discovery"
        );
    }

    #[test]
    fn detects_native_scripts() {
        assert!(has_cjk("藍井エイル"));
        assert!(has_cjk("MEMORIA 藍井エイル"));
        assert!(!has_cjk("Aoi Eir"));
        assert!(has_cyrillic("Мельница"));
        assert!(!has_cyrillic("Aoi Eir"));
        assert!(has_native_script("藍井エイル"));
        assert!(has_native_script("Мельница"));
        assert!(!has_native_script("Aoi Eir - MEMORIA"));
    }

    #[test]
    fn musicbrainz_json_expands_query() {
        let recording = serde_json::json!({
            "recordings": [{
                "title": "MEMORIA",
                "artist-credit": [
                    {"name": "Aoi Eir", "artist": {"name": "藍井エイル"}}
                ]
            }]
        });
        let artist = serde_json::json!({
            "name": "藍井エイル",
            "aliases": [{"name": "Aoi Eir", "locale": "ja-Latn"}]
        });
        let mut names = mb_names_from_json(&recording);
        names.extend(mb_names_from_json(&artist));
        let variants = build_variants("aoi eir memoria", names);
        assert!(!variants.is_empty(), "{variants:?}");
        // оригинал не повторяется
        assert!(
            !variants
                .iter()
                .any(|v| normalize_query(v) == "aoi eir memoria"),
            "{variants:?}"
        );
        // нативный скрипт впереди
        assert_eq!(variants[0], "藍井エイル MEMORIA", "{variants:?}");
        assert!(variants.contains(&"藍井エイル".to_string()), "{variants:?}");
        assert!(variants.contains(&"Aoi Eir".to_string()), "{variants:?}");
    }

    #[test]
    fn parses_size_texts() {
        assert_eq!(parse_size_text("1.2 GiB"), 1_288_490_188);
        assert_eq!(parse_size_text("500 MiB"), 524_288_000);
        assert_eq!(parse_size_text("4.0 GiB"), 4_294_967_296);
        assert_eq!(parse_size_text("456 B"), 456);
        assert_eq!(parse_size_text("123"), 123);
        assert_eq!(parse_size_text(""), 0);
    }

    #[test]
    fn magnet_from_apibay_hit() {
        let hit = TrackerHit {
            name: "Daft Punk - Discovery".into(),
            magnet: "magnet:?xt=urn:btih:495A6CA4060815F2E8C7A5FEFFE4557FA4962787".into(),
            torrent_url: None,
            seeders: 12,
            size: 300_000_000,
        };
        assert!(hit.magnet.starts_with("magnet:?xt=urn:btih:"));
        assert!(matches!(
            hit.to_locator(),
            super::super::SourceLocator::Torrent { .. }
        ));
    }

    #[test]
    fn picks_flac_matching_title() {
        let q = SearchQuery {
            artist: "Daft Punk".into(),
            title: "One More Time".into(),
            album: None,
            duration: None,
            limit: 4,
        };
        let files = vec![
            file(0, "cover.jpg", 100),
            file(1, "01 - One More Time.flac", 40_000_000),
            file(2, "02 - Aerodynamic.flac", 30_000_000),
        ];
        assert_eq!(pick_track_file(&q, &files), Some(1));
    }

    #[test]
    fn prefers_title_plus_artist_over_title_only() {
        let q = SearchQuery {
            artist: "Daft Punk".into(),
            title: "Face To Face".into(),
            album: None,
            duration: None,
            limit: 4,
        };
        let files = vec![
            file(0, "Face To Face.flac", 40_000_000),
            file(1, "Daft Punk - Face To Face.flac", 41_000_000),
        ];
        assert_eq!(pick_track_file(&q, &files), Some(1));
    }

    #[test]
    fn skips_covers_and_cues() {
        let q = SearchQuery {
            artist: "X".into(),
            title: "X".into(),
            album: None,
            duration: None,
            limit: 4,
        };
        let files = vec![
            file(0, "cover X.flac", 100),
            file(1, "cue X.flac", 100),
            file(2, "X.flac", 100),
        ];
        assert_eq!(pick_track_file(&q, &files), Some(2));
    }

    #[tokio::test]
    async fn torznab_empty_endpoint_is_error() {
        assert!(search_torznab("  ", "k", "q").await.is_err());
    }

    #[tokio::test]
    async fn torznab_unreachable_returns_empty() {
        // 127.0.0.1:1 — соединение отбивается мгновенно, сеть не нужна
        let found = search_torznab("http://127.0.0.1:1/api", "", "daft punk")
            .await
            .expect("сбой источника — это пусто, а не ошибка");
        assert!(found.is_empty());
    }

    // ---------- env и settings: сериализуем, чтобы тесты не гоняли env ----------
    static ENV_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn env_overrides_settings_for_torznab_sources() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // Сохранить и восстановить переменные — в тестах они глобальные.
        let saved_url = std::env::var("VGD_TORZNAB_URL").ok();
        let saved_key = std::env::var("VGD_TORZNAB_KEY").ok();
        std::env::set_var(
            "VGD_TORZNAB_URL",
            "http://env-a/api/v1/search, http://env-b/api\n",
        );
        std::env::set_var("VGD_TORZNAB_KEY", " ENVKEY ");
        let sources = torznab_sources();
        match (&saved_url, &saved_key) {
            (Some(u), Some(k)) => {
                std::env::set_var("VGD_TORZNAB_URL", u);
                std::env::set_var("VGD_TORZNAB_KEY", k);
            }
            (Some(u), None) => {
                std::env::set_var("VGD_TORZNAB_URL", u);
                std::env::remove_var("VGD_TORZNAB_KEY");
            }
            (None, Some(k)) => {
                std::env::remove_var("VGD_TORZNAB_URL");
                std::env::set_var("VGD_TORZNAB_KEY", k);
            }
            (None, None) => {
                std::env::remove_var("VGD_TORZNAB_URL");
                std::env::remove_var("VGD_TORZNAB_KEY");
            }
        }
        // env полностью переопределяет Settings и допускает multi endpoints.
        assert_eq!(
            sources,
            vec![
                ("http://env-a/api/v1/search".into(), "ENVKEY".into()),
                ("http://env-b/api".into(), "ENVKEY".into()),
            ]
        );
    }

    #[test]
    fn empty_env_falls_back_to_settings_endpoints() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let saved_url = std::env::var("VGD_TORZNAB_URL").ok();
        std::env::remove_var("VGD_TORZNAB_URL");
        // Пустое значение env — тоже «не задано»:.Settings остаются источником.
        std::env::set_var("VGD_TORZNAB_URL", "   ");
        let s = Settings {
            torznab_url: "http://cfg/api".into(),
            torznab_api_key: "CFG".into(),
            ..Settings::default()
        };
        assert_eq!(
            s.torznab_endpoints(),
            vec![("http://cfg/api".into(), "CFG".into())]
        );
        if let Some(u) = saved_url {
            std::env::set_var("VGD_TORZNAB_URL", u);
        } else {
            std::env::remove_var("VGD_TORZNAB_URL");
        }
    }

    #[test]
    fn parses_bitsearch_magnets() {
        let html = r#"<html><body>
<div class="result"><a href="magnet:?xt=urn:btih:0123456789ABCDEF0123456789ABCDEF01234567&dn=Artist%20-%20Album%20%5BFLAC%5D" class="magnet">magnet</a></div>
<a href="magnet:?xt=urn:btih:89abcdef0123456789abcdef0123456789abcdef&dn=%D0%9C%D0%B5%D0%BB%D1%8C%D0%BD%D0%B8%D1%86%D0%B0">dl</a>
<a href="magnet:?xt=urn:btih:notahash&dn=Broken">skip</a>
<a href="https://bitsearch.to/torrent/1">page</a>
</body></html>"#;
        let hits = parse_bitsearch_magnets(html);
        assert_eq!(hits.len(), 2, "битый info_hash пропущен: {hits:?}");
        assert!(hits[0].name.contains("[FLAC]"), "{}", hits[0].name);
        assert!(
            hits[0]
                .magnet
                .starts_with("magnet:?xt=urn:btih:0123456789abcdef"),
            "{}",
            hits[0].magnet
        );
        assert!(hits[0].magnet.contains("&dn="), "{}", hits[0].magnet);
        assert_eq!(hits[1].name, "Мельница", "{}", hits[1].name);
        // Дубликаты внутри ответа — работа общего dedupe в `search_trackers`
        // (по info_hash), сам парсер их не фильтрует.
        let with_dup = format!("{html}{html}");
        assert_eq!(parse_bitsearch_magnets(&with_dup).len(), 4);
    }

    #[test]
    fn bitsearch_parser_silent_on_junk() {
        // капча/HTML/JSON/пусто — всегда «пусто», не паника
        assert!(parse_bitsearch_magnets("").is_empty());
        assert!(parse_bitsearch_magnets("insert_captcha_token").is_empty());
        assert!(parse_bitsearch_magnets(r#"{"error":"blocked"}"#).is_empty());
        assert!(parse_bitsearch_magnets("magnet:?xt=urn:btih:short").is_empty());
        // magnet без названия — хэш в качестве названия, не потеря
        let hits = parse_bitsearch_magnets(
            r#"<a href="magnet:?xt=urn:btih:0123456789ABCDEF0123456789ABCDEF01234567">"#,
        );
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].name, "0123456789abcdef0123456789abcdef01234567");
    }

    /// Локальный HTTP-сервер, отвечающий готовым телом на `accepts` запросов.
    fn serve_one(
        body: &str,
        status: &str,
        accepts: usize,
    ) -> (String, std::thread::JoinHandle<()>) {
        use std::io::{BufRead, BufReader, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = format!("http://{}", l.local_addr().unwrap());
        let body = body.to_string();
        let head = format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        let h = std::thread::spawn(move || {
            for _ in 0..accepts {
                let Ok((mut s, _)) = l.accept() else { break };
                let mut r = BufReader::new(s.try_clone().unwrap());
                let mut line = String::new();
                loop {
                    line.clear();
                    if r.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                        break;
                    }
                }
                // Тело у GET нет — не ждём EOF, отвечаем сразу (иначе клиент висит).
                let _ = s.write_all(head.as_bytes());
                let _ = s.write_all(body.as_bytes());
            }
        });
        (addr, h)
    }

    const CAPS_XML: &str = r#"<?xml version="1.0"?>
<caps>
    <server version="2.0" title="Prowlarr"/>
    <limits max="100" default="100"/>
    <categories>
        <category id="3000" name="Audio"><subcat id="3040" name="Audio/Lossless"/></category>
        <category id="5000" name="TV"/>
    </categories>
</caps>"#;

    #[test]
    fn torznab_check_caps_reports_server_and_categories() {
        let (addr, h) = serve_one(CAPS_XML, "200 OK", 3);
        let result = torznab_check_caps(&addr, "KEY");
        let text = result.expect("валидный caps XML");
        assert!(text.contains("Prowlarr"), "{text}");
        assert!(text.contains("категорий 2"), "{text}");
        // два подключённых endpoint'а — два сообщения через «; »
        let list = format!("{addr}\n{addr}");
        let text = torznab_check_caps(&list, "KEY").expect("оба endpoint'а живы");
        assert_eq!(text.matches("Prowlarr").count(), 2, "{text}");
        h.join().unwrap();
    }

    #[test]
    fn torznab_check_caps_errors_are_brief() {
        // HTML-страница капчи — не Torznab XML
        let (addr, h) = serve_one("<html><body>captcha</body></html>", "200 OK", 1);
        let err = torznab_check_caps(&addr, "KEY")
            .expect_err("капча не caps")
            .to_string();
        h.join().unwrap();
        assert!(err.contains("не ответ Torznab"), "{err}");
        // пустой адрес
        assert!(torznab_check_caps("   ", "k").is_err());
        // недоступный endpoint
        let err = torznab_check_caps("http://127.0.0.1:1/api", "k")
            .expect_err("нет ответа")
            .to_string();
        assert!(err.contains("нет ответа") || err.contains("HTTP"), "{err}");
    }

    #[tokio::test]
    #[ignore = "живой запрос к apibay"]
    async fn live_apibay_daft_punk() {
        let hits = search_trackers("daft punk one more time", Duration::from_secs(20))
            .expect("apibay доступен");
        assert!(!hits.is_empty(), "apibay должен найти хотя бы одну раздачу");
        assert!(hits[0].seeders > 0);
        assert!(hits[0].magnet.starts_with("magnet:?xt=urn:btih:"));
    }

    #[test]
    #[ignore = "живой запрос к Nyaa"]
    fn live_nyaa_flac_japanese() {
        // Японский запрос в нативном скрипте: без расширения через MusicBrainz
        // apibay такой запрос не нашёл бы.
        let hits = search_trackers("藍井エイル MEMORIA", Duration::from_secs(20))
            .expect("поиск не падает");
        assert!(!hits.is_empty(), "nyaa должен найти lossless-раздачу");
        assert!(hits[0].seeders > 0);
        assert!(hits[0].magnet.starts_with("magnet:?xt=urn:btih:"));
    }

    #[test]
    #[ignore = "живой запрос к MusicBrainz"]
    fn live_musicbrainz_expansion() {
        let deadline = Instant::now() + Duration::from_secs(10);
        let variants = musicbrainz_variants("aoi eir memoria", deadline);
        assert!(!variants.is_empty(), "MB должен дать нативные алиасы");
        assert!(variants.iter().any(|v| has_cjk(v)), "{variants:?}");
    }

    #[tokio::test]
    #[ignore = "нужен живой Torznab-индексатор"]
    async fn live_torznab_search() {
        let Some((url, key)) = torznab_from_env() else {
            eprintln!("VGD_TORZNAB_URL не задан — пропуск");
            return;
        };
        let found = search_torznab(&url, &key, "daft punk")
            .await
            .expect("torznab доступен");
        assert!(!found.is_empty());
        assert!(found[0].magnet.starts_with("magnet:"));
    }
}
