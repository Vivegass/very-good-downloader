//! libvgd.so для Android-версии: ядро `vgd_core` + обёртка для Kotlin через UniFFI
//! (Kotlin-код генерирует `uniffi-bindgen` из этой библиотеки, см. `android/README.md`).
//!
//! Наружу:
//! - `init(ToolPaths)` — папки приложения, yt-dlp / ffmpeg / QuickJS из youtubedl-android;
//! - настройки JSON (тот же `settings.json`, что на ПК);
//! - `Core` — очередь (`add`, `pause`, `resume`, `move_job`, `cancel`, …) со слушателем `QueueListener`
//!   (изменения карточек, журнал, «загрузка закончилась»);
//! - `set_vk_searcher` — поиск VK, который делает скрытый WebView на Kotlin (`vk_agent_js`);
//! - `set_khinsider_searcher` — страницы khinsider с куками пользователя (тот же приём, `khinsider_agent_js`);
//! - версия и обновление yt-dlp.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use vgd_core::appinfo::{self, Paths, Tool};
use vgd_core::queue::{Job, Outcome, Runner, State};
use vgd_core::settings::{
    JobOpts, MainMode as CoreMainMode, MusicFileFormat as CoreMusicFileFormat,
    MusicFolderLayout as CoreMusicFolderLayout, MusicPreset as CoreMusicPreset,
    NoFlacAction as CoreNoFlacAction, Settings,
};

uniffi::setup_scaffolding!();

// ---------- ошибки ----------

#[derive(Debug, uniffi::Error)]
pub enum VgdError {
    Failed { reason: String },
}

impl std::fmt::Display for VgdError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            VgdError::Failed { reason } => f.write_str(reason),
        }
    }
}

impl std::error::Error for VgdError {}

fn fail(reason: impl Into<String>) -> VgdError {
    VgdError::Failed {
        reason: reason.into(),
    }
}

// ---------- запуск ----------

/// Пути, которые знает только Android (их отдаёт youtubedl-android после распаковки).
#[derive(Debug, Clone, uniffi::Record)]
pub struct ToolPaths {
    /// папка данных приложения: settings.json, темы, списки (`filesDir/vgd`)
    pub data_dir: String,
    /// папка загрузок по умолчанию (`Download/Very Good Downloader`)
    pub download_dir: String,
    /// `nativeLibraryDir/libpython.so` — интерпретатор Python
    pub python: String,
    /// zip-версия yt-dlp (`noBackupFilesDir/youtubedl-android/yt-dlp/yt-dlp`)
    pub ytdlp: String,
    /// `nativeLibraryDir/libffmpeg.so`
    pub ffmpeg: String,
    /// `nativeLibraryDir/libqjs.so` — QuickJS для YouTube (пусто — без JS-движка)
    pub quickjs: String,
    /// переменные окружения для Python и ffmpeg: LD_LIBRARY_PATH, PYTHONHOME, SSL_CERT_FILE, HOME, TMPDIR
    pub env: HashMap<String, String>,
    /// сколько ГБ оставлять свободными на телефоне
    pub min_free_gb: f64,
}

/// Собрать `Paths` ядра. yt-dlp = `python yt-dlp --ffmpeg-location … --js-runtimes quickjs:…`.
fn to_paths(p: &ToolPaths) -> Paths {
    let mut prefix = vec![
        p.ytdlp.clone(),
        "--ffmpeg-location".into(),
        p.ffmpeg.clone(),
    ];
    if !p.quickjs.is_empty() {
        prefix.push("--js-runtimes".into());
        prefix.push(format!("quickjs:{}", p.quickjs));
    }
    let mut env: Vec<(String, String)> =
        p.env.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    env.sort();
    Paths {
        data_dir: Some(PathBuf::from(&p.data_dir)),
        tools: vec![
            (
                "yt-dlp".into(),
                Tool {
                    program: PathBuf::from(&p.python),
                    prefix,
                },
            ),
            (
                "ffmpeg".into(),
                Tool {
                    program: PathBuf::from(&p.ffmpeg),
                    prefix: Vec::new(),
                },
            ),
        ],
        env,
        min_free_gb: Some(p.min_free_gb),
        default_out: Some(PathBuf::from(&p.download_dir)),
    }
}

/// Задать пути (один раз за жизнь процесса). Первый запуск — настройки для телефона:
/// куки браузера на Android не читаются (`none`), раскладка по папкам «Тема/Канал» включена.
#[uniffi::export]
pub fn init(paths: ToolPaths) -> bool {
    let first = appinfo::init(to_paths(&paths));
    let _ = std::fs::create_dir_all(&paths.data_dir);
    if !Settings::file().exists() && !Settings::file().with_extension("bak").exists() {
        let mut s = Settings {
            cookies: "none".into(),
            sort: true,
            ..Settings::default()
        };
        if let Err(e) = s.save() {
            eprintln!("settings.json: {e}");
            return false;
        }
    }
    // Язык из settings.json; язык ОС Kotlin прокидывает отдельно (set_system_locale).
    vgd_core::i18n::set(Settings::load().language);
    first
}

#[uniffi::export]
pub fn version() -> String {
    appinfo::APP_VERSION.to_string()
}

// ---------- настройки ----------

// A Kotlin JSONObject may outlive concurrent subscription or pairing updates.
// Keep its original snapshot in memory only, never duplicate secrets in JSON.
static SNAPSHOTS: std::sync::Mutex<std::collections::VecDeque<(u64, Arc<serde_json::Value>)>> =
    std::sync::Mutex::new(std::collections::VecDeque::new());

/// Настройки целиком, с временным идентификатором снимка для обратной записи.
#[uniffi::export]
pub fn settings_json() -> String {
    settings_snapshot(Settings::load())
}

/// Share routing must not interpret a failed read as an unpaired device.
#[uniffi::export]
pub fn share_settings_json() -> Result<String, VgdError> {
    Settings::load_in(&Settings::file())
        .map(settings_snapshot)
        .map_err(|e| fail(e.to_string()))
}

fn settings_snapshot(settings: Settings) -> String {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let mut value = serde_json::json!(settings);
    let mut snapshots = SNAPSHOTS.lock().unwrap_or_else(|e| e.into_inner());
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    if snapshots.len() == 128 {
        snapshots.pop_front();
    }
    snapshots.push_back((id, Arc::new(value.clone())));
    value["_snapshot"] = id.into();
    value.to_string()
}

/// Сохранить настройки (JSON; неизвестные поля игнорируются, недостающие — по умолчанию).
#[uniffi::export]
pub fn save_settings_json(json: String) -> Result<(), VgdError> {
    let error = || fail(vgd_core::i18n::tr("не удалось сохранить настройки", "could not save settings"));
    let mut value: serde_json::Value = serde_json::from_str(&json).map_err(|_| error())?;
    let id = value.as_object_mut().ok_or_else(error)?.remove("_snapshot");
    let mut s: Settings = serde_json::from_value(value.clone()).map_err(|_| error())?;
    let mut snapshots = SNAPSHOTS.lock().unwrap_or_else(|e| e.into_inner());
    let snapshot = match id {
        Some(id) => Some(snapshots.iter_mut().find(|(key, _)| Some(*key) == id.as_u64()).ok_or_else(error)?),
        None => None,
    };
    s.baseline = snapshot.as_ref().map(|item| item.1.clone());
    s.save().map_err(|_| error())?;
    if let Some(item) = snapshot {
        item.1 = Arc::new(value);
    }
    Ok(())
}

/// Язык системы из Kotlin (`Locale.getDefault().language`): `ru*` → русский, иначе английский.
#[uniffi::export]
pub fn set_system_locale(lang_code: String) {
    vgd_core::i18n::set_system_locale(&lang_code);
}

/// Выбор языка интерфейса: `"system" | "ru" | "en"` (то же поле, что `language` в settings.json).
#[uniffi::export]
pub fn set_language(language: String) {
    use vgd_core::i18n::UiLang;
    let lang = match language.as_str() {
        "ru" => UiLang::Ru,
        "en" => UiLang::En,
        _ => UiLang::System,
    };
    vgd_core::i18n::set(lang);
}

/// Фактический язык интерфейса после разрешения «системного»: `"ru"` или `"en"`.
#[uniffi::export]
pub fn language() -> String {
    vgd_core::i18n::lang_code().to_string()
}

/// Проверить Torznab (Prowlarr/Jackett): запрос `t=caps` с коротким таймаутом.
/// `url` — один адрес или список через запятую/новую строку; ок — краткое
/// описание («Prowlarr 2.0, категорий 300») по каждому живому endpoint'у,
/// иначе ошибка с короткой причиной (без секретов). Долго — не из главной нити.
#[uniffi::export]
pub fn torznab_check(url: String, api_key: String) -> Result<String, VgdError> {
    vgd_core::p2p::torznab_check_caps(&url, &api_key).map_err(|e| fail(e.to_string()))
}

// ---------- зеркала настроек для Kotlin (крохотные конверсии, без бизнес-логики) ----------

/// Режим главного экрана: видео или музыка.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum MainMode {
    Video,
    Music,
}

impl From<CoreMainMode> for MainMode {
    fn from(m: CoreMainMode) -> Self {
        match m {
            CoreMainMode::Video => MainMode::Video,
            CoreMainMode::Music => MainMode::Music,
        }
    }
}

impl From<MainMode> for CoreMainMode {
    fn from(m: MainMode) -> Self {
        match m {
            MainMode::Video => CoreMainMode::Video,
            MainMode::Music => CoreMainMode::Music,
        }
    }
}

/// Музыкальный пресет качества (объективный, из ядра).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum MusicPreset {
    High,
    Medium,
    HiRes,
    Custom,
}

impl From<CoreMusicPreset> for MusicPreset {
    fn from(p: CoreMusicPreset) -> Self {
        match p {
            CoreMusicPreset::High => MusicPreset::High,
            CoreMusicPreset::Medium => MusicPreset::Medium,
            CoreMusicPreset::HiRes => MusicPreset::HiRes,
            CoreMusicPreset::Custom => MusicPreset::Custom,
        }
    }
}

impl From<MusicPreset> for CoreMusicPreset {
    fn from(p: MusicPreset) -> Self {
        match p {
            MusicPreset::High => CoreMusicPreset::High,
            MusicPreset::Medium => CoreMusicPreset::Medium,
            MusicPreset::HiRes => CoreMusicPreset::HiRes,
            MusicPreset::Custom => CoreMusicPreset::Custom,
        }
    }
}

/// Формат музыкального файла на одну загрузку.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum MusicFileFormat {
    Auto,
    Flac,
    Mp3,
    Opus,
}

impl From<CoreMusicFileFormat> for MusicFileFormat {
    fn from(f: CoreMusicFileFormat) -> Self {
        match f {
            CoreMusicFileFormat::Auto => MusicFileFormat::Auto,
            CoreMusicFileFormat::Flac => MusicFileFormat::Flac,
            CoreMusicFileFormat::Mp3 => MusicFileFormat::Mp3,
            CoreMusicFileFormat::Opus => MusicFileFormat::Opus,
        }
    }
}

impl From<MusicFileFormat> for CoreMusicFileFormat {
    fn from(f: MusicFileFormat) -> Self {
        match f {
            MusicFileFormat::Auto => CoreMusicFileFormat::Auto,
            MusicFileFormat::Flac => CoreMusicFileFormat::Flac,
            MusicFileFormat::Mp3 => CoreMusicFileFormat::Mp3,
            MusicFileFormat::Opus => CoreMusicFileFormat::Opus,
        }
    }
}

/// Что делать, если честный FLAC нигде не найден.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum NoFlacAction {
    BestLossy,
    Skip,
}

impl From<CoreNoFlacAction> for NoFlacAction {
    fn from(a: CoreNoFlacAction) -> Self {
        match a {
            CoreNoFlacAction::BestLossy => NoFlacAction::BestLossy,
            CoreNoFlacAction::Skip => NoFlacAction::Skip,
        }
    }
}

impl From<NoFlacAction> for CoreNoFlacAction {
    fn from(a: NoFlacAction) -> Self {
        match a {
            NoFlacAction::BestLossy => CoreNoFlacAction::BestLossy,
            NoFlacAction::Skip => CoreNoFlacAction::Skip,
        }
    }
}

/// Структура папок для музыки.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum MusicFolderLayout {
    Playlist,
    ArtistAlbum,
    Flat,
}

impl From<CoreMusicFolderLayout> for MusicFolderLayout {
    fn from(l: CoreMusicFolderLayout) -> Self {
        match l {
            CoreMusicFolderLayout::Playlist => MusicFolderLayout::Playlist,
            CoreMusicFolderLayout::ArtistAlbum => MusicFolderLayout::ArtistAlbum,
            CoreMusicFolderLayout::Flat => MusicFolderLayout::Flat,
        }
    }
}

