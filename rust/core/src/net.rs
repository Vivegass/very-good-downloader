//! Проверка прокси/VPN до загрузки.
//!
//! yt-dlp берёт прокси из HTTP(S)_PROXY, а если их нет — из системных настроек Windows.
//! Когда там локальный VPN-клиент (127.0.0.1:10808 и т.п.), а он не запущен, каждое видео
//! падает с «Unable to connect to proxy». Лучше сразу сказать об этом и подождать.

use crate::settings::{ProxyMode, Settings};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::{OnceLock, RwLock};
use std::time::Duration;

#[derive(Clone, Debug, PartialEq)]
pub struct Proxy {
    pub host: String,
    pub port: u16,
    /// откуда взят: HTTPS_PROXY, системные настройки Windows…
    pub source: String,
}

impl Proxy {
    pub fn addr(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }

    pub fn is_local(&self) -> bool {
        let h = self.host.to_ascii_lowercase();
        h == "localhost" || h.starts_with("127.") || h == "::1" || h == "[::1]"
    }

    /// Порт отвечает на TCP-подключение.
    pub fn alive(&self) -> bool {
        let timeout = Duration::from_millis(if self.is_local() { 800 } else { 3000 });
        let host = self.host.trim_start_matches('[').trim_end_matches(']');
        let Ok(addrs) = (host, self.port).to_socket_addrs() else {
            return false;
        };
        addrs
            .into_iter()
            .any(|a| TcpStream::connect_timeout(&a, timeout).is_ok())
    }

    pub fn describe(&self) -> String {
        if self.is_local() {
            crate::tr_format!(
                "VPN/прокси {} ({}) не запущен",
                "VPN/proxy {} ({}) isn't running",
                self.addr(),
                self.source
            )
        } else {
            crate::tr_format!(
                "прокси {} ({}) не отвечает",
                "proxy {} ({}) isn't responding",
                self.addr(),
                self.source
            )
        }
    }
}

/// «http://user:pw@127.0.0.1:10808/» → host, port.
fn parse(url: &str, default_port: u16) -> Option<(String, u16)> {
    let mut s = url.trim();
    if let Some(i) = s.find("://") {
        s = &s[i + 3..];
    }
    if let Some(i) = s.rfind('@') {
        s = &s[i + 1..];
    }
    let s = s.split('/').next()?;
    if s.is_empty() {
        return None;
    }
    if let Some(rest) = s.strip_prefix('[') {
        let (h, tail) = rest.split_once(']')?;
        let port = tail
            .strip_prefix(':')
            .and_then(|p| p.parse().ok())
            .unwrap_or(default_port);
        return Some((format!("[{h}]"), port));
    }
    match s.rsplit_once(':') {
        Some((h, p)) => Some((h.to_string(), p.parse().ok()?)),
        None => Some((s.to_string(), default_port)),
    }
}

fn env_any(names: &[&str]) -> Option<(String, String)> {
    names.iter().find_map(|n| {
        std::env::var(n)
            .ok()
            .filter(|v| !v.trim().is_empty())
            .map(|v| (n.to_string(), v))
    })
}

/// Прокси, которым воспользуется yt-dlp для https://www.youtube.com.
pub fn current_proxy() -> Option<Proxy> {
    // Как urllib.request.getproxies(): сначала переменные окружения, затем реестр Windows.
    if let Some((name, val)) = env_any(&[
        "HTTPS_PROXY",
        "https_proxy",
        "ALL_PROXY",
        "all_proxy",
        "HTTP_PROXY",
        "http_proxy",
    ]) {
        let default_port = if val.starts_with("socks") { 1080 } else { 80 };
        let (host, port) = parse(&val, default_port)?;
        return Some(Proxy {
            host,
            port,
            source: name,
        });
    }
    system_proxy()
}

#[cfg(windows)]
fn system_proxy() -> Option<Proxy> {
    use winreg::enums::HKEY_CURRENT_USER;
    let key = winreg::RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Internet Settings")
        .ok()?;
    let enabled: u32 = key.get_value("ProxyEnable").ok()?;
    if enabled == 0 {
        return None;
    }
    let server: String = key.get_value("ProxyServer").ok()?;
    // «127.0.0.1:10808» или «http=127.0.0.1:8080;https=127.0.0.1:8080;socks=…»
    let pick = if server.contains('=') {
        let parts: Vec<(&str, &str)> = server
            .split(';')
            .filter_map(|p| p.split_once('='))
            .collect();
        ["https", "http", "socks"]
            .iter()
            .find_map(|want| {
                parts
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case(want))
                    .map(|(_, v)| *v)
            })?
            .to_string()
    } else {
        server
    };
    let (host, port) = parse(&pick, 80)?;
    Some(Proxy {
        host,
        port,
        source: crate::i18n::tr("системный прокси Windows", "Windows system proxy").into(),
    })
}

#[cfg(not(windows))]
fn system_proxy() -> Option<Proxy> {
    None
}

