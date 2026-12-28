//! HTTP-запросы программы (списки треков, API Яндекса/Spotify/Deezer, обложки, проверка связи).
//!
//! Раньше всё шло через `curl.exe` из Windows; на Android curl нет, поэтому — свой клиент на `ureq` + rustls
//! (корневые сертификаты встроены, системные не нужны). Поведение как у прежнего curl:
//! - редиректы проходятся (`-L`), сжатие gzip (`--compressed`), общий лимит времени (`--max-time`);
//! - ответ с кодом 4xx/5xx — не ошибка, тело отдаётся как есть (curl без `-f`): API пишут ошибку в JSON;
//! - повтор при временных сбоях (`--retry N --retry-delay 2`): обрыв/таймаут, коды 408, 500, 502–504;
//! - прокси — из `HTTPS_PROXY` / `HTTP_PROXY` / `ALL_PROXY`, как у curl; можно задать явно (`proxy`).
//!
//! Ошибки сети начинаются с «сеть:» — по этому `net::is_network_error` понимает, что запрос надо повторить позже.

use std::io::Read;
use std::path::Path;
use std::time::{Duration, Instant};

use ureq::ResponseExt;

/// Самый большой ответ, который читаем в память (страницы Apple Music — несколько МБ).
const MAX_TEXT: u64 = 64 << 20;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Method {
    Get,
    Post,
}

/// Запрос: `http::get(url).ua(UA).timeout(40).retries(3).text()`.
#[derive(Clone, Debug)]
pub struct Request {
    method: Method,
    url: String,
    headers: Vec<(String, String)>,
    form: Option<Vec<(String, String)>>,
    json_body: Option<String>,
    timeout: u64,
    connect_timeout: Option<u64>,
    retries: u32,
    follow: bool,
    proxy: Option<String>,
    /// явный отказ от прокси: env-политики и системный прокси игнорируются
    direct: bool,
}

pub fn get(url: &str) -> Request {
    Request::new(Method::Get, url)
}

pub fn post(url: &str) -> Request {
    Request::new(Method::Post, url)
}

/// Ответ: код и тело.
#[derive(Debug, Clone)]
pub struct Response {
    pub status: u16,
    pub body: Vec<u8>,
    /// адрес после всех редиректов
    pub url: String,
}

impl Response {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

fn is_transient_status(code: u16) -> bool {
    matches!(code, 408 | 500 | 502 | 503 | 504)
}

impl Request {
    fn new(method: Method, url: &str) -> Self {
        Request {
            method,
            url: url.to_string(),
            headers: Vec::new(),
            form: None,
            json_body: None,
            timeout: 40,
            connect_timeout: None,
            retries: 0,
            follow: true,
            proxy: None,
            direct: false,
        }
    }

