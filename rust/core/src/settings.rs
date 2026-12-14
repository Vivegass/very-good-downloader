//! Настройки: тот же settings.json, что у Python-версии (поля и значения совпадают).

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

use crate::appinfo::data_dir;

pub const HEIGHTS: [u32; 6] = [0, 2160, 1440, 1080, 720, 480];
pub const FPS_LIMITS: [u32; 5] = [0, 60, 30, 25, 24];
pub const EDIT_FORMATS: [(&str, &str); 3] = [
    ("none", "Нет"),
    ("h264", "H.264 MP4 + AAC"),
    ("prores", "ProRes 422 HQ MOV + PCM"),
];
pub const BROWSERS: [&str; 9] = [
    "none", "firefox", "chrome", "edge", "brave", "opera", "vivaldi", "chromium", "file",
];

pub fn edit_name(key: &str) -> &'static str {
    match key {
        "h264" => "H.264 MP4 + AAC",
        "prores" => "ProRes 422 HQ MOV + PCM",
        _ => crate::i18n::tr("Нет", "None"),
    }
}

pub fn default_out() -> String {
    if let Some(d) = crate::appinfo::default_out() {
        return d.to_string_lossy().into_owned();
    }
    let home = std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_default();
    home.join("Videos")
        .join("Very Good Downloader")
        .to_string_lossy()
        .into_owned()
}

/// Папка по умолчанию до версии 1.4.
fn old_default_out() -> String {
    let home = std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_default();
    home.join("Videos")
        .join("YouTube")
        .to_string_lossy()
        .into_owned()
}

/// Включённое булево поле для settings.json, где его ещё нет (serde-атрибут `default = "default_true"`).
fn default_true() -> bool {
    true
}

/// Режим главного экрана: что качаем — видео или музыку.
/// Хранится в настройках (выбор запоминается), по умолчанию — видео.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MainMode {
    #[default]
    Video,
    Music,
}

/// Объективный музыкальный пресет качества (см. `.swarm-presets/CONTRACT.md`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MusicPreset {
    /// честный FLAC по умолчанию, ~7–12 с/трек
    #[default]
    High,
    /// максимальная скорость: нативный lossy без перекодирования, ~4–8 с/трек
    Medium,
    /// турнир реальной разрядности 24-bit, строго без lossy
    HiRes,
    /// свой порядок источников (`music_order` + `custom_source_priority`)
    Custom,
}

/// Формат музыкального файла на одну загрузку / в настройках.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MusicFileFormat {
    /// как есть (нативный поток источника)
    #[default]
    Auto,
    Flac,
    Mp3,
    Opus,
}

/// Что делать, если честный FLAC нигде не найден.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum NoFlacAction {
    /// забрать лучший нативный lossy без фейкового апконверта во FLAC
    #[default]
    BestLossy,
    /// честный отказ «честный FLAC не найден»
    Skip,
}

/// Структура папок для музыки.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MusicFolderLayout {
    /// `<музыка>/<плейлист>/…` — как сейчас
    #[default]
    Playlist,
    /// `<музыка>/<артист>/<альбом>/…`
    ArtistAlbum,
    /// всё в одну папку `<музыка>`
    Flat,
}

