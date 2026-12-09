//! Аккаунты: откуда брать звук и с каким качеством, если пользователь вошёл в сервис.
//!
//! * VK и Яндекс Музыка — свои входы (`vk.rs`, `yandex_acc.rs`).
//! * YouTube / YouTube Music и SoundCloud — куки вошедшего браузера в файле `accounts/<сервис>.txt`
//!   (формат Netscape, его читает yt-dlp). На ПК куки присылает расширение браузера (только на
//!   127.0.0.1 — в программу), на телефоне — окно входа. С Premium YouTube Music отдаёт AAC 256 kbps
//!   (формат 141) вместо Opus ~160, с Go+ SoundCloud — AAC 256 вместо 160.
//! * Сервисы, где пользователь вошёл, ищутся первыми (`source_order`).
//!
//! Звук Spotify, Tidal, Deezer, Qobuz, Звука и Splice программа не качает и с аккаунтом:
//! он защищён (DRM / шифрование). Вход там нужен только для списков треков (через расширение).

use serde_json::Value;
use std::path::{Path, PathBuf};

use crate::appinfo::data_dir;
use crate::i18n::tr;
use crate::settings::Settings;

/// Сервис, вход в который — куки браузера: ключ, название, домены кук, имена кук, по которым видно вход.
pub struct CookieService {
    pub key: &'static str,
    pub name: &'static str,
    pub domains: &'static [&'static str],
    pub auth: &'static [&'static str],
}

pub const COOKIE_SERVICES: [CookieService; 3] = [
    CookieService {
        key: "youtube",
        name: "YouTube",
        domains: &["youtube.com"],
        auth: &["SAPISID", "__Secure-3PAPISID", "__Secure-1PAPISID"],
    },
    CookieService {
        key: "soundcloud",
        name: "SoundCloud",
        domains: &["soundcloud.com"],
        auth: &["oauth_token"],
    },
    CookieService {
        key: "bandcamp",
        name: "Bandcamp",
        domains: &["bandcamp.com"],
        auth: &["identity"],
    },
];

fn service(key: &str) -> Option<&'static CookieService> {
    COOKIE_SERVICES.iter().find(|s| s.key == key)
}

/// Папка с файлами кук сервисов.
pub fn dir() -> PathBuf {
    data_dir().join("accounts")
}

/// Файл кук сервиса.
pub fn file(key: &str) -> PathBuf {
    file_in(&dir(), key)
}

/// Файл кук сервиса в конкретной папке (тесты не должны зависеть от `%APPDATA%`).
pub fn file_in(dir: &Path, key: &str) -> PathBuf {
    dir.join(format!("{key}.txt"))
}

/// Вошёл ли пользователь: в файле есть кука входа.
pub fn logged_in(key: &str) -> bool {
    logged_in_in(&dir(), key)
}

/// Вошёл ли пользователь — по файлам в конкретной папке.
pub fn logged_in_in(dir: &Path, key: &str) -> bool {
    let Some(svc) = service(key) else {
        return false;
    };
    let Ok(text) = std::fs::read_to_string(file_in(dir, key)) else {
        return false;
    };
    text.lines().filter(|l| !l.starts_with("# ")).any(|l| {
        let f: Vec<&str> = l.split('\t').collect();
        f.len() >= 7 && svc.auth.contains(&f[5]) && !f[6].is_empty()
    })
}

/// Файл кук, если вход есть.
pub fn cookies_file(key: &str) -> Option<PathBuf> {
    cookies_file_in(&dir(), key)
}

/// Файл кук из конкретной папки, если вход есть.
pub fn cookies_file_in(dir: &Path, key: &str) -> Option<PathBuf> {
    logged_in_in(dir, key).then(|| file_in(dir, key))
}

pub fn logout(key: &str) {
    let _ = std::fs::remove_file(file(key));
}

fn domain_ok(svc: &CookieService, domain: &str) -> bool {
    let d = domain.trim_start_matches('.').to_ascii_lowercase();
    svc.domains
        .iter()
        .any(|s| d == *s || d.ends_with(&format!(".{s}")))
}

