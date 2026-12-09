//! Soulseek: подключение один раз на процесс, поиск FLAC (WAV — резерв) и докачиваемые передачи.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::future::IntoFuture;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering as AtomicOrdering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use soulseek_client::soulseek_proto::peer::{File as SlskFile, SearchResponse};
use soulseek_client::transfer;
use soulseek_client::{Client, Config};
use tokio::sync::Mutex as AsyncMutex;
use tokio_util::sync::CancellationToken;
use tracing::{debug, info, warn};

use super::{
    cancellable, serve_prefix_stream, AudioCandidate, AudioSourceProvider, AudioStream,
    DownloadRequest, DownloadedAudio, P2pError, ProviderKind, SearchQuery, SourceLocator,
};
use crate::settings::Settings;
use crate::i18n::tr;
use crate::tr_format;

/// Сколько ждать новых ответов поиска, прежде чем решить, что их больше не будет.
/// Многие пиры отвечают волнами (CGNAT, делюксы, распределённое дерево) —
/// короткое окно теряло хвост кандидатов, поэтому 8 секунд тишины.
const SEARCH_IDLE: Duration = Duration::from_secs(8);
/// Потолок всего поиска: даже если пиры отвечают, дольше не ждём.
const SEARCH_MAX: Duration = Duration::from_secs(12);
/// Сколько добирать кандидатов после того, как уже набралось достаточно хороших:
/// за это время могут прийти более быстрые пиры.
const SEARCH_GRACE: Duration = Duration::from_secs(2);
/// Пир считается быстрым, если отдаёт хотя бы столько (байт/с, поле Soulseek).
const GOOD_SPEED: u32 = 200_000;
/// Сколько ждать место в очереди пира, прежде чем перейти к следующему кандидату.
const QUEUE_WAIT: Duration = Duration::from_secs(12);
/// Watchdog передачи: столько должен качать активный пир, иначе попытка отменяется
/// (средняя скорость ниже `STALLED_SPEED` или байты не растут столько же).
const WATCHDOG_GRACE: Duration = Duration::from_secs(6);
const WATCHDOG_TICK: Duration = Duration::from_millis(500);
const STALLED_SPEED: f64 = 50.0 * 1024.0;
const STREAM_CACHE: &str = "stream-cache";
/// Столько байт FLAC должно лежать в stream-cache до передачи URL в ffmpeg:
/// заголовок и метаданные (VORBIS_COMMENT, SEEKTABLE) уезжают целиком.
const STREAM_PREFETCH_BYTES: u64 = 64 * 1024;
/// Потолок ожидания префикса. Пир в очереди может молчать дольше — тогда
/// попытка считается неудачной и движок переходит к следующему кандидату.
const PREFETCH_WAIT: Duration = Duration::from_secs(30);
/// Сколько ждать прямого входа на сервер Soulseek в селективном режиме:
/// не получилось — пересобираем клиент с server-прокси (одна попытка).
const DIRECT_CONNECT_TIMEOUT: Duration = Duration::from_secs(4);
/// Потолок входа через прокси (фоллбэк после прямого).
const PROXY_CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

/// Кому из TCP-ролей Soulseek (server, peer, transfer, distributed) нужен SOCKS5.
/// Чистая функция: Global — все роли через прокси (если он есть); Direct — никакие;
/// AutoSelective — только server-соединение (вход на сервер может требовать обхода
/// блокировок), а пиры/передачи/распределённое дерево идут напрямую, чтобы не
/// душить скорость передач чужим SOCKS5.
pub fn soulseek_proxy_roles(
    mode: &crate::settings::ProxyMode,
    socks: bool,
) -> (bool, bool, bool, bool) {
    use crate::settings::ProxyMode::*;
    match mode {
        Global => (socks, socks, socks, socks),
        Direct => (false, false, false, false),
        AutoSelective => (socks, false, false, false),
    }
}

/// SOCKS5-прокси для `soulseek_client::config::Proxy` (host/port + учётные данные).
fn slsk_proxy(socks: &super::SocksEndpoint) -> soulseek_client::config::Proxy {
    let proxy = soulseek_client::config::Proxy::new(socks.host.clone(), socks.port);
    match (socks.username.clone(), socks.password.clone()) {
        (Some(u), Some(p)) => proxy.credentials(u, p),
        _ => proxy,
    }
}

/// Итог поиска для журнала GUI: волны сети Soulseek измеримы.
/// `responses == 0` — пиры молчали; `responses > 0, found == 0` — ответы
/// были, но подходящих файлов не нашлось.
#[derive(Clone, Copy, Debug)]
pub struct SearchStats {
    /// Пиров, приславших ответ.
    pub responses: usize,
    /// Подходящих FLAC/WAV-кандидатов после дедупликации по пир.
    pub found: usize,
    /// Быстрых пиров (free_slot + скорость) среди ответивших.
    pub peers: usize,
}

pub struct SoulseekProvider {
    client: std::sync::Arc<tokio::sync::RwLock<Client>>,
    username: String,
    password: String,
    connect_lock: AsyncMutex<()>,
    cache_dir: PathBuf,
    /// Фоллбэк «сервер через SOCKS5»: прямой вход на сервер не удался за
    /// [`DIRECT_CONNECT_TIMEOUT`]. `None` — прокси нет, или сервер уже через прокси.
    fallback: Option<SlskServerProxyFallback>,
}

/// Данные для пересборки клиента с server-прокси (одна попытка в ensure_connected).
#[derive(Clone)]
struct SlskServerProxyFallback {
    socks: super::SocksEndpoint,
    listen_port: u16,
}

/// Состояние передачи для watchdog'а скорости, обновляется из reporter-колбэка.
#[derive(Default)]
struct WatchState {
    bytes: AtomicU64,
    speed: AtomicU64,
    /// момент перехода в активное скачивание (InProgress) — None, пока не началось.
    started: Mutex<Option<Instant>>,
    /// момент последнего роста байтов.
    last_growth: Mutex<Option<Instant>>,
}

impl WatchState {
    /// Вызывается из reporter-колбэка на каждый чанк.
    fn observe(&self, t: &transfer::Transfer) {
        let now = Instant::now();
        if matches!(t.state, transfer::State::InProgress) {
            let mut started = self.started.lock().unwrap();
            if started.is_none() {
                *started = Some(now);
                *self.last_growth.lock().unwrap() = Some(now);
            }
        }
        let prev = self
            .bytes
            .swap(t.bytes_transferred, AtomicOrdering::Relaxed);
        if t.bytes_transferred > prev {
            *self.last_growth.lock().unwrap() = Some(now);
        }
        self.speed
            .store(t.current_speed.max(0.0) as u64, AtomicOrdering::Relaxed);
    }
}