/// Какой трафик пускать через прокси.
/// `auto_selective` — через прокси только перечисленные в `proxy_hosts` домены (YouTube и
/// стриминги с бот-защитой), Soulseek-пиры и российские сервисы — напрямую;
/// `global` — весь трафик; `direct` — вообще без прокси.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ProxyMode {
    /// по доменам: сервисы из [`Settings::proxy_hosts`] (по умолчанию — встроенный
    /// список музыкальных сайтов) через прокси, всё остальное — напрямую
    #[default]
    AutoSelective,
    /// весь трафик программы через прокси (включая P2P-соединения)
    Global,
    /// ничего не ходит через прокси, даже если он есть в системе
    Direct,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub out_dir: String,
    pub playlist: bool,
    pub subs: bool,
    pub sub_langs: String,
    pub auto_subs: bool,
    pub thumbnail: bool,
    /// "none" / "h264" / "prores"
    pub edit: String,
    /// раскладывать по папкам Категория/Канал
    pub sort: bool,
    /// 0 = без ограничения, иначе 2160/1440/1080/720…
    pub max_height: u32,
    /// 0 = без ограничения; если формата нет — пересчёт ffmpeg
    pub max_fps: u32,
    /// браузер из BROWSERS или "file"; включается только при необходимости
    pub cookies: String,
    pub cookies_file: String,
    /// масштаб интерфейса окна (1.0 = 100%)
    pub ui_scale: f32,
    /// подстраивать масштаб под окно: узкое — мельче (всё помещается), на весь экран — крупнее
    pub auto_scale: bool,
    /// размер окна при последнем закрытии (0 — по умолчанию)
    pub win_w: f32,
    pub win_h: f32,
    /// музыка: "best" (как есть), "mp3", "m4a", "flac"
    pub music_format: String,
    /// ключ приложения Spotify (developer.spotify.com) — чтобы брать плейлисты больше 100 треков
    pub spotify_id: String,
    pub spotify_secret: String,
    /// версия расширения браузера, которое уже связывалось с программой ("" — ещё ни разу)
    pub ext_version: String,
    /// вырезать спонсорские вставки (SponsorBlock)
    pub sponsorblock: bool,
    /// разбивать видео по главам на отдельные файлы
    pub split_chapters: bool,
    /// предлагать скачать скопированную ссылку
    pub clipboard_watch: bool,
    /// уведомление Windows, когда загрузка закончилась
    pub notify_done: bool,
    /// тексты песен с LRCLIB (.lrc рядом и внутри файла)
    pub lyrics: bool,
    /// подписки: каналы и плейлисты, из которых качаются только новые видео
    pub subscriptions: Vec<Subscription>,
    /// проверять подписки при запуске окна
    pub subs_on_start: bool,
    /// крестик прячет окно в трей (значок у часов), программа продолжает работать
    pub tray: bool,
    /// номер трека в имени файла: «01 - Исполнитель - Название»
    pub music_numbers: bool,
    /// недавние папки загрузок (для быстрой смены на главном экране), новые — первыми
    pub recent_dirs: Vec<String>,
    /// свёрнутые группы на странице настроек
    pub collapsed: Vec<String>,
    /// трека нет на самом сервисе (VK, SoundCloud…) — пропустить, а не искать на YouTube/SoundCloud
    pub music_no_replace: bool,
    /// треки, найденные не там, где их просили, — в подпапку «_из других мест»
    pub music_replace_dir: bool,
    /// «_откуда скачано.txt» рядом со скачанным: файл, источник, ссылка
    pub source_log: bool,
    /// копия для монтажа сохраняется вместо оригинала (MKV не остаётся)
    pub edit_replace: bool,
    /// сохранённые наборы настроек («Эдиты 1080/24», «Музыка FLAC»…)
    pub presets: Vec<Preset>,
    /// замену трека сверять по звуку с 30-секундным отрывком оригинала (Deezer)
    pub music_verify: bool,
    /// спектральная проверка lossless-кандидатов: отбрасывать «flac», пережатый из mp3/aac
    #[serde(default = "default_true")]
    pub music_anti_fake_flac: bool,
    /// кнопки в приложении Spotify поставлены — следить, чтобы не пропадали после обновлений Spotify
    pub spotify_app: bool,
    /// искать замену в VK от аккаунта пользователя (первым, до YouTube Music)
    pub vk_search: bool,
    /// свой ARL-токен Deezer (192 hex): с ним Deezer отдаёт flac; без — публичные токены
    pub deezer_arl: String,
    /// тема оформления: "" — тёмная, "light"/… — встроенная, "file:<имя файла>" — своя из папки themes
    pub theme: String,
    /// Яндекс Музыка от аккаунта: звук прямо с Яндекса и поиск замены там
    pub yandex_acc: bool,
    /// YouTube Music от аккаунта (куки браузера): с Premium — AAC 256 kbps, поиск там раньше остальных
    pub ytm_acc: bool,
    /// SoundCloud от аккаунта (куки браузера): с Go+ — AAC 256 kbps и полные треки Go+
    pub sc_acc: bool,
    /// Bandcamp от аккаунта: прямой FLAC бесплатных ($0) и купленных релизов (кука identity)
    #[serde(default)]
    pub bc_acc: bool,
    /// Строго следовать составу и порядку music_order, без автоматического подъёма аккаунтов и P2P.
    pub custom_source_priority: bool,
    /// Порядок источников звука (ключи accounts::SOURCES). В строгом режиме отсутствующие источники отключены.
    pub music_order: Vec<String>,
    /// Soulseek: поиск отдельных FLAC-треков на ПК и Android
    pub slsk_username: String,
    pub slsk_password: String,
    /// 0 — свободный входящий порт
    pub slsk_listen_port: u16,
    /// SOCKS5-прокси для P2P-трафика (Soulseek + BitTorrent), например
    /// `127.0.0.1:10808` или `socks5://user:pass@host:port`. Пусто — напрямую.
    pub p2p_socks: String,
    /// Устарело: P2P всегда включено в сборках с feature `p2p`. Поле сохранено для совместимости JSON.
    pub p2p_enabled: bool,
    /// Torznab (Prowlarr `/api/v1/search` или Jackett `/api`): один или несколько
    /// endpoint'ов через запятую или с новой строки. Пусто — выключено.
    /// Переменные `VGD_TORZNAB_URL` / `VGD_TORZNAB_KEY` полностью переопределяют поле.
    #[serde(default)]
    pub torznab_url: String,
    /// Общий ключ (apikey) для настроенных endpoint'ов; пусто — если ключ уже внутри адреса.
    #[serde(default)]
    pub torznab_api_key: String,
    /// Необязательный DHT-fallback (Bitsearch) после трекеров: медленнее и ненадёжнее,
    /// любая ошибка считается «пусто». По умолчанию выключен.
    #[serde(default)]
    pub dht_fallback_enabled: bool,
    /// Необязательная cookie «MUSIC_U» официального API NetEase Cloud Music:
    /// передаётся только официальному хосту, не шлюзам Meting/NCMA. Пусто при
    /// заданном пуле шлюзов тоже допустимо.
    #[serde(default)]
    pub netease_music_u: String,
    /// Токен «Звука» (x-auth-token): источник zvuk активен только при непустом значении.
    #[serde(default)]
    pub zvuk_token: String,
    /// Telegram: брать музыку из каналов (основной режим источника). Не пресет.
    #[serde(default = "default_true")]
    pub telegram_channels_enabled: bool,
    /// Telegram: дополнительно разрешить поиск через бота. Не пресет.
    #[serde(default)]
    pub telegram_bot_enabled: bool,
    /// Telegram: свои каналы-архивы (пусто — встроенный набор). Не пресет.
    #[serde(default)]
    pub telegram_custom_channels: Vec<String>,
    /// Telegram API id (my.telegram.org); `None` — не задан. Не пресет.
    #[serde(default)]
    pub telegram_api_id: Option<i32>,
    /// Telegram API hash; пусто — не задан. Не пресет.
    #[serde(default)]
    pub telegram_api_hash: String,
    /// LAN bridge: слушать на всех интерфейсах, а не только 127.0.0.1 (пара с телефоном по QR)
    #[serde(default)]
    pub lan_bridge_enabled: bool,
    /// Долгоживущий secret моста (ПК и телефон); выдаётся заново при каждой удачной /pair. Не входит в sync bundle.
    #[serde(default)]
    pub lan_paired_token: String,
    /// Имя ПК для QR и интерфейса ("" — имя компьютера)
    #[serde(default)]
    pub lan_device_name: String,
    /// На Android: выбранный ПК (`http://IP:38517`); на ПК поле не используется
    #[serde(default)]
    pub lan_pc_url: String,

    // ---------- режим «видео | музыка» и музыкальные пресеты ----------
    /// Режим главного экрана (запоминается).
    #[serde(default)]
    pub main_mode: MainMode,
    /// Выбранный музыкальный пресет качества (запоминается).
    #[serde(default)]
    pub music_preset: MusicPreset,
    /// Формат музыкального файла: авто / flac / mp3 / opus.
    #[serde(default)]
    pub music_file_format: MusicFileFormat,
    /// Сохранять тексты песен рядом с треком (`.lrc`).
    #[serde(default)]
    pub lyrics_lrc: bool,
    /// Что делать, если честный FLAC не найден.
    #[serde(default)]
    pub no_flac_action: NoFlacAction,
    /// Проверка звука и спектра (анти-фейк + fingerprint).
    #[serde(default = "default_true")]
    pub verify_audio: bool,
    /// Структура папки для музыки.
    #[serde(default)]
    pub music_folder_layout: MusicFolderLayout,
    /// Своя папка для музыки; пусто — `<out_dir>\Музыка` (как раньше).
    #[serde(default)]
    pub music_out_dir: String,
    /// Развёрнутая подсказка-шпаргалка под пресетами скрыта (остался чип «? гид»).
    #[serde(default)]
    pub guide_dismissed: bool,
    /// «фиты, ремиксы и каверы»: разрешать версии with/feat/remix/mix/cover,
    /// которых не было в запросе (по умолчанию строго отсекаются).
    #[serde(default)]
    pub allow_variants: bool,
    /// Режим прокси для сервисов: авто по доменам / весь трафик / напрямую.
    #[serde(default)]
    pub proxy_mode: ProxyMode,
    /// Домены, которые в режиме «авто по доменам» ходят через прокси.
    /// Пусто — встроенный список [`default_proxy_hosts`].
    #[serde(default)]
    pub proxy_hosts: Vec<String>,
    /// PO Token для клиента mweb YouTube (анти-бот): пусто — без токена.
    #[serde(default)]
    pub yt_po_token: String,
    /// «оригинал без цензуры»: искать открытую версию трека — очищенные и
    /// «радио»-версии отсекаются, на Soulseek открытые поднимаются в выдаче.
    #[serde(default)]
    pub prefer_uncensored: bool,
    /// Экономия мобильного трафика: обновления APK не качаются по лимитной сети
    /// (точка доступа с телефона и мобильный интернет). По умолчанию включено.
    #[serde(default = "default_true")]
    pub mobile_data_saver: bool,
    /// Язык интерфейса: системный / русский / английский. Не пресет и не синкается по LAN.
    #[serde(default)]
    pub language: crate::i18n::UiLang,
}