impl From<MusicFolderLayout> for CoreMusicFolderLayout {
    fn from(l: MusicFolderLayout) -> Self {
        match l {
            MusicFolderLayout::Playlist => CoreMusicFolderLayout::Playlist,
            MusicFolderLayout::ArtistAlbum => CoreMusicFolderLayout::ArtistAlbum,
            MusicFolderLayout::Flat => CoreMusicFolderLayout::Flat,
        }
    }
}

/// Пер-загрузка переопределения ссылки (зеркало `JobOpts` для Kotlin).
#[derive(Debug, Clone, uniffi::Record)]
pub struct AndroidJobOpts {
    pub from: String,
    pub to: String,
    pub audio_only: bool,
    pub seed_only: bool,
    pub max_age_days: u32,
    pub preset: String,
    /// JSON `Map<String, Value>` из JobOpts.over (UniFFI Map<_, Value> не умеет); "{}" — пусто
    pub over_json: String,
    pub split_tracks: bool,
    pub force_redownload: bool,
    pub music_preset: Option<MusicPreset>,
    pub music_file_format: Option<MusicFileFormat>,
    pub no_flac_action: Option<NoFlacAction>,
    pub verify_audio: Option<bool>,
    pub allow_variants: Option<bool>,
    pub music_folder_layout: Option<MusicFolderLayout>,
    pub lyrics_lrc: Option<bool>,
    pub music_out_dir: Option<String>,
    /// «оригинал без цензуры» на эту задачу (`None` — значение из настроек)
    pub prefer_uncensored: Option<bool>,
}

impl From<AndroidJobOpts> for JobOpts {
    fn from(o: AndroidJobOpts) -> Self {
        JobOpts {
            from: o.from,
            to: o.to,
            audio_only: o.audio_only,
            seed_only: o.seed_only,
            max_age_days: o.max_age_days,
            preset: o.preset,
            // не JSON (например, пустая строка) — пустой Map, как "{}"
            over: serde_json::from_str(&o.over_json).unwrap_or_default(),
            split_tracks: o.split_tracks,
            force_redownload: o.force_redownload,
            music_preset: o.music_preset.map(|p| p.into()),
            music_file_format: o.music_file_format.map(|f| f.into()),
            no_flac_action: o.no_flac_action.map(|a| a.into()),
            verify_audio: o.verify_audio,
            allow_variants: o.allow_variants,
            music_folder_layout: o.music_folder_layout.map(|l| l.into()),
            lyrics_lrc: o.lyrics_lrc,
            music_out_dir: o.music_out_dir,
            // Селективный прокси на задачу: UI Android подключит поле позже, пока — из настроек.
            proxy_mode: None,
            prefer_uncensored: o.prefer_uncensored,
        }
    }
}

// ---------- хелперы режимов и готовности источников ----------

/// true — музыкальный ввод: ссылка музыкального сервиса или поисковый текст
/// «Артист — Название» (зеркало `auto_music_mode` десктопа, vgd-gui.rs).
#[uniffi::export]
pub fn detect_music_input(text: String) -> bool {
    text.lines().any(|l| {
        let t = l.trim();
        let u = t.to_ascii_lowercase();
        // чистые музыкальные ссылки (spotify, яндекс музыка, deezer, bandcamp, звук, soundcloud, …);
        // youtube-видео музыкальной ссылкой не считаем — за ним качается видеофайл
        if u.starts_with("http") || u.starts_with("vgdlist:") {
            return vgd_core::music::is_music_url(t) && !u.contains("youtube.com/");
        }
        // текстовый запрос — обычный текст со словами, не ссылка и не обрывок адреса
        vgd_core::music::is_search(t) && t.contains(' ')
    })
}

/// Готовность источников для шпаргалки: базовые («vk», «yandex», «soulseek»,
/// «khinsider», «bandcamp», «telegram», «netease») плюс входы и сопутствующие флаги.
#[derive(Debug, Clone, uniffi::Record)]
pub struct ReadinessInfo {
    pub ready_count: u32,
    pub total_count: u32,
    pub vk: bool,
    pub yandex: bool,
    pub soulseek: bool,
    pub khinsider: bool,
    pub bandcamp: bool,
    pub telegram: bool,
    pub netease: bool,
    pub lan_paired: bool,
    pub vk_logged_in: bool,
    pub yandex_logged_in: bool,
    pub khinsider_state: String,
    pub zvuk_configured: bool,
}

/// Готовность источников (долго — не из главной нити: читает файлы входов).
#[uniffi::export]
pub fn sources_readiness() -> ReadinessInfo {
    let s = Settings::load();
    let sum = vgd_core::accounts::readiness_summary(&s);
    let ready = |key: &str| sum.items.iter().any(|i| i.key == key && i.ready);
    ReadinessInfo {
        ready_count: sum.ready as u32,
        total_count: sum.total as u32,
        vk: ready("vk"),
        yandex: ready("yandex"),
        soulseek: ready("soulseek"),
        khinsider: ready("khinsider"),
        bandcamp: ready("bandcamp"),
        telegram: ready("telegram"),
        netease: ready("netease"),
        // как `Lan.paired` на ПК: и адрес, и токен пары непустые
        lan_paired: !s.lan_pc_url.trim().is_empty() && !s.lan_paired_token.trim().is_empty(),
        vk_logged_in: vgd_core::vk::logged_in(),
        yandex_logged_in: vgd_core::yandex_acc::logged_in(),
        khinsider_state: vgd_core::khinsider_dl::read_state(),
        zvuk_configured: !s.zvuk_token.trim().is_empty(),
    }
}

// ---------- Telegram account and setup facade ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Error)]
pub enum TelegramBridgeError {
    Configuration,
    NotAuthorized,
    NoPendingLogin,
    InvalidCode,
    InvalidPassword,
    Cancelled,
    Timeout,
    Network,
    Storage,
    Unavailable,
    Deferred { seconds: u32 },
    ReviewRequired,
}

impl From<vgd_core::telegram_dl::TelegramError> for TelegramBridgeError {
    fn from(error: vgd_core::telegram_dl::TelegramError) -> Self {
        use vgd_core::telegram_dl::TelegramError as E;
        match error {
            E::Configuration => Self::Configuration,
            E::NotAuthorized => Self::NotAuthorized,
            E::NoPendingLogin => Self::NoPendingLogin,
            E::InvalidCode => Self::InvalidCode,
            E::InvalidPassword => Self::InvalidPassword,
            E::Cancelled => Self::Cancelled,
            E::Timeout => Self::Timeout,
            E::Network => Self::Network,
            E::Storage => Self::Storage,
            E::ReviewRequired => Self::ReviewRequired,
            E::Wait(seconds) => Self::Deferred { seconds },
            E::Unavailable => Self::Unavailable,
        }
    }
}