impl SoulseekProvider {
    pub async fn new(settings: &Settings, cache_dir: PathBuf) -> Result<Self, P2pError> {
        let username = settings.slsk_username.trim().to_string();
        let password = settings.slsk_password.clone();
        if username.is_empty() || password.is_empty() {
            return Err(P2pError::Configuration(
                tr("укажите логин и пароль Soulseek в настройках музыки", "enter your Soulseek username and password in music settings").into(),
            ));
        }
        let socks = super::resolve_p2p_socks(settings).await?;
        let (server_proxy, peer_proxy, transfer_proxy, distributed_proxy) =
            soulseek_proxy_roles(&settings.proxy_mode, socks.is_some());
        let mut config = Config::builder()
            .listen_port(settings.slsk_listen_port)
            .transfer_connection(|c| c.inactivity_timeout(Duration::from_secs(10)));
        if let Some(socks) = &socks {
            // Через прокси идут только роли из `soulseek_proxy_roles`: в селективном
            // режиме это server-соединение, а peer/transfer/distributed остаются
            // прямыми (пирский трафик — главное требование селективности).
            let proxy = slsk_proxy(socks);
            if server_proxy {
                config = config.server_connection(|c| c.proxy(proxy.clone()));
            }
            if peer_proxy {
                config = config.peer_connection(|c| c.proxy(proxy.clone()));
            }
            if transfer_proxy {
                config = config.transfer_connection(|c| c.proxy(proxy.clone()));
            }
            if distributed_proxy {
                config = config.distributed_connection(|c| c.proxy(proxy));
            }
            info!(host = %socks.host, port = socks.port, server = server_proxy, peers = peer_proxy, "{}", tr("Soulseek: соединения через SOCKS5 (по ролям)", "Soulseek: connections via SOCKS5 (by role)"));
        }
        // Проброс порта на роутере помогает, только если передачи идут напрямую.
        if !transfer_proxy {
            forward_port_upnp(settings.slsk_listen_port);
        }
        let config = config
            .build()
            .map_err(|e| P2pError::Configuration(format!("Soulseek: {e}")))?;
        tokio::fs::create_dir_all(cache_dir.join(STREAM_CACHE)).await?;
        let client = Client::new(config);
        // Фоллбэк нужен, когда есть SOCKS, но server-роль ещё идёт напрямую:
        // прямой вход не удался за DIRECT_CONNECT_TIMEOUT — пересобираем клиента
        // с server-прокси и пробуем ещё раз (один раз).
        let fallback = match (socks, server_proxy) {
            (Some(socks), false) => Some(SlskServerProxyFallback {
                socks,
                listen_port: settings.slsk_listen_port,
            }),
            _ => None,
        };
        Ok(Self {
            client: std::sync::Arc::new(tokio::sync::RwLock::new(client)),
            username,
            password,
            connect_lock: AsyncMutex::new(()),
            cache_dir,
            fallback,
        })
    }

    async fn ensure_connected(&self, cancel: &CancellationToken) -> Result<(), P2pError> {
        let _guard = self.connect_lock.lock().await;
        if self.client.read().await.state().is_logged_in() {
            return Ok(());
        }
        info!("connecting to Soulseek");
        // Без фоллбэка (нет SOCKS, сервер уже через прокси, режим Direct) —
        // один прямой вход без искусственного потолка, как раньше.
        let Some(fb) = &self.fallback else {
            return match self.try_connect(cancel, None).await {
                Ok(()) => {
                    info!("Soulseek connected");
                    Ok(())
                }
                Err(e) => Err(e),
            };
        };
        // Прямой вход с коротким потолком: если сервер недоступен напрямую
        // (блокировка/DPI/фаервол), задача не должна висеть минуту — переходим
        // на server-прокси.
        if let Ok(()) = self.try_connect(cancel, Some(DIRECT_CONNECT_TIMEOUT)).await {
            info!("Soulseek connected");
            return Ok(());
        }
        if self.client.read().await.state().is_logged_in() {
            return Ok(()); // прямой вход всё же успел
        }
        // Пересобираем клиента: только server-соединение через SOCKS5, пиры
        // остаются прямыми. Одна попытка.
        info!("{}", tr("Soulseek: прямой вход не удался — пробую через прокси сервера", "Soulseek: direct sign-in failed — trying the server proxy"));
        let config = Config::builder()
            .listen_port(fb.listen_port)
            .transfer_connection(|c| c.inactivity_timeout(Duration::from_secs(10)))
            .server_connection(|c| c.proxy(slsk_proxy(&fb.socks)))
            .build()
            .map_err(|e| P2pError::Configuration(format!("Soulseek: {e}")))?;
        *self.client.write().await = Client::new(config);
        match self.try_connect(cancel, Some(PROXY_CONNECT_TIMEOUT)).await {
            Ok(()) => {
                info!("{}", tr("Soulseek connected (через прокси сервера)", "Soulseek connected (via server proxy)"));
                Ok(())
            }
            Err(e) if e.is_cancelled() => Err(e),
            Err(_) => {
                // Прокси тоже не помог — восстанавливаем прямой клиент, чтобы
                // следующая попытка не осталась в невалидном состоянии.
                self.rebuild_direct_client().await;
                self.try_connect(cancel, None).await
            }
        }
    }

    /// Одна попытка входа на сервер (с опциональным потолком ожидания).
    async fn try_connect(
        &self,
        cancel: &CancellationToken,
        limit: Option<Duration>,
    ) -> Result<(), P2pError> {
        let fut = async {
            let client = self.client.read().await;
            cancellable(client.connect(&self.username, &self.password), cancel).await
        };
        match limit {
            Some(t) => match tokio::time::timeout(t, fut).await {
                Ok(Ok(Ok(()))) => Ok(()),
                Ok(Ok(Err(e))) => Err(map_client_error(tr("Soulseek: не удалось подключиться", "Soulseek: couldn't connect"), e)),
                Ok(Err(e)) => Err(e),
                Err(_) => Err(P2pError::Timeout(tr_format!("Soulseek: сервер не ответил за {} с", "Soulseek: server didn't respond within {} s",
                    t.as_secs()
                ))),
            },
            None => match fut.await {
                Ok(Ok(())) => Ok(()),
                Ok(Err(e)) => Err(map_client_error(tr("Soulseek: не удалось подключиться", "Soulseek: couldn't connect"), e)),
                Err(e) => Err(e),
            },
        }
    }

