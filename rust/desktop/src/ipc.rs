//! Связь с браузером и вторым запуском программы, а также LAN bridge с телефоном.
//!
//! * Окно слушает `127.0.0.1:38517`. Расширение браузера шлёт туда `POST /add` со ссылкой —
//!   загрузка начинается сразу, без лишних окон.
//! * Если окно не запущено, расширение открывает ссылку `vgd://add?url=…`: Windows запускает
//!   программу (протокол `vgd` регистрируется в HKCU при каждом запуске окна и установщиком).
//! * Второй запуск программы не открывает второе окно, а передаёт ссылки первому.
//!   Первый узнаётся по именованному мьютексу Windows (`single_instance`), который ставится
//!   в самом начале `main`, а порт занимается сразу за ним — ещё до создания окна egui.
//!   Ссылки, пришедшие до появления окна, ждут в канале (`Incoming`).
//! * `POST /add` отвечает номером заявки (`ticket`); по `GET /status?t=N` расширение и Spotify
//!   узнают, что с ней: `queued` → `running` → `done` / `error`.
//! * LAN bridge (opt-in, `lan_bridge_enabled`): listener на всех интерфейсах. С чужих адресов
//!   любой запрос (включая legacy и `/lan/*`) требует `Authorization: Bearer <lan_paired_token>`,
//!   иначе 403. Парование телефона: `POST /pair` с одноразовым кодом из QR (`lan.rs`).

use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::time::Duration;

use crate::appinfo::APP_VERSION;
use crate::lan;
use crate::i18n::tr;

pub const PORT: u16 = 38517;

/// Версия расширения, которое последним дало о себе знать (`POST /hello`).
static EXTENSION: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

pub fn extension_version() -> Option<String> {
    EXTENSION.lock().ok().and_then(|v| v.clone())
}

// ---------- LAN bridge (телефон ↔ ПК, см. `lan.rs`) ----------

/// paired token в памяти: читается по каждому запросу, обновляется при удачной паре.
static LAN_TOKEN: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
/// Одноразовые коды пары, которые показывает QR (окно настроек).
static PAIR_CODES: std::sync::Mutex<lan::PairCodes> = std::sync::Mutex::new(Vec::new());

/// Текущий paired token (для UI). Пустой — bridge ещё не парился.
pub fn lan_token() -> String {
    LAN_TOKEN.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

fn set_lan_token(token: String) {
    *LAN_TOKEN.lock().unwrap_or_else(|e| e.into_inner()) = token;
}

/// Unix-секунды (для TTL одноразовых кодов).
fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Only credentials paired with the current TLS identity survive a restart.
pub fn ensure_lan_token() -> String {
    let s = crate::settings::Settings::load();
    let t = if !s.lan_cert_pin.is_empty() && lan::tls_cert_pin().is_ok_and(|pin| pin == s.lan_cert_pin) {
        s.lan_paired_token
    } else {
        String::new()
    };
    set_lan_token(t.clone());
    t
}

pub fn revoke_pair() -> std::io::Result<()> {
    let save = PAIR_SAVE.lock().unwrap_or_else(|e| e.into_inner());
    PAIR_CODES.lock().unwrap_or_else(|e| e.into_inner()).clear();
    save("")?;
    set_lan_token(String::new());
    Ok(())
}

/// Свежий одноразовый код для QR (старые просроченные сгорают).
pub fn new_pair_code() -> String {
    let code = lan::new_pair_code(
        &mut PAIR_CODES.lock().unwrap_or_else(|e| e.into_inner()),
        now(),
    );
    code
}

/// Сохранить paired token в settings.json (одна точка — тесты подменяют на «никуда»).
type PairSave = fn(&str) -> std::io::Result<()>;
static PAIR_SAVE: std::sync::Mutex<PairSave> = std::sync::Mutex::new(save_lan_token);

fn save_lan_token(token: &str) -> std::io::Result<()> {
    let mut s = crate::settings::Settings::load();
    s.lan_paired_token = token.to_string();
    s.lan_cert_pin = lan::tls_cert_pin()?;
    s.save()
}

/// Загрузка настроек для эндпоинта `/cookies` (одна точка): в проде — реальный
/// settings.json, в тестах — явные дефолтные настройки. Иначе тест `unwanted`
/// зависит от живого `%APPDATA%` разработчика: включённый там `bc_acc: true`
/// ломает ожидание `unwanted` на чистой машине/CI наоборот.
static SETTINGS_LOADER: std::sync::Mutex<fn() -> crate::settings::Settings> =
    std::sync::Mutex::new(load_real_settings);

fn load_real_settings() -> crate::settings::Settings {
    crate::settings::Settings::load()
}

/// Дефолтные настройки для тестов кук: все галочки аккаунтов выключены.
#[cfg(test)]
fn default_settings() -> crate::settings::Settings {
    crate::settings::Settings::default()
}

fn load_settings() -> crate::settings::Settings {
    let loader = *SETTINGS_LOADER.lock().unwrap_or_else(|e| e.into_inner());
    loader()
}

/// Телефон прислал код из QR: проверить, сжечь, выдать новый paired token (одноразовый код
/// больше нельзя использовать). `device_name` — имя телефона для журнала.
pub fn pair_with_code(one_time_code: &str, device_name: &str) -> Result<String, &'static str> {
    let save = PAIR_SAVE.lock().unwrap_or_else(|e| e.into_inner());
    let ok = lan::take_pair_code(
        &mut PAIR_CODES.lock().unwrap_or_else(|e| e.into_inner()),
        one_time_code,
        now(),
    );
    if !ok {
        return Err(tr("код не найден, просрочен или уже использован", "code not found, expired or already used"));
    }
    let token = lan::new_token();
    save(&token).map_err(|_| tr("не удалось сохранить пару", "could not save pairing"))?;
    set_lan_token(token.clone());
    let _ = lan::short_device(device_name); // имя телефона попадает в журнал у вызывающего
    Ok(token)
}

/// Авторизация запроса с чужого адреса: `Authorization: Bearer <token>` и постоянное сравнение.
/// `peer` — адрес клиента; loopback пропускается без токена (legacy-расширения и Spotify).
fn authorized(peer: IpAddr, req: &Request, token: &str) -> bool {
    peer.is_loopback()
        || bearer_token(req).is_some_and(|t| lan::ct_eq(t, token) && !token.is_empty())
}

/// `Authorization: Bearer …` → содержимое после схемы (регистр схемы не важен).
fn bearer_token(req: &Request) -> Option<&str> {
    let mut parts = single_header(req, "authorization")?.split_ascii_whitespace();
    let scheme = parts.next()?;
    let token = parts.next()?;
    (scheme.eq_ignore_ascii_case("bearer") && token.is_ascii() && parts.next().is_none())
        .then_some(token)
}

/// Что пришло извне: ссылки (с номером заявки, если пришли по сети) или «покажи окно».
#[derive(Debug, Clone, PartialEq)]
pub enum Incoming {
    Mcp(crate::mcp::Request),
    Add {
        urls: Vec<String>,
        ticket: Option<u64>,
    },
    Show,
}

/// Заявки `POST /add`: номер → (состояние, пояснение). Последние 300.
struct TicketProof { verifier: String, origin: String }

static TICKETS: std::sync::Mutex<Vec<(u64, &'static str, String, serde_json::Value, Option<TicketProof>)>> =
    std::sync::Mutex::new(Vec::new());
static NEXT_TICKET: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn new_ticket() -> u64 {
    let t = NEXT_TICKET.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    set_ticket(t, "queued", "");
    t
}

/// Обновить состояние заявки: `queued`, `running`, `done`, `error`.
pub fn set_ticket(t: u64, state: &'static str, text: &str) {
    store_ticket(
        t,
        state,
        text,
        if state == "done" { "completed" } else { state },
        None,
        None,
    );
}

pub fn update_queue_ticket(t: u64, q: &crate::queue::Queue, ids: &[u64]) -> bool {
    use crate::queue::{batch::Totals, State, TicketState};
    let mut sum = Totals::default();
    let mut known = !ids.is_empty();
    let mut waiting = false;
    let mut cause = None;
    let mut any_ok = false;
    let mut failed = false;
    for id in ids {
        let Some(j) = q.job(*id) else {
            known = false;
            failed = true;
            continue;
        };
        if j.state == State::Paused && j.stage == "wait" {
            waiting = true;
            cause = Some(match (cause, q.deferred_epoch(*id), q.review_required(*id)) {
                (Some("unknown"), _, _) | (_, None | Some(None), false) => "unknown",
                (Some("review_required"), _, _) | (_, _, true) => "review_required",
                (_, Some(Some(_)), _) => "known",
            });
        }
        if let Some(b) = j.batch.totals() {
            sum.add(b);
            any_ok |= b.successful > 0;
            failed |= b.successful < b.total;
        } else {
            known = false;
            any_ok |= j.state == State::Done;
        }
        failed |= matches!(j.state, State::Error | State::Cancelled);
    }
    let (legacy, text, state) = match q.ticket_state(ids) {
        TicketState::Running(p) => ("running", format!("{p:.0}%"), "running"),
        TicketState::Queued if waiting => ("queued", String::new(), "deferred"),
        TicketState::Queued => ("queued", String::new(), "queued"),
        TicketState::Done(m) if !failed => ("done", m, "completed"),
        TicketState::Done(m) | TicketState::Error(m) => {
            ("error", m, if any_ok { "partial" } else { "error" })
        }
    };
    store_ticket(t, legacy, &text, state, known.then_some(sum), cause);
    matches!(state, "queued" | "running" | "deferred")
}

fn store_ticket(
    t: u64,
    legacy: &'static str,
    text: &str,
    detail: &'static str,
    totals: Option<crate::queue::batch::Totals>,
    cause: Option<&str>,
) {
    let queue = serde_json::json!({
        "version":1,"ticket":t,"state":detail,"totals":totals,"deferredCause":cause,
        "availability":if totals.is_some() {"available"} else {"unknown"},
        "result":(!matches!(detail,"queued"|"running"|"deferred")).then_some(detail)
    });
    let state = legacy;
    let Ok(mut v) = TICKETS.lock() else { return };
    let text: String = text.chars().take(200).collect();
    match v.iter_mut().find(|e| e.0 == t) {
        Some(e) => {
            e.1 = state;
            e.2 = text;
            e.3 = queue;
        }
        None => {
            v.push((t, state, text, queue, None));
            if v.len() > 300 {
                v.remove(0);
            }
        }
    }
}

fn trusted_popup(req: &Request, local: bool, configured: Option<&str>) -> bool {
    let Some(origin) = single_header(req, "origin") else {
        return false;
    };
    local
        && single_header(req, "host") == Some(LOCAL_VGD_HOST)
        && single_header(req, "x-vgd") == Some("1")
        && Some(origin) == configured
        && ["chrome-extension://", "moz-extension://", "extension://"]
            .iter()
            .any(|prefix| {
                origin.strip_prefix(prefix).is_some_and(|id| {
                    !id.is_empty() && id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
                })
            })
}

// Proof-of-possession for the aggregate of an accepted browser ticket.
fn extension_origin(origin: &str) -> bool {
    if let Some(id) = origin.strip_prefix("chrome-extension://") {
        return id.len() == 32 && id.bytes().all(|c| matches!(c, b'a'..=b'p'));
    }
    origin.strip_prefix("moz-extension://").is_some_and(|id| {
        id.len() == 36 && id.bytes().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => c == b'-',
            _ => c.is_ascii_digit() || matches!(c, b'a'..=b'f'),
        })
    })
}
fn hex_32(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
}
fn header_count(req: &Request, name: &str) -> usize {
    req.headers.iter().filter(|(k, _)| k.eq_ignore_ascii_case(name)).count()
}
fn ticket_proof_binding(req: &Request, peer: IpAddr, value: &serde_json::Value) -> Option<TicketProof> {
    let origin = single_header(req, "Origin").filter(|o| extension_origin(o))?;
    let verifier = value.get("statusVerifier")?.as_str().filter(|s| hex_32(s))?;
    (peer.is_loopback() && req.path == "/add" &&
        single_header(req, "Host") == Some(LOCAL_VGD_HOST) &&
        single_header(req, "X-VGD") == Some("1"))
        .then(|| TicketProof { verifier: verifier.to_owned(), origin: origin.to_owned() })
}
fn bind_ticket_proof(t: u64, proof: TicketProof) -> bool {
    let Ok(mut entries) = TICKETS.lock() else { return false; };
    let Some(entry) = entries.iter_mut().find(|e| e.0 == t) else { return false; };
    if entry.4.is_some() { return false; }
    entry.4 = Some(proof);
    true
}
fn private_queue_ticket(req: &Request, peer: IpAddr) -> Option<serde_json::Value> {
    use sha2::{Digest, Sha256};
    if !peer.is_loopback() || req.method != "GET" || !req.body.is_empty()
        || single_header(req, "Host") != Some(LOCAL_VGD_HOST)
        || single_header(req, "X-VGD") != Some("1")
        || header_count(req, "Origin") > 1 { return None; }
    let origin = single_header(req, "Origin");
    if origin.is_some_and(|o| !extension_origin(o)) { return None; }
    let id = req.path.strip_prefix("/queue-status?t=")?;
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) { return None; }
    let t: u64 = id.parse().ok()?;
    if t == 0 { return None; }
    let proof = single_header(req, "X-VGD-Status-Proof").filter(|s| hex_32(s))?;
    let digest = hex::encode(Sha256::digest(hex::decode(proof).ok()?));
    let tickets = TICKETS.lock().ok()?;
    let entry = tickets.iter().find(|e| e.0 == t)?;
    let bound = entry.4.as_ref()?;
    if origin.is_some_and(|o| o != bound.origin) || !lan::ct_eq(&digest, &bound.verifier) { return None; }
    Some(serde_json::json!({"state":entry.1,"queue":entry.3}))
}
fn queue_preflight(req: &Request, peer: IpAddr) -> Option<&str> {
    let origin = single_header(req, "Origin").filter(|o| extension_origin(o))?;
    let headers = single_header(req, "Access-Control-Request-Headers")?;
    let names: Vec<_> = headers.split(',').map(|s| s.trim().to_ascii_lowercase()).collect();
    (peer.is_loopback() && req.method == "OPTIONS" && req.body.is_empty()
        && single_header(req, "Host") == Some(LOCAL_VGD_HOST)
        && single_header(req, "Access-Control-Request-Method") == Some("GET")
        && names.len() == 2 && names.iter().any(|s| s == "x-vgd")
        && names.iter().any(|s| s == "x-vgd-status-proof"))
        .then_some(origin)
}
fn handle_private_queue(conn: &mut impl Write, req: &Request, peer: IpAddr) {
    // Separate from the legacy CORS handler. Exact extension origins only.
    let (status, cors, body) = if let Some(origin) = queue_preflight(req, peer) {
        ("204 No Content", Some(origin), String::new())
    } else if let Some(body) = private_queue_ticket(req, peer) {
        ("200 OK", single_header(req, "Origin"), body.to_string())
    } else {
        ("403 Forbidden", None, "{}".to_owned())
    };
    let cors = cors.map(|origin| format!(
        "Access-Control-Allow-Origin: {origin}\r\nAccess-Control-Allow-Methods: GET, OPTIONS\r\nAccess-Control-Allow-Headers: X-VGD, X-VGD-Status-Proof\r\nAccess-Control-Allow-Private-Network: true\r\nVary: Origin\r\n"
    )).unwrap_or_default();
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nCache-Control: no-store\r\n{cors}Content-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()
    );
    let _ = conn.write_all(response.as_bytes());
    let _ = conn.flush();
}