/// Куки от расширения (объекты `chrome.cookies`: domain, path, secure, expirationDate, name, value,
/// hostOnly) → файл сервиса. Чужие домены отбрасываются. Ok(сколько кук записано, есть ли вход).
pub fn save_json(key: &str, cookies: &Value) -> Result<(usize, bool), String> {
    let svc = service(key).ok_or_else(|| {
        crate::tr_format!("неизвестный сервис «{}»", "unknown service «{}»", key)
    })?;
    let list = cookies.as_array().ok_or(tr("нет кук", "no cookies"))?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut lines = vec![
        "# Netscape HTTP Cookie File".to_string(),
        format!("# Very Good Downloader: вход в {} (из браузера)", svc.name),
    ];
    for c in list {
        let s = |k: &str| c.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let (domain, name, value) = (s("domain"), s("name"), s("value"));
        if name.is_empty()
            || !domain_ok(svc, &domain)
            || [&domain, &name, &value]
                .iter()
                .any(|v| v.contains(['\t', '\n', '\r']))
        {
            continue;
        }
        let host_only = c.get("hostOnly").and_then(Value::as_bool).unwrap_or(false);
        let domain = if host_only {
            domain.trim_start_matches('.').to_string()
        } else {
            format!(".{}", domain.trim_start_matches('.'))
        };
        let path = Some(s("path"))
            .filter(|p| p.starts_with('/'))
            .unwrap_or_else(|| "/".into());
        let secure = c.get("secure").and_then(Value::as_bool).unwrap_or(true);
        // Куки сеанса (без срока) yt-dlp может отбросить — даём им месяц.
        let exp = c
            .get("expirationDate")
            .and_then(Value::as_f64)
            .map(|e| e as u64)
            .filter(|e| *e > 0)
            .unwrap_or(now + 30 * 24 * 3600);
        let sub = if host_only { "FALSE" } else { "TRUE" };
        let sec = if secure { "TRUE" } else { "FALSE" };
        lines.push(format!(
            "{domain}\t{sub}\t{path}\t{sec}\t{exp}\t{name}\t{value}"
        ));
    }
    let n = lines.len() - 2;
    if n == 0 {
        return Err(tr("куки не пришли", "no cookies received").into());
    }
    write(key, &(lines.join("\n") + "\n"))?;
    // Куки YouTube обновились — YouTube-breaker можно сразу закрыть (кэш «входа» больше не нужен).
    if key == "youtube" {
        crate::pool_breaker::reset_youtube();
    }
    Ok((n, logged_in(key)))
}

/// Готовый файл Netscape (окно входа на телефоне, cookies.txt) → файл сервиса (только его домены).
pub fn save_netscape(key: &str, text: &str) -> Result<(usize, bool), String> {
    let svc = service(key).ok_or_else(|| {
        crate::tr_format!("неизвестный сервис «{}»", "unknown service «{}»", key)
    })?;
    let mut lines = vec![
        "# Netscape HTTP Cookie File".to_string(),
        format!("# Very Good Downloader: вход в {}", svc.name),
    ];
    for l in text.lines() {
        let f: Vec<&str> = l.split('\t').collect();
        let domain = f
            .first()
            .map(|d| d.trim_start_matches("#HttpOnly_"))
            .unwrap_or("");
        if f.len() >= 7 && !l.starts_with("# ") && domain_ok(svc, domain) {
            lines.push(l.trim_end_matches('\r').to_string());
        }
    }
    let n = lines.len() - 2;
    if n == 0 {
        return Err(crate::tr_format!(
            "нет кук {}",
            "no cookies for {}",
            svc.domains.join(", ")
        ));
    }
    write(key, &(lines.join("\n") + "\n"))?;
    // См. save_json: свежие куки YouTube закрывают YouTube-breaker.
    if key == "youtube" {
        crate::pool_breaker::reset_youtube();
    }
    Ok((n, logged_in(key)))
}

fn write(key: &str, text: &str) -> Result<(), String> {
    let f = file(key);
    if let Some(p) = f.parent() {
        std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    std::fs::write(&f, text)
        .map_err(|e| crate::tr_format!("не записать {}: {}", "couldn't write {}: {}", f.display(), e))
}

/// Включён ли сервис в настройках (галочка «брать звук от аккаунта»).
pub fn wanted(s: &Settings, key: &str) -> bool {
    match key {
        "youtube" => s.ytm_acc,
        "soundcloud" => s.sc_acc,
        "bandcamp" => s.bc_acc,
        _ => false,
    }
}

// ---------- откуда брать звук ----------

/// Типизированный ключ источника для строгого пользовательского порядка.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MusicSource {
    Vk,
    Yandex,
    Ytmusic,
    Soundcloud,
    Audius,
    Youtube,
    Soulseek,
    Trackers,
    Deezer,
    Hires,
    Khinsider,
    Ia,
    /// NetEase Cloud Music через пул публичных шлюзов (Meting/NeteaseCloudMusicApi).
    Netease,
    /// Звук: прямой FLAC по своему токену (настройка `zvuk_token`).
    Zvuk,
    /// Bandcamp: $0/`Free Download` и купленные (с `bc_acc` и кукой `identity`) релизы — настоящий FLAC.
    Bandcamp,
    /// Hitmoz: каталог с прямыми MP3 (зеркала hitmoz.org/…), без входа, только lossy.
    Hitmoz,
}