    /// Клиент без прокси (как собран в `new`) — после неудачного фоллбэка.
    async fn rebuild_direct_client(&self) {
        if let Some(fb) = &self.fallback {
            if let Ok(config) = Config::builder()
                .listen_port(fb.listen_port)
                .transfer_connection(|c| c.inactivity_timeout(Duration::from_secs(10)))
                .build()
            {
                *self.client.write().await = Client::new(config);
            }
        }
    }

    fn candidate(response: &SearchResponse, file: &SlskFile) -> Option<AudioCandidate> {
        // FLAC — основной формат; WAV в lossless-режиме — резерв, когда у пира
        // только он (сортировка всегда ставит FLAC выше WAV).
        let ext = file.derived_extension();
        if (ext != "flac" && ext != "wav") || file.size == 0 {
            return None;
        }
        let remote_path = file.filename.as_str().to_string();
        let id = format!("slsk:{}:{}:{}", response.username, remote_path, file.size);
        Some(AudioCandidate {
            id,
            provider: ProviderKind::Soulseek,
            title: remote_path
                .rsplit(['\\', '/'])
                .next()
                .unwrap_or(&remote_path)
                .to_string(),
            remote_path: remote_path.clone(),
            size: file.size,
            duration: file.length().map(|v| Duration::from_secs(v.into())),
            bit_rate: file.bit_rate(),
            sample_rate: file.sample_rate(),
            bit_depth: file.bit_depth(),
            free_slot: response.has_free_upload_slot,
            queue_length: soulseek_client::soulseek_proto::queue_count(response.queue_length),
            upload_speed: Some(response.upload_speed),
            locator: SourceLocator::Soulseek {
                username: response.username.clone(),
                remote_filename: remote_path,
                size: file.size,
            },
        })
    }

    fn cache_path(&self, username: &str, filename: &str, size: u64) -> PathBuf {
        super::cache::soulseek_path(&self.cache_dir, username, filename, size)
    }

    /// Скачивание одного файла с watchdog'ом скорости. `resume` — дописывать
    /// существующий частичный файл; безопасно только для пути, уникального
    /// для этого кандидата (username+filename+size, как `cache_path`).
    async fn download_file(
        &self,
        username: &str,
        filename: &str,
        size: u64,
        request: &DownloadRequest,
        resume: bool,
    ) -> Result<(), P2pError> {
        self.ensure_connected(&request.cancel).await?;
        let destination = &request.destination;
        if let Some(parent) = destination.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        let offset = if resume {
            tokio::fs::metadata(destination)
                .await
                .map(|m| m.len())
                .unwrap_or(0)
                .min(size)
        } else {
            0
        };
        if offset == size && size > 0 {
            return Ok(());
        }
        let progress = request.progress.clone();
        let watch = Arc::new(WatchState::default());
        let watch_for_cb = watch.clone();
        let callback = move |t: &transfer::Transfer, _chunk: transfer::Chunk| {
            watch_for_cb.observe(t);
            if let Some(cb) = &progress {
                cb(super::TransferProgress {
                    // soulseek-client считает bytes_transferred с начала этой
                    // сессии; resume-попытки стартуют с offset — прибавляем.
                    downloaded: (offset + t.bytes_transferred).min(t.size),
                    total: t.size,
                    bytes_per_second: Some(t.current_speed.max(0.0) as u64),
                    message: format!("Soulseek: {}", t.state),
                });
            }
        };
        // Read-lock до конца start(): builder привязан к клиенту.
        let handle = {
            let client = self.client.read().await;
            client
                .download(username.to_string(), filename.to_string())
                .size(size)
                .start_offset(offset)
                .queued_timeout(QUEUE_WAIT)
                .to_file(destination.clone())
                .reporter(callback)
                .start()
                .await
        };
        let handle = match handle {
            Ok(h) => h,
            Err(e) => return Err(map_client_error(tr("Soulseek: загрузка не удалась", "Soulseek: download failed"), e)),
        };
        // Watchdog: снимает только эту попытку (control.cancel), родительский
        // request.cancel не трогает — задание продолжится со следующего пира.
        let control = handle.control();
        let (stall_tx, stall_rx) = tokio::sync::oneshot::channel::<()>();
        let watchdog = tokio::spawn(watchdog_task(watch, stall_tx));
        let result = tokio::select! {
            biased;
            _ = request.cancel.cancelled() => {
                control.cancel();
                Err(P2pError::Cancelled)
            }
            result = handle => result.map_err(|e| map_client_error(tr("Soulseek: загрузка не удалась", "Soulseek: download failed"), e)),
            _ = stall_rx => {
                control.cancel();
                Err(P2pError::Timeout("Soulseek: пир отдаёт слишком медленно".into()))
            }
        };
        watchdog.abort();
        match result {
            Ok(t) if t.state.succeeded() => Ok(()),
            Ok(t) => Err(P2pError::Unavailable(tr_format!("Soulseek: передача завершилась: {}", "Soulseek: transfer ended: {}",
                t.state
            ))),
            Err(e) => Err(e),
        }
    }