    /// Заголовок `Имя: значение`.
    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_string(), value.to_string()));
        self
    }

    /// Заголовок строкой «Имя: значение» (как `curl -H`).
    pub fn header_line(self, line: &str) -> Self {
        match line.split_once(':') {
            Some((k, v)) => self.header(k.trim(), v.trim()),
            None => self,
        }
    }

    pub fn ua(self, ua: &str) -> Self {
        self.header("User-Agent", ua)
    }

    /// `curl -u login:пароль`.
    pub fn basic_auth(self, user: &str, password: &str) -> Self {
        use base64::Engine;
        let token = base64::engine::general_purpose::STANDARD.encode(format!("{user}:{password}"));
        self.header("Authorization", &format!("Basic {token}"))
    }

    /// Тело `application/x-www-form-urlencoded` (`curl --data-urlencode k=v`).
    pub fn form(mut self, pairs: &[(&str, &str)]) -> Self {
        self.form = Some(
            pairs
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        );
        self
    }

    /// Тело `application/json` (GraphQL и другие JSON API).
    pub fn json_body(mut self, value: &serde_json::Value) -> Self {
        self.json_body = Some(value.to_string());
        self
    }

    /// Лимит на весь запрос, секунды (`--max-time`).
    pub fn timeout(mut self, secs: u64) -> Self {
        self.timeout = secs.max(1);
        self
    }

    /// Лимит только на установку соединения, секунды (`--connect-timeout`): мёртвый хост
    /// отпускает запрос быстрее, чем полный таймаут, а глобальный лимит не трогает.
    pub fn connect_timeout(mut self, secs: u64) -> Self {
        self.connect_timeout = Some(secs.max(1));
        self
    }

    /// Сколько раз повторить при временном сбое (`--retry`).
    pub fn retries(mut self, n: u32) -> Self {
        self.retries = n;
        self
    }

    /// Не ходить по редиректам (curl без `-L`).
    pub fn no_follow(mut self) -> Self {
        self.follow = false;
        self
    }

    /// Явный прокси (`http://host:port`, `socks5://…`) вместо переменных окружения.
    pub fn proxy(mut self, proxy: &str) -> Self {
        self.proxy = Some(proxy.to_string());
        self
    }

    /// Без прокси, что бы ни было в окружении (прямые домены селективного режима).
    pub fn direct(mut self) -> Self {
        self.direct = true;
        self
    }

    fn agent(&self, remaining: Duration) -> Result<ureq::Agent, String> {
        let proxy = match &self.proxy {
            Some(p) => Some(ureq::Proxy::new(p).map_err(|e| {
                crate::tr_format!("сеть: прокси {}: {}", "network: proxy {}: {}", p, e)
            })?),
            None if self.direct => None,
            None => {
                let public_read = self.method == Method::Get
                    && !self.headers.iter().any(|(name, _)| {
                        name.eq_ignore_ascii_case("authorization") || name.eq_ignore_ascii_case("cookie")
                    });
                crate::net::request_proxy(&self.url, public_read)
                    .map_err(|e| crate::tr_format!("сеть: прокси: {e}", "network: proxy: {e}"))?
            }
        };
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(remaining))
            .timeout_connect(Some(
                Duration::from_secs(self.connect_timeout.unwrap_or(self.timeout.min(10)).max(1))
                    .min(remaining),
            ))
            .timeout_resolve(Some(remaining.min(Duration::from_secs(5))))
            .timeout_per_read(Some(remaining.min(Duration::from_secs(15))))
            .timeout_per_write(Some(remaining.min(Duration::from_secs(15))))
            .http_status_as_error(false)
            .max_redirects(if self.follow { 10 } else { 0 })
            .save_redirect_history(false)
            .proxy(proxy)
            .build();
        #[cfg(windows)]
        if crate::downloader::music_step_remaining().is_some() {
            return Ok(cancellable_read::agent(config));
        }
        Ok(config.into())
    }

    /// Одна попытка; `sink` получает тело по частям. Возвращает код и итоговый адрес.
    fn once(
        &self,
        sink: &mut dyn FnMut(&mut dyn Read) -> std::io::Result<()>,
        deadline: Instant,
        retry_after: Option<&mut Option<String>>,
    ) -> Result<(u16, String), String> {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() || crate::downloader::music_step_cancelled() {
            return Err(crate::tr_format!("сеть: timed out", "network: timed out"));
        }
        let agent = crate::downloader::register_music_http_agent(self.agent(remaining)?);
        let result = match self.method {
            Method::Get => {
                let mut r = agent.get(&self.url);
                for (k, v) in &self.headers {
                    r = r.header(k, v);
                }
                r.call()
            }
            Method::Post => {
                let mut r = agent.post(&self.url);
                for (k, v) in &self.headers {
                    r = r.header(k, v);
                }
                match (&self.json_body, &self.form) {
                    (Some(body), _) => r
                        .header("Content-Type", "application/json")
                        .send(body.as_str()),
                    (None, Some(f)) => r.send_form(f.iter().map(|(k, v)| (k.as_str(), v.as_str()))),
                    (None, None) => r.send_empty(),
                }
            }
        };
        let mut resp =
            result.map_err(|e| crate::tr_format!("сеть: {}", "network: {}", describe(&e)))?;
        let status = resp.status().as_u16();
        let url = resp.get_uri().to_string();
        if let Some(output) = retry_after {
            let mut values = resp.headers().get_all("retry-after").iter();
            let only = values.next().and_then(|value| value.to_str().ok());
            if values.next().is_none() {
                *output = only
                    .filter(|value| !value.is_empty() && value.len() <= 128)
                    .map(str::to_owned);
            }
        }
        // Never replay a throttled request, including on an incomplete body.
        // Reset the sink in case a preceding transient response had a body.
        if status == 429 {
            let _ = sink(&mut std::io::empty());
            return Ok((status, url));
        }
        let mut reader = DeadlineReader {
            inner: resp.body_mut().with_config().limit(u64::MAX).reader(),
            deadline,
        };
        sink(&mut reader).map_err(|e| crate::tr_format!("сеть: {}", "network: {}", e))?;
        Ok((status, url))
    }

    /// С повторами при временных сбоях.
    fn run(
        &self,
        sink: &mut dyn FnMut(&mut dyn Read) -> std::io::Result<()>,
    ) -> Result<(u16, String), String> {
        let start = Instant::now();
        let mut budget = Duration::from_secs(self.timeout);
        if let Some(source_remaining) = crate::downloader::music_step_remaining() {
            budget = budget.min(source_remaining);
        }
        let deadline = start + budget;
        let mut attempt = 0;
        loop {
            if Instant::now() >= deadline || crate::downloader::music_step_cancelled() {
                return Err(crate::tr_format!("сеть: timed out", "network: timed out"));
            }
            let r = self.once(sink, deadline, None);
            let transient = match &r {
                Ok((code, _)) => is_transient_status(*code),
                Err(_) => true,
            };
            if !transient
                || attempt >= self.retries
                || Instant::now() >= deadline
                || crate::downloader::music_step_cancelled()
            {
                return r;
            }
            attempt += 1;
            let sleep =
                Duration::from_secs(2).min(deadline.saturating_duration_since(Instant::now()));
            let sleep_until = Instant::now() + sleep;
            while Instant::now() < sleep_until {
                if crate::downloader::music_step_cancelled() {
                    return Err(crate::tr_format!("сеть: timed out", "network: timed out"));
                }
                std::thread::sleep(
                    Duration::from_millis(100)
                        .min(sleep_until.saturating_duration_since(Instant::now())),
                );
            }
        }
    }

    /// Ответ целиком (до 64 МБ).
    pub fn send(&self) -> Result<Response, String> {
        let mut body = Vec::new();
        let (status, url) = self.run(&mut |r| {
            body.clear();
            r.take(MAX_TEXT).read_to_end(&mut body).map(|_| ())
        })?;
        Ok(Response { status, body, url })
    }

    /// One metadata poll, even if the request builder configured retries.
    /// Only a single Retry-After value can leave this transport boundary.
    #[doc(hidden)]
    pub fn send_feed_once(
        &self,
        max_bytes: u64,
    ) -> Result<(Response, Option<String>), String> {
        let start = Instant::now();
        let mut budget = Duration::from_secs(self.timeout);
        if let Some(remaining) = crate::downloader::music_step_remaining() {
            budget = budget.min(remaining);
        }
        let mut body = Vec::new();
        let mut retry_after = None;
        let (status, url) = self.once(
            &mut |r| {
                r.take(max_bytes.saturating_add(1)).read_to_end(&mut body)?;
                Ok(())
            },
            start + budget,
            Some(&mut retry_after),
        )?;
        if body.len() as u64 > max_bytes {
            return Err(
                crate::i18n::tr("ответ слишком большой", "response exceeds size limit").into(),
            );
        }
        Ok((Response { status, body, url }, retry_after))
    }

    pub(crate) fn send_limited(&self, max_bytes: u64) -> Result<Response, String> {
        let mut body = Vec::new();
        let (status, url) = self.run(&mut |r| {
            body.clear();
            r.take(max_bytes.saturating_add(1)).read_to_end(&mut body)?;
            Ok(())
        })?;
        if body.len() as u64 > max_bytes {
            return Err(
                crate::i18n::tr("ответ слишком большой", "response exceeds size limit").into(),
            );
        }
        Ok(Response { status, body, url })
    }

    /// Тело ответа текстом (как `curl -s`: код ответа не проверяется).
    pub fn text(&self) -> Result<String, String> {
        self.send().map(|r| r.text())
    }

    /// Тело ответа как JSON.
    pub fn json(&self) -> Result<serde_json::Value, String> {
        let r = self.send()?;
        serde_json::from_slice(&r.body)
            .map_err(|_| {
                crate::tr_format!(
                    "непонятный ответ от {}",
                    "unexpected response from {}",
                    host(&self.url)
                )
            })
    }

    /// Только код ответа (тело не читается целиком).
    pub fn status(&self) -> Result<u16, String> {
        self.run(&mut |r| std::io::copy(&mut r.take(1 << 16), &mut std::io::sink()).map(|_| ()))
            .map(|(s, _)| s)
    }

    /// Адрес после всех редиректов (`curl -w %{url_effective}`): короткие ссылки spotify.link и т. п.
    pub fn final_url(&self) -> Result<String, String> {
        self.run(&mut |r| std::io::copy(&mut r.take(1 << 20), &mut std::io::sink()).map(|_| ()))
            .map(|(_, u)| u)
    }

    /// Only publish complete HTTP 200 responses. Other statuses remain available to callers.
    pub fn download(&self, path: &Path) -> Result<u16, String> {
        self.download_checked(path, |_| Ok(()))
    }

    pub(crate) fn download_checked(
        &self,
        path: &Path,
        validate: impl FnOnce(&Path) -> Result<(), String>,
    ) -> Result<u16, String> {
        let part = crate::downloader::staged::Staged::new(path).map_err(|e| e.to_string())?;
        let (status, _) = self.run(&mut |r| {
            let mut f = std::fs::File::create(&part.0)?;
            std::io::copy(r, &mut f)?;
            Ok(())
        })?;
        if status == 200 {
            validate(&part.0)?;
            part.publish(path, true).map_err(|e| e.to_string())?;
        } else if (200..300).contains(&status) {
            return Err(format!("HTTP {status}"));
        }
        Ok(status)
    }
}