/// Встроенный список доменов для режима «авто по доменам» ([`ProxyMode::AutoSelective`]).
pub const DEFAULT_PROXY_HOSTS: [&str; 17] = [
    "youtube.com",
    "googlevideo.com",
    "ytimg.com",
    "ggpht.com",
    "soundcloud.com",
    "sndcdn.com",
    "spotify.com",
    "scdn.co",
    "spotifycdn.com",
    "deezer.com",
    "dzcdn.net",
    "archive.org",
    "khinsider.com",
    "vgmsite.com",
    "vgmtreasurechest.com",
    "bandcamp.com",
    "bcbits.com",
];

/// Встроенный список доменов для селективного прокси — как `Vec<String>`.
pub fn default_proxy_hosts() -> Vec<String> {
    DEFAULT_PROXY_HOSTS.iter().map(|h| h.to_string()).collect()
}

/// Что можно поменять пресетом или у отдельной ссылки (имена полей Settings).
pub const PRESET_KEYS: [&str; 18] = [
    "out_dir",
    "max_height",
    "max_fps",
    "edit",
    "edit_replace",
    "music_format",
    "subs",
    "thumbnail",
    "sponsorblock",
    "split_chapters",
    "sort",
    "playlist",
    "lyrics",
    "custom_source_priority",
    "music_order",
    // Torznab/DHT: индексаторы раздач — одинаковые для всего пресета или одной ссылки
    "torznab_url",
    "torznab_api_key",
    "dht_fallback_enabled",
];

