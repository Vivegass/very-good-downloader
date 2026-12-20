//! Гибридный P2P-движок FLAC: общий async API, Soulseek и BitTorrent.
//!
//! Синхронная очередь приложения пользуется [`engine`], не создавая Tokio runtime
//! на каждый трек. Плеер получает локальные HTTP Range URL из [`AudioStream::url`].

mod cache;
mod cue;
mod soulseek;
mod stream;
mod torrent;
mod trackers;

#[cfg(target_os = "android")]
use std::collections::HashSet;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use async_trait::async_trait;
use futures::stream::{FuturesUnordered, StreamExt};
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};

use crate::settings::Settings;

pub use soulseek::SoulseekProvider;
pub use stream::{
    serve_prefix_stream, serve_seekable_factory, serve_stream, PrefixController, StreamServer,
};
pub use torrent::{TorrentFile, TorrentProvider};
pub use trackers::{
    pick_track_file, search_torznab, search_trackers, torznab_check_caps, torznab_sources,
    TorrentCandidate, TrackerHit,
};

#[derive(Debug, thiserror::Error)]
pub enum P2pError {
    #[error("неверный запрос: {0}")]
    InvalidInput(String),
    #[error("источник не настроен: {0}")]
    Configuration(String),
    #[error("сеть: {0}")]
    Network(String),
    #[error("P2P-источник недоступен: {0}")]
    Unavailable(String),
    #[error("файл не найден: {0}")]
    NotFound(String),
    #[error("операция отменена")]
    Cancelled,
    #[error("превышено время ожидания: {0}")]
    Timeout(String),
    #[error("локальный файл: {0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Other(String),
}

impl P2pError {
    pub fn network(error: impl std::fmt::Display) -> Self {
        Self::Network(error.to_string())
    }

    pub fn is_cancelled(&self) -> bool {
        matches!(self, Self::Cancelled)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ProviderKind {
    Soulseek,
    BitTorrent,
}

impl std::fmt::Display for ProviderKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Soulseek => f.write_str("Soulseek"),
            Self::BitTorrent => f.write_str("BitTorrent"),
        }
    }
}

/// Данные, необходимые для адресации файла без зависимости от протокола.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "protocol", rename_all = "snake_case")]
pub enum SourceLocator {
    Soulseek {
        username: String,
        remote_filename: String,
        size: u64,
    },
    Torrent {
        magnet: String,
        file_index: usize,
        /// Прямая ссылка на .torrent (Nyaa/Torznab): метаданные приходят по HTTPS
        /// мгновенно, вместо таймаутов BEP-9 по magnet.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        torrent_url: Option<String>,
    },
}

#[derive(Clone, Debug)]
pub struct SearchQuery {
    pub artist: String,
    pub title: String,
    pub album: Option<String>,
    pub duration: Option<Duration>,
    pub limit: usize,
}

impl SearchQuery {
    pub fn text(&self) -> String {
        format!("{} {}", self.artist.trim(), self.title.trim())
            .trim()
            .to_string()
    }
}

#[derive(Clone, Debug)]
pub struct AudioCandidate {
    pub id: String,
    pub provider: ProviderKind,
    pub title: String,
    pub remote_path: String,
    pub size: u64,
    pub duration: Option<Duration>,
    pub bit_rate: Option<u32>,
    pub sample_rate: Option<u32>,
    pub bit_depth: Option<u32>,
    pub free_slot: bool,
    pub queue_length: Option<u32>,
    pub upload_speed: Option<u32>,
    pub locator: SourceLocator,
}

#[derive(Clone, Debug, Default)]
pub struct TransferProgress {
    pub downloaded: u64,
    pub total: u64,
    pub bytes_per_second: Option<u64>,
    pub message: String,
}

pub type ProgressCallback = Arc<dyn Fn(TransferProgress) + Send + Sync>;

#[derive(Clone)]
pub struct DownloadRequest {
    pub locator: SourceLocator,
    pub destination: PathBuf,
    pub progress: Option<ProgressCallback>,
    pub cancel: CancellationToken,
}

#[derive(Clone, Debug)]
pub struct DownloadedAudio {
    pub path: PathBuf,
    pub provider: ProviderKind,
    pub source_description: String,
    /// Selected source, also used to remove its temporary cache after success.
    pub locator: SourceLocator,
}

#[derive(Clone)]
pub struct AudioStream {
    /// URL только на loopback-интерфейсе. Поддерживает GET, HEAD и один Range.
    pub url: String,
    pub size: u64,
    pub mime: &'static str,
    pub provider: ProviderKind,
    pub title: String,
    server: Arc<StreamServer>,
}

impl AudioStream {
    pub async fn close(&self) {
        self.server.shutdown().await;
    }
}

/// Единый протокол-независимый интерфейс. Реализации не делятся деталями
/// `soulseek-client` или `librqbit` с музыкальным загрузчиком приложения.
#[async_trait]
pub trait AudioSourceProvider: Send + Sync {
    fn kind(&self) -> ProviderKind;

    async fn search(
        &self,
        query: &SearchQuery,
        cancel: CancellationToken,
    ) -> Result<Vec<AudioCandidate>, P2pError>;

    async fn resolve(
        &self,
        locator: &SourceLocator,
        cancel: CancellationToken,
    ) -> Result<AudioCandidate, P2pError>;

    async fn download(&self, request: DownloadRequest) -> Result<DownloadedAudio, P2pError>;

    async fn stream(
        &self,
        locator: &SourceLocator,
        cancel: CancellationToken,
    ) -> Result<AudioStream, P2pError>;

    async fn shutdown(&self) -> Result<(), P2pError>;
}

pub struct HybridEngine {
    soulseek: Option<Arc<SoulseekProvider>>,
    torrent: Option<Arc<TorrentProvider>>,
}

impl HybridEngine {
    /// Soulseek не обязателен: без логина/пароля движок работает только с magnet.
    pub async fn new(settings: &Settings) -> Result<Self, P2pError> {
        Self::restricted(settings, true, true).await
    }

    async fn restricted(settings: &Settings, slsk: bool, trackers: bool) -> Result<Self, P2pError> {
        let cache = crate::appinfo::data_dir().join("p2p");
        tokio::fs::create_dir_all(&cache).await?;
        let soulseek = if !slsk { None } else { match SoulseekProvider::new(settings, cache.join("soulseek")).await {
            Ok(provider) => {
                info!("Soulseek provider enabled");
                Some(Arc::new(provider))
            }
            Err(P2pError::Configuration(message)) => {
                info!(reason = %message, "Soulseek disabled; engine is magnet-only");
                None
            }
            Err(e) => return Err(e),
        }};
        let torrent = if trackers {
            Some(Arc::new(TorrentProvider::new(settings, cache.join("torrent")).await?))
        } else { None };
        Ok(Self { soulseek, torrent })
    }

