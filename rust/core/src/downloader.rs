//! Скачивание одной ссылки (видео, плейлист или канал) через yt-dlp.exe + доработка через ffmpeg.
//!
//! Порядок для каждого видео:
//! 1. `yt-dlp -j` — сведения о видео (без куки; с куки браузера — только если без них нельзя).
//! 2. Тема и папка канала считаются здесь и вписываются в сведения (`sort_topic`, `sort_channel`).
//! 3. `yt-dlp --load-info-json` — скачивание по шаблону `%(sort_topic)s/%(sort_channel)s/…`.
//! 4. Пересчёт fps, субтитры отдельным проходом, копия для монтажа (ffmpeg).
//! 5. Запись в `vgd.db` — только после всей обработки (иначе при повторе видео перекачается);
//!    старый `.ytdl_archive.txt` только однократно импортируется.

use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::appinfo::{command, data_dir, tool, vtuple};
use crate::media::{fmt_bytes, fmt_eta, probe};
use crate::net::{is_network_error, is_proxy_error};
use crate::settings::{edit_name, JobOpts, Settings};
use crate::sort::Sorter;
use crate::i18n::tr;
use crate::tr_format;

mod mix;
mod music_dl;
pub(crate) mod staged;
pub mod track_result;
pub mod preview;

pub const MIN_FREE_GB: f64 = 15.0;
const VIDEO_TMPL: &str = "%(title).150B [%(id)s].%(ext)s";
const ARCHIVE_NAME: &str = ".ytdl_archive.txt";

/// Попытка одного источника в каскаде замен (для карточки в очереди): журнал отказов
/// и успехов, который уже писал загрузчик, — в короткой форме, без секретов и ссылок.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CascadeAttempt {
    /// стабильный ключ источника: vk/yandex/ytmusic/soundcloud/audius/youtube/soulseek/trackers/deezer/hires
    pub source: String,
    /// "ok" | "failed" | "skipped"
    pub status: String,
    /// короткая причина (первая строка журнала), без секретов и ссылок с ключами
    pub reason: String,
}

#[derive(Clone, Debug, Default)]
pub struct Progress {
    /// "info", "video", "audio", "merge", "edit", "subs", "wait", "done"
    pub stage: String,
    pub title: String,
    pub percent: f32,
    pub speed: String,
    pub eta: String,
    /// "3/25" для плейлистов
    pub item: String,
    pub message: String,
    pub files: Vec<String>,
    /// важное для пользователя (например, «Spotify отдал только 100 треков») — показывается в очереди
    pub notice: String,
    /// превью видео / обложка трека (ссылка) — для карточки в очереди
    pub thumb: String,
    /// попытки источников каскада (музыка): карточка показывает цепочку «источник: причина»
    pub cascade: Vec<CascadeAttempt>,
}

#[derive(Debug)]
pub enum DlError {
    Cancelled(String),
    Failed(String),
    /// An ambiguous Telegram operation or unreadable local state blocks dispatch.
    ReviewRequired,
    /// A temporary upstream wait, not absence or cancellation.
    Deferred { retry_after: Option<u32> },
}

impl std::fmt::Display for DlError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DlError::Cancelled(m) if m.is_empty() => write!(f, "{}", tr("Отменено", "canceled")),
            DlError::Cancelled(m) | DlError::Failed(m) => write!(f, "{m}"),
            DlError::ReviewRequired => f.write_str(tr("Telegram: требуется проверка локального состояния. Запросы остановлены.", "Telegram: local state needs review. Requests stopped.")),
            DlError::Deferred { retry_after: Some(seconds) } => write!(f, "{}", tr_format!("Telegram: отложено, подождите {seconds} с", "Telegram: deferred, wait {seconds}s")),
            DlError::Deferred { retry_after: None } => write!(f, "{}", tr("Telegram: отложено, срок ожидания неизвестен", "Telegram: deferred, wait duration unknown")),
        }
    }
}

type R<T> = Result<T, DlError>;

fn fail<T>(msg: impl Into<String>) -> R<T> {
    Err(DlError::Failed(msg.into()))
}

/// Отмена из другого потока: флаг + принудительное завершение текущего yt-dlp/ffmpeg.
#[derive(Clone, Default)]
pub struct CancelHandle {
    flag: Arc<AtomicBool>,
    child: Arc<Mutex<Vec<u32>>>,
    http: Arc<Mutex<Vec<std::sync::Weak<ureq::Agent>>>>,
    // Shared only by forks of this one admitted attempt. Cancellation still
    // wins for the caller; retain a Telegram hold for queue pause/resume.
    #[cfg(feature = "p2p")]
    telegram_hold: Arc<Mutex<crate::telegram_dl::Hold>>,
}

impl CancelHandle {
    pub(crate) fn request_cancel(&self) {
        self.flag.store(true, Ordering::SeqCst);
    }

    pub fn cancel(&self) {
        self.request_cancel();
        for agent in std::mem::take(&mut *self.http.lock().unwrap()) {
            if let Some(agent) = agent.upgrade() {
                agent.as_ref().clone().shutdown();
            }
        }
        let pids = self.child.lock().unwrap().clone();
        for pid in pids {
            kill_tree(pid);
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.flag.load(Ordering::SeqCst)
    }

    #[cfg(feature = "p2p")]
    pub(crate) fn remember_telegram_hold(&self, hold: crate::telegram_dl::Hold) {
        let mut current = self.telegram_hold.lock().unwrap();
        *current = current.merge(hold);
    }

    #[cfg(feature = "p2p")]
    pub(crate) fn telegram_hold(&self) -> crate::telegram_dl::Hold {
        *self.telegram_hold.lock().unwrap()
    }
}

struct MusicStepState {
    deadline: Instant,
    cancel: CancelHandle,
}

thread_local! {
    static MUSIC_STEP: RefCell<Option<MusicStepState>> = const { RefCell::new(None) };
}

/// Shares a deadline with the synchronous HTTP and media calls made by one source attempt.
struct MusicStep(Option<MusicStepState>);

impl MusicStep {
    fn new(cancel: &CancelHandle, timeout: Duration) -> Self {
        Self::with_deadline(cancel, timeout, true)
    }

    fn independent(cancel: &CancelHandle, timeout: Duration) -> Self {
        Self::with_deadline(cancel, timeout, false)
    }

