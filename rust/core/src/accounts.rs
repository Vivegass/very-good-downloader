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
use std::path::PathBuf;

use crate::appinfo::data_dir;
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

/// Файл кук сервиса.
pub fn file(key: &str) -> PathBuf {
    data_dir().join("accounts").join(format!("{key}.txt"))
}

/// Вошёл ли пользователь: в файле есть кука входа.
pub fn logged_in(key: &str) -> bool {
    let Some(svc) = service(key) else {
        return false;
    };
    let Ok(text) = std::fs::read_to_string(file(key)) else {
        return false;
    };
    text.lines().filter(|l| !l.starts_with("# ")).any(|l| {
        let f: Vec<&str> = l.split('\t').collect();
        f.len() >= 7 && svc.auth.contains(&f[5]) && !f[6].is_empty()
    })
}

/// Файл кук, если вход есть.
pub fn cookies_file(key: &str) -> Option<PathBuf> {
    logged_in(key).then(|| file(key))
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
    let svc = service(key).ok_or_else(|| format!("неизвестный сервис «{key}»"))?;
    let list = cookies.as_array().ok_or("нет кук")?;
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
        return Err("куки не пришли".into());
    }
    write(key, &(lines.join("\n") + "\n"))?;
    Ok((n, logged_in(key)))
}

/// Готовый файл Netscape (окно входа на телефоне, cookies.txt) → файл сервиса (только его домены).
pub fn save_netscape(key: &str, text: &str) -> Result<(usize, bool), String> {
    let svc = service(key).ok_or_else(|| format!("неизвестный сервис «{key}»"))?;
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
        return Err(format!("нет кук {}", svc.domains.join(", ")));
    }
    write(key, &(lines.join("\n") + "\n"))?;
    Ok((n, logged_in(key)))
}