    async fn open_cached_stream(
        &self,
        locator: &SourceLocator,
        cancel: CancellationToken,
    ) -> Result<AudioStream, P2pError> {
        let SourceLocator::Soulseek {
            username,
            remote_filename,
            size,
        } = locator.clone()
        else {
            return Err(P2pError::InvalidInput("не Soulseek-источник".into()));
        };
        self.ensure_connected(&cancel).await?;
        let path = self.cache_path(&username, &remote_filename, size);
        let actual = tokio::fs::metadata(&path)
            .await
            .map(|m| m.len())
            .unwrap_or(0);
        if actual > size {
            tokio::fs::remove_file(&path).await?;
        }
        let (server, controller) = serve_prefix_stream(
            path.clone(),
            size,
            stream_mime(&remote_filename),
            remote_filename.clone(),
            ProviderKind::Soulseek,
            cancel.clone(),
        )
        .await?;
        let url = server.url();
        let title = remote_filename
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or(&remote_filename)
            .to_string();
        // Один writer на файл; второй stream того же файла ждёт первого на download mutex.
        let download_lock = stream_download_lock(path.clone()).await;
        let guard = download_lock.lock_owned().await;
        // Сигнатура и MIME считаются до move удалённого пути в writer-задачу.
        let expected = lossless_signature(&remote_filename);
        let mime = stream_mime(&remote_filename);
        if tokio::fs::metadata(&path)
            .await
            .map(|m| m.len())
            .unwrap_or(0)
            < size
        {
            // Новые байты будят HTTP-обработчик сразу: ffmpeg не ждёт опросом.
            let progress: super::ProgressCallback = {
                let ctl = controller.clone();
                Arc::new(move |_p| ctl.notify_progress())
            };
            let request = DownloadRequest {
                locator: locator.clone(),
                destination: path.clone(),
                progress: Some(progress),
                cancel: cancel.clone(),
            };
            // Не ждём весь файл: HTTP handler читает имеющийся префикс. Если
            // передача упала, конец диапазона сообщит об этом вместо нулевых байт.
            let this = self.clone_arc();
            let writer_ctl = controller.clone();
            tokio::spawn(async move {
                let _guard = guard;
                if let Err(e) = this
                    .download_file(&username, &remote_filename, size, &request, true)
                    .await
                {
                    // Windows держит файл открытым, пока жив writer: сбой
                    // помечаем, чтобы HTTP-обработчик не ждал вечность.
                    writer_ctl.mark_failed();
                    if !e.is_cancelled() {
                        warn!(error = %e, "Soulseek stream download stopped");
                    }
                }
            });
        }
        wait_for_prefix(&path, size, expected, &controller, &cancel).await?;
        Ok(AudioStream {
            url,
            size,
            mime,
            provider: ProviderKind::Soulseek,
            title,
            server,
        })
    }

    fn clone_arc(&self) -> Arc<Self> {
        // Provider всегда создаётся в Arc в HybridEngine. Для фонового cache writer
        // используется только Clone клиента и пути, а не повторный вход.
        Arc::new(Self {
            client: self.client.clone(),
            username: self.username.clone(),
            password: self.password.clone(),
            connect_lock: AsyncMutex::new(()),
            cache_dir: self.cache_dir.clone(),
            fallback: self.fallback.clone(),
        })
    }
}

fn controller_failed(controller: &super::PrefixController) -> bool {
    controller.is_failed()
}

/// Сигнатура lossless-файла по расширению: у WAV в начале RIFF, у FLAC — fLaC.
fn lossless_signature(remote_filename: &str) -> &'static [u8; 4] {
    if remote_filename
        .rsplit('.')
        .next()
        .unwrap_or("")
        .eq_ignore_ascii_case("wav")
    {
        b"RIFF"
    } else {
        b"fLaC"
    }
}

/// MIME потока по расширению удалённого файла.
fn stream_mime(remote_filename: &str) -> &'static str {
    if lossless_signature(remote_filename) == b"RIFF" {
        "audio/wav"
    } else {
        "audio/flac"
    }
}

async fn read_signature(path: &PathBuf) -> Option<[u8; 4]> {
    let mut file = tokio::fs::File::open(path).await.ok()?;
    let mut signature = [0u8; 4];
    tokio::io::AsyncReadExt::read_exact(&mut file, &mut signature)
        .await
        .ok()?;
    Some(signature)
}

/// Прогреть префикс FLAC/WAV и проверить сигнатуру ДО возврата URL в ffmpeg:
/// иначе ffmpeg стартует на пустом файле и падает «Error opening input files».
async fn wait_for_prefix(
    path: &PathBuf,
    size: u64,
    expected: &[u8; 4],
    controller: &super::PrefixController,
    cancel: &CancellationToken,
) -> Result<(), P2pError> {
    let target = size.min(STREAM_PREFETCH_BYTES);
    let deadline = Instant::now() + PREFETCH_WAIT;
    loop {
        if cancel.is_cancelled() {
            return Err(P2pError::Cancelled);
        }
        if controller_failed(controller) {
            return Err(P2pError::Unavailable(
                tr("Soulseek: загрузка префикса не удалась", "Soulseek: couldn't download the start of the file").into(),
            ));
        }
        let available = tokio::fs::metadata(path)
            .await
            .map(|m| m.len())
            .unwrap_or(0);
        if available >= target {
            break;
        }
        // Сигнатуру проверяем, как только есть 4 байта: апконверт в .flac
        // отсекается сразу, а не после минуты осциллограмм.
        if available >= 4 {
            if let Some(signature) = read_signature(path).await {
                if &signature != expected {
                    let _ = tokio::fs::remove_file(path).await;
                    return Err(P2pError::Unavailable(
                        tr("Soulseek: файл не имеет ожидаемой lossless-сигнатуры", "Soulseek: file is missing the expected lossless signature").into(),
                    ));
                }
            }
        }
        if Instant::now() >= deadline {
            break;
        }
        tokio::select! {
            _ = cancel.cancelled() => return Err(P2pError::Cancelled),
            _ = tokio::time::sleep(Duration::from_millis(200)) => {}
        }
    }
    Ok(())
}

/// Фоновая проверка скорости: после `WATCHDOG_GRACE` активного скачивания —
/// средняя скорость ниже `STALLED_SPEED` или байты не растут столько же — сигнал.
async fn watchdog_task(watch: Arc<WatchState>, stall: tokio::sync::oneshot::Sender<()>) {
    loop {
        tokio::time::sleep(WATCHDOG_TICK).await;
        let started = *watch.started.lock().unwrap();
        let Some(started) = started else { continue };
        if started.elapsed() < WATCHDOG_GRACE {
            continue;
        }
        let speed = watch.speed.load(AtomicOrdering::Relaxed) as f64;
        let stalled = speed < STALLED_SPEED;
        let frozen = watch
            .last_growth
            .lock()
            .unwrap()
            .map(|t| t.elapsed() >= WATCHDOG_GRACE)
            .unwrap_or(true);
        if stalled || frozen {
            debug!(speed, "Soulseek transfer too slow, switching peer");
            let _ = stall.send(());
            return;
        }
    }
}

async fn stream_download_lock(path: PathBuf) -> Arc<AsyncMutex<()>> {
    static LOCKS: OnceLock<Mutex<HashMap<PathBuf, Arc<AsyncMutex<()>>>>> = OnceLock::new();
    let map = LOCKS.get_or_init(|| Mutex::new(HashMap::new()));
    map.lock()
        .unwrap()
        .entry(path)
        .or_insert_with(|| Arc::new(AsyncMutex::new(())))
        .clone()
}