    pub fn soulseek(&self) -> Option<Arc<dyn AudioSourceProvider>> {
        self.soulseek
            .clone()
            .map(|p| p as Arc<dyn AudioSourceProvider>)
    }

    pub fn torrent(&self) -> Arc<dyn AudioSourceProvider> {
        // Public constructors always provide BitTorrent. Restricted instances stay private.
        self.torrent.clone().expect("standalone torrent provider")
    }

    fn tracker(&self) -> Result<&TorrentProvider, P2pError> {
        self.torrent.as_deref().ok_or(P2pError::Cancelled)
    }

    fn provider(&self, kind: &ProviderKind) -> Result<Arc<dyn AudioSourceProvider>, P2pError> {
        match kind {
            ProviderKind::Soulseek => self
                .soulseek
                .clone()
                .map(|p| p as Arc<dyn AudioSourceProvider>)
                .ok_or_else(|| {
                    P2pError::Configuration(
                        "Soulseek не настроен: укажите логин и пароль в настройках музыки".into(),
                    )
                }),
            ProviderKind::BitTorrent => self.torrent.clone().map(|p| p as Arc<dyn AudioSourceProvider>).ok_or(P2pError::Cancelled),
        }
    }

    /// Magnet/файл из раздачи выбирается напрямую; текстовый поиск идёт в Soulseek.
    pub async fn resolve(
        &self,
        locator: &SourceLocator,
        cancel: CancellationToken,
    ) -> Result<AudioCandidate, P2pError> {
        self.provider(&provider_of(locator))?
            .resolve(locator, cancel)
            .await
    }

    /// BitTorrent не имеет поиска по названию: это осознанное ограничение,
    /// а не скрытый вызов внешнего torrent-index.
    pub async fn search(
        &self,
        query: &SearchQuery,
        cancel: CancellationToken,
    ) -> Result<Vec<AudioCandidate>, P2pError> {
        match &self.soulseek {
            Some(soulseek) => soulseek.search(query, cancel).await,
            None => Err(P2pError::Configuration(
                "Soulseek не настроен: текстовый поиск FLAC недоступен".into(),
            )),
        }
    }

    pub async fn download(&self, request: DownloadRequest) -> Result<DownloadedAudio, P2pError> {
        self.provider(&provider_of(&request.locator))?
            .download(request)
            .await
    }

    pub async fn stream(
        &self,
        locator: &SourceLocator,
        cancel: CancellationToken,
    ) -> Result<AudioStream, P2pError> {
        self.provider(&provider_of(locator))?
            .stream(locator, cancel)
            .await
    }

    /// Все FLAC-файлы magnet-раздачи (для музыкального загрузчика).
    pub async fn torrent_files(
        &self,
        magnet: &str,
        torrent_url: Option<&str>,
        cancel: CancellationToken,
    ) -> Result<Vec<TorrentFile>, P2pError> {
        self.tracker()?.flac_list(magnet, torrent_url, &cancel).await
    }

    pub async fn shutdown(&self) {
        if let Some(soulseek) = &self.soulseek {
            if let Err(e) = soulseek.shutdown().await {
                warn!(error = %e, "Soulseek shutdown failed");
            }
        }
        if let Some(torrent) = &self.torrent {
            if let Err(e) = torrent.shutdown().await {
                warn!(error = %e, "BitTorrent shutdown failed");
            }
        }
    }
}

pub fn provider_of(locator: &SourceLocator) -> ProviderKind {
    match locator {
        SourceLocator::Soulseek { .. } => ProviderKind::Soulseek,
        SourceLocator::Torrent { .. } => ProviderKind::BitTorrent,
    }
}

pub fn is_magnet(value: &str) -> bool {
    value
        .trim_start()
        .get(..7)
        .is_some_and(|s| s.eq_ignore_ascii_case("magnet:"))
}

/// Ссылка выбранного файла раздачи: `magnet:…#file=<нулевой индекс>` либо
/// `torrent:<url-encoded magnet>#file=<индекс>`. Индекс — именно из списка файлов
/// метаданных librqbit, не номер трека альбома.
pub fn torrent_locator(input: &str) -> Result<SourceLocator, P2pError> {
    let input = input.trim();
    let (base, file) = input
        .split_once("#file=")
        .map_or((input, None), |(a, b)| (a, Some(b)));
    let index = match file {
        Some(v) => Some(v.parse::<usize>().map_err(|_| {
            P2pError::InvalidInput("индекс файла раздачи должен быть числом".into())
        })?),
        None => None,
    };
    let magnet = if let Some(encoded) = base.strip_prefix("torrent:") {
        percent_decode(encoded)?
    } else {
        base.to_string()
    };
    if !is_magnet(&magnet) {
        return Err(P2pError::InvalidInput("ожидалась magnet-ссылка".into()));
    }
    let file_index = index
        .or_else(|| magnet_param(&magnet, "so").and_then(|v| v.parse().ok()))
        .unwrap_or(0);
    // `xs` — прямая .torrent-ссылка в magnet: качаем метаданные по HTTPS.
    let torrent_url = magnet_param(&magnet, "xs")
        .filter(|u| u.starts_with("https://") || u.starts_with("http://"));
    Ok(SourceLocator::Torrent {
        magnet,
        file_index,
        torrent_url,
    })
}

pub fn locator_url(locator: &SourceLocator) -> String {
    match locator {
        SourceLocator::Soulseek {
            username,
            remote_filename,
            size,
        } => {
            format!(
                "slsk:{}#{}#{}",
                percent_encode(username),
                percent_encode(remote_filename),
                size
            )
        }
        SourceLocator::Torrent {
            magnet, file_index, ..
        } => {
            format!("torrent:{}#file={file_index}", percent_encode(magnet))
        }
    }
}

/// Жёсткий таймаут на получение метаданных раздачи при поиске трека:
/// мёртвый торрент не должен стопорить очередь загрузки.
const TRACKER_META_TIMEOUT: Duration = Duration::from_secs(20);

/// Задержка перед стартом следующего кандидата в ступенчатой гонке
/// [`stream_soulseek`]: топовые пиры часто висят в очереди или за CGNAT,
/// и последовательный перебор слишком долго держит старт трека.
const HEDGE_DELAY: Duration = Duration::from_millis(3500);

/// Максимум одновременных попыток в ступенчатой гонке [`stream_soulseek`].
const MAX_PARALLEL_HEDGES: usize = 3;