    fn with_deadline(cancel: &CancelHandle, timeout: Duration, inherit: bool) -> Self {
        let mut deadline = Instant::now() + timeout;
        MUSIC_STEP.with(|slot| {
            let mut slot = slot.borrow_mut();
            if let Some(outer) = slot.as_ref().filter(|_| inherit) {
                deadline = deadline.min(outer.deadline);
            }
            Self(slot.replace(MusicStepState {
                deadline,
                cancel: cancel.clone(),
            }))
        })
    }
}

impl Drop for MusicStep {
    fn drop(&mut self) {
        MUSIC_STEP.with(|slot| *slot.borrow_mut() = self.0.take());
    }
}

#[doc(hidden)]
pub fn music_step_remaining() -> Option<Duration> {
    MUSIC_STEP.with(|slot| {
        slot.borrow()
            .as_ref()
            .map(|step| step.deadline.saturating_duration_since(Instant::now()))
    })
}

#[doc(hidden)]
pub fn music_step_cancelled() -> bool {
    MUSIC_STEP.with(|slot| {
        slot.borrow()
            .as_ref()
            .is_some_and(|step| step.cancel.is_cancelled())
    })
}

pub(crate) fn register_music_http_agent(agent: ureq::Agent) -> Arc<ureq::Agent> {
    let agent = Arc::new(agent);
    MUSIC_STEP.with(|slot| {
        if let Some(step) = slot.borrow().as_ref() {
            let mut active = step.cancel.http.lock().unwrap();
            if step.cancel.is_cancelled() {
                agent.as_ref().clone().shutdown();
            } else {
                active.retain(|entry| entry.strong_count() > 0);
                active.push(Arc::downgrade(&agent));
            }
        }
    });
    agent
}

/// yt-dlp.exe — это распаковщик + процесс Python + ffmpeg; гасим всё дерево.
#[cfg(windows)]
pub(crate) fn kill_tree(pid: u32) {
    let Ok(mut taskkill) = command("taskkill")
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn() else { return };
    let deadline = Instant::now() + Duration::from_secs(2);
    while matches!(taskkill.try_wait(), Ok(None)) {
        if Instant::now() >= deadline {
            let _ = taskkill.kill();
            let _ = taskkill.wait();
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

/// Linux/Android: процесс запущен в своей группе (`appinfo::command`) — гасим всю группу.
#[cfg(unix)]
pub(crate) fn kill_tree(pid: u32) {
    // SAFETY: kill() только посылает сигнал; отрицательный pid — группа процессов.
    unsafe {
        libc::kill(-(pid as libc::pid_t), libc::SIGKILL);
        libc::kill(pid as libc::pid_t, libc::SIGKILL);
    }
}

pub type ProgressFn = Arc<dyn Fn(&Progress) + Send + Sync>;
pub type LogFn = Arc<dyn Fn(String) + Send + Sync>;

/// Один элемент ссылки (видео в плейлисте или само видео).
#[derive(Clone, Debug)]
struct Entry {
    url: String,
    id: String,
    /// "youtube" — как в архиве yt-dlp
    extractor: String,
}

/// One video-archive handle per job; no database lock is held between calls.
struct VideoArchiveCtx<'a> {
    db: &'a crate::db::Db,
    dir_key: Vec<u8>,
    failed: Cell<bool>,
}

struct Listing {
    title: String,
    id: String,
    is_playlist: bool,
    entries: Vec<Entry>,
    /// для одиночного видео сведения уже получены
    single_info: Option<Value>,
}

/// Результат вызова yt-dlp.
struct Run {
    ok: bool,
    stdout: String,
    errors: Vec<String>,
}

#[derive(Clone, Copy, Default)]
pub struct PlayerSources {
    pub telegram: bool,
    pub soulseek: bool,
    pub trackers: bool,
}

pub struct Downloader {
    player_sources: Option<PlayerSources>,
    s: Settings,
    on_progress: ProgressFn,
    log: LogFn,
    cancel: CancelHandle,
    p: Progress,
    errors: usize,
    results: Vec<String>,
    /// куки понадобились хотя бы раз — дальше по этой ссылке сразу с ними
    use_cookies: bool,
    /// куки браузера не читаются — больше не пробуем
    cookies_broken: bool,
    /// не больше стольких треков/видео из плейлиста (консоль: --limit)
    pub limit: Option<usize>,
    /// фрагмент, только звук, подписка
    pub opts: JobOpts,
    pub(crate) batch: Option<crate::queue::batch::Batch>,
    #[cfg(test)]
    pub(crate) music_fixture: Option<Arc<music_dl::MusicFixture>>,
    pub(crate) queued_subscription: Option<bool>,
    /// ссылка TikTok — предпочитаем H.264 (HEVC многие программы не открывают)
    tiktok: bool,
    /// ссылка, которую просили скачать (для «_откуда скачано.txt»)
    asked: String,
}

// A cascade can resolve a different service from the original playlist.
// Route --load-info-json by that service, not by the temporary CDN URL.
fn media_page(info: &Value) -> Option<&str> {
    ["webpage_url", "original_url"]
        .iter()
        .filter_map(|key| info.get(*key)?.as_str())
        .find(|url| url.starts_with("https://") || url.starts_with("http://"))
}

impl Downloader {
    pub fn set_player_sources(&mut self, sources: PlayerSources) {
        #[cfg(feature="p2p")]
        crate::p2p::block_on(crate::p2p::restrict_player(sources.soulseek, sources.trackers));
        self.player_sources = Some(sources);
    }

    fn source_allowed(&self, source:&str)->bool {
        let Some(policy)=self.player_sources else {return true};
        match source {
            "telegram"=>policy.telegram,
            "soulseek"=>policy.soulseek,
            "trackers"=>policy.trackers,
            _=>true,
        }
    }

    pub fn new(settings: Settings, on_progress: ProgressFn, log: LogFn) -> Self {
        Self {
            player_sources: None,
            s: settings,
            on_progress,
            log,
            cancel: CancelHandle::default(),
            p: Progress::default(),
            errors: 0,
            results: Vec::new(),
            use_cookies: false,
            cookies_broken: false,
            limit: None,
            opts: JobOpts::default(),
            batch: None,
            #[cfg(test)]
            music_fixture: None,
            queued_subscription: None,
            tiktok: false,
            asked: String::new(),
        }
    }

    pub fn cancel_handle(&self) -> CancelHandle {
        self.cancel.clone()
    }

    fn log(&self, m: impl Into<String>) {
        (self.log)(m.into());
    }

    fn emit(&self) {
        (self.on_progress)(&self.p);
    }

    fn check_cancel(&self) -> R<()> {
        if self.cancel.is_cancelled() {
            Err(DlError::Cancelled(String::new()))
        } else {
            Ok(())
        }
    }

    fn out(&self) -> PathBuf {
        PathBuf::from(&self.s.out_dir)
    }

    /// Явный тип запуска для CLI: ручная загрузка или проверка подписки.
    pub fn set_subscription_run(&mut self, subscription: bool) {
        self.queued_subscription = Some(subscription);
    }

    /// Сравнение URL — только для старых вызовов без явного типа запуска.
    fn subscription_run(&self) -> bool {
        self.opts.seed_only || self.queued_subscription.unwrap_or_else(|| {
            self.s.subscriptions.iter().any(|sub| sub.url == self.asked)
        })
    }

    /// Решение по архиву для одного видео: `true` — качаем, `false` — «уже скачано».
    /// Запись архива блокирует только когда файл записи ещё на диске и режим/разрешение
    /// задачи совпали с записанными. Устаревшие строки (файл удалён) собираются в `dead`
    /// для вычистки из архива; старые однословные строки блокируют как раньше.
    fn archive_allows(
        &self,
        e: &Entry,
        archive: Option<&VideoArchiveCtx<'_>>,
        dead: &mut Vec<i64>,
        sub_run: bool,
    ) -> bool {
        let key = archive_key(e);
        let Some(archive) = archive else {
            return true; // архив недоступен — не блокируем обычную загрузку
        };
        let entries = match crate::db::video_archive_entries(archive.db, &archive.dir_key, &key) {
            Ok(entries) => entries,
            Err(error) => {
                archive.failed.set(true);
                self.log_archive_db_error(error);
                return true; // без достоверной истории не пропускаем видео
            }
        };
        if entries.is_empty() {
            return true; // не скачано раньше — качаем
        }
        if self.opts.force_redownload {
            return true; // «скачивать заново»: историю игнорируем целиком
        }
        if sub_run {
            return false; // подписка: скачанное раньше не перекачиваем
        }
        let want_audio = self.opts.audio_only;
        // Целевое разрешение: у звука высоты нет (0), у видео — как просили (0 = без ограничения).
        let want_height: i64 = if want_audio {
            0
        } else {
            i64::from(self.s.max_height)
        };
        let mut live = false;
        for entry in entries {
            if entry.mode == crate::db::VIDEO_ARCHIVE_MODE_LEGACY {
                // Старая запись без уточнений — как раньше: блокирует.
                live = true;
                continue;
            }
            let p = crate::db::scope_file_path(&archive.dir_key, &entry.file_path);
            if !p.as_ref().is_some_and(|p| p.is_file()) {
                dead.push(entry.row_id);
                continue; // файла больше нет — запись мёртвая
            }
            // Другой режим (видео на диске, просят звук; или наоборот): файл
            // оставляем в архиве — он пригодится для другого режима.
            let is_audio = entry.mode == crate::db::VIDEO_ARCHIVE_MODE_AUDIO;
            if is_audio != want_audio {
                continue;
            }
            // Другое целевое разрешение: тот же файл не подходит.
            if !want_audio && entry.target_height != want_height {
                continue;
            }
            live = true;
        }
        if !live && !dead.is_empty() {
            self.log(tr_format!("«{}» значился в архиве, но файла на диске больше нет — скачаю заново.", "«{}» was in the archive, but the file is gone — downloading it again.",
                e.id
            ));
        }
        !live
    }

    fn log_archive_db_error(&self, error: impl std::fmt::Display) {
        self.log(tr_format!(
            "Ошибка архива SQLite: {}",
            "video archive SQLite error: {}",
            error
        ));
    }

    fn open_video_archive(&self, out_dir: &Path) -> Option<VideoArchiveCtx<'static>> {
        let db = match crate::db::Db::global() {
            Ok(db) => db,
            Err(error) => {
                self.log_archive_db_error(error);
                return None;
            }
        };
        let dir_key = match crate::db::dir_key(out_dir) {
            Ok(dir_key) => dir_key,
            Err(error) => {
                self.log_archive_db_error(error);
                return None;
            }
        };
        let ctx = VideoArchiveCtx {
            db,
            dir_key,
            failed: Cell::new(false),
        };
        let legacy_path = out_dir.join(ARCHIVE_NAME);
        if let Err(error) =
            crate::db::video_archive_migrate_legacy(ctx.db, &ctx.dir_key, &legacy_path)
        {
            ctx.failed.set(true);
            self.log_archive_db_error(error);
        }
        Some(ctx)
    }

    fn append_archive(
        &self,
        archive: Option<&VideoArchiveCtx<'_>>,
        key: &str,
        file_path: &[u8],
        mode: &str,
        target_height: i64,
    ) -> bool {
        if self.opts.is_variant() {
            return true; // фрагмент, отдельный звук и split_tracks архив не трогают
        }
        let Some(archive) = archive else {
            return false;
        };
        match crate::db::video_archive_insert(
            archive.db,
            &archive.dir_key,
            key,
            file_path,
            mode,
            target_height,
        ) {
            Ok(()) => true,
            Err(error) => {
                archive.failed.set(true);
                self.log_archive_db_error(error);
                false
            }
        }
    }

    fn append_archive_legacy(&self, archive: Option<&VideoArchiveCtx<'_>>, key: &str) -> bool {
        self.append_archive(
            archive,
            key,
            &[],
            crate::db::VIDEO_ARCHIVE_MODE_LEGACY,
            0,
        )
    }

    fn append_completed_video_archive(
        &self,
        archive: Option<&VideoArchiveCtx<'_>>,
        key: &str,
        results_mark: usize,
    ) -> bool {
        if self.opts.is_variant() {
            return true;
        }
        let file = if self.results.len() > results_mark {
            self.results
                .last()
                .and_then(|p| Path::new(p).strip_prefix(self.out()).ok())
                .map(|p| crate::db::encode_os(p.as_os_str()))
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        if file.is_empty() {
            // Итоговый путь неясен (ошибка доработки) — старая однословная запись.
            self.append_archive_legacy(archive, key)
        } else {
            self.append_archive(
                archive,
                key,
                &file,
                crate::db::VIDEO_ARCHIVE_MODE_VIDEO,
                i64::from(self.s.max_height),
            )
        }
    }

    fn rewrite_archive_without(&self, archive: Option<&VideoArchiveCtx<'_>>, dead: &[i64]) {
        if dead.is_empty() || self.opts.is_variant() {
            return;
        }
        let Some(archive) = archive else {
            return;
        };
        if let Err(error) = crate::db::video_archive_remove(archive.db, dead) {
            archive.failed.set(true);
            self.log_archive_db_error(error);
        }
    }

    // ---------- музыка: разрешение per-task настроек (CONTRACT.md, раздел 1) ----------

    /// Действующий музыкальный пресет: `opts.music_preset` → настройки
    /// (`custom_source_priority` означает пресет «свой»).
    fn music_preset(&self) -> crate::settings::MusicPreset {
        self.opts
            .music_preset
            .unwrap_or_else(|| self.s.effective_music_preset())
    }

    /// Действующий формат звука: `opts.music_file_format` → `Settings::audio_format`
    /// (легаси-поле `music_format` учитывается внутри).
    fn audio_format(&self) -> String {
        match self.opts.music_file_format {
            Some(f) => match f {
                crate::settings::MusicFileFormat::Auto => self.s.audio_format(),
                crate::settings::MusicFileFormat::Flac => "flac".into(),
                crate::settings::MusicFileFormat::Mp3 => "mp3".into(),
                crate::settings::MusicFileFormat::Opus => "opus".into(),
            },
            None => self.s.audio_format(),
        }
    }

    /// Что делать, если честный FLAC не найден. Дефолт пресета HiRes — `Skip`
    /// (никакого lossy), у остальных пресетов — значение настроек.
    fn no_flac_action(&self) -> crate::settings::NoFlacAction {
        self.opts
            .no_flac_action
            .unwrap_or(match self.music_preset() {
                crate::settings::MusicPreset::HiRes => crate::settings::NoFlacAction::Skip,
                _ => self.s.no_flac_action,
            })
    }

    /// Главный выключатель проверки звука и спектра: `opts.verify_audio` → `s.verify_audio`.
    fn verify_audio_on(&self) -> bool {
        self.opts.verify_audio.unwrap_or(self.s.verify_audio)
    }

    /// «фиты, ремиксы и каверы» разрешены: `opts.allow_variants` → `s.allow_variants`.
    fn allow_variants_on(&self) -> bool {
        self.opts.allow_variants.unwrap_or(self.s.allow_variants)
    }

    /// «оригинал без цензуры»: `opts.prefer_uncensored` → `s.prefer_uncensored`.
    fn prefer_uncensored_on(&self) -> bool {
        self.opts
            .prefer_uncensored
            .unwrap_or(self.s.prefer_uncensored)
    }

    /// Сверка трека по звуку с эталоном (fingerprint): `verify_audio` + старое `music_verify`.
    fn fingerprint_on(&self) -> bool {
        self.verify_audio_on() && self.s.music_verify
    }

    /// Спектральная проверка lossless (анти-фейк): `verify_audio` + старый `music_anti_fake_flac`.
    fn anti_fake_on(&self) -> bool {
        self.verify_audio_on() && self.s.music_anti_fake_flac
    }

    /// Структура папки этой задачи: `opts.music_folder_layout` → настройки.
    fn folder_layout(&self) -> crate::settings::MusicFolderLayout {
        self.opts
            .music_folder_layout
            .unwrap_or(self.s.music_folder_layout)
    }

    /// Сохранять ли тексты песен: `opts.lyrics_lrc` → `s.lyrics_lrc`, плюс старый флаг `lyrics`.
    fn lyrics_on(&self) -> bool {
        self.opts.lyrics_lrc.unwrap_or(self.s.lyrics_lrc) || self.s.lyrics
    }

    /// Тяжёлые FLAC-источники (P2P, hi-res, NetEase, IA, zvuk, bandcamp) участвуют
    /// только в lossless-формате. Пресет «средний» — lossy по определению: они
    /// исключаются, даже если формат «как есть».
    fn lossless_now(&self) -> bool {
        match self.music_preset() {
            crate::settings::MusicPreset::Medium => false,
            crate::settings::MusicPreset::HiRes => true,
            _ => matches!(self.audio_format().as_str(), "flac" | "best"),
        }
    }

    /// Яндекс на первом проходе lossless-пресетов (High/HiRes) отдаёт либо FLAC,
    /// либо источник пропускается. «Средний» и явный mp3/opus берут нативный поток.
    fn yandex_strict(&self) -> bool {
        match self.audio_format().as_str() {
            "flac" => true,
            "best" => matches!(
                self.music_preset(),
                crate::settings::MusicPreset::High | crate::settings::MusicPreset::HiRes
            ),
            _ => false,
        }
    }

    // ---------- основной запуск ----------

    /// Возвращает список итоговых файлов (оригиналы и копии для монтажа).
    pub(crate) fn completed_files(&self) -> Vec<String> { self.results.clone() }

    pub fn run(&mut self, url: &str) -> R<Vec<String>> {
        crate::net::with_job_proxy(
            self.opts.proxy_mode.unwrap_or(self.s.proxy_mode),
            self.s.effective_proxy_hosts(),
            &self.s.p2p_socks.clone(),
            || self.run_with_route(url),
        )
    }

    fn run_with_route(&mut self, url: &str) -> R<Vec<String>> {
        self.check_cancel()?;
        self.p = Progress {
            stage: "info".into(),
            title: url.into(),
            message: tr("Получаю информацию…", "getting info…").into(),
            ..Default::default()
        };
        self.emit();
        self.results.clear();
        self.errors = 0;
        self.use_cookies = false;
        self.cookies_broken = false;
        std::fs::create_dir_all(self.out())
            .map_err(|e| DlError::Failed(tr_format!("Не удалось создать папку: {e}", "couldn't create folder: {e}")))?;
        check_disk(&self.s.out_dir)?;
        self.asked = url.to_string();
        self.wait_proxy()?;
        self.tiktok = url.contains("tiktok.com");
        // Своя папка музыки на эту задачу (карточка «параметры»): общие настройки не меняются.
        if let Some(dir) = self.opts.music_out_dir.clone() {
            self.s.music_out_dir = dir;
        }
        // Magnet/раздача — напрямую в P2P-движок (ПК и Android), без yt-dlp.
        #[cfg(feature = "p2p")]
        if crate::p2p::is_magnet(url) || url.trim_start().starts_with("torrent:") {
            return self.run_p2p_torrent(url);
        }
        if use_music_route(url, self.opts.split_tracks) {
            return self.run_music(url);
        }

        let out_dir = self.out();
        let archive = self.open_video_archive(&out_dir);
        let listing = self.list(url)?;
        let n = listing.entries.len();
        // Подписочный прогон (`seed_only`, «vgd sync», GUI-подписки): старое не перекачиваем.
        let sub_run = self.subscription_run();
        let mut dead: Vec<i64> = Vec::new();
        let todo: Vec<(usize, Entry)> = listing
            .entries
            .iter()
            .cloned()
            .enumerate()
            // Фрагмент или «только звук» — это другой файл: качаем, даже если видео уже скачано.
            // Запись архива не блокирует, если файла с диска нет (сама запись тогда чистится)
            // или целевой режим/разрешение другие — это другой файл.
            .filter(|(_, e)| self.archive_allows(e, archive.as_ref(), &mut dead, sub_run))
            .collect();
        // Мёртвые записи (файлы удалены) — вычищаем из архива, чтобы они не копились.
        if !dead.is_empty() {
            self.rewrite_archive_without(archive.as_ref(), &dead);
        }
        // Первая проверка подписки: запоминаем всё, что уже есть, — дальше качаются только новые.
        if self.opts.seed_only {
            let mut seed_write_failed = false;
            for (_, e) in &todo {
                if !self.opts.is_variant()
                    && !self.append_archive_legacy(archive.as_ref(), &archive_key(e))
                {
                    seed_write_failed = true;
                }
            }
            let seed_requires_write = !todo.is_empty() && !self.opts.is_variant();
            let archive_failed = archive
                .as_ref()
                .map_or(true, |archive| archive.failed.get());
            if seed_requires_write && (seed_write_failed || archive_failed) {
                return fail(tr(
                    "Не удалось сохранить историю видео в архив SQLite.",
                    "couldn't save video history to the SQLite archive.",
                ));
            }
            let msg = if self.opts.is_variant() {
                tr_format!(
                    "Подписка «{}»: первая проверка завершена.",
                    "subscription «{}»: first check complete.",
                    listing.title
                )
            } else {
                tr_format!("Подписка «{}»: запомнил {} видео — дальше буду качать только новые.", "subscription «{}»: recorded {} videos — only new videos will download.",
                    listing.title,
                    todo.len()
                )
            };
            self.log(msg.clone());
            self.p = Progress {
                stage: "done".into(),
                percent: 100.0,
                message: msg,
                title: listing.title.clone(),
                ..Default::default()
            };
            self.emit();
            return Ok(Vec::new());
        }
        if listing.is_playlist {
            self.log(tr_format!("Плейлист «{}»: {n} видео{}", "playlist «{}»: {n} videos{}",
                listing.title,
                if n > todo.len() {
                    tr_format!(" (скачано раньше: {})", "(previously downloaded: {})", n - todo.len())
                } else {
                    String::new()
                }
            ));
        }

        let mut retry_403: Vec<(usize, Entry)> = Vec::new();
        let mut last_download: Option<Instant> = None;
        for (i, e) in &todo {
            self.check_cancel()?;
            let single = if listing.is_playlist {
                None
            } else {
                listing.single_info.clone()
            };
            match self.video_with_pauses(
                &listing,
                *i,
                n,
                e,
                single,
                archive.as_ref(),
                &mut last_download,
            ) {
                Ok(()) => {}
                Err(e @ (DlError::Deferred { .. } | DlError::ReviewRequired)) => return Err(e),
                Err(DlError::Cancelled(m)) => return Err(DlError::Cancelled(m)),
                Err(DlError::Failed(m)) => {
                    if m.contains("HTTP Error 403") {
                        self.log(tr_format!("YouTube временно отказал (403): {} — повторю в конце.", "YouTube temporarily blocked the request (403): {} — retrying at the end.",
                            e.id
                        ));
                        retry_403.push((*i, e.clone()));
                    } else {
                        self.error(&e.id, &m);
                        if !listing.is_playlist {
                            return fail(m);
                        }
                    }
                }
            }
        }

        // Повтор видео, на которых YouTube ответил 403: обычно через минуту всё проходит.
        if !retry_403.is_empty() {
            self.p.stage = "wait".into();
            self.p.message = tr_format!("Повтор после 403 ({} видео) через 30 с…", "retrying after 403 ({} videos) in 30 s…", retry_403.len());
            self.emit();
            self.log(self.p.message.clone());
            self.sleep(Duration::from_secs(30))?;
            for (i, e) in &retry_403 {
                self.check_cancel()?;
                match self.video_with_pauses(
                    &listing,
                    *i,
                    n,
                    e,
                    None,
                    archive.as_ref(),
                    &mut last_download,
                ) {
                    Ok(()) => {}
                    Err(e @ (DlError::Deferred { .. } | DlError::ReviewRequired)) => return Err(e),
                    Err(DlError::Cancelled(m)) => return Err(DlError::Cancelled(m)),
                    Err(DlError::Failed(m)) => {
                        self.error(&e.id, &m);
                        if !listing.is_playlist {
                            return fail(m);
                        }
                    }
                }
            }
        }

        remove_empty_dirs(&self.out().join(".parts"));
        if self.results.is_empty() && self.errors > 0 {
            return fail(tr("Ни одно видео не скачалось (подробности в журнале).", "no videos downloaded (see log for details)."));
        }
        let mut msg = if self.results.is_empty() {
            tr("Новых видео нет — всё уже скачано раньше.", "no new videos — everything was already downloaded.").to_string()
        } else {
            tr_format!("Готово: {} файл(ов)", "done: {} file(s)", self.results.len())
        };
        if self.errors > 0 {
            msg += &tr_format!(", ошибок: {} (см. журнал)", ", errors: {} (see log.)", self.errors);
        }
        self.log(if n > 1 {
            tr_format!("{msg} · видео в ссылке: {n}", "{msg} · videos in link: {n}")
        } else {
            msg.clone()
        });
        self.p = Progress {
            stage: "done".into(),
            percent: 100.0,
            files: self.results.clone(),
            message: msg,
            title: self.p.title.clone(),
            item: String::new(),
            ..Default::default()
        };
        self.emit();
        Ok(self.results.clone())
    }

    fn error(&mut self, id: &str, msg: &str) {
        self.errors += 1;
        let first = msg
            .lines()
            .next()
            .unwrap_or("")
            .chars()
            .take(300)
            .collect::<String>();
        self.log(tr_format!("Ошибка: {id}: {first}", "error: {id}: {first}"));
    }

    /// Пауза между видео, ожидание прокси и повтор, если прокси пропал посреди загрузки.
    fn video_with_pauses(
        &mut self,
        listing: &Listing,
        i: usize,
        n: usize,
        e: &Entry,
        single: Option<Value>,
        archive: Option<&VideoArchiveCtx<'_>>,
        last: &mut Option<Instant>,
    ) -> R<()> {
        let mut net_retries = 0;
        loop {
            if let Some(t) = *last {
                // 2–6 с между видео, как sleep_interval в Python-версии: меньше шансов получить 429/403.
                let pause = Duration::from_millis(2000 + rand_u64() % 4000);
                if let Some(rest) = pause.checked_sub(t.elapsed()) {
                    self.sleep(rest)?;
                }
            }
            self.wait_proxy()?;
            self.p.item = if listing.is_playlist {
                format!("{}/{}", i + 1, n)
            } else {
                String::new()
            };
            let r = self.video(listing, i, n, e, single.clone(), archive);
            *last = Some(Instant::now());
            match r {
                Err(DlError::Failed(m)) if is_proxy_error(&m) && self.proxy_down() => {
                    self.log(tr("Связь через VPN/прокси пропала — дождусь её и повторю это видео.", "VPN/proxy connection dropped — waiting to retry this video."));
                    continue;
                }
                // Переключили VPN / пропала сеть: ждём связь и продолжаем это же видео
                // (yt-dlp докачивает .part-файл с того места, где остановился).
                Err(DlError::Failed(m)) if is_network_error(&m) && net_retries < 30 => {
                    net_retries += 1;
                    self.log(tr_format!("Связь оборвалась ({}) — жду и продолжу это видео.", "connection lost ({}) — waiting to resume this video.",
                        first_line(&m)
                    ));
                    self.wait_online()?;
                    continue;
                }
                other => return other,
            }
        }
    }

    fn uses_proxy(&self, url: &str) -> bool {
        crate::net::should_use_proxy(
            &self.opts.proxy_mode.unwrap_or(self.s.proxy_mode),
            &self.s.effective_proxy_hosts(),
            url,
        )
    }

    fn job_proxy(&self) -> Option<crate::net::Proxy> {
        if !self.uses_proxy(&self.asked) {
            return None;
        }
        crate::net::proxy_endpoint(&self.s)
    }

    /// Прокси указан, но не отвечает.
    fn proxy_down(&self) -> bool {
        self.job_proxy().is_some_and(|p| !p.alive())
    }

    /// Если прокси/VPN не отвечает — понятное сообщение и пауза до его возвращения (с отменой).
    fn wait_proxy(&mut self) -> R<()> {
        let Some(proxy) = self.job_proxy() else {
            return Ok(());
        };
        if proxy.alive() {
            return Ok(());
        }
        let msg = tr_format!("{} — жду, пока он заработает (Отменить — остановить)…", "{} — waiting to reconnect, then resuming (cancel — stop waiting)…",
            proxy.describe()
        );
        self.log(tr_format!("Внимание: {}", "warning: {}", msg));
        let saved = (self.p.stage.clone(), self.p.message.clone());
        self.p.stage = "wait".into();
        self.p.message = msg;
        self.p.speed.clear();
        self.p.eta.clear();
        self.emit();
        loop {
            self.sleep(Duration::from_secs(3))?;
            if self.job_proxy().map_or(true, |p| p.alive()) {
                break;
            }
        }
        self.log(tr("VPN/прокси снова отвечает — продолжаю.", "VPN/proxy is responding again — resuming."));
        (self.p.stage, self.p.message) = saved;
        self.emit();
        Ok(())
    }

    /// Нет интернета (VPN переключается, сеть пропала) — ждём, пока появится, с отменой.
    fn wait_online(&mut self) -> R<()> {
        self.wait_proxy()?;
        if crate::net::online() {
            return self.sleep(Duration::from_secs(2));
        }
        let saved = (self.p.stage.clone(), self.p.message.clone());
        self.p.stage = "wait".into();
        self.p.message = tr("Нет связи (переключается VPN?) — жду и продолжу с того же места…", "no connection (VPN switching?) — waiting to resume where it stopped…").into();
        self.p.speed.clear();
        self.p.eta.clear();
        self.emit();
        self.log(tr_format!("Внимание: {}", "caution: {}", self.p.message));
        loop {
            self.sleep(Duration::from_secs(3))?;
            self.wait_proxy()?;
            if crate::net::online() {
                break;
            }
        }
        self.log(tr("Связь вернулась — продолжаю.", "connection restored — resuming."));
        (self.p.stage, self.p.message) = saved;
        self.emit();
        Ok(())
    }

    fn sleep(&self, d: Duration) -> R<()> {
        let end = Instant::now() + d;
        while Instant::now() < end {
            self.check_cancel()?;
            std::thread::sleep(Duration::from_millis(200).min(end - Instant::now()));
        }
        self.check_cancel()
    }

    // ---------- список видео ----------

    fn list(&mut self, url: &str) -> R<Listing> {
        let mut args: Vec<String> = vec!["-J".into(), "--flat-playlist".into()];
        // «Микс» YouTube (list=RD…) бесконечный — из такой ссылки берём только само видео.
        let mix = url.contains("list=RD") || url.contains("start_radio=");
        if !self.s.playlist || mix {
            args.push("--no-playlist".into());
        }
        args.extend(self.format_args());
        let info = self.json_with_login_retry(&args, url)?;
        let mut entries = Vec::new();
        let kind = info.get("_type").and_then(Value::as_str).unwrap_or("video");
        if kind == "playlist" || kind == "multi_video" {
            self.collect_entries(&info, &mut entries, 0)?;
            let title = str_of(&info, &["title", "id"]);
            return Ok(Listing {
                title,
                id: str_of(&info, &["id"]),
                is_playlist: true,
                entries,
                single_info: None,
            });
        }
        let e = Entry {
            url: str_of(&info, &["webpage_url", "original_url"]).if_empty(url),
            id: str_of(&info, &["id"]),
            extractor: str_of(&info, &["extractor_key", "ie_key"]).to_lowercase(),
        };
        Ok(Listing {
            title: String::new(),
            id: String::new(),
            is_playlist: false,
            entries: vec![e],
            single_info: Some(info),
        })
    }

    fn collect_entries(&mut self, info: &Value, out: &mut Vec<Entry>, depth: usize) -> R<()> {
        let Some(list) = info.get("entries").and_then(Value::as_array) else {
            return Ok(());
        };
        for e in list.iter().filter(|e| e.is_object()) {
            let ie = str_of(e, &["ie_key", "extractor_key"]);
            let url = str_of(e, &["url", "webpage_url"]);
            let nested = e.get("_type").and_then(Value::as_str) == Some("playlist")
                || ie.ends_with("Tab")
                || ie.contains("Playlist");
            if nested {
                // Канал целиком: вкладки «Видео», «Shorts», «Трансляции» — это вложенные плейлисты.
                if depth < 2 {
                    let sub = if e.get("entries").is_some() {
                        e.clone()
                    } else {
                        self.check_cancel()?;
                        let args = vec!["-J".to_string(), "--flat-playlist".to_string()];
                        match self.json_with_login_retry(&args, &url) {
                            Ok(v) => v,
                            Err(DlError::Failed(m)) => {
                                self.log(tr_format!("Предупреждение: пропускаю {url}: {}", "warning: skipping {url}: {}",
                                    first_line(&m)
                                ));
                                continue;
                            }
                            Err(c) => return Err(c),
                        }
                    };
                    self.collect_entries(&sub, out, depth + 1)?;
                }
                continue;
            }
            let id = str_of(e, &["id"]);
            if id.is_empty() && url.is_empty() {
                continue;
            }
            let extractor = if ie.is_empty() {
                "youtube".into()
            } else {
                ie.to_lowercase()
            };
            let url = if url.is_empty() {
                format!("https://www.youtube.com/watch?v={id}")
            } else {
                url
            };
            if !out.iter().any(|x: &Entry| x.id == id && !id.is_empty()) {
                out.push(Entry { url, id, extractor });
            }
        }
        Ok(())
    }

    // ---------- одно видео ----------

    fn video(
        &mut self,
        listing: &Listing,
        i: usize,
        n: usize,
        e: &Entry,
        single: Option<Value>,
        archive: Option<&VideoArchiveCtx<'_>>,
    ) -> R<()> {
        let results_mark = self.results.len();
        self.p.stage = "info".into();
        self.p.percent = 0.0;
        self.p.speed.clear();
        self.p.eta.clear();
        self.p.message = tr_format!("Получаю сведения о видео {}…", "getting info for video {}…", e.id);
        self.emit();
        let mut info = match single {
            Some(v) => v,
            None => {
                let mut args = vec!["-j".to_string(), "--no-playlist".to_string()];
                args.extend(self.format_args());
                self.json_with_login_retry(&args, &e.url)?
            }
        };
        let title = str_of(&info, &["title"]);
        self.p.title = title.clone();
        self.p.thumb = thumb_of(&info);
        // Подписка «не старше N дней»: старое пропускаем и запоминаем, чтобы не проверять снова.
        if self.opts.max_age_days > 0 {
            if let Some(age) = upload_age_days(&str_of(&info, &["upload_date"])) {
                if age > self.opts.max_age_days as i64 {
                    self.log(tr_format!("Пропускаю (старше {} дн.): {title}", "skipping (older than {} d.): {title}",
                        self.opts.max_age_days
                    ));
                    let _ = self.append_archive_legacy(archive, &archive_key_info(&info, e));
                    return Ok(());
                }
            }
        }
        if self.opts.split_tracks {
            return self.mix_tracks(&info, e);
        }
        if listing.is_playlist {
            // Для сортировки (название плейлиста ×4) и шаблона без сортировки.
            info["playlist_title"] = Value::String(listing.title.clone());
            info["playlist"] = Value::String(listing.title.clone());
            info["playlist_id"] = Value::String(listing.id.clone());
            info["playlist_index"] = Value::from(i + 1);
            info["n_entries"] = Value::from(n);
        }
        let tmpl = if self.s.sort {
            let (topic, chan) = Sorter::new(self.out()).target_dir(&info);
            info["sort_topic"] = Value::String(topic);
            info["sort_channel"] = Value::String(chan);
            format!("%(sort_topic)s/%(sort_channel)s/{VIDEO_TMPL}")
        } else if listing.is_playlist && self.s.playlist {
            format!("%(playlist_title,playlist_id)s/%(playlist_index)03d - {VIDEO_TMPL}")
        } else {
            VIDEO_TMPL.to_string()
        };
        // Фрагмент — своё имя файла, чтобы не затереть полное видео.
        let tmpl = if self.opts.has_section() {
            let tag = tr_format!(" (фрагмент {}–{})", "(clip {}–{})",
                self.opts.from.trim(),
                self.opts.to.trim()
            )
            .replace(':', "-")
            .replace(['/', '\\', '%'], "_");
            tmpl.replace(".%(ext)s", &format!("{tag}.%(ext)s"))
        } else {
            tmpl
        };

        // id видео — в тег «комментарий» файла (yt-dlp пишет поля meta_* при --embed-metadata):
        // по нему «разложить папку» узнаёт видео, раз в имени файла id больше нет.
        let vid = str_of(&info, &["id"]);
        if !vid.is_empty() {
            info["meta_comment"] = Value::String(crate::media::id_comment(
                &vid,
                &str_of(&info, &["webpage_url", "original_url"]),
            ));
        }

        let parts = self.out().join(".parts");
        crate::appinfo::hidden_dir(&parts);
        let json_path = parts.join(format!(
            "{}.vgd.info.json",
            if e.id.is_empty() { "video" } else { &e.id }
        ));
        std::fs::write(&json_path, serde_json::to_vec(&info).unwrap_or_default())
            .map_err(|err| DlError::Failed(tr_format!("Не удалось записать временный файл: {err}", "couldn't write the temporary file: {err}")))?;
        let result = self.download(&json_path, &tmpl, &info);
        let path = match result {
            // Скачивается под именем с [id] (оно уникально — докачка и повтор не путают видео),
            // а готовый файл получает чистое имя: id остаётся в теге самого файла.
            Ok(p) => strip_id_from_names(&p, &str_of(&info, &["id"])),
            Err(err) => {
                let _ = std::fs::remove_file(&json_path);
                return Err(err);
            }
        };
        // Видео уже скачано: ошибки доработки не отменяют его (как в Python-версии).
        match self.finish_video(&info, &json_path, &path) {
            Ok(()) => {}
            Err(e @ (DlError::Deferred { .. } | DlError::ReviewRequired)) => {
                let _ = std::fs::remove_file(&json_path);
                return Err(e);
            }
            Err(DlError::Cancelled(m)) => {
                let _ = std::fs::remove_file(&json_path);
                return Err(DlError::Cancelled(m));
            }
            Err(DlError::Failed(m)) => {
                let name = path
                    .file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                self.errors += 1;
                self.log(tr_format!("Ошибка: обработка {name}: {}", "error: processing {name}: {}", first_line(&m)));
            }
        }
        let _ = std::fs::remove_file(&json_path);
        if !self.opts.is_variant() {
            // При повторе можно проверить, что файл ещё на диске и режим/разрешение совпали.
            let key = archive_key_info(&info, e);
            let _ = self.append_completed_video_archive(archive, &key, results_mark);
        }
        Ok(())
    }

    /// Скачивает по готовым сведениям. Возвращает путь к итоговому файлу.
    fn download(&mut self, json_path: &Path, tmpl: &str, info: &Value) -> R<PathBuf> {
        let out = self.out();
        let mut args: Vec<String> = vec![
            "--load-info-json".into(), json_path.to_string_lossy().into_owned(),
            "--merge-output-format".into(), "mkv".into(),
            "-P".into(), format!("home:{}", out.display()),
            "-P".into(), format!("temp:{}", out.join(".parts").display()),
            "-o".into(), tmpl.into(),
            "--windows-filenames".into(), "--continue".into(),
            "--retries".into(), "20".into(), "--fragment-retries".into(), "50".into(),
            // Обрывы через VPN (SSL UNEXPECTED_EOF): пауза перед повтором растёт 1→2→4…20 с, а не сразу.
            "--retry-sleep".into(), "http:exp=1:20".into(), "--retry-sleep".into(), "fragment:exp=1:20".into(),
            "--concurrent-fragments".into(), "4".into(),
            "--newline".into(), "--progress".into(),
            "--progress-template".into(),
            "download:VGDP|%(progress.status)s|%(progress.downloaded_bytes)s|%(progress.total_bytes)s|%(progress.total_bytes_estimate)s|%(progress.speed)s|%(progress.eta)s|%(info.vcodec)s|%(info.format_note)s|%(info.format_id)s".into(),
            "--print".into(), "after_move:VGDF|%(filepath)s".into(),
            "--embed-metadata".into(),
        ];
        args.extend(self.format_args());
        if self.opts.audio_only {
            args.push("-x".into());
            match self.audio_format().as_str() {
                "mp3" => args
                    .extend(["--audio-format", "mp3", "--audio-quality", "320K"].map(String::from)),
                "m4a" => {
                    args.extend(["--audio-format", "m4a", "--audio-quality", "0"].map(String::from))
                }
                "opus" => args.extend(["--audio-format", "opus"].map(String::from)),
                "flac" if crate::media::info_has_lossless_audio(info) => {
                    args.extend(["--audio-format", "flac"].map(String::from));
                }
                "flac" => {} // lossy остаётся в исходном контейнере, как в режиме best
                _ => {}
            }
            args.push("--embed-thumbnail".into());
        }
        if self.opts.has_section() {
            // Точный рез по времени (ffmpeg перекодирует края фрагмента).
            args.extend([
                "--download-sections".into(),
                self.opts.section(),
                "--force-keyframes-at-cuts".into(),
            ]);
        }
        if self.s.sponsorblock {
            args.extend([
                "--sponsorblock-remove".into(),
                "sponsor,selfpromo,interaction".into(),
            ]);
        }
        if self.s.split_chapters && !self.opts.has_section() {
            // Главы — отдельными файлами в папке «<видео> — главы» рядом с полным видео.
            let dir = tmpl
                .rsplit_once('/')
                .map(|(d, _)| format!("{d}/"))
                .unwrap_or_default();
            args.extend([
                "--split-chapters".into(),
                "-o".into(),
                format!("chapter:{dir}%(title).100B [%(id)s] — главы/%(section_number)02d - %(section_title).100B.%(ext)s"),
            ]);
        }
        if self.s.thumbnail {
            args.extend([
                "--write-thumbnail".into(),
                "--convert-thumbnails".into(),
                "jpg".into(),
            ]);
        }
        if self.use_cookies {
            args.extend(self.cookie_args());
        }
        // «скачивать заново»: yt-dlp не должен останавливаться на готовом файле.
        if self.opts.force_redownload {
            args.push("--force-overwrites".into());
        }
        self.p.stage = "video".into();
        self.p.message = tr("Начинаю загрузку…", "starting download…").into();
        self.emit();
        let mut final_path: Option<String> = None;
        let mut finished = 0;
        let r = self.ytdlp(&args, media_page(info), |me, line| {
            if let Some(rest) = line.strip_prefix("VGDF|") {
                final_path = Some(rest.trim().to_string());
            } else if let Some(rest) = line.strip_prefix("VGDP|") {
                me.on_progress_line(rest, info, &mut finished);
            }
        })?;
        if !r.ok {
            return fail(
                r.errors
                    .last()
                    .cloned()
                    .unwrap_or_else(|| tr("yt-dlp завершился с ошибкой", "yt-dlp exited with an error").into()),
            );
        }
        match final_path {
            Some(p) if Path::new(&p).exists() => Ok(PathBuf::from(p)),
            Some(p) => fail(tr_format!("Файл не найден после загрузки: {p}", "file not found after download: {p}")),
            None => fail(
                r.errors
                    .last()
                    .cloned()
                    .unwrap_or_else(|| tr("yt-dlp не сообщил, куда сохранил файл", "yt-dlp didn't report the output path, so the file couldn't be located").into()),
            ),
        }
    }

    fn on_progress_line(&mut self, rest: &str, info: &Value, finished: &mut usize) {
        let f: Vec<&str> = rest.split('|').collect();
        let get = |i: usize| f.get(i).copied().unwrap_or("NA");
        let num = |i: usize| get(i).parse::<f64>().ok();
        let status = get(0);
        let kind = if get(6) == "none" { "audio" } else { "video" };
        match status {
            "downloading" => {
                let total = num(2).or(num(3)).unwrap_or(0.0);
                let done = num(1).unwrap_or(0.0);
                self.p.stage = kind.into();
                self.p.percent = if total > 0.0 {
                    (done / total * 100.0).min(100.0) as f32
                } else {
                    0.0
                };
                self.p.speed = num(4)
                    .map(|s| tr_format!("{}/с", "{}/s", fmt_bytes(s)))
                    .unwrap_or_default();
                self.p.eta = num(5).map(fmt_eta).unwrap_or_default();
                let note = if get(7) != "NA" { get(7) } else { get(8) };
                self.p.message = format!(
                    "{} {} · {}",
                    if kind == "audio" {
                        tr("Звук", "audio")
                    } else {
                        tr("Видео", "video")
                    },
                    note,
                    fmt_bytes(total)
                );
                let _ = info;
                self.emit();
            }
            "finished" => {
                *finished += 1;
                self.p.percent = 100.0;
                self.p.speed.clear();
                self.p.eta.clear();
                // После видео и звука yt-dlp склеивает их — следующая строка прогресса это перекроет.
                self.p.stage = "merge".into();
                self.p.message = tr("Склеиваю видео и звук…", "merging video and audio…").into();
                self.emit();
            }
            _ => {}
        }
    }

    /// Сразу после скачивания: пересчёт fps, субтитры, копия для монтажа.
    fn finish_video(&mut self, info: &Value, json_path: &Path, path: &Path) -> R<()> {
        let validate = |p: &Path| -> R<()> {
            if !std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() > 0) {
                return fail(tr_format!("нет готового файла: {}", "missing output file: {}", p.display()));
            }
            Ok(())
        };
        validate(path)?;
        let desc = describe(info);
        self.log(if desc.is_empty() {
            tr_format!("Скачано: {}", "downloaded: {}", path.display())
        } else {
            tr_format!("Скачано: {}  [{desc}]", "downloaded: {}  [{desc}]", path.display())
        });
        let mut path = path.to_path_buf();
        if self.opts.audio_only {
            self.results.push(path.to_string_lossy().into_owned());
            self.note_video_source(info, &path);
            return check_disk(&self.s.out_dir);
        }
        let mut edit = self.s.edit.clone();
        let fps = probe(&path).fps;
        let max = self.s.max_fps as f64;
        let too_fast = max > 0.0 && fps > max + 0.01;
        // «Вместо оригинала»: один проход ffmpeg — сразу нужный формат (и fps), MKV не остаётся.
        let replace = self.s.edit_replace && edit != "none";
        if replace {
            let ext = if edit == "prores" { "mov" } else { "mp4" };
            let new = path.with_extension(ext);
            let label = if too_fast {
                format!("{} -> {} fps", edit_name(&edit), self.s.max_fps)
            } else {
                String::new()
            };
            match self.make_edit_copy(
                &path,
                info,
                &edit,
                too_fast.then_some(self.s.max_fps),
                Some(new),
                &label,
            ) {
                Ok(published) => path = published,
                Err(e @ (DlError::Deferred { .. } | DlError::ReviewRequired)) => return Err(e),
                Err(DlError::Cancelled(m)) => return Err(DlError::Cancelled(m)),
                Err(DlError::Failed(m)) => {
                    self.errors += 1;
                    self.log(tr_format!("Ошибка: перекодирование, оставил оригинал: {}", "error: re-encoding failed, original kept: {}",
                        first_line(&m)
                    ));
                }
            }
            edit = "none".into();
        } else if too_fast {
            // Формата с нужной частотой на YouTube не было — пересчитываем. Результат сразу
            // H.264 MP4 (открывается в AE), поэтому отдельная H.264-копия уже не нужна.
            // Если MP4 уже есть (прошлый запуск прервался), перезаписываем — имя уже проверено на чужие файлы.
            let new = path.with_extension("mp4");
            // Pinterest, VK и др. отдают сразу MP4: ffmpeg не может писать в свой же входной файл —
            // сначала во временный, потом подменяем.
            let label = format!("{} -> {} fps", trim_float(fps), self.s.max_fps);
            match self.make_edit_copy(
                &path,
                info,
                "h264",
                Some(self.s.max_fps),
                Some(new),
                &label,
            ) {
                Ok(published) => {
                    path = published;
                    if edit == "h264" {
                        edit = "none".into();
                    }
                }
                Err(e @ (DlError::Deferred { .. } | DlError::ReviewRequired)) => return Err(e),
                Err(DlError::Cancelled(m)) => return Err(DlError::Cancelled(m)),
                // Не вышло пересчитать — оставляем оригинал, видео не теряем.
                Err(DlError::Failed(m)) => {
                    self.errors += 1;
                    self.log(tr_format!("Ошибка: пересчёт fps: {}", "error: frame rate conversion: {}", first_line(&m)));
                }
            }
        }
        validate(&path)?;
        self.results.push(path.to_string_lossy().into_owned());
        self.note_video_source(info, &path);
        if self.s.subs {
            self.download_subs(info, json_path, &path)?;
        }
        if edit != "none" {
            let copy = self.make_edit_copy(&path, info, &edit, None, None, "")?;
            self.results.push(copy.to_string_lossy().into_owned());
        }
        check_disk(&self.s.out_dir)
    }

    fn note_video_source(&self, info: &Value, path: &Path) {
        if self.s.source_log {
            let site = str_of(info, &["extractor_key", "extractor"]).if_empty(tr("сайт", "source site"));
            note_source(
                path,
                &site,
                &str_of(info, &["webpage_url", "original_url"]),
                &self.asked,
            );
        }
    }

    // ---------- субтитры ----------

    /// Какие дорожки просить. Автоперевод (например, ru из английских автосубтитров) YouTube
    /// чаще всего режет ошибкой 429 — поэтому из автосубтитров берём только язык оригинала (`xx-orig`).
    fn pick_subs(&self, info: &Value) -> Vec<String> {
        let manual: Vec<String> = keys(info.get("subtitles"));
        let auto: Vec<String> = keys(info.get("automatic_captions"));
        let mut out = Vec::new();
        for lang in self.s.sub_lang_list() {
            let m: Vec<&String> = manual
                .iter()
                .filter(|k| *k == &lang || k.starts_with(&format!("{lang}-")))
                .collect();
            if !m.is_empty() {
                out.extend(m.into_iter().cloned());
            } else if self.s.auto_subs {
                let orig = format!("{lang}-orig");
                if auto.contains(&orig) {
                    out.push(orig);
                }
            }
        }
        out.dedup();
        out
    }

    fn download_subs(&mut self, info: &Value, json_path: &Path, video: &Path) -> R<()> {
        let langs = self.pick_subs(info);
        if langs.is_empty() {
            self.log(tr_format!("Субтитры: нет дорожек {} (автоперевод не берём).", "subtitles: no {} tracks (auto-translated subtitles are skipped).",
                self.s.sub_langs
            ));
            return Ok(());
        }
        let dir = video.parent().unwrap_or(Path::new(".")).to_path_buf();
        let stem = video
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.p.stage = "subs".into();
        self.p.percent = 0.0;
        self.p.speed.clear();
        self.p.eta.clear();
        self.p.message = tr("Субтитры…", "subtitles…").into();
        self.emit();
        let before = sub_files(&dir, &stem, "srt");
        let mut args: Vec<String> = vec![
            "--load-info-json".into(),
            json_path.to_string_lossy().into_owned(),
            "--skip-download".into(),
            "--write-subs".into(),
            "--sub-langs".into(),
            langs.join(","),
            "--sleep-subtitles".into(),
            "2".into(),
            "-P".into(),
            format!("home:{}", dir.display()),
            "-o".into(),
            format!("{}.%(ext)s", stem.replace('%', "%%")),
            "--ignore-errors".into(),
        ];
        if self.s.auto_subs {
            args.push("--write-auto-subs".into());
        }
        if self.use_cookies {
            args.extend(self.cookie_args());
        }
        let r = self.ytdlp(&args, media_page(info), |_, _| {})?;
        for e in &r.errors {
            if e.contains("429") {
                self.log(tr("Субтитры: YouTube временно ограничил запросы (429), видео сохранено.", "subtitles: YouTube temporarily rate-limited requests (429), video saved."));
                break;
            }
        }
        // С --skip-download конвертер yt-dlp не запускается — переводим .vtt в .srt сами.
        for vtt in sub_files(&dir, &stem, "vtt") {
            let srt = vtt.with_extension("srt");
            let ok = command(tool("ffmpeg"))
                .args(["-v", "error", "-nostdin", "-y", "-i"])
                .arg(&vtt)
                .arg(&srt)
                .output()
                .is_ok_and(|o| o.status.success());
            if ok && srt.exists() {
                let _ = std::fs::remove_file(&vtt);
            }
        }
        // «название.ru-orig.srt» → «название.ru.srt»
        for srt in sub_files(&dir, &stem, "srt") {
            let name = srt.file_name().unwrap().to_string_lossy().into_owned();
            if let Some(base) = name.strip_suffix("-orig.srt") {
                let dst = dir.join(format!("{base}.srt"));
                if !dst.exists() {
                    let _ = std::fs::rename(&srt, &dst);
                }
            }
        }
        let after = sub_files(&dir, &stem, "srt");
        let mut got: Vec<String> = after
            .iter()
            .filter(|f| !before.contains(f))
            .filter_map(|f| f.file_name())
            .map(|n| {
                let n = n.to_string_lossy();
                n[stem.len() + 1..n.len() - 4].to_string()
            })
            .collect();
        got.sort();
        if got.is_empty() {
            self.log(tr("Субтитры: не скачались (YouTube мог временно ограничить запросы; видео сохранено).", "subtitles: download failed (YouTube may have rate-limited requests; video saved)."));
        } else {
            self.log(tr_format!("Субтитры: {}", "subtitles: {}", got.join(", ")));
        }
        Ok(())
    }

    // ---------- копия для монтажа ----------

    fn make_edit_copy(
        &mut self,
        src: &Path,
        info: &Value,
        fmt: &str,
        fps: Option<u32>,
        dst: Option<PathBuf>,
        label: &str,
    ) -> R<PathBuf> {
        let m = probe(src);
        let mut vf: Vec<String> = Vec::new();
        if let Some(f) = fps {
            vf.push(format!("fps={f}"));
        }
        if m.hdr {
            // HDR (PQ/HLG, BT.2020) → SDR BT.709, иначе в AE/Premiere будут блёклые цвета.
            vf.push("zscale=t=linear:npl=100,format=gbrpf32le,zscale=p=bt709,tonemap=tonemap=hable:desat=0,zscale=t=bt709:m=bt709:r=tv".into());
        }
        let stem = src
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let replace = dst.is_some();
        let (dst, codec, acodec): (PathBuf, Vec<&str>, Vec<&str>) = if fmt == "prores" {
            vf.push("format=yuv422p10le".into());
            (
                dst.unwrap_or_else(|| src.with_file_name(format!("{stem}_edit.mov"))),
                vec!["-c:v", "prores_ks", "-profile:v", "3", "-vendor", "apl0"],
                vec!["-c:a", "pcm_s16le"],
            )
        } else {
            vf.push("format=yuv420p".into());
            (
                dst.unwrap_or_else(|| src.with_file_name(format!("{stem}_edit.mp4"))),
                vec![
                    "-c:v",
                    "libx264",
                    "-preset",
                    "medium",
                    "-crf",
                    "16",
                    "-profile:v",
                    "high",
                    "-movflags",
                    "+faststart",
                ],
                vec!["-c:a", "aac", "-b:a", "320k"],
            )
        };
        let output = staged::Staged::new(&dst).map_err(|e| DlError::Failed(e.to_string()))?;
        let mut args: Vec<String> = vec![
            "-hide_banner".into(),
            "-nostdin".into(),
            "-y".into(),
            "-i".into(),
            src.to_string_lossy().into_owned(),
            "-map".into(),
            "0:v:0".into(),
        ];
        if m.has_audio {
            args.extend(["-map".into(), "0:a:0".into()]);
        }
        args.extend(["-vf".into(), vf.join(",")]);
        args.extend(codec.iter().map(|s| s.to_string()));
        // Постоянная частота кадров — AE и Premiere не любят VFR.
        args.extend(
            [
                "-fps_mode",
                "cfr",
                "-color_primaries",
                "bt709",
                "-color_trc",
                "bt709",
                "-colorspace",
                "bt709",
            ]
            .map(String::from),
        );
        if m.has_audio {
            args.extend(acodec.iter().map(|s| s.to_string()));
            args.extend(["-ar".into(), "48000".into()]);
        }
        args.extend([
            "-progress".into(),
            "pipe:1".into(),
            "-nostats".into(),
            output.0.to_string_lossy().into_owned(),
        ]);

        let label = format!(
            "{}{}",
            if label.is_empty() {
                edit_name(fmt)
            } else {
                label
            },
            if m.hdr { " (HDR→SDR)" } else { "" }
        );
        self.p.stage = "edit".into();
        self.p.percent = 0.0;
        self.p.speed.clear();
        self.p.eta.clear();
        self.p.title = str_of(info, &["title"]).if_empty(&stem);
        self.p.message = tr_format!("Перекодирую: {label}", "encoding: {label}");
        self.emit();
        self.log(tr_format!("Перекодирую: {} ({label})", "encoding: {} ({label})",
            dst.file_name().unwrap_or_default().to_string_lossy()
        ));

        let duration = m.duration;
        let mut speed = String::new();
        let mut tail: Vec<String> = Vec::new();
        let (ok, _) = self.spawn_lines(tool("ffmpeg"), &args, true, |me, line, _is_err| {
            let (key, val) = match line.split_once('=') {
                Some((k, v)) if !k.contains(' ') => (k.trim(), v.trim()),
                _ => {
                    tail.push(line.to_string());
                    if tail.len() > 30 {
                        tail.remove(0);
                    }
                    return;
                }
            };
            if key == "speed" {
                speed = val.to_string();
            } else if key == "out_time_us" && duration > 0.0 {
                if let Ok(us) = val.parse::<f64>() {
                    let done = us / 1e6;
                    let sp: f64 = speed.trim_end_matches('x').trim().parse().unwrap_or(0.0);
                    me.p.percent = (done / duration * 100.0).clamp(0.0, 100.0) as f32;
                    me.p.speed = if speed == "N/A" {
                        String::new()
                    } else {
                        speed.clone()
                    };
                    me.p.eta = if sp > 0.0 {
                        fmt_eta((duration - done) / sp)
                    } else {
                        String::new()
                    };
                    me.emit();
                }
            }
        })?;
        self.check_cancel()?;
        if !ok {
            let err = tail.join("\n");
            let start = err.len().saturating_sub(1500);
            let start = (start..err.len())
                .find(|i| err.is_char_boundary(*i))
                .unwrap_or(err.len());
            return fail(tr_format!("ffmpeg завершился с ошибкой:\\n{}", "ffmpeg exited with an error:\\n{}", &err[start..]));
        }
        let result = probe(&output.0);
        self.check_cancel()?;
        if !result.has_video || (m.has_audio && !result.has_audio) || result.duration <= 0.0 {
            return fail(tr("неверный результат ffmpeg", "invalid ffmpeg output"));
        }
        output.publish(&dst, replace && dst == src)
            .map_err(|e| DlError::Failed(format!("{}: {e}", dst.display())))?;
        if replace && dst != src {
            std::fs::remove_file(src).map_err(|e| DlError::Failed(e.to_string()))?;
        }
        Ok(dst)
    }

    // ---------- запуск yt-dlp ----------

    fn format_args(&self) -> Vec<String> {
        // Лучшее видео + лучший звук; ограничения качества — через сортировку:
        // лучшее из того, что не выше лимита. res = меньшая сторона кадра (вертикальные 1080x1920 = 1080p).
        if self.opts.audio_only {
            return vec!["-f".to_string(), "bestaudio/best".to_string()];
        }
        let mut a = vec!["-f".to_string(), "bestvideo*+bestaudio/best".to_string()];
        let mut sort = Vec::new();
        if self.s.max_height > 0 {
            sort.push(format!("res:{}", self.s.max_height));
        }
        if self.s.max_fps > 0 {
            sort.push(format!("fps:{}", self.s.max_fps));
        }
        if self.tiktok {
            // TikTok отдаёт HEVC и H.264 одного разрешения — берём H.264: его открывают все программы.
            if sort.is_empty() {
                sort.push("res".into());
            }
            sort.push("vcodec:h264".into());
        }
        if !sort.is_empty() {
            a.extend(["-S".to_string(), sort.join(",")]);
        }
        a
    }

    fn cookie_args(&self) -> Vec<String> {
        let s = &self.s;
        if s.cookies == "file" && !s.cookies_file.is_empty() {
            return vec!["--cookies".into(), s.cookies_file.clone()];
        }
        if !s.cookies.is_empty() && s.cookies != "none" && s.cookies != "file" {
            return vec!["--cookies-from-browser".into(), s.cookies.clone()];
        }
        Vec::new()
    }

    /// `yt-dlp -j/-J`: без куки, а если видео требует входа — повтор с куки браузера.
    /// (С куки вошедшего аккаунта YouTube отдаёт урезанный набор форматов — поэтому не сразу.)
    fn json_with_login_retry(&mut self, args: &[String], url: &str) -> R<Value> {
        let mut a = args.to_vec();
        a.extend(["--sleep-requests".into(), "0.5".into()]);
        if self.use_cookies {
            a.extend(self.cookie_args());
        }
        a.push("--".into());
        a.push(url.into());
        let r = self.ytdlp(&a, Some(url), |_, _| {})?;
        if r.ok {
            return parse_json(&r.stdout);
        }
        let err = r.errors.join("\n");
        let original = r
            .errors
            .last()
            .cloned()
            .unwrap_or_else(|| tr("yt-dlp завершился с ошибкой", "yt-dlp exited with an error").into());
        if !self.use_cookies
            && !self.cookies_broken
            && needs_login(&err)
            && !self.cookie_args().is_empty()
        {
            self.log(tr("Видео требует входа в аккаунт — повторяю с куки браузера.", "this video requires sign-in — retrying with browser cookies."));
            self.use_cookies = true;
            match self.json_with_login_retry(args, url) {
                // Куки сработали — дальше по этой ссылке сразу с ними.
                Ok(v) => return Ok(v),
                Err(DlError::Failed(m)) => {
                    self.use_cookies = false;
                    if m.to_lowercase().contains("cookie") {
                        // Браузер не установлен или куки не читаются: не пытаемся на каждом видео.
                        self.cookies_broken = true;
                        self.log(tr_format!("Внимание: куки из «{}» недоступны — дальше без куки ({})", "caution: cookies from «{}» unavailable — continuing without cookies ({})",
                            self.s.cookies,
                            m.chars().take(160).collect::<String>()
                        ));
                    }
                    return fail(original);
                }
                Err(c) => return Err(c),
            }
        }
        fail(original)
    }

    /// Запускает yt-dlp; `on_line` получает строки stdout и stderr.
    fn ytdlp(&mut self, args: &[String], page: Option<&str>, mut on_line: impl FnMut(&mut Self, &str)) -> R<Run> {
        let mut stdout = String::new();
        let mut errors = Vec::new();
        let mut last_other = String::new();
        // продолжение многострочного предупреждения (строки с отступом) — не в журнал
        let mut skip_cont = false;
        // --encoding: иначе пути с кириллицей yt-dlp печатает в кодировке консоли (cp1251).
        // --no-warnings: мелкие предупреждения ([generic] URL could be a direct video link
        // и подобные) не должны попадать в пользовательский журнал.
        let mut full: Vec<String> = ["--encoding", "utf-8", "--no-warnings", "--socket-timeout", "15"]
            .map(String::from)
            .to_vec();
        if !self.uses_proxy(page.unwrap_or(&self.asked)) {
            // yt-dlp interprets an explicit empty proxy as direct, even on Windows.
            full.extend(["--proxy".into(), String::new()]);
        }
        full.extend_from_slice(args);
        let (ok, _) = self.spawn_lines(tool("yt-dlp"), &full, false, |me, line, is_err| {
            if line.starts_with("VGDP|") || line.starts_with("VGDF|") {
                on_line(me, line);
                return;
            }
            if !is_err {
                stdout.push_str(line);
                stdout.push('\n');
                on_line(me, line);
                return;
            }
            if skip_cont && line.starts_with([' ', '\t']) {
                return;
            }
            skip_cont = false;
            if let Some(m) = line.strip_prefix("ERROR: ") {
                errors.push(m.to_string());
            } else if let Some(m) = line.strip_prefix("WARNING: ") {
                // «версии больше 90 дней» — обновление есть в настройках (на телефоне — само при запуске)
                if m.contains("older than 90 days") {
                    skip_cont = true;
                    return;
                }
                // Шумные предупреждения не нужны в журнале.
                if !m.contains("ffprobe")
                    && !m.contains("Falling back")
                    && !m.contains("Unable to download video thumbnail")
                    && !m.contains("initial data")
                    // прямые ссылки на звук (VK): название всё равно берётся из списка
                    && !m.contains("failed to obtain \"title\"")
                    // SoundCloud: оригинал (wav/flac) — только с входом; обычный звук качается и так
                    && !m.contains("Original download format is only available")
                {
                    me.log(tr_format!("Предупреждение: {m}", "warning: {m}"));
                }
            } else if !line.trim().is_empty() && !line.starts_with('[') {
                last_other = line.to_string();
                me.log(line.to_string());
            }
        })?;
        // Упал без строки ERROR (например, сбой сети или процесс прервали) — покажем хоть последнюю строку.
        if !ok && errors.is_empty() && !last_other.is_empty() {
            errors.push(last_other);
        }
        Ok(Run { ok, stdout, errors })
    }

    /// Запуск процесса с построчным чтением stdout/stderr (stderr читается всегда — иначе
    /// переполненный буфер канала подвешивает ffmpeg). Возвращает (успех, код).
    fn spawn_lines(
        &mut self,
        program: PathBuf,
        args: &[String],
        merge_stderr: bool,
        mut on_line: impl FnMut(&mut Self, &str, bool),
    ) -> R<(bool, Option<i32>)> {
        self.check_cancel()?;
        if music_step_remaining().is_some_and(|remaining| remaining.is_zero()) {
            return fail(tr("сеть: истекло время операции", "network: operation timed out"));
        }
        let mut cmd = command(&program);
        if program == tool("yt-dlp") && !self.s.p2p_socks.trim().is_empty()
            && !args.iter().any(|arg| arg == "--proxy")
        {
            // Keep credentials out of the command line and process-wide environment.
            if let Some(proxy) = crate::net::detected_proxy_url(&self.s) {
                for key in ["http_proxy", "https_proxy", "all_proxy"] {
                    cmd.env(key, &proxy);
                }
                cmd.env("no_proxy", "").env("NO_PROXY", "");
            }
        }
        let mut child: Child = cmd
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| {
                DlError::Failed(tr_format!("Не удалось запустить {}: {e}", "couldn't start {}: {e}", program.display()))
            })?;
        let pid = child.id();
        self.cancel.child.lock().unwrap().push(pid);
        let (tx, rx) = mpsc::channel::<(bool, String)>();
        for (is_err, pipe) in [
            (
                false,
                child
                    .stdout
                    .take()
                    .map(|p| Box::new(p) as Box<dyn Read + Send>),
            ),
            (
                true,
                child
                    .stderr
                    .take()
                    .map(|p| Box::new(p) as Box<dyn Read + Send>),
            ),
        ] {
            let Some(pipe) = pipe else { continue };
            let tx = tx.clone();
            let flag = is_err && !merge_stderr;
            std::thread::spawn(move || read_lines(pipe, flag, tx));
        }
        drop(tx);
        let poll = Duration::from_millis(150);
        let idle_timeout = Duration::from_secs(120);
        let mut last_output = Instant::now();
        let mut pipes_closed = false;
        let result = loop {
            if let Err(cancelled) = self.check_cancel() {
                break Err(cancelled);
            }
            if last_output.elapsed() >= idle_timeout
                || music_step_remaining().is_some_and(|remaining| remaining.is_zero())
            {
                break fail(tr_format!("сеть: истекло время работы {}", "network: {} timed out", program.display()));
            }
            if pipes_closed {
                match child.try_wait() {
                    Ok(Some(status)) => break Ok(status),
                    Ok(None) => std::thread::sleep(poll),
                    Err(e) => break fail(e.to_string()),
                }
            } else {
                match rx.recv_timeout(poll) {
                    Ok((is_err, line)) => {
                        last_output = Instant::now();
                        on_line(self, &line, is_err);
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => pipes_closed = true,
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                }
            }
        };
        if result.is_err() {
            // Descendants can hold the output pipes open after the parent has stopped.
            kill_tree(pid);
            let _ = child.kill();
            let _ = child.wait();
        }
        self.cancel.child.lock().unwrap().retain(|p| *p != pid);
        self.check_cancel()?;
        let status = result?;
        Ok((status.success(), status.code()))
    }
}

/// Читает поток и шлёт строки (разделители — \n и \r).
fn read_lines(pipe: Box<dyn Read + Send>, is_err: bool, tx: mpsc::Sender<(bool, String)>) {
    let mut r = BufReader::new(pipe);
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        let n = match r.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        for &b in &chunk[..n] {
            if b == b'\n' || b == b'\r' {
                if !buf.is_empty() {
                    if tx.send((is_err, String::from_utf8_lossy(&buf).into_owned())).is_err() {
                        return;
                    }
                    buf.clear();
                }
            } else {
                buf.push(b);
            }
        }
    }
    if !buf.is_empty() {
        let _ = tx.send((is_err, String::from_utf8_lossy(&buf).into_owned()));
    }
}

/// Превью для карточки: у YouTube — небольшое (320×180), у остальных — что дал сайт.
pub fn thumb_of(info: &Value) -> String {
    let id = str_of(info, &["id"]);
    if str_of(info, &["extractor_key", "ie_key"]).eq_ignore_ascii_case("youtube") && !id.is_empty()
    {
        return format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg");
    }
    str_of(info, &["thumbnail"])
}

// ---------- мелочи ----------

trait IfEmpty {
    fn if_empty(self, other: &str) -> String;
}

impl IfEmpty for String {
    fn if_empty(self, other: &str) -> String {
        if self.is_empty() {
            other.to_string()
        } else {
            self
        }
    }
}

fn str_of(v: &Value, keys: &[&str]) -> String {
    keys.iter()
        .filter_map(|k| v.get(*k).and_then(Value::as_str))
        .find(|s| !s.is_empty())
        .unwrap_or("")
        .to_string()
}

fn keys(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_object)
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default()
}