impl MusicSource {
    pub fn key(self) -> &'static str {
        match self {
            Self::Vk => "vk",
            Self::Yandex => "yandex",
            Self::Ytmusic => "ytmusic",
            Self::Soundcloud => "soundcloud",
            Self::Audius => "audius",
            Self::Youtube => "youtube",
            Self::Soulseek => "soulseek",
            Self::Trackers => "trackers",
            Self::Deezer => "deezer",
            Self::Hires => "hires",
            Self::Khinsider => "khinsider",
            Self::Ia => "ia",
            Self::Netease => "netease",
            Self::Zvuk => "zvuk",
            Self::Bandcamp => "bandcamp",
            Self::Hitmoz => "hitmoz",
        }
    }

    /// Явный match по ключу (не по позиции в SOURCES: список растёт, и
    /// позиционное сравнение ломалось бы при добавлении новых источников).
    pub fn parse(key: &str) -> Option<Self> {
        Some(match key {
            "vk" => Self::Vk,
            "yandex" => Self::Yandex,
            "ytmusic" => Self::Ytmusic,
            "soundcloud" => Self::Soundcloud,
            "audius" => Self::Audius,
            "youtube" => Self::Youtube,
            "soulseek" => Self::Soulseek,
            "trackers" => Self::Trackers,
            "deezer" => Self::Deezer,
            "hires" => Self::Hires,
            "khinsider" => Self::Khinsider,
            "ia" => Self::Ia,
            "netease" => Self::Netease,
            "zvuk" => Self::Zvuk,
            "bandcamp" => Self::Bandcamp,
            "hitmoz" => Self::Hitmoz,
            _ => return None,
        })
    }
}

/// Источники звука для поиска замены: ключ и название (порядок по умолчанию).
/// `soulseek` и `trackers` — P2P (сборки ПК и Android с фичей `p2p`): в обычном
/// режиме при lossless-формате поднимаются наверх (см. `source_order`).
/// `deezer` — прямое скачивание с Deezer через пул публичных ARL (без входа);
/// `hires` — Hi-Res шлюз (Tidal/Qobuz), отдаёт только настоящий lossless,
/// в mp3-формате пропускается; `khinsider` — осты игр с KHInsider (FLAC в lossless, MP3 в lossy),
/// активен после проверки Cloudflare; `ia` — оригинальные FLAC-раздачи Internet Archive (только lossless);
/// netease — GD Studio Music API (бесплатный шлюз, lossless только настоящий FLAC), MUSIC_U и VGD_NETEASE_GATEWAYS — резерв/override;
/// `zvuk` — прямой FLAC «Звука», активен только при заданном `zvuk_token`;
/// `bandcamp` — $0 и купленные релизы Bandcamp (настоящий FLAC), активен всегда:
/// бесплатные отдают FLAC и без входа, платные без входа отсекаются за секунды;
/// `hitmoz` — прямые MP3 (зеркала hitmoz.org/…), без входа, только lossy.
pub const SOURCES: [(&str, &str); 16] = [
    ("vk", "VK"),
    ("yandex", "Яндекс Музыка"),
    ("ytmusic", "YouTube Music"),
    ("soundcloud", "SoundCloud"),
    ("audius", "Audius"),
    ("youtube", "YouTube"),
    ("soulseek", "Soulseek"),
    ("trackers", "Трекеры"),
    ("deezer", "Deezer"),
    ("hires", "Hi-Res (Tidal/Qobuz)"),
    ("khinsider", "KHInsider"),
    ("ia", "Internet Archive"),
    ("netease", "NetEase"),
    ("zvuk", "Звук"),
    ("bandcamp", "Bandcamp"),
    ("hitmoz", "Hitmoz (MP3)"),
];

/// Человекочитаемое имя источника на текущем языке: бренды не переводятся,
/// «Яндекс Музыка» / «Трекеры» / «Звук» — переводятся. Ключи остаются в [`SOURCES`].
pub fn source_name(key: &str) -> &'static str {
    match key {
        "yandex" => tr("Яндекс Музыка", "Yandex Music"),
        "trackers" => tr("Трекеры", "Trackers"),
        "zvuk" => tr("Звук", "Zvuk"),
        other => SOURCES
            .iter()
            .find(|(k, _)| *k == other)
            .map(|(_, name)| *name)
            .unwrap_or("?"),
    }
}

/// Имя аккаунта для страницы «Аккаунты» на текущем языке.
pub fn account_name(key: &str) -> &'static str {
    match key {
        "yandex" => tr("Яндекс Музыка", "Yandex Music"),
        "youtube" => tr("YouTube и YouTube Music", "YouTube and YouTube Music"),
        "zvuk" => tr("Звук", "Zvuk"),
        _ => ACCOUNTS
            .iter()
            .find(|a| a.key == key)
            .map(|a| a.name)
            .unwrap_or(""),
    }
}