/// FLAC, открытый для сохранения через локальный HTTP Range и FFmpeg.
#[derive(Clone)]
pub struct StreamedAudio {
    pub stream: AudioStream,
    pub source_description: String,
    pub locator: SourceLocator,
    /// Секция трека внутри целого образа (CUE+FLAC/WV/APE). Обычный поток —
    /// `None`: он отдаётся как есть (`-c:a copy`).
    pub section: Option<AudioSection>,
}

/// Границы трека из CUE-листа внутри целого образа: start — INDEX 01,
/// end — INDEX 01 следующего трека того же файла, у последнего трека — `None`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AudioSection {
    pub start_sec: f64,
    pub end_sec: Option<f64>,
}

impl StreamedAudio {
    fn new(stream: AudioStream, locator: SourceLocator) -> Self {
        Self::with_section(stream, locator, None)
    }

    fn with_section(
        stream: AudioStream,
        locator: SourceLocator,
        section: Option<AudioSection>,
    ) -> Self {
        let source_description = format!("{} / {}", stream.provider, stream.title);
        Self {
            stream,
            source_description,
            locator,
            section,
        }
    }
}

/// Для музыкального загрузчика: Soulseek — точное совпадение трека.
/// `owner` — URL карточки очереди, которой принадлежит возобновляемый кэш.
pub async fn stream_soulseek(
    query: &SearchQuery,
    cancel: CancellationToken,
    owner: &str,
) -> Result<StreamedAudio, P2pError> {
    stream_slsk_with(engine().await?, query, cancel, owner).await
}

async fn stream_slsk_with(engine: Arc<HybridEngine>, query: &SearchQuery, cancel: CancellationToken, owner: &str) -> Result<StreamedAudio, P2pError> {
    let mut last_error = P2pError::NotFound(format!("FLAC «{}» не найден", query.text()));
    if let Some(soulseek) = engine.soulseek.clone() {
        match soulseek.search_with_stats(query, cancel.clone()).await {
            Ok((candidates, _stats)) if !candidates.is_empty() => {
                // Ступенчатая гонка: кандидат #1 стартует сразу, #2 — через
                // [`HEDGE_DELAY`], #3 — ещё через [`HEDGE_DELAY`] (максимум
                // [`MAX_PARALLEL_HEDGES`] попыток в полёте). Первый Ok
                // побеждает, остальные попытки отменяются.
                let mut iter = candidates.iter().enumerate();
                let mut in_flight: FuturesUnordered<
                    Pin<Box<dyn Future<Output = (usize, Result<AudioStream, P2pError>)> + Send>>,
                > = FuturesUnordered::new();
                // Токен каждой запущенной попытки: у проигравших отменяем,
                // токен победителя не трогаем — он нужен для фоновой докачки.
                let mut tokens: Vec<Option<CancellationToken>> = Vec::new();

                // Старт флагмана — сразу, без ожидания таймера.
                if let Some((idx, candidate)) = iter.next() {
                    let (token, future) = start_soulseek_attempt(
                        engine.clone(),
                        idx,
                        candidate.locator.clone(),
                        &cancel,
                        owner,
                    );
                    tokens.push(Some(token));
                    in_flight.push(future);
                }
                let hedge_sleep = tokio::time::sleep(HEDGE_DELAY);
                tokio::pin!(hedge_sleep);
                loop {
                    tokio::select! {
                        biased;

                        _ = cancel.cancelled() => {
                            for token in tokens.iter().flatten() {
                                token.cancel();
                            }
                            return Err(P2pError::Cancelled);
                        }
                        Some((idx, result)) = in_flight.next(), if !in_flight.is_empty() => {
                            match result {
                                Ok(stream) => {
                                    // Победитель: отменяем все попытки, кроме его.
                                    for (i, token) in tokens.iter().enumerate() {
                                        if i != idx {
                                            if let Some(token) = token {
                                                token.cancel();
                                            }
                                        }
                                    }
                                    return Ok(StreamedAudio::new(
                                        stream,
                                        candidates[idx].locator.clone(),
                                    ));
                                }
                                Err(e) => {
                                    if let Some(token) = tokens[idx].take() {
                                        token.cancel();
                                    }
                                    warn!(candidate = %candidates[idx].remote_path, error = %e, "Soulseek candidate failed");
                                    cleanup_locator(&candidates[idx].locator).await;
                                    last_error = e;
                                    if in_flight.is_empty() {
                                        // Все попытки в полёте упали: следующий
                                        // кандидат стартует немедленно, без таймера.
                                        match iter.next() {
                                            Some((idx, candidate)) => {
                                                let (token, future) = start_soulseek_attempt(
                                                    engine.clone(),
                                                    idx,
                                                    candidate.locator.clone(),
                                                    &cancel,
                                                    owner,
                                                );
                                                tokens.push(Some(token));
                                                in_flight.push(future);
                                                hedge_sleep.as_mut().reset(
                                                    tokio::time::Instant::now() + HEDGE_DELAY,
                                                );
                                            }
                                            None => break,
                                        }
                                    }
                                }
                            }
                        }
                        _ = &mut hedge_sleep, if in_flight.len() < MAX_PARALLEL_HEDGES => {
                            // Очередной «хедж»: следующий кандидат в параллель.
                            if let Some((idx, candidate)) = iter.next() {
                                let (token, future) = start_soulseek_attempt(
                                    engine.clone(),
                                    idx,
                                    candidate.locator.clone(),
                                    &cancel,
                                    owner,
                                );
                                tokens.push(Some(token));
                                in_flight.push(future);
                            }
                            hedge_sleep
                                .as_mut()
                                .reset(tokio::time::Instant::now() + HEDGE_DELAY);
                        }
                    }
                }
            }
            // Пустой список кандидатов — обычная «не найдено», но с цифрами
            // для журнала GUI: пользователь должен понимать, что искать
            // снова — нормально, поиск Soulseek идёт волнами.
            Ok((_, stats)) => {
                let reason = if stats.responses == 0 {
                    "пиры не ответили за окно поиска".to_string()
                } else {
                    format!(
                        "ответили пиры: {}, подходящих FLAC: {}",
                        stats.responses, stats.found
                    )
                };
                last_error = P2pError::NotFound(format!(
                    "FLAC «{}» не найден: Soulseek: {reason} (поиск идёт волнами — попробуйте перекачать позже)",
                    query.text()
                ));
            }
            Err(e) => warn!(error = %e, "Soulseek search failed"),
        }
    }
    Err(last_error)
}