fn write(key: &str, text: &str) -> Result<(), String> {
    let f = file(key);
    if let Some(p) = f.parent() {
        std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    std::fs::write(&f, text).map_err(|e| format!("не записать {}: {e}", f.display()))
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
/// `netease` — пул публичных шлюзов NetEase (Meting/NCMA), только настоящий FLAC;
/// `zvuk` — прямой FLAC «Звука», активен только при заданном `zvuk_token`.
pub const SOURCES: [(&str, &str); 14] = [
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
];

/// P2P-источники доступны в сборках ПК и Android с фичей `p2p`.
pub fn p2p_available() -> bool {
    cfg!(feature = "p2p")
}

/// Источник работает от аккаунта пользователя (вошёл и галочка включена).
pub fn active(s: &Settings, kind: &str) -> bool {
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
        // NetEase без VIP-cookie/своих шлюзов отдаёт только MP3-превью.
        "netease" => netease_ready(s),
        // KHInsider работает только с куками пользователя: проверка cloudflare пройдена.
        "khinsider" => crate::khinsider_dl::state_ready(),
        _ => false,
    }
}

/// NetEase имеет смысл только когда доступен настоящий FLAC: VIP-cookie
/// `netease_music_u` или свои шлюзы (`VGD_NETEASE_GATEWAYS`). Явный выбор
/// источника в строгом списке тоже считается включением.
pub fn netease_ready(s: &Settings) -> bool {
    netease_ready_with(s, std::env::var("VGD_NETEASE_GATEWAYS").ok().as_deref())
}

/// Чистая часть [`netease_ready`] для тестов: `gateways` — значение переменной.
pub fn netease_ready_with(s: &Settings, gateways: Option<&str>) -> bool {
    !s.netease_music_u.trim().is_empty()
        || gateways.is_some_and(|g| !g.trim().is_empty())
        || (s.custom_source_priority && s.music_order.iter().any(|k| k == "netease"))
}

/// Lossless-формат («как есть» / flac): в обычном режиме P2P-источники автоматически
/// поднимаются наверх очереди (soulseek → трекеры), чтобы сначала брался оригинальный FLAC.
pub fn lossless(s: &Settings) -> bool {
    matches!(s.music_format.as_str(), "flac" | "best")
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
    if s.custom_source_priority {
        return custom_order(s)
            .into_iter()
            .filter(|k| !matches!(*k, "vk" | "yandex") || active(s, k))
            .collect();
    }
    let mut order = order_with(&user_order(s), |k| active(s, k));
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
    cookies_file(key).map(|f| (key, f))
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
                "zvuk"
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
        // Разбор не зависит от порядка в SOURCES: явный match по ключу.
        assert_eq!(MusicSource::parse("vk"), Some(MusicSource::Vk));
        assert_eq!(MusicSource::parse("hires"), Some(MusicSource::Hires));
        assert_eq!(MusicSource::parse("bogus"), None);
        assert_eq!(MusicSource::parse(""), None);
        assert_eq!(MusicSource::parse("неизвестный"), None);
        // Новые ключи — в конце SOURCES, после hires.
        let keys: Vec<&str> = SOURCES.iter().map(|(k, _)| *k).collect();
        assert_eq!(keys.last(), Some(&"zvuk"));
        assert_eq!(
            &keys[keys.len() - 5..],
            &["hires", "khinsider", "ia", "netease", "zvuk"]
        );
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

    /// NetEase активен только с MUSIC_U, своими шлюзами или явным выбором в строгом списке.
    #[test]
    fn netease_needs_cookie_gateways_or_explicit_choice() {
        let s = Settings::default();
        assert!(
            !netease_ready_with(&s, None),
            "по умолчанию — не тратит время"
        );
        assert!(!netease_ready_with(&s, Some("  ")));
        assert!(netease_ready_with(&s, Some("https://gw.example")));
        let with_cookie = Settings {
            netease_music_u: " MUSIC_U ".into(),
            ..Settings::default()
        };
        assert!(netease_ready_with(&with_cookie, None));
        // Явный выбор источника в строгом режиме = включение.
        let strict = Settings {
            custom_source_priority: true,
            music_order: vec!["netease".into()],
            ..Settings::default()
        };
        assert!(netease_ready_with(&strict, None));
        // В обычном режиме наличие в music_order ничего не «включает».
        let normal = Settings {
            music_order: vec!["netease".into()],
            ..Settings::default()
        };
        assert!(!netease_ready_with(&normal, None));
        // active() согласован с чистой частью.
        assert!(!active(&s, "netease"));
        assert!(active(&with_cookie, "netease"));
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
        assert_eq!(source_order(&s)[0], "soulseek");
        assert_eq!(source_order(&s)[1], "trackers");
        assert_eq!(source_order(&s)[2], "ytmusic");

        // В сжатом формате автоподъёма нет; сам P2P-запрос пропускается загрузчиком.
        let s = Settings {
            music_order: vec!["ytmusic".into(), "soulseek".into(), "youtube".into()],
            music_format: "mp3".into(),
            ..Settings::default()
        };
        let order = source_order(&s);
        assert_eq!(order.iter().position(|k| *k == "soulseek"), Some(2));
        assert_eq!(order[0], "trackers");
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
        assert_eq!(source_order(&s), vec!["youtube", "soundcloud", "ytmusic"]);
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
        assert_eq!(source_order(&s), vec!["soundcloud", "audius"]);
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
            source_order(&s),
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
        assert_eq!(source_order(&s), vec!["youtube", "deezer"]);
        // В обычном режиме недостающее (все новые источники) добавляется в конец,
        // в порядке SOURCES: hires, khinsider, ia, netease, zvuk. KHInsider участвует
        // в авто-каскаде (активен после проверки cloudflare), явный строгий список
        // его по-прежнему уважает.
        let s = Settings {
            music_order: vec!["youtube".into(), "deezer".into()],
            music_format: "flac".into(),
            ..Settings::default()
        };
        let order = source_order(&s);
        assert!(
            order.contains(&"khinsider"),
            "khinsider теперь присутствует в обычном порядке (активность решает проверка cloudflare)"
        );
        // хвост без khinsider — как раньше (позиция khinsider зависит от пройденной проверки)
        let tail: Vec<&str> = order
            .iter()
            .copied()
            .filter(|k| *k != "khinsider")
            .collect();
        assert_eq!(&tail[tail.len() - 4..], &["hires", "ia", "netease", "zvuk"]);
        let strict = Settings {
            custom_source_priority: true,
            music_order: vec!["khinsider".into(), "ia".into()],
            ..Settings::default()
        };
        assert_eq!(source_order(&strict), vec!["khinsider", "ia"]);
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
        let s = Settings::default();
        assert!(for_url(&s, "https://music.youtube.com/watch?v=x").is_none()); // выключено
        // Bandcamp: без галочки — None; с галочкой, но без входа — тоже None.
        assert!(for_url(&s, "https://artist.bandcamp.com/track/x").is_none());
        assert!(!wanted(&s, "bandcamp"));
        let bc = Settings {
            bc_acc: true,
            ..Settings::default()
        };
        assert!(wanted(&bc, "bandcamp"));
        assert!(for_url(&bc, "https://artist.bandcamp.com/track/x").is_none());
        // Обложка с bcbits.com — не аккаунт Bandcamp (звука не даёт).
        assert!(for_url(&bc, "https://f4.bcbits.com/img/a1_10.jpg").is_none());
    }
}