fn ticket(t: u64) -> Option<(&'static str, String, serde_json::Value)> {
    TICKETS
        .lock()
        .ok()?
        .iter()
        .find(|e| e.0 == t)
        .map(|e| (e.1, e.2.clone(), e.3.clone()))
}

/// Именованный мьютекс Windows: `true` — мы первая копия программы (мьютекс наш до выхода),
/// `false` — уже запущена другая. Повторный вызов из второй копии пробует снова
/// (первая могла как раз закрыться).
#[cfg(windows)]
pub fn single_instance() -> bool {
    #[link(name = "kernel32")]
    extern "system" {
        fn CreateMutexW(
            attrs: *const std::ffi::c_void,
            owner: i32,
            name: *const u16,
        ) -> *mut std::ffi::c_void;
        fn GetLastError() -> u32;
        fn CloseHandle(h: *mut std::ffi::c_void) -> i32;
    }
    const ERROR_ALREADY_EXISTS: u32 = 183;
    let name: Vec<u16> = r"Local\VeryGoodDownloader.SingleInstance"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let h = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
        if h.is_null() {
            return true; // не смогли проверить — работаем как раньше
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            CloseHandle(h);
            return false;
        }
        // Ручку не закрываем: мьютекс живёт, пока жива программа.
        true
    }
}

#[cfg(not(windows))]
pub fn single_instance() -> bool {
    true
}

fn addr() -> SocketAddr {
    SocketAddr::from(([127, 0, 0, 1], PORT))
}

/// Ссылки из командной строки: обычные http(s) и `vgd://add?url=…`.
pub fn launch_urls<I: IntoIterator<Item = String>>(args: I) -> Vec<String> {
    args.into_iter()
        .filter_map(|a| {
            let a = a.trim().to_string();
            if a.to_ascii_lowercase().starts_with("vgd:") {
                decode_vgd(&a)
            } else if is_web_url(&a) {
                Some(a)
            } else {
                None
            }
        })
        .collect()
}

pub fn is_web_url(s: &str) -> bool {
    let l = s.to_ascii_lowercase();
    (l.starts_with("http://") || l.starts_with("https://"))
        && s.len() > 10
        && !s.contains(char::is_whitespace)
}

/// `vgd://add?url=https%3A%2F%2F…` (браузер иногда добавляет `/` перед `?`) → ссылка.
pub fn decode_vgd(s: &str) -> Option<String> {
    let i = s.find("url=")?;
    let raw = &s[i + 4..];
    let raw = raw.split('&').next().unwrap_or(raw);
    let url = percent_decode(raw);
    let url = url.trim_end_matches('/').to_string();
    is_web_url(&url).then_some(url)
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    let hex = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2])) {
                out.push(h * 16 + l);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Передать ссылки уже запущенной программе; без ссылок — попросить показать окно (`show`)
/// или ничего (запуск в фоне). `true` — программа есть и всё приняла (тогда второму выходить).
pub fn forward(urls: &[String], show: bool) -> bool {
    let Ok(mut s) = TcpStream::connect_timeout(&addr(), Duration::from_millis(400)) else {
        return false;
    };
    let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
    let path = if urls.is_empty() && show {
        "/show"
    } else {
        "/add"
    };
    let body = serde_json::json!({ "urls": urls }).to_string();
    let req = format!(
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nX-VGD: 1\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    if s.write_all(req.as_bytes()).is_err() {
        return false;
    }
    let mut resp = String::new();
    let _ = s.read_to_string(&mut resp);
    resp.starts_with("HTTP/1.1 200")
}

/// Запустить приём ссылок. `false` — порт занят (например, окно уже открыто).
/// Слушатель перестраивается на ходу: loopback (как всегда) или все интерфейсы при
/// `lan_bridge_enabled` — переключается из настроек без перезапуска программы.
/// Без сохранённого токена он генерируется: открытый bind без Bearer-авторизации недопустим.
pub struct Server {
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Release);
        if let Some(thread) = self.thread.take() {
            if thread.join().is_err() {
                eprintln!("IPC: listener");
            }
        }
    }
}

const WORKERS: usize = 6;
const BACKLOG: usize = 12;

struct Deadline(TcpStream, std::time::Instant);

impl Deadline {
    fn remaining(&self) -> std::io::Result<Duration> {
        self.1.checked_duration_since(std::time::Instant::now())
            .filter(|t| !t.is_zero())
            .map(|t| t.min(Duration::from_secs(3)))
            .ok_or(std::io::ErrorKind::TimedOut.into())
    }
}

impl Read for Deadline {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.0.set_read_timeout(Some(self.remaining()?))?;
        self.0.read(buf)
    }
}

impl Write for Deadline {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.set_write_timeout(Some(self.remaining()?))?;
        self.0.write(buf)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.0.flush()
    }
}

pub fn serve(on_urls: impl Fn(Incoming) -> bool + Send + Sync + 'static) -> Server {
    let saved = crate::settings::Settings::load();
    LAN_ON.store(
        saved.lan_bridge_enabled,
        std::sync::atomic::Ordering::Relaxed,
    );
    set_lan_token(String::new());
    if saved.lan_bridge_enabled {
        ensure_lan_token();
        // Правило брандмауэра для порта — в фоне: старт окна не задерживаем.
        std::thread::spawn(|| {
            let _ = ensure_lan_firewall();
        });
    }
    let on_urls = std::sync::Arc::new(on_urls);
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stopping = stop.clone();
    let thread = std::thread::spawn(move || {
        let (tx, rx) = std::sync::mpsc::sync_channel::<(Deadline, IpAddr)>(BACKLOG);
        let rx = std::sync::Arc::new(std::sync::Mutex::new(rx));
        let mut workers = Vec::new();
        for _ in 0..WORKERS {
            let rx = rx.clone();
            let cb = on_urls.clone();
            let stop = stopping.clone();
            workers.push(std::thread::spawn(move || loop {
                let next = rx.lock().unwrap_or_else(|e| e.into_inner()).recv();
                let Ok((conn, peer)) = next else { break };
                if stop.load(std::sync::atomic::Ordering::Acquire) {
                    break;
                }
                if peer.is_loopback() {
                    dispatch(conn, peer, &*cb);
                } else if LAN_ON.load(std::sync::atomic::Ordering::Acquire) {
                    if let Ok(tls) = lan::tls_config().and_then(|cfg| {
                        rustls::ServerConnection::new(cfg).map_err(std::io::Error::other)
                    }) {
                        let mut stream = rustls::StreamOwned::new(tls, conn);
                        dispatch(&mut stream, peer, &*cb);
                        stream.conn.send_close_notify();
                        if let Err(e) = stream.flush() {
                            eprintln!("IPC TLS: {}", e.kind());
                        }
                    }
                }
            }));
        }
        let mut current: Option<(SocketAddr, TcpListener)> = None;
        while !stopping.load(std::sync::atomic::Ordering::Acquire) {
            let want = if LAN_ON.load(std::sync::atomic::Ordering::Relaxed) {
                SocketAddr::from(([0, 0, 0, 0], PORT))
            } else {
                addr()
            };
            if current.as_ref().map(|(a, _)| *a != want).unwrap_or(true) {
                drop(current.take());
                current = TcpListener::bind(want).ok().and_then(|l| {
                    l.set_nonblocking(true).ok()?;
                    Some((want, l))
                });
            }
            match current.as_mut() {
                Some((_, l)) => match l.accept() {
                    Ok((conn, peer)) => {
                        let deadline = std::time::Instant::now() + Duration::from_secs(8);
                        if tx.try_send((Deadline(conn, deadline), peer.ip())).is_err() {
                            std::thread::yield_now();
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(200));
                    }
                    Err(_) => {
                        current = None;
                        std::thread::sleep(Duration::from_millis(500));
                    }
                },
                None => std::thread::sleep(Duration::from_millis(500)),
            }
        }
        drop(tx);
        for worker in workers {
            if worker.join().is_err() {
                eprintln!("IPC: worker");
            }
        }
    });
    Server { stop, thread: Some(thread) }
}

