//! Проверка cloudflare для KHInsider — «невидимый браузер».
//!
//! Отдельный процесс программы (`--khinsider-agent`) открывает downloads.khinsider.com в скрытом
//! окне WebView2 (движок Edge, есть в Windows 10/11) с той же папкой данных, что и окно проверки
//! (`--khinsider-login`). В странице работает `khinsider_agent.js`: fetch страниц сайта с куками
//! пользователя. Связь с процессом — строки JSON: запросы в stdin, ответы в stdout. Пароль
//! программа не видит: проверку пользователь проходит сам, сессия хранится в папке WebView2.

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::appinfo::{command, data_dir};
use vgd_core::khinsider_dl::{KhinsiderBackend, KHINSIDER_AGENT_JS, UA};
use crate::i18n::tr;
use crate::tr_format;

fn webview_dir() -> PathBuf {
    data_dir().join("webview2")
}

/// Состояние проверки cloudflare для настроек: `ready` | `expired` | `none`.
pub fn state() -> String {
    vgd_core::khinsider_dl::read_state()
}

/// Exe окна программы (у него есть режимы `--khinsider-login` / `--khinsider-agent`).
fn gui_exe() -> Option<PathBuf> {
    let me = std::env::current_exe().ok()?;
    let name = me.file_name()?.to_string_lossy().to_lowercase();
    if name.contains("vgd-gui") || name.contains("very good downloader") {
        return Some(me);
    }
    ["Very Good Downloader.exe", "vgd-gui.exe"]
        .iter()
        .map(|n| me.with_file_name(n))
        .find(|p| p.exists())
}

/// Открыть окно проверки cloudflare (пользователь решает её сам, на странице downloads.khinsider.com).
pub fn open_login() -> Result<(), String> {
    let exe = gui_exe().ok_or(tr("не найдено окно программы", "app window not found"))?;
    std::process::Command::new(exe)
        .arg("--khinsider-login")
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

// ---------- клиент: процесс-агент и запросы к нему ----------

struct Agent {
    child: Child,
    stdin: ChildStdin,
    rx: Receiver<Value>,
    next: u64,
}

static AGENT: Mutex<Option<Agent>> = Mutex::new(None);
/// Последняя неудача запуска (нет связи, проверка не пройдена): не пробуем снова для каждой страницы.
static FAILED: Mutex<Option<(Instant, String)>> = Mutex::new(None);

fn start_agent() -> Result<Agent, String> {
    let exe = gui_exe().ok_or(tr("не найдено окно программы для страниц khinsider", "app window for khinsider pages not found"))?;
    let mut child = command(exe)
        .arg("--khinsider-agent")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| tr_format!("не запустился агент khinsider: {e}", "couldn't start the khinsider agent: {e}"))?;
    let stdin = child
        .stdin
        .take()
        .ok_or(tr("нет stdin", "no stdin"))?;
    let stdout = child
        .stdout
        .take()
        .ok_or(tr("нет stdout", "no stdout"))?;
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Ok(v) = serde_json::from_str::<Value>(&line) {
                if tx.send(v).is_err() {
                    break;
                }
            }
        }
    });
    let mut a = Agent {
        child,
        stdin,
        rx,
        next: 1,
    };
    // Ждём, пока страница загрузится и скажет, пройдена ли проверка cloudflare.
    // Промежуточные состояния («челлендж автопроходится») — не фатально: агент сам
    // пришлёт ready. На expired даём запас — фоновая проверка может автопройтись
    // сразу после опроса и перезагрузить страницу в готовую.
    let start = Instant::now();
    let end = start + Duration::from_secs(40);
    let mut expired_at: Option<Instant> = None;
    loop {
        let hard_end = expired_at.map_or(end, |t| t + Duration::from_secs(15));
        let left = hard_end.saturating_duration_since(Instant::now());
        match a.rx.recv_timeout(left) {
            Ok(v) if v["type"] == "state" => {
                if v["state"].as_str() == Some(vgd_core::khinsider_dl::STATE_READY) {
                    return Ok(a);
                }
                if v["state"].as_str() == Some(vgd_core::khinsider_dl::STATE_EXPIRED)
                    && expired_at.is_none()
                {
                    expired_at = Some(Instant::now());
                }
            }
            Ok(_) => {}
            Err(_) => break,
        }
    }
    let _ = a.child.kill();
    Err(if expired_at.is_some() {
        tr("cloudflare_expired: проверка cloudflare в окне агента не пройдена", "cloudflare_expired: cloudflare check in the agent window didn't pass").to_string()
    } else {
        tr("страница khinsider не загрузилась (нет связи или нужен webview2)", "khinsider page didn't load (offline or webview2 required)").to_string()
    })
}