/// Запуск одной попытки ступенчатой гонки [`stream_soulseek`]: кэш
/// регистрируется при старте, у каждой попытки свой дочерний токен —
/// отмена мёртвого пира гарантированно закрывает его файл на Windows
/// до cleanup_locator. Возвращает токен вместе с future, отдающей индекс
/// кандидата и результат.
fn start_soulseek_attempt(
    engine: Arc<HybridEngine>,
    idx: usize,
    locator: SourceLocator,
    cancel: &CancellationToken,
    owner: &str,
) -> (
    CancellationToken,
    Pin<Box<dyn Future<Output = (usize, Result<AudioStream, P2pError>)> + Send>>,
) {
    let token = cancel.child_token();
    let future = {
        let token = token.clone();
        let cancel = cancel.clone();
        let owner = owner.to_string();
        Box::pin(async move {
            let result = async {
                register_cache_async(owner, locator.clone(), cancel.clone()).await?;
                engine.stream(&locator, token).await
            }.await;
            (idx, result)
        })
    };
    (token, future)
}

async fn register_cache_async(owner: String, locator: SourceLocator, cancel: CancellationToken) -> Result<(), P2pError> {
    let worker_cancel = cancel.clone();
    let task = tokio::task::spawn_blocking(move || {
        let db = crate::db::Db::global().map_err(|e| P2pError::Other(e.to_string()))?;
        cache::register_in(db, &crate::appinfo::data_dir().join("p2p"), &owner, &locator, Some(&worker_cancel))
    });
    tokio::select! {
        _ = cancel.cancelled() => Err(P2pError::Cancelled),
        result = task => result.map_err(|e| P2pError::Other(format!("P2P cache registration failed: {e}")))?,
    }
}

/// Для музыкального загрузчика: торрент-трекеры (apibay) — раздачи
/// «Artist - Album», файл трека выбирается по названию. Метаданные каждой
/// раздачи — с жёстким таймаутом [`TRACKER_META_TIMEOUT`], чтобы мёртвый
/// торрент не стопорил очередь.
pub async fn stream_tracker_track(
    query: &SearchQuery,
    cancel: CancellationToken,
    owner: &str,
) -> Result<StreamedAudio, P2pError> {
    stream_tracker_with(engine().await?, query, cancel, owner).await
}

async fn stream_tracker_with(engine: Arc<HybridEngine>, query: &SearchQuery, cancel: CancellationToken, owner: &str) -> Result<StreamedAudio, P2pError> {
    let text = query.text();
    if text.is_empty() {
        return Err(P2pError::NotFound("пустой запрос".into()));
    }
    let album_text = query
        .album
        .as_deref()
        .map(str::trim)
        .filter(|album| !album.is_empty())
        .map(|album| format!("{} {album}", query.artist.trim()));
    let mut hits = if let Some(album) = album_text.as_deref() {
        trackers::search_trackers(album, TRACKER_META_TIMEOUT)?
    } else {
        Vec::new()
    };
    if hits.is_empty() && album_text.as_deref() != Some(text.as_str()) {
        hits = trackers::search_trackers(&text, TRACKER_META_TIMEOUT)?;
    }
    let mut last_error = P2pError::NotFound(format!("FLAC «{text}» на трекерах не найден"));
    for hit in hits.iter().take(3) {
        if cancel.is_cancelled() {
            return Err(P2pError::Cancelled);
        }
        tracing::debug!(torrent = %hit.name, seeders = hit.seeders, "tracker candidate");
        let candidate_locator = SourceLocator::Torrent {
            magnet: hit.magnet.clone(),
            file_index: 0,
            torrent_url: hit.torrent_url.clone(),
        };
        register_cache_async(owner.to_string(), candidate_locator.clone(), cancel.clone()).await?;
        // Метаданные с таймаутом: мёртвая раздача пропускается, очередь не ждёт.
        // Все файлы (не только FLAC): CUE-лист и образы WV/APE в списке нужны.
        let meta = tokio::time::timeout(
            TRACKER_META_TIMEOUT,
            engine
                .tracker()?
                .all_files(&hit.magnet, hit.torrent_url.as_deref(), &cancel),
        );
        let files = match meta.await {
            Ok(Ok(f)) => f,
            Ok(Err(P2pError::Cancelled)) => return Err(P2pError::Cancelled),
            Ok(Err(e)) => {
                warn!(torrent = %hit.name, error = %e, "tracker metadata failed");
                cleanup_locator(&candidate_locator).await;
                continue;
            }
            Err(_) => {
                warn!(torrent = %hit.name, timeout = ?TRACKER_META_TIMEOUT, "tracker metadata timed out");
                cleanup_locator(&candidate_locator).await;
                continue;
            }
        };
        let Some(index) = pick_track_file(query, &files) else {
            // Пофайлового FLAC нет: пробуем CUE + образ (FLAC/WV/APE).
            match stream_cue_image(
                &engine,
                query,
                &hit.magnet,
                hit.torrent_url.as_deref(),
                &files,
                owner,
                &cancel,
            )
            .await
            {
                Ok(audio) => return Ok(audio),
                Err(P2pError::Cancelled) => return Err(P2pError::Cancelled),
                Err(e) => {
                    warn!(torrent = %hit.name, error = %e, "tracker CUE+image fallback failed");
                    last_error = e;
                    cleanup_locator(&candidate_locator).await;
                    continue;
                }
            }
        };
        let locator = SourceLocator::Torrent {
            magnet: hit.magnet.clone(),
            file_index: index,
            torrent_url: hit.torrent_url.clone(),
        };
        register_cache_async(owner.to_string(), locator.clone(), cancel.clone()).await?;
        match engine.stream(&locator, cancel.clone()).await {
            Ok(stream) => return Ok(StreamedAudio::new(stream, locator)),
            Err(P2pError::Cancelled) => return Err(P2pError::Cancelled),
            Err(e) => {
                warn!(torrent = %hit.name, error = %e, "tracker candidate failed");
                cleanup_locator(&locator).await;
                last_error = e;
            }
        }
    }
    Err(last_error)
}

/// Сколько CUE-кандидатов одной раздачи пробуем, прежде чем сдаться.
const MAX_CUE_TRIES: usize = 3;