fn first_line(s: &str) -> String {
    s.lines().next().unwrap_or("").chars().take(300).collect()
}

fn parse_json(stdout: &str) -> R<Value> {
    // -J печатает один объект; на всякий случай берём последнюю непустую строку-объект.
    let text = stdout.trim();
    serde_json::from_str(text)
        .or_else(|_| {
            text.lines()
                .rev()
                .find(|l| l.trim_start().starts_with('{'))
                .map(serde_json::from_str)
                .unwrap_or(Ok(Value::Null))
        })
        .ok()
        .filter(Value::is_object)
        .ok_or_else(|| DlError::Failed(tr("yt-dlp вернул непонятный ответ", "yt-dlp returned an unexpected response").into()))
}

/// Ошибки, при которых стоит повторить с куки браузера.
pub fn needs_login(err: &str) -> bool {
    let e = err.to_lowercase();
    [
        "sign in",
        "log in",
        "login",
        "age-restrict",
        "age restrict",
        "inappropriate",
        "members",
        "join this channel",
        "private video",
        "not a bot",
        "premium",
        "logged-in",
        "logged in",
        "authentication",
        "registered users",
        "cookies",
    ]
    .iter()
    .any(|k| e.contains(k))
}

fn describe(info: &Value) -> String {
    let mut parts = Vec::new();
    if let (Some(w), Some(h)) = (
        info.get("width").and_then(Value::as_u64),
        info.get("height").and_then(Value::as_u64),
    ) {
        parts.push(format!("{w}x{h}"));
    }
    if let Some(f) = info.get("fps").and_then(Value::as_f64) {
        parts.push(format!("{} fps", trim_float(f)));
    }
    let vc = str_of(info, &["vcodec"]);
    if !vc.is_empty() && vc != "none" {
        parts.push(vc.split('.').next().unwrap_or("").to_string());
    }
    let dr = str_of(info, &["dynamic_range"]);
    if !dr.is_empty() && dr != "SDR" {
        parts.push(dr);
    }
    let ac = str_of(info, &["acodec"]);
    if !ac.is_empty() && ac != "none" {
        parts.push(ac.split('.').next().unwrap_or("").to_string());
    }
    parts.join(", ")
}

