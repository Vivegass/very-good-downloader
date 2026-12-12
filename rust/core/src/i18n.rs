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

pub fn telegram_connection_labels() -> (&'static str, &'static str) {
    (tr("подключен", "connected"), tr("не подключен", "not connected"))
}

pub fn telegram_cloud_password_labels() -> (&'static str, &'static str) {
    (
        tr("облачный пароль telegram", "telegram cloud password"),
        tr(
            "пароль двухэтапной проверки из настроек конфиденциальности telegram",
            "two-step verification password from telegram privacy settings",
        ),
    )
}

/// Nominative labels used in source status and cascade rows (not the localized
/// prepositional forms needed when describing where a track was found).
pub(crate) fn music_source_label(kind: &str) -> &'static str {
    music_source_label_for(current(), kind)
}

fn music_source_label_for(lang: Lang, kind: &str) -> &'static str {
    match kind {
        "vk" => "VK",
        "yandex" => tr_for(lang, "Яндекс Музыка", "Yandex Music"),
        "ytmusic" => "YouTube Music",
        "soundcloud" => "SoundCloud",
        "audius" => "Audius",
        "soulseek" => "Soulseek",
        "trackers" => tr_for(lang, "трекеры", "trackers"),
        "deezer" => "Deezer",
        "hires" => "Hi-Res (Tidal/Qobuz)",
        "khinsider" => "KHInsider",
        "ia" => "Internet Archive",
        "netease" => "NetEase",
        "zvuk" => tr_for(lang, "Звук", "Zvuk"),
        "bandcamp" => "Bandcamp",
        "hitmoz" => "Hitmoz",
        "telegram" => "Telegram",
        _ => "YouTube",
    }
}

/// Correct prepositional label for the few source messages that explicitly use
/// “on/from”; ordinary status and winner rows should use [`music_source_label`].
#[allow(dead_code)]
pub(crate) fn music_source_location(kind: &str) -> &'static str {
    music_source_location_for(current(), kind)
}

fn music_source_location_for(lang: Lang, kind: &str) -> &'static str {
    match kind {
        "soulseek" => tr_for(lang, "на Soulseek", "on Soulseek"),
        "trackers" => tr_for(lang, "на трекерах", "on trackers"),
        "vk" => tr_for(lang, "из VK", "from VK"),
        "yandex" => tr_for(lang, "на Яндекс Музыке", "on Yandex Music"),
        "ytmusic" => tr_for(lang, "из YouTube Music", "from YouTube Music"),
        "soundcloud" => tr_for(lang, "из SoundCloud", "from SoundCloud"),
        "audius" => tr_for(lang, "из Audius", "from Audius"),
        "deezer" => tr_for(lang, "из Deezer", "from Deezer"),
        "hires" => tr_for(lang, "из Hi-Res", "from Hi-Res"),
        "khinsider" => tr_for(lang, "из KHInsider", "from KHInsider"),
        "ia" => tr_for(lang, "из Internet Archive", "from Internet Archive"),
        "netease" => tr_for(lang, "из NetEase", "from NetEase"),
        "zvuk" => tr_for(lang, "из Звука", "from Zvuk"),
        "bandcamp" => tr_for(lang, "из Bandcamp", "from Bandcamp"),
        "hitmoz" => tr_for(lang, "из Hitmoz", "from Hitmoz"),
        "telegram" => tr_for(lang, "из Telegram", "from Telegram"),
        _ => tr_for(lang, "из YouTube", "from YouTube"),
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
pub fn trf(ru: &'static str, en: &'static str, args: &[(&str, &str)]) -> String {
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
        assert_eq!(
            crate::tr_format!("скачано {}", "downloaded {}", 3),
            expected
        );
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

    #[test]
    fn telegram_i18n_source_label_is_brand() {
        // Telegram is a brand name: same Latin casing in both languages.
        assert_eq!(music_source_label_for(Lang::Ru, "telegram"), "Telegram");
        assert_eq!(music_source_label_for(Lang::En, "telegram"), "Telegram");
    }

    #[test]
    fn telegram_i18n_source_location_ru_en() {
        assert_eq!(
            music_source_location_for(Lang::Ru, "telegram"),
            "из Telegram"
        );
        assert_eq!(
            music_source_location_for(Lang::En, "telegram"),
            "from Telegram"
        );
    }
}