/// Пресет: название и значения полей из PRESET_KEYS.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Preset {
    pub name: String,
    pub values: Map<String, Value>,
}

/// Подписка на канал или плейлист.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Subscription {
    pub url: String,
    pub name: String,
    pub audio_only: bool,
    /// не старше стольких дней (0 — без ограничения)
    pub max_age_days: u32,
    /// уже было запомнено, что есть на канале сейчас (старое не качаем)
    pub seeded: bool,
    /// когда проверяли последний раз (unix, секунды)
    pub last_check: u64,
}

/// Разовые параметры одной загрузки (из главного окна или консоли).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct JobOpts {
    /// фрагмент: «1:30», «90» или пусто
    pub from: String,
    pub to: String,
    /// только звук
    pub audio_only: bool,
    /// только запомнить, что сейчас есть (первая проверка подписки)
    pub seed_only: bool,
    /// пропускать видео старше стольких дней (0 — все)
    pub max_age_days: u32,
    /// пресет настроек ("" — обычные настройки)
    pub preset: String,
    /// свои настройки только для этой ссылки (поверх пресета), поля из PRESET_KEYS
    pub over: Map<String, Value>,
    /// микс или альбом одним видео → отдельные треки по главам / таймкодам
    pub split_tracks: bool,
    /// «скачивать заново»: игнорировать историю скачанного и перезаписать файл заново
    #[serde(default)]
    pub force_redownload: bool,

    // ---------- музыкальные переопределения на одну задачу ----------
    // `None` — берётся значение из настроек (или дефолт пресета, см. CONTRACT.md).
    /// музыкальный пресет качества на эту задачу
    #[serde(default)]
    pub music_preset: Option<MusicPreset>,
    /// формат файла на эту задачу
    #[serde(default)]
    pub music_file_format: Option<MusicFileFormat>,
    /// что делать, если честный FLAC не найден
    #[serde(default)]
    pub no_flac_action: Option<NoFlacAction>,
    /// проверка звука и спектра (анти-фейк + fingerprint)
    #[serde(default)]
    pub verify_audio: Option<bool>,
    /// «фиты, ремиксы и каверы» на эту задачу (`None` — значение из настроек)
    #[serde(default)]
    pub allow_variants: Option<bool>,
    /// структура папки на эту задачу
    #[serde(default)]
    pub music_folder_layout: Option<MusicFolderLayout>,
    /// сохранять `.lrc` рядом с треком
    #[serde(default)]
    pub lyrics_lrc: Option<bool>,
    /// своя папка музыки на эту задачу; `None` — из настроек, пустая строка — `<out_dir>\Музыка`
    #[serde(default)]
    pub music_out_dir: Option<String>,
    /// режим прокси на эту задачу (`None` — значение из настроек)
    #[serde(default)]
    pub proxy_mode: Option<ProxyMode>,
    /// «оригинал без цензуры» на эту задачу (`None` — значение из настроек)
    #[serde(default)]
    pub prefer_uncensored: Option<bool>,
}

impl JobOpts {
    pub fn has_section(&self) -> bool {
        !self.from.trim().is_empty() || !self.to.trim().is_empty()
    }

    /// «*1:30-2:45» для yt-dlp --download-sections
    pub fn section(&self) -> String {
        let f = if self.from.trim().is_empty() {
            "0"
        } else {
            self.from.trim()
        };
        let t = if self.to.trim().is_empty() {
            "inf"
        } else {
            self.to.trim()
        };
        format!("*{f}-{t}")
    }