/// Текущее состояние LAN listener'а (его знает поток `serve`).
static LAN_ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Включить/выключить LAN listener без перезапуска (окно настроек после смены настройки).
/// Токен при включении создаётся, если его ещё нет.
/// При включении также проверяем правило брандмауэра Windows для порта 38517:
/// без него телефон пару не увидит, даже если QR верный.
pub fn set_lan_enabled(on: bool) {
    if on {
        ensure_lan_token();
        let _ = ensure_lan_firewall();
    } else {
        PAIR_CODES.lock().unwrap_or_else(|e| e.into_inner()).clear();
        set_lan_token(String::new());
    }
    LAN_ON.store(on, std::sync::atomic::Ordering::Release);
}

/// Имя правила входящего порта LAN-моста в брандмауэре Windows.
#[cfg(windows)]
const LAN_RULE_NAME: &str = "VGD LAN bridge (38517)";
/// Последняя подсказка про брандмауэр (для статуса в настройках).
static LAN_FW_HINT: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// Подсказка про порт 38517, если правило брандмауэра не удалось поставить само.
pub fn lan_firewall_hint() -> Option<String> {
    LAN_FW_HINT
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

#[cfg(windows)]
fn lan_rule_exists() -> bool {
    let Ok(out) = std::process::Command::new("netsh")
        .args([
            "advfirewall",
            "firewall",
            "show",
            "rule",
            &format!("name={LAN_RULE_NAME}"),
        ])
        .output()
    else {
        return false;
    };
    String::from_utf8_lossy(&out.stdout).contains(LAN_RULE_NAME)
}

#[cfg(windows)]
fn try_add_lan_rule() -> bool {
    std::process::Command::new("netsh")
        .args([
            "advfirewall",
            "firewall",
            "add",
            "rule",
            &format!("name={LAN_RULE_NAME}"),
            "dir=in",
            "action=allow",
            "protocol=TCP",
            &format!("localport={PORT}"),
            "profile=any",
            "enable=yes",
        ])
        .status()
        .is_ok_and(|s| s.success())
        && lan_rule_exists()
}

/// Проверить (и при возможности добавить) правило брандмауэра для LAN-моста.
/// Без прав администратора `netsh add rule` откажет — тогда возвращаем явную
/// подсказку с портом и именем exe: честно, а не молчаливый «телефон не достучался».
#[cfg(windows)]
pub fn ensure_lan_firewall() -> Option<String> {
    let hint = if lan_rule_exists() || try_add_lan_rule() {
        None
    } else {
        Some(format!(
            "мост с телефоном включён, но брандмауэр Windows может блокировать порт {PORT}: \
             разрешите входящие подключения для vgd-gui.exe на порту {PORT} \
             (правило «{LAN_RULE_NAME}» добавится само при запуске от имени администратора)"
        ))
    };
    *LAN_FW_HINT.lock().unwrap_or_else(|e| e.into_inner()) = hint.clone();
    hint
}

#[cfg(not(windows))]
pub fn ensure_lan_firewall() -> Option<String> {
    None
}

struct Request {
    method: String,
    path: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

fn read_request(conn: &mut impl Read) -> Option<Request> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        let n = conn.read(&mut chunk).ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break p + 4;
        }
        if buf.len() > 64 * 1024 {
            return None;
        }
    };
    if head_end > 64 * 1024 {
        return None;
    }
    let head = std::str::from_utf8(&buf[..head_end]).ok()?;
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split_whitespace();
    let method = first.next()?.to_string();
    let path = first.next()?.to_string();
    let headers: Vec<(String, String)> = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .collect();
    let mut lengths = headers.iter().filter(|(k, _)| k.eq_ignore_ascii_case("content-length"));
    let len = match lengths.next() {
        Some((_, v)) => v.parse::<usize>().ok()?,
        None => 0,
    };
    if len > 256 * 1024 || lengths.next().is_some()
        || headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("transfer-encoding")) {
        return None;
    }
    let mut body = buf[head_end..].to_vec();
    while body.len() < len {
        let n = conn.read(&mut chunk).ok()?;
        if n == 0 {
            return None;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    body.truncate(len);
    Some(Request {
        method,
        path,
        headers,
        body,
    })
}

/// Ответ; для приложения Spotify и для расширения браузера (`cors`) — с заголовками
/// CORS, иначе их запросы с нестандартными заголовками (X-VGD/Content-Type) упираются
/// в префлайт OPTIONS, а локальная сеть без `Allow-Private-Network` режется Chrome (PNA).
fn respond_to(conn: &mut impl Write, cors: Option<&str>, status: &str, body: &str) {
    let cors = cors
        .map(|o| format!("Access-Control-Allow-Origin: {o}\r\nAccess-Control-Allow-Methods: GET, POST, OPTIONS\r\nAccess-Control-Allow-Headers: X-VGD, Content-Type\r\nAccess-Control-Allow-Private-Network: true\r\nAccess-Control-Max-Age: 600\r\nVary: Origin\r\n"))
        .unwrap_or_default();
    let resp = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\n{cors}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    if conn.write_all(resp.as_bytes()).is_ok() {
        if let Err(e) = conn.flush() {
            eprintln!("IPC: {e}");
        }
    }
}

/// Страница приложения Spotify (расширение Spicetify `vgd.js`).
const SPOTIFY_ORIGIN: &str = "https://xpui.app.spotify.com";

const SPOTIFY_PLAYER_LAUNCH: &str = "/spotify/player-preview";
const LOCAL_VGD_HOST: &str = "127.0.0.1:38517";

fn single_header<'a>(req: &'a Request, name: &str) -> Option<&'a str> {
    let mut values = req.headers.iter().filter(|(k, _)| k.eq_ignore_ascii_case(name));
    let (_, value) = values.next()?;
    if values.next().is_some() { return None; }
    Some(value.as_str())
}

fn spotify_player_context(req: &Request, peer: IpAddr, enabled: bool) -> bool {
    enabled && peer.is_loopback()
        && req.path == SPOTIFY_PLAYER_LAUNCH
        && single_header(req, "Host") == Some(LOCAL_VGD_HOST)
        && single_header(req, "Origin") == Some(SPOTIFY_ORIGIN)
}

fn spotify_player_uri(req: &Request, peer: IpAddr, enabled: bool) -> Option<String> {
    if !spotify_player_context(req, peer, enabled) || req.method != "POST"
        || single_header(req, "X-VGD") != Some("1")
        || single_header(req, "Content-Type") != Some("application/json")
        || req.body.len() != 38
        || single_header(req, "Content-Length") != Some("38")
    {
        return None;
    }
    let id: &str = serde_json::from_slice(&req.body).ok()?;
    let b = id.as_bytes();
    if b.len() != 36 || b[14] != b'4' || !matches!(b[19], b'8' | b'9' | b'a' | b'b')
        || !b.iter().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => *c == b'-',
            _ => c.is_ascii_digit() || matches!(c, b'a'..=b'f'),
        })
    {
        return None;
    }
    Some(format!("krutoy-player://import/{id}"))
}

#[derive(Default)]
struct SpotifyPlayerLaunches {
    last: Option<std::time::Instant>,
    recent: Vec<(std::time::Instant, String)>,
}

impl SpotifyPlayerLaunches {
    fn claim(&mut self, uri: &str, now: std::time::Instant) -> bool {
        self.recent.retain(|(at, _)| now.saturating_duration_since(*at) < Duration::from_secs(240));
        if self.last.is_some_and(|at| now.saturating_duration_since(at) < Duration::from_secs(3))
            || self.recent.len() >= 96 || self.recent.iter().any(|(_, sent)| sent == uri)
        {
            return false;
        }
        self.last = Some(now);
        self.recent.push((now, uri.to_owned()));
        true
    }
}

fn spotify_player_bridge_enabled() -> bool {
    // Explicit, per-process pilot. Never enable via a network request or persist it.
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| cfg!(windows) &&
        std::env::args_os().skip(1).any(|arg| arg == "--spotify-player-bridge"))
}

#[cfg(windows)]
fn shell_open_player_preview(uri: &str) -> bool {
    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(hwnd: isize, operation: *const u16, file: *const u16,
            params: *const u16, directory: *const u16, show: i32) -> isize;
    }
    // Called only with a URI built by spotify_player_uri; there are no arguments.
    let uri: Vec<u16> = uri.encode_utf16().chain([0]).collect();
    let open = [b'o' as u16, b'p' as u16, b'e' as u16, b'n' as u16, 0];
    unsafe { ShellExecuteW(0, open.as_ptr(), uri.as_ptr(), std::ptr::null(), std::ptr::null(), 1) > 32 }
}

#[cfg(not(windows))]
fn shell_open_player_preview(_uri: &str) -> bool { false }

fn handle_spotify_player_preview(conn: &mut impl Write, req: &Request, peer: IpAddr) {
    static LAUNCHES: std::sync::Mutex<SpotifyPlayerLaunches> = std::sync::Mutex::new(
        SpotifyPlayerLaunches { last: None, recent: Vec::new() });
    serve_spotify_player_preview(conn, req, peer, spotify_player_bridge_enabled(),
        &LAUNCHES, shell_open_player_preview);
}

fn serve_spotify_player_preview(
    conn: &mut impl Write,
    req: &Request,
    peer: IpAddr,
    enabled: bool,
    launches: &std::sync::Mutex<SpotifyPlayerLaunches>,
    launch: impl FnOnce(&str) -> bool,
) {
    if !spotify_player_context(req, peer, enabled) {
        respond_to(conn, None, "403 Forbidden", "{}");
    } else if req.method == "OPTIONS" && single_header(req, "Access-Control-Request-Method") == Some("POST") {
        respond_to(conn, Some(SPOTIFY_ORIGIN), "204 No Content", "");
    } else if let Some(uri) = spotify_player_uri(req, peer, enabled) {
        let queued = launches.lock().is_ok_and(|mut state| state.claim(&uri, std::time::Instant::now()));
        let status = if !queued { "409 Conflict" } else if launch(&uri) {
            "202 Accepted"
        } else {
            "503 Service Unavailable"
        };
        respond_to(conn, Some(SPOTIFY_ORIGIN), status, "{}");
    } else {
        respond_to(conn, Some(SPOTIFY_ORIGIN), "400 Bad Request", "{}");
    }
}


/// Запросы только от расширения браузера или второго запуска программы:
/// обычная веб-страница не может добавить заголовок `X-VGD` без разрешения (CORS),
/// а `Origin` у неё — адрес сайта, а не `chrome-extension://`.
fn allowed(req: &Request) -> bool {
    if req.header("x-vgd") != Some("1") {
        return false;
    }
    match req.header("origin") {
        None => true,
        Some(o) => {
            o.starts_with("chrome-extension://")
                || o.starts_with("moz-extension://")
                || o.starts_with("extension://")
                || o == SPOTIFY_ORIGIN
        }
    }
}