#[cfg(windows)]
mod cancellable_read {
    use std::io;
    use std::time::{Duration, Instant};

    use ureq::unversioned::resolver::DefaultResolver;
    use ureq::unversioned::transport::{
        Buffers, ConnectProxyConnector, ConnectionDetails, Connector, NextTimeout, RustlsConnector,
        SocksConnector, TcpConnector, Transport,
    };

    const CANCEL_POLL_INTERVAL: Duration = Duration::from_millis(250);

    pub(super) fn agent(config: ureq::config::Config) -> ureq::Agent {
        ureq::Agent::with_parts(
            config,
            SocketConnector::default().chain(RustlsConnector::default()),
            DefaultResolver::default(),
        )
    }

    #[derive(Debug, Default)]
    struct SocketConnector {
        socks: SocksConnector,
        proxy: ConnectProxyConnector,
        tcp: TcpConnector,
    }

    impl Connector for SocketConnector {
        type Out = Box<dyn Transport>;

        fn connect(
            &self,
            details: &ConnectionDetails,
            _: Option<()>,
        ) -> Result<Option<Self::Out>, ureq::Error> {
            // Same order as ureq's default connector. Poll the socket below TLS,
            // so a polling timeout cannot interrupt a TLS write or replay HTTP.
            if let Some(socket) = self.socks.connect(details, None::<()>)? {
                return Ok(Some(CancellableRead(socket).boxed()));
            }
            if let Some(tunnel) = self.proxy.connect(details, None::<()>)? {
                // CONNECT opens the proxy socket through this same connector.
                return Ok(Some(tunnel.boxed()));
            }
            Ok(self
                .tcp
                .connect(details, None::<()>)?
                .map(|socket| CancellableRead(socket).boxed()))
        }
    }