    /// Такой файл не совпадает с «обычной» загрузкой видео — архив не трогаем.
    pub fn is_variant(&self) -> bool {
        self.has_section() || self.audio_only || self.split_tracks
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            out_dir: default_out(),
            playlist: true,
            subs: false,
            sub_langs: "ru,en".into(),
            auto_subs: true,
            thumbnail: true,
            edit: "none".into(),
            sort: false,
            max_height: 0,
            max_fps: 0,
            cookies: "chrome".into(),
            cookies_file: String::new(),
            ui_scale: 0.8,
            auto_scale: true,
            win_w: 0.0,
            win_h: 0.0,
            music_format: "best".into(),
            spotify_id: String::new(),
            spotify_secret: String::new(),
            ext_version: String::new(),
            sponsorblock: false,
            split_chapters: false,
            clipboard_watch: false,
            notify_done: true,
            lyrics: false,
            subscriptions: Vec::new(),
            subs_on_start: true,
            tray: true,
            music_numbers: true,
            recent_dirs: Vec::new(),
            collapsed: Vec::new(),
            music_no_replace: false,
            music_replace_dir: false,
            source_log: true,
            edit_replace: false,
            presets: Vec::new(),
            music_verify: true,
            music_anti_fake_flac: true,
            spotify_app: false,
            vk_search: false,
            deezer_arl: String::new(),
            yandex_acc: false,
            ytm_acc: false,
            sc_acc: false,
            bc_acc: false,
            custom_source_priority: false,
            music_order: Vec::new(),
            slsk_username: String::new(),
            slsk_password: String::new(),
            slsk_listen_port: 0,
            p2p_socks: String::new(),
            p2p_enabled: true,
            torznab_url: String::new(),
            torznab_api_key: String::new(),
            dht_fallback_enabled: false,
            netease_music_u: String::new(),
            zvuk_token: String::new(),
            telegram_channels_enabled: true,
            telegram_bot_enabled: false,
            telegram_custom_channels: Vec::new(),
            telegram_api_id: None,
            telegram_api_hash: String::new(),
            lan_bridge_enabled: false,
            lan_paired_token: String::new(),
            lan_device_name: String::new(),
            lan_pc_url: String::new(),
            main_mode: MainMode::Video,
            music_preset: MusicPreset::High,
            music_file_format: MusicFileFormat::Auto,
            lyrics_lrc: false,
            no_flac_action: NoFlacAction::BestLossy,
            verify_audio: true,
            music_folder_layout: MusicFolderLayout::Playlist,
            music_out_dir: String::new(),
            guide_dismissed: false,
            allow_variants: false,
            proxy_mode: ProxyMode::AutoSelective,
            proxy_hosts: Vec::new(),
            yt_po_token: String::new(),
            prefer_uncensored: false,
            theme: String::new(),
            mobile_data_saver: true,
            language: crate::i18n::UiLang::System,
        }
    }
}

impl Settings {
    pub fn file() -> PathBuf {
        data_dir().join("settings.json")
    }