fn trim_float(f: f64) -> String {
    let s = format!("{f:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn use_music_route(url: &str, split_tracks: bool) -> bool {
    // Список из расширения уже разбит на треки. yt-dlp не понимает его внутреннюю схему.
    url.starts_with("vgdlist:") || (!split_tracks && crate::music::is_music_url(url))
}

fn archive_key(e: &Entry) -> String {
    format!("{} {}", e.extractor, e.id)
}

fn archive_key_info(info: &Value, e: &Entry) -> String {
    let ex = str_of(info, &["extractor_key"]).to_lowercase();
    let id = str_of(info, &["id"]);
    format!(
        "{} {}",
        if ex.is_empty() {
            e.extractor.clone()
        } else {
            ex
        },
        if id.is_empty() { e.id.clone() } else { id }
    )
}

// SQLite video-archive access is provided by `crate::db`; legacy `.txt` is only read for import.

pub const SOURCE_LOG: &str = "_откуда скачано.txt";

/// Строка в «_откуда скачано.txt» в папке файла: когда, что, откуда взято, по какой ссылке.
fn note_source(file: &Path, from: &str, url: &str, asked: &str) {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _g = LOCK.lock();
    let Some(dir) = file.parent() else { return };
    let log = dir.join(SOURCE_LOG);
    let new = !log.exists();
    let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log)
    else {
        return;
    };
    if new {
        let _ = writeln!(
            f,
            "\u{feff}{}",
            tr(
                "Дата | Файл | Откуда | Ссылка | Что просили скачать",
                "Date | File | Source | Link | Requested"
            )
        );
    }
    let name = file
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let asked = if asked == url { "" } else { asked };
    let _ = writeln!(f, "{} | {name} | {from} | {url} | {asked}", local_stamp());
}

