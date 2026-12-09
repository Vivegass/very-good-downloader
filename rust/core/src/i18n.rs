//! Локализация ядра: язык интерфейса `Системный | Русский | English`.
//!
//! Текущий язык лежит в двух атомиках (`AtomicU8`), поэтому `current()` и
//! [`tr`] — это одно чтение без аллокаций и блокировок: их можно звать из
//! журнала, рендера кадра egui и фоновых потоков загрузки.
//!
//! * [`UiLang`] — выбор пользователя (хранится в `Settings::language`).
//! * [`Lang`] — фактический язык после разрешения `System`.
//!
//! Язык ОС определяется один раз: на Windows через `GetUserDefaultUILanguage`
//! (или `LANG`/`LC_ALL`, если они заданы), на Android Kotlin прокидывает
//! `Locale.getDefault().language` через [`set_system_locale`].
//!
//! Строки в коде пишутся парой «русская, английская» прямо в месте показа:
//! `tr("готово", "done")` или как шаблон `format!(tr("скачано {}", "downloaded {}"), n)`.
//! Обе строки живут в бинарнике рядом, поэтому переключение мгновенное.

use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU8, Ordering};

/// Выбор языка интерфейса в настройках.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum UiLang {
    /// Язык операционной системы (русский → русский, всё остальное → английский).
    #[default]
    System,
    /// Русский интерфейс.
    Ru,
    /// Английский интерфейс.
    En,
}

/// Фактический язык интерфейса после разрешения [`UiLang::System`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Ru,
    En,
}

impl Lang {
    /// Короткий код для IPC/расширения/Spicetify: `"ru"` или `"en"`.
    pub fn code(self) -> &'static str {
        match self {
            Self::Ru => "ru",
            Self::En => "en",
        }
    }
}

// 0 — ещё не разрешено/неизвестно, 1 — русский, 2 — английский.
const UNKNOWN: u8 = 0;
const RU: u8 = 1;
const EN: u8 = 2;

/// Выбор пользователя: 0 System, 1 Ru, 2 En.
static UI_LANG: AtomicU8 = AtomicU8::new(UNKNOWN);
/// Язык ОС: 0 неизвестен, 1 Ru, 2 En.
static SYSTEM_LANG: AtomicU8 = AtomicU8::new(UNKNOWN);
/// Разрешённый текущий язык: 0 не разрешён, 1 Ru, 2 En.
static CURRENT: AtomicU8 = AtomicU8::new(UNKNOWN);

fn encode_ui(lang: UiLang) -> u8 {
    match lang {
        UiLang::System => UNKNOWN,
        UiLang::Ru => RU,
        UiLang::En => EN,
    }
}

fn decode_ui(value: u8) -> UiLang {
    match value {
        RU => UiLang::Ru,
        EN => UiLang::En,
        _ => UiLang::System,
    }
}

fn decode_lang(value: u8) -> Lang {
    if value == RU {
        Lang::Ru
    } else {
        Lang::En
    }
}

/// Код языка ОС (первая часть `ru-RU`, `en_US`, `de-DE`).
fn env_locale() -> Option<String> {
    for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(value) = std::env::var(key) {
            let value = value.trim();
            if !value.is_empty() && value != "C" && value != "POSIX" {
                return Some(value.to_string());
            }
        }
    }
    None
}

#[cfg(windows)]
fn os_locale() -> String {
    if let Some(value) = env_locale() {
        return value;
    }
    // LANGID: младшие 10 бит — primary language id; 0x19 — русский.
    #[link(name = "kernel32")]
    extern "system" {
        fn GetUserDefaultUILanguage() -> u16;
    }
    let langid = unsafe { GetUserDefaultUILanguage() };
    if langid & 0x03ff == 0x19 {
        "ru".to_string()
    } else {
        "en".to_string()
    }
}

#[cfg(not(windows))]
fn os_locale() -> String {
    env_locale().unwrap_or_else(|| "en".to_string())
}

/// Язык ОС по коду (`"ru-RU"`, `"en_US"`, `"de-DE"`): `ru*` → русский, иначе английский.
fn lang_from_code(code: &str) -> Lang {
    let code = code.trim().to_ascii_lowercase();
    if code.starts_with("ru") {
        Lang::Ru
    } else {
        Lang::En
    }
}

fn ensure_system() -> u8 {
    let mut value = SYSTEM_LANG.load(Ordering::Relaxed);
    if value == UNKNOWN {
        value = match lang_from_code(&os_locale()) {
            Lang::Ru => RU,
            Lang::En => EN,
        };
        SYSTEM_LANG.store(value, Ordering::Relaxed);
    }
    value
}

fn refresh() -> u8 {
    let ui = UI_LANG.load(Ordering::Relaxed);
    let value = if ui == UNKNOWN { ensure_system() } else { ui };
    CURRENT.store(value, Ordering::Relaxed);
    value
}

/// Чистое разрешение выбора: System берёт язык ОС, явный выбор важнее.
#[cfg(test)]
fn resolve(ui: UiLang, system: Lang) -> Lang {
    match ui {
        UiLang::System => system,
        UiLang::Ru => Lang::Ru,
        UiLang::En => Lang::En,
    }
}