/// Проброс TCP-порта Soulseek на роутере по UPnP (в soulseek-client его нет).
/// Фоновая задача на весь процесс: librqbit-upnp сам продлевает аренду.
/// Тихий фоллбэк: нет UPnP — работаем без проброса, соединения инициируем сами.
fn forward_port_upnp(port: u16) {
    static STARTED: AtomicBool = AtomicBool::new(false);
    if port == 0 || STARTED.swap(true, AtomicOrdering::Relaxed) {
        return;
    }
    std::thread::Builder::new()
        .name("slsk-upnp".into())
        .spawn(move || {
            crate::p2p::block_on(async {
                match librqbit_upnp::UpnpPortForwarder::new(vec![port], None, None) {
                    Ok(forwarder) => forwarder.run_forever().await,
                    Err(e) => debug!(
                        error = format!("{e:#}"),
                        "Soulseek UPnP port forward unavailable"
                    ),
                }
            });
        })
        .map(|_| ())
        .unwrap_or_else(|e| debug!(error = %e, "Soulseek UPnP thread not started"));
}

#[async_trait]
impl AudioSourceProvider for SoulseekProvider {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Soulseek
    }

    async fn search(
        &self,
        query: &SearchQuery,
        cancel: CancellationToken,
    ) -> Result<Vec<AudioCandidate>, P2pError> {
        Ok(self.search_with_stats(query, cancel).await?.0)
    }
    async fn resolve(
        &self,
        locator: &SourceLocator,
        cancel: CancellationToken,
    ) -> Result<AudioCandidate, P2pError> {
        let SourceLocator::Soulseek {
            username,
            remote_filename,
            size,
        } = locator
        else {
            return Err(P2pError::InvalidInput("не Soulseek-источник".into()));
        };
        self.ensure_connected(&cancel).await?;
        Ok(AudioCandidate {
            id: format!("slsk:{username}:{remote_filename}:{size}"),
            provider: ProviderKind::Soulseek,
            title: remote_filename
                .rsplit(['\\', '/'])
                .next()
                .unwrap_or(remote_filename)
                .to_string(),
            remote_path: remote_filename.clone(),
            size: *size,
            duration: None,
            bit_rate: None,
            sample_rate: None,
            bit_depth: None,
            free_slot: true,
            queue_length: None,
            upload_speed: None,
            locator: locator.clone(),
        })
    }

    async fn download(&self, request: DownloadRequest) -> Result<DownloadedAudio, P2pError> {
        let SourceLocator::Soulseek {
            username,
            remote_filename,
            size,
        } = &request.locator
        else {
            return Err(P2pError::InvalidInput("не Soulseek-источник".into()));
        };
        // Скачиваем в кэш-файл этого кандидата (username+filename+size), а не прямо
        // в destination: упавший кандидат не оставляет чужих байтов — прошлый баг с
        // resume ломал FLAC, когда второй кандидат писал поверх недокачанного первого.
        // Атомарно переносим только проверенный по размеру и сигнатуре файл.
        let cache = self.cache_path(username, remote_filename, *size);
        let staged = DownloadRequest {
            destination: cache.clone(),
            ..request.clone()
        };
        self.download_file(username, remote_filename, *size, &staged, true)
            .await?;
        let actual = tokio::fs::metadata(&cache).await?.len();
        if actual != *size {
            let _ = tokio::fs::remove_file(&cache).await;
            return Err(P2pError::Unavailable(tr_format!("Soulseek: получено {actual} из {size} байт", "Soulseek: received {actual} of {size} bytes"
            )));
        }
        // Не просто расширение: файл должен начинаться с сигнатуры своего формата
        // (fLaC или RIFF у WAV) — апконверт из lossy отсекается здесь.
        let mut file = tokio::fs::File::open(&cache).await?;
        let mut signature = [0; 4];
        tokio::io::AsyncReadExt::read_exact(&mut file, &mut signature).await?;
        if &signature != lossless_signature(remote_filename) {
            let _ = tokio::fs::remove_file(&cache).await;
            return Err(P2pError::Unavailable(
                tr("Soulseek: файл не имеет ожидаемой lossless-сигнатуры", "Soulseek: file is missing the expected lossless signature").into(),
            ));
        }
        // Проверено: переносим на место (rename, при неудаче — копирование).
        let destination = &request.destination;
        if let Some(parent) = destination.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        if tokio::fs::rename(&cache, destination).await.is_err() {
            tokio::fs::copy(&cache, destination).await?;
            let _ = tokio::fs::remove_file(&cache).await;
        }
        Ok(DownloadedAudio {
            path: destination.clone(),
            provider: ProviderKind::Soulseek,
            source_description: format!("Soulseek / {username} / {remote_filename}"),
            locator: request.locator.clone(),
        })
    }

    async fn stream(
        &self,
        locator: &SourceLocator,
        cancel: CancellationToken,
    ) -> Result<AudioStream, P2pError> {
        self.open_cached_stream(locator, cancel).await
    }

    async fn shutdown(&self) -> Result<(), P2pError> {
        self.client.read().await.shutdown().await;
        Ok(())
    }
}

fn matches_query(candidate: &AudioCandidate, query: &SearchQuery) -> bool {
    let path = candidate.remote_path.to_lowercase();
    // Слова запроса без скобок и пунктуации: «Inference (I)» → «inference», «I»,
    // чтобы трек находился и у пира без скобок в названии.
    let clean = |word: &str| {
        word.trim_matches(|c: char| !c.is_alphanumeric())
            .to_lowercase()
    };
    let required = query
        .artist
        .split_whitespace()
        .chain(query.title.split_whitespace());
    if !required
        .filter(|w| w.chars().count() > 1)
        .all(|word| path.contains(&clean(word)))
    {
        return false;
    }
    match (query.duration, candidate.duration) {
        (Some(want), Some(got)) => {
            let tolerance = (want.as_secs_f64() * 0.08).max(8.0);
            (want.as_secs_f64() - got.as_secs_f64()).abs() <= tolerance
        }
        _ => true,
    }
}

/// Ранг формата: FLAC (0) всегда впереди WAV (1) — WAV берётся,
/// только если подходящего FLAC у пиров нет.
fn format_rank(remote_path: &str) -> u8 {
    if remote_path
        .rsplit('.')
        .next()
        .unwrap_or("")
        .eq_ignore_ascii_case("flac")
    {
        0
    } else {
        1
    }
}