/// Обрыв связи (переключили VPN, пропал Wi-Fi): такое видео/трек надо повторить, а не считать ошибкой.
pub fn is_network_error(text: &str) -> bool {
    let t = text.to_ascii_lowercase();
    [
        "unable to connect to proxy",
        "connection reset",
        "connection aborted",
        "connection refused",
        "timed out",
        "temporary failure in name resolution",
        "getaddrinfo failed",
        "name or service not known",
        "failed to resolve",
        "network is unreachable",
        "no route to host",
        "remote end closed connection",
        "eof occurred in violation",
        "unexpected_eof",
        "winerror 10054",
        "winerror 10053",
        "winerror 10060",
        "winerror 10065",
        "errno 11001",
        "errno 11004",
        "connectionerror",
        "incompleteread",
        "transporterror",
        "curl: (6)",
        "curl: (7)",
        "curl: (28)",
        "curl: (35)",
        "curl: (52)",
        "curl: (56)",
        "сеть:",
        "network:",
    ]
    .iter()
    .any(|k| t.contains(k))
}

/// Есть ли выход в интернет (через тот же прокси/VPN, что и у yt-dlp).
pub fn online() -> bool {
    let proxy = current_proxy();
    [
        "https://www.youtube.com/generate_204",
        "https://www.gstatic.com/generate_204",
    ]
    .iter()
    .any(|url| {
        let mut r = crate::http::get(url).timeout(8).no_follow();
        if let Some(p) = &proxy {
            r = r.proxy(&format!("http://{}", p.addr()));
        }
        r.status().is_ok_and(|code| (200..400).contains(&code))
    })
}

/// Ошибка yt-dlp из-за недоступного прокси.
pub fn is_proxy_error(text: &str) -> bool {
    let t = text.to_ascii_lowercase();
    t.contains("unable to connect to proxy")
        || t.contains("proxyerror")
        || t.contains("proxy error")
        || (t.contains("proxy") && (t.contains("refused") || t.contains("10061")))
}

// ---------- селективный прокси по доменам (ProxyMode) ----------

/// Хосты, которые в режиме «авто по доменам» всегда идут напрямую (без прокси),
/// даже если попали в список `proxy_hosts`: локальные сервисы и зеркала,
/// которые прокси ломает. Direct-домены побеждают список сервисов.
pub const DIRECT_HOSTS: &[&str] = &[
    "yandex.ru",
    "yandex.net",
    "vk.com",
    "vkuseraudio.net",
    "zvuk.com",
    "hitmoz.org",
    "hitmox.net",
    "hitmotop.com",
    "hitmos.fm",
    "music-api.gdstudio.xyz",
];

/// Хост из ссылки: lowercase, без схемы, пути и порта (`https://a.b:8443/x?c` → `a.b`).
pub fn url_host(url: &str) -> String {
    let mut s = url.trim();
    if let Some(i) = s.find("://") {
        s = &s[i + 3..];
    }
    let s = s.split(['/', '?', '#']).next().unwrap_or("");
    // user:pass@host
    let s = s.rsplit('@').next().unwrap_or(s);
    // порт и скобки IPv6-литерала
    let s = s.trim_start_matches('[').split(']').next().unwrap_or(s);
    let s = if s.matches(':').count() == 1 {
        s.split(':').next().unwrap_or(s)
    } else {
        s
    };
    s.to_ascii_lowercase()
}

/// `host` — это `suffix` или его поддомен (`www.youtube.com` ⊂ `youtube.com`),
/// lowercase, порт не мешает.
pub fn host_matches(host: &str, suffix: &str) -> bool {
    let h = url_host(host);
    let s = suffix.trim().to_ascii_lowercase();
    if h.is_empty() || s.is_empty() {
        return false;
    }
    h == s || h.ends_with(&format!(".{s}"))
}

/// Нужен ли прокси этому запросу. Режим «напрямую» — никогда; «весь трафик» —
/// всегда; «авто по доменам» — хост из списка сервисов и не из DIRECT_HOSTS.
pub fn should_use_proxy(mode: &ProxyMode, hosts: &[String], url: &str) -> bool {
    match mode {
        ProxyMode::Direct => false,
        ProxyMode::Global => true,
        ProxyMode::AutoSelective => {
            let host = url_host(url);
            hosts.iter().any(|h| host_matches(&host, h))
                && !DIRECT_HOSTS.iter().any(|h| host_matches(&host, h))
        }
    }
}

// ---------- процессная политика для http.rs ----------

fn policy_slot() -> &'static RwLock<Option<(ProxyMode, Vec<String>)>> {
    static SLOT: OnceLock<RwLock<Option<(ProxyMode, Vec<String>)>>> = OnceLock::new();
    SLOT.get_or_init(|| RwLock::new(None))
}

/// Установить политику «каким доменам ходить через прокси»: [`Settings::load`]
/// ставит её после разбора настроек, [`crate::downloader::Downloader`] — при
/// старте задачи (пер-задачный `proxy_mode` из JobOpts).
pub fn set_proxy_policy(mode: ProxyMode, hosts: Vec<String>) {
    if let Ok(mut slot) = policy_slot().write() {
        *slot = Some((mode, hosts));
    }
}