    #[derive(Debug)]
    struct CancellableRead<T>(T);

    impl<T: Transport> Transport for CancellableRead<T> {
        fn buffers(&mut self) -> &mut dyn Buffers {
            self.0.buffers()
        }

        fn transmit_output(
            &mut self,
            amount: usize,
            timeout: NextTimeout,
        ) -> Result<(), ureq::Error> {
            self.0.transmit_output(amount, timeout)
        }

        fn await_input(&mut self, timeout: NextTimeout) -> Result<bool, ureq::Error> {
            // On Windows socket shutdown can succeed without waking a read that
            // is already blocked. Check cancellation between short socket waits,
            // keeping ureq's original per-read and request deadlines.
            let budget = timeout.for_read();
            let started = Instant::now();
            loop {
                if crate::downloader::music_step_cancelled() {
                    return Err(io::Error::from(io::ErrorKind::ConnectionAborted).into());
                }
                let remaining = budget.after.saturating_sub(started.elapsed());
                if remaining.is_zero() {
                    return Err(ureq::Error::Timeout(budget.reason));
                }
                let wait = remaining.min(CANCEL_POLL_INTERVAL);
                let result = self.0.await_input(NextTimeout {
                    after: wait.into(),
                    ..budget
                });
                if wait == remaining || !matches!(result, Err(ureq::Error::Timeout(_))) {
                    return result;
                }
            }
        }

        fn is_open(&mut self) -> bool {
            self.0.is_open()
        }
    }
}

struct DeadlineReader<R> {
    inner: R,
    deadline: Instant,
}