impl std::fmt::Display for TelegramBridgeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let error = match self {
            Self::Configuration => vgd_core::telegram_dl::TelegramError::Configuration,
            Self::NotAuthorized => vgd_core::telegram_dl::TelegramError::NotAuthorized,
            Self::NoPendingLogin => vgd_core::telegram_dl::TelegramError::NoPendingLogin,
            Self::InvalidCode => vgd_core::telegram_dl::TelegramError::InvalidCode,
            Self::InvalidPassword => vgd_core::telegram_dl::TelegramError::InvalidPassword,
            Self::Cancelled => vgd_core::telegram_dl::TelegramError::Cancelled,
            Self::Timeout => vgd_core::telegram_dl::TelegramError::Timeout,
            Self::Network => vgd_core::telegram_dl::TelegramError::Network,
            Self::Storage => vgd_core::telegram_dl::TelegramError::Storage,
            Self::ReviewRequired => vgd_core::telegram_dl::TelegramError::ReviewRequired,
            Self::Deferred { seconds } => vgd_core::telegram_dl::TelegramError::Wait(*seconds),
            Self::Unavailable => vgd_core::telegram_dl::TelegramError::Unavailable,
        };
        f.write_str(&error.to_string())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum TelegramAuthState {
    Pending,
    PasswordRequired,
    SignedIn,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct TelegramQrChallenge {
    pub url: String,
    pub expires_in_seconds: u64,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct TelegramAccountStatus {
    pub authorized: bool,
    pub account_id: Option<i64>,
    pub account_name: Option<String>,
    pub archive_connected: bool,
    pub bot_flac_configured: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum TelegramQrPollState {
    Pending,
    PasswordRequired,
    SignedIn,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct TelegramQrPoll {
    pub state: TelegramQrPollState,
    pub refreshed: Option<TelegramQrChallenge>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum TelegramArchiveJoin {
    Joined,
    AlreadyJoined,
    ApprovalPending,
    NotFound,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum TelegramBotFlacSetup {
    Configured,
    AlreadyConfigured,
    NeedsStart,
    UserActionRequired,
    Unconfirmed,
}

fn telegram_facade() -> Result<vgd_core::telegram_dl::TelegramFacade, TelegramBridgeError> {
    vgd_core::telegram_dl::TelegramFacade::new_in(&appinfo::data_dir()).map_err(Into::into)
}

#[uniffi::export]
pub fn telegram_account_status() -> Result<TelegramAccountStatus, TelegramBridgeError> {
    let status = telegram_facade()?.status().map_err(TelegramBridgeError::from)?;
    Ok(TelegramAccountStatus {
        authorized: status.authorized,
        account_id: status.account_id,
        account_name: status.account_name,
        archive_connected: status.archive_connected,
        bot_flac_configured: status.bot_flac_configured,
    })
}

#[uniffi::export]
pub fn telegram_request_phone_code(phone: String) -> Result<(), TelegramBridgeError> {
    telegram_facade()?.request_phone_code(phone).map_err(Into::into)
}

#[uniffi::export]
pub fn telegram_submit_code(code: String) -> Result<TelegramAuthState, TelegramBridgeError> {
    use vgd_core::telegram_dl::TelegramAuthState as Core;
    Ok(match telegram_facade()?.submit_code(code).map_err(TelegramBridgeError::from)? {
        Core::Pending => TelegramAuthState::Pending,
        Core::PasswordRequired => TelegramAuthState::PasswordRequired,
        Core::SignedIn => TelegramAuthState::SignedIn,
    })
}

#[uniffi::export]
pub fn telegram_submit_password(password: String) -> Result<TelegramAuthState, TelegramBridgeError> {
    use vgd_core::telegram_dl::TelegramAuthState as Core;
    Ok(match telegram_facade()?.submit_password(password).map_err(TelegramBridgeError::from)? {
        Core::Pending => TelegramAuthState::Pending,
        Core::PasswordRequired => TelegramAuthState::PasswordRequired,
        Core::SignedIn => TelegramAuthState::SignedIn,
    })
}

#[uniffi::export]
pub fn telegram_start_qr() -> Result<TelegramQrChallenge, TelegramBridgeError> {
    let challenge = telegram_facade()?.start_qr().map_err(TelegramBridgeError::from)?;
    Ok(TelegramQrChallenge { url: challenge.url, expires_in_seconds: challenge.expires_in_seconds })
}

#[uniffi::export]
pub fn telegram_poll_qr() -> Result<TelegramQrPoll, TelegramBridgeError> {
    use vgd_core::telegram_dl::TelegramQrPoll as Core;
    let result = telegram_facade()?.poll_qr().map_err(TelegramBridgeError::from)?;
    let (state, refreshed) = match result {
        Core::Pending { refreshed } => (TelegramQrPollState::Pending, refreshed),
        Core::PasswordRequired => (TelegramQrPollState::PasswordRequired, None),
        Core::SignedIn => (TelegramQrPollState::SignedIn, None),
    };
    Ok(TelegramQrPoll {
        state,
        refreshed: refreshed.map(|c| TelegramQrChallenge { url: c.url, expires_in_seconds: c.expires_in_seconds }),
    })
}

#[uniffi::export]
pub fn telegram_cancel_qr() -> Result<(), TelegramBridgeError> {
    telegram_facade()?.cancel_qr().map_err(Into::into)
}

#[uniffi::export]
pub fn telegram_has_local_session() -> bool {
    appinfo::data_dir().join("telegram.session").is_file()
}

#[uniffi::export]
pub fn telegram_logout() -> Result<(), TelegramBridgeError> {
    telegram_facade()?.logout().map_err(Into::into)
}

#[uniffi::export]
pub fn telegram_check_private_archive() -> Result<bool, TelegramBridgeError> {
    telegram_facade()?.check_private_archive().map_err(Into::into)
}

#[uniffi::export]
pub fn telegram_join_private_archive() -> Result<TelegramArchiveJoin, TelegramBridgeError> {
    use vgd_core::telegram_dl::TelegramArchiveJoin as Core;
    Ok(match telegram_facade()?.join_private_archive().map_err(TelegramBridgeError::from)? {
        Core::Joined => TelegramArchiveJoin::Joined,
        Core::AlreadyJoined => TelegramArchiveJoin::AlreadyJoined,
        Core::ApprovalPending => TelegramArchiveJoin::ApprovalPending,
        Core::NotFound => TelegramArchiveJoin::NotFound,
    })
}

#[uniffi::export]
pub fn telegram_configure_bot_flac(force: bool) -> Result<TelegramBotFlacSetup, TelegramBridgeError> {
    use vgd_core::telegram_dl::TelegramFacade;
    let facade = TelegramFacade::new_in(&appinfo::data_dir()).map_err(TelegramBridgeError::from)?;
    let result = facade.configure_bot_flac(force).map_err(TelegramBridgeError::from)?;
    Ok(match result {
        vgd_core::telegram_dl::TelegramBotFlacSetup::Configured => TelegramBotFlacSetup::Configured,
        vgd_core::telegram_dl::TelegramBotFlacSetup::AlreadyConfigured => TelegramBotFlacSetup::AlreadyConfigured,
        vgd_core::telegram_dl::TelegramBotFlacSetup::NeedsStart => TelegramBotFlacSetup::NeedsStart,
        vgd_core::telegram_dl::TelegramBotFlacSetup::UserActionRequired => TelegramBotFlacSetup::UserActionRequired,
        vgd_core::telegram_dl::TelegramBotFlacSetup::Unconfirmed => TelegramBotFlacSetup::Unconfirmed,
    })
}

// ---------- очередь ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum JobState {
    Queued,
    Running,
    Paused,
    Done,
    Error,
    Cancelled,
}

impl From<State> for JobState {
    fn from(s: State) -> Self {
        match s {
            State::Queued => JobState::Queued,
            State::Running => JobState::Running,
            State::Paused => JobState::Paused,
            State::Done => JobState::Done,
            State::Error => JobState::Error,
            State::Cancelled => JobState::Cancelled,
        }
    }
}

/// Карточка загрузки для экрана и уведомления.
#[derive(Debug, Clone, uniffi::Record)]
pub struct JobInfo {
    pub id: u64,
    pub url: String,
    pub title: String,
    pub stage: String,
    pub item: String,
    pub percent: f32,
    pub speed: String,
    pub eta: String,
    pub message: String,
    pub files: Vec<String>,
    pub state: JobState,
    pub error: String,
    pub notice: String,
    pub audio_only: bool,
    /// загрузка из подписки (её ссылка)
    pub sub_url: Option<String>,
    /// параметры ссылки (JSON JobOpts: from, to, audio_only, split_tracks, preset, over…)
    pub opts_json: String,
    /// превью видео / обложка (ссылка; пусто — ещё не известно)
    pub thumb: String,
    /// попытки источников каскада (музыка) — JSON-массив [{source, status, reason}]
    pub cascade_json: String,
}

impl From<&Job> for JobInfo {
    fn from(j: &Job) -> Self {
        JobInfo {
            id: j.id,
            url: j.url.clone(),
            title: j.title.clone(),
            stage: j.stage.clone(),
            item: j.item.clone(),
            percent: j.percent,
            speed: j.speed.clone(),
            eta: j.eta.clone(),
            message: j.message.clone(),
            files: j.files.clone(),
            state: j.state.into(),
            error: j.error.clone(),
            notice: j.notice.clone(),
            audio_only: j.opts.audio_only,
            sub_url: j.sub_url.clone(),
            opts_json: serde_json::to_string(&j.opts).unwrap_or_default(),
            thumb: j.thumb.clone(),
            cascade_json: serde_json::to_string(&j.cascade).unwrap_or_default(),
        }
    }
}

/// Слушатель очереди (Kotlin). Вызывается из нити ядра — переходить в главную нить самому.
#[uniffi::export(with_foreign)]
pub trait QueueListener: Send + Sync {
    /// карточки изменились (прогресс, новая, пауза…): весь список по порядку
    fn on_jobs(&self, jobs: Vec<JobInfo>);
    /// строка журнала
    fn on_log(&self, line: String);
    /// загрузка закончилась (готово / ошибка / отмена / пауза); `files` — новые файлы для MediaScanner
    fn on_finished(&self, job: JobInfo);
    /// очередь опустела — службу можно остановить
    fn on_idle(&self, active: bool);
}

/// Очередь загрузок телефона: одна на процесс (её держит фоновая служба).
#[derive(uniffi::Object)]
pub struct Core {
    runner: Runner,
    listener: Arc<dyn QueueListener>,
    /// false после неудачного/отсутствующего восстановления: фоновые no-op
    /// события не должны инициализировать снимок пустой очередью.
    queue_loaded: AtomicBool,
    queue_write: Result<(), String>,
}

fn jobs_of(q: &vgd_core::queue::Queue) -> Vec<JobInfo> {
    jobs_of_in(q, &appinfo::data_dir())
}

fn jobs_of_in(q: &vgd_core::queue::Queue, dir: &Path) -> Vec<JobInfo> {
    let mut profile = None;
    q.jobs.iter().map(|j| {
        let mut info = JobInfo::from(j);
        if j.state == State::Paused && j.stage == "wait" {
            let hold = saved_hold(q, j.id).unwrap_or(Hold::Unknown)
                .merge(*profile.get_or_insert_with(|| profile_hold(dir)));
            let remaining = hold.remaining();
            if remaining != Some(0) {
                info.message = if hold == Hold::NeedsReview { vgd_core::downloader::DlError::ReviewRequired } else { vgd_core::downloader::DlError::Deferred { retry_after: remaining } }.to_string();
            } else if let Some(message) = q.wait_message(j.id) {
                info.message = message;
            } else {
                info.stage = "paused".into();
                info.message.clear();
            }
        }
        info
    }).collect()
}

#[uniffi::export]
impl Core {
    #[uniffi::constructor]
    pub fn new(listener: Arc<dyn QueueListener>) -> Arc<Self> {
        let l = listener.clone();
        let initial = load_queue();
        let queue_write = initial.write_permission();
        let finish_write = queue_write.clone();
        let runner = Runner::new(
            Settings::load(),
            Arc::new(move |out: &Outcome, q: &vgd_core::queue::Queue| match out {
                Outcome::Log(m) => {
                    if !m.starts_with("[download]") {
                        l.on_log(m.clone());
                    }
                }
                Outcome::Progress(_) => l.on_jobs(jobs_of(q)),
                Outcome::Finished(id) => {
                    if let Some(j) = q.job(*id) {
                        if j.state == State::Done {
                            if let Some(url) = &j.sub_url {
                                if subscription_checked(url, &j.title) {
                                    q.set_settings(Settings::load());
                                }
                            }
                        }
                    }
                    if let Err(error) = save_queue(q, &finish_write) {
                        l.on_log(error);
                    }
                    if let Some(j) = q.job(*id) { l.on_finished(JobInfo::from(j)); }
                    l.on_jobs(jobs_of(q));
                }
                // Нить шлёт Idle последним действием и ещё не завершилась — смотрим только на карточки.
                Outcome::Idle => l.on_idle(q.active()),
            }),
        );
        // Очередь прошлого запуска (процесс могли закрыть посреди загрузки) — на паузе, «продолжить всё» докачает.
        let (restored, loaded, load_error) = runner.with(|q| match initial {
            QueueLoad::Loaded(saved) => (restore_saved(q, &saved), true, None),
            QueueLoad::Uninitialized => (0, false, None),
            QueueLoad::Failed(message) => (0, false, Some(message)),
        });
        if let Some(message) = load_error {
            listener.on_log(message);
        }
        if restored > 0 {
            listener.on_log(format!(
                "{}", vgd_core::tr_format!("на паузе после перезапуска: {restored}", "paused after restart: {restored}")
            ));
        }
        let core = Arc::new(Core {
            runner,
            listener,
            queue_loaded: AtomicBool::new(loaded),
            queue_write,
        });
        // Восстановление ничего не меняет в сохранённом снимке: только показать карточки.
        core.listener.on_jobs(core.runner.with(|q| jobs_of(q)));
        // у восстановленных карточек без названия — название и превью сразу
        let bare: Vec<u64> = core.runner.with(|q| {
            q.jobs
                .iter()
                .filter(|j| j.stage != "wait" && j.title.starts_with("http"))
                .map(|j| j.id)
                .collect()
        });
        if !bare.is_empty() {
            core.clone().quick_info(bare);
        }
        core
    }

    /// Поставить ссылку с параметрами (JSON `JobOpts`: from, to, audio_only, split_tracks, preset, over) и запустить.
    pub fn add_with(self: Arc<Self>, url: String, opts_json: String) -> Result<u64, VgdError> {
        let opts: JobOpts =
            serde_json::from_str(&opts_json).map_err(|e| fail(format!("параметры: {e}")))?;
        Ok(self.add_opts(url, opts))
    }

    /// Поставить ссылку с параметрами (`AndroidJobOpts` — зеркалом `JobOpts`) и запустить.
    pub fn add_with_opts(self: Arc<Self>, url: String, opts: AndroidJobOpts) -> Result<u64, VgdError> {
        Ok(self.add_opts(url, opts.into()))
    }

    /// Проверить подписки (все или одну): новые видео/треки; при первой проверке — только запомнить, что есть.
    /// Возвращает, сколько подписок поставлено в очередь.
    pub fn check_subscriptions(&self, only_url: Option<String>) -> u32 {
        let subs = Settings::load().subscriptions;
        let mut save_error = None;
        let n = self.runner.with(|q| {
            let mut n = 0;
            let mut added = Vec::new();
            for sub in &subs {
                if only_url.as_ref().is_some_and(|u| u != &sub.url) {
                    continue;
                }
                // уже в очереди — не дублируем
                if q.jobs
                    .iter()
                    .any(|j| j.sub_url.as_deref() == Some(&sub.url) && j.state.is_active())
                {
                    continue;
                }
                let opts = JobOpts {
                    audio_only: sub.audio_only,
                    max_age_days: sub.max_age_days,
                    seed_only: !sub.seeded,
                    ..Default::default()
                };
                let title = Some(sub.name.clone()).filter(|n| !n.is_empty());
                added.push(q.add(sub.url.clone(), opts, Some(sub.url.clone()), title));
                n += 1;
            }
            if n > 0 {
                // Сначала сохранить активный URL: фоновая orphan-очистка движка читает снимок.
                match save_queue(q, &self.queue_write) {
                    Ok(()) => {
                        self.queue_loaded.store(true, Ordering::SeqCst);
                        q.start();
                    }
                    // Не оставляем новые карточки в Queued без запуска.
                    Err(error) => {
                        for id in added {
                            q.pause(id);
                        }
                        save_error = Some(error);
                    }
                }
            }
            n
        });
        let jobs = self.runner.with(|q| jobs_of(q));
        if let Some(error) = save_error {
            self.listener.on_log(error);
        }
        self.listener.on_jobs(jobs);
        n
    }

    /// Поставить ссылку в очередь и запустить. `audio_only` — только звук.
    pub fn add(self: Arc<Self>, url: String, audio_only: bool) -> u64 {
        let opts = JobOpts {
            audio_only,
            ..Default::default()
        };
        self.add_opts(url, opts)
    }

    pub fn pause(&self, id: u64) {
        self.runner.with(|q| q.pause(id));
        self.notify();
    }

    pub fn resume(&self, id: u64) {
        let mut save_error = None;
        self.runner.with(|q| {
            // Пустая очередь после неудачного восстановления: no-op не должен
            // инициализировать снимок. Нечего запускать и нечего сохранять.
            if q.jobs.is_empty() && !self.queue_loaded.load(Ordering::SeqCst) {
                return;
            }
            if blocked(q, id) { return; }
            match save_resuming(q, &[id], &self.queue_write) {
                Ok(()) => {
                    self.queue_loaded.store(true, Ordering::SeqCst);
                    q.resume(id);
                }
                // Снимок не записан: не запускаем, карточка остаётся на паузе для повтора.
                Err(error) => save_error = Some(error),
            }
        });
        let jobs = self.runner.with(|q| jobs_of(q));
        if let Some(error) = save_error {
            self.listener.on_log(error);
        }
        self.listener.on_jobs(jobs);
    }

    /// Явная команда пользователя.
    pub fn pause_all(&self) {
        self.runner.with(|q| q.pause_all());
        self.notify();
    }

    pub fn resume_system(&self) {
        if self.queue_write.is_err() {
            return;
        }
        self.runner.with(|q| q.resume_system());
        self.notify();
    }

    /// Продолжить всё, что на паузе.
    pub fn resume_all(&self) {
        let mut save_error = None;
        self.runner.with(|q| {
            let ids: Vec<u64> = q
                .jobs
                .iter()
                .filter(|j| j.state == State::Paused && !blocked(q, j.id))
                .map(|j| j.id)
                .collect();
            if ids.is_empty() {
                return;
            }
            match save_resuming(q, &ids, &self.queue_write) {
                Ok(()) => {
                    self.queue_loaded.store(true, Ordering::SeqCst);
                    for id in ids {
                        q.resume(id);
                    }
                }
                // Ничего не запускаем до успешного снимка: карточки остаются на паузе.
                Err(error) => save_error = Some(error),
            }
        });
        let jobs = self.runner.with(|q| jobs_of(q));
        if let Some(error) = save_error {
            self.listener.on_log(error);
        }
        self.listener.on_jobs(jobs);
    }

    /// true — отменяется идущая загрузка (закончится через `on_finished`).
    pub fn cancel(&self, id: u64) -> bool {
        let r = self.runner.with(|q| q.cancel(id));
        self.notify();
        r
    }

    /// Сдвинуть вверх (-1) или вниз (+1).
    pub fn move_job(&self, id: u64, dir: i32) {
        self.runner.with(|q| q.move_job(id, dir));
        self.notify();
    }

    /// Новый порядок карточек после перетаскивания (id сверху вниз).
    pub fn reorder(&self, ids: Vec<u64>) {
        self.runner.with(|q| q.reorder(&ids));
        self.notify();
    }

    pub fn remove(&self, id: u64) {
        self.runner.with(|q| q.remove(id));
        self.notify();
    }

    pub fn retry(&self, id: u64) {
        if let Err(error) = &self.queue_write {
            self.listener.on_log(error.clone());
            return;
        }
        self.runner.with(|q| q.retry(id));
        self.notify();
    }

    pub fn clear_done(&self) {
        self.runner.with(|q| q.clear_done());
        self.notify();
    }

    /// Остановить всё (выход).
    pub fn stop_all(&self) {
        self.runner.with(|q| q.stop_all());
    }

    pub fn jobs(&self) -> Vec<JobInfo> {
        self.runner.with(|q| jobs_of(q))
    }

    /// Что-то ждёт или качается.
    pub fn active(&self) -> bool {
        self.runner.with(|q| q.active())
    }

    /// Перечитать настройки после их изменения на экране.
    pub fn reload_settings(&self) {
        self.runner.with(|q| q.set_settings(Settings::load()));
    }
}

impl Core {
    /// Общий путь постановки в очередь и запуска (для `add`, `add_with`, `add_with_opts`).
    fn add_opts(self: Arc<Self>, url: String, opts: JobOpts) -> u64 {
        let mut save_error = None;
        let id = self.runner.with(|q| {
            let id = q.add(url.trim().to_string(), opts, None, None);
            // Сначала сохранить активный URL: фоновая orphan-очистка движка читает снимок.
            match save_queue(q, &self.queue_write) {
                Ok(()) => {
                    self.queue_loaded.store(true, Ordering::SeqCst);
                    q.start();
                }
                // Не оставляем карточку в Queued без запуска.
                Err(error) => {
                    q.pause(id);
                    save_error = Some(error);
                }
            }
            id
        });
        let jobs = self.runner.with(|q| jobs_of(q));
        if let Some(error) = save_error {
            self.listener.on_log(error);
        }
        self.listener.on_jobs(jobs);
        self.clone().quick_info(vec![id]);
        id
    }

    /// Название и превью карточки сразу, не дожидаясь очереди: лёгкий запрос oEmbed (YouTube, SoundCloud, Vimeo,
    /// Spotify…). Пока названия нет — на карточке ссылка. В отдельной нити, ошибки молча.
    fn quick_info(self: Arc<Self>, ids: Vec<u64>) {
        std::thread::spawn(move || {
            for id in ids {
                let Some(url) = self.runner.with(|q| {
                    q.job(id)
                        .filter(|j| j.title.starts_with("http"))
                        .map(|j| j.url.clone())
                }) else {
                    continue;
                };
                let Some((title, thumb)) = oembed(&url) else {
                    continue;
                };
                let changed = self.runner.with(|q| {
                    let Some(j) = q.jobs.iter_mut().find(|j| j.id == id) else {
                        return false;
                    };
                    let mut c = false;
                    if j.title.starts_with("http") && !title.is_empty() {
                        j.title = title.clone();
                        c = true;
                    }
                    if j.thumb.is_empty() && !thumb.is_empty() {
                        j.thumb = thumb.clone();
                        c = true;
                    }
                    c
                });
                if changed {
                    self.notify();
                }
            }
        });
    }

    /// Изменение не от нити загрузки (пауза, порядок) — тоже сообщить экрану.
    fn notify(&self) {
        let (jobs, error) = self.runner.with(|q| {
            // После неудачного восстановления пустые no-op события не должны
            // инициализировать/перезаписывать ещё не прочитанный снимок.
            let error = if self.queue_loaded.load(Ordering::SeqCst) {
                save_queue(q, &self.queue_write).err()
            } else {
                None
            };
            (jobs_of(q), error)
        });
        if let Some(error) = error {
            self.listener.on_log(error);
        }
        self.listener.on_jobs(jobs);
    }
}

/// (название, превью) по oEmbed сайта — без yt-dlp, одним коротким запросом.
fn oembed(url: &str) -> Option<(String, String)> {
    let u = url.to_ascii_lowercase();
    let enc: String = url
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect();
    let api = if u.contains("youtube.com/") || u.contains("youtu.be/") {
        format!("https://www.youtube.com/oembed?format=json&url={enc}")
    } else if u.contains("soundcloud.com/") {
        format!("https://soundcloud.com/oembed?format=json&url={enc}")
    } else if u.contains("vimeo.com/") {
        format!("https://vimeo.com/api/oembed.json?url={enc}")
    } else if u.contains("open.spotify.com/") {
        format!("https://open.spotify.com/oembed?url={enc}")
    } else {
        return None;
    };
    let v = vgd_core::http::get(&api)
        .timeout(12)
        .retries(1)
        .json()
        .ok()?;
    let title = v["title"].as_str().unwrap_or("").trim().to_string();
    let thumb = v["thumbnail_url"].as_str().unwrap_or("").to_string();
    (!title.is_empty() || !thumb.is_empty()).then_some((title, thumb))
}

// ---------- обновление программы (GitHub Releases, общий с ПК тег v…) ----------

use vgd_core::update::{self, Platform, Prefs, Release};

/// Найденное обновление (копия `update::Release` для Kotlin).
#[derive(Debug, Clone, uniffi::Record)]
pub struct UpdateInfo {
    pub version: String,
    pub tag: String,
    pub title: String,
    /// что нового (markdown)
    pub notes: String,
    pub page_url: String,
    pub published: String,
    pub prerelease: bool,
    pub asset_name: String,
    pub asset_url: String,
    pub size: u64,
    pub sha256: String,
    pub sha256_url: String,
}

impl From<Release> for UpdateInfo {
    fn from(r: Release) -> Self {
        UpdateInfo {
            version: r.version,
            tag: r.tag,
            title: r.title,
            notes: r.notes,
            page_url: r.page_url,
            published: r.published,
            prerelease: r.prerelease,
            asset_name: r.asset_name,
            asset_url: r.asset_url,
            size: r.size,
            sha256: r.sha256,
            sha256_url: r.sha256_url,
        }
    }
}

impl From<UpdateInfo> for Release {
    fn from(r: UpdateInfo) -> Self {
        Release {
            version: r.version,
            tag: r.tag,
            title: r.title,
            notes: r.notes,
            page_url: r.page_url,
            published: r.published,
            prerelease: r.prerelease,
            asset_name: r.asset_name,
            asset_url: r.asset_url,
            size: r.size,
            sha256: r.sha256,
            sha256_url: r.sha256_url,
        }
    }
}

/// «Проверять автоматически», «бета-версии», пропущенная версия (`<данные>/update.json`).
#[derive(Debug, Clone, uniffi::Record)]
pub struct UpdatePrefs {
    pub auto: bool,
    pub beta: bool,
    pub skip: String,
    pub last_check: u64,
}

#[uniffi::export]
pub fn update_prefs() -> UpdatePrefs {
    let p = Prefs::load();
    UpdatePrefs {
        auto: p.auto,
        beta: p.beta,
        skip: p.skip,
        last_check: p.last_check,
    }
}

#[uniffi::export]
pub fn set_update_prefs(auto: bool, beta: bool) {
    let mut p = Prefs::load();
    p.auto = auto;
    p.beta = beta;
    p.save();
}

/// «Пропустить эту версию».
#[uniffi::export]
pub fn update_skip(version: String) {
    let mut p = Prefs::load();
    p.skip = version;
    p.save();
}

/// Пора проверять автоматически (включено и прошло 6 ч).
#[uniffi::export]
pub fn update_due() -> bool {
    Prefs::load().due(update::now())
}

/// Проверить релизы (`v…`, ассет APK). Some — есть новее `current`; результат запоминается (плашка без сети).
#[uniffi::export]
pub fn update_check(current: String) -> Result<Option<UpdateInfo>, VgdError> {
    let mut p = Prefs::load();
    let found = update::check_str(&current, Platform::Android, p.beta).map_err(fail)?;
    p.record(update::now(), found.as_ref());
    p.save();
    Ok(found.map(UpdateInfo::from))
}

/// Найденное раньше и не пропущенное обновление — показать без новой проверки.
#[uniffi::export]
pub fn update_pending(current: String) -> Option<UpdateInfo> {
    let v = update::Version::parse(&current)?;
    Prefs::load().pending(&v).cloned().map(UpdateInfo::from)
}

/// Прогресс скачивания обновления. false — отменить (недокачанное останется для докачки).
#[uniffi::export(with_foreign)]
pub trait UpdateProgress: Send + Sync {
    fn on_progress(&self, done: u64, total: u64) -> bool;
}

/// Скачать APK в `dir` с докачкой и проверкой размера и SHA-256. Возвращает путь к файлу.
#[uniffi::export]
pub fn update_download(
    info: UpdateInfo,
    dir: String,
    progress: Arc<dyn UpdateProgress>,
) -> Result<String, VgdError> {
    let rel: Release = info.into();
    let p = update::download(&rel, std::path::Path::new(&dir), &mut |d, t| {
        progress.on_progress(d, t)
    })
    .map_err(fail)?;
    Ok(p.to_string_lossy().into_owned())
}

/// Только для отладки (debug-сборка): адрес списка релизов вместо GitHub (`VGD_UPDATE_URL`, mock-сервер).
#[uniffi::export]
pub fn set_update_url(url: String) {
    // SAFETY: вызывается один раз при запуске, до нитей загрузок и проверки обновлений.
    unsafe { std::env::set_var(update::ENV_URL, url) };
}

// ---------- очередь между запусками ----------

#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq)]
struct SavedJob {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    deferred: Option<SavedWait>,
    #[serde(default)]
    recoverable: bool,
    url: String,
    title: String,
    opts: JobOpts,
    sub_url: Option<String>,
    #[serde(default)]
    thumb: String,
}

use vgd_core::telegram_dl::{Hold, profile_hold};

#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq)]
struct SavedWait {
    hold: Hold,
    files: Vec<String>,
    rows: Vec<vgd_core::queue::batch::Item>,
}

fn saved_hold(q: &vgd_core::queue::Queue, id: u64) -> Option<Hold> {
    if q.review_required(id) { return Some(Hold::NeedsReview); }
    q.deferred_epoch(id).map(|end| end.map_or(Hold::Unknown, Hold::KnownUntil))
}

fn blocked(q: &vgd_core::queue::Queue, id: u64) -> bool {
    saved_hold(q, id).is_some_and(|h| q.wait_message(id).is_some()
        || h.merge(profile_hold(&appinfo::data_dir())).remaining() != Some(0))
}

fn queue_file() -> PathBuf {
    appinfo::data_dir().join("android_queue.json")
}

/// Результат чтения очереди: загружено, файла ещё нет и очередь не инициализирована,
/// либо чтение/разбор не удались (тогда снимок не перезаписывается).
enum QueueLoad {
    Loaded(Vec<SavedJob>),
    Uninitialized,
    Failed(String),
}

fn queue_error(action: &'static str, error: impl std::fmt::Display) -> String {
    format!("{action}: {error}")
}

fn queue_load_error(error: impl std::fmt::Display) -> String {
    queue_error(
        vgd_core::i18n::tr(
            "Не удалось прочитать очередь Android",
            "Could not read the Android queue",
        ),
        error,
    )
}

fn queue_save_error(error: impl std::fmt::Display) -> String {
    queue_error(
        vgd_core::i18n::tr(
            "Не удалось сохранить очередь Android",
            "Could not save the Android queue",
        ),
        error,
    )
}

fn saved_rows(saved: &[SavedJob]) -> Result<Vec<vgd_core::db::AndroidQueueRow>, String> {
    saved
        .iter()
        .map(|job| {
            let payload_json = serde_json::to_string(job).map_err(|e| {
                queue_error(
                    vgd_core::i18n::tr("Ошибка JSON очереди Android", "Android queue JSON error"),
                    e,
                )
            })?;
            Ok(vgd_core::db::AndroidQueueRow {
                url: job.url.clone(),
                payload_json,
            })
        })
        .collect()
}

impl QueueLoad {
    fn write_permission(&self) -> Result<(), String> {
        match self {
            Self::Failed(message) => Err(message.clone()),
            Self::Loaded(_) | Self::Uninitialized => Ok(()),
        }
    }
}

fn save_queue(q: &vgd_core::queue::Queue, permission: &Result<(), String>) -> Result<(), String> {
    save_resuming(q, &[], permission)
}

#[cfg(test)]
fn save_queue_to(db: &vgd_core::db::Db, q: &vgd_core::queue::Queue) -> Result<(), String> {
    save_queue_snapshot(db, q, &[], &Ok(()))
}

fn save_resuming(
    q: &vgd_core::queue::Queue,
    ids: &[u64],
    permission: &Result<(), String>,
) -> Result<(), String> {
    save_queue_snapshot(vgd_core::db::Db::global().map_err(queue_save_error)?, q, ids, permission)
}

fn save_queue_snapshot(
    db: &vgd_core::db::Db,
    q: &vgd_core::queue::Queue,
    resuming: &[u64],
    permission: &Result<(), String>,
) -> Result<(), String> {
    permission.clone()?;
    let saved: Vec<SavedJob> = q
        .jobs
        .iter()
        .filter(|j| j.state.is_active())
        .map(|j| SavedJob {
            deferred: saved_hold(q, j.id)
                .filter(|_| !resuming.contains(&j.id) || q.wait_message(j.id).is_some())
                .map(|hold| SavedWait { hold, files: j.files.clone(), rows: j.batch.rows() }),
            recoverable: (resuming.contains(&j.id) && q.wait_message(j.id).is_none()) || q.recoverable(j.id),
            url: j.url.clone(),
            title: j.title.clone(),
            opts: j.opts.clone(),
            sub_url: j.sub_url.clone(),
            thumb: j.thumb.clone(),
        })
        .collect();
    let rows = saved_rows(&saved)?;
    vgd_core::db::replace_android_queue(db, &rows).map_err(queue_save_error)
}

fn load_queue() -> QueueLoad {
    let db = match vgd_core::db::Db::global() {
        Ok(db) => db,
        Err(error) => return QueueLoad::Failed(queue_load_error(error)),
    };
    load_queue_from(db, &queue_file())
}

fn load_queue_from(db: &vgd_core::db::Db, legacy_path: &Path) -> QueueLoad {
    match load_saved(db, legacy_path) {
        Ok(Some(saved)) => QueueLoad::Loaded(saved),
        Ok(None) => QueueLoad::Uninitialized,
        Err(error) => QueueLoad::Failed(error),
    }
}

fn load_saved(
    db: &vgd_core::db::Db,
    legacy_path: &Path,
) -> Result<Option<Vec<SavedJob>>, String> {
    if db
        .android_queue_initialized()
        .map_err(queue_load_error)?
    {
        return load_saved_rows(db).map(Some);
    }
    let text = match std::fs::read_to_string(legacy_path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            // Между проверкой маркера и чтением файла другая connection могла
            // записать авторитетный снимок: читаем базу ещё раз.
            return match vgd_core::db::load_android_queue(db).map_err(queue_load_error)? {
                Some(rows) => saved_from_rows(rows).map(Some),
                None => Ok(None),
            };
        }
        Err(error) => return Err(queue_load_error(error)),
    };
    let saved: Vec<SavedJob> = serde_json::from_str(&text).map_err(queue_load_error)?;
    let rows = saved_rows(&saved)?;
    match vgd_core::db::import_android_queue(db, &rows).map_err(queue_load_error)? {
        true => Ok(Some(saved)),
        // Другой поток уже импортировал снимок: читаем авторитетную базу.
        false => load_saved_rows(db).map(Some),
    }
}

fn load_saved_rows(db: &vgd_core::db::Db) -> Result<Vec<SavedJob>, String> {
    let rows = vgd_core::db::load_android_queue(db)
        .map_err(queue_load_error)?
        .ok_or_else(|| {
            queue_load_error(vgd_core::i18n::tr(
                "снимок очереди не инициализирован",
                "queue snapshot is not initialized",
            ))
        })?;
    saved_from_rows(rows)
}

fn saved_from_rows(rows: Vec<vgd_core::db::AndroidQueueRow>) -> Result<Vec<SavedJob>, String> {
    rows.into_iter()
        .map(|row| {
            let mut saved: SavedJob =
                serde_json::from_str(&row.payload_json).map_err(queue_load_error)?;
            // URL-колонка — идентичность карточки (владельцы P2P сверяются по ней).
            saved.url = row.url;
            Ok(saved)
        })
        .collect()
}

fn restore_saved(q: &mut vgd_core::queue::Queue, saved: &[SavedJob]) -> usize {
    restore_saved_in(q, saved, &appinfo::data_dir())
}

fn restore_saved_in(q: &mut vgd_core::queue::Queue, saved: &[SavedJob], dir: &Path) -> usize {
    let mut profile = None;
    for s in saved {
        let id = q.add(
            s.url.clone(),
            s.opts.clone(),
            s.sub_url.clone(),
            Some(s.title.clone()).filter(|t| !t.is_empty()),
        );
        if let Some(j) = q.jobs.iter_mut().find(|j| j.id == id) {
            j.thumb = s.thumb.clone();
        }
        if let Some(wait) = &s.deferred {
            let hold = wait.hold.merge(*profile.get_or_insert_with(|| profile_hold(dir)));
            q.restore_deferred(id, hold);
            if let Some(j) = q.jobs.iter_mut().find(|j| j.id == id) {
                j.files = wait.files.clone();
                j.batch = wait.rows.clone().into();
            }
        } else if !s.recoverable {
            q.pause(id);
        }
    }
    q.pause_system();
    saved.len()
}

/// Подписка проверена: запомнить, что «старое» учтено, время проверки, название. true — настройки изменились.
fn subscription_checked(url: &str, title: &str) -> bool {
    let mut s = Settings::load();
    let Some(sub) = s.subscriptions.iter_mut().find(|x| x.url == url) else {
        return false;
    };
    sub.seeded = true;
    sub.last_check = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if sub.name.is_empty() && !title.starts_with("http") {
        sub.name = title.to_string();
    }
    match s.save() {
        Ok(()) => true,
        Err(e) => {
            eprintln!("settings.json: {e}");
            false
        }
    }
}

// ---------- «Разложить папку», категории ----------

/// Перенос файла: откуда → куда.
#[derive(Debug, Clone, uniffi::Record)]
pub struct MovePlan {
    pub from: String,
    pub to: String,
}

/// План раскладки уже скачанных файлов в `root` по «Тема/Канал» (ничего не двигает). Долго — не из главной нити.
#[uniffi::export]
pub fn sort_plan(root: String) -> Result<Vec<MovePlan>, VgdError> {
    let plan = vgd_core::downloader::plan_existing(std::path::Path::new(&root), &|_| {}, None)
        .map_err(fail)?;
    Ok(plan
        .into_iter()
        .map(|(a, b)| MovePlan {
            from: a.to_string_lossy().into_owned(),
            to: b.to_string_lossy().into_owned(),
        })
        .collect())
}

/// Разложить по плану. Возвращает, сколько файлов перенесено.
#[uniffi::export]
pub fn sort_apply(plan: Vec<MovePlan>) -> u32 {
    let p: Vec<(PathBuf, PathBuf)> = plan
        .into_iter()
        .map(|m| (PathBuf::from(m.from), PathBuf::from(m.to)))
        .collect();
    vgd_core::sort::apply_plan(&p, &|_| {}) as u32
}

/// Категория раскладки: название и ключевые слова.
#[derive(Debug, Clone, uniffi::Record)]
pub struct Topic {
    pub name: String,
    pub keywords: Vec<String>,
}

#[uniffi::export]
pub fn topics() -> Vec<Topic> {
    vgd_core::sort::load_topics()
        .into_iter()
        .map(|(name, keywords)| Topic { name, keywords })
        .collect()
}

#[uniffi::export]
pub fn save_topics(topics: Vec<Topic>) -> Result<(), VgdError> {
    let t: vgd_core::sort::Topics = topics
        .into_iter()
        .filter(|t| !t.name.trim().is_empty())
        .map(|t| {
            (
                t.name.trim().to_string(),
                t.keywords
                    .into_iter()
                    .map(|k| k.trim().to_lowercase())
                    .filter(|k| !k.is_empty())
                    .collect(),
            )
        })
        .collect();
    vgd_core::sort::save_topics(&t).map_err(fail)
}

#[uniffi::export]
pub fn default_topics() -> Vec<Topic> {
    vgd_core::sort::default_topics()
        .into_iter()
        .map(|(name, keywords)| Topic { name, keywords })
        .collect()
}

// ---------- Яндекс Музыка: вход кодом ----------

#[derive(Debug, Clone, uniffi::Record)]
pub struct YandexCode {
    pub device_code: String,
    /// код, который пользователь вводит на странице
    pub user_code: String,
    pub url: String,
    pub interval: u64,
    pub expires_in: u64,
}

#[uniffi::export]
pub fn yandex_start() -> Result<YandexCode, VgdError> {
    let d = vgd_core::yandex_acc::device_start().map_err(fail)?;
    Ok(YandexCode {
        device_code: d.device_code,
        user_code: d.user_code,
        url: d.url,
        interval: d.interval,
        expires_in: d.expires_in,
    })
}

/// true — вошли (токен сохранён), false — пользователь ещё не подтвердил.
#[uniffi::export]
pub fn yandex_poll(device_code: String) -> Result<bool, VgdError> {
    vgd_core::yandex_acc::device_poll(&device_code).map_err(fail)
}

#[uniffi::export]
pub fn yandex_logged_in() -> bool {
    vgd_core::yandex_acc::logged_in()
}

#[uniffi::export]
pub fn yandex_logout() {
    vgd_core::yandex_acc::logout()
}

// ---------- выбор по названию и дискография (каталог Deezer) ----------

/// Найденное: исполнитель / альбом / трек.
#[derive(uniffi::Record)]
pub struct CatalogHit {
    /// "artist" / "album" / "track"
    pub kind: String,
    pub id: i64,
    pub title: String,
    pub sub: String,
    pub cover: String,
    /// ссылка в очередь (у исполнителя — для окна дискографии)
    pub url: String,
}

#[derive(uniffi::Record)]
pub struct CatalogResult {
    pub artists: Vec<CatalogHit>,
    pub albums: Vec<CatalogHit>,
    pub tracks: Vec<CatalogHit>,
}

fn catalog_hits(v: Vec<vgd_core::catalog::Hit>) -> Vec<CatalogHit> {
    v.into_iter()
        .map(|h| CatalogHit {
            kind: h.kind,
            id: h.id,
            title: h.title,
            sub: h.sub,
            cover: h.cover,
            url: h.url,
        })
        .collect()
}

/// Поиск по названию: исполнители, альбомы, треки.
#[uniffi::export]
pub fn catalog_search(query: String) -> Result<CatalogResult, VgdError> {
    let c = vgd_core::catalog::search(&query).map_err(fail)?;
    Ok(CatalogResult {
        artists: catalog_hits(c.artists),
        albums: catalog_hits(c.albums),
        tracks: catalog_hits(c.tracks),
    })
}

#[derive(uniffi::Record)]
pub struct ArtistRelease {
    pub id: i64,
    pub title: String,
    /// "album" / "ep" / "single" / "compile"
    pub kind: String,
    pub year: String,
    pub cover: String,
    pub live: bool,
    pub dup: bool,
    /// отмечен по умолчанию (альбомы и EP без концертных и повторов)
    pub pick: bool,
}

#[derive(uniffi::Record)]
pub struct ArtistInfo {
    pub id: i64,
    pub name: String,
    pub picture: String,
    pub releases: Vec<ArtistRelease>,
}

/// Релизы исполнителя Deezer для окна дискографии.
#[uniffi::export]
pub fn artist_info(id: i64) -> Result<ArtistInfo, VgdError> {
    let a = vgd_core::catalog::artist(id).map_err(fail)?;
    let releases = a
        .releases
        .iter()
        .map(|r| ArtistRelease {
            id: r.id,
            title: r.title.clone(),
            kind: r.kind.clone(),
            year: r.year.clone(),
            cover: r.cover.clone(),
            live: r.live,
            dup: r.dup,
            pick: vgd_core::catalog::default_pick(r),
        })
        .collect();
    Ok(ArtistInfo {
        id: a.id,
        name: a.name,
        picture: a.picture,
        releases,
    })
}

/// Ссылка на исполнителя (Deezer, Spotify, Apple Music) → id в каталоге Deezer; None — не ссылка на исполнителя.
#[uniffi::export]
pub fn artist_link_id(url: String) -> Result<Option<i64>, VgdError> {
    match vgd_core::music::artist_link(&url) {
        None => Ok(None),
        Some(r) => r.map(Some).map_err(fail),
    }
}

/// Ссылка «скачать выбранные релизы».
#[uniffi::export]
pub fn discography_url(artist_id: i64, ids: Vec<i64>) -> String {
    vgd_core::catalog::pick_url(artist_id, &ids)
}

/// Ссылка «популярные треки исполнителя».
#[uniffi::export]
pub fn artist_top_url(artist_id: i64) -> String {
    vgd_core::catalog::top_url(artist_id)
}

// ---------- аккаунты с куками (YouTube / YouTube Music, SoundCloud) ----------

/// Есть ли вход: в файле кук сервиса («youtube», «soundcloud») есть кука входа.
#[uniffi::export]
pub fn account_logged_in(key: String) -> bool {
    vgd_core::accounts::logged_in(&key)
}

#[uniffi::export]
pub fn account_logout(key: String) {
    vgd_core::accounts::logout(&key)
}

/// Куки из окна входа (формат Netscape) → файл сервиса. true — вход есть.
#[uniffi::export]
pub fn account_save_netscape(key: String, text: String) -> Result<bool, VgdError> {
    vgd_core::accounts::save_netscape(&key, &text)
        .map(|(_, logged)| logged)
        .map_err(fail)
}

// ---------- yt-dlp ----------

#[uniffi::export]
pub fn ytdlp_version() -> Option<String> {
    vgd_core::downloader::ytdlp_version()
}

/// Обновить yt-dlp (YouTube часто ломает старые версии). Возвращает новую версию.
#[uniffi::export]
pub fn update_ytdlp() -> Result<String, VgdError> {
    vgd_core::downloader::update_ytdlp(&|_| {}).map_err(fail)
}

// ---------- проверка (этап 0) ----------

fn run(args: &[&str], tool_name: &str) -> (bool, String) {
    use vgd_core::appinfo::{command, tool};
    match command(tool(tool_name)).args(args).output() {
        Ok(o) => (
            o.status.success(),
            format!(
                "{}{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            ),
        ),
        Err(e) => (false, format!("не запустился {tool_name}: {e}")),
    }
}

/// Форматы ролика: (сколько, лучшая высота, есть ли VP9/AV1 1080p+).
fn formats(url: &str, js: bool) -> Result<(usize, u64, bool), String> {
    let mut args = vec!["-J", "--no-playlist", "--skip-download"];
    if !js {
        args.push("--no-js-runtimes");
    }
    args.push(url);
    let (ok, out) = run(&args, "yt-dlp");
    let start = out.find('{').ok_or_else(|| last_line(&out))?;
    let v: serde_json::Value = serde_json::from_str(out[start..].lines().next().unwrap_or(""))
        .map_err(|_| last_line(&out))?;
    if !ok && v.is_null() {
        return Err(last_line(&out));
    }
    let f = v["formats"].as_array().cloned().unwrap_or_default();
    let best = f
        .iter()
        .filter_map(|x| x["height"].as_u64())
        .max()
        .unwrap_or(0);
    let hd_vp9 = f.iter().any(|x| {
        x["height"].as_u64().unwrap_or(0) >= 1080
            && x["vcodec"].as_str().is_some_and(|c| {
                c.starts_with("vp9") || c.starts_with("vp09") || c.starts_with("av01")
            })
    });
    Ok((f.len(), best, hd_vp9))
}

fn last_line(s: &str) -> String {
    s.lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("нет ответа")
        .chars()
        .take(300)
        .collect()
}

/// Проверка этапа 0 на телефоне: yt-dlp, кодеки и фильтры ffmpeg, форматы YouTube с QuickJS и без.
/// Долго (до минуты) — звать не из главной нити. Каждая строка — в журнал.
#[uniffi::export]
pub fn diagnose(url: String) -> Vec<String> {
    let mut out = Vec::new();
    let (_, v) = run(&["--version"], "yt-dlp");
    out.push(format!("yt-dlp: {}", last_line(&v)));
    let (_, enc) = run(&["-hide_banner", "-encoders"], "ffmpeg");
    let (_, flt) = run(&["-hide_banner", "-filters"], "ffmpeg");
    let has = |text: &str, name: &str| text.split_whitespace().any(|w| w == name);
    for name in [
        "libx264",
        "h264_mediacodec",
        "aac",
        "libmp3lame",
        "libopus",
        "prores_ks",
    ] {
        out.push(format!(
            "ffmpeg кодек {name}: {}",
            if has(&enc, name) {
                "есть"
            } else {
                "НЕТ"
            }
        ));
    }
    for name in ["zscale", "tonemap", "scale", "fps"] {
        out.push(format!(
            "ffmpeg фильтр {name}: {}",
            if has(&flt, name) {
                "есть"
            } else {
                "НЕТ"
            }
        ));
    }
    for js in [true, false] {
        let label = if js {
            "с QuickJS"
        } else {
            "без JS-движка"
        };
        match formats(&url, js) {
            Ok((n, h, hd)) => out.push(format!(
                "форматы YouTube {label}: {n}, лучшая высота {h}p, VP9/AV1 1080p+: {}",
                if hd { "есть" } else { "нет" }
            )),
            Err(e) => out.push(format!("форматы YouTube {label}: ошибка — {e}")),
        }
    }
    out.push(format!(
        "свободно в папке загрузок: {:.1} ГБ",
        vgd_core::downloader::free_gb(&Settings::load().out_dir).unwrap_or(-1.0)
    ));
    out
}

// ---------- VK ----------

/// Трек VK из скрытого WebView.
#[derive(Debug, Clone, uniffi::Record)]
pub struct VkTrack {
    pub url: String,
    pub title: String,
    pub artist: String,
    pub duration: Option<f64>,
    pub cover: Option<String>,
}

/// Поиск в VK: делает скрытый WebView с `vk_agent_js()` (Kotlin).
#[uniffi::export(with_foreign)]
pub trait VkSearcher: Send + Sync {
    fn search(&self, q: String, count: u32) -> Result<Vec<VkTrack>, VgdError>;
    fn logged_in(&self) -> bool;
    /// треки по id («-2001_123») — ссылка vk.com/audio-2001_123
    fn by_id(&self, ids: String) -> Result<Vec<VkTrack>, VgdError>;
}

fn hits(v: Vec<VkTrack>) -> Vec<vgd_core::vk::VkHit> {
    v.into_iter()
        .map(|t| vgd_core::vk::VkHit {
            url: t.url,
            title: t.title,
            artist: t.artist,
            duration: t.duration,
            cover: t.cover,
        })
        .collect()
}

struct VkBridge(Arc<dyn VkSearcher>);

impl vgd_core::vk::VkBackend for VkBridge {
    fn search(&self, q: &str, count: u32) -> Result<Vec<vgd_core::vk::VkHit>, String> {
        self.0
            .search(q.to_string(), count)
            .map(hits)
            .map_err(|e| e.to_string())
    }
    fn by_id(&self, ids: &str) -> Result<Vec<vgd_core::vk::VkHit>, String> {
        self.0
            .by_id(ids.to_string())
            .map(hits)
            .map_err(|e| e.to_string())
    }
    fn logged_in(&self) -> bool {
        self.0.logged_in()
    }
}

#[uniffi::export]
pub fn set_vk_searcher(searcher: Arc<dyn VkSearcher>) {
    vgd_core::vk::set_backend(Arc::new(VkBridge(searcher)));
}

/// Код для страницы vk.com (тот же, что у WebView2 на ПК).
#[uniffi::export]
pub fn vk_agent_js() -> String {
    vgd_core::vk::AGENT_JS.to_string()
}

// ---------- KHInsider: страницы сайта с куками пользователя ----------

/// Страницы khinsider: делает скрытый WebView с `khinsider_agent_js()` (Kotlin).
#[uniffi::export(with_foreign)]
pub trait KhinsiderSearcher: Send + Sync {
    /// html страницы khinsider с куками пользователя; err("cloudflare_expired: …") — истекла.
    fn direct_fetch(&self, url: String) -> Result<String, VgdError>;
}

struct KhinsiderBridge(Arc<dyn KhinsiderSearcher>);

impl vgd_core::khinsider_dl::KhinsiderBackend for KhinsiderBridge {
    fn direct_fetch(&self, url: &str) -> Result<String, String> {
        self.0
            .direct_fetch(url.to_string())
            .map_err(|e| e.to_string())
    }
}

#[uniffi::export]
pub fn set_khinsider_searcher(s: Arc<dyn KhinsiderSearcher>) {
    vgd_core::khinsider_dl::set_backend(Arc::new(KhinsiderBridge(s)));
}

/// Код для страницы khinsider.com (тот же, что у WebView2 на ПК).
#[uniffi::export]
pub fn khinsider_agent_js() -> String {
    vgd_core::khinsider_dl::KHINSIDER_AGENT_JS.to_string()
}

/// Состояние проверки cloudflare ("ready" | "expired" | "none") — для настроек.
#[uniffi::export]
pub fn khinsider_state() -> String {
    vgd_core::khinsider_dl::read_state()
}

/// Записать состояние проверки (готово — окно входа `LoginActivity`).
#[uniffi::export]
pub fn khinsider_set_state(state: String) {
    vgd_core::khinsider_dl::write_state(&state)
}

// ---------- Spotify: весь плейлист со страницы ----------

/// Страница плейлиста open.spotify.com в скрытом WebView (Kotlin) с `spotify_agent_js()`:
/// JSON `{name, total, tracks: [{id, title, artist, album, duration, cover}]}`.
#[uniffi::export(with_foreign)]
pub trait SpotifyPlaylistPage: Send + Sync {
    fn playlist(&self, id: String) -> Result<String, VgdError>;
}

struct SpotifyBridge(Arc<dyn SpotifyPlaylistPage>);

impl vgd_core::music::SpotifyPage for SpotifyBridge {
    fn playlist(&self, id: &str) -> Result<String, String> {
        self.0.playlist(id.to_string()).map_err(|e| e.to_string())
    }
}

#[uniffi::export]
pub fn set_spotify_page(page: Arc<dyn SpotifyPlaylistPage>) {
    vgd_core::music::set_spotify_page(Arc::new(SpotifyBridge(page)));
}

/// Код для страницы плейлиста Spotify (прокрутка и сбор треков).
#[uniffi::export]
pub fn spotify_agent_js() -> String {
    vgd_core::music::SPOTIFY_AGENT_JS.to_string()
}

// ---------- темы ----------

/// Тема для выбора в настройках: встроенная или файл из папки тем (тот же JSON, что на ПК).
#[derive(Debug, Clone, uniffi::Record)]
pub struct ThemeChoice {
    /// ключ (как `Settings::theme`): "material", "sunset", "file:моя"
    pub key: String,
    pub name: String,
    pub dark: bool,
}

#[uniffi::export]
pub fn theme_list() -> Vec<ThemeChoice> {
    use vgd_core::theme;
    let mut v: Vec<ThemeChoice> = theme::builtins()
        .into_iter()
        .map(|(k, t)| ThemeChoice {
            key: k.to_string(),
            name: t.name.clone(),
            dark: !t.is_light(),
        })
        .collect();
    for (stem, t) in theme::list_custom().0 {
        v.push(ThemeChoice {
            key: format!("{}{stem}", theme::FILE_PREFIX),
            name: t.name.clone(),
            dark: !t.is_light(),
        });
    }
    v
}

/// Роли Compose `ColorScheme` для темы (JSON: {"primary": "#rrggbb", …}).
/// "material" — Material 3 с ПК: светлая или тёмная по системе (`system_dark`).
/// У тем не на M3 роли подбираются из их цветов (акцент → primary, фон → background…).
#[uniffi::export]
pub fn theme_scheme_json(key: String, system_dark: bool) -> String {
    use vgd_core::theme::{self, m3::Scheme};
    let t = if key == "material" || key == "material-light" {
        theme::material(system_dark)
    } else {
        theme::load(&key)
    };
    let s: Scheme = match &t.m3 {
        Some(m) => m.roles(),
        None => Scheme {
            primary: t.accent,
            on_primary: t.on_accent,
            primary_container: t.selection,
            on_primary_container: t.text,
            inverse_primary: t.accent_hover,
            secondary: t.accent_hover,
            on_secondary: t.on_accent,
            secondary_container: t.pill,
            on_secondary_container: t.text,
            tertiary: t.ok,
            on_tertiary: t.bg,
            tertiary_container: t.ok_bg,
            on_tertiary_container: t.text,
            background: t.bg,
            on_background: t.text,
            surface: t.bg,
            on_surface: t.text,
            surface_variant: t.surface_hi,
            on_surface_variant: t.muted,
            surface_tint: t.accent,
            inverse_surface: t.text,
            inverse_on_surface: t.bg,
            error: t.err,
            on_error: t.bg,
            error_container: t.warn_bg,
            on_error_container: t.text,
            outline: t.border,
            outline_variant: t.divider,
            scrim: theme::Rgb([0, 0, 0]),
            surface_bright: t.surface_hi,
            surface_container: t.surface,
            surface_container_high: t.window,
            surface_container_highest: t.field,
            surface_container_low: t.sidebar,
            surface_container_lowest: t.bg,
            surface_dim: t.bg,
        },
    };
    serde_json::to_string(&s).unwrap_or_else(|_| "{}".into())
}

// ---------- ссылки ----------

/// Найти ссылку в тексте «Поделиться» («Смотри: https://youtu.be/… — классно»).
/// Magnet принимается без учёта регистра схемы, в том числе из `ACTION_VIEW` и буфера.
#[uniffi::export]
pub fn extract_url(text: String) -> Option<String> {
    text.split_whitespace()
        .map(|w| {
            w.trim_matches(|c: char| {
                matches!(
                    c,
                    '"' | '\'' | '«' | '»' | '(' | ')' | '<' | '>' | ',' | ';'
                )
            })
        })
        .find_map(|w| {
            if w.starts_with("https://") || w.starts_with("http://") {
                Some(w.to_string())
            } else if w
                .get(..7)
                .is_some_and(|s| s.eq_ignore_ascii_case("magnet:"))
            {
                // librqbit получает каноническую схему независимо от регистра во входном Intent.
                Some(format!("magnet:{}", &w[7..]))
            } else {
                None
            }
        })
}

/// Строка из поля «Скачать»: ссылка из неё, а если ссылки нет — сама строка как поиск трека по названию.
/// (Буфер обмена, «Поделиться» и подписки берут только ссылки — `extract_url`.)
#[uniffi::export]
pub fn extract_url_or_search(text: String) -> Option<String> {
    let trimmed = text.trim().to_string();
    extract_url(text).or_else(|| vgd_core::music::is_search(&trimmed).then_some(trimmed))
}

/// Музыкальная ссылка (Spotify, SoundCloud, YouTube Music, Яндекс…) — для подписи в интерфейсе.
#[uniffi::export]
pub fn is_music_url(url: String) -> bool {
    vgd_core::music::is_music_url(&url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn telegram_bridge_auth_states() {
        assert_ne!(TelegramAuthState::PasswordRequired, TelegramAuthState::SignedIn);
        assert_eq!(TelegramQrPollState::Pending, TelegramQrPollState::Pending);
        let poll = TelegramQrPoll {
            state: TelegramQrPollState::Pending,
            refreshed: Some(TelegramQrChallenge {
                url: "tg://login?token=short-lived".into(),
                expires_in_seconds: 30,
            }),
        };
        assert_eq!(poll.refreshed.unwrap().expires_in_seconds, 30);
    }

    #[test]
    fn telegram_bridge_account_status() {
        let signed_out = TelegramAccountStatus {
            authorized: false,
            account_id: None,
            account_name: None,
            archive_connected: false,
            bot_flac_configured: false,
        };
        let signed_in = TelegramAccountStatus {
            authorized: true,
            account_id: Some(42),
            account_name: Some("example".into()),
            archive_connected: true,
            bot_flac_configured: true,
        };
        assert!(!signed_out.authorized);
        assert_eq!(signed_in.account_id, Some(42));
        assert_eq!(signed_in.account_name.as_deref(), Some("example"));
    }

    #[test]
    fn telegram_bridge_errors_redacted() {
        let messages = [
            TelegramBridgeError::Configuration,
            TelegramBridgeError::NotAuthorized,
            TelegramBridgeError::NoPendingLogin,
            TelegramBridgeError::InvalidCode,
            TelegramBridgeError::InvalidPassword,
            TelegramBridgeError::Cancelled,
            TelegramBridgeError::Timeout,
            TelegramBridgeError::Network,
            TelegramBridgeError::Storage,
            TelegramBridgeError::Unavailable,
            TelegramBridgeError::from(vgd_core::telegram_dl::TelegramError::ReviewRequired),
            TelegramBridgeError::from(vgd_core::telegram_dl::TelegramError::Wait(0)),
            TelegramBridgeError::from(vgd_core::telegram_dl::TelegramError::Wait(30)),
        ];
        for error in messages {
            let message = error.to_string();
            assert!(!message.contains("api_hash"));
            assert!(!message.contains("token="));
            assert!(!message.contains("RPC payload"));
        }
    }

    /// Проверка на ПК с настоящими yt-dlp/ffmpeg в PATH: `cargo test -p vgd-android -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn live_diagnose() {
        let lines = diagnose("https://www.youtube.com/watch?v=jNQXAC9IVRw".into());
        for l in &lines {
            println!("{l}");
        }
        assert!(lines
            .iter()
            .any(|l| l.starts_with("форматы YouTube с QuickJS")));
    }

    /// Полностью «пустой» `AndroidJobOpts` (как его бы собрал Kotlin с дефолтами).
    fn empty_opts() -> AndroidJobOpts {
        AndroidJobOpts {
            from: String::new(),
            to: String::new(),
            audio_only: false,
            seed_only: false,
            max_age_days: 0,
            preset: String::new(),
            over_json: "{}".into(),
            split_tracks: false,
            force_redownload: false,
            music_preset: None,
            music_file_format: None,
            no_flac_action: None,
            verify_audio: None,
            allow_variants: None,
            music_folder_layout: None,
            lyrics_lrc: None,
            music_out_dir: None,
            prefer_uncensored: None,
        }
    }

    #[test]
    fn android_job_opts_to_job_opts() {
        let opts = AndroidJobOpts {
            from: "1:30".into(),
            to: "2:45".into(),
            audio_only: true,
            seed_only: true,
            max_age_days: 7,
            preset: "подписка".into(),
            over_json: r#"{"preset_key":"flac"}"#.into(),
            split_tracks: true,
            force_redownload: true,
            music_preset: Some(MusicPreset::HiRes),
            music_file_format: Some(MusicFileFormat::Opus),
            no_flac_action: Some(NoFlacAction::Skip),
            verify_audio: Some(false),
            allow_variants: Some(true),
            music_folder_layout: Some(MusicFolderLayout::ArtistAlbum),
            lyrics_lrc: Some(true),
            music_out_dir: Some("D:\\мусор\\музыка".into()),
            prefer_uncensored: Some(true),
        };
        let j: JobOpts = opts.clone().into();
        assert_eq!(j.from, "1:30");
        assert_eq!(j.to, "2:45");
        assert!(j.audio_only);
        assert!(j.seed_only);
        assert_eq!(j.max_age_days, 7);
        assert_eq!(j.preset, "подписка");
        assert_eq!(
            j.over.get("preset_key").and_then(|v| v.as_str()),
            Some("flac")
        );
        assert!(j.split_tracks);
        assert!(j.force_redownload);
        assert_eq!(j.music_preset, Some(vgd_core::settings::MusicPreset::HiRes));
        assert_eq!(
            j.music_file_format,
            Some(vgd_core::settings::MusicFileFormat::Opus)
        );
        assert_eq!(
            j.no_flac_action,
            Some(vgd_core::settings::NoFlacAction::Skip)
        );
        assert_eq!(j.verify_audio, Some(false));
        assert_eq!(j.allow_variants, Some(true));
        assert_eq!(
            j.music_folder_layout,
            Some(vgd_core::settings::MusicFolderLayout::ArtistAlbum)
        );
        assert_eq!(j.lyrics_lrc, Some(true));
        assert_eq!(j.music_out_dir.as_deref(), Some("D:\\мусор\\музыка"));
        assert_eq!(j.prefer_uncensored, Some(true));
        // не JSON и пустая строка — пустой Map (как "{}")
        let mut bad = opts;
        bad.over_json = "не json".into();
        assert!(JobOpts::from(bad).over.is_empty());
        let empty = empty_opts();
        assert!(JobOpts::from(empty).over.is_empty());
    }

    #[test]
    fn settings_enums_roundtrip() {
        // зеркала → ядро и обратно, 1-в-1
        use vgd_core::settings;
        for m in [
            (MainMode::Video, settings::MainMode::Video),
            (MainMode::Music, settings::MainMode::Music),
        ] {
            assert_eq!(MainMode::from(m.1), m.0);
            assert_eq!(settings::MainMode::from(m.0), m.1);
        }
        for p in [
            (MusicPreset::High, settings::MusicPreset::High),
            (MusicPreset::Medium, settings::MusicPreset::Medium),
            (MusicPreset::HiRes, settings::MusicPreset::HiRes),
            (MusicPreset::Custom, settings::MusicPreset::Custom),
        ] {
            assert_eq!(MusicPreset::from(p.1), p.0);
            assert_eq!(settings::MusicPreset::from(p.0), p.1);
        }
        for f in [
            (MusicFileFormat::Auto, settings::MusicFileFormat::Auto),
            (MusicFileFormat::Flac, settings::MusicFileFormat::Flac),
            (MusicFileFormat::Mp3, settings::MusicFileFormat::Mp3),
            (MusicFileFormat::Opus, settings::MusicFileFormat::Opus),
        ] {
            assert_eq!(MusicFileFormat::from(f.1), f.0);
            assert_eq!(settings::MusicFileFormat::from(f.0), f.1);
        }
        for a in [
            (NoFlacAction::BestLossy, settings::NoFlacAction::BestLossy),
            (NoFlacAction::Skip, settings::NoFlacAction::Skip),
        ] {
            assert_eq!(NoFlacAction::from(a.1), a.0);
            assert_eq!(settings::NoFlacAction::from(a.0), a.1);
        }
        for l in [
            (MusicFolderLayout::Playlist, settings::MusicFolderLayout::Playlist),
            (
                MusicFolderLayout::ArtistAlbum,
                settings::MusicFolderLayout::ArtistAlbum,
            ),
            (MusicFolderLayout::Flat, settings::MusicFolderLayout::Flat),
        ] {
            assert_eq!(MusicFolderLayout::from(l.1), l.0);
            assert_eq!(settings::MusicFolderLayout::from(l.0), l.1);
        }
    }

    #[test]
    fn detect_music_input_mirrors_desktop() {
        assert!(detect_music_input("https://open.spotify.com/track/1".into()));
        assert!(detect_music_input("Артист — Название".into()));
        assert!(!detect_music_input("https://www.youtube.com/watch?v=jNQXAC9IVRw".into()));
        assert!(!detect_music_input("".into()));
        // фактически: is_music_url("https://youtu.be/x") == false (youtu.be — не музыкальный сервис)
        assert!(!vgd_core::music::is_music_url("https://youtu.be/x"));
        assert!(!detect_music_input("https://youtu.be/x".into()));
    }

    #[test]
    fn share_text_to_url() {
        assert_eq!(
            extract_url("Смотри: https://youtu.be/abc?si=1 — классно".into()).as_deref(),
            Some("https://youtu.be/abc?si=1")
        );
        assert_eq!(
            extract_url("«https://music.yandex.ru/album/1»".into()).as_deref(),
            Some("https://music.yandex.ru/album/1")
        );
        let magnet = "magnet:?xt=urn:btih:0123456789012345678901234567890123456789&dn=Album";
        assert_eq!(
            extract_url(format!("Раздача: <{magnet}>")),
            Some(magnet.to_string())
        );
        assert_eq!(
            extract_url(magnet.replace("magnet:", "MagNet:")),
            Some(magnet.to_string())
        );
        assert_eq!(extract_url("нет ссылки".into()), None);
    }

    #[test]
    fn material_scheme_follows_system() {
        let dark: serde_json::Value =
            serde_json::from_str(&theme_scheme_json("material".into(), true)).unwrap();
        let light: serde_json::Value =
            serde_json::from_str(&theme_scheme_json("material".into(), false)).unwrap();
        assert!(dark["primary"].as_str().unwrap().starts_with('#'));
        assert_ne!(dark["surface"], light["surface"]);
        // тема не на M3 — роли из её цветов
        let sunset: serde_json::Value =
            serde_json::from_str(&theme_scheme_json("sunset".into(), true)).unwrap();
        assert!(sunset["onSurfaceVariant"].is_string());
    }

    #[test]
    fn job_info_carries_cascade_json() {
        use vgd_core::downloader::CascadeAttempt;
        // карточка через очередь — там каскад по умолчанию пустой
        let mut q = vgd_core::queue::Queue::new(Settings::default(), Arc::new(|_| {}));
        let id = q.add("https://a".into(), JobOpts::default(), None, None);
        let mut j = q.job(id).unwrap().clone();
        let v: serde_json::Value = serde_json::from_str(&JobInfo::from(&j).cascade_json).unwrap();
        assert!(
            v.as_array().unwrap().is_empty(),
            "пустой каскад — честный «[]»"
        );
        j.cascade = vec![
            CascadeAttempt {
                source: "hires".into(),
                status: "skipped".into(),
                reason: "участвует только в flac/«как есть»".into(),
            },
            CascadeAttempt {
                source: "trackers".into(),
                status: "ok".into(),
                reason: "взял на трекерах".into(),
            },
        ];
        let info = JobInfo::from(&j);
        let v: serde_json::Value = serde_json::from_str(&info.cascade_json).unwrap();
        assert_eq!(v.as_array().unwrap().len(), 2);
        assert_eq!(v[0]["source"], "hires");
        assert_eq!(v[0]["status"], "skipped");
        assert_eq!(v[1]["reason"], "взял на трекерах");
    }

    #[test]
    fn saved_job_roundtrip() {
        let j = SavedJob {
            deferred: None,
            recoverable: true,
            url: "https://a".into(),
            title: "А".into(),
            opts: JobOpts {
                audio_only: true,
                ..Default::default()
            },
            sub_url: None,
            thumb: String::new(),
        };
        // файл прошлой версии (без thumb) читается
        let old: Vec<SavedJob> =
            serde_json::from_str(r#"[{"url":"u","title":"t","opts":{},"sub_url":null}]"#).unwrap();
        assert_eq!(old[0].thumb, "");
        assert!(!old[0].recoverable);
        let t = serde_json::to_string(&vec![j.clone()]).unwrap();
        let back: Vec<SavedJob> = serde_json::from_str(&t).unwrap();
        assert_eq!(back, vec![j]);
    }

    fn queue_temp_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "vgd-android-queue-{label}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn queue_sink() -> vgd_core::queue::Sink {
        Arc::new(|_| {})
    }

    #[test]
    fn android_queue_deferred_writer() {
        let Some(dir) = std::env::var_os("VGD_QUEUE_WRITER_FIXTURE") else { return };
        let dir = PathBuf::from(dir);
        assert!(dir.file_name().unwrap().to_string_lossy().starts_with("vgd-android-queue-hold-"));
        let db = vgd_core::db::Db::open_in(&dir).unwrap();
        let mut q = vgd_core::queue::Queue::new(Settings::default(), queue_sink());
        for hold in [Hold::after(Some(480)), Hold::Unknown, Hold::KnownUntil(1), Hold::NeedsReview] {
            let id = q.add("fixture".into(), JobOpts::default(), None, None);
            q.restore_deferred(id, hold);
            let j = q.jobs.last_mut().unwrap();
            j.files = vec!["local-partial.fixture".into()];
            let rows: Vec<vgd_core::queue::batch::Item> = serde_json::from_value(serde_json::json!([
                {"key":"A","title":"one","source":"fixture","status":"Saved","attempts":1},
                {"key":"B","title":"two","source":"telegram","status":"Pending","attempts":1,
                 "deferred":{"retry_after":null}}
            ])).unwrap();
            j.batch = rows.into();
        }
        // Even a stale request to resume all cannot make blocked jobs recoverable.
        let ids = q.jobs.iter().take(2).map(|j| j.id).collect::<Vec<_>>();
        save_queue_snapshot(&db, &q, &ids, &Ok(())).unwrap();
        println!("SQLite snapshot committed by {}", std::process::id());
        std::process::exit(87);
    }

    #[test]
    fn android_queue_deferred_service_death() {
        let dir = queue_temp_dir("hold");
        let exit = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "tests::android_queue_deferred_writer", "--nocapture"])
            .env("VGD_QUEUE_WRITER_FIXTURE", &dir).status().unwrap();
        assert_eq!(exit.code(), Some(87));
        let db = vgd_core::db::Db::open_in(&dir).unwrap();
        let saved = load_saved_rows(&db).unwrap();
        assert_eq!(saved.len(), 4);
        assert!(saved.iter().all(|s| !s.recoverable && s.deferred.is_some()));
        let mut q = vgd_core::queue::Queue::new(Settings::default(), queue_sink());
        restore_saved_in(&mut q, &saved, &dir);
        q.resume_system();
        let info = jobs_of_in(&q, &dir);
        assert_eq!(info[0].stage, "wait");
        assert_eq!(info[1].stage, "wait");
        assert_eq!(info[2].stage, "paused");
        assert_eq!(info[3].stage, "wait");
        assert_eq!(saved_hold(&q, q.jobs[3].id), Some(Hold::NeedsReview));
        assert_eq!(info[3].message, vgd_core::downloader::DlError::ReviewRequired.to_string());
        assert_ne!(info[1].message, info[3].message);
        assert!(info[1].message.contains("Telegram"));
        assert!(q.deferred_epoch(q.jobs[0].id).unwrap().is_some());
        assert_eq!(q.deferred_epoch(q.jobs[1].id), Some(None));
        for index in [0,1,3] {
            let id = q.jobs[index].id;
            q.resume(id);
            let j = q.job(id).unwrap();
            assert_eq!(j.state, State::Paused);
            assert_eq!(j.files, ["local-partial.fixture"]);
            let totals = j.batch.totals().unwrap();
            assert_eq!((totals.successful, totals.pending), (1, 1));
        }
        // A newly discovered profile-level hold overrides even an expired snapshot.
        std::fs::write(dir.join("telegram-gate.json"), b"{").unwrap();
        assert_eq!(jobs_of_in(&q, &dir)[2].stage, "wait");
        let mut again = vgd_core::queue::Queue::new(Settings::default(), queue_sink());
        restore_saved_in(&mut again, &saved, &dir);
        let id = again.jobs[2].id;
        assert!(again.review_required(id));
        assert!(!again.review_required(again.jobs[1].id));
        again.resume(id);
        assert_eq!(again.job(id).unwrap().state, State::Paused);
        assert!(!again.cancel(id));
        save_queue_to(&db, &again).unwrap();
        assert_eq!(load_saved_rows(&db).unwrap().len(), 3);
        drop(db);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn android_queue_recovery_keeps_manual_pause_after_reload() {
        let dir = queue_temp_dir("recovery");
        let db = vgd_core::db::Db::open_in(&dir).unwrap();
        let mut q = vgd_core::queue::Queue::new(Settings::default(), queue_sink());
        let user = q.add("https://manual.invalid".into(), JobOpts::default(), None, None);
        q.pause(user);
        q.add("https://active.invalid".into(), JobOpts::default(), None, None);
        save_queue_to(&db, &q).unwrap();
        let saved = load_saved_rows(&db).unwrap();
        let mut restored = vgd_core::queue::Queue::new(Settings::default(), queue_sink());
        restore_saved(&mut restored, &saved);
        assert!(!restored.recoverable(restored.jobs[0].id));
        assert!(restored.recoverable(restored.jobs[1].id));
        restored.remove(restored.jobs[1].id);
        restored.resume_system();
        restored.resume_system();
        assert_eq!(restored.jobs.len(), 1);
        assert_eq!(restored.jobs[0].state, State::Paused);
        drop(db);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn android_queue_sqlite_legacy_restore_duplicates_and_empty_no_resurrection() {
        let dir = queue_temp_dir("legacy");
        let legacy = dir.join("android_queue.json");
        std::fs::write(
            &legacy,
            r#"[
                {"url":"https://a","title":"A","opts":{"audio_only":true},"sub_url":"https://sub"},
                {"url":"https://a","title":"A2","opts":{},"sub_url":null,"thumb":"https://thumb"},
                {"url":"https://b","title":"B","opts":{},"sub_url":null}
            ]"#,
        )
        .unwrap();
        let db = vgd_core::db::Db::open_in(&dir).unwrap();
        let loaded = match load_queue_from(&db, &legacy) {
            QueueLoad::Loaded(saved) => saved,
            _ => panic!("legacy fixture must import"),
        };
        assert_eq!(loaded.len(), 3);
        assert_eq!(loaded[0].url, "https://a");
        assert_eq!(loaded[1].url, "https://a");
        assert_eq!(loaded[0].thumb, "");
        assert_eq!(loaded[1].thumb, "https://thumb");
        assert!(db.android_queue_initialized().unwrap());

        let mut q = vgd_core::queue::Queue::new(Settings::default(), queue_sink());
        assert_eq!(restore_saved(&mut q, &loaded), 3);
        assert!(q.jobs.iter().all(|j| j.state == State::Paused));
        assert_eq!(q.jobs[0].sub_url.as_deref(), Some("https://sub"));
        assert!(q.jobs[0].opts.audio_only);
        assert_eq!(q.jobs[1].title, "A2");
        assert_eq!(q.jobs[1].thumb, "https://thumb");
        assert_eq!(q.jobs.iter().filter(|j| j.url == "https://a").count(), 2);

        save_queue_to(&db, &q).unwrap();
        drop(db);
        let db = vgd_core::db::Db::open_in(&dir).unwrap();
        let reopened = match load_queue_from(&db, &legacy) {
            QueueLoad::Loaded(saved) => saved,
            _ => panic!("committed snapshot must load"),
        };
        assert_eq!(reopened.len(), 3);
        assert_eq!(reopened[0].url, "https://a");
        assert_eq!(reopened[1].url, "https://a");
        assert_eq!(reopened[2].url, "https://b");
        assert_eq!(
            reopened.iter().map(|s| s.title.as_str()).collect::<Vec<_>>(),
            ["A", "A2", "B"]
        );

        // Явно пустая очередь фиксируется и старый файл больше не воскрешает карточки.
        let empty = vgd_core::queue::Queue::new(Settings::default(), queue_sink());
        save_queue_to(&db, &empty).unwrap();
        drop(db);
        let db = vgd_core::db::Db::open_in(&dir).unwrap();
        assert!(matches!(load_queue_from(&db, &legacy), QueueLoad::Loaded(saved) if saved.is_empty()));
        drop(db);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn android_queue_corrupt_row_blocks_add_and_resume() {
        let dir = queue_temp_dir("corrupt-row");
        let db = vgd_core::db::Db::open_in(&dir).unwrap();
        let rows = [vgd_core::db::AndroidQueueRow {
            url: "https://old.invalid".into(),
            payload_json: "{".into(),
        }];
        vgd_core::db::replace_android_queue(&db, &rows).unwrap();
        let permission = load_queue_from(&db, &dir.join("legacy.json")).write_permission();
        let mut q = vgd_core::queue::Queue::new(Settings::default(), queue_sink());
        let id = q.add("https://new.invalid".into(), JobOpts::default(), None, None);
        assert!(save_queue_snapshot(&db, &q, &[], &permission).is_err());
        q.pause(id);
        assert!(save_queue_snapshot(&db, &q, &[id], &permission).is_err());
        drop(db);
        let db = vgd_core::db::Db::open_in(&dir).unwrap();
        let saved = vgd_core::db::load_android_queue(&db).unwrap().unwrap();
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].url, rows[0].url);
        assert_eq!(saved[0].payload_json, "{");
        drop(db);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn android_queue_sqlite_failed_load_does_not_mark_or_overwrite() {
        let dir = queue_temp_dir("failed");
        let legacy = dir.join("android_queue.json");
        std::fs::write(&legacy, "not json").unwrap();
        let db = vgd_core::db::Db::open_in(&dir).unwrap();
        match load_queue_from(&db, &legacy) {
            QueueLoad::Failed(message) => assert!(!message.is_empty()),
            _ => panic!("malformed legacy file must fail"),
        }
        assert!(!db.android_queue_initialized().unwrap());
        assert!(matches!(
            vgd_core::db::load_android_queue(&db),
            Ok(None)
        ));
        assert_eq!(std::fs::read_to_string(&legacy).unwrap(), "not json");

        // Исправленный файл импортируется при следующей попытке.
        std::fs::write(
            &legacy,
            r#"[{"url":"https://retry","title":"R","opts":{},"sub_url":null}]"#,
        )
        .unwrap();
        let retried = match load_queue_from(&db, &legacy) {
            QueueLoad::Loaded(saved) => saved,
            _ => panic!("fixed legacy file must import"),
        };
        assert_eq!(retried.len(), 1);
        assert_eq!(retried[0].url, "https://retry");
        assert!(db.android_queue_initialized().unwrap());
        drop(db);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn paths_for_android() {
        let p = to_paths(&ToolPaths {
            data_dir: "/data/user/0/x/files/vgd".into(),
            download_dir: "/storage/emulated/0/Download/Very Good Downloader".into(),
            python: "/lib/libpython.so".into(),
            ytdlp: "/nb/yt-dlp".into(),
            ffmpeg: "/lib/libffmpeg.so".into(),
            quickjs: "/lib/libqjs.so".into(),
            env: HashMap::from([("PYTHONHOME".into(), "/py/usr".into())]),
            min_free_gb: 1.0,
        });
        let yt = &p.tools[0].1;
        assert_eq!(yt.program, PathBuf::from("/lib/libpython.so"));
        assert_eq!(
            yt.prefix,
            [
                "/nb/yt-dlp",
                "--ffmpeg-location",
                "/lib/libffmpeg.so",
                "--js-runtimes",
                "quickjs:/lib/libqjs.so"
            ]
        );
        assert_eq!(p.env, [("PYTHONHOME".to_string(), "/py/usr".to_string())]);
    }
}

#[cfg(test)]
mod live_update {
    /// `VGD_UPDATE_URL=http://127.0.0.1:8767/releases cargo test -p vgd-android live_update -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn mock_download() {
        let found = super::update_check("0.5.0".into())
            .unwrap()
            .expect("нет обновления");
        println!("{} {} {}", found.version, found.size, found.sha256);
        struct P;
        impl super::UpdateProgress for P {
            fn on_progress(&self, d: u64, t: u64) -> bool {
                if d % (8 << 20) < 65536 {
                    println!("{d}/{t}");
                }
                true
            }
        }
        let dir = std::env::temp_dir().join("vgd-upd-test");
        let r = super::update_download(
            found,
            dir.to_string_lossy().into_owned(),
            std::sync::Arc::new(P),
        );
        println!("{r:?}");
        assert!(r.is_ok());
    }
}