/// Что даёт вход в аккаунт, на текущем языке.
pub fn account_gives(key: &str) -> &'static str {
    match key {
        "vk" => tr(
            "звук прямо из vk (часто mp3 320 и редкие треки), поиск замены там первым",
            "audio directly from vk (often mp3 320 and rare tracks), search there first for replacements",
        ),
        "yandex" => tr(
            "с подпиской плюс — flac (бывает hi-res 24 бит), иначе mp3 320 / aac; поиск замены там",
            "with plus — flac (sometimes 24-bit hi-res), otherwise mp3 320 / aac; search there for replacements",
        ),
        "youtube" => tr(
            "с premium — aac 256 kbps вместо opus ~160; 18+ и закрытые видео",
            "with premium — aac 256 kbps instead of opus ~160; 18+ and private videos",
        ),
        "soundcloud" => tr(
            "с go+ — aac 256 kbps и треки go+, которые без входа отдаются отрывком",
            "with go+ — aac 256 kbps and full go+ tracks, which are limited to previews without an account",
        ),
        "bandcamp" => tr(
            "прямой flac бесплатных ($0) и купленных релизов; у остальных — поиск замены в обычных источниках",
            "direct flac for free ($0) and purchased releases; others fall back to a replacement search",
        ),
        "spotify" => tr(
            "свои плейлисты, «любимые треки» и списки больше 100 треков — кнопкой расширения на странице",
            "your playlists, «liked songs» and lists over 100 tracks — use the extension button on the page",
        ),
        "deezer" => tr(
            "свои плейлисты и «любимые треки» — кнопкой расширения на странице",
            "your playlists and «liked songs» — use the extension button on the page",
        ),
        "tidal" => tr(
            "свои плейлисты и избранное — кнопкой расширения на listen.tidal.com",
            "your playlists and favorites — use the extension button on listen.tidal.com",
        ),
        "qobuz" => tr(
            "плейлисты и избранное — кнопкой расширения на play.qobuz.com",
            "playlists and favorites — use the extension button on play.qobuz.com",
        ),
        "zvuk" => tr(
            "плейлисты и «моя музыка» — кнопкой расширения на zvuk.com",
            "playlists and «my music» — use the extension button on zvuk.com",
        ),
        "splice" => tr(
            "название, bpm и тональность сэмпла по ссылке; сами сэмплы — только в приложении splice",
            "sample name, bpm and key from a link; the samples themselves are only in the splice app",
        ),
        _ => "",
    }
}

/// P2P-источники доступны в сборках ПК и Android с фичей `p2p`.
pub fn p2p_available() -> bool {
    cfg!(feature = "p2p")
}

/// Источник работает от аккаунта пользователя (вошёл и галочка включена).
pub fn active(s: &Settings, kind: &str) -> bool {
    active_in(s, kind, crate::khinsider_dl::state_ready())
}

/// [`active`] с явным состоянием проверки khinsider cloudflare — чтобы тесты
/// порядка источников не зависели от живого `khinsider_state.json` в `%APPDATA%`
/// (на машине разработчика проверка может быть пройдена).
fn active_in(s: &Settings, kind: &str, khinsider_ready: bool) -> bool {
    match kind {
        "vk" => s.vk_search && crate::vk::logged_in(),
        "yandex" => s.yandex_acc && crate::yandex_acc::logged_in(),
        "ytmusic" => s.ytm_acc && logged_in("youtube"),
        "soulseek" => {
            cfg!(feature = "p2p") && !s.slsk_username.is_empty() && !s.slsk_password.is_empty()
        }
        "trackers" => cfg!(feature = "p2p"),
        // Звук качает напрямую только по своему токену.
        "zvuk" => !s.zvuk_token.trim().is_empty(),
        // Deezer качает только по ARL: свой (deezer_arl) или свои фиды токенов
        // (VGD_DEEZER_FEEDS). Публичные фиды мертвы — без своего канала источник
        // пропускается сразу, без ожидания таймаутов на каждом треке.
        "deezer" => !s.deezer_arl.trim().is_empty() || crate::deezer_dl::custom_feed_set(),
        // NetEase активен всегда (GD Studio работает бесплатно): живой шлюз сам решает,
        // нашёлся ли настоящий lossless.
        "netease" => netease_ready(s),
        // KHInsider работает только с куками пользователя: проверка cloudflare пройдена.
        "khinsider" => khinsider_ready,
        // Bandcamp активен всегда: $0/`Free Download` релизы отдают FLAC даже без
        // входа, а с `accounts/bandcamp.txt` (identity) и `bc_acc: true` — ещё и
        // купленные. Платный некуюпленный релиз поиск отсекает мгновенно (см.
        // `bandcamp_dl`), не качая превью.
        "bandcamp" => true,
        // Hitmoz — каталог с прямыми MP3: работает без входа (и только в lossy,
        // решает маршрутизация в загрузчике).
        "hitmoz" => true,
        _ => false,
    }
}

/// NetEase (GD Studio) работает бесплатно из коробки: MUSIC_U и свои шлюзы
/// остались только резервом/override, активность от них больше не зависит.
pub fn netease_ready(s: &Settings) -> bool {
    let _ = s;
    true
}

/// Пять базовых источников для шпаргалки на главном экране: ключ и подпись.
pub const BASE_SOURCES: [(&str, &str); 5] = [
    ("vk", "вк"),
    ("yandex", "яндекс музыка"),
    ("soulseek", "soulseek"),
    ("khinsider", "khinsider"),
    ("bandcamp", "bandcamp"),
];

/// Один базовый источник в шпаргалке.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadinessItem {
    pub key: &'static str,
    pub name: &'static str,
    /// подключён и готов отдавать звук
    pub ready: bool,
}

/// Готовность базовых источников — для плашки под пресетами и для шпаргалки.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadinessSummary {
    pub items: Vec<ReadinessItem>,
    /// сколько базовых источников подключено
    pub ready: usize,
    pub total: usize,
}