/// Разбор тела `POST /add` (и `POST /lan/add` — то же самое): url/urls (только http(s)) и
/// список треков со страницы (VK) в файл `vgdlist:`.
fn urls_from_body(body: &[u8]) -> Vec<String> {
    let v: serde_json::Value = serde_json::from_slice(body).unwrap_or_default();
    let mut urls: Vec<String> = Vec::new();
    if let Some(u) = v.get("url").and_then(|u| u.as_str()) {
        urls.push(u.to_string());
    }
    if let Some(a) = v.get("urls").and_then(|a| a.as_array()) {
        urls.extend(a.iter().filter_map(|u| u.as_str()).map(String::from));
    }
    let mut urls: Vec<String> = urls
        .into_iter()
        .map(|u| u.trim().to_string())
        // Окно входа в аккаунт (#vgd-login открывает программа для входа через браузер) — не загрузка:
        // такая ссылка никогда не должна попасть в очередь.
        .filter(|u| is_web_url(u) && !u.to_ascii_lowercase().contains("#vgd-login"))
        // SoundCloud-витрины (голый корень, stream, you, charts, search, discover,
        // settings…) — не загрузка: контент только у треков, сетов и профилей
        // артистов, иначе в очереди висит мёртвая карточка.
        .filter(|u| {
            !u.to_ascii_lowercase().contains("soundcloud.com")
                || crate::music::soundcloud_url_is_content(u)
        })
        .collect();
    if let Some(tracks) = v
        .get("tracks")
        .filter(|t| t.as_array().is_some_and(|a| !a.is_empty()))
    {
        let name = v.get("name").and_then(|n| n.as_str()).unwrap_or("VK");
        let service = v.get("service").and_then(|n| n.as_str()).unwrap_or("VK");
        if let Some(u) = crate::music::save_list(name, service, tracks, v.get("diag")) {
            urls.push(u);
        }
    }
    urls
}

/// Обработать один запрос. `peer` — адрес клиента: с loopback работают расширения и Spotify
/// (как раньше), с чужих адресов — только с `Bearer <paired token>` (403 без него).
#[cfg(any(test,debug_assertions))]
pub fn handle(conn: TcpStream, peer: IpAddr, on_urls: &dyn Fn(Incoming)) -> Option<()> {
    dispatch(conn, peer, &|msg| { on_urls(msg); true })
}

fn dispatch(mut conn: impl Read + Write, peer: IpAddr, on_urls: &dyn Fn(Incoming) -> bool) -> Option<()> {
    let req = read_request(&mut conn)?;
    if !peer.is_loopback() && !LAN_ON.load(std::sync::atomic::Ordering::Acquire) {
        return None;
    }
    let path = req.path.split('?').next().unwrap_or("");
    // CORS — Spotify и расширению браузера: у расширения запросы с X-VGD/Content-Type
    // идут через префлайт, без ответа на OPTIONS Chrome fetch вообще не отправляет
    // (плашки «не запущен» при живой программе — ровно этот случай).
    let cors = req.header("origin").filter(|o| {
        **o == *SPOTIFY_ORIGIN
            || o.starts_with("chrome-extension://")
            || o.starts_with("moz-extension://")
            || o.starts_with("extension://")
    });
    let loopback = peer.is_loopback();
    if path == "/queue-status" {
        handle_private_queue(&mut conn, &req, peer);
        return Some(());
    }
    if path == "/mcp/queue" {
        let result = if loopback && req.method == "POST" && req.header("origin").is_none() {
            crate::mcp::dispatch(single_header(&req,"x-vgd-mcp"), &req.body, on_urls)
        } else { Err("denied") };
        match result {
            Ok(data) => respond_to(&mut conn,None,"200 OK",&data.to_string()),
            Err(e) => respond_to(&mut conn,None,"403 Forbidden",&serde_json::json!({"error":e}).to_string()),
        }
        return Some(());
    }
    if path == SPOTIFY_PLAYER_LAUNCH {
        handle_spotify_player_preview(&mut conn, &req, peer);
        return Some(());
    }
    let token = lan_token();
    // Чужой адрес: проверка Bearer (пустой токен никого не пускает).
    let bearer_ok = !loopback && authorized(peer, &req, &token);
    // Расширения и второй запуск работают с loopback без токена, как раньше (CORS не трогаем).
    let legacy_ok = loopback && allowed(&req);
    match (req.method.as_str(), path) {
        // Предварительный запрос CORS из приложения Spotify и расширения браузера
        // (заголовок X-VGD — «непростой», без ответа на OPTIONS запрос не уйдёт).
        ("OPTIONS", _) if cors.is_some() => {
            respond_to(&mut conn, cors, "204 No Content", "");
        }
        ("GET", "/ping") if legacy_ok || bearer_ok => {
            respond_to(
                &mut conn,
                cors,
                "200 OK",
                &format!("{{\"app\":\"vgd\",\"version\":\"{APP_VERSION}\"}}"),
            );
        }
        ("GET", "/status") if legacy_ok || bearer_ok => {
            let t: u64 = req
                .path
                .split_once("t=")
                .and_then(|(_, v)| v.split('&').next()?.parse().ok())
                .unwrap_or(0);
            // `lang` синхронизирует язык расширения и Spicetify с окном программы.
            let lang = crate::i18n::lang_code();
            let body = match ticket(t) {
                Some((state, text, queue)) => {
                    let mut body = serde_json::json!({"state":state,"text":text,"lang":lang});
                    if trusted_popup(&req, legacy_ok, std::env::var("VGD_TRUSTED_EXTENSION_ORIGIN").ok().as_deref()) {
                        body["queue"] = queue;
                        body["text"] = "".into();
                    }
                    body.to_string()
                },
                None => format!("{{\"state\":\"unknown\",\"text\":\"\",\"lang\":\"{lang}\"}}"),
            };
            respond_to(&mut conn, cors, "200 OK", &body);
        }
        ("POST", "/show") if legacy_ok || bearer_ok => {
            on_urls(Incoming::Show);
            respond_to(&mut conn, cors, "200 OK", "{\"ok\":true}");
        }
        ("POST", "/hello") if legacy_ok || bearer_ok => {
            let v: serde_json::Value = serde_json::from_slice(&req.body).unwrap_or_default();
            if let (Ok(mut e), Some(ver)) =
                (EXTENSION.lock(), v.get("version").and_then(|x| x.as_str()))
            {
                *e = Some(ver.chars().take(20).collect());
            }
            respond_to(&mut conn, cors, "200 OK", "{\"ok\":true}");
        }
        // Парование телефона: одноразовый код из QR (без X-VGD — это телефон, не расширение).
        // Другой адрес тоже допустим: правильный код = авторизация.
        ("POST", "/pair") if !loopback => match pair_request(&req.body) {
            Ok((token, device)) => {
                let name = lan::device_name();
                respond_to(
                    &mut conn,
                    None,
                    "200 OK",
                    &serde_json::json!({
                        "ok": true,
                        "paired_token": token,
                        "device_name": name,
                    })
                    .to_string(),
                );
                let _ = device;
            }
            Err(reason) => respond_to(
                &mut conn,
                None,
                "403 Forbidden",
                &serde_json::json!({ "ok": false, "error": reason }).to_string(),
            ),
        },
        // Куки аккаунтов: расширение на loopback — как раньше; с чужого адреса — paired token.
        ("GET", "/cookies")
            // Origin может отсутствовать: fetch из service worker расширения Chrome
            // его не шлёт — требовать наличия нельзя (иначе /ping работает, а /cookies 403).
            if (legacy_ok && req.header("origin").is_none_or(|o| o != SPOTIFY_ORIGIN))
                || bearer_ok =>
        {
            let service = req
                .path
                .split_once("service=")
                .map(|(_, v)| v.split('&').next().unwrap_or(""))
                .unwrap_or("");
            let wanted = crate::accounts::wanted(&load_settings(), service);
            respond_to(
                &mut conn,
                cors,
                "200 OK",
                if wanted {
                    "{\"ok\":true,\"state\":\"wanted\"}"
                } else {
                    "{\"ok\":true,\"state\":\"unwanted\"}"
                },
            );
        }
        ("POST", "/cookies")
            // Origin может отсутствовать: fetch из service worker расширения Chrome
            // его не шлёт — требовать наличия нельзя (иначе /ping работает, а /cookies 403).
            if (legacy_ok && req.header("origin").is_none_or(|o| o != SPOTIFY_ORIGIN))
                || bearer_ok =>
        {
            let v: serde_json::Value = serde_json::from_slice(&req.body).unwrap_or_default();
            let service = v.get("service").and_then(|s| s.as_str()).unwrap_or("");
            let s = load_settings();
            let body = if !crate::accounts::wanted(&s, service) {
                serde_json::json!({ "ok": true, "state": "unwanted" })
            } else {
                match crate::accounts::save_json(
                    service,
                    v.get("cookies").unwrap_or(&serde_json::Value::Null),
                ) {
                    Ok((n, logged)) => {
                        serde_json::json!({ "ok": true, "state": "saved", "count": n, "logged": logged })
                    }
                    Err(e) => serde_json::json!({ "ok": false, "state": "error", "error": e }),
                }
            };
            respond_to(&mut conn, cors, "200 OK", &body.to_string());
        }
        // Вход ссылок с чужого адреса — только paired token.
        ("POST", "/add") | ("POST", "/lan/add") if legacy_ok || bearer_ok => {
            let value: serde_json::Value = serde_json::from_slice(&req.body).unwrap_or_default();
            let id = value.get("requestId").and_then(|v| v.as_str())
                .filter(|s| !s.is_empty() && s.len() <= 64 && s.is_ascii());
            static RECEIPTS: std::sync::Mutex<std::collections::VecDeque<(String, String)>> =
                std::sync::Mutex::new(std::collections::VecDeque::new());
            let mut receipts = id.map(|_| RECEIPTS.lock().unwrap_or_else(|e| e.into_inner()));
            if let Some((_, body)) = receipts.as_ref().and_then(|r| r.iter().find(|(k, _)| Some(k.as_str()) == id)) {
                let body = body.clone();
                drop(receipts);
                respond_to(&mut conn, cors, "200 OK", &body);
                return Some(());
            }
            let urls = urls_from_body(&req.body);
            let n = urls.len();
            if n == 0 {
                respond_to(&mut conn, cors, "200 OK", "{\"ok\":true,\"added\":0}");
            } else {
                let t = new_ticket();
                if !on_urls(Incoming::Add {
                    urls,
                    ticket: Some(t),
                }) {
                    respond_to(&mut conn, cors, "503 Service Unavailable", "{\"ok\":false}");
                    return Some(());
                }
                let bound = ticket_proof_binding(&req, peer, &value).is_some_and(|proof| bind_ticket_proof(t, proof));
                let mut receipt = serde_json::json!({"ok":true,"added":n,"ticket":t,"accepted":true,"requestId":id});
                if bound { receipt["statusVersion"] = 1.into(); }
                let body = receipt.to_string();
                if let (Some(id), Some(cache)) = (id, receipts.as_mut()) {
                    if cache.len() >= 4096 { cache.pop_front(); }
                    cache.push_back((id.to_string(), body.clone()));
                }
                drop(receipts);
                respond_to(&mut conn, cors, "200 OK", &body);
            }
        }
        // Куки и секреты аккаунтов → телефон: тоже только paired token (loopback — для тестов и локальных клиентов).
        ("GET", "/lan/sync-bundle") if bearer_ok => {
            #[cfg(test)]
            let bundle = serde_json::json!({"settings": {}, "files": {}});
            #[cfg(not(test))]
            let bundle = crate::lan::bundle_plaintext(&crate::appinfo::data_dir());
            let body = crate::lan::seal(
                &token,
                &serde_json::to_vec(&bundle)
                    .unwrap_or_default(),
            )
            .unwrap_or_else(|e| format!("{{\"error\":\"{e}\"}}"));
            respond_to(&mut conn, None, "200 OK", &body);
        }
        _ => respond_to(&mut conn, cors, "403 Forbidden", "{\"ok\":false}"),
    }
    Some(())
}