/// Fallback «CUE + образ» (FLAC/WV/APE), когда пофайлового FLAC в раздаче
/// нет: качаем только крошечный CUE, выбираем трек запроса (название +
/// длительность ±3 с) и стримим через существующий Range FileStream только
/// его образ. Дискография и чужие файлы с диска не качаются.
async fn stream_cue_image(
    engine: &Arc<HybridEngine>,
    query: &SearchQuery,
    magnet: &str,
    torrent_url: Option<&str>,
    files: &[TorrentFile],
    owner: &str,
    cancel: &CancellationToken,
) -> Result<StreamedAudio, P2pError> {
    let mut last_error = P2pError::NotFound("в раздаче нет подходящей пары CUE + образ".into());
    for cue_index in cue::cue_candidates(files).into_iter().take(MAX_CUE_TRIES) {
        if cancel.is_cancelled() {
            return Err(P2pError::Cancelled);
        }
        let cue_locator = SourceLocator::Torrent {
            magnet: magnet.to_string(),
            file_index: cue_index,
            torrent_url: torrent_url.map(str::to_string),
        };
        register_cache_async(owner.to_string(), cue_locator.clone(), cancel.clone()).await?;
        let bytes = match engine.tracker()?.small_file_bytes(&cue_locator, cancel).await {
            Ok(bytes) => bytes,
            Err(e) => {
                warn!(file_index = cue_index, error = %e, "CUE download failed");
                last_error = e;
                continue;
            }
        };
        let sheet = match cue::parse(&bytes) {
            Ok(sheet) => sheet,
            Err(e) => {
                warn!(file_index = cue_index, error = %e, "CUE parse failed");
                last_error = e;
                continue;
            }
        };
        let duration = query.duration.map(|d| d.as_secs_f64());
        let Some(track) = sheet.match_track(&query.artist, &query.title, duration) else {
            last_error = P2pError::NotFound("в CUE-листе нет трека запроса".into());
            continue;
        };
        let Some(image_index) = cue::image_for_cue(files, cue_index, track) else {
            last_error = P2pError::NotFound("для CUE не нашёлся файл-образ".into());
            continue;
        };
        info!(
            file_index = image_index,
            track = track.number,
            start = track.start_sec,
            "CUE+image: стримим только образ выбранного трека"
        );
        let locator = SourceLocator::Torrent {
            magnet: magnet.to_string(),
            file_index: image_index,
            torrent_url: torrent_url.map(str::to_string),
        };
        register_cache_async(owner.to_string(), locator.clone(), cancel.clone()).await?;
        match engine.stream(&locator, cancel.clone()).await {
            Ok(stream) => {
                return Ok(StreamedAudio::with_section(
                    stream,
                    locator,
                    Some(AudioSection {
                        start_sec: track.start_sec,
                        end_sec: track.end_sec,
                    }),
                ));
            }
            Err(P2pError::Cancelled) => return Err(P2pError::Cancelled),
            Err(e) => {
                warn!(file_index = image_index, error = %e, "CUE image stream failed");
                cleanup_locator(&locator).await;
                last_error = e;
            }
        }
    }
    Err(last_error)
}

static ENGINE: OnceLock<Mutex<Option<Arc<HybridEngine>>>> = OnceLock::new();
static LOGGER: OnceLock<()> = OnceLock::new();
static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();

/// Общий multi-thread runtime процесса. Синхронная очередь приложения вызывает
/// P2P через [`block_on`], не создавая свой runtime на каждый трек.
pub fn runtime() -> &'static tokio::runtime::Runtime {
    RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("запустить Tokio runtime для P2P")
    })
}

/// Синхронный вызов асинхронного P2P-API из потоков очереди (std::thread).
pub fn block_on<T>(future: impl std::future::Future<Output = T>) -> T {
    runtime().block_on(future)
}

fn init_logging() {
    LOGGER.get_or_init(|| {
        let filter =
            tracing_subscriber::EnvFilter::try_from_env("VGD_P2P_LOG").unwrap_or_else(|_| {
                tracing_subscriber::EnvFilter::new(
                    "vgd_core::p2p=info,soulseek_client=warn,librqbit=warn",
                )
            });
        if let Err(e) = tracing_subscriber::fmt()
            .with_env_filter(filter)
            .with_target(false)
            .try_init()
        {
            eprintln!("P2P logger: {e}");
        }
    });
}

/// Общий runtime и сессии на процесс. При смене логина Soulseek в настройках
/// сессия создаётся заново, а старая закрывается.
#[derive(Default)]
struct PlayerSlots<T> {
    slsk: Option<T>,
    trackers: Option<T>,
}

impl<T> PlayerSlots<T> {
    fn restrict(&mut self, slsk: bool, trackers: bool) -> [Option<T>; 2] {
        [if slsk {None} else {self.slsk.take()}, if trackers {None} else {self.trackers.take()}]
    }
    fn slot(&mut self, slsk: bool) -> &mut Option<T> {
        if slsk { &mut self.slsk } else { &mut self.trackers }
    }
}

static PLAYER: Mutex<PlayerSlots<Arc<HybridEngine>>> = Mutex::const_new(PlayerSlots {slsk:None, trackers:None});

pub async fn restrict_player(slsk: bool, trackers: bool) {
    let mut slots = PLAYER.lock().await;
    for engine in slots.restrict(slsk,trackers).into_iter().flatten() {
        engine.shutdown().await;
    }
}

pub(crate) async fn player_stream(settings:&Settings, slsk:bool, query:&SearchQuery, cancel:CancellationToken, owner:&str) -> Result<StreamedAudio,P2pError> {
    let engine = {
        let mut slots=PLAYER.lock().await;
        let slot=slots.slot(slsk);
        if slot.is_none() {
            *slot=Some(Arc::new(HybridEngine::restricted(settings,slsk,!slsk).await?));
        }
        slot.clone().ok_or(P2pError::Cancelled)?
    };
    if slsk {stream_slsk_with(engine,query,cancel,owner).await}
    else {stream_tracker_with(engine,query,cancel,owner).await}
}

#[test]
fn peer_policy_lazy_reuse_and_shutdown() {
    let mut slots=PlayerSlots::<Arc<()>>::default();
    for slsk in [true,false] {
        let instance=slots.slot(slsk).get_or_insert_with(Default::default).clone();
        assert!(slots.slot(!slsk).is_none());
        assert!(Arc::ptr_eq(&instance,slots.slot(slsk).get_or_insert_with(Default::default)));
        drop(slots.restrict(!slsk,slsk));
        assert_eq!(Arc::strong_count(&instance),1);
    }
}

pub async fn engine() -> Result<Arc<HybridEngine>, P2pError> {
    init_logging();
    let lock = ENGINE.get_or_init(|| Mutex::new(None));
    let mut slot = lock.lock().await;
    if let Some(e) = slot.as_ref() {
        return Ok(e.clone());
    }
    let settings = Settings::load();
    let created = HybridEngine::new(&settings).await?;
    let created = Arc::new(created);
    *slot = Some(created.clone());
    info!("hybrid P2P engine initialized");
    #[cfg(target_os = "android")]
    {
        let engine = created.clone();
        tokio::spawn(async move { cleanup_orphans(engine).await; });
    }
    Ok(created)
}