/// Метки открытой («без цензуры») версии в пути файла на пире.
const UNCENSORED_MARKS: &[&str] = &["explicit", "uncensored", "dirty", "без цензуры", "original"];

/// Бонус кандидату за открытую версию в пути файла при включённой настройке
/// «оригинал без цензуры»; выключенная — всегда 0. Награда за маркеры больше
/// штрафа за длину названия/несовпадение пары секунд, но меньше приоритета
/// 24-bit (50 000) и скорости пира: маркер поднимает кандидата среди равных,
/// а плохой файл быстрее всё равно не вытащит. Режим передаётся явно:
/// глобальный переключатель один на процесс, тесты не должны его трогать.
fn uncensored_boost_on(remote_path: &str, preferred: bool) -> i32 {
    if !preferred {
        return 0;
    }
    let p = remote_path.to_lowercase();
    let hits = UNCENSORED_MARKS
        .iter()
        .filter(|m| p.contains(*m))
        .count();
    // Максимум двух маркеров хватает: «(Explicit) (uncensored)» и так открыт.
    hits.min(2) as i32 * 20_000
}

fn compare_candidates(a: &AudioCandidate, b: &AudioCandidate, query: &SearchQuery) -> Ordering {
    let uncensored = crate::music::uncensored_preferred();
    let score = |c: &AudioCandidate| candidate_score(c, query, uncensored);
    format_rank(&a.remote_path)
        .cmp(&format_rank(&b.remote_path))
        .then_with(|| score(b).cmp(&score(a)))
        .then_with(|| a.remote_path.cmp(&b.remote_path))
}

/// Вес кандидата при сортировке: больше — лучше. Чистая по данным функция,
/// режим «без цензуры» передаётся явно (тесты не трогают глобальный флаг).
fn candidate_score(c: &AudioCandidate, query: &SearchQuery, uncensored: bool) -> i64 {
    let mut score = 0i64;
    // «оригинал без цензуры»: открытые версии поднимаются в выдаче.
    score += i64::from(uncensored_boost_on(&c.remote_path, uncensored));
    if c.free_slot {
        score += 100_000_000;
    }
    // Скорость — главный фактор после free_slot: медленный пир тянет очередь.
    // ×500: пир на 5 МБ/с обходит пира на 500 КБ/с даже с 24-bit файлом.
    score += i64::from(c.upload_speed.unwrap_or(0).min(50_000_000) / 1024) * 500;
    if c.bit_depth == Some(24) {
        score += 50_000;
    }
    score += i64::from(c.sample_rate.unwrap_or(0).min(192_000));
    // Занятая очередь и нулевая скорость — сильный штраф.
    if c.queue_length.unwrap_or(0) > 0 {
        score -= i64::from(c.queue_length.unwrap_or(0).min(100_000)) * 10_000;
    }
    if c.upload_speed.unwrap_or(1) == 0 {
        score -= 50_000_000;
    }
    // Целый альбом одним файлом (CUE+образ) — не то, что просили: его
    // секцию префиксный стрим не вырежет, пришлось бы качать весь образ.
    // Кандидат остаётся последним рубежом, но не конкурирует с точным треком.
    if is_likely_cue_image(c, query) {
        score -= 250_000_000;
    }
    if let (Some(want), Some(got)) = (query.duration, c.duration) {
        score -= (want.as_secs_f64() - got.as_secs_f64()).abs() as i64 * 1000;
    }
    score
}

/// Похоже на «целый альбом одним файлом»: длительности файл не отдал
/// (с отдающейся длительностью несовпадение отсекло бы matches_query),
/// а размер сильно больше ожидаемого для трека запроса.
fn is_likely_cue_image(c: &AudioCandidate, query: &SearchQuery) -> bool {
    if c.duration.is_some() {
        return false;
    }
    let Some(want) = query.duration else {
        return false;
    };
    // Верхний предел lossless ~215 КБ/с (24/96); вчетверо больше ожидаемого —
    // почти наверняка образ альбома, а не трек.
    c.size as f64 > want.as_secs_f64() * 220_000.0 * 4.0
}