/// Тело `POST /pair` → (новый paired token, имя телефона). Код сгорает после первого успеха.
fn pair_request(body: &[u8]) -> Result<(String, String), &'static str> {
    if body.len() > 16 * 1024 {
        return Err(tr("слишком большое тело", "request body too large"));
    }
    let v: serde_json::Value =
        serde_json::from_slice(body).map_err(|_| "нет json {\"one_time_code\":…}")?;
    let code = v["one_time_code"].as_str().unwrap_or("");
    let device = v["device_name"].as_str().unwrap_or("");
    if code.is_empty() {
        return Err(tr("нет одноразового кода", "missing one-time code"));
    }
    let token = pair_with_code(code, device)?;
    Ok((token, lan::short_device(device)))
}

fn protocol_command(exe: &Path) -> String {
    format!("\"{}\" \"%1\"", exe.display())
}

/// Протокол `vgd://` уже ведёт на эту программу.
#[cfg(windows)]
pub fn protocol_registered(exe: &Path) -> bool {
    use winreg::enums::HKEY_CURRENT_USER;
    winreg::RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Classes\vgd\shell\open\command")
        .and_then(|k| k.get_value::<String, _>(""))
        .is_ok_and(|v| v.eq_ignore_ascii_case(&protocol_command(exe)))
}

#[cfg(not(windows))]
pub fn protocol_registered(_exe: &Path) -> bool {
    false
}

/// Протокол `vgd://` в HKCU: по нему браузер запускает программу, если окно не открыто.
/// Ставится установщиком или кнопкой в настройках — только по действию пользователя.
#[cfg(windows)]
pub fn register_protocol(exe: &Path) {
    use winreg::enums::HKEY_CURRENT_USER;
    let hkcu = winreg::RegKey::predef(HKEY_CURRENT_USER);
    let command = protocol_command(exe);
    if let Ok((k, _)) = hkcu.create_subkey(r"Software\Classes\vgd") {
        let _ = k.set_value("", &"URL:Very Good Downloader");
        let _ = k.set_value("URL Protocol", &"");
    }
    if let Ok((k, _)) = hkcu.create_subkey(r"Software\Classes\vgd\DefaultIcon") {
        let _ = k.set_value("", &format!("\"{}\",0", exe.display()));
    }
    if let Ok((k, _)) = hkcu.create_subkey(r"Software\Classes\vgd\shell\open\command") {
        let _ = k.set_value("", &command);
    }
}