/// «2026-10-27 14:05» по местному времени.
#[cfg(windows)]
fn local_stamp() -> String {
    #[repr(C)]
    #[derive(Default)]
    struct SystemTime {
        year: u16,
        month: u16,
        dow: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        ms: u16,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetLocalTime(t: *mut SystemTime);
    }
    let mut t = SystemTime::default();
    unsafe { GetLocalTime(&mut t) };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        t.year, t.month, t.day, t.hour, t.minute
    )
}

#[cfg(unix)]
fn local_stamp() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0) as libc::time_t;
    // SAFETY: localtime_r пишет только в переданную структуру.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    if unsafe { libc::localtime_r(&now, &mut tm) }.is_null() {
        return format!("unix {now}");
    }
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        tm.tm_year + 1900,
        tm.tm_mon + 1,
        tm.tm_mday,
        tm.tm_hour,
        tm.tm_min
    )
}

/// Файлы «<stem>.<язык>.<ext>» рядом с видео.
fn sub_files(dir: &Path, stem: &str, ext: &str) -> Vec<PathBuf> {
    let prefix = format!("{stem}.");
    let suffix = format!(".{ext}");
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| {
                    let n = p
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    n.len() > prefix.len() + suffix.len()
                        && n.starts_with(&prefix)
                        && n.ends_with(&suffix)
                })
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