/// Страницы khinsider для ядра (`vgd_core::khinsider_dl`): процесс-агент с WebView2.
pub struct WebView2Khinsider;

impl KhinsiderBackend for WebView2Khinsider {
    fn direct_fetch(&self, url: &str) -> Result<String, String> {
        call(url)
    }
}

/// Подключить страницы khinsider к ядру. Вызывается при запуске окна и консоли.
pub fn install() {
    vgd_core::khinsider_dl::set_backend(std::sync::Arc::new(WebView2Khinsider));
}

/// HTML страницы khinsider. Первый вызов запускает фоновый процесс (несколько секунд), дальше — быстро.
fn call(url: &str) -> Result<String, String> {
    let mut guard = AGENT.lock().unwrap_or_else(|e| e.into_inner());
    if guard
        .as_mut()
        .is_some_and(|a| a.child.try_wait().ok().flatten().is_some())
    {
        *guard = None; // процесс завершился — запустим заново
    }
    if guard.is_none() {
        let mut failed = FAILED.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, e)) = failed.as_ref() {
            if at.elapsed() < Duration::from_secs(300) {
                return Err(e.clone());
            }
        }
        match start_agent() {
            Ok(a) => {
                *failed = None;
                *guard = Some(a);
            }
            Err(e) => {
                *failed = Some((Instant::now(), e.clone()));
                return Err(e);
            }
        }
    }
    let a = guard.as_mut().unwrap();
    let rid = a.next;
    a.next += 1;
    let req = json!({ "rid": rid, "url": url });
    if writeln!(a.stdin, "{req}")
        .and_then(|_| a.stdin.flush())
        .is_err()
    {
        *guard = None;
        return Err(tr("запрос khinsider прервался", "khinsider request was interrupted").into());
    }
    // Челлендж сам проходится навигацией: челлендж (до 8 с) + навигация + fetch.
    let end = Instant::now() + Duration::from_secs(45);
    loop {
        match a
            .rx
            .recv_timeout(end.saturating_duration_since(Instant::now()))
        {
            Ok(v) if v["rid"].as_u64() == Some(rid) => {
                if let Some(e) = v["error"].as_str() {
                    let reason = v["reason"].as_str().unwrap_or("");
                    return Err(if e == "cloudflare_expired" {
                        format!("cloudflare_expired: {reason}")
                    } else {
                        format!("khinsider: {e}: {reason}")
                    });
                }
                return Ok(v["text"].as_str().unwrap_or("").to_string());
            }
            Ok(_) => {}
            Err(_) => {
                let _ = a.child.kill();
                *guard = None;
                return Err(tr("khinsider не ответил за 45 с", "khinsider didn't respond within 45 s").into());
            }
        }
    }
}

// ---------- сам процесс с окном WebView2 ----------

enum UserEvent {
    Eval(String),
    Quit,
}