#[cfg(not(windows))]
pub fn register_protocol(_exe: &Path) {}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn private_queue_retry_receipt_cannot_rebind_proof() {
        use sha2::{Digest, Sha256};
        struct Mock(std::io::Cursor<Vec<u8>>, Vec<u8>);
        impl Read for Mock {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> { self.0.read(buf) }
        }
        impl Write for Mock {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> { self.1.write(buf) }
            fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
        }
        let local = IpAddr::from([127, 0, 0, 1]);
        let origin = "chrome-extension://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        let other = "chrome-extension://bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
        let proof = "12".repeat(32);
        let other_proof = "34".repeat(32);
        let verifier = hex::encode(Sha256::digest(hex::decode(&proof).unwrap()));
        let other_verifier = hex::encode(Sha256::digest(hex::decode(&other_proof).unwrap()));
        let called = std::cell::Cell::new(0);
        let ask = |raw: String| -> String {
            let mut stream = Mock(std::io::Cursor::new(raw.into_bytes()), Vec::new());
            dispatch(&mut stream, local, &|_| { called.set(called.get()+1); true }).unwrap();
            String::from_utf8(stream.1).unwrap()
        };
        let add = |origin: &str, hash: &str| {
            let body = serde_json::json!({"url":"https://example.invalid/a","requestId":"proof-retry-test","statusVerifier":hash}).to_string();
            ask(format!("POST /add HTTP/1.1\r\nHost: {LOCAL_VGD_HOST}\r\nX-VGD: 1\r\nOrigin: {origin}\r\nContent-Length: {}\r\n\r\n{body}",body.len()))
        };
        let first = add(origin, &verifier);
        let json = first.split("\r\n\r\n").nth(1).unwrap();
        let reply: serde_json::Value = serde_json::from_str(json).unwrap();
        assert_eq!(reply["statusVersion"], 1);
        assert!(!first.contains(&proof) && !first.contains(&verifier));
        let t = reply["ticket"].as_u64().unwrap();
        let repeated = add(other, &other_verifier);
        assert!(!repeated.contains(&other_verifier));
        assert_eq!(called.get(), 1);
        assert_eq!(repeated.split("\r\n\r\n").nth(1).unwrap(), json);
        let get = |proof: &str| ask(format!("GET /queue-status?t={t} HTTP/1.1\r\nHost: {LOCAL_VGD_HOST}\r\nX-VGD: 1\r\nX-VGD-Status-Proof: {proof}\r\n\r\n"));
        assert!(get(&proof).starts_with("HTTP/1.1 200"));
        assert!(get(&other_proof).starts_with("HTTP/1.1 403"));
        let legacy = ask(format!("GET /status?t={t} HTTP/1.1\r\nHost: {LOCAL_VGD_HOST}\r\nX-VGD: 1\r\n\r\n"));
        let body: serde_json::Value = serde_json::from_str(legacy.split("\r\n\r\n").nth(1).unwrap()).unwrap();
        assert!(body.get("queue").is_none());
    }

    #[test]
    fn private_queue_proof_is_scoped_and_data_minimal() {
        use sha2::{Digest, Sha256};
        let local = IpAddr::from([127, 0, 0, 1]);
        let remote = IpAddr::from([192, 0, 2, 1]);
        let origin = "chrome-extension://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        let other = "chrome-extension://bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
        let proof = "12".repeat(32);
        let verifier = hex::encode(Sha256::digest(hex::decode(&proof).unwrap()));
        let t = new_ticket();
        let add = Request {
            method: "POST".into(), path: "/add".into(),
            headers: vec![("Host".into(), LOCAL_VGD_HOST.into()), ("X-VGD".into(), "1".into()), ("Origin".into(), origin.into())],
            body: vec![],
        };
        let value = serde_json::json!({"statusVerifier":verifier});
        let p = ticket_proof_binding(&add, local, &value).unwrap();
        assert!(bind_ticket_proof(t, p));
        assert!(!bind_ticket_proof(t, TicketProof {verifier:"0".repeat(64), origin:other.into()}));
        set_ticket(t, "done", "synthetic-private-title");
        let mut req = Request {
            method: "GET".into(), path: format!("/queue-status?t={t}"),
            headers: vec![("Host".into(), LOCAL_VGD_HOST.into()), ("X-VGD".into(), "1".into()), ("X-VGD-Status-Proof".into(), proof.clone())],
            body: vec![],
        };
        let response = private_queue_ticket(&req, local).unwrap();
        assert_eq!(response["queue"]["ticket"], t);
        assert_eq!(response["queue"]["state"], "completed");
        let json = response.to_string();
        assert!(!json.contains("synthetic-private-title"));
        assert!(!json.contains(&proof) && !json.contains(&verifier));
        assert!(private_queue_ticket(&req, remote).is_none());
        req.headers.push(("Origin".into(), origin.into()));
        assert!(private_queue_ticket(&req, local).is_some());
        req.headers.push(("Origin".into(), origin.into()));
        assert!(private_queue_ticket(&req, local).is_none());
        req.headers.pop();
        req.headers.last_mut().unwrap().1 = other.into();
        assert!(private_queue_ticket(&req, local).is_none());
        req.headers.last_mut().unwrap().1 = "null".into();
        assert!(private_queue_ticket(&req, local).is_none());
        req.headers.pop();
        req.headers.push(("X-VGD-Status-Proof".into(), proof.clone()));
        assert!(private_queue_ticket(&req, local).is_none());
        req.headers.pop();
        req.headers[2].1 = "34".repeat(32);
        assert!(private_queue_ticket(&req, local).is_none());
        req.headers[2].1 = proof.clone();
        let other_t = new_ticket();
        req.path = format!("/queue-status?t={other_t}");
        assert!(private_queue_ticket(&req, local).is_none());
        req.path = format!("/queue-status?t={t}&t={t}");
        assert!(private_queue_ticket(&req, local).is_none());
        req.path = format!("/queue-status?t={t}");
        req.headers.push(("Host".into(), LOCAL_VGD_HOST.into()));
        assert!(private_queue_ticket(&req, local).is_none());
        req.headers.pop();
        req.headers[0].1 = "wrong:38517".into();
        assert!(private_queue_ticket(&req, local).is_none());
        req.headers[0].1 = LOCAL_VGD_HOST.into();
        req.headers[1].1 = "2".into();
        assert!(private_queue_ticket(&req, local).is_none());
        req.headers[1].1 = "1".into();
        // Simulate process lifetime/eviction and numeric ID reuse without
        // resetting shared globals that unrelated concurrent tests use.
        TICKETS.lock().unwrap().retain(|e| e.0 != t);
        set_ticket(t, "done", "");
        assert!(bind_ticket_proof(t, TicketProof {verifier:"0".repeat(64), origin:origin.into()}));
        assert!(private_queue_ticket(&req, local).is_none());
    }

    #[test]
    fn private_queue_enrollment_requires_browser_origin_and_exact_host() {
        let local = IpAddr::from([127, 0, 0, 1]);
        let remote = IpAddr::from([192, 0, 2, 1]);
        let value = serde_json::json!({"statusVerifier":"a".repeat(64)});
        let mut req = Request {
            method: "POST".into(), path: "/add".into(),
            headers: vec![("Host".into(), LOCAL_VGD_HOST.into()), ("X-VGD".into(), "1".into())],
            body: vec![],
        };
        assert!(ticket_proof_binding(&req, local, &value).is_none());
        req.headers.push(("Origin".into(), "moz-extension://01234567-89ab-cdef-0123-456789abcdef".into()));
        assert!(ticket_proof_binding(&req, local, &value).is_some());
        assert!(ticket_proof_binding(&req, remote, &value).is_none());
        req.headers.push(("Origin".into(), "moz-extension://01234567-89ab-cdef-0123-456789abcdef".into()));
        assert!(ticket_proof_binding(&req, local, &value).is_none());
        req.headers.pop();
        req.headers[2].1 = "https://example.invalid".into();
        assert!(ticket_proof_binding(&req, local, &value).is_none());
        req.headers[2].1 = "chrome-extension://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into();
        req.headers[0].1 = "localhost:38517".into();
        assert!(ticket_proof_binding(&req, local, &value).is_none());
        req.headers[0].1 = LOCAL_VGD_HOST.into();
        req.path = "/lan/add".into();
        assert!(ticket_proof_binding(&req, local, &value).is_none());
        req.path = "/add".into();
        assert!(ticket_proof_binding(&req, local, &serde_json::json!({"statusVerifier":"bad"})).is_none());
    }

    #[test]
    fn queue_private_preflight_does_not_generalize_cors() {
        let local = IpAddr::from([127, 0, 0, 1]);
        let origin = "chrome-extension://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        let mut req = Request {
            method: "OPTIONS".into(), path: "/queue-status?t=1".into(),
            headers: vec![("Host".into(), LOCAL_VGD_HOST.into()), ("Origin".into(), origin.into()),
                ("Access-Control-Request-Method".into(), "GET".into()),
                ("Access-Control-Request-Headers".into(), "x-vgd-status-proof, x-vgd".into())],
            body: vec![],
        };
        let mut output = Vec::new();
        handle_private_queue(&mut output, &req, local);
        let response = String::from_utf8(output).unwrap();
        assert!(response.starts_with("HTTP/1.1 204"));
        assert!(response.contains(&format!("Access-Control-Allow-Origin: {origin}")));
        assert!(!response.contains("Access-Control-Allow-Origin: *"));
        req.headers[3].1 = "x-vgd, authorization".into();
        let mut output = Vec::new();
        handle_private_queue(&mut output, &req, local);
        let response = String::from_utf8(output).unwrap();
        assert!(response.starts_with("HTTP/1.1 403"));
        assert!(!response.contains("Access-Control-Allow-Origin"));
        req.headers[3].1 = "x-vgd-status-proof, x-vgd".into();
        req.headers[1].1 = "https://example.invalid".into();
        assert!(queue_preflight(&req, local).is_none());
        req.headers[1].1 = origin.into();
        req.headers[2].1 = "POST".into();
        assert!(queue_preflight(&req, local).is_none());
    }



    #[test]
    fn spotify_player_bridge_accepts_only_opted_in_local_fixed_launch() {
        let local: IpAddr = "127.0.0.1".parse().unwrap();
        let other: IpAddr = "192.0.2.1".parse().unwrap();
        let id = "01234567-89ab-4def-8123-456789abcdef";
        let mut req = Request {
            method: "POST".into(),
            path: SPOTIFY_PLAYER_LAUNCH.into(),
            headers: vec![
                ("Host".into(), "127.0.0.1:38517".into()),
                ("Origin".into(), SPOTIFY_ORIGIN.into()),
                ("X-VGD".into(), "1".into()),
                ("Content-Type".into(), "application/json".into()),
                ("Content-Length".into(), "38".into()),
            ],
            body: format!("\"{id}\"").into_bytes(),
        };
        assert_eq!(spotify_player_uri(&req, local, true).as_deref(),
            Some("krutoy-player://import/01234567-89ab-4def-8123-456789abcdef"));
        assert!(spotify_player_uri(&req, local, false).is_none());
        assert!(spotify_player_uri(&req, other, true).is_none());

        req.path.push_str("?unused=1");
        assert!(spotify_player_uri(&req, local, true).is_none());
        req.path = SPOTIFY_PLAYER_LAUNCH.into();
        let origin = req.headers.remove(1);
        assert!(spotify_player_uri(&req, local, true).is_none());
        req.headers.push(("Origin".into(), "https://open.spotify.com".into()));
        assert!(spotify_player_uri(&req, local, true).is_none());
        req.headers.pop();
        req.headers.push(origin.clone());
        req.headers.push(origin);
        assert!(spotify_player_uri(&req, local, true).is_none());
        req.headers.pop();
        req.headers[0].1 = "somewhere.example".into();
        assert!(spotify_player_uri(&req, local, true).is_none());
        req.headers[0].1 = "127.0.0.1:38517".into();
        for body in ["{}",
            "\"https://example.test/\"",
            "\"01234567-89ab-4def-8123-456789abcdef?x=1\"",
            "\"01234567-89ab-5def-8123-456789abcdef\"",
            "\"01234567-89ab-4def-7123-456789abcdef\"",
        ] {
            req.body = body.as_bytes().into();
            assert!(spotify_player_uri(&req, local, true).is_none(), "{body}");
        }
    }

    #[test]
    fn spotify_player_bridge_throttles_and_rejects_reused_launch() {
        let mut state = SpotifyPlayerLaunches::default();
        let now = std::time::Instant::now();
        assert!(state.claim("one", now));
        assert!(!state.claim("two", now));
        assert!(!state.claim("one", now + Duration::from_secs(5)));
        assert!(state.claim("two", now + Duration::from_secs(5)));
        assert!(state.claim("one", now + Duration::from_secs(300)));

        // The real HTTP reader/writer runs on an ephemeral socket, with the
        // operating-system launch replaced by a recorder.
        let launches = std::sync::Mutex::new(SpotifyPlayerLaunches::default());
        let id = "01234567-89ab-4def-8123-456789abcdef";
        let ask = |enabled, origin: &str, method: &str, expected: &str, expected_calls| {
            let socket = TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = socket.local_addr().unwrap();
            std::thread::scope(|scope| {
                let worker = scope.spawn(|| {
                    let (mut client, peer) = socket.accept().unwrap();
                    let req = read_request(&mut client).unwrap();
                    let mut calls = 0;
                    serve_spotify_player_preview(&mut client, &req, peer.ip(), enabled, &launches, |uri| {
                        assert_eq!(uri, format!("krutoy-player://import/{id}"));
                        calls += 1;
                        true
                    });
                    calls
                });
                let mut client = TcpStream::connect(addr).unwrap();
                client.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
                let body = format!("\"{id}\"");
                write!(client,
                    "{method} {SPOTIFY_PLAYER_LAUNCH} HTTP/1.1\r\nHost: {LOCAL_VGD_HOST}\r\nOrigin: {origin}\r\nAccess-Control-Request-Method: POST\r\nX-VGD: 1\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()).unwrap();
                let mut response = String::new();
                client.read_to_string(&mut response).unwrap();
                assert!(response.starts_with(expected), "{response}");
                assert_eq!(worker.join().unwrap(), expected_calls);
                if expected.contains("403") {
                    assert!(!response.contains("Access-Control-Allow-Origin:"));
                }
            });
        };
        ask(false, SPOTIFY_ORIGIN, "POST", "HTTP/1.1 403", 0);
        ask(true, "https://open.spotify.com", "POST", "HTTP/1.1 403", 0);
        ask(true, SPOTIFY_ORIGIN, "OPTIONS", "HTTP/1.1 204", 0);
        ask(true, SPOTIFY_ORIGIN, "POST", "HTTP/1.1 202", 1);
        ask(true, SPOTIFY_ORIGIN, "POST", "HTTP/1.1 409", 0);
    }
    #[test]
    fn vgd_links() {
        assert_eq!(
            decode_vgd("vgd://add?url=https%3A%2F%2Fwww.youtube.com%2Fwatch%3Fv%3DjNQXAC9IVRw")
                .as_deref(),
            Some("https://www.youtube.com/watch?v=jNQXAC9IVRw")
        );
        assert_eq!(
            decode_vgd("vgd://add/?url=https%3A%2F%2Fwww.pinterest.com%2Fpin%2F123%2F").as_deref(),
            Some("https://www.pinterest.com/pin/123")
        );
        assert_eq!(decode_vgd("vgd://add?url=javascript%3Aalert(1)"), None);
        let args = vec![
            "--page=log".to_string(),
            "https://vimeo.com/1".to_string(),
            "vgd://add?url=https%3A%2F%2Fx.com%2Fa".to_string(),
        ];
        assert_eq!(
            launch_urls(args),
            vec![
                "https://vimeo.com/1".to_string(),
                "https://x.com/a".to_string()
            ]
        );
    }

    /// Запрос из приложения Spotify: предварительный OPTIONS и POST /add — с заголовками CORS;
    /// чужой сайт — отказ.
    #[test]
    fn spotify_cors() {
        let ask = |req: String| -> String {
            let l = TcpListener::bind("127.0.0.1:0").unwrap();
            let a = l.local_addr().unwrap();
            let t = std::thread::spawn(move || {
                let (c, _) = l.accept().unwrap();
                let _ = handle(c, IpAddr::from([127, 0, 0, 1]), &|_| {});
            });
            let mut s = TcpStream::connect(a).unwrap();
            s.write_all(req.as_bytes()).unwrap();
            let mut out = String::new();
            let _ = s.read_to_string(&mut out);
            t.join().unwrap();
            out
        };
        let pre = ask(format!("OPTIONS /add HTTP/1.1\r\nOrigin: {SPOTIFY_ORIGIN}\r\nAccess-Control-Request-Headers: x-vgd,content-type\r\n\r\n"));
        assert!(
            pre.starts_with("HTTP/1.1 204") && pre.contains("Access-Control-Allow-Headers: X-VGD"),
            "{pre}"
        );
        let body = r#"{"name":"P","service":"Spotify","tracks":[]}"#;
        let post = ask(format!("POST /add HTTP/1.1\r\nOrigin: {SPOTIFY_ORIGIN}\r\nX-VGD: 1\r\nContent-Length: {}\r\n\r\n{body}", body.len()));
        assert!(
            post.starts_with("HTTP/1.1 200")
                && post.contains(&format!("Access-Control-Allow-Origin: {SPOTIFY_ORIGIN}")),
            "{post}"
        );
        let evil = ask("OPTIONS /add HTTP/1.1\r\nOrigin: https://evil.example\r\n\r\n".into());
        assert!(
            evil.starts_with("HTTP/1.1 403") && !evil.contains("Allow-Origin"),
            "{evil}"
        );
        // Расширение браузера: префлайт на /cookies тоже обязан проходить (иначе
        // chrome fetch не отправляет сам запрос — «программа не запущена» при живой программе),
        // и с разрешением на приватную сеть (PNA), и с эхом origin расширения.
        let pre_ext = ask("OPTIONS /cookies?service=bandcamp HTTP/1.1\r\nOrigin: chrome-extension://vgd-test\r\nAccess-Control-Request-Headers: x-vgd,content-type\r\n\r\n".into());
        assert!(
            pre_ext.starts_with("HTTP/1.1 204")
                && pre_ext.contains("Access-Control-Allow-Origin: chrome-extension://vgd-test")
                && pre_ext.contains("Access-Control-Allow-Private-Network: true"),
            "{pre_ext}"
        );
    }


    #[test]
    fn batch_origin_allowlist() {
        let origin = "chrome-extension://fixture";
        let mut req = Request {
            method: "GET".into(),
            path: "/status?t=1".into(),
            body: vec![],
            headers: vec![
                ("origin".into(), origin.into()),
                ("host".into(), LOCAL_VGD_HOST.into()),
                ("x-vgd".into(), "1".into()),
            ],
        };
        assert!(trusted_popup(&req, true, Some(origin)));
        assert!(!trusted_popup(&req, false, Some(origin)));
        assert!(!trusted_popup(&req, true, None));
        assert!(!trusted_popup(&req, true, Some("chrome-extension://other")));
        req.headers.push(("origin".into(), origin.into()));
        assert!(!trusted_popup(&req, true, Some(origin)));
        req.headers.pop();
        req.headers.pop();
        assert!(!trusted_popup(&req, true, Some(origin)));
    }

    /// `POST /add` даёт номер заявки, `GET /status` отдаёт её состояние; `/show` — просьба показать окно.
    #[test]
    fn tickets_and_show() {
        let ask = |req: String| -> (String, Vec<Incoming>) {
            let l = TcpListener::bind("127.0.0.1:0").unwrap();
            let a = l.local_addr().unwrap();
            let t = std::thread::spawn(move || {
                let (c, _) = l.accept().unwrap();
                let got = std::sync::Mutex::new(Vec::new());
                let _ = handle(c, IpAddr::from([127, 0, 0, 1]), &|m| {
                    got.lock().unwrap().push(m)
                });
                got.into_inner().unwrap()
            });
            let mut s = TcpStream::connect(a).unwrap();
            s.write_all(req.as_bytes()).unwrap();
            let mut out = String::new();
            let _ = s.read_to_string(&mut out);
            (out, t.join().unwrap())
        };
        for headers in [
            "X-VGD: 1",
            "Origin: https://open.spotify.com\r\nX-VGD-MCP: fake",
        ] {
            let (out, got) = ask(format!(
                "POST /mcp/queue HTTP/1.1\r\n{headers}\r\nContent-Length: 0\r\n\r\n"
            ));
            assert!(out.starts_with("HTTP/1.1 403"));
            assert!(!out.contains("Access-Control-Allow-Origin"));
            assert!(got.is_empty());
        }
        let body = r#"{"url":"https://vimeo.com/1"}"#;
        let (out, got) = ask(format!(
            "POST /add HTTP/1.1\r\nX-VGD: 1\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        ));
        let v: serde_json::Value =
            serde_json::from_str(out.split("\r\n\r\n").nth(1).unwrap()).unwrap();
        let t = v["ticket"].as_u64().expect("номер заявки");
        assert_eq!(
            got,
            vec![Incoming::Add {
                urls: vec!["https://vimeo.com/1".into()],
                ticket: Some(t)
            }]
        );
        let (st, _) = ask(format!("GET /status?t={t} HTTP/1.1\r\nX-VGD: 1\r\n\r\n"));
        assert!(st.contains(r#""state":"queued""#), "{st}");
        assert!(!st.contains("\"queue\""));
        if std::env::var("VGD_TRUSTED_EXTENSION_ORIGIN").as_deref()
            == Ok("chrome-extension://fixture")
        {
            use crate::queue::{
                batch::{Batch, Item},
                Queue, State,
            };
            let mut queue = Queue::new(
                crate::settings::Settings::default(),
                std::sync::Arc::new(|_| {}),
            );
            let id = queue.add("private fixture".into(), Default::default(), None, None);
            assert!(update_queue_ticket(t, &queue, &[id]));
            assert_eq!(ticket(t).unwrap().2["state"], "queued");
            queue.jobs[0].state = State::Paused;
            queue.jobs[0].stage = "wait".into();
            assert!(update_queue_ticket(t, &queue, &[id]));
            let snapshot = ticket(t).unwrap();
            assert_eq!(snapshot.0, "queued");
            assert_eq!(snapshot.2["state"], "deferred");
            assert_eq!(snapshot.2["deferredCause"], "unknown");
            queue.restore_deferred(id, vgd_core::telegram_dl::Hold::NeedsReview);
            assert!(update_queue_ticket(t, &queue, &[id]));
            assert_eq!(ticket(t).unwrap().2["deferredCause"], "review_required");
            queue.restore_deferred(id, vgd_core::telegram_dl::Hold::Unknown);
            assert!(update_queue_ticket(t, &queue, &[id]));
            assert_eq!(ticket(t).unwrap().2["deferredCause"], "unknown");
            assert!(snapshot.2["result"].is_null());
            let rows: Vec<Item> = (0..2959)
                .map(|i| {
                    serde_json::from_value(serde_json::json!({
                        "key":format!("id{i}"),"title":"private fixture","source":"fixture",
                        "attempts":1,"status":if i<2389 {"Saved"} else {"Missing"}
                    }))
                    .unwrap()
                })
                .collect();
            queue.jobs[0].batch = Batch::from(rows);
            queue.jobs[0].state = State::Running;
            assert!(update_queue_ticket(t, &queue, &[id]));
            assert_eq!(ticket(t).unwrap().2["state"], "running");
            queue.jobs[0].state = State::Error;
            assert!(!update_queue_ticket(t, &queue, &[id]));
            for origin in ["chrome-extension://fixture", "chrome-extension://other"] {
                let (response, events) = ask(format!("GET /status?t={t} HTTP/1.1\r\nHost: {LOCAL_VGD_HOST}\r\nOrigin: {origin}\r\nX-VGD: 1\r\n\r\n"));
                assert!(events.is_empty());
                let json: serde_json::Value =
                    serde_json::from_str(response.split("\r\n\r\n").nth(1).unwrap()).unwrap();
                if origin.ends_with("fixture") {
                    assert_eq!(
                        json["queue"],
                        serde_json::json!({"version":1,"ticket":t,"state":"partial","result":"partial","availability":"available","totals":{"total":2959,"processed":2959,"successful":2389,"missing":570,"pending":0}})
                    );
                    assert!(!response.contains("private fixture"));
                    println!("VGD_QUEUE_FIXTURE={json}");
                } else {
                    assert!(json.get("queue").is_none());
                }
            }
        }
        // Язык интерфейса для расширения и Spicetify: только ru/en.
        assert!(
            st.contains(r#""lang":"ru""#) || st.contains(r#""lang":"en""#),
            "{st}"
        );
        set_ticket(t, "done", "файлов: 1");
        let (st, _) = ask(format!("GET /status?t={t} HTTP/1.1\r\nX-VGD: 1\r\n\r\n"));
        assert!(st.contains(r#""state":"done""#), "{st}");
        let (_, got) = ask("POST /show HTTP/1.1\r\nX-VGD: 1\r\nContent-Length: 0\r\n\r\n".into());
        assert_eq!(got, vec![Incoming::Show]);
        // Без заголовка X-VGD (обычная страница) — отказ.
        let (out, got) = ask("POST /show HTTP/1.1\r\nContent-Length: 0\r\n\r\n".into());
        assert!(out.starts_with("HTTP/1.1 403") && got.is_empty());
    }

    /// Куки нового сервиса (`service=bandcamp`): без включённой галочки в настройках эндпоинт
    /// отвечает `unwanted` — и на чтение (GET), и на запись (POST). Эндпоинт generic: он сам
    /// понимает новый ключ, как только ядро добавит его в `accounts::wanted`.
    /// Настройки подменены дефолтными (`SETTINGS_LOADER`): тест не читает живой
    /// `%APPDATA%` разработчика, где `bc_acc` может быть включён — иначе ожидание
    /// `unwanted` падало ровно на тех машинах, где вход в Bandcamp уже настроен.
    #[test]
    fn cookies_bandcamp_unwanted_without_switch() {
        {
            let mut loader = SETTINGS_LOADER.lock().unwrap_or_else(|e| e.into_inner());
            *loader = default_settings;
        }
        let ask = |req: String| -> String {
            let l = TcpListener::bind("127.0.0.1:0").unwrap();
            let a = l.local_addr().unwrap();
            let t = std::thread::spawn(move || {
                let (c, _) = l.accept().unwrap();
                let _ = handle(c, IpAddr::from([127, 0, 0, 1]), &|_| {});
            });
            let mut s = TcpStream::connect(a).unwrap();
            s.write_all(req.as_bytes()).unwrap();
            let mut out = String::new();
            let _ = s.read_to_string(&mut out);
            t.join().unwrap();
            out
        };
        let get = ask("GET /cookies?service=bandcamp HTTP/1.1\r\nX-VGD: 1\r\nOrigin: chrome-extension://vgd-test\r\n\r\n".to_string());
        assert!(
            get.starts_with("HTTP/1.1 200") && get.contains(r#""state":"unwanted""#),
            "{get}"
        );
        // Без Origin (fetch из service worker расширения его не шлёт) — тоже 200, не 403.
        let get_no_origin =
            ask("GET /cookies?service=bandcamp HTTP/1.1\r\nX-VGD: 1\r\n\r\n".to_string());
        assert!(
            get_no_origin.starts_with("HTTP/1.1 200")
                && get_no_origin.contains(r#""state":"unwanted""#),
            "{get_no_origin}"
        );
        let body = r#"{"service":"bandcamp","cookies":[{"name":"identity","value":"x"}]}"#;
        let post = ask(format!(
            "POST /cookies HTTP/1.1\r\nX-VGD: 1\r\nOrigin: chrome-extension://vgd-test\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        ));
        {
            let mut loader = SETTINGS_LOADER.lock().unwrap_or_else(|e| e.into_inner());
            *loader = load_real_settings;
        }
        assert!(
            post.starts_with("HTTP/1.1 200") && post.contains(r#""state":"unwanted""#),
            "{post}"
        );
    }

    // ---------- LAN bridge ----------

    /// Тесты пары идут по очереди: `pair_with_code` меняет общий `LAN_TOKEN` и коды.
    static PAIR_TESTS: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// Тесты не пишут settings.json пользователя (pair только вращает токен в памяти).
    fn pair_saves_nothing() {
        *PAIR_SAVE.lock().unwrap_or_else(|e| e.into_inner()) = |_: &str| Ok(());
    }

    #[test]
    fn ipc_bearer_and_framing() {
        for (h, expected) in [
            ("", None), ("B", None), ("Beareя", None), ("Bearer", None),
            ("BearerX", None), ("Bearer a b", None), ("bEaReR  abc", Some("abc")),
        ] {
            let r = Request {
                method: "GET".into(), path: "/".into(), body: Vec::new(),
                headers: vec![("Authorization".into(), h.into())],
            };
            assert_eq!(bearer_token(&r), expected);
        }
        for length in ["2", "262145", "1\r\nContent-Length: 1", "abc"] {
            let input = format!("POST / HTTP/1.1\r\nContent-Length: {length}\r\n\r\nx");
            assert!(read_request(&mut input.as_bytes()).is_none());
        }
        let input = format!("GET / HTTP/1.1\r\nX: {}\r\n\r\n", "a".repeat(65536));
        assert!(read_request(&mut input.as_bytes()).is_none());
    }

    #[test]
    fn ipc_failed_pair_save_keeps_token() {
        let _guard = PAIR_TESTS.lock().unwrap();
        let before = lan_token();
        *PAIR_SAVE.lock().unwrap() = |_| Err(std::io::ErrorKind::PermissionDenied.into());
        assert!(pair_with_code(&new_pair_code(), "test").is_err());
        assert_eq!(lan_token(), before);
        pair_saves_nothing();
    }

    #[test]
    fn ipc_retry_reuses_receipt() {
        struct Mock(std::io::Cursor<Vec<u8>>, Vec<u8>);
        impl Read for Mock {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> { self.0.read(buf) }
        }
        impl Write for Mock {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> { self.1.write(buf) }
            fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
        }
        let calls = std::cell::Cell::new(0);
        let body = r#"{"url":"https://vimeo.com/2","requestId":"mock-retry"}"#;
        let raw = format!("POST /add HTTP/1.1\r\nX-VGD: 1\r\nContent-Length: {}\r\n\r\n{body}", body.len());
        for attempt in 0..3 {
            let mut stream = Mock(std::io::Cursor::new(raw.clone().into_bytes()), Vec::new());
            dispatch(&mut stream, IpAddr::from([127,0,0,1]), &|_| {
                calls.set(calls.get() + 1);
                attempt > 0
            }).unwrap();
            let response = String::from_utf8(stream.1).unwrap();
            assert_eq!(response.contains("\"accepted\":true"), attempt > 0);
        }
        assert_eq!(calls.get(), 2);
    }

    /// Запрос с чужого адреса: без Bearer или с неверным токеном — 403 на legacy и /lan/*;
    /// с правильным токеном — проходит. Loopback работает как раньше (без токена).
    #[test]
    fn lan_requires_bearer_from_non_loopback() {
        let peer = IpAddr::from([192, 168, 1, 7]); // «телефон»
        let token = "tok".repeat(16);
        let req = |method: &str, path: &str, auth: Option<&str>| Request {
            method: method.into(),
            path: path.into(),
            headers: match auth {
                Some(t) => vec![("authorization".into(), format!("Bearer {t}"))],
                None => vec![],
            },
            body: b"{}".to_vec(),
        };
        for path in [
            "/add",
            "/cookies",
            "/status?t=1",
            "/ping",
            "/show",
            "/hello",
            "/lan/add",
            "/lan/sync-bundle",
        ] {
            let m = if path.starts_with("/lan/add") {
                "POST"
            } else {
                "GET"
            };
            // Без токена — отказ.
            assert!(
                !authorized(peer, &req(m, path, None), &token),
                "{path}: без токена должно быть 403"
            );
            // Неверный токен (включая префикс настоящего) — отказ.
            assert!(
                !authorized(peer, &req(m, path, Some("wrong")), &token),
                "{path}: неверный токен должно быть 403"
            );
            assert!(
                !authorized(peer, &req(m, path, Some(&token[..token.len() / 2])), &token),
                "{path}: половина токена должно быть 403"
            );
            // Правильный токен — пропустить.
            assert!(
                authorized(peer, &req(m, path, Some(&token)), &token),
                "{path}: с правильным токеном должно пускать"
            );
        }
        // Loopback — как раньше: без токена тоже разрешено (проверку делают allowed() и маршрут).
        assert!(authorized(
            IpAddr::from([127, 0, 0, 1]),
            &req("GET", "/ping", None),
            &token
        ));
        // Пустой сохранённый токен никого с сети не пускает, даже с совпадающим пустым Bearer.
        assert!(!authorized(peer, &req("GET", "/ping", Some("")), ""));
        assert!(!authorized(peer, &req("GET", "/ping", None), ""));
        // Вариации заголовка.
        let odd = Request {
            method: "GET".into(),
            path: "/ping".into(),
            headers: vec![("Authorization".into(), "bearer   tok-tok  ".into())],
            body: vec![],
        };
        assert!(authorized(peer, &odd, "tok-tok"));
        let wrong_scheme = Request {
            method: "GET".into(),
            path: "/ping".into(),
            headers: vec![("Authorization".into(), "Basic dG9r".into())],
            body: vec![],
        };
        assert!(!authorized(peer, &wrong_scheme, "dG9r"));
    }

    /// `POST /pair`: живой код — выдаёт новый токен (и сгорает), мёртвый/повторный — отказ.
    /// Проверка через чистые функции кодов (`lan.rs`) + настоящий `pair_with_code`.
    #[test]
    fn pair_one_time_code_flow() {
        let _g = PAIR_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        pair_saves_nothing();
        // Настоящий поток с кодом из статического хранилища.
        let code = new_pair_code();
        let token = pair_with_code(&code, "телефон").expect("живой код принимается");
        assert_eq!(token.len(), 64);
        assert!(!lan_token().is_empty(), "токен в памяти задан");
        assert!(
            pair_with_code(&code, "телефон").is_err(),
            "код сгорает после первого успеха"
        );
        assert!(pair_with_code("", "телефон").is_err());
        assert!(pair_with_code(&token, "телефон").is_err(), "код ≠ токен");
        // TTL через чистые функции: срок 120 с (см. тесты lan.rs для границ).
        let mut codes = lan::PairCodes::new();
        let c = lan::new_pair_code(&mut codes, 1000);
        assert!(lan::take_pair_code(
            &mut codes,
            &c,
            1000 + lan::PAIR_TTL_SECS - 1
        ));
        assert!(!lan::take_pair_code(&mut codes, &c, 1111));
    }

    /// Тело `POST /pair` имеет границу размера и требует код.
    #[test]
    fn pair_request_bounds() {
        assert!(pair_request(b"{}").is_err());
        assert!(pair_request(br#"{"device_name":"x"}"#).is_err());
        assert!(pair_request(b"{bad json").is_err());
        let big = format!("{{\"one_time_code\":\"{}\"}}", "a".repeat(17 * 1024));
        assert!(pair_request(big.as_bytes()).is_err(), "тело больше 16 КиБ");
        // Валидный json с несуществующим кодом — «не найден» (а не ошибка разбора).
        assert!(pair_request(br#"{"one_time_code":"no-such-code"}"#).is_err());
    }

    /// Валидация ссылок LAN-клиентов: тот же фильтр, что у расширения.
    #[test]
    fn lan_add_url_validation() {
        let body = |j: &str| urls_from_body(j.as_bytes());
        assert_eq!(
            body(r#"{"url":"https://ok.example/a"}"#),
            vec!["https://ok.example/a".to_string()]
        );
        assert_eq!(
            body(
                r#"{"urls":["http://ok.example","javascript:alert(1)","  https://spaced.example  ","magnet:?xt=urn:btih:0123456789012345678901234567890123456789"]}"#
            ),
            vec![
                "http://ok.example".to_string(),
                "https://spaced.example".to_string()
            ]
        );
        // Пустой список и не-ссылки — ничего.
        assert!(body(r#"{}"#).is_empty());
        assert!(body(r#"{"url":"file://C:/x"}"#).is_empty());
        assert!(body(r#"{"url":""}"#).is_empty());
    }

    /// Окно входа в аккаунт (программа открывает сайт с меткой #vgd-login) — не загрузка:
    /// никогда не попадает в очередь, по какому бы пути её ни прислали.
    #[test]
    fn login_windows_are_not_queued() {
        let body = |j: &str| urls_from_body(j.as_bytes());
        assert!(body(r#"{"url":"https://bandcamp.com/#vgd-login"}"#).is_empty());
        assert!(body(r#"{"url":"https://music.youtube.com/#vgd-login"}"#).is_empty());
        assert!(body(r#"{"url":"https://soundcloud.com/#VGD-LOGIN"}"#).is_empty());
        assert!(
            body(r#"{"urls":["https://ok.example/a","https://bandcamp.com/#vgd-login"]}"#)
                .eq(&vec!["https://ok.example/a".to_string()])
        );
        // Легитимные ссылки bandcamp (трек/альбом/скачивание) — как раньше.
        assert_eq!(
            body(r#"{"url":"https://doctorturtle.bandcamp.com/track/jolenta-clears-the-table"}"#),
            vec!["https://doctorturtle.bandcamp.com/track/jolenta-clears-the-table".to_string()]
        );
    }

    /// SoundCloud-витрины (stream, you, charts, search…) — не загрузка: из очереди
    /// отсекаются, треки, сеты и профили артистов проходят.
    #[test]
    fn soundcloud_storefronts_are_not_queued() {
        let body = |j: &str| urls_from_body(j.as_bytes());
        for bad in [
            "https://soundcloud.com",
            "https://soundcloud.com/",
            "https://soundcloud.com/stream",
            "https://soundcloud.com/you/library",
            "https://soundcloud.com/discover",
            "https://soundcloud.com/search?q=x",
            "https://soundcloud.com/charts/top",
            "https://soundcloud.com/settings/account",
            "https://soundcloud.com/upload",
            "https://soundcloud.com/pro",
            "https://soundcloud.com/pages/legal",
        ] {
            assert!(
                body(&format!(r#"{{"url":"{bad}"}}"#)).is_empty(),
                "витрина не должна попадать в очередь: {bad}"
            );
        }
        for good in [
            "https://soundcloud.com/artist/track-name",
            "https://soundcloud.com/artist/sets/ep",
            "https://soundcloud.com/artist",
        ] {
            assert_eq!(
                body(&format!(r#"{{"url":"{good}"}}"#)),
                vec![good.to_string()]
            );
        }
        // Ссылки других сервисов фильтр SoundCloud не задевает.
        assert_eq!(
            body(r#"{"url":"https://ok.example/a"}"#),
            vec!["https://ok.example/a".to_string()]
        );
    }

    /// Local TLS fixture with the same authorization path as an external phone.
    #[test]
    fn pair_and_sync_bundle_over_tls() {
        let _g = PAIR_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        pair_saves_nothing();
        let dir = std::env::temp_dir().join(lan::new_token());
        let (config, cert) = lan::tls_config_at(&dir).unwrap();
        let mut roots = rustls::RootCertStore::empty();
        roots.add(rustls::pki_types::CertificateDer::from(cert)).unwrap();
        let client = std::sync::Arc::new(rustls::ClientConfig::builder_with_provider(
            rustls::crypto::ring::default_provider().into(),
        ).with_safe_default_protocol_versions().unwrap()
            .with_root_certificates(roots).with_no_client_auth());
        LAN_ON.store(true, std::sync::atomic::Ordering::Release);
        let ask = |req: String| -> String {
            let l = TcpListener::bind("127.0.0.1:0").unwrap();
            let a = l.local_addr().unwrap();
            let server = config.clone();
            let t = std::thread::spawn(move || {
                let (c, _) = l.accept().unwrap();
                let tls = rustls::ServerConnection::new(server).unwrap();
                let conn = Deadline(c, std::time::Instant::now() + Duration::from_secs(5));
                let mut stream = rustls::StreamOwned::new(tls, conn);
                dispatch(&mut stream, IpAddr::from([192, 168, 1, 2]), &|_| true).unwrap();
                stream.conn.send_close_notify();
                stream.flush().unwrap();
            });
            let socket = TcpStream::connect(a).unwrap();
            socket.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let tls = rustls::ClientConnection::new(client.clone(), "localhost".try_into().unwrap()).unwrap();
            let mut s = rustls::StreamOwned::new(tls, socket);
            s.write_all(req.as_bytes()).unwrap();
            let mut out = String::new();
            s.read_to_string(&mut out).unwrap();
            t.join().unwrap();
            out
        };
        let code = new_pair_code();
        let body = format!(r#"{{"one_time_code":"{code}","device_name":"pixel"}}"#);
        let out = ask(format!(
            "POST /pair HTTP/1.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        ));
        assert!(out.starts_with("HTTP/1.1 200"), "{out}");
        let v: serde_json::Value =
            serde_json::from_str(out.split("\r\n\r\n").nth(1).unwrap()).unwrap();
        assert_eq!(v["ok"], true);
        let token = v["paired_token"].as_str().unwrap().to_string();
        assert_eq!(v["device_name"].as_str().unwrap(), lan::device_name());
        // Повтор того же кода — отказ.
        let out = ask(format!(
            "POST /pair HTTP/1.1\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        ));
        assert!(out.starts_with("HTTP/1.1 403"), "{out}");
        // С выданным токеном телефон получает sync bundle (конверт) и /lan/add принимает ссылку.
        // С loopback legacy-правила прежние: X-VGD обязателен (расширения и второй запуск).
        let bundle = ask(format!(
            "GET /lan/sync-bundle HTTP/1.1\r\nHost: pc\r\nX-VGD: 1\r\nAuthorization: Bearer {token}\r\n\r\n"
        ));
        assert!(bundle.starts_with("HTTP/1.1 200"), "{bundle}");
        let env = bundle.split("\r\n\r\n").nth(1).unwrap();
        let v: serde_json::Value = serde_json::from_str(env).unwrap();
        assert_eq!(v["v"], 1);
        assert!(
            crate::lan::open(&token, env).is_ok(),
            "телефон расшифрует конверт"
        );
        let add = ask(format!(
            "POST /lan/add HTTP/1.1\r\nX-VGD: 1\r\nAuthorization: Bearer {token}\r\nContent-Length: {}\r\n\r\n{{\"url\":\"https://vimeo.com/2\"}}",
            r#"{"url":"https://vimeo.com/2"}"#.len()
        ));
        assert!(add.contains("\"added\":1"), "{add}");
        revoke_pair().unwrap();
        assert!(ask(format!("GET /lan/sync-bundle HTTP/1.1\r\nAuthorization: Bearer {token}\r\n\r\n"))
            .starts_with("HTTP/1.1 403"));
        LAN_ON.store(false, std::sync::atomic::Ordering::Release);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