/// Снимок политики: `None` — ещё не установлена (тогда http.rs ведёт себя как раньше).
pub fn proxy_policy() -> Option<(ProxyMode, Vec<String>)> {
    policy_slot().read().ok().and_then(|slot| slot.clone())
}

/// Какой прокси использовать сервисным запросам: явный `p2p_socks` из настроек
/// (без схемы → `socks5://`), иначе переменные окружения как есть, иначе
/// системный прокси (`http://host:port`).
pub fn detected_proxy_url(s: &Settings) -> Option<String> {
    let raw = s.p2p_socks.trim();
    if !raw.is_empty() {
        return Some(if raw.contains("://") {
            raw.to_string()
        } else {
            format!("socks5://{raw}")
        });
    }
    if let Some((_, val)) = env_any(&[
        "HTTPS_PROXY",
        "https_proxy",
        "ALL_PROXY",
        "all_proxy",
        "HTTP_PROXY",
        "http_proxy",
    ]) {
        return Some(val);
    }
    current_proxy().map(|p| format!("http://{}", p.addr()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses() {
        assert_eq!(
            parse("http://127.0.0.1:10808", 80),
            Some(("127.0.0.1".into(), 10808))
        );
        assert_eq!(
            parse("socks5://u:p@localhost:1080/", 80),
            Some(("localhost".into(), 1080))
        );
        assert_eq!(
            parse("proxy.example.com", 80),
            Some(("proxy.example.com".into(), 80))
        );
        assert_eq!(parse("http://[::1]:3128", 80), Some(("[::1]".into(), 3128)));
    }

    #[test]
    fn errors() {
        assert!(is_proxy_error(
            "ERROR: Unable to download: ('Unable to connect to proxy', ...)"
        ));
        assert!(!is_proxy_error("HTTP Error 403: Forbidden"));
    }

    #[test]
    fn host_matching() {
        assert!(host_matches("youtube.com", "youtube.com"));
        assert!(host_matches("www.youtube.com", "youtube.com"));
        assert!(
            host_matches("Music.YouTube.com", "youtube.com"),
            "lowercase"
        );
        assert!(
            host_matches("music.youtube.com:443", "youtube.com"),
            "порт не мешает"
        );
        assert!(host_matches(
            "https://rr1---sn-x.googlevideo.com/videoplayback",
            "googlevideo.com"
        ));
        assert!(
            !host_matches("notyoutube.com", "youtube.com"),
            "суффикс не посреди имени"
        );
        assert!(!host_matches("youtube.com.evil.io", "youtube.com"));
        assert!(!host_matches("youtube.org", "youtube.com"));
        assert!(!host_matches("", "youtube.com"));
        assert!(!host_matches("youtube.com", ""));
    }

    /// Селективный режим: сервисные домены — через прокси, прямые домены и всё
    /// остальное — без; Direct/Global — как заявлено.
    #[test]
    fn selective_proxy_policy() {
        let hosts = crate::settings::default_proxy_hosts();
        let auto = ProxyMode::AutoSelective;
        assert!(should_use_proxy(
            &auto,
            &hosts,
            "https://www.youtube.com/watch?v=x"
        ));
        assert!(should_use_proxy(
            &auto,
            &hosts,
            "https://rr4---sn-1.googlevideo.com/videoplayback"
        ));
        assert!(should_use_proxy(
            &auto,
            &hosts,
            "https://i.ytimg.com/vi/x/hq.jpg"
        ));
        assert!(should_use_proxy(
            &auto,
            &hosts,
            "https://soundcloud.com/artist/track"
        ));
        // Прямые домены побеждают список сервисов.
        assert!(
            !should_use_proxy(&auto, &hosts, "https://strm.yandex.net/x"),
            "yandex.net — всегда напрямую"
        );
        assert!(!should_use_proxy(
            &auto,
            &hosts,
            "https://api.vk.com/method/x"
        ));
        assert!(!should_use_proxy(
            &auto,
            &hosts,
            "https://hitmotop.com/search"
        ));
        // Всё, чего нет в списке, — напрямую.
        assert!(!should_use_proxy(&auto, &hosts, "https://example.com/x"));
        // Режим «напрямую» и «весь трафик».
        assert!(!should_use_proxy(
            &ProxyMode::Direct,
            &hosts,
            "https://www.youtube.com/"
        ));
        assert!(should_use_proxy(
            &ProxyMode::Global,
            &hosts,
            "https://example.com/x"
        ));
        // DIRECT_HOSTS: полный список из контракта.
        assert_eq!(DIRECT_HOSTS.len(), 10);
        assert!(DIRECT_HOSTS.contains(&"music-api.gdstudio.xyz"));
    }

    #[test]
    fn proxy_policy_roundtrip() {
        // Тест меняет глобальную политику — восстанавливаем прежнее значение.
        let saved = proxy_policy();
        set_proxy_policy(ProxyMode::Direct, vec!["vk.com".into()]);
        let (mode, hosts) = proxy_policy().expect("политика установлена");
        assert_eq!(mode, ProxyMode::Direct);
        assert_eq!(hosts, vec!["vk.com".to_string()]);
        if let Some((m, h)) = saved {
            set_proxy_policy(m, h);
        }
    }
}
