//! Circuit breaker мёртвых публичных пулов (Deezer ARL, Hi-Res шлюзы Tidal/Qobuz).
//!
//! Публичный пул, который отдаёт «нет рабочих токенов» / «все шлюзы на кулдауне» /
//! сетевые таймауты на каждом треке, сжигает по 15–30 секунд на песню. После двух
//! таких провалов подряд пул открывается на [`POOL_BREAKER_TTL`] — маршрутизация
//! каскада пропускает его почти мгновенно (`is_open`), не дожидаясь таймаутов.
//!
//! Личная конфигурация (`deezer_arl` в настройках, `VGD_LOSSLESS_GATEWAYS` в
//! окружении) breaker не открывает: у пользователя свой канал, и его отказ —
//! повод разобраться, а не молча пропустить источник.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use crate::i18n::tr;

/// Telegram's sponsor/captcha gate is deliberately separate from shared-source
/// breakers and is scoped to the logged-in account/session.
pub(crate) const TELEGRAM_BOT_GATE_TTL: Duration = Duration::from_secs(30 * 60);

fn telegram_bot_gates() -> &'static Mutex<HashMap<String, Instant>> {
    static GATES: OnceLock<Mutex<HashMap<String, Instant>>> = OnceLock::new();
    GATES.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Stable gate key. The caller supplies an opaque session identity (never a
/// credential); including the account prevents one login from gating another.
pub(crate) fn telegram_bot_gate_key(account_id: i64, session_id: &str) -> String {
    format!("telegram-bot:{account_id}:{session_id}")
}

pub(crate) fn telegram_bot_gate_is_open(account_id: i64, session_id: &str) -> bool {
    let key = telegram_bot_gate_key(account_id, session_id);
    let mut gates = telegram_bot_gates()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    match gates.get(&key).copied() {
        Some(until) if Instant::now() < until => true,
        Some(_) => {
            gates.remove(&key);
            false
        }
        None => false,
    }
}

pub(crate) fn open_telegram_bot_gate(account_id: i64, session_id: &str) {
    telegram_bot_gates()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .insert(
            telegram_bot_gate_key(account_id, session_id),
            Instant::now() + TELEGRAM_BOT_GATE_TTL,
        );
}

/// Сколько открытый breaker остаётся закрытым для пула.
pub const POOL_BREAKER_TTL: Duration = Duration::from_secs(20 * 60);
/// Провалов подряд, после которых пул открывается.
pub const POOL_BREAKER_FAILS: u32 = 2;
/// TTL breaker'а YouTube: анти-бот остывает дольше публичных пулов (15 минут).
pub const YT_BREAKER_TTL: Duration = Duration::from_secs(15 * 60);
/// TTL breaker'а NetEase (GD Studio): публичный шлюз после серии 5xx (включая
/// Cloudflare 520–526)/429/таймаутов пропускается 5 минут — дальше каскад не ждёт
/// его на каждом треке.
pub const NETEASE_BREAKER_TTL: Duration = Duration::from_secs(5 * 60);
/// Провалов подряд, после которых breaker NetEase открывается.
pub const NETEASE_BREAKER_FAILS: u32 = 2;
/// Поиск/инфо дольше этого при живой сети — признак того, что YouTube тянет время.
const YT_SLOW_HINT: Duration = Duration::from_secs(15);

/// Счётчик одного пула: провалы подряд, момент открытия и свой TTL.
/// YouTube-ячейкам (см. `record_yt_failure`) TTL переустанавливается на
/// [`YT_BREAKER_TTL`], остальные пулы живут со стандартными 20 минутами.
struct Cell {
    fails: u32,
    open_until: Option<Instant>,
    ttl: Duration,
}

impl Cell {
    fn new() -> Self {
        Self {
            fails: 0,
            open_until: None,
            ttl: POOL_BREAKER_TTL,
        }
    }
}

fn cells() -> &'static Mutex<HashMap<String, Cell>> {
    static CELLS: OnceLock<Mutex<HashMap<String, Cell>>> = OnceLock::new();
    CELLS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Сериализация breaker-тестов: состояние глобальное, тесты из разных модулей
/// (маршрутизация пресетов) должны не мешать друг другу.
#[cfg(test)]
pub fn test_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// Пул сейчас пропускается (breaker открыт): маршрутизация не должна его ждать.
pub fn is_open(pool: &str) -> bool {
    let mut map = cells().lock().unwrap_or_else(|e| e.into_inner());
    let Some(cell) = map.get_mut(pool) else {
        return false;
    };
    match cell.open_until {
        Some(t) if Instant::now() < t => true,
        // Срок вышел — счётчик обнуляется, пул снова пробуется.
        Some(_) => {
            *cell = Cell::new();
            false
        }
        // Не открыт: счётчик провалов не трогаем (проверки маршрутизации
        // случаются на каждом треке и не должны мешать набору провалов).
        None => false,
    }
}

/// Очередной провал публичного пула. Два подряд — breaker открывается на TTL.
pub fn record_failure(pool: &str) {
    let mut map = cells().lock().unwrap_or_else(|e| e.into_inner());
    let cell = map.entry(pool.to_string()).or_insert_with(Cell::new);
    if cell.open_until.is_some_and(|t| Instant::now() < t) {
        return; // уже открыт — счётчик не растёт
    }
    cell.fails += 1;
    if cell.fails >= POOL_BREAKER_FAILS {
        cell.open_until = Some(Instant::now() + cell.ttl);
    }
}

/// Провал с учётом личной конфигурации: у пользователя свой ARL Deezer или свои
/// шлюзы `VGD_LOSSLESS_GATEWAYS` — breaker не открываем, его отказ не «мёртвый пул».
pub fn record_pool_failure(pool: &str, personal: bool, err: &str) {
    if personal || !is_pool_death(err) {
        return;
    }
    record_failure(pool);
}

/// Пул ответил (трек скачался или штатно «трека нет») — счётчик провалов обнуляется.
pub fn record_success(pool: &str) {
    let mut map = cells().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(cell) = map.get_mut(pool) {
        *cell = Cell::new();
    }
}

/// Сброс всего состояния (для тестов).
pub fn reset_for_tests() {
    cells().lock().unwrap_or_else(|e| e.into_inner()).clear();
    telegram_bot_gates()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clear();
}

// ---------- YouTube breaker (youtube / ytmusic) ----------

/// Ключ пула для yt-источника: всё, кроме ytmusic, — «youtube».
fn yt_pool(kind: &str) -> &str {
    if kind == "ytmusic" {
        "ytmusic"
    } else {
        "youtube"
    }
}

/// Ошибка анти-бота YouTube (нужен вход/подтверждение, лимит запросов, мёртвые куки).
pub fn is_yt_bot_error(err: &str) -> bool {
    let e = err.to_ascii_lowercase();
    [
        "sign in to confirm",
        "not a bot",
        "http error 429",
        "cookies are no longer valid",
    ]
    .iter()
    .any(|k| e.contains(k))
}

/// Штатный «не нашлось» — это работа поиска, счётчик breaker'а он не двигает.
fn is_track_miss(err: &str) -> bool {
    let e = err.to_ascii_lowercase();
    e.contains("не нашл") || e.contains("не найден") || e.contains("пустой поиск")
}

/// Провал yt-источника. Бот-маркер открывает ОБА yt-пула сразу (анти-бот
/// бьёт по youtube.com и music.youtube.com одинаково); поиск/инфо дольше 15 с
/// при живой сети — счётчик провалов, два подряд открывают пул на 15 минут.
/// Заморозку не двигают: короткие ошибки и штатный «не нашлось».
pub fn record_yt_failure(kind: &str, err: &str, elapsed: Duration, online: bool) {
    if is_track_miss(err) {
        return;
    }
    let pool = yt_pool(kind);
    let mut map = cells().lock().unwrap_or_else(|e| e.into_inner());
    if is_yt_bot_error(err) {
        for p in ["youtube", "ytmusic"] {
            let cell = map.entry(p.to_string()).or_insert_with(Cell::new);
            cell.ttl = YT_BREAKER_TTL;
            cell.fails = 0;
            cell.open_until = Some(Instant::now() + YT_BREAKER_TTL);
        }
        return;
    }
    if elapsed <= YT_SLOW_HINT || !online {
        return;
    }
    let cell = map.entry(pool.to_string()).or_insert_with(Cell::new);
    cell.ttl = YT_BREAKER_TTL;
    if cell.open_until.is_some_and(|t| Instant::now() < t) {
        return; // уже открыт — счётчик не растёт
    }
    cell.fails += 1;
    if cell.fails >= POOL_BREAKER_FAILS {
        cell.open_until = Some(Instant::now() + YT_BREAKER_TTL);
    }
}

/// yt-источник сейчас пропускается (заморожен на 15 минут).
pub fn yt_is_open(kind: &str) -> bool {
    is_open(yt_pool(kind))
}

/// Успех одного из yt-источников: счётчики провалов обоих сбрасываются —
/// заморозка означает анти-бот, а не «сервис умер навсегда».
pub fn record_yt_success() {
    record_success("youtube");
    record_success("ytmusic");
}

/// Сброс yt-breaker'ов целиком (обновились куки — пробуем снова сразу).
pub fn reset_youtube() {
    let mut map = cells().lock().unwrap_or_else(|e| e.into_inner());
    map.remove("youtube");
    map.remove("ytmusic");
}

// ---------- NetEase breaker (публичный GD Studio, без личной MUSIC_U) ----------

/// Провал публичного GD-шлюза NetEase: 5xx (включая Cloudflare 520–526), 429 или
/// таймаут/сеть. Штатный «lossless не нашёлся» вызвать сюда не должен (это Ok(false)).
pub fn is_netease_death(err: &str) -> bool {
    let e = err.to_ascii_lowercase();
    if e.contains("не нашл") || e.contains("не найден") || e.contains("не нашёлся")
    {
        return false;
    }
    // Код из текста ошибки («ответил кодом 521», «ошибка шлюза (502)», «code 503»):
    // 429 и весь диапазон 500..599 (в т.ч. Cloudflare 520–526) — смерть пула сразу.
    if let Some(code) = netease_status(err) {
        return code == 429 || (500..=599).contains(&code);
    }
    e.contains("timed out")
        || e.contains("timeout")
        || crate::net::is_network_error(err)
}

/// Код HTTP/шлюза из текста ошибки, если он там есть: маркеры ошибок GD и шлюзов,
/// плюс агрегат пула «{шлюз}: 429» (код в хвосте после последнего двоеточия).
fn netease_status(err: &str) -> Option<u16> {
    let e = err.to_ascii_lowercase();
    for marker in ["кодом ", "ошибка шлюза (", "шлюз отказал (", "code "] {
        if let Some(i) = e.find(marker) {
            let digits: String = e[i + marker.len()..]
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            if let Ok(code) = digits.parse::<u16>() {
                return Some(code);
            }
        }
    }
    if let Some(i) = e.rfind(": ") {
        let tail = &e[i + 2..];
        if tail.len() == 3 && tail.bytes().all(|b| b.is_ascii_digit()) {
            return tail.parse::<u16>().ok();
        }
    }
    None
}

/// NetEase сейчас пропускается (публичный шлюз мёртв 5 минут).
pub fn netease_is_open() -> bool {
    is_open("netease")
}

/// Провал NetEase с учётом личной конфигурации: своя `netease_music_u`
/// (или свой список шлюзов) breaker не открывает. После
/// [`NETEASE_BREAKER_FAILS`] провалов подряд пул открывается на 5 минут.
pub fn record_netease_failure(err: &str, personal: bool) {
    if personal || !is_netease_death(err) {
        return;
    }
    let mut map = cells().lock().unwrap_or_else(|e| e.into_inner());
    let cell = map.entry("netease".to_string()).or_insert_with(Cell::new);
    cell.ttl = NETEASE_BREAKER_TTL;
    if cell.open_until.is_some_and(|t| Instant::now() < t) {
        return; // уже открыт — счётчик не растёт
    }
    cell.fails += 1;
    if cell.fails >= NETEASE_BREAKER_FAILS {
        cell.open_until = Some(Instant::now() + NETEASE_BREAKER_TTL);
    }
}

/// NetEase ответил (трек взят или штатно «нет lossless») — счётчик сброшен.
pub fn record_netease_success() {
    record_success("netease");
}

/// Провал означает «пул умер целиком» (нет токенов/шлюзов, сеть или кулдаун),
/// а не «этого трека нет на сервисе». Последнее — штатная работа поиска, счётчик
/// breaker'а она не двигает.
pub fn is_pool_death(err: &str) -> bool {
    let e = err.to_lowercase();
    // Штатный «не нашлось» — не провал пула (обе языковые формы).
    if e.contains("не нашл")
        || e.contains("not found")
        || e.contains("не найден")
        || e.contains("пустой поиск")
        || e.contains("empty search")
        || e.contains("нет прямого скачивания")
        || e.contains("no direct download")
        || e.contains("недоступен (нет подписки")
        || e.contains("unavailable (no subscription")
    {
        return false;
    }
    let marks = [
        "arl",
        tr("токен", "token"),
        tr("кулаун", "cooldown"),
        tr("шлюз", "gateway"),
        tr("не сработал", "didn't work"),
        tr("не отвечает", "not responding"),
        tr("сеть", "network"),
        tr("не задан", "not configured"),
        "media",
        tr("ни один", "none of"),
        "timeout",
        "timed out",
        "unreachable",
        "connection",
    ];
    marks.iter().any(|k| e.contains(k)) || crate::net::is_network_error(err)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// После двух провалов подряд пул открыт, успех сбрасывает состояние.
    #[test]
    fn opens_after_two_failures_and_success_resets() {
        let _g = test_lock();
        reset_for_tests();
        assert!(!is_open("deezer"));
        record_failure("deezer");
        assert!(!is_open("deezer"), "один провал ещё не открывает пул");
        record_failure("deezer");
        assert!(is_open("deezer"));
        // Успех после открытия закрывает breaker (пул снова пробуется)...
        record_success("deezer");
        assert!(!is_open("deezer"));
        // ...и счётчик провалов обнуляется.
        record_failure("hires");
        record_success("hires");
        record_failure("hires");
        assert!(!is_open("hires"), "успех сбросил счётчик провалов");
        record_failure("hires");
        assert!(is_open("hires"));
        reset_for_tests();
    }

    /// Пулы считаются независимо.
    #[test]
    fn pools_are_independent() {
        let _g = test_lock();
        reset_for_tests();
        record_failure("deezer");
        record_failure("deezer");
        assert!(is_open("deezer"));
        assert!(!is_open("hires"), "второй пул не затронут");
        reset_for_tests();
    }

    /// Личная конфигурация (свой ARL / свои шлюзы) breaker не открывает, штатный
    /// «трека нет» счётчик не двигает.
    #[test]
    fn personal_config_and_track_miss_do_not_open_breaker() {
        let _g = test_lock();
        reset_for_tests();
        // Личный ARL: провал не считается.
        record_pool_failure("deezer", true, "Deezer: рабочих ARL-токенов нет");
        record_pool_failure("deezer", true, "сеть: Connection timed out");
        assert!(!is_open("deezer"));
        // Кастомные шлюзы Hi-Res — то же.
        record_pool_failure("hires", true, "все шлюзы lossless на кулдауне");
        record_pool_failure("hires", true, "сеть: Connection timed out");
        assert!(!is_open("hires"));
        // Без личной конфигурации штатный «трека нет» не открывает пул...
        record_pool_failure("deezer", false, "Deezer: по поиску ничего не нашлось");
        record_pool_failure("deezer", false, "Deezer: по поиску ничего не нашлось");
        assert!(!is_open("deezer"));
        // ...а две настоящие смерти пула подряд — открывают.
        record_pool_failure("deezer", false, "Deezer: ни один ARL не сработал");
        record_pool_failure("deezer", false, "сеть: Connection timed out");
        assert!(is_open("deezer"));
        reset_for_tests();
    }

    /// Классификация ошибок: «трека нет» — штатно, «пул умер» — провал.
    #[test]
    fn pool_death_classification() {
        // Штатный отказ поиска — не провал пула.
        assert!(!is_pool_death("Deezer: по поиску ничего не нашлось"));
        assert!(!is_pool_death("Deezer: трек с ISRC ABCDEFGHIJKL не найден"));
        assert!(!is_pool_death("на Hi-Res шлюзах lossless не нашлось"));
        assert!(!is_pool_death(
            "на «Звуке» FLAC недоступен (нет подписки или прав)"
        ));
        // Мёртвый пул.
        assert!(is_pool_death(
            "Deezer: рабочих ARL-токенов нет — не удалось найти публичные"
        ));
        assert!(is_pool_death("ARL не работает: media отклонил токен (403)"));
        assert!(is_pool_death(tr(
            "все шлюзы lossless на кулдауне — позже попробую снова",
            "all lossless gateways are cooling down — will retry later"
        )));
        assert!(is_pool_death("сеть: Connection timed out"));
        assert!(is_pool_death("Deezer: ни один ARL не сработал"));
        assert!(is_pool_death("шлюзы lossless не заданы"));
        let _g = test_lock();
        reset_for_tests();
    }

    /// Бот-ошибка YouTube открывает оба yt-пула сразу, `reset_youtube` закрывает.
    #[test]
    fn yt_bot_error_opens_both_and_reset_closes() {
        let _g = test_lock();
        reset_for_tests();
        assert!(!yt_is_open("youtube"));
        assert!(!yt_is_open("ytmusic"));
        // Бот-маркер открывает сразу, даже офлайн и за 0 мс.
        record_yt_failure(
            "youtube",
            "ERROR: Sign in to confirm you're not a bot",
            Duration::ZERO,
            false,
        );
        assert!(yt_is_open("youtube"));
        assert!(yt_is_open("ytmusic"), "анти-бот замораживает оба источника");
        // Куки обновились (accounts::save) — сброс закрывает оба.
        reset_youtube();
        assert!(!yt_is_open("youtube"));
        assert!(!yt_is_open("ytmusic"));
        // 429 от ytmusic — тоже бот-маркер, снова оба.
        record_yt_failure(
            "ytmusic",
            "HTTP Error 429: Too Many Requests",
            Duration::from_secs(20),
            true,
        );
        assert!(yt_is_open("youtube") && yt_is_open("ytmusic"));
        assert!(!is_open("deezer"), "обычные пулы не затронуты");
        reset_for_tests();
    }

    /// Два таймаута дольше 15 с на живой сети открывают yt-пул на 15 минут;
    /// офлайн и короткие ошибки — нет; успех сбрасывает счётчики обоих.
    #[test]
    fn yt_timeouts_open_after_two_only_online() {
        let _g = test_lock();
        reset_for_tests();
        let err = "yt-dlp завершился с ошибкой: unable to download video data";
        record_yt_failure("youtube", err, Duration::from_secs(16), true);
        assert!(!yt_is_open("youtube"), "один таймаут ещё не открывает");
        // Офлайн: счётчик не растёт.
        record_yt_failure("youtube", err, Duration::from_secs(16), false);
        assert!(!yt_is_open("youtube"));
        record_yt_failure("youtube", err, Duration::from_secs(16), true);
        assert!(
            yt_is_open("youtube"),
            "два «живых» таймаута подряд открывают"
        );
        assert_eq!(YT_BREAKER_TTL, Duration::from_secs(15 * 60));
        // Успех сбрасывает счётчики обоих пулов.
        record_yt_success();
        assert!(!yt_is_open("youtube"));
        record_yt_failure("youtube", err, Duration::from_secs(16), true);
        assert!(!yt_is_open("youtube"), "успех обнулил счётчик");
        reset_for_tests();
    }

    /// Штатный «не нашлось» и короткие ошибки breaker YouTube не двигают.
    #[test]
    fn yt_track_miss_and_short_errors_do_not_open() {
        let _g = test_lock();
        reset_for_tests();
        record_yt_failure(
            "youtube",
            "по запросу ничего не нашлось",
            Duration::from_secs(20),
            true,
        );
        record_yt_failure(
            "youtube",
            "по запросу ничего не нашлось",
            Duration::from_secs(20),
            true,
        );
        assert!(!yt_is_open("youtube"), "«не нашлось» — это работа поиска");
        record_yt_failure(
            "ytmusic",
            "yt-dlp завершился с ошибкой",
            Duration::from_millis(300),
            true,
        );
        assert!(!yt_is_open("ytmusic"), "короткая ошибка не считается");
        reset_for_tests();
    }

    /// Классификация бот-маркеров YouTube.
    #[test]
    fn yt_bot_markers_classification() {
        assert!(is_yt_bot_error("Sign in to confirm that you're not a bot"));
        assert!(is_yt_bot_error(
            "This helps our systems confirm you're NOT A BOT"
        ));
        assert!(is_yt_bot_error("HTTP Error 429: Too Many Requests"));
        assert!(is_yt_bot_error(
            "cookies are no longer valid because the account was signed out"
        ));
        assert!(!is_yt_bot_error("video unavailable"));
        assert!(!is_yt_bot_error("сеть: Connection timed out"));
    }

    /// NetEase: две смерти GD подряд открывают breaker на 5 минут; личная
    /// MUSIC_U и штатный «не нашёлся» его не двигают, успех сбрасывает счётчик.
    #[test]
    fn netease_breaker_opens_after_two_deaths() {
        let _g = test_lock();
        reset_for_tests();
        assert_eq!(NETEASE_BREAKER_TTL, Duration::from_secs(5 * 60));
        assert!(!netease_is_open());
        // Личная cookie — breaker не открывается никогда.
        record_netease_failure("gdstudio ответил кодом 503", true);
        record_netease_failure("gdstudio ответил кодом 503", true);
        record_netease_failure("gdstudio ответил кодом 503", true);
        assert!(!netease_is_open(), "личная MUSIC_U — не публичный пул");
        // Штатный «не нашёлся» — не смерть пула.
        record_netease_failure("на шлюзах NetEase lossless не нашёлся", false);
        record_netease_failure("на шлюзах NetEase lossless не нашёлся", false);
        record_netease_failure("на шлюзах NetEase lossless не нашёлся", false);
        assert!(!netease_is_open(), "«не нашёлся» — это работа поиска");
        // Один провал ещё не открывает, второй — открывает.
        record_netease_failure("gdstudio ответил кодом 503", false);
        assert!(!netease_is_open(), "один провал ещё не открывает");
        record_netease_failure("сеть: timed out", false);
        assert!(netease_is_open(), "две смерти подряд — breaker открыт");
        // Успех сбрасывает счётчик: снова нужно две подряд.
        record_netease_success();
        assert!(!netease_is_open());
        record_netease_failure("gdstudio ответил кодом 503", false);
        assert!(!netease_is_open());
        reset_for_tests();
    }

    /// Классификация смертей GD: 429 и весь 5xx (включая Cloudflare 520–526) —
    /// да, поиск/штатный отказ — нет.
    #[test]
    fn netease_death_classification() {
        assert!(is_netease_death("gdstudio ответил кодом 503"));
        assert!(is_netease_death("gdstudio ответил кодом 429"));
        assert!(is_netease_death("gdstudio ответил кодом 521"));
        assert!(is_netease_death("gdstudio ответил кодом 520"));
        assert!(is_netease_death("gdstudio ответил кодом 522"));
        assert!(is_netease_death("gdstudio ответил кодом 524"));
        assert!(is_netease_death("gdstudio ответил кодом 526"));
        assert!(is_netease_death("ошибка шлюза (502)"));
        assert!(is_netease_death("ошибка шлюза (code 504)"));
        assert!(is_netease_death("https://gw.x: 429"));
        assert!(is_netease_death("сеть: timed out"));
        assert!(!is_netease_death("на шлюзах NetEase lossless не нашёлся"));
        assert!(!is_netease_death("gdstudio отдал html вместо json"));
        // Клиентские коды без 429 — «здесь нет», а не смерть пула.
        assert!(!is_netease_death("gdstudio ответил кодом 404"));
        assert!(!is_netease_death("отказ шлюза (code 401)"));
        let _g = test_lock();
        reset_for_tests();
    }

    #[test]
    fn telegram_bot_gate_scope_isolated() {
        let _g = test_lock();
        reset_for_tests();
        open_telegram_bot_gate(901, "session-a");
        assert!(telegram_bot_gate_is_open(901, "session-a"));
        assert!(!telegram_bot_gate_is_open(901, "session-b"));
        assert!(!telegram_bot_gate_is_open(902, "session-a"));
        // A sponsor gate is not a recorded hard miss (there is no miss state
        // in this breaker, and it does not affect unrelated source breakers).
        assert!(!is_open("telegram"));
        reset_for_tests();
    }
}