/// Чистая пара строк для конкретного языка (тесты и места без глобального состояния).
#[cfg(test)]
fn tr_for(lang: Lang, ru: &'static str, en: &'static str) -> &'static str {
    match lang {
        Lang::Ru => ru,
        Lang::En => en,
    }
}

/// Текущий язык интерфейса (мгновенно, без аллокаций).
pub fn current() -> Lang {
    let mut value = CURRENT.load(Ordering::Relaxed);
    if value == UNKNOWN {
        value = refresh();
    }
    decode_lang(value)
}

/// Применить выбор пользователя (из `Settings::language`).
pub fn set(lang: UiLang) {
    UI_LANG.store(encode_ui(lang), Ordering::Relaxed);
    refresh();
}

/// Текущий выбор пользователя (без разрешения `System`).
pub fn ui_lang() -> UiLang {
    decode_ui(UI_LANG.load(Ordering::Relaxed))
}

/// Язык ОС из Android/Kotlin (`Locale.getDefault().language`) или теста.
pub fn set_system_locale(code: &str) {
    let value = match lang_from_code(code) {
        Lang::Ru => RU,
        Lang::En => EN,
    };
    SYSTEM_LANG.store(value, Ordering::Relaxed);
    // Если пользователь выбрал конкретный язык, выбор не трогаем; иначе пересчитываем.
    if UI_LANG.load(Ordering::Relaxed) == UNKNOWN {
        CURRENT.store(value, Ordering::Relaxed);
    }
}

/// Код текущего языка для IPC (`"ru"` / `"en"`).
pub fn lang_code() -> &'static str {
    current().code()
}

/// Нулевая аллокация: вернуть русскую строку для русского интерфейса, иначе английскую.
///
/// ```
/// use vgd_core::i18n::tr;
/// let _ = tr("готово", "done");
/// ```
pub fn tr(ru: &'static str, en: &'static str) -> &'static str {
    match current() {
        Lang::Ru => ru,
        Lang::En => en,
    }
}

/// `format!` с двумя шаблонами: `tr_format!("скачано {}", "downloaded {}", n)`.
///
/// Оба шаблона обязаны иметь одинаковые плейсхолдеры (это проверяет словарь),
/// аргументы форматирования подставляются в выбранный язык как есть.
#[macro_export]
macro_rules! tr_format {
    ($ru:literal, $en:literal $($arg:tt)*) => {
        match $crate::i18n::current() {
            $crate::i18n::Lang::Ru => format!($ru $($arg)*),
            $crate::i18n::Lang::En => format!($en $($arg)*),
        }
    };
}

/// Форматирующая пара: `trf("скачано {n}", "downloaded {n}", &[("n", "3")])`.
///
/// Заменяет `{name}` на значение; неизвестные плейсхолдеры остаются как есть.
pub fn trf(
    ru: &'static str,
    en: &'static str,
    args: &[(&str, &str)],
) -> String {
    let mut text = tr(ru, en).to_string();
    for (name, value) in args {
        let key = format!("{{{name}}}");
        text = text.replace(&key, value);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switches_ru_and_en() {
        // Явный выбор важнее языка ОС в обе стороны.
        assert_eq!(resolve(UiLang::Ru, Lang::En), Lang::Ru);
        assert_eq!(resolve(UiLang::En, Lang::Ru), Lang::En);
        assert_eq!(tr_for(Lang::Ru, "готово", "done"), "готово");
        assert_eq!(tr_for(Lang::En, "готово", "done"), "done");
        assert_eq!(Lang::Ru.code(), "ru");
        assert_eq!(Lang::En.code(), "en");
    }

    #[test]
    fn system_resolves_os_locale() {
        assert_eq!(lang_from_code("ru-RU"), Lang::Ru);
        assert_eq!(lang_from_code("ru"), Lang::Ru);
        assert_eq!(lang_from_code("en-US"), Lang::En);
        assert_eq!(lang_from_code("de-DE"), Lang::En);
        assert_eq!(resolve(UiLang::System, Lang::Ru), Lang::Ru);
        assert_eq!(resolve(UiLang::System, Lang::En), Lang::En);
    }

    #[test]
    fn ui_lang_serializes_as_lowercase_codes() {
        assert_eq!(serde_json::to_value(UiLang::System).unwrap(), "system");
        assert_eq!(serde_json::to_value(UiLang::Ru).unwrap(), "ru");
        assert_eq!(serde_json::to_value(UiLang::En).unwrap(), "en");
        assert_eq!(UiLang::default(), UiLang::System);
    }

    #[test]
    fn tr_format_uses_same_args_for_both_languages() {
        let expected = match current() {
            Lang::Ru => "скачано 3",
            Lang::En => "downloaded 3",
        };
        assert_eq!(crate::tr_format!("скачано {}", "downloaded {}", 3), expected);
    }

    #[test]
    fn trf_replaces_placeholders() {
        let expected = match current() {
            Lang::Ru => "скачано 2 из 5",
            Lang::En => "downloaded 2 of 5",
        };
        assert_eq!(
            trf(
                "скачано {n} из {total}",
                "downloaded {n} of {total}",
                &[("n", "2"), ("total", "5")]
            ),
            expected
        );
    }
}