/// Сколько базовых источников готовы прямо сейчас.
/// Bandcamp считается подключённым только со входом (`bc_acc` + кука `identity`):
/// бесплатные $0-релизы работают и без него, но купленные — нет.
pub fn readiness_summary(s: &Settings) -> ReadinessSummary {
    let items: Vec<ReadinessItem> = BASE_SOURCES
        .iter()
        .map(|(key, _)| {
            let ready = match *key {
                "bandcamp" => s.bc_acc && logged_in("bandcamp"),
                other => active(s, other),
            };
            ReadinessItem {
                key,
                name: source_name(key),
                ready,
            }
        })
        .collect();
    let ready = items.iter().filter(|i| i.ready).count();
    ReadinessSummary {
        total: items.len(),
        ready,
        items,
    }
}

/// Lossless-формат («как есть» / flac): в обычном режиме P2P-источники автоматически
/// поднимаются наверх очереди (soulseek → трекеры), чтобы сначала брался оригинальный FLAC.
pub fn lossless(s: &Settings) -> bool {
    matches!(s.audio_format().as_str(), "flac" | "best")
}

/// Порядок из настроек для обычного режима и редактора: недостающее — в конце.
pub fn user_order(s: &Settings) -> Vec<&'static str> {
    let mut out = custom_order(s);
    for (k, _) in SOURCES {
        if !out.contains(&k) {
            out.push(k);
        }
    }
    out
}

/// Строгий пользовательский список: неизвестное и повторы отброшены, ничего не добавляется.
pub fn custom_order(s: &Settings) -> Vec<&'static str> {
    let mut seen = std::collections::HashSet::new();
    s.music_order
        .iter()
        .filter_map(|k| MusicSource::parse(k).map(MusicSource::key))
        .filter(|k| seen.insert(*k))
        .collect()
}

/// Где искать звук. В строгом режиме список пользователя не переставляется и не дополняется.
/// В обычном — сначала активные аккаунты; при lossless P2P поднимается в начало.
pub fn source_order(s: &Settings) -> Vec<&'static str> {
    source_order_in(s, crate::khinsider_dl::state_ready())
}

/// [`source_order`] с явным флагом «проверка cloudflare khinsider пройдена» —
/// для тестов без реального `khinsider_state.json` в `%APPDATA%` (как `for_url_in`
/// здесь же и `high_order_steps` в загрузчике).
pub fn source_order_in(s: &Settings, khinsider_ready: bool) -> Vec<&'static str> {
    if s.custom_source_priority {
        return custom_order(s)
            .into_iter()
            .filter(|k| !matches!(*k, "vk" | "yandex") || active_in(s, k, khinsider_ready))
            .collect();
    }
    let mut order = order_with(&user_order(s), |k| active_in(s, k, khinsider_ready));
    // khinsider участвует в авто-каскаде только когда проверка cloudflare пройдена
    // (khinsider_state == ready): активность решает accounts::active.
    if lossless(s) && cfg!(feature = "p2p") {
        // Вырезаем P2P-источники и ставим их в начало, в порядке soulseek → trackers.
        let mut p2p: Vec<&'static str> = order
            .iter()
            .copied()
            .filter(|k| matches!(*k, "soulseek" | "trackers"))
            .collect();
        p2p.sort_by_key(|k| if *k == "soulseek" { 0 } else { 1 });
        order.retain(|k| !matches!(*k, "soulseek" | "trackers"));
        let mut out = p2p;
        out.extend(order);
        return out;
    }
    order
}