async fn current_engine() -> Option<Arc<HybridEngine>> {
    ENGINE.get()?.lock().await.clone()
}

/// Remove temporary data after a completed track or magnet task.
pub async fn cleanup_locator(locator: &SourceLocator) {
    let locator = locator.clone();
    let task = tokio::spawn(async move {
        let engine = current_engine().await;
        cleanup_unowned(&locator, engine).await
    });
    let _ = task.await;
}

async fn cleanup_unowned(locator: &SourceLocator, engine: Option<Arc<HybridEngine>>) {
    let root = crate::appinfo::data_dir().join("p2p");
    let key = cache::entry_key(locator);
    let acquire = tokio::task::spawn_blocking(move || -> Result<_, P2pError> {
        let db = crate::db::Db::global().map_err(|e| P2pError::Other(e.to_string()))?;
        let Some((lock, checked)) = cache::lock_unowned_in(db, &root, &key)? else { return Ok(None) };
        Ok(Some((db, root, key, lock, checked)))
    }).await;
    let (db, root, key, lock, checked) = match acquire {
        Ok(Ok(Some(state))) => state,
        Ok(Ok(None)) => return,
        Ok(Err(error)) => { warn!(error = %error, "P2P guarded cache cleanup stopped safely"); return; }
        Err(error) => { warn!(error = %error, "P2P guarded cache cleanup worker failed"); return; }
    };
    if let Err(e) = remove_physical(&root, &checked, engine).await {
        warn!(error = %e, "P2P cache cleanup failed");
        drop(lock);
        return;
    }
    let path = cache::cache_path(&root, &checked);
    match tokio::fs::try_exists(&path).await {
        Ok(false) => if let Err(error) = cache::forget(db, &key) {
            warn!(error = %error, "P2P tombstone cleanup failed");
        },
        Ok(true) => warn!(path = %path.display(), "P2P cache still exists after cleanup"),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => if let Err(error) = cache::forget(db, &key) {
            warn!(error = %error, "P2P tombstone cleanup failed");
        },
        Err(e) => warn!(path = %path.display(), error = %e, "P2P cache verification failed"),
    }
    drop(lock);
}

async fn remove_physical(root: &std::path::Path, locator: &SourceLocator, engine: Option<Arc<HybridEngine>>) -> std::io::Result<()> {
    let path = cache::cache_path(root, locator);
    match locator {
        SourceLocator::Soulseek { .. } => {
            match tokio::fs::remove_file(&path).await { Ok(()) => {}, Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}, Err(e) => return Err(e) }
        }
        SourceLocator::Torrent { magnet, .. } => {
            if let Some(engine) = engine {
                if let Some(torrent) = &engine.torrent { torrent.cleanup(magnet).await; }
            } else {
                match tokio::fs::remove_dir_all(&path).await { Ok(()) => {}, Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}, Err(e) => return Err(e) }
            }
        }
    }
    Ok(())
}

/// Final cancellation/removal of a queue card. Pause deliberately never calls this.
pub fn cleanup_owner_async(owner: String) {
    if owner.is_empty() {
        return;
    }
    let root = crate::appinfo::data_dir().join("p2p");
    let db = match crate::db::Db::global() { Ok(db) => db, Err(e) => { warn!(error = %e, "P2P owner release failed"); return; } };
    let released = (|| {
        let _lock = cache::lifecycle_lock_in(&root, None)?;
        cache::import_legacy_in(db, &root)?;
        cache::release(db, &owner)
    })();
    let released = match released { Ok(rows) => rows, Err(e) => { warn!(error = %e, "P2P owner release failed"); return; } };
    runtime().spawn(async move {
        for entry in released {
            if let Ok(locator) = cache::checked_locator_for_cleanup(&entry) {
                cleanup_locator(&locator).await;
            }
        }
    });
}

#[cfg(target_os = "android")]
async fn cleanup_orphans(engine: Arc<HybridEngine>) {
    let root = crate::appinfo::data_dir().join("p2p");
    let setup = tokio::task::spawn_blocking(move || {
        let db = crate::db::Db::global().map_err(|e| P2pError::Other(crate::tr_format!(
            "База кэша P2P недоступна: {}",
            "P2P cache database unavailable: {}",
            e
        )))?;
        let lock = cache::lifecycle_lock_in(&root, None)?;
        cache::import_legacy_in(db, &root)?;
        let Some(released) = crate::db::release_android_p2p_orphans(db)
            .map_err(|e| P2pError::Other(e.to_string()))?
        else {
            // The queue was never imported: do not treat it as an authoritative empty list.
            return Ok::<_, P2pError>(None);
        };
        let released = released
            .into_iter()
            .map(|entry| {
                let locator = cache::checked_locator_for_cleanup(&entry)?;
                Ok((entry.entry_key, locator))
            })
            .collect::<Result<Vec<_>, P2pError>>()?;
        let retained = cache::retained(db)?.into_iter().map(|entry| {
            let locator = cache::checked_locator_for_cleanup(&entry)?;
            Ok(cache::cache_path(&root, &locator))
        }).collect::<Result<HashSet<_>, P2pError>>()?;
        Ok(Some((db, root, lock, released, retained)))
    }).await;
    let (db, root, lock, released, retained) = match setup {
        Ok(Ok(Some(state))) => state,
        Ok(Ok(None)) => return,
        Ok(Err(error)) => { warn!(error = %error, "P2P startup cleanup stopped safely"); return; }
        Err(error) => { warn!(error = %error, "P2P startup cleanup worker failed"); return; }
    };
    let mut protected = retained;
    for (key, locator) in released {
        let path = cache::cache_path(&root, &locator);
        let removed = remove_physical(&root, &locator, Some(engine.clone())).await;
        match (removed, tokio::fs::try_exists(&path).await) {
            (Ok(()), Ok(false)) => {
                if let Err(error) = cache::forget(db, &key) {
                    warn!(error = %error, "P2P tombstone cleanup failed");
                    protected.insert(path);
                }
            }
            (Err(error), _) => {
                warn!(path = %path.display(), error = %error, "P2P known cache cleanup failed");
                protected.insert(path);
            }
            (_, Ok(true)) => {
                warn!(path = %path.display(), "P2P known cache still exists after cleanup");
                protected.insert(path);
            }
            (_, Err(error)) => {
                warn!(path = %path.display(), error = %error, "P2P known cache state uncertain");
                protected.insert(path);
            }
        }
    }
    for (dir, is_dir) in [
        (root.join("soulseek").join("stream-cache"), false),
        (root.join("torrent"), true),
    ] {
        let mut entries = match tokio::fs::read_dir(&dir).await {
            Ok(entries) => entries,
            Err(error) => {
                warn!(path = %dir.display(), error = %error, "P2P unknown cache scan failed");
                continue;
            }
        };
        loop {
            let entry = match entries.next_entry().await {
                Ok(Some(entry)) => entry,
                Ok(None) => break,
                Err(e) => {
                    warn!(path = %dir.display(), error = %e, "P2P orphan scan failed");
                    break;
                }
            };
            let path = entry.path();
            if protected.contains(&path) {
                continue;
            }
            let result = if is_dir {
                tokio::fs::remove_dir_all(&path).await
            } else {
                tokio::fs::remove_file(&path).await
            };
            if let Err(e) = result {
                if e.kind() != std::io::ErrorKind::NotFound {
                    warn!(path = %path.display(), error = %e, "P2P orphan cleanup failed");
                }
            }
        }
    }
    drop(lock);
}