/// Режим процесса: `login` — видимое окно проверки; иначе скрытый агент страниц (stdin/stdout).
pub fn run_window(login: bool) -> Result<(), String> {
    use tao::event::{Event, WindowEvent};
    use tao::event_loop::{ControlFlow, EventLoopBuilder};
    use tao::window::WindowBuilder;
    use wry::{WebContext, WebViewBuilder, WebViewBuilderExtWindows};

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    // Скрытому агенту — реальный размер виртуального окна: Cloudflare Turnstile палит
    // нулевые/крошечные innerWidth и innerHeight. Окну входа хватало 960×760.
    let (w, h) = if login {
        (960.0, 760.0)
    } else {
        (1280.0, 800.0)
    };
    let window = WindowBuilder::new()
        .with_title(tr("Проверка KHInsider — Very Good Downloader", "khinsider verification — very good downloader"))
        .with_inner_size(tao::dpi::LogicalSize::new(w, h))
        .with_visible(login)
        .build(&event_loop)
        .map_err(|e| e.to_string())?;
    let mut ctx = WebContext::new(Some(webview_dir()));
    let proxy_state = proxy.clone();
    let ipc = move |req: wry::http::Request<String>| {
        let body = req.body();
        if let Ok(v) = serde_json::from_str::<Value>(body) {
            if v["type"] == "state" && login {
                // окно проверки: состояние страницы (ready/expired) — в файл состояния;
                // чистая страница — проверка пройдена, окно закрывается само.
                // Промежуточные состояния (челлендж автопроходится) в файл не пишем —
                // только итог: ready | expired | none.
                let state = v["state"]
                    .as_str()
                    .unwrap_or(vgd_core::khinsider_dl::STATE_NONE);
                let final_state = matches!(
                    state,
                    vgd_core::khinsider_dl::STATE_READY
                        | vgd_core::khinsider_dl::STATE_EXPIRED
                        | vgd_core::khinsider_dl::STATE_NONE
                );
                if final_state {
                    let _ = vgd_core::khinsider_dl::write_state(state);
                    if state == vgd_core::khinsider_dl::STATE_READY {
                        let _ = proxy_state.send_event(UserEvent::Quit);
                    }
                }
            }
        }
        if !login {
            // агент: все сообщения страницы (состояние и ответы на rid) — наружу в stdout
            let mut out = std::io::stdout().lock();
            let _ = writeln!(out, "{body}");
            let _ = out.flush();
        }
    };
    // Оба окна на downloads.khinsider.com: куку cloudflare выдаёт именно этот
    // поддомен, на нём же работают и агент, и все страницы сайта.
    let url = "https://downloads.khinsider.com/";
    // Stealth против палева автоматизации: без флагов управления браузером
    // (navigator.webdriver) и с тем же свежим UA, что у запросов ядра
    // (`khinsider_dl::UA`) — Cloudflare сверяет заголовки и JS-окружение между
    // собой. Аргументы заменяют дефолтные wry, поэтому msWebOOUI-набор возвращаем.
    // UA дублируем и свойством WebView2 (SetUserAgent): оно надёжнее командной строки.
    let stealth = format!(
        "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection \
         --disable-blink-features=AutomationControlled --user-agent=\"{UA}\""
    );
    let webview = WebViewBuilder::new_with_web_context(&mut ctx)
        .with_url(url)
        .with_user_agent(UA)
        .with_additional_browser_args(&stealth)
        .with_initialization_script(KHINSIDER_AGENT_JS)
        .with_ipc_handler(ipc)
        .build(&window)
        .map_err(|e| e.to_string())?;

    if !login {
        // Запросы программы: строки JSON {rid, url}. Закрыли stdin (программа вышла) — выходим.
        let proxy = proxy.clone();
        std::thread::spawn(move || {
            for line in std::io::stdin().lock().lines().map_while(Result::ok) {
                let Ok(v) = serde_json::from_str::<Value>(&line) else {
                    continue;
                };
                let Some(url) = v["url"].as_str() else {
                    continue;
                };
                let js = format!(
                    "window.__vgdKhiFetch && window.__vgdKhiFetch({}, {})",
                    v["rid"].as_u64().unwrap_or(0),
                    serde_json::to_string(url).unwrap_or_default()
                );
                if proxy.send_event(UserEvent::Eval(js)).is_err() {
                    break;
                }
            }
            let _ = proxy.send_event(UserEvent::Quit);
        });
    }

    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(UserEvent::Eval(js)) => {
                let _ = webview.evaluate_script(&js);
            }
            Event::UserEvent(UserEvent::Quit)
            | Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                *flow = ControlFlow::Exit;
            }
            _ => {}
        }
    });
}
