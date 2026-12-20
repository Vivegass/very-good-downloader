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
fn system_proxy_entry() -> Option<(Proxy, &'static str)> {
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
    let (pick, scheme) = if server.contains('=') {
        let parts: Vec<(&str, &str)> = server
            .split(';')
            .filter_map(|p| p.split_once('='))
            .collect();
        ["https", "http", "socks"]
            .iter()
            .find_map(|&want| {
                parts
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case(want))
                    .map(|(_, v)| (*v, if want == "socks" { "socks5h" } else { "http" }))
            })?
    } else {
        let scheme = if server.starts_with("socks5://") || server.starts_with("socks5h://") {
            "socks5h"
        } else {
            "http"
        };
        (server.as_str(), scheme)
    };
    let default_port = if scheme == "http" { 80 } else { 1080 };
    let (host, port) = parse(pick, default_port)?;
    Some((
        Proxy {
            host,
            port,
            source: crate::i18n::tr("системный прокси Windows", "Windows system proxy").into(),
        },
        scheme,
    ))
}

#[cfg(not(windows))]
fn system_proxy_entry() -> Option<(Proxy, &'static str)> {
    None
}

fn system_proxy() -> Option<Proxy> {
    system_proxy_entry().map(|(proxy, _)| proxy)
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
    [
        "https://www.youtube.com/generate_204",
        "https://www.gstatic.com/generate_204",
    ]
    .iter()
    .any(|url| {
        // The HTTP client already applies the job's route for each probe.
        let r = crate::http::get(url).timeout(8).no_follow();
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

// A synchronous job owns its route, including an explicitly empty proxy address.
// Worker boundaries copy the snapshot; pooled threads restore their previous route.
#[derive(Clone)]
struct JobRoute {
    mode: ProxyMode,
    hosts: Vec<String>,
    proxy: Option<String>,
}

thread_local! {
    static JOB_ROUTE: std::cell::RefCell<Option<JobRoute>> = const { std::cell::RefCell::new(None) };
}

fn with_route<T>(route: Option<JobRoute>, run: impl FnOnce() -> T) -> T {
    struct Restore(Option<JobRoute>);
    impl Drop for Restore {
        fn drop(&mut self) {
            JOB_ROUTE.replace(self.0.take());
        }
    }
    let _restore = Restore(JOB_ROUTE.replace(route));
    run()
}

pub(crate) fn with_job_proxy<T>(
    mode: ProxyMode,
    hosts: Vec<String>,
    raw: &str,
    run: impl FnOnce() -> T,
) -> T {
    with_route(Some(JobRoute { mode, hosts, proxy: normalize_proxy(raw) }), run)
}

pub(crate) fn inherit_proxy<T>(run: impl FnOnce() -> T) -> impl FnOnce() -> T {
    let route = JOB_ROUTE.with_borrow(Clone::clone);
    move || with_route(route, run)
}

fn policy_slot() -> &'static RwLock<Option<(ProxyMode, Vec<String>)>> {
    static SLOT: OnceLock<RwLock<Option<(ProxyMode, Vec<String>)>>> = OnceLock::new();
    SLOT.get_or_init(|| RwLock::new(None))
}

/// Default for requests outside a download job.
pub fn set_proxy_policy(mode: ProxyMode, hosts: Vec<String>) {
    if let Ok(mut slot) = policy_slot().write() {
        *slot = Some((mode, hosts));
    }
}

/// Снимок политики: `None` — ещё не установлена (тогда http.rs ведёт себя как раньше).
pub fn proxy_policy() -> Option<(ProxyMode, Vec<String>)> {
    if let Some(policy) = JOB_ROUTE.with_borrow(|r| r.as_ref().map(|r| (r.mode, r.hosts.clone()))) {
        return Some(policy);
    }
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
    system_proxy_entry().map(|(proxy, scheme)| format!("{scheme}://{}", proxy.addr()))
}

fn configured_proxy_slot() -> &'static RwLock<Option<String>> {
    static SLOT: OnceLock<RwLock<Option<String>>> = OnceLock::new();
    SLOT.get_or_init(|| RwLock::new(None))
}

/// Keep the explicitly configured service proxy available to first-party HTTP
/// requests without making callers depend on settings storage or AppData.
pub fn set_configured_proxy(raw: &str) {
    if let Ok(mut slot) = configured_proxy_slot().write() {
        *slot = normalize_proxy(raw);
    }
}

pub(crate) fn proxy_endpoint(s: &Settings) -> Option<Proxy> {
    if s.p2p_socks.trim().is_empty() {
        return current_proxy();
    }
    let url = detected_proxy_url(s)?;
    let (host, port) = parse(&url, if url.starts_with("socks") { 1080 } else { 80 })?;
    Some(Proxy { host, port, source: "VGD".into() })
}

fn normalize_proxy(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty() {
        None
    } else if raw.contains("://") {
        Some(raw.to_string())
    } else {
        Some(format!("socks5://{raw}"))
    }
}

#[cfg(windows)]
const LOCAL_SOCKS: &str = "socks5h://127.0.0.1:10808";

// Explicit per-profile opt-in for a local tunnel. Never infer consent from
// an open port for OAuth. Direct and Global keep their existing semantics.
#[cfg(windows)]
fn yandex_local_route(root: &std::path::Path, url: &str, mode: Option<&ProxyMode>) -> bool {
    matches!(mode, None | Some(ProxyMode::AutoSelective))
        && (url == "https://oauth.yandex.ru/device/code"
            || url == "https://oauth.yandex.ru/token"
            || url == "https://login.yandex.ru/info?format=json"
            || url.starts_with("https://api.music.yandex.net/"))
        && root.join("yandex-local-socks5-10808").is_file()
}

/// Proxy routing for an HTTP request. `None` intentionally means direct,
/// including an explicit Direct/selective-bypass decision.
pub(crate) fn request_proxy(url: &str, public_read: bool) -> Result<Option<ureq::Proxy>, ureq::Error> {
    let policy = proxy_policy();
    #[cfg(windows)]
    if url.contains("yandex.") && yandex_local_route(
        &crate::appinfo::data_dir(), url, policy.as_ref().map(|(mode, _)| mode),
    ) {
        return ureq::Proxy::new(LOCAL_SOCKS).map(Some);
    }
    if let Some((mode, hosts)) = &policy {
        if !should_use_proxy(mode, hosts, url) {
            return Ok(None);
        }
        let configured = JOB_ROUTE.with_borrow(|r| r.as_ref().map(|r| r.proxy.clone()))
            .unwrap_or_else(|| configured_proxy_slot().read().ok().and_then(|slot| slot.clone()));
        if let Some(proxy) = configured {
            return ureq::Proxy::new(&proxy).map(Some);
        }
    }
    if let Some(proxy) = ureq::Proxy::try_from_env() {
        return Ok(Some(proxy));
    }
    if let Some((proxy, scheme)) = system_proxy_entry() {
        return ureq::Proxy::new(&format!("{scheme}://{}", proxy.addr())).map(Some);
    }
    if public_read && policy.is_some_and(|(mode, _)| mode == ProxyMode::AutoSelective) {
        return spotify_local_proxy(url);
    }
    Ok(None)
}

#[cfg(windows)]
fn spotify_local_proxy(url: &str) -> Result<Option<ureq::Proxy>, ureq::Error> {
    use std::io::{Read, Write};
    use std::net::{Ipv4Addr, SocketAddrV4};

    // TUN-only setups can expose this SOCKS listener without exporting proxy settings.
    // Probe only for public Spotify metadata and assets, never for account requests.
    if !spotify_public_resource(url) {
        return Ok(None);
    }
    let host = url_host(url);
    if env_any(&["NO_PROXY", "no_proxy"]).is_some_and(|(_, exceptions)| {
        exceptions.split(',').map(str::trim).any(|entry| {
            entry == "*"
                || host.eq_ignore_ascii_case(entry)
                || entry.trim_start_matches('*').strip_prefix('.')
                    .is_some_and(|suffix| !host.eq_ignore_ascii_case(suffix) && host_matches(&host, suffix))
        })
    }) {
        return Ok(None);
    }
    let budget = crate::downloader::music_step_remaining().unwrap_or(Duration::from_millis(100));
    let timeout = budget.min(Duration::from_millis(100));
    if timeout.is_zero() {
        return Ok(None);
    }
    let addr = SocketAddrV4::new(Ipv4Addr::LOCALHOST, 10808);
    let Ok(mut socket) = TcpStream::connect_timeout(&addr.into(), timeout) else {
        return Ok(None);
    };
    let mut reply = [0; 2];
    if socket.set_read_timeout(Some(timeout)).is_ok()
        && socket.set_write_timeout(Some(timeout)).is_ok()
        && socket.write_all(&[5, 1, 0]).is_ok()
        && socket.read_exact(&mut reply).is_ok()
        && reply == [5, 0]
    {
        ureq::Proxy::new(LOCAL_SOCKS).map(Some)
    } else {
        Ok(None)
    }
}

#[cfg(not(windows))]
fn spotify_local_proxy(_: &str) -> Result<Option<ureq::Proxy>, ureq::Error> {
    Ok(None)
}

#[cfg(any(windows, test))]
fn spotify_public_resource(url: &str) -> bool {
    let Some((authority, path)) = url.strip_prefix("https://").and_then(|rest| rest.split_once('/')) else {
        return false;
    };
    match authority {
        "open.spotify.com" => path.starts_with("embed/") || path.starts_with("oembed?"),
        "i.scdn.co" | "image-cdn-fa.spotifycdn.com" => path.starts_with("image/"),
        "p.scdn.co" => path.starts_with("mp3-preview/"),
        _ => false,
    }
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
        assert!(should_use_proxy(
            &auto,
            &hosts,
            "https://image-cdn.fa.spotifycdn.com/image/cover"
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
        // Explicit custom host lists replace defaults rather than extending them.
        assert!(!should_use_proxy(
            &auto,
            &["example.org".into()],
            "https://i.scdn.co/image"
        ));
        assert!(should_use_proxy(
            &auto,
            &["example.org".into()],
            "https://example.org/item"
        ));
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
        // DIRECT_HOSTS: остальные прямые домены не изменились.
        assert_eq!(
            DIRECT_HOSTS,
            &[
                "yandex.ru",
                "yandex.net",
                "vk.com",
                "vkuseraudio.net",
                "zvuk.com",
                "hitmoz.org",
                "hitmox.net",
                "hitmotop.com",
                "hitmos.fm",
            ]
        );
    }

    static POLICY_TEST: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn job_proxy_isolated_from_direct_and_settings_defaults() {
        let _lock = POLICY_TEST.lock().unwrap();
        let previous = proxy_policy();
        let barrier = std::sync::Barrier::new(2);
        let url = "https://example.invalid/";
        std::thread::scope(|scope| {
            scope.spawn(|| with_job_proxy(ProxyMode::Direct, vec![], "", || {
                barrier.wait();
                let defaults = Settings::default();
                set_proxy_policy(defaults.proxy_mode, defaults.effective_proxy_hosts());
                barrier.wait();
                assert!(request_proxy(url, false).unwrap().is_none());
            }));
            with_job_proxy(ProxyMode::Global, vec![], "127.0.0.1:12345", || {
                barrier.wait();
                barrier.wait();
                assert!(request_proxy(url, false).unwrap().is_some());
                scope.spawn(inherit_proxy(|| {
                    assert_eq!(proxy_policy().unwrap().0, ProxyMode::Global);
                    assert!(request_proxy(url, false).unwrap().is_some());
                })).join().unwrap();
            });
        });
        *policy_slot().write().unwrap() = previous;
    }

    #[test]
    fn proxy_policy_roundtrip() {
        let _lock = POLICY_TEST.lock().unwrap();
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

    #[test]
    fn configured_proxy_normalizes_bare_socks_address() {
        let saved = configured_proxy_slot()
            .read()
            .ok()
            .and_then(|slot| slot.clone());
        set_configured_proxy("127.0.0.1:10808");
        assert_eq!(
            configured_proxy_slot().read().unwrap().as_deref(),
            Some("socks5://127.0.0.1:10808")
        );
        if let Ok(mut slot) = configured_proxy_slot().write() {
            *slot = saved;
        }
    }

    #[test]
    #[cfg(windows)]
    fn yandex_local_proxy_requires_profile_opt_in() {
        let root = std::env::temp_dir().join(format!("vgd-yandex-route-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let file = root.join("yandex-local-socks5-10808");
        let oauth = "https://oauth.yandex.ru/device/code";
        assert!(!yandex_local_route(&root, oauth, None));
        std::fs::write(&file, b"").unwrap();
        let enabled = yandex_local_route(&root, oauth, None);
        let auto = Some(&ProxyMode::AutoSelective);
        let token = yandex_local_route(&root, "https://oauth.yandex.ru/token", auto);
        let identity = yandex_local_route(&root, "https://login.yandex.ru/info?format=json", auto);
        let music = yandex_local_route(&root, "https://api.music.yandex.net/account/status", auto);
        let direct = yandex_local_route(&root, oauth, Some(&ProxyMode::Direct));
        let outside = ["http://oauth.yandex.ru/token", "https://oauth.yandex.ru.example/token",
            "https://oauth.yandex.ru@wrong.example/token", "https://open.spotify.com/"].iter()
            .any(|url| yandex_local_route(&root, url, auto));
        std::fs::remove_file(file).unwrap();
        std::fs::remove_dir(root).unwrap();
        assert!(enabled && token && identity && music);
        assert!(!direct && !outside);
    }

    #[test]
    fn local_spotify_proxy_is_limited_to_public_endpoints() {
        assert!(spotify_public_resource("https://open.spotify.com/embed/track/id"));
        assert!(spotify_public_resource("https://open.spotify.com/oembed?url=x"));
        assert!(spotify_public_resource("https://p.scdn.co/mp3-preview/id"));
        assert!(spotify_public_resource("https://image-cdn-fa.spotifycdn.com/image/id"));
        assert!(!spotify_public_resource("https://accounts.spotify.com/api/token"));
        assert!(!spotify_public_resource("https://api.spotify.com/v1/tracks/id"));
        assert!(!spotify_public_resource("https://i.scdn.co.example.org/image/id"));
        assert!(!spotify_public_resource("https://user@open.spotify.com/embed/track/id"));
    }
}