/// Вызов приложения при изменении настроек/выходе. Сам runtime остаётся общим.
pub async fn shutdown_engine() {
    if let Some(lock) = ENGINE.get() {
        let old = lock.lock().await.take();
        if let Some(e) = old {
            e.shutdown().await;
        }
    }
}

pub(crate) async fn cancellable<T>(
    future: impl std::future::Future<Output = T>,
    cancel: &CancellationToken,
) -> Result<T, P2pError> {
    tokio::select! {
        biased;
        _ = cancel.cancelled() => Err(P2pError::Cancelled),
        value = future => Ok(value),
    }
}

pub(crate) fn magnet_param(magnet: &str, key: &str) -> Option<String> {
    let query = magnet.split_once('?')?.1;
    url::form_urlencoded::parse(query.split('#').next().unwrap_or("").as_bytes())
        .find_map(|(k, v)| (k == key).then_some(v.into_owned()))
}

/// Stable, filesystem-safe identity shared by all file locators of one torrent.
pub(crate) fn torrent_cache_key(magnet: &str) -> String {
    let info_hash = magnet_param(magnet, "xt")
        .and_then(|value| value.rsplit(':').next().map(str::to_string))
        .filter(|value| {
            matches!(value.len(), 32 | 40) && value.bytes().all(|b| b.is_ascii_alphanumeric())
        });
    if let Some(info_hash) = info_hash {
        return info_hash.to_ascii_lowercase();
    }
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(magnet.as_bytes());
    digest[..20].iter().map(|b| format!("{b:02x}")).collect()
}

/// Associate resumable data with a persistent queue URL before transfer starts.
pub fn register_cache(owner: &str, locator: &SourceLocator) -> Result<(), P2pError> {
    cache::register(owner, locator)
}

pub(crate) async fn register_cache_async_for_downloader(owner: &str, locator: SourceLocator, cancel: CancellationToken) -> Result<(), P2pError> {
    register_cache_async(owner.to_string(), locator, cancel).await
}

/// Адрес локального SOCKS5-прокси из настроек: `127.0.0.1:10808`,
/// `socks5://127.0.0.1:10808` или `socks5://user:pass@host:port`.
/// Один и тот же прокси обслуживает Soulseek и BitTorrent.
#[derive(Clone, Debug)]
pub(crate) struct SocksEndpoint {
    pub host: String,
    pub port: u16,
    pub username: Option<String>,
    pub password: Option<String>,
}

/// Хитрый момент: приложение ставят несколько человек, и не у всех прокси
/// на одном порту. Авто-детект находит локальный SOCKS5 сам: проверяет
/// известные порты и LISTENING-порты локальных прокси-процессов настоящим
/// SOCKS5-рукопожатием + тестовым CONNECT наружу. Явная настройка приоритетна.
static DETECTED_SOCKS: tokio::sync::Mutex<Option<Option<SocksEndpoint>>> =
    tokio::sync::Mutex::const_new(None);

/// Разрешить адрес прокси для P2P: явная настройка либо авто-детект.
pub(crate) async fn resolve_p2p_socks(
    settings: &Settings,
) -> Result<Option<SocksEndpoint>, P2pError> {
    if !settings.p2p_socks.trim().is_empty() {
        return SocksEndpoint::parse_setting(&settings.p2p_socks);
    }
    // Авто: один поиск на процесс.
    let mut slot = DETECTED_SOCKS.lock().await;
    if slot.is_none() {
        *slot = Some(detect_local_socks().await);
    }
    let detected = slot.as_ref().unwrap().clone();
    if let Some(socks) = &detected {
        info!(host = %socks.host, port = socks.port, "P2P: найден локальный SOCKS5-прокси (авто)");
    }
    Ok(detected)
}

/// Порты, на которых обычно сидят локальные SOCKS5 прокси (порядок = приоритет).
const SOCKS_PROBE_PORTS: [u16; 10] = [
    10808, 2080, 7890, 1080, 20170, 10801, 10805, 10806, 10807, 10809,
];

/// Найти работающий локальный SOCKS5. Только loopback: наружу пробрасывать
/// чужие прокси нельзя. Сбоям и отсутствию прокси соответствует `None` —
/// P2P тогда работает напрямую, как раньше.
async fn detect_local_socks() -> Option<SocksEndpoint> {
    if cfg!(not(target_os = "windows")) {
        // На Android поиск портов чужих приложений не работает — только ручная настройка.
        return None;
    }
    let mut ports: Vec<u16> = SOCKS_PROBE_PORTS.to_vec();
    ports.extend(listening_loopback_ports().await);
    ports.sort_unstable();
    ports.dedup();
    for port in ports {
        if let Some(endpoint) = verify_socks_endpoint("127.0.0.1", port).await {
            return Some(endpoint);
        }
    }
    None
}

/// Все TCP-порты, слушаемые на loopback (`netstat -ano`), — кандидаты на прокси.
async fn listening_loopback_ports() -> Vec<u16> {
    // tokio-process не включён в фичи ядра: netstat живёт в блокирующем потоке.
    let Ok(joined) = tokio::task::spawn_blocking(|| {
        std::process::Command::new("netstat")
            .args(["-ano", "-p", "tcp"])
            .output()
    })
    .await
    else {
        return vec![];
    };
    let Ok(output) = joined else { return vec![] };
    let text = String::from_utf8_lossy(&output.stdout);
    let mut ports = Vec::new();
    for line in text.lines() {
        // "  TCP    127.0.0.1:10808    0.0.0.0:0    LISTENING    1234"
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() >= 4 && parts[3].eq_ignore_ascii_case("LISTENING") {
            if let Some(local) = parts[1].strip_prefix("127.0.0.1:") {
                if let Ok(port) = local.parse::<u16>() {
                    ports.push(port);
                }
            }
        }
    }
    ports
}