fn map_client_error(context: &str, error: soulseek_client::Error) -> P2pError {
    use soulseek_client::ErrorKind;
    let text = format!("{context}: {error}");
    if error.is_canceled() {
        P2pError::Cancelled
    } else if error.is_timeout() {
        P2pError::Timeout(text)
    } else if matches!(
        error.kind(),
        ErrorKind::Connection(_) | ErrorKind::Address | ErrorKind::Io
    ) {
        P2pError::Network(text)
    } else {
        P2pError::Unavailable(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Роли SOCKS5: Global — все через прокси (если он есть), Direct — никаких,
    /// AutoSelective — только server-соединение, пиры напрямую.
    #[test]
    fn soulseek_proxy_roles_by_mode() {
        use crate::settings::ProxyMode;
        let socks = super::soulseek_proxy_roles(&ProxyMode::AutoSelective, true);
        assert_eq!(socks, (true, false, false, false), "пиры остаются прямыми");
        let no_socks = super::soulseek_proxy_roles(&ProxyMode::AutoSelective, false);
        assert_eq!(no_socks, (false, false, false, false));
        let global = super::soulseek_proxy_roles(&ProxyMode::Global, true);
        assert_eq!(global, (true, true, true, true));
        let global_no_socks = super::soulseek_proxy_roles(&ProxyMode::Global, false);
        assert_eq!(global_no_socks, (false, false, false, false));
        let direct = super::soulseek_proxy_roles(&ProxyMode::Direct, true);
        assert_eq!(direct, (false, false, false, false));
    }

    #[test]
    fn duration_filter_is_tolerant() {
        let c = AudioCandidate {
            id: "x".into(),
            provider: ProviderKind::Soulseek,
            title: "Song.flac".into(),
            remote_path: "Artist\\Album\\Song.flac".into(),
            size: 100,
            duration: Some(Duration::from_secs(190)),
            bit_rate: None,
            sample_rate: None,
            bit_depth: None,
            free_slot: true,
            queue_length: None,
            upload_speed: None,
            locator: SourceLocator::Soulseek {
                username: "u".into(),
                remote_filename: "f".into(),
                size: 100,
            },
        };
        let q = SearchQuery {
            artist: "Artist".into(),
            title: "Song".into(),
            album: None,
            duration: Some(Duration::from_secs(200)),
            limit: 4,
        };
        assert!(matches_query(&c, &q));
    }

    #[test]
    fn parens_and_punctuation_do_not_break_matching() {
        // Пир без скобок в названии: «Inference I» должен подходить под «Inference (I)».
        let c = AudioCandidate {
            id: "x".into(),
            provider: ProviderKind::Soulseek,
            title: "Inference I".into(),
            remote_path: "Pceengra\\2021\\07 Inference I.flac".into(),
            size: 100,
            duration: None,
            bit_rate: None,
            sample_rate: None,
            bit_depth: None,
            free_slot: true,
            queue_length: None,
            upload_speed: None,
            locator: SourceLocator::Soulseek {
                username: "u".into(),
                remote_filename: "f".into(),
                size: 100,
            },
        };
        let q = SearchQuery {
            artist: "Pceengra".into(),
            title: "Inference (I)".into(),
            album: None,
            duration: None,
            limit: 4,
        };
        assert!(matches_query(&c, &q));
    }

    #[test]
    fn fast_peer_beats_slow_24bit_and_queue() {
        let base = |speed: u32, free: bool, queue: u32, depth: u32| AudioCandidate {
            id: "x".into(),
            provider: ProviderKind::Soulseek,
            title: "t".into(),
            remote_path: "a\\t.flac".into(),
            size: 100,
            duration: None,
            bit_rate: None,
            sample_rate: Some(44_100),
            bit_depth: (depth != 0).then_some(depth),
            free_slot: free,
            queue_length: Some(queue),
            upload_speed: Some(speed),
            locator: SourceLocator::Soulseek {
                username: "u".into(),
                remote_filename: "t.flac".into(),
                size: 100,
            },
        };
        let q = SearchQuery {
            artist: "a".into(),
            title: "t".into(),
            album: None,
            duration: None,
            limit: 4,
        };
        // Быстрый 16-bit пир обгоняет медленный 24-bit: скорость важнее битности.
        let fast = base(5_000_000, true, 0, 16);
        let slow24 = base(200_000, true, 0, 24);
        assert_eq!(compare_candidates(&slow24, &fast, &q), Ordering::Greater);
        // Занятая очередь сильно штрафует даже быстрый пир.
        let queued = base(5_000_000, true, 30, 24);
        assert_eq!(compare_candidates(&queued, &fast, &q), Ordering::Greater);
    }

    /// «Оригинал без цензуры»: explicit/uncensored-версия в пути пира стоит
    /// выше такой же простой при равном остальном; с выключенной настройкой
    /// бонуса нет вовсе.
    #[test]
    fn uncensored_version_ranks_above_plain_when_preferred() {
        let q = SearchQuery {
            artist: "artist".into(),
            title: "song".into(),
            album: None,
            duration: None,
            limit: 4,
        };
        let mk = |path: &str| AudioCandidate {
            id: "x".into(),
            provider: ProviderKind::Soulseek,
            title: "Song.flac".into(),
            remote_path: path.into(),
            size: 30_000_000,
            duration: None,
            bit_rate: None,
            sample_rate: Some(44_100),
            bit_depth: None,
            free_slot: true,
            queue_length: None,
            upload_speed: Some(5_000_000),
            locator: SourceLocator::Soulseek {
                username: "u".into(),
                remote_filename: "t.flac".into(),
                size: 30_000_000,
            },
        };
        let plain = mk("Artist\\Album\\Song.flac");
        let explicit = mk("Artist\\Album\\Song (explicit)\\Song.flac");
        let unc = mk("Artist\\Album\\Song (uncensored)\\Song.flac");
        // Выключенная настройка — бонуса нет (и boost по умолчанию 0).
        assert_eq!(uncensored_boost_on("a\\Song (explicit).flac", false), 0);
        assert!(uncensored_boost_on("a\\Song (explicit).flac", true) > 0);
        let a = candidate_score(&plain, &q, true);
        let b = candidate_score(&explicit, &q, true);
        let c = candidate_score(&unc, &q, true);
        assert!(b > a, "explicit ({b}) выше plain ({a}) при равном остальном");
        assert!(c > a, "uncensored ({c}) выше plain ({a})");
        // Бонус меньше приоритета 24-bit (50 000) — «без цензуры» не тащит
        // плохой файл через хороший 24-bit.
        assert!(candidate_score(&unc, &q, true) - candidate_score(&plain, &q, true) < 50_000);
        // «dirty» и «без цензуры» тоже маркеры, plain и без маркеров — 0.
        assert_eq!(uncensored_boost_on("a\\t.flac", true), 0);
        assert!(uncensored_boost_on("a\\Album (dirty rip)\\t.flac", true) > 0);
        assert!(uncensored_boost_on("a\\Song без цензуры.flac", true) > 0);
    }

    #[test]
    fn flac_ranks_above_wav_even_when_wav_has_better_peer() {
        let c = |path: &str, depth: u32| AudioCandidate {
            id: "x".into(),
            provider: ProviderKind::Soulseek,
            title: "t".into(),
            remote_path: path.into(),
            size: 100,
            duration: None,
            bit_rate: None,
            sample_rate: Some(44_100),
            bit_depth: Some(depth),
            free_slot: true,
            queue_length: None,
            upload_speed: Some(5_000_000),
            locator: SourceLocator::Soulseek {
                username: "u".into(),
                remote_filename: "f".into(),
                size: 100,
            },
        };
        let q = SearchQuery {
            artist: "a".into(),
            title: "t".into(),
            album: None,
            duration: None,
            limit: 4,
        };
        // У WAV 24-bit, у FLAC 16-bit: формат важнее битности.
        let wav = c("Artist\\Album\\Song.wav", 24);
        let flac = c("Artist\\Album\\Song.flac", 16);
        assert_eq!(compare_candidates(&wav, &flac, &q), Ordering::Greater);
        assert_eq!(format_rank("a\\t.flac"), 0);
        assert_eq!(format_rank("a\\t.wav"), 1);
        assert_eq!(stream_mime("a\\t.wav"), "audio/wav");
        assert_eq!(stream_mime("a\\t.flac"), "audio/flac");
        assert_eq!(lossless_signature("a\\t.wav"), b"RIFF");
        assert_eq!(lossless_signature("a\\t.flac"), b"fLaC");
    }

    #[test]
    fn album_image_ranks_below_exact_track() {
        let image = AudioCandidate {
            id: "x".into(),
            provider: ProviderKind::Soulseek,
            title: "Artist - Album.flac".into(),
            remote_path: "Artist\\Artist - Album.flac".into(),
            // 400 МБ — размер образа альбома, длительность пиром не отдалась.
            size: 400_000_000,
            duration: None,
            bit_rate: None,
            sample_rate: None,
            bit_depth: None,
            free_slot: true,
            queue_length: None,
            upload_speed: Some(5_000_000),
            locator: SourceLocator::Soulseek {
                username: "u".into(),
                remote_filename: "f".into(),
                size: 400_000_000,
            },
        };
        let track = AudioCandidate {
            id: "y".into(),
            provider: ProviderKind::Soulseek,
            title: "Song.flac".into(),
            remote_path: "Artist\\Song.flac".into(),
            size: 30_000_000,
            duration: None,
            bit_rate: None,
            sample_rate: Some(44_100),
            bit_depth: Some(16),
            free_slot: false,
            queue_length: Some(3),
            upload_speed: Some(1_000_000),
            locator: SourceLocator::Soulseek {
                username: "u".into(),
                remote_filename: "f".into(),
                size: 30_000_000,
            },
        };
        let q = SearchQuery {
            artist: "Artist".into(),
            title: "Song".into(),
            album: None,
            // Трек ~3.5 минуты.
            duration: Some(Duration::from_secs(210)),
            limit: 4,
        };
        assert!(is_likely_cue_image(&image, &q));
        assert!(!is_likely_cue_image(&track, &q));
        // Образ уходит в конец даже при свободном слоте и большой скорости.
        assert_eq!(compare_candidates(&track, &image, &q), Ordering::Less);
        // Без знания длительности трека подозрение не строится.
        let q_no_dur = SearchQuery {
            duration: None,
            ..q
        };
        assert!(!is_likely_cue_image(&image, &q_no_dur));
    }
}
impl SoulseekProvider {
    /// Поиск со статистикой для журнала GUI: сколько пиров ответило,
    /// сколько подходящих FLAC нашлось. Пусто при «волнах» сети —
    /// пользователь должен видеть, почему трек не скачался.
    pub async fn search_with_stats(
        &self,
        query: &SearchQuery,
        cancel: CancellationToken,
    ) -> Result<(Vec<AudioCandidate>, SearchStats), P2pError> {
        self.ensure_connected(&cancel).await?;
        // Без ключевого слова «flac»: формат фильтруется по расширению у кандидатов
        // (FLAC и WAV), а жёсткое слово в запросе отсекало бы WAV-папки и уменьшало
        // выдачу. Токен «flac» в запросе — ограничение сверху, а не помощь.
        let text = query.text().to_string();
        debug!(query = %text, "Soulseek search");
        // Read-lock держим до конца поиска: builder привязан к клиенту, а
        // параллельные read-операции (передачи) не блокируются.
        let client = self.client.read().await;
        let responses = client
            .search(text)
            .idle_timeout(SEARCH_IDLE)
            .maximum_duration(SEARCH_MAX)
            .response_limit(100)
            .file_limit(5000)
            .into_future();
        let mut responses = match cancellable(responses, &cancel).await {
            Ok(Ok(r)) => r,
            Ok(Err(e)) => return Err(map_client_error("Soulseek: поиск не удался", e)),
            Err(e) => return Err(e),
        };
        let limit = query.limit.max(1);
        let mut candidates: Vec<AudioCandidate> = Vec::new();
        // Досрочное завершение: набрали `limit` кандидатов от РАЗНЫХ быстрых пиров
        // (free_slot + скорость) — даём SEARCH_GRACE на более быстрых и заканчиваем.
        // Мгновенного break по числу файлов одного пира нет: медленный пир с большой
        // папкой не обрывает поиск раньше времени.
        let mut good_peers: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut grace_deadline: Option<tokio::time::Instant> = None;
        // Сколько пиров вообще ответили: ноль при found=0 значит «сеть молчала»,
        // а не «ответы были, но без совпадений» — поиск Soulseek идёт волнами.
        let mut responses_seen = 0usize;
        loop {
            if cancel.is_cancelled() {
                return Err(P2pError::Cancelled);
            }
            // Уже набрали достаточно быстрых пиров — до конца grace, и выходим.
            let next = if let Some(deadline) = grace_deadline {
                let left = deadline.saturating_duration_since(tokio::time::Instant::now());
                match tokio::time::timeout(left, responses.next()).await {
                    Ok(v) => v,
                    Err(_) => break, // grace истёк
                }
            } else {
                match cancellable(responses.next(), &cancel).await {
                    Ok(v) => v,
                    Err(e) => return Err(e),
                }
            };
            let Some(response) = next else { break };
            responses_seen += 1;
            let mut matched = 0;
            for file in &response.files {
                if let Some(candidate) = Self::candidate(&response, file) {
                    if matches_query(&candidate, query) {
                        candidates.push(candidate);
                        matched += 1;
                    }
                }
            }
            if response.has_free_upload_slot && response.upload_speed > GOOD_SPEED && matched > 0 {
                good_peers.insert(response.username.clone());
                if good_peers.len() >= limit {
                    grace_deadline
                        .get_or_insert_with(|| tokio::time::Instant::now() + SEARCH_GRACE);
                }
            }
        }
        candidates.sort_by(|a, b| compare_candidates(a, b, query));
        // Один закрытый за CGNAT пир с пятью версиями трека не должен занять весь
        // топ: сначала лучший файл от каждого уникального пира, потом дубликаты.
        let mut seen_users = std::collections::HashSet::new();
        let mut primary = Vec::with_capacity(candidates.len());
        let mut secondary = Vec::new();
        for candidate in candidates {
            let user = match &candidate.locator {
                SourceLocator::Soulseek { username, .. } => username.clone(),
                _ => String::new(),
            };
            if seen_users.insert(user) {
                primary.push(candidate);
            } else {
                secondary.push(candidate);
            }
        }
        primary.extend(secondary);
        // Для устойчивости к NAT/CGNAT держим запас кандидатов для перебора,
        // а не только «limit для UI».
        let keep = limit.max(12);
        primary.truncate(keep);
        info!(
            query = %query.text(),
            responses = responses_seen,
            found = primary.len(),
            peers = good_peers.len(),
            "Soulseek lossless search finished"
        );
        let stats = SearchStats {
            responses: responses_seen,
            found: primary.len(),
            peers: good_peers.len(),
        };
        Ok((primary, stats))
    }
}