impl<R: Read> Read for DeadlineReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if Instant::now() >= self.deadline || crate::downloader::music_step_cancelled() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "timed out",
            ));
        }
        let result = self.inner.read(buf);
        if crate::downloader::music_step_cancelled() {
            return Err(std::io::Error::new(std::io::ErrorKind::Interrupted, "cancelled"));
        }
        result
    }
}

/// Хост из ссылки — для сообщений об ошибках.
pub fn host(url: &str) -> &str {
    url.split("://")
        .nth(1)
        .and_then(|r| r.split('/').next())
        .unwrap_or(url)
}

/// Текст ошибки с ключевыми словами, по которым `net::is_network_error` узнаёт обрыв связи.
fn describe(e: &ureq::Error) -> String {
    match e {
        ureq::Error::Timeout(_) => "timed out".into(),
        ureq::Error::HostNotFound => "failed to resolve host".into(),
        ureq::Error::Io(io) => match io.kind() {
            std::io::ErrorKind::ConnectionRefused => format!("connection refused ({io})"),
            std::io::ErrorKind::ConnectionReset => format!("connection reset ({io})"),
            std::io::ErrorKind::ConnectionAborted => format!("connection aborted ({io})"),
            std::io::ErrorKind::TimedOut => format!("timed out ({io})"),
            _ => io.to_string(),
        },
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    /// Маленький HTTP-сервер на один-несколько запросов: отвечает по очереди готовыми ответами.
    fn serve(responses: Vec<String>) -> (String, std::thread::JoinHandle<Vec<String>>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = format!("http://{}", l.local_addr().unwrap());
        let h = std::thread::spawn(move || {
            let mut seen = Vec::new();
            for resp in responses {
                let (mut s, _) = l.accept().unwrap();
                let mut r = BufReader::new(s.try_clone().unwrap());
                let mut head = String::new();
                let mut len = 0usize;
                loop {
                    let mut line = String::new();
                    r.read_line(&mut line).unwrap();
                    if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                        len = v.trim().parse().unwrap();
                    }
                    if line == "\r\n" || line.is_empty() {
                        break;
                    }
                    head.push_str(&line);
                }
                let mut body = vec![0; len];
                r.read_exact(&mut body).unwrap();
                head.push_str(&String::from_utf8_lossy(&body));
                seen.push(head);
                s.write_all(resp.as_bytes()).unwrap();
            }
            seen
        });
        (addr, h)
    }

    fn ok(body: &str) -> String {
        format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
    }

    #[test]
    fn get_text_headers_and_ua() {
        let (addr, h) = serve(vec![ok("привет")]);
        let t = get(&format!("{addr}/x"))
            .ua("VGD-test")
            .header_line("X-A: 1")
            .text()
            .unwrap();
        assert_eq!(t, "привет");
        let seen = h.join().unwrap();
        let req = seen[0].to_ascii_lowercase();
        assert!(req.starts_with("get /x "));
        assert!(req.contains("user-agent: vgd-test"));
        assert!(req.contains("x-a: 1"));
    }

    #[test]
    fn error_status_is_not_error_and_body_returned() {
        let (addr, h) = serve(vec!["HTTP/1.1 404 Not Found\r\nContent-Length: 15\r\nConnection: close\r\n\r\n{\"error\":\"no\"}\n".into()]);
        let r = get(&addr).send().unwrap();
        assert_eq!(r.status, 404);
        assert!(r.text().contains("error"));
        h.join().unwrap();
    }

    #[test]
    fn feed_retry_after_first_429_with_delta_or_date() {
        for retry_after in ["120", "Fri, 18 Dec 2026 03:00:00 GMT"] {
            let line = format!("HTTP/1.1 429 Too Many Requests\r\nRetry-After: {retry_after}\r\nX-Private: not-copied\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}");
            let (addr, server) = serve(vec![line]);
            let (response, received) = get(&addr).retries(2).send_feed_once(1).unwrap();
            assert_eq!(response.status, 429);
            assert!(response.body.is_empty());
            assert_eq!(received.as_deref(), Some(retry_after));
            assert_eq!(server.join().unwrap().len(), 1);
        }
    }

    #[test]
    fn http_429_is_not_replayed_on_truncated_body() {
        let line = "HTTP/1.1 429 Too Many Requests\r\nRetry-After: 120\r\nContent-Length: 99\r\nConnection: close\r\n\r\n".to_string();
        let (addr, server) = serve(vec![line]);
        let response = get(&addr).retries(2).send().unwrap();
        assert_eq!(response.status, 429);
        assert!(response.body.is_empty());
        assert_eq!(server.join().unwrap().len(), 1);
    }

    #[test]
    fn retries_on_503_then_ok() {
        let busy =
            "HTTP/1.1 503 Busy\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string();
        let (addr, h) = serve(vec![busy, ok("{\"a\":1}")]);
        let v = get(&addr).retries(2).json().unwrap();
        assert_eq!(v["a"], 1);
        assert_eq!(h.join().unwrap().len(), 2);
    }

    #[test]
    fn post_form_and_basic_auth() {
        let (addr, h) = serve(vec![ok("{}")]);
        post(&addr)
            .basic_auth("id", "secret")
            .form(&[("grant_type", "client_credentials"), ("q", "а б")])
            .text()
            .unwrap();
        let req = h.join().unwrap().remove(0);
        assert!(req.starts_with("POST "));
        assert!(req.contains("Basic aWQ6c2VjcmV0"), "{req}");
        assert!(
            req.contains("grant_type=client_credentials&q=%D0%B0+%D0%B1")
                || req.contains("q=%D0%B0%20%D0%B1"),
            "{req}"
        );
    }

    #[test]
    fn post_json_body_and_content_type() {
        let (addr, h) = serve(vec![ok("{\"data\":1}")]);
        let v = post(&addr)
            .json_body(&serde_json::json!({"query": "query { x }", "variables": {"ids": ["1"]}}))
            .json()
            .unwrap();
        assert_eq!(v["data"], 1);
        let req = h.join().unwrap().remove(0);
        assert!(req.starts_with("POST "));
        assert!(req
            .to_ascii_lowercase()
            .contains("content-type: application/json"));
        assert!(req.contains("\"query\":\"query { x }\""), "{req}");
        assert!(req.contains("\"ids\":[\"1\"]"), "{req}");
    }

    #[test]
    fn follows_redirect_and_reports_final_url() {
        let (addr, h) = serve(vec![
            "HTTP/1.1 302 Found\r\nLocation: /final?x=1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into(),
            ok("done"),
        ]);
        let u = get(&format!("{addr}/short")).final_url().unwrap();
        assert!(u.ends_with("/final?x=1"), "{u}");
        h.join().unwrap();
    }

    #[test]
    fn download_preserves_original_until_validated() {
        let dir = std::env::temp_dir().join(format!("vgd-ia-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("track.flac");
        std::fs::write(&path, b"original").unwrap();
        let (addr, h) = serve(vec![
            "HTTP/1.1 404 Not Found\r\nContent-Length: 3\r\nConnection: close\r\n\r\n404".into(),
            ok("<html>error</html>"),
            ok("fLaCpayload"),
        ]);
        for _ in 0..2 {
            assert!(crate::ia_dl::download(&addr, &path).is_err());
            assert_eq!(std::fs::read(&path).unwrap(), b"original");
            assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        }
        crate::ia_dl::download(&addr, &path).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"fLaCpayload");
        h.join().unwrap();
        let (addr, h) = serve(vec![
            "HTTP/1.1 200 OK\r\nContent-Length: 100\r\nConnection: close\r\n\r\nfLaCshort".into(),
        ]);
        assert!(get(&addr).retries(0).download(&path).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"fLaCpayload");
        h.join().unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn download_writes_file() {
        let (addr, h) = serve(vec![ok("0123456789")]);
        let p = std::env::temp_dir().join(format!("vgd-http-{}.bin", std::process::id()));
        get(&addr).download(&p).unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"0123456789");
        let _ = std::fs::remove_file(&p);
        h.join().unwrap();
    }

    #[test]
    fn refused_is_network_error() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = format!("http://{}", l.local_addr().unwrap());
        drop(l);
        let e = get(&addr).timeout(5).text().unwrap_err();
        assert!(crate::net::is_network_error(&e), "{e}");
    }
}

#[cfg(test)]
mod live {
    /// Настоящий HTTPS (TLS, gzip, редирект): `cargo test -p vgd-core --lib -- --ignored live_`.
    #[test]
    #[ignore]
    fn live_https() {
        let v = super::get("https://api.deezer.com/search?q=daft%20punk&limit=1")
            .timeout(20)
            .json()
            .unwrap();
        assert!(v["data"].is_array(), "{v}");
        assert!(crate::net::online());
    }
}