/// Настоящее SOCKS5-рукопожатие + тестовый CONNECT наружу.
async fn verify_socks_endpoint(host: &str, port: u16) -> Option<SocksEndpoint> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut stream = tokio::time::timeout(
        Duration::from_millis(1500),
        tokio::net::TcpStream::connect((host, port)),
    )
    .await
    .ok()?
    .ok()?;
    // Greeting: версия 5, один метод, без авторизации.
    stream.write_all(&[0x05, 0x01, 0x00]).await.ok()?;
    let mut greeting = [0u8; 2];
    tokio::time::timeout(
        Duration::from_millis(1500),
        stream.read_exact(&mut greeting),
    )
    .await
    .ok()?
    .ok()?;
    if greeting != [0x05, 0x00] {
        return None;
    }
    // CONNECT 1.1.1.1:443 — проверяем, что прокси реально ходит наружу.
    stream
        .write_all(&[0x05, 0x01, 0x00, 0x01, 1, 1, 1, 1, 0x01, 0xBB])
        .await
        .ok()?;
    let mut reply = [0u8; 4];
    tokio::time::timeout(Duration::from_millis(3000), stream.read_exact(&mut reply))
        .await
        .ok()?
        .ok()?;
    if reply[0] != 0x05 || reply[1] != 0x00 {
        return None;
    }
    // Прочитать остаток ответа (bound address), чтобы соединение корректно закрыть.
    let bound_len = match reply[3] {
        0x01 => 4 + 2,
        0x03 => return None, // доменные имена нам не нужны
        0x04 => 16 + 2,
        _ => 0,
    };
    if bound_len > 0 {
        let mut bound = vec![0u8; bound_len];
        tokio::time::timeout(Duration::from_millis(1500), stream.read_exact(&mut bound))
            .await
            .ok()?
            .ok()?;
    }
    Some(SocksEndpoint {
        host: host.to_string(),
        port,
        username: None,
        password: None,
    })
}

impl SocksEndpoint {
    pub fn parse_setting(raw: &str) -> Result<Option<Self>, P2pError> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Ok(None);
        }
        let normalized = if trimmed.contains("://") {
            trimmed.replacen("socks5h://", "socks5://", 1)
        } else {
            format!("socks5://{trimmed}")
        };
        let parsed = url::Url::parse(&normalized).map_err(|e| {
            P2pError::Configuration(format!("некорректный адрес SOCKS5 прокси «{trimmed}»: {e}"))
        })?;
        if parsed.scheme() != "socks5" {
            return Err(P2pError::Configuration(format!(
                "поддерживается только схема socks5:// (получено «{}»)",
                parsed.scheme()
            )));
        }
        let host = parsed
            .host_str()
            .filter(|h| !h.is_empty())
            .ok_or_else(|| P2pError::Configuration("не указан хост SOCKS5 прокси".into()))?
            .to_string();
        let port = parsed
            .port()
            .ok_or_else(|| P2pError::Configuration("не указан порт SOCKS5 прокси".into()))?;
        let username = (!parsed.username().is_empty()).then(|| parsed.username().to_string());
        let password = parsed.password().map(str::to_string);
        Ok(Some(Self {
            host,
            port,
            username,
            password,
        }))
    }

    /// Для librqbit `ConnectionOptions::proxy_url`.
    pub fn to_socks5_url(&self) -> String {
        match (&self.username, &self.password) {
            (Some(u), Some(p)) => {
                format!(
                    "socks5://{}:{}@{}:{}",
                    percent_encode(u),
                    percent_encode(p),
                    self.host,
                    self.port
                )
            }
            (Some(u), None) => {
                format!("socks5://{}@{}:{}", percent_encode(u), self.host, self.port)
            }
            _ => format!("socks5://{}:{}", self.host, self.port),
        }
    }
}

fn percent_encode(value: &str) -> String {
    // НЕ form-urlencoded: '+' в пути/фрагменте не декодируется обратно, поэтому
    // только %XX для всех небуквенно-цифровых символов (включая '#', '\\', ':').
    percent_encoding::utf8_percent_encode(value, percent_encoding::NON_ALPHANUMERIC).to_string()
}

fn percent_decode(value: &str) -> Result<String, P2pError> {
    percent_encoding::percent_decode_str(value)
        .decode_utf8()
        .map(|v| v.into_owned())
        .map_err(|_| P2pError::InvalidInput("ссылка источника не в UTF-8".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_torrent_file_urls() {
        let l =
            torrent_locator("magnet:?xt=urn:btih:0123456789012345678901234567890123456789&so=3")
                .unwrap();
        assert!(matches!(l, SourceLocator::Torrent { file_index: 3, .. }));
        let l =
            torrent_locator("torrent:magnet%3A%3Fxt%3Durn%253Abtih%253Aabc%26dn%3DALBUM#file=2")
                .unwrap();
        assert!(matches!(l, SourceLocator::Torrent { file_index: 2, .. }));
        assert!(matches!(provider_of(&l), ProviderKind::BitTorrent));
        assert!(torrent_locator("https://example.com/a").is_err());
    }

    #[test]
    fn parses_socks_settings() {
        assert!(SocksEndpoint::parse_setting("").unwrap().is_none());
        assert!(SocksEndpoint::parse_setting("   ").unwrap().is_none());
        let e = SocksEndpoint::parse_setting("127.0.0.1:10808")
            .unwrap()
            .unwrap();
        assert_eq!(e.host, "127.0.0.1");
        assert_eq!(e.port, 10808);
        assert_eq!(e.to_socks5_url(), "socks5://127.0.0.1:10808");
        let e = SocksEndpoint::parse_setting("socks5://u:p@host:1080")
            .unwrap()
            .unwrap();
        assert_eq!(e.username.as_deref(), Some("u"));
        assert_eq!(e.password.as_deref(), Some("p"));
        assert!(SocksEndpoint::parse_setting("http://x:1").is_err());
        assert!(SocksEndpoint::parse_setting("no-port-here").is_err());
    }

    #[test]
    fn soulseek_url_round_trip_components() {
        let user = "user name";
        let file = "@@share\\Альбом\\01 song.flac";
        let url = format!("slsk:{}#{}#42", percent_encode(user), percent_encode(file));
        let url = url::Url::parse(&url).unwrap();
        assert_eq!(url.path(), "user%20name");
        assert_eq!(percent_decode(url.path()).unwrap(), user);
        assert_eq!(
            percent_decode(url.fragment().unwrap().split('#').next().unwrap()).unwrap(),
            file
        );
    }
}