    pub fn load() -> Self {
        // Блокнот и PowerShell 5 пишут UTF-8 с BOM — serde_json его не принимает.
        let saved: Option<Self> = std::fs::read_to_string(Self::file())
            .ok()
            .and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok());
        let mut s = match saved {
            Some(mut s) => {
                // Старый music_order не знает новых источников: дописать их в конец.
                if s.migrate_music_order() {
                    s.save();
                }
                s
            }
            None => Self::default(),
        };
        // 1.4: папка по умолчанию «Видео\YouTube» → «Видео\Very Good Downloader» (переезжает вместе с содержимым).
        // Процессная политика прокси (net.rs): актуальна сразу после загрузки настроек.
        crate::net::set_proxy_policy(s.proxy_mode, s.effective_proxy_hosts());
        crate::net::set_configured_proxy(&s.p2p_socks);
        if s.out_dir.eq_ignore_ascii_case(&old_default_out()) {
            let new = default_out();
            if !Path::new(&new).exists() && Path::new(&s.out_dir).exists() {
                let _ = std::fs::rename(&s.out_dir, &new);
            }
            if Path::new(&new).exists() || !Path::new(&s.out_dir).exists() {
                s.out_dir = new;
                s.save();
            }
        }
        s
    }

    pub fn save(&self) {
        let f = Self::file();
        if let Some(p) = f.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        if let Ok(t) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(f, t);
        }
    }

    /// Дописать в сохранённый music_order источники, которых там нет (новые версии
    /// добавили khinsider/ia/netease/zvuk/bandcamp). Строгий `custom_source_priority` не
    /// выключается, порядок пользователя не меняется, новые ключи идут в конец.
    /// Пустой список не трогается: в строгом режиме пусто значит «ничего».
    /// true — список изменился (миграцию нужно сохранить).
    pub fn migrate_music_order(&mut self) -> bool {
        if self.music_order.is_empty() {
            return false;
        }
        let mut changed = false;
        for (key, _) in crate::accounts::SOURCES {
            if !self.music_order.iter().any(|k| k == key) {
                self.music_order.push(key.to_string());
                changed = true;
            }
        }
        changed
    }

    /// Запомнить папку в недавних (до 6, без повторов).
    pub fn remember_dir(&mut self, dir: &str) {
        let dir = dir.trim().to_string();
        if dir.is_empty() {
            return;
        }
        self.recent_dirs.retain(|d| !d.eq_ignore_ascii_case(&dir));
        self.recent_dirs.insert(0, dir);
        self.recent_dirs.truncate(6);
    }

    /// Текущие значения полей, которые входят в пресет.
    pub fn preset_values(&self) -> Map<String, Value> {
        let Ok(Value::Object(all)) = serde_json::to_value(self) else {
            return Map::new();
        };
        all.into_iter()
            .filter(|(k, _)| PRESET_KEYS.contains(&k.as_str()))
            .collect()
    }

    /// Те же настройки, но с подменёнными полями (неизвестные поля и неверные значения пропускаются).
    pub fn with_values(&self, m: &Map<String, Value>) -> Settings {
        let Ok(Value::Object(mut all)) = serde_json::to_value(self) else {
            return self.clone();
        };
        for (k, v) in m {
            if PRESET_KEYS.contains(&k.as_str()) {
                all.insert(k.clone(), v.clone());
            }
        }
        serde_json::from_value(Value::Object(all)).unwrap_or_else(|_| self.clone())
    }

    /// Настройки для одной ссылки: общие → пресет → свои значения ссылки.
    pub fn for_job(&self, o: &JobOpts) -> Settings {
        let base = match self.presets.iter().find(|p| p.name == o.preset) {
            Some(p) if !o.preset.is_empty() => self.with_values(&p.values),
            _ => self.clone(),
        };
        if o.over.is_empty() {
            base
        } else {
            base.with_values(&o.over)
        }
    }

    pub fn sub_lang_list(&self) -> Vec<String> {
        let v: Vec<String> = self
            .sub_langs
            .split(',')
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect();
        if v.is_empty() {
            vec!["ru".into(), "en".into()]
        } else {
            v
        }
    }

    /// Настроенные endpoint'ы Torznab (Prowlarr/Jackett): адрес из `torznab_url`
    /// (несколько — через запятую или с новой строки) и общий ключ
    /// `torznab_api_key`. Пустой ключ допустим, если он уже внутри адреса.
    pub fn torznab_endpoints(&self) -> Vec<(String, String)> {
        split_torznab_urls(&self.torznab_url, &self.torznab_api_key)
    }

    /// Действующий музыкальный пресет. Строгий пользовательский порядок источников
    /// (`custom_source_priority`) всегда означает пресет «свой» — как работало раньше.
    pub fn effective_music_preset(&self) -> MusicPreset {
        if self.custom_source_priority {
            MusicPreset::Custom
        } else {
            self.music_preset
        }
    }

    /// Действующий формат звука в терминах legacy-поля `music_format`
    /// (`best` / `mp3` / `m4a` / `flac` / `opus`). Явный `music_file_format` важнее старого поля.
    pub fn audio_format(&self) -> String {
        match self.music_file_format {
            MusicFileFormat::Auto => self.music_format.clone(),
            MusicFileFormat::Flac => "flac".into(),
            MusicFileFormat::Mp3 => "mp3".into(),
            MusicFileFormat::Opus => "opus".into(),
        }
    }

    /// Проверять ли звук: новый главный выключатель `verify_audio` поверх старых флагов.
    pub fn fingerprint_enabled(&self) -> bool {
        self.verify_audio && self.music_verify
    }

    /// Спектральная проверка lossless-кандидатов (анти-фейк) с учётом `verify_audio`.
    pub fn anti_fake_enabled(&self) -> bool {
        self.verify_audio && self.music_anti_fake_flac
    }

    /// Сохранять ли тексты песен: новое поле `lyrics_lrc` или старый флаг `lyrics`.
    pub fn lyrics_enabled(&self) -> bool {
        self.lyrics_lrc || self.lyrics
    }

    /// Домены для режима «авто по доменам»: пустой список настроек означает
    /// встроенный дефолт (`default_proxy_hosts`).
    pub fn effective_proxy_hosts(&self) -> Vec<String> {
        if self.proxy_hosts.is_empty() {
            default_proxy_hosts()
        } else {
            self.proxy_hosts.clone()
        }
    }
}

