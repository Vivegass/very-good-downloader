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

/// Сколько открытый breaker остаётся закрытым для пула.
pub const POOL_BREAKER_TTL: Duration = Duration::from_secs(20 * 60);
/// Провалов подряд, после которых пул открывается.
pub const POOL_BREAKER_FAILS: u32 = 2;

/// Счётчик одного пула: провалы подряд и момент открытия.
struct Cell {
    fails: u32,
    open_until: Option<Instant>,
}

impl Cell {
    fn new() -> Self {
        Self {
            fails: 0,
            open_until: None,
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
        cell.open_until = Some(Instant::now() + POOL_BREAKER_TTL);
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
}

/// Провал означает «пул умер целиком» (нет токенов/шлюзов, сеть или кулдаун),
/// а не «этого трека нет на сервисе». Последнее — штатная работа поиска, счётчик
/// breaker'а она не двигает.
pub fn is_pool_death(err: &str) -> bool {
    let e = err.to_ascii_lowercase();
    // Штатный «не нашлось» — не провал пула.
    if e.contains("не нашл")
        || e.contains("не найден")
        || e.contains("пустой поиск")
        || e.contains("нет прямого скачивания")
        || e.contains("недоступен (нет подписки")
    {
        return false;
    }
    let marks = [
        "arl",
        "токен",
        "кулаун",
        "шлюз",
        "не сработал",
        "не отвечает",
        "сеть",
        "не задан",
        "media",
        "ни один",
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
        assert!(is_pool_death(
            "все шлюзы lossless на кулдауне — позже попробую снова"
        ));
        assert!(is_pool_death("сеть: Connection timed out"));
        assert!(is_pool_death("Deezer: ни один ARL не сработал"));
        assert!(is_pool_death("шлюзы lossless не заданы"));
        let _g = test_lock();
        reset_for_tests();
    }
}