/// Пустые временные папки, которые yt-dlp оставляет в `.parts`.
fn remove_empty_dirs(dir: &Path) -> bool {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return false;
    };
    let mut empty = true;
    for e in rd.flatten() {
        let p = e.path();
        if !(p.is_dir() && remove_empty_dirs(&p)) {
            empty = false;
        }
    }
    empty && std::fs::remove_dir(dir).is_ok()
}

/// Сколько дней назад загружено видео (upload_date «20261025»).
fn upload_age_days(date: &str) -> Option<i64> {
    if date.len() != 8 {
        return None;
    }
    let (y, m, d): (i64, i64, i64) = (
        date[..4].parse().ok()?,
        date[4..6].parse().ok()?,
        date[6..].parse().ok()?,
    );
    // Дни от 1970-01-01 (алгоритм «days from civil»).
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs() as i64
        / 86400;
    Some(now - days)
}

fn rand_u64() -> u64 {
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let mut x = t.as_nanos() as u64 ^ 0x9E37_79B9_7F4A_7C15;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    x
}

// ---------- место на диске ----------

#[cfg(windows)]
pub fn free_gb(folder: &str) -> Option<f64> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetDiskFreeSpaceExW(
            dir: *const u16,
            avail: *mut u64,
            total: *mut u64,
            free: *mut u64,
        ) -> i32;
    }
    let mut root = PathBuf::from(folder);
    while !root.exists() {
        match root.parent() {
            Some(p) if p != root => root = p.to_path_buf(),
            _ => break,
        }
    }
    let wide: Vec<u16> = root
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let (mut avail, mut total, mut free) = (0u64, 0u64, 0u64);
    let ok = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut avail, &mut total, &mut free) };
    (ok != 0).then(|| avail as f64 / (1u64 << 30) as f64)
}

#[cfg(unix)]
pub fn free_gb(folder: &str) -> Option<f64> {
    use std::os::unix::ffi::OsStrExt;
    let mut root = PathBuf::from(folder);
    while !root.exists() {
        match root.parent() {
            Some(p) if p != root => root = p.to_path_buf(),
            _ => break,
        }
    }
    let c = std::ffi::CString::new(root.as_os_str().as_bytes()).ok()?;
    // SAFETY: statvfs пишет только в переданную структуру; путь — C-строка.
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut st) } != 0 {
        return None;
    }
    Some(st.f_bavail as f64 * st.f_frsize as f64 / (1u64 << 30) as f64)
}