fn order_with(order: &[&'static str], is_active: impl Fn(&str) -> bool) -> Vec<&'static str> {
    let (mut first, rest): (Vec<_>, Vec<_>) = order.iter().copied().partition(|k| is_active(k));
    first.extend(rest.into_iter().filter(|k| !matches!(*k, "vk" | "yandex")));
    first
}

/// Какой аккаунт с куками относится к ссылке (YouTube / YouTube Music, SoundCloud, Bandcamp),
/// если он включён и есть вход.
pub fn for_url(s: &Settings, url: &str) -> Option<(&'static str, PathBuf)> {
    for_url_in(s, url, &dir())
}

/// То же, но по файлам кук в конкретной папке — для тестов без реального `%APPDATA%`.
pub fn for_url_in(s: &Settings, url: &str, dir: &Path) -> Option<(&'static str, PathBuf)> {
    let host = url
        .split("://")
        .nth(1)
        .unwrap_or(url)
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let key = if host == "youtu.be" || host.ends_with("youtube.com") {
        "youtube"
    } else if host.ends_with("soundcloud.com") || host.ends_with("sndcdn.com") {
        "soundcloud"
    } else if host.ends_with("bandcamp.com") {
        "bandcamp"
    } else {
        return None;
    };
    if !wanted(s, key) {
        return None;
    }
    cookies_file_in(dir, key).map(|f| (key, f))
}

/// Что даёт вход — для страницы «Аккаунты» (ПК и телефон).
pub struct AccountInfo {
    pub key: &'static str,
    pub name: &'static str,
    /// «звук» — программа берёт звук от аккаунта; «списки» — только названия треков (звук защищён)
    pub audio: bool,
    pub gives: &'static str,
}

pub const ACCOUNTS: [AccountInfo; 11] = [
    AccountInfo { key: "vk", name: "VK", audio: true, gives: "звук прямо из vk (часто mp3 320 и редкие треки), поиск замены там первым" },
    AccountInfo { key: "yandex", name: "Яндекс Музыка", audio: true, gives: "с подпиской плюс — flac (бывает hi-res 24 бит), иначе mp3 320 / aac; поиск замены там" },
    AccountInfo { key: "youtube", name: "YouTube и YouTube Music", audio: true, gives: "с premium — aac 256 kbps вместо opus ~160; 18+ и закрытые видео" },
    AccountInfo { key: "soundcloud", name: "SoundCloud", audio: true, gives: "с go+ — aac 256 kbps и треки go+, которые без входа отдаются отрывком" },
    AccountInfo { key: "bandcamp", name: "Bandcamp", audio: true, gives: "прямой flac бесплатных ($0) и купленных релизов; у остальных — поиск замены в обычных источниках" },
    AccountInfo { key: "spotify", name: "Spotify", audio: false, gives: "свои плейлисты, «любимые треки» и списки больше 100 треков — кнопкой расширения на странице" },
    AccountInfo { key: "deezer", name: "Deezer", audio: false, gives: "свои плейлисты и «любимые треки» — кнопкой расширения на странице" },
    AccountInfo { key: "tidal", name: "Tidal", audio: false, gives: "свои плейлисты и избранное — кнопкой расширения на listen.tidal.com" },
    AccountInfo { key: "qobuz", name: "Qobuz", audio: false, gives: "плейлисты и избранное — кнопкой расширения на play.qobuz.com" },
    AccountInfo { key: "zvuk", name: "Звук", audio: false, gives: "плейлисты и «моя музыка» — кнопкой расширения на zvuk.com" },
    AccountInfo { key: "splice", name: "Splice", audio: false, gives: "название, bpm и тональность сэмпла по ссылке; сами сэмплы — только в приложении splice" },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn order_puts_accounts_first() {
        let order = ["vk", "yandex", "ytmusic", "soundcloud", "audius", "youtube"];
        // Никуда не вошли: VK и Яндекс пропускаются.
        assert_eq!(
            order_with(&order, |_| false),
            vec!["ytmusic", "soundcloud", "audius", "youtube"]
        );
        // Вошли в SoundCloud — он первый.
        assert_eq!(
            order_with(&order, |k| k == "soundcloud"),
            vec!["soundcloud", "ytmusic", "audius", "youtube"]
        );
        // VK и YouTube Music — в порядке пользователя.
        assert_eq!(
            order_with(&order, |k| k == "vk" || k == "ytmusic"),
            vec!["vk", "ytmusic", "soundcloud", "audius", "youtube"]
        );
    }

    #[test]
    fn user_order_fills_missing() {
        let s = Settings {
            music_order: vec!["youtube".into(), "bogus".into(), "soundcloud".into()],
            ..Settings::default()
        };
        assert_eq!(
            user_order(&s),
            vec![
                "youtube",
                "soundcloud",
                "vk",
                "yandex",
                "ytmusic",
                "audius",
                "soulseek",
                "trackers",
                "deezer",
                "hires",
                "khinsider",
                "ia",
                "netease",
                "zvuk",
                "bandcamp",
                "hitmoz"
            ]
        );
    }

    #[test]
    fn new_sources_parse() {
        // Deezer и Hi-Res шлюз участвуют в порядке источников наравне с остальными.
        assert_eq!(MusicSource::parse("deezer"), Some(MusicSource::Deezer));
        assert_eq!(MusicSource::parse("hires"), Some(MusicSource::Hires));
        assert_eq!(
            MusicSource::parse("deezer").map(MusicSource::key),
            Some("deezer")
        );
        assert_eq!(
            MusicSource::parse("hires").map(MusicSource::key),
            Some("hires")
        );
        // KHInsider, Internet Archive, NetEase и Звук — в конце списка, после hires.
        assert_eq!(
            MusicSource::parse("khinsider"),
            Some(MusicSource::Khinsider)
        );
        assert_eq!(MusicSource::parse("ia"), Some(MusicSource::Ia));
        assert_eq!(MusicSource::parse("netease"), Some(MusicSource::Netease));
        assert_eq!(MusicSource::parse("zvuk"), Some(MusicSource::Zvuk));
        assert_eq!(
            MusicSource::parse("khinsider").map(MusicSource::key),
            Some("khinsider")
        );
        assert_eq!(MusicSource::parse("ia").map(MusicSource::key), Some("ia"));
        assert_eq!(
            MusicSource::parse("netease").map(MusicSource::key),
            Some("netease")
        );
        assert_eq!(
            MusicSource::parse("zvuk").map(MusicSource::key),
            Some("zvuk")
        );
        // Bandcamp — 15-й источник, в конце списка после zvuk.
        assert_eq!(MusicSource::parse("bandcamp"), Some(MusicSource::Bandcamp));
        assert_eq!(
            MusicSource::parse("bandcamp").map(MusicSource::key),
            Some("bandcamp")
        );
        // Hitmoz — 16-й источник, в конце списка после bandcamp; работает без входа.
        assert_eq!(MusicSource::parse("hitmoz"), Some(MusicSource::Hitmoz));
        assert_eq!(
            MusicSource::parse("hitmoz").map(MusicSource::key),
            Some("hitmoz")
        );
        // Разбор не зависит от порядка в SOURCES: явный match по ключу.
        assert_eq!(MusicSource::parse("vk"), Some(MusicSource::Vk));
        assert_eq!(MusicSource::parse("hires"), Some(MusicSource::Hires));
        assert_eq!(MusicSource::parse("bogus"), None);
        assert_eq!(MusicSource::parse(""), None);
        assert_eq!(MusicSource::parse("неизвестный"), None);
        // Новые ключи — в конце SOURCES, после hires; hitmoz — 16-й и последний.
        let keys: Vec<&str> = SOURCES.iter().map(|(k, _)| *k).collect();
        assert_eq!(keys.len(), 16);
        assert_eq!(keys.last(), Some(&"hitmoz"));
        assert_eq!(
            &keys[keys.len() - 7..],
            &["hires", "khinsider", "ia", "netease", "zvuk", "bandcamp", "hitmoz"]
        );
        // Bandcamp активен всегда (и без входа: $0 релизы), hitmoz — тоже;
        // в отличие от zvuk.
        assert!(active(&Settings::default(), "bandcamp"));
        assert!(active(&Settings::default(), "hitmoz"));
        // zvuk активен только с токеном; netease работает без входа.
        let s = Settings::default();
        assert!(!active(&s, "zvuk"));
        assert!(active(
            &Settings {
                zvuk_token: " tok ".into(),
                ..Settings::default()
            },
            "zvuk"
        ));
    }

    /// NetEase активен на дефолтных настройках: GD Studio работает бесплатно,
    /// MUSIC_U и свои шлюзы — только резерв/override.
    #[test]
    fn netease_active_by_default() {
        let s = Settings::default();
        assert!(netease_ready(&s));
        assert!(active(&s, "netease"));
    }

    #[cfg(feature = "p2p")]
    #[test]
    fn lossless_lifts_p2p_to_front() {
        let s = Settings {
            music_order: vec![
                "ytmusic".into(),
                "soulseek".into(),
                "youtube".into(),
                "trackers".into(),
            ],
            music_format: "flac".into(),
            ..Settings::default()
        };
        assert_eq!(source_order_in(&s, false)[0], "soulseek");
        assert_eq!(source_order_in(&s, false)[1], "trackers");
        // NetEase и Bandcamp активны по умолчанию (GD Studio и $0 Bandcamp) —
        // идут сразу после P2P, Hitmoz (тоже без входа) рядом с ними,
        // перед пассивными источниками.
        assert_eq!(source_order_in(&s, false)[2], "netease");
        assert_eq!(source_order_in(&s, false)[3], "bandcamp");
        assert_eq!(source_order_in(&s, false)[4], "hitmoz");
        assert_eq!(source_order_in(&s, false)[5], "ytmusic");

        // В сжатом формате автоподъёма нет; сам P2P-запрос пропускается загрузчиком.
        let s = Settings {
            music_order: vec!["ytmusic".into(), "soulseek".into(), "youtube".into()],
            music_format: "mp3".into(),
            ..Settings::default()
        };
        let order = source_order_in(&s, false);
        assert_eq!(order[0], "trackers");
        assert_eq!(order[1], "netease");
        assert_eq!(order[2], "bandcamp");
        let pos = |k: &str| order.iter().position(|x| *x == k).unwrap();
        assert_eq!(pos("soulseek"), pos("ytmusic") + 1);
    }

    #[test]
    fn custom_order_is_strict_and_deduplicated() {
        let s = Settings {
            custom_source_priority: true,
            music_order: vec![
                "youtube".into(),
                "bogus".into(),
                "soundcloud".into(),
                "youtube".into(),
                "ytmusic".into(),
            ],
            music_format: "flac".into(),
            ..Settings::default()
        };
        assert_eq!(
            source_order_in(&s, false),
            vec!["youtube", "soundcloud", "ytmusic"]
        );
    }

    #[test]
    fn custom_order_skips_unavailable_accounts_without_reordering() {
        let s = Settings {
            custom_source_priority: true,
            music_order: vec![
                "soundcloud".into(),
                "vk".into(),
                "yandex".into(),
                "audius".into(),
            ],
            ..Settings::default()
        };
        assert_eq!(source_order_in(&s, false), vec!["soundcloud", "audius"]);
    }

    #[test]
    fn custom_order_does_not_lift_p2p() {
        let s = Settings {
            custom_source_priority: true,
            music_order: vec![
                "ytmusic".into(),
                "soulseek".into(),
                "youtube".into(),
                "trackers".into(),
            ],
            music_format: "flac".into(),
            ..Settings::default()
        };
        assert_eq!(
            source_order_in(&s, false),
            vec!["ytmusic", "soulseek", "youtube", "trackers"]
        );
    }

    #[test]
    fn strict_custom_order_is_not_extended_with_new_sources() {
        // В строгом режиме старый список пользователя не дополняется новыми источниками.
        let s = Settings {
            custom_source_priority: true,
            music_order: vec!["youtube".into(), "deezer".into()],
            music_format: "flac".into(),
            ..Settings::default()
        };
        assert_eq!(source_order_in(&s, false), vec!["youtube", "deezer"]);
        // В обычном режиме недостающее (все новые источники) добавляется в конец,
        // В обычном режиме недостающее (все новые источники) добавляются в конец
        // в порядке SOURCES; KHInsider участвует в авто-каскаде (активность решает
        // пройденная проверка cloudflare — в тестах она не пройдена, поэтому
        // источник остаётся на своей позиции), явный строгий список его уважает.
        // NetEase активен по умолчанию (GD Studio работает бесплатно) и потому
        // поднимается наверх авто-каскада как активный источник.
        let s = Settings {
            music_order: vec!["youtube".into(), "deezer".into()],
            music_format: "flac".into(),
            ..Settings::default()
        };
        let order = source_order_in(&s, false);
        // NetEase активен по умолчанию (GD Studio работает бесплатно) и в
        // авто-каскаде идёт раньше пассивных новых источников (сборки с p2p
        // ставят ещё и Soulseek/трекеры вперёд).
        assert!(order.contains(&"netease"));
        let pos = |k: &str| order.iter().position(|x| *x == k).unwrap();
        assert!(pos("netease") < pos("ia"));
        // Bandcamp — 15-й источник и активен всегда ($0 без входа): в авто-каскаде
        // он тоже наверху, рядом с netease, а не в хвосте списка SOURCES.
        assert!(
            order.contains(&"bandcamp"),
            "bandcamp в авто-каскаде: позиция в SOURCES, активность — всегда"
        );
        assert!(pos("netease") < pos("bandcamp") && pos("bandcamp") < pos("ia"));
        assert!(
            order.contains(&"khinsider"),
            "khinsider вернулся в авто-каскад: позицию даёт SOURCES, активность решает проверка cloudflare"
        );
        // хвост в обеих сборках (с p2p и без): khinsider на своей позиции,
        // затем ia и zvuk.
        assert_eq!(&order[order.len() - 3..], &["khinsider", "ia", "zvuk"]);
        let strict = Settings {
            custom_source_priority: true,
            music_order: vec!["khinsider".into(), "ia".into()],
            ..Settings::default()
        };
        assert_eq!(source_order_in(&strict, false), vec!["khinsider", "ia"]);
    }

    #[test]
    fn domains() {
        let yt = service("youtube").unwrap();
        assert!(domain_ok(yt, ".youtube.com"));
        assert!(domain_ok(yt, "music.youtube.com"));
        assert!(!domain_ok(yt, "notyoutube.com"));
        assert!(!domain_ok(yt, ".google.com"));
        // Bandcamp: домен один, кука входа — identity; bcbits.com (обложки) — не его домен.
        let bc = service("bandcamp").unwrap();
        assert!(domain_ok(bc, ".bandcamp.com"));
        assert!(domain_ok(bc, "artist.bandcamp.com"));
        assert!(!domain_ok(bc, ".bcbits.com"));
        assert_eq!(bc.auth, &["identity"]);
    }

    #[test]
    fn urls() {
        // Тест не должен зависеть от реальных файлов в `%APPDATA%`: на машине пользователя
        // может лежать живой `accounts/bandcamp.txt`, и `for_url` вернул бы Some.
        // Поэтому проверяем на пустой временной папке (`for_url_in`).
        let dir = std::env::temp_dir().join(format!("vgd-accounts-urls-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let s = Settings::default();
        assert!(for_url_in(&s, "https://music.youtube.com/watch?v=x", &dir).is_none()); // выключено
                                                                                        // Bandcamp: без галочки — None; с галочкой, но без входа — тоже None.
        assert!(for_url_in(&s, "https://artist.bandcamp.com/track/x", &dir).is_none());
        assert!(!wanted(&s, "bandcamp"));
        let bc = Settings {
            bc_acc: true,
            ..Settings::default()
        };
        assert!(wanted(&bc, "bandcamp"));
        assert!(for_url_in(&bc, "https://artist.bandcamp.com/track/x", &dir).is_none());
        // Обложка с bcbits.com — не аккаунт Bandcamp (звука не даёт).
        assert!(for_url_in(&bc, "https://f4.bcbits.com/img/a1_10.jpg", &dir).is_none());
        // Со входом (кука `identity` в файле) — куки отдаются.
        std::fs::write(
            file_in(&dir, "bandcamp"),
            ".bandcamp.com\tTRUE\t/\tTRUE\t0\tidentity\tabc\n",
        )
        .unwrap();
        assert_eq!(
            for_url_in(&bc, "https://artist.bandcamp.com/track/x", &dir).map(|(k, _)| k),
            Some("bandcamp")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