/// Адреса Torznab из одного поля: разделители — запятая и новая строка,
/// у каждого endpoint'а срезается `/`, сам ключ добавляет поисковый клиент.
pub fn split_torznab_urls(urls: &str, api_key: &str) -> Vec<(String, String)> {
    let key = api_key.trim().to_string();
    urls.split([',', '\n', '\r'])
        .map(str::trim)
        .filter(|endpoint| !endpoint.is_empty())
        .map(|endpoint| (endpoint.trim_end_matches('/').to_string(), key.clone()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_settings_load_and_keep_default_priority_mode() {
        let s: Settings = serde_json::from_str(
            r#"{"odesli_key":"old","p2p_enabled":false,"music_order":["youtube"]}"#,
        )
        .unwrap();
        assert!(!s.custom_source_priority);
        assert!(!s.p2p_enabled); // Старое значение читается, но загрузчиком больше не используется.
        assert_eq!(s.music_order, vec!["youtube"]);
        assert!(Settings::default().p2p_enabled);
    }

    #[test]
    fn priority_fields_work_in_presets_and_job_overrides() {
        let mut values = Map::new();
        values.insert("custom_source_priority".into(), Value::Bool(true));
        values.insert(
            "music_order".into(),
            serde_json::json!(["soundcloud", "ytmusic"]),
        );
        let s = Settings {
            presets: vec![Preset {
                name: "Музыка".into(),
                values,
            }],
            ..Settings::default()
        };
        let applied = s.for_job(&JobOpts {
            preset: "Музыка".into(),
            ..Default::default()
        });
        assert!(applied.custom_source_priority);
        assert_eq!(applied.music_order, vec!["soundcloud", "ytmusic"]);

        let mut over = Map::new();
        over.insert("custom_source_priority".into(), Value::Bool(false));
        let applied = s.for_job(&JobOpts {
            preset: "Музыка".into(),
            over,
            ..Default::default()
        });
        assert!(!applied.custom_source_priority);
    }

    /// Старый список источников получает новые ключи в конец; строгий режим остаётся,
    /// порядок пользователя не меняется, пустой список не превращается во «всё».
    #[test]
    fn old_music_order_gets_new_sources_appended() {
        let mut s = Settings {
            custom_source_priority: true,
            music_order: vec!["youtube".into(), "khinsider".into(), "bogus".into()],
            ..Settings::default()
        };
        assert!(s.migrate_music_order());
        assert!(s.custom_source_priority, "строгий режим не выключается");
        // Новый 17-й источник telegram дописан миграцией в конец, порядок свой сохранён.
        assert_eq!(s.music_order.last().map(String::as_str), Some("telegram"));
        assert_eq!(crate::accounts::SOURCES.len(), 17);
        assert_eq!(s.music_order[0], "youtube");
        assert_eq!(s.music_order[1], "khinsider");
        assert_eq!(s.music_order[2], "bogus", "неизвестное не удаляется");
        for (key, _) in crate::accounts::SOURCES {
            assert_eq!(
                s.music_order.iter().filter(|k| k.as_str() == key).count(),
                1,
                "{key} ровно один раз"
            );
        }
        // Идемпотентно: второй раз ничего не меняется.
        assert!(!s.migrate_music_order());
        // Пустой список (в т. ч. строгий) не трогается.
        let mut empty = Settings {
            custom_source_priority: true,
            ..Settings::default()
        };
        assert!(!empty.migrate_music_order());
        assert!(empty.music_order.is_empty());
    }

    #[test]
    fn anti_fake_flac_defaults_to_enabled_and_keeps_saved_value() {
        // Старый settings.json без нового поля — проверка включена.
        let s: Settings =
            serde_json::from_str(r#"{"music_format":"flac","music_verify":false}"#).unwrap();
        assert!(s.music_anti_fake_flac);
        assert!(Settings::default().music_anti_fake_flac);
        // Выключенное пользователем сохраняется.
        let s: Settings = serde_json::from_str(r#"{"music_anti_fake_flac":false}"#).unwrap();
        assert!(!s.music_anti_fake_flac);
    }

    #[test]
    fn torznab_fields_default_and_survive_old_settings() {
        let d = Settings::default();
        assert!(d.torznab_url.is_empty());
        assert!(d.torznab_api_key.is_empty());
        assert!(!d.dht_fallback_enabled);
        // settings.json старой версии без этих полей читается
        let s: Settings = serde_json::from_str(r#"{"out_dir":"X"}"#).unwrap();
        assert_eq!(s.out_dir, "X");
        assert_eq!(s.torznab_endpoints(), Vec::<(String, String)>::new());
        // сохранённые значения читаются
        let s: Settings = serde_json::from_str(
            r#"{"torznab_url":"http://a/api","torznab_api_key":"k","dht_fallback_enabled":true}"#,
        )
        .unwrap();
        assert_eq!(
            s.torznab_endpoints(),
            vec![("http://a/api".into(), "k".into())]
        );
        assert!(s.dht_fallback_enabled);
    }

    #[test]
    fn torznab_multi_endpoints_comma_newline() {
        let s = Settings {
            torznab_url: " http://a/api/v1/search ,http://b/api?apikey=x\nhttp://c/api\r\n \n"
                .into(),
            torznab_api_key: "KEY".into(),
            ..Settings::default()
        };
        assert_eq!(
            s.torznab_endpoints(),
            vec![
                ("http://a/api/v1/search".into(), "KEY".into()),
                ("http://b/api?apikey=x".into(), "KEY".into()),
                ("http://c/api".into(), "KEY".into()),
            ]
        );
        // завершающий слэш срезается, ключ не вдавливается в адрес с ключом
        let s = Settings {
            torznab_url: "http://jackett/api/v2.0/indexers/all/results/torznab/".into(),
            torznab_api_key: "".into(),
            ..Settings::default()
        };
        assert_eq!(
            s.torznab_endpoints(),
            vec![(
                "http://jackett/api/v2.0/indexers/all/results/torznab".into(),
                "".into()
            )]
        );
    }

    #[test]
    fn torznab_fields_work_in_presets_and_overrides() {
        let mut values = Map::new();
        values.insert("torznab_url".into(), Value::String("http://p/api".into()));
        values.insert("dht_fallback_enabled".into(), Value::Bool(true));
        let s = Settings {
            presets: vec![Preset {
                name: "p2p".into(),
                values,
            }],
            ..Settings::default()
        };
        let applied = s.for_job(&JobOpts {
            preset: "p2p".into(),
            ..Default::default()
        });
        assert_eq!(applied.torznab_url, "http://p/api");
        assert!(applied.dht_fallback_enabled);
        // поле входит в PRESET_KEYS (попадает в пресеты автоматически)
        assert!(PRESET_KEYS.contains(&"torznab_url"));
        assert!(PRESET_KEYS.contains(&"torznab_api_key"));
        assert!(PRESET_KEYS.contains(&"dht_fallback_enabled"));
    }

    #[test]
    fn netease_and_zvuk_tokens_default_empty_and_load() {
        // Старый settings.json без W7-полей — они пусты, источники не активны.
        let s: Settings = serde_json::from_str(r#"{"deezer_arl":"old"}"#).unwrap();
        assert!(s.netease_music_u.is_empty());
        assert!(s.zvuk_token.is_empty());
        assert!(Settings::default().netease_music_u.is_empty());
        assert!(Settings::default().zvuk_token.is_empty());
        // Сохранённые значения читаются как есть (тримминг — в месте использования).
        let s: Settings = serde_json::from_str(
            r#"{"netease_music_u":"MUSIC-U-COOKIE","zvuk_token":"zvuk-token-1"}"#,
        )
        .unwrap();
        assert_eq!(s.netease_music_u, "MUSIC-U-COOKIE");
        assert_eq!(s.zvuk_token, "zvuk-token-1");
    }

    /// LAN-поля: у старого settings.json — безопасные значения по умолчанию; пресеты их не трогают.
    #[test]
    fn lan_fields_default_off_and_outside_presets() {
        let s: Settings = serde_json::from_str(r#"{"theme":"sunset"}"#).unwrap();
        assert!(!s.lan_bridge_enabled);
        assert!(s.lan_paired_token.is_empty());
        assert!(s.lan_device_name.is_empty());
        assert!(s.lan_pc_url.is_empty());
        // LAN-поля не входят в пресеты (не синхронизируются и не перезаписываются пресетом).
        assert!(!PRESET_KEYS.contains(&"lan_paired_token"));
        let mut values = Map::new();
        values.insert("lan_bridge_enabled".into(), Value::Bool(true));
        let base = Settings::default();
        assert!(!base.with_values(&values).lan_bridge_enabled);
    }

    /// Язык интерфейса: старый settings.json читается как «системный», пресеты его не трогают.
    #[test]
    fn language_defaults_to_system_and_is_not_a_preset() {
        use crate::i18n::UiLang;
        let s: Settings = serde_json::from_str(r#"{"theme":"sunset"}"#).unwrap();
        assert_eq!(s.language, UiLang::System);
        assert!(!PRESET_KEYS.contains(&"language"));
        let mut values = Map::new();
        values.insert("language".into(), Value::String("en".into()));
        assert_eq!(Settings::default().with_values(&values).language, UiLang::System);
        // В JSON пишется коротким кодом и читается обратно.
        let s: Settings = serde_json::from_str(r#"{"language":"ru"}"#).unwrap();
        assert_eq!(s.language, UiLang::Ru);
        assert_eq!(
            serde_json::to_value(UiLang::En).unwrap(),
            serde_json::json!("en")
        );
        assert_eq!(
            serde_json::to_value(UiLang::System).unwrap(),
            serde_json::json!("system")
        );
    }

    /// Прокси-поля: дефолт — «авто по доменам» и встроенный список; сохранённые значения читаются.
    #[test]
    fn proxy_fields_default_and_roundtrip() {
        let d = Settings::default();
        assert_eq!(d.proxy_mode, ProxyMode::AutoSelective);
        assert!(d.proxy_hosts.is_empty());
        assert!(d.yt_po_token.is_empty());
        assert!(!d.prefer_uncensored);
        // Пустой список настроек = встроенный список доменов.
        assert_eq!(d.effective_proxy_hosts(), default_proxy_hosts());
        assert_eq!(default_proxy_hosts().len(), 17);
        assert!(default_proxy_hosts().iter().any(|h| h == "googlevideo.com"));
        assert!(default_proxy_hosts().iter().any(|h| h == "spotifycdn.com"));
        // Свои домены и режим «весь трафик» читаются; enum — snake_case.
        let s: Settings = serde_json::from_str(
            r#"{"proxy_mode":"global","proxy_hosts":["vk.com","yandex.net"],"yt_po_token":"tok","prefer_uncensored":true}"#,
        )
        .unwrap();
        assert_eq!(s.proxy_mode, ProxyMode::Global);
        assert_eq!(s.proxy_hosts, vec!["vk.com", "yandex.net"]);
        assert_eq!(s.effective_proxy_hosts(), vec!["vk.com", "yandex.net"]);
        assert_eq!(s.yt_po_token, "tok");
        assert!(s.prefer_uncensored);
        // Старый settings.json без этих полей читается, режим сериализуется snake_case.
        let s: Settings = serde_json::from_str(r#"{"out_dir":"X"}"#).unwrap();
        assert_eq!(s.proxy_mode, ProxyMode::AutoSelective);
        assert_eq!(
            serde_json::to_value(Settings::default().proxy_mode).unwrap(),
            serde_json::json!("auto_selective")
        );
        // Поле есть и у одной задачи (None = из настроек).
        let j: JobOpts = serde_json::from_str(r#"{"proxy_mode":"direct"}"#).unwrap();
        assert_eq!(j.proxy_mode, Some(ProxyMode::Direct));
        assert_eq!(JobOpts::default().proxy_mode, None);
    }
}