fn check_disk(folder: &str) -> R<()> {
    let min = crate::appinfo::min_free_gb().unwrap_or(MIN_FREE_GB);
    match free_gb(folder) {
        Some(free) if free < min => Err(DlError::Cancelled(tr_format!("На диске осталось {free:.1} ГБ (минимум {min}) — загрузка остановлена.", "{free:.1} GB free (minimum {min}) — download stopped."
        ))),
        _ => Ok(()),
    }
}

// ---------- разложить уже скачанное ----------

/// Сведения о видео по id: один вызов yt-dlp на пачку из 25 видео.
pub fn fetch_infos(
    ids: &[String],
    log: &dyn Fn(String),
    cancel: Option<&CancelHandle>,
) -> Result<std::collections::HashMap<String, Value>, String> {
    let mut out = std::collections::HashMap::new();
    let total = ids.len();
    for (n, chunk) in ids.chunks(25).enumerate() {
        if cancel.is_some_and(CancelHandle::is_cancelled) {
            break;
        }
        log(tr_format!("[{}–{} из {total}] Узнаю каналы и темы…", "[{}–{} of {total}] looking up channels and categories…",
            n * 25 + 1,
            n * 25 + chunk.len()
        ));
        let mut c = command(tool("yt-dlp"));
        c.args([
            "--encoding",
            "utf-8",
            "-j",
            "--skip-download",
            "--ignore-errors",
            "--no-warnings",
            "--no-playlist",
            "--sleep-requests",
            "0.5",
            "--",
        ]);
        c.args(
            chunk
                .iter()
                .map(|id| format!("https://www.youtube.com/watch?v={id}")),
        );
        let mut child = c
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| tr_format!("Не удалось запустить yt-dlp: {e}", "couldn't start yt-dlp: {e}"))?;
        if let Some(h) = cancel {
            h.child.lock().unwrap().push(child.id());
        }
        let stderr = child
            .stderr
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>);
        let (tx, rx) = mpsc::channel();
        let reader = stderr.map(|p| std::thread::spawn(move || read_lines(p, true, tx)));
        let mut stdout = String::new();
        if let Some(mut so) = child.stdout.take() {
            let mut buf = Vec::new();
            let _ = so.read_to_end(&mut buf);
            stdout = String::from_utf8_lossy(&buf).into_owned();
        }
        if let Some(r) = reader {
            let _ = r.join();
        }
        let _ = child.wait();
        if let Some(h) = cancel {
            h.child.lock().unwrap().clear();
        }
        for (_, line) in rx.try_iter() {
            if let Some(m) = line.strip_prefix("ERROR: ") {
                log(tr_format!(
                    "  пропускаю: {}",
                    "  skipping: {}",
                    m.chars().take(160).collect::<String>()
                ));
            }
        }
        for line in stdout.lines().filter(|l| l.starts_with('{')) {
            if let Ok(v) = serde_json::from_str::<Value>(line) {
                let id = str_of(&v, &["id"]);
                out.insert(id, v);
            }
        }
    }
    Ok(out)
}

/// «Название [id].mkv» → «Название.mkv» — вместе с обложкой и папкой глав рядом. Возвращает новый путь.
/// Если имя занято другим видео (одинаковые названия) — «Название (2)»; если тем же видео,
/// скачанным раньше, — оно заменяется.
fn strip_id_from_names(path: &Path, id: &str) -> PathBuf {
    let tag = format!(" [{id}]");
    let (Some(dir), Some(stem)) = (
        path.parent(),
        path.file_stem().map(|s| s.to_string_lossy().into_owned()),
    ) else {
        return path.to_path_buf();
    };
    let clean = stem.replacen(&tag, "", 1);
    if id.is_empty() || clean == stem || clean.trim().is_empty() {
        return path.to_path_buf();
    }
    let names: Vec<String> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    let mut new = clean.clone();
    let mut n = 1;
    loop {
        let taken: Vec<&String> = names
            .iter()
            .filter(|x| crate::sort::same_stem(x, &new))
            .collect();
        if taken.is_empty()
            || taken.iter().any(|x| {
                crate::sort::is_media(x) && probe(&dir.join(x)).video_id.as_deref() == Some(id)
            })
        {
            break;
        }
        n += 1;
        new = format!("{clean} ({n})");
    }
    for name in names.iter().filter(|x| x.contains(&tag)) {
        // Файлы самого видео получают новое имя целиком; папка глав (название в ней короче) — просто без [id].
        let to = match name.strip_prefix(&stem) {
            Some(rest) => format!("{new}{rest}"),
            None => name.replacen(&tag, "", 1),
        };
        let dst = dir.join(&to);
        if dst.is_dir() {
            continue;
        }
        let _ = std::fs::remove_file(&dst);
        let _ = std::fs::rename(dir.join(name), &dst);
    }
    let ext = path
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    let moved = dir.join(format!("{new}{ext}"));
    if moved.exists() {
        moved
    } else {
        path.to_path_buf()
    }
}

/// Ищет в корне папки видео (id — в теге файла или в имени) и решает, куда их переложить (сначала план, потом перенос).
pub fn plan_existing(
    root: &Path,
    log: &dyn Fn(String),
    cancel: Option<&CancelHandle>,
) -> Result<Vec<(PathBuf, PathBuf)>, String> {
    let groups = crate::sort::group_root_files(root);
    if groups.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<String> = groups.iter().map(|(id, _)| id.clone()).collect();
    let infos = fetch_infos(&ids, log, cancel)?;
    let mut sorter = Sorter::new(root);
    let mut plan = Vec::new();
    for (id, files) in groups {
        let Some(info) = infos.get(&id) else { continue };
        let (topic, chan) = sorter.target_dir(info);
        for f in files {
            let name = f.file_name().unwrap_or_default().to_owned();
            plan.push((f, root.join(&topic).join(&chan).join(name)));
        }
    }
    Ok(plan)
}

// ---------- обновление yt-dlp ----------

/// Версия yt-dlp, которой пользуется программа.
pub fn ytdlp_version() -> Option<String> {
    let o = command(tool("yt-dlp")).arg("--version").output().ok()?;
    let v = String::from_utf8_lossy(&o.stdout).trim().to_string();
    (!v.is_empty()).then_some(v)
}

/// Обновляет yt-dlp (YouTube часто ломает старые версии). Копия кладётся в
/// `%APPDATA%\VeryGoodDownloader\bin` — туда можно писать без прав администратора,
/// и она находится раньше встроенной.
pub fn update_ytdlp(log: &dyn Fn(String)) -> Result<String, String> {
    if crate::appinfo::tool_configured("yt-dlp") {
        return update_ytdlp_in_place(log);
    }
    let user_bin = data_dir().join("bin");
    let target = user_bin.join("yt-dlp.exe");
    let current = tool("yt-dlp");
    if !target.exists() {
        std::fs::create_dir_all(&user_bin).map_err(|e| e.to_string())?;
        if current.is_file() {
            std::fs::copy(&current, &target)
                .map_err(|e| tr_format!("не удалось скопировать yt-dlp: {e}", "couldn't copy yt-dlp: {e}"))?;
        } else {
            return Err(tr("yt-dlp.exe не найден", "yt-dlp.exe not found").into());
        }
    }
    let before = ytdlp_version().unwrap_or_default();
    log(tr("Проверяю новую версию yt-dlp…", "checking for a new yt-dlp version…").into());
    let o = command(&target)
        .arg("-U")
        .output()
        .map_err(|e| e.to_string())?;
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    if !o.status.success() {
        return Err(text
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or(tr("ошибка", "error"))
            .to_string());
    }
    let after = command(&target)
        .arg("--version")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    if vtuple(&after) > vtuple(&before) {
        log(format!("yt-dlp: {before} → {after}"));
    } else {
        log(tr_format!("yt-dlp уже последней версии: {after}", "yt-dlp is up to date: {after}"));
    }
    Ok(after)
}

/// Android: yt-dlp — zip-версия в папке приложения (её можно перезаписывать), `-U` обновляет её на месте.
fn update_ytdlp_in_place(log: &dyn Fn(String)) -> Result<String, String> {
    let before = ytdlp_version().unwrap_or_default();
    log(tr("Проверяю новую версию yt-dlp…", "checking for a new yt-dlp version…").into());
    let o = command(tool("yt-dlp"))
        .arg("-U")
        .output()
        .map_err(|e| e.to_string())?;
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    if !o.status.success() {
        return Err(text
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or(tr("ошибка", "error"))
            .to_string());
    }
    let after = ytdlp_version().unwrap_or_default();
    if vtuple(&after) > vtuple(&before) {
        log(format!("yt-dlp: {before} → {after}"));
    } else {
        log(tr_format!("yt-dlp уже последней версии: {after}", "yt-dlp is up to date: {after}"));
    }
    Ok(after)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;
    use std::sync::Arc;

    #[test]
    fn vgdlist_stays_on_music_route_when_splitting_mixes() {
        for split in [false, true] {
            assert!(use_music_route("vgdlist:db:0123456789abcdef0123456789abcdef", split));
            assert!(use_music_route(r"vgdlist:C:\lists\spotify.json", split));
            assert_eq!(use_music_route("https://music.youtube.com/watch?v=mix", split), !split);
            assert!(!use_music_route("https://youtu.be/mix", split));
        }
    }

    #[test]
    fn music_cancellation_interrupts_a_stalled_http_response() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let cancel = CancelHandle::default();
        let client_cancel = cancel.clone();
        let (done_tx, done_rx) = mpsc::channel();
        let client = std::thread::spawn(move || {
            let _step = MusicStep::new(&client_cancel, Duration::from_secs(10));
            let result = crate::http::get(&format!("http://{addr}/"))
                .direct()
                .send();
            done_tx.send(result.is_err()).unwrap();
        });
        let (mut socket, _) = listener.accept().unwrap();
        socket.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let mut bytes = [0; 128];
        assert!(socket.read(&mut bytes).unwrap() > 0);

        // Cancel while the client is waiting for the response, not while it is
        // still sending the request and can see the socket shutdown immediately.
        std::thread::sleep(Duration::from_millis(100));
        cancel.cancel();

        assert_eq!(done_rx.recv_timeout(Duration::from_secs(2)), Ok(true));
        client.join().unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn music_http_accepts_a_response_slower_than_the_cancel_poll() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            assert!(socket.read(&mut [0; 128]).unwrap() > 0);
            std::thread::sleep(Duration::from_millis(550));
            socket
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\npa")
                .unwrap();
            std::thread::sleep(Duration::from_millis(550));
            socket.write_all(b"ss").unwrap();
        });

        let cancel = CancelHandle::default();
        let _step = MusicStep::new(&cancel, Duration::from_secs(5));
        let response = crate::http::get(&format!("http://{addr}/")).direct().text();
        server.join().unwrap();
        assert_eq!(response.unwrap(), "pass");
    }

    #[test]
    fn login() {
        assert!(needs_login(
            "Sign in to confirm your age. This video may be inappropriate"
        ));
        assert!(needs_login(
            "Private video. Sign in if you've been granted access"
        ));
        assert!(!needs_login("HTTP Error 403: Forbidden"));
    }

    /// Временная папка с загрузчиком: настройки смотрят в неё, колбэки — заглушки.
    struct T {
        dir: PathBuf,
        dl: Downloader,
    }

    impl T {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("vgd-archive-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let s = Settings {
                out_dir: dir.to_string_lossy().into_owned(),
                ..Settings::default()
            };
            let dl = Downloader::new(s, Arc::new(|_: &Progress| {}), Arc::new(|_: String| {}));
            Self { dir, dl }
        }

        fn asked(mut self, url: &str) -> Self {
            self.dl.asked = url.into();
            self
        }

        fn subscribed(mut self, url: &str) -> Self {
            self.dl.s.subscriptions.push(crate::settings::Subscription {
                url: url.into(),
                ..Default::default()
            });
            self
        }
    }

    impl Drop for T {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn staged_video_ffmpeg_replacement_failure_and_cancel() {
        let ffmpeg = tool("ffmpeg");
        if !ffmpeg.is_file() {
            return;
        }
        let mut t = T::new("safe-video");
        let src = t.dir.join("клип 1.mp4");
        let mut cmd = command(&ffmpeg);
        cmd.args(["-nostdin", "-f", "lavfi", "-i", "color=s=64x64:r=30:d=1", "-c:v", "mpeg4"])
            .arg(&src);
        assert!(crate::media::command_output(&mut cmd, Duration::from_secs(15), None).unwrap().status.success());
        let original = std::fs::read(&src).unwrap();
        let collision = t.dir.join("other.mp4");
        std::fs::write(&collision, b"existing").unwrap();
        let convert = |dl: &mut Downloader, dst: &Path| {
            dl.make_edit_copy(&src, &Value::Null, "h264", Some(15), Some(dst.to_owned()), "")
        };
        assert!(convert(&mut t.dl, &collision).is_err());
        assert_eq!(std::fs::read(&collision).unwrap(), b"existing");
        assert_eq!(std::fs::read(&src).unwrap(), original);
        convert(&mut t.dl, &src).unwrap();
        assert!((probe(&src).fps - 15.0).abs() < 0.1);
        std::fs::write(&src, b"invalid").unwrap();
        assert!(convert(&mut t.dl, &src).is_err());
        assert_eq!(std::fs::read(&src).unwrap(), b"invalid");
        t.dl.cancel.cancel();
        assert!(matches!(convert(&mut t.dl, &src), Err(DlError::Cancelled(_))));
        assert_eq!(std::fs::read(&src).unwrap(), b"invalid");
        assert_eq!(std::fs::read_dir(&t.dir).unwrap().count(), 2);
    }

    fn entry() -> Entry {
        Entry {
            url: "https://ru.pinterest.com/pin/1/".into(),
            id: "abc123".into(),
            extractor: "pinterest".into(),
        }
    }

    fn key() -> String {
        archive_key(&entry()) // «pinterest abc123»
    }

    fn test_archive<'a>(db: &'a Db, dir: &Path) -> VideoArchiveCtx<'a> {
        VideoArchiveCtx {
            db,
            dir_key: crate::db::dir_key(dir).unwrap(),
            failed: Cell::new(false),
        }
    }

    fn insert_archive(
        db: &Db,
        dir_key: &[u8],
        video_key: &str,
        file_path: &[u8],
        mode: &str,
        target_height: i64,
    ) {
        crate::db::video_archive_insert(db, dir_key, video_key, file_path, mode, target_height)
            .unwrap();
    }

    /// Pinterest-сценарий: ID в архиве, файл с диска удалён → разрешает скачивание,
    /// мёртвый ID вычищается из архива.
    #[test]
    fn video_archive_sqlite_deleted_file_invalidates_archive_entry() {
        let t = T::new("dead");
        let db = crate::db::Db::open_in(&t.dir.join("_test_db")).unwrap();
        let archive = test_archive(&db, &t.dir);
        let video_key = key();
        let file_path = crate::db::encode_os(std::ffi::OsStr::new("Видео.mp4"));
        insert_archive(
            &db,
            &archive.dir_key,
            &video_key,
            &file_path,
            crate::db::VIDEO_ARCHIVE_MODE_VIDEO,
            1080,
        );
        let inserted = crate::db::video_archive_entries(&db, &archive.dir_key, &video_key).unwrap();
        assert_eq!(inserted.len(), 1);
        let inserted_row_id = inserted[0].row_id;

        let mut dead = Vec::new();
        assert!(t.dl.archive_allows(
            &entry(),
            Some(&archive),
            &mut dead,
            false
        ));
        assert_eq!(dead, vec![inserted_row_id]);
        t.dl.rewrite_archive_without(Some(&archive), &dead);
        let remaining = crate::db::video_archive_entries(&db, &archive.dir_key, &video_key).unwrap();
        assert!(!remaining.iter().any(|row| row.row_id == inserted_row_id));
    }

    /// Файл на диске и режим/разрешение совпали → блокирует; другой режим,
    /// другое разрешение и «скачивать заново» → не блокирует.
    #[test]
    fn video_archive_sqlite_live_entry_blocks_only_for_the_same_target() {
        let mut t = T::new("live");
        let db = crate::db::Db::open_in(&t.dir.join("_test_db")).unwrap();
        let archive = test_archive(&db, &t.dir);
        std::fs::write(t.dir.join("Видео.mp4"), b"video").unwrap();
        let video_key = key();
        let file_path = crate::db::encode_os(std::ffi::OsStr::new("Видео.mp4"));
        insert_archive(
            &db,
            &archive.dir_key,
            &video_key,
            &file_path,
            crate::db::VIDEO_ARCHIVE_MODE_VIDEO,
            1080,
        );
        let mut dead = Vec::new();

        // Тот же файл, тот же режим и потолок разрешения — блокирует.
        t.dl.s.max_height = 1080;
        assert!(!t.dl.archive_allows(
            &entry(),
            Some(&archive),
            &mut dead,
            false
        ));
        assert!(dead.is_empty());

        // Просят «только звук» — качаем рядом, запись не блокирует.
        t.dl.opts.audio_only = true;
        assert!(t.dl.archive_allows(
            &entry(),
            Some(&archive),
            &mut dead,
            false
        ));
        t.dl.opts.audio_only = false;

        // Другое целевое разрешение — качаем.
        t.dl.s.max_height = 720;
        assert!(t.dl.archive_allows(
            &entry(),
            Some(&archive),
            &mut dead,
            false
        ));
        t.dl.s.max_height = 0;

        // «скачивать заново» — история игнорируется, мёртвых записей нет.
        t.dl.opts.force_redownload = true;
        assert!(t.dl.archive_allows(
            &entry(),
            Some(&archive),
            &mut dead,
            false
        ));
        assert!(dead.is_empty());

        // Старая запись без пути — как раньше: блокирует.
        t.dl.opts.force_redownload = false;
        insert_archive(
            &db,
            &archive.dir_key,
            &video_key,
            &[],
            crate::db::VIDEO_ARCHIVE_MODE_LEGACY,
            0,
        );
        assert!(!t.dl.archive_allows(
            &entry(),
            Some(&archive),
            &mut dead,
            false
        ));
    }

    /// Подписочный прогон (ссылка совпадает с подпиской): старое не перекачиваем,
    /// архив не инвалидируется даже при отсутствующем файле.
    #[test]
    fn video_archive_sqlite_subscription_run_keeps_archive_intact() {
        let t = T::new("sub")
            .asked("https://www.youtube.com/@chan")
            .subscribed("https://www.youtube.com/@chan");
        let db = crate::db::Db::open_in(&t.dir.join("_test_db")).unwrap();
        let archive = test_archive(&db, &t.dir);
        let video_key = key();
        let file_path = crate::db::encode_os(std::ffi::OsStr::new("Видео.mp4"));
        insert_archive(
            &db,
            &archive.dir_key,
            &video_key,
            &file_path,
            crate::db::VIDEO_ARCHIVE_MODE_VIDEO,
            1080,
        );
        let before = crate::db::video_archive_entries(&db, &archive.dir_key, &video_key).unwrap();
        let mut dead = Vec::new();
        assert!(!t.dl.archive_allows(
            &entry(),
            Some(&archive),
            &mut dead,
            true
        ));
        assert!(dead.is_empty());
        let after = crate::db::video_archive_entries(&db, &archive.dir_key, &video_key).unwrap();
        assert_eq!(after, before);
    }

    #[test]
    fn video_archive_sqlite_legacy_migration() {
        use std::ffi::OsStr;

        let t = T::new("migration");
        let out = t.dir.join("Папка 📁");
        let out2 = t.dir.join("Другая Папка 📁");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::create_dir_all(&out2).unwrap();
        let legacy = "\
youtube shared
youtube shared | Плейлист/Видео.mp4 | 720
youtube shared | Плейлист/Видео.mp4 | 1080
youtube shared | БезВысоты.mp4
youtube shared | Трек.opus | 999
pinterest shared | Пикча.mp4 | 0
pinterest shared | Пикча.mp4 | 1
pinterest huge | Большое.mp4 | 9223372036854775807
pinterest huge_only | Большое.mp4 | 9223372036854775808
pinterest huge_only | Большое.mp4 | 18446744073709551615
pinterest invalid | Большое.mp4 | 18446744073709551616
pinterest invalid | Большое.mp4 | 99999999999999999999999999

   \t
";
        let legacy_path = out.join(ARCHIVE_NAME);
        let legacy2_path = out2.join(ARCHIVE_NAME);
        std::fs::write(&legacy_path, legacy).unwrap();
        std::fs::write(&legacy2_path, legacy).unwrap();
        let original = std::fs::read(&legacy_path).unwrap();
        let db_path = t.dir.join("_migration_db");
        let scope = crate::db::dir_key(&out).unwrap();
        let scope2 = crate::db::dir_key(&out2).unwrap();
        assert_ne!(scope, scope2);
        let video_key = "youtube shared";

        let db = Db::open_in(&db_path).unwrap();
        crate::db::video_archive_migrate_legacy(&db, &scope, &legacy_path).unwrap();
        let first = crate::db::video_archive_entries(&db, &scope, video_key).unwrap();
        assert!(first.len() >= 5, "{first:#?}");
        assert!(first
            .iter()
            .any(|row| row.mode == crate::db::VIDEO_ARCHIVE_MODE_LEGACY
                && row.file_path.is_empty()
                && row.target_height == 0));
        assert!(first.iter().any(|row| {
            row.file_path == crate::db::encode_os(OsStr::new("Плейлист/Видео.mp4"))
                && row.target_height == 720
        }));
        assert!(first.iter().any(|row| {
            row.file_path == crate::db::encode_os(OsStr::new("Плейлист/Видео.mp4"))
                && row.target_height == 1080
        }));
        assert!(first.iter().any(|row| {
            row.file_path == crate::db::encode_os(OsStr::new("БезВысоты.mp4"))
                && row.target_height == 0
        }));
        assert!(first.iter().any(|row| {
            row.file_path == crate::db::encode_os(OsStr::new("Трек.opus"))
                && row.mode == crate::db::VIDEO_ARCHIVE_MODE_AUDIO
                && row.target_height == 999
        }));
        let huge = crate::db::video_archive_entries(&db, &scope, "pinterest huge").unwrap();
        assert!(!huge.is_empty());
        assert_eq!(
            huge.iter().map(|row| row.target_height).max(),
            Some(i64::MAX)
        );
        let huge_only = crate::db::video_archive_entries(&db, &scope, "pinterest huge_only").unwrap();
        assert_eq!(huge_only.len(), 1);
        assert_eq!(huge_only[0].target_height, i64::MAX);
        let invalid = crate::db::video_archive_entries(&db, &scope, "pinterest invalid").unwrap();
        assert_eq!(invalid.len(), 1);
        assert_eq!(invalid[0].target_height, 0); // invalid u64 keeps legacy unwrap_or(0)
        assert_eq!(std::fs::read(&legacy_path).unwrap(), original);
        let count = first.len();

        crate::db::video_archive_migrate_legacy(&db, &scope, &legacy_path).unwrap();
        assert_eq!(
            crate::db::video_archive_entries(&db, &scope, video_key)
                .unwrap()
                .len(),
            count
        );
        // The same legacy content in another directory has an independent scope.
        crate::db::video_archive_migrate_legacy(&db, &scope2, &legacy2_path).unwrap();
        assert_eq!(
            crate::db::video_archive_entries(&db, &scope2, video_key)
                .unwrap()
                .len(),
            count
        );
        assert_eq!(std::fs::read(&legacy_path).unwrap(), original);
        drop(db);

        let db = Db::open_in(&db_path).unwrap();
        crate::db::video_archive_migrate_legacy(&db, &scope, &legacy_path).unwrap();
        assert_eq!(
            crate::db::video_archive_entries(&db, &scope, video_key)
                .unwrap()
                .len(),
            count
        );
        assert_eq!(std::fs::read(&legacy_path).unwrap(), original);
    }

    #[test]
    fn video_archive_sqlite_records_requested_height_current_result_and_skips_variants() {
        let t = T::new("ordinary");
        let db = Db::open_in(&t.dir.join("_ordinary_db")).unwrap();
        let archive = test_archive(&db, &t.dir);
        let mut dl = Downloader::new(
            t.dl.s.clone(),
            Arc::new(|_: &Progress| {}),
            Arc::new(|_: String| {}),
        );
        let previous = t.dir.join("Предыдущий.mp4");
        let current = t.dir.join("Видео.mp4");
        dl.results = vec![previous.to_string_lossy().into_owned()];
        let results_mark = dl.results.len();
        dl.results.push(current.to_string_lossy().into_owned());
        let current_file = crate::db::encode_os(std::ffi::OsStr::new("Видео.mp4"));
        let previous_file = crate::db::encode_os(std::ffi::OsStr::new("Предыдущий.mp4"));

        dl.s.max_height = 0;
        assert!(dl.append_completed_video_archive(Some(&archive), "youtube zero", results_mark));
        let zero = crate::db::video_archive_entries(&db, &archive.dir_key, "youtube zero").unwrap();
        assert_eq!(zero.len(), 1);
        assert_eq!(zero[0].target_height, 0);
        assert_eq!(zero[0].file_path, current_file);
        assert!(!zero.iter().any(|row| row.file_path == previous_file));

        dl.s.max_height = 1440;
        assert!(dl.append_completed_video_archive(Some(&archive), "youtube full", results_mark));
        let full = crate::db::video_archive_entries(&db, &archive.dir_key, "youtube full").unwrap();
        assert_eq!(full.len(), 1);
        assert_eq!(full[0].mode, crate::db::VIDEO_ARCHIVE_MODE_VIDEO);
        assert_eq!(full[0].target_height, 1440);

        // No newly pushed current result: retain the old no-path fallback, not a previous video.
        assert!(dl.append_completed_video_archive(
            Some(&archive),
            "youtube unknown",
            dl.results.len(),
        ));
        let unknown =
            crate::db::video_archive_entries(&db, &archive.dir_key, "youtube unknown").unwrap();
        assert_eq!(unknown.len(), 1);
        assert!(unknown[0].file_path.is_empty());
        assert_eq!(unknown[0].mode, crate::db::VIDEO_ARCHIVE_MODE_LEGACY);

        // Every write is skipped for sections, separate audio and split_tracks,
        // including the shared seed/max-age legacy append.
        for (name, opts) in [
            ("section", JobOpts {
                from: "1".into(),
                ..JobOpts::default()
            }),
            ("audio", JobOpts {
                audio_only: true,
                ..JobOpts::default()
            }),
            ("split", JobOpts {
                split_tracks: true,
                ..JobOpts::default()
            }),
        ] {
            let mut variant_dl = Downloader::new(
                dl.s.clone(),
                Arc::new(|_: &Progress| {}),
                Arc::new(|_: String| {}),
            );
            variant_dl.opts = opts;
            let key = format!("youtube {name}");
            assert!(variant_dl.opts.is_variant());
            assert!(variant_dl.append_completed_video_archive(Some(&archive), &key, 0));
            assert!(variant_dl.append_archive_legacy(Some(&archive), &key));
            assert!(crate::db::video_archive_entries(&db, &archive.dir_key, &key)
                .unwrap()
                .is_empty());
        }
    }

    /// Новая запись архива разбирается обратно: ключ, файл и высота на месте.
    #[test]
    fn archive_line_roundtrip() {
        use crate::db::{is_audio_ext, split_archive_line};

        let l = "youtube dQw4 | Плейлист/Видео.mp4 | 720";
        assert_eq!(split_archive_line(l).0, "youtube dQw4");
        assert_eq!(
            split_archive_line(l).1,
            Some(("Плейлист/Видео.mp4".into(), 720))
        );
        assert_eq!(split_archive_line("youtube dQw4").1, None);
        assert!(is_audio_ext("01 - A - B.opus"));
        assert!(!is_audio_ext("01 - A - B.mp4"));
    }
}
