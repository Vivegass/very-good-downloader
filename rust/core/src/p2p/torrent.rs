//! BitTorrent через librqbit: magnet → метаданные → выбор FLAC → файл/поток.

use std::collections::{HashMap, HashSet};
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use librqbit::ManagedTorrent;
use librqbit::{
    AddTorrent, AddTorrentOptions, AddTorrentResponse, ConnectionOptions, ListenerOptions, Session,
    PeerConnectionOptions, SessionOptions,
};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;
use tracing::{debug, info, warn};

use super::{
    cancellable, AudioCandidate, AudioSourceProvider, AudioStream, DownloadRequest,
    DownloadedAudio, P2pError, ProviderKind, SearchQuery, SourceLocator,
};
use crate::settings::Settings;
use crate::i18n::tr;
use crate::tr_format;

type ManagedTorrentHandle = Arc<ManagedTorrent>;

/// Таймаут скачивания .torrent-файла по HTTPS (Nyaa/Torznab): обычно
/// 15–80 КБ, хватает нескольких секунд даже на медленном зеркале.
const TORRENT_URL_TIMEOUT: Duration = Duration::from_secs(15);
/// Потолок ожидания первого куска файла при стриминге: мёртвый сид не
/// должен вешать ffmpeg на открывающемся Range-запросе.
const STREAM_PROBE_TIMEOUT: Duration = Duration::from_secs(20);
/// Потолок докачки крошечного CUE-листа.
const CUE_FILE_TIMEOUT: Duration = Duration::from_secs(25);

pub struct TorrentProvider {
    session: Arc<Session>,
    output: PathBuf,
    add_lock: Mutex<()>,
    handles: Mutex<HashMap<String, ManagedTorrentHandle>>,
}

#[derive(Clone, Debug)]
pub struct TorrentFile {
    pub index: usize,
    pub path: PathBuf,
    pub size: u64,
    pub absolute_path: PathBuf,
}

struct PartialDownload {
    path: PathBuf,
    _lock: std::fs::File,
}

impl PartialDownload {
    fn open(target: &Path, hash: &str, index: usize) -> std::io::Result<Self> {
        let dir = target.with_file_name(".vgd-torrent");
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(format!("{hash}-{index}.part"));
        let lock = std::fs::File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(path.with_extension("lock"))?;
        lock.try_lock().map_err(std::io::Error::from)?;
        Ok(Self { path, _lock: lock })
    }

    async fn output(&self, size: u64) -> std::io::Result<(tokio::fs::File, u64)> {
        let mut output = tokio::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .open(&self.path)
            .await?;
        let have = output.seek(std::io::SeekFrom::End(0)).await?;
        if have > size {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
        Ok((output, have))
    }

    fn publish(self, target: &Path, size: u64) -> std::io::Result<()> {
        let file = std::fs::File::open(&self.path)?;
        if size == 0 || file.metadata()?.len() != size {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
        crate::downloader::staged::publish_new(&self.path, target, file, size)?;
        std::fs::remove_file(self.path)
    }
}

impl TorrentProvider {
    pub async fn new(settings: &Settings, output: PathBuf) -> Result<Self, P2pError> {
        tokio::fs::create_dir_all(&output).await?;
        let socks = super::resolve_p2p_socks(settings).await?;
        // Прокси для BT-пиров — только в режиме «весь трафик»: селективный режим
        // и «напрямую» качают у пиров напрямую (DHT, трекеры и входящий порт
        // при этом работают как раньше).
        let socks = if settings.proxy_mode == crate::settings::ProxyMode::Global {
            socks
        } else {
            None
        };
        let opts = SessionOptions {
            // На Android directories не может определить project-dir для persistent DHT.
            // Оставляем DHT включённым, но храним его состояние только в памяти процесса.
            #[cfg(target_os = "android")]
            dht: Some(librqbit::DhtSessionConfig {
                persistence: None,
                ..Default::default()
            }),
            // P2P-движок приложения только скачивает: не раздаёт внешнюю музыку.
            disable_upload: true,
            // Через SOCKS5 пирский TCP уходит из-под DPI (рукопожатие
            // \x13BitTorrent protocol больше не режется ТСПУ). uTP и входящий
            // порт при этом гасятся: uTP-пакеты с plaintext-сигнатурой мимо
            // прокси слать нельзя.
            connect: Some(ConnectionOptions {
                proxy_url: socks.as_ref().map(|socks| socks.to_socks5_url()),
                enable_tcp: true,
                peer_opts: Some(PeerConnectionOptions {
                    connect_timeout: Some(Duration::from_secs(10)),
                    read_write_timeout: Some(Duration::from_secs(10)),
                    keep_alive_interval: Some(Duration::from_secs(30)),
                    ..Default::default()
                }),
            }),
            listen: if socks.is_some() {
                None
            } else {
                Some(ListenerOptions {
                    // На ПК — 0.0.0.0 + UPnP: входящие пиры работают, это даёт
                    // скорость. На Android иначе: мобильный CGNAT всё равно не
                    // пропускает входящие, UPnP бесполезен, а слушающий 0.0.0.0
                    // в публичной Wi-Fi сети открывает приложение всей подсети
                    // и провоцирует агрессивное убийство фонового процесса.
                    // Возвращаем прежнее поведение: loopback, без UPnP.
                    #[cfg(target_os = "android")]
                    listen_addr: SocketAddr::from((Ipv4Addr::LOCALHOST, 0)),
                    #[cfg(target_os = "android")]
                    enable_upnp_port_forwarding: false,
                    #[cfg(not(target_os = "android"))]
                    listen_addr: SocketAddr::from((Ipv4Addr::UNSPECIFIED, 0)),
                    #[cfg(not(target_os = "android"))]
                    enable_upnp_port_forwarding: true,
                    ..Default::default()
                })
            },
            disable_local_service_discovery: true,
            client_name_and_version: Some(format!(
                "Very Good Downloader/{}",
                crate::appinfo::APP_VERSION
            )),
            ..Default::default()
        };
        if let Some(socks) = &socks {
            info!(host = %socks.host, port = socks.port, "{}", tr("BitTorrent: пирские соединения через SOCKS5", "BitTorrent: peer connections via SOCKS5"));
        }
        let session = Session::new_with_opts(output.clone(), opts)
            .await
            .map_err(|e| {
                P2pError::Unavailable(tr_format!("librqbit: не запустилась сессия: {e:#}", "librqbit: couldn't start session: {e:#}"))
            })?;
        Ok(Self {
            session,
            output,
            add_lock: Mutex::new(()),
            handles: Mutex::new(HashMap::new()),
        })
    }

    /// Добавить раздачу. При `paused` — только получить метаданные, не качая:
    /// для выборки файлов до старта (дискография не задевает диск соседними
    /// альбомами). Качающий вызов потом снимет паузу через [`Self::choose_only`]
    /// или заново стартует раздачу целиком.
    async fn add(
        &self,
        magnet: &str,
        torrent_url: Option<&str>,
        cancel: &CancellationToken,
        paused: bool,
    ) -> Result<ManagedTorrentHandle, P2pError> {
        // add_torrent ждёт метаданные magnet. Serialize добавление, чтобы выбор
        // файлов не гонялся с уже существующим handle другого запроса.
        let _guard = self.add_lock.lock().await;
        let key = super::torrent_cache_key(magnet);
        let output = self.output.join(&key);
        tokio::fs::create_dir_all(&output).await?;
        let options = AddTorrentOptions {
            output_folder: Some(output.to_string_lossy().into_owned()),
            overwrite: true,
            paused,
            ..Default::default()
        };
        // Прямая .torrent-ссылка (Nyaa/Torznab): метаданные по HTTPS за 0.1–0.3 с
        // вместо 20-секундного BEP-9. Фоллбэк — magnet как раньше.
        let source = match torrent_url {
            Some(url) => match fetch_torrent_bytes(url, cancel).await {
                Ok(bytes) => {
                    debug!(url = %url, bytes = bytes.len(), "{}", tr(".torrent скачан по HTTPS", ".torrent downloaded over HTTPS"));
                    AddTorrent::from_bytes(bytes)
                }
                Err(e) => {
                    warn!(url = %url, error = %e, "{}", tr("не удалось скачать .torrent, фоллбэк на magnet", "couldn't download .torrent, falling back to magnet"));
                    AddTorrent::from_url(magnet.to_string())
                }
            },
            None => AddTorrent::from_url(magnet.to_string()),
        };
        let response = self.session.add_torrent(source, Some(options));
        let response = match cancellable(response, cancel).await {
            Ok(Ok(r)) => r,
            Ok(Err(e)) => {
                return Err(P2pError::Network(tr_format!("librqbit: magnet не разрешился: {e:#}", "librqbit: couldn't resolve magnet link: {e:#}"
                )))
            }
            Err(e) => return Err(e),
        };
        let handle = match response {
            AddTorrentResponse::Added(_, h) | AddTorrentResponse::AlreadyManaged(_, h) => h,
            AddTorrentResponse::ListOnly(_) => {
                return Err(P2pError::Other(
                    tr("librqbit: неожиданный list-only ответ", "librqbit: unexpected list-only response").into(),
                ))
            }
        };
        let initialized = handle.wait_until_initialized();
        match cancellable(initialized, cancel).await {
            Ok(Ok(())) => {
                debug!(
                    hash = ?handle.info_hash(),
                    files = handle.metadata.load().as_ref().map(|m| m.file_infos.len()).unwrap_or(0),
                    "{}",
                    tr("раздача добавлена, метаданные готовы", "torrent added, metadata ready")
                );
                self.handles.lock().await.insert(key, handle.clone());
                Ok(handle)
            }
            Ok(Err(e)) => Err(P2pError::Unavailable(tr_format!("librqbit: инициализация раздачи: {e:#}", "librqbit: torrent setup: {e:#}"
            ))),
            Err(e) => Err(e),
        }
    }

    /// Unload a torrent and remove only its own cache directory.
    pub async fn cleanup(&self, magnet: &str) {
        let key = super::torrent_cache_key(magnet);
        let handle = self.handles.lock().await.remove(&key);
        if let Some(handle) = handle {
            if let Err(e) = self.session.delete(handle.id().into(), true).await {
                debug!(
                    error = format!("{e:#}"),
                    "torrent already absent during cleanup"
                );
            }
        }
        let path = self.output.join(key);
        if let Err(e) = tokio::fs::remove_dir_all(&path).await {
            if e.kind() != std::io::ErrorKind::NotFound {
                warn!(path = %path.display(), error = %e, "torrent cache cleanup failed");
            }
        }
    }

    pub fn files(handle: &ManagedTorrentHandle) -> Result<Vec<TorrentFile>, P2pError> {
        let metadata = handle
            .metadata
            .load_full()
            .ok_or_else(|| P2pError::NotFound(tr("метаданные раздачи ещё не получены", "torrent metadata not available yet").into()))?;
        let output = handle.output_folder();
        Ok(metadata
            .file_infos
            .iter()
            .enumerate()
            .map(|(index, f)| TorrentFile {
                index,
                path: f.relative_filename.clone(),
                size: f.len,
                absolute_path: output.join(&f.relative_filename),
            })
            .collect())
    }

    pub fn flac_files(handle: &ManagedTorrentHandle) -> Result<Vec<TorrentFile>, P2pError> {
        let files = Self::files(handle)?
            .into_iter()
            .filter(|f| {
                f.path
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("flac"))
                    && f.size > 0
            })
            .collect::<Vec<_>>();
        if files.is_empty() {
            Err(P2pError::NotFound(tr("в раздаче нет FLAC-файлов", "torrent has no FLAC files").into()))
        } else {
            Ok(files)
        }
    }

    /// Файл раздачи по индексу среди файлов с любым из расширений.
    /// Раздача добавляется на паузе: метаданные без скачивания.
    pub async fn select_file(
        &self,
        locator: &SourceLocator,
        cancel: &CancellationToken,
        extensions: &[&str],
    ) -> Result<(ManagedTorrentHandle, TorrentFile), P2pError> {
        let SourceLocator::Torrent {
            magnet,
            file_index,
            torrent_url,
        } = locator
        else {
            return Err(P2pError::InvalidInput("не BitTorrent-источник".into()));
        };
        let handle = self
            .add(magnet, torrent_url.as_deref(), cancel, true)
            .await?;
        let files: Vec<TorrentFile> = Self::files(&handle)?
            .into_iter()
            .filter(|f| {
                f.size > 0
                    && f.path
                        .extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|e| extensions.iter().any(|x| e.eq_ignore_ascii_case(x)))
            })
            .collect();
        let file = files
            .iter()
            .find(|f| f.index == *file_index)
            .cloned()
            .ok_or_else(|| {
                let available = files
                    .iter()
                    .map(|f| f.index.to_string())
                    .collect::<Vec<_>>()
                    .join(", ");
                P2pError::NotFound(tr_format!("файл {file_index} не {} или не существует; индексы: {available}", "file {file_index} isn't {} or doesn't exist; indexes: {available}",
                    extensions.join("/")
                ))
            })?;
        Ok((handle, file))
    }

    /// Только .flac — прежнее поведение для скачивания/стрима целого файла.
    pub async fn select_flac(
        &self,
        locator: &SourceLocator,
        cancel: &CancellationToken,
    ) -> Result<(ManagedTorrentHandle, TorrentFile), P2pError> {
        self.select_file(locator, cancel, &["flac"]).await
    }

    /// Все FLAC-файлы раздачи (пусто — если FLAC там нет). Порядок как в метаданных.
    /// Раздача добавляется на паузе: метаданные без скачивания, выбор файлов — до старта.
    pub async fn flac_list(
        &self,
        magnet: &str,
        torrent_url: Option<&str>,
        cancel: &CancellationToken,
    ) -> Result<Vec<TorrentFile>, P2pError> {
        let handle = self.add(magnet, torrent_url, cancel, true).await?;
        Ok(Self::files(&handle)?
            .into_iter()
            .filter(|f| {
                f.path
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("flac"))
                    && f.size > 0
            })
            .collect())
    }

    /// Все файлы раздачи, включая CUE-листы и образы WV/APE (порядок как в
    /// метаданных). Раздача добавляется на паузе: метаданные без скачивания.
    pub async fn all_files(
        &self,
        magnet: &str,
        torrent_url: Option<&str>,
        cancel: &CancellationToken,
    ) -> Result<Vec<TorrentFile>, P2pError> {
        let handle = self.add(magnet, torrent_url, cancel, true).await?;
        Ok(Self::files(&handle)?
            .into_iter()
            .filter(|f| f.size > 0)
            .collect())
    }

    /// Скачать один маленький файл (CUE-лист) целиком: выбрать только его и
    /// дочитать через поток librqbit.
    pub async fn small_file_bytes(
        &self,
        locator: &SourceLocator,
        cancel: &CancellationToken,
    ) -> Result<Vec<u8>, P2pError> {
        let (handle, file) = self.select_file(locator, cancel, &["cue"]).await?;
        if file.size > super::cue::MAX_CUE_BYTES {
            return Err(P2pError::InvalidInput(tr_format!("файл {} слишком велик для CUE-листа ({} байт)", "file {} is too large for a CUE sheet ({} bytes)",
                file.path.display(),
                file.size
            )));
        }
        self.choose_only(&handle, file.index, cancel).await?;
        // Готовность доказывает только read_exact всех байтов из потока:
        // librqbit preallocate'ит sparse-файл полной длины, и метаданные
        // кэша показали бы нули как «готовый CUE».
        let input = handle
            .clone()
            .stream(file.index)
            .await
            .map_err(|e| P2pError::Unavailable(tr_format!("librqbit: открыть поток: {e:#}", "librqbit: opening stream: {e:#}")))?;
        stream_read_exact(input, file.size, cancel).await
    }

    async fn choose_only(
        &self,
        handle: &ManagedTorrentHandle,
        index: usize,
        cancel: &CancellationToken,
    ) -> Result<(), P2pError> {
        if handle.only_files().as_deref() == Some(&[index]) {
            return Ok(());
        }
        let wanted = HashSet::from([index]);
        let update = self.session.update_only_files(handle, &wanted);
        match cancellable(update, cancel).await {
            Ok(Ok(())) => {
                if handle.is_paused() {
                    match cancellable(self.session.unpause(handle), cancel).await {
                        Ok(Ok(())) => {}
                        Ok(Err(e)) => {
                            return Err(P2pError::Unavailable(tr_format!("librqbit: продолжение раздачи: {e:#}", "librqbit: resuming torrent: {e:#}"
                            )))
                        }
                        Err(e) => return Err(e),
                    }
                }
                Ok(())
            }
            Ok(Err(e)) => Err(P2pError::Unavailable(tr_format!("librqbit: выбор файла: {e:#}", "librqbit: selecting file: {e:#}"
            ))),
            Err(e) => Err(e),
        }
    }

    async fn candidate(
        &self,
        locator: &SourceLocator,
        cancel: CancellationToken,
    ) -> Result<AudioCandidate, P2pError> {
        let (handle, file) = self.select_flac(locator, &cancel).await?;
        Ok(AudioCandidate {
            id: format!("bt:{:?}:{}", handle.info_hash(), file.index),
            provider: ProviderKind::BitTorrent,
            title: file
                .path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "track.flac".into()),
            remote_path: file.path.to_string_lossy().into_owned(),
            size: file.size,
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

    async fn download_selected(
        &self,
        request: &DownloadRequest,
    ) -> Result<(ManagedTorrentHandle, TorrentFile), P2pError> {
        let (handle, file) = self.select_flac(&request.locator, &request.cancel).await?;
        self.choose_only(&handle, file.index, &request.cancel)
            .await?;
        let part = PartialDownload::open(
            &request.destination, &handle.info_hash().as_string(), file.index,
        )?;
        let (mut output, have) = part.output(file.size).await?;
        if have < file.size {
            let mut input =
                handle.clone().stream(file.index).await.map_err(|e| {
                    P2pError::Unavailable(tr_format!("librqbit: открыть поток: {e:#}", "librqbit: opening stream: {e:#}"))
                })?;
            input.seek(std::io::SeekFrom::Start(have)).await?;
            let mut left = file.size - have;
            let mut buffer = vec![0u8; 256 * 1024];
            let mut last_report = std::time::Instant::now();
            while left > 0 {
                let wanted = left.min(buffer.len() as u64) as usize;
                let read =
                    match cancellable(input.read(&mut buffer[..wanted]), &request.cancel).await {
                        Ok(Ok(n)) => n,
                        Ok(Err(e)) => {
                            return Err(P2pError::Network(tr_format!("librqbit: чтение потока: {e}", "librqbit: reading stream: {e}")))
                        }
                        Err(e) => return Err(e),
                    };
                if read == 0 {
                    return Err(P2pError::Unavailable(tr_format!("librqbit: поток закончился раньше времени, осталось {left} байт", "librqbit: stream ended early, {left} bytes remaining"
                    )));
                }
                output.write_all(&buffer[..read]).await?;
                left -= read as u64;
                if let Some(cb) = &request.progress {
                    if last_report.elapsed() >= Duration::from_millis(250) || left == 0 {
                        let stats = handle.stats();
                        cb(super::TransferProgress {
                            downloaded: file.size - left,
                            total: file.size,
                            bytes_per_second: stats
                                .live
                                .as_ref()
                                .map(|l| l.download_speed.as_bytes()),
                            message: tr_format!("BitTorrent: {}/{} файлов выбрано", "BitTorrent: {}/{} files selected",
                                stats.file_progress.len(),
                                handle
                                    .metadata
                                    .load()
                                    .as_ref()
                                    .map(|m| m.file_infos.len())
                                    .unwrap_or(0)
                            ),
                        });
                        last_report = std::time::Instant::now();
                    }
                }
            }
            output.flush().await?;
        }
        output.sync_all().await?;
        drop(output);
        if request.cancel.is_cancelled() {
            return Err(P2pError::Cancelled);
        }
        let copied = request.destination.clone();
        let size = file.size;
        tokio::task::spawn_blocking(move || part.publish(&copied, size))
            .await
            .map_err(std::io::Error::other)??;
        // Теги/обложку добавит общий music_download, поэтому результат — временная
        // копия в назначенной пользователю папке, а torrent-cache остаётся для сидирования
        // последующих Range-запросов (upload в этой сборке отключён).
        debug!(path = %request.destination.display(), "selected FLAC downloaded");
        Ok((handle, file))
    }
}

#[async_trait]
impl AudioSourceProvider for TorrentProvider {
    fn kind(&self) -> ProviderKind {
        ProviderKind::BitTorrent
    }

    async fn search(
        &self,
        _query: &SearchQuery,
        _cancel: CancellationToken,
    ) -> Result<Vec<AudioCandidate>, P2pError> {
        Err(P2pError::Unavailable(
            tr("BitTorrent не имеет встроенного поиска по названию: нужна magnet-ссылка", "BitTorrent has no built-in name search: use a magnet link").into(),
        ))
    }

    async fn resolve(
        &self,
        locator: &SourceLocator,
        cancel: CancellationToken,
    ) -> Result<AudioCandidate, P2pError> {
        self.candidate(locator, cancel).await
    }

    async fn download(&self, request: DownloadRequest) -> Result<DownloadedAudio, P2pError> {
        let (_, file) = self.download_selected(&request).await?;
        let actual = tokio::fs::metadata(&request.destination).await?.len();
        if actual != file.size {
            return Err(P2pError::Unavailable(tr_format!("librqbit: получено {actual} из {} байт", "librqbit: received {actual} of {} bytes",
                file.size
            )));
        }
        Ok(DownloadedAudio {
            path: request.destination.clone(),
            provider: ProviderKind::BitTorrent,
            source_description: format!("BitTorrent / {}", file.path.display()),
            locator: request.locator.clone(),
        })
    }

    async fn stream(
        &self,
        locator: &SourceLocator,
        cancel: CancellationToken,
    ) -> Result<AudioStream, P2pError> {
        // Образы CUE-раздач бывают и WV/APE, а трек без FLAC в раздаче — оригинальный WAV.
        let (handle, file) = self
            .select_file(locator, &cancel, &["flac", "wv", "ape", "wav"])
            .await?;
        self.choose_only(&handle, file.index, &cancel).await?;
        // Для HTTP используется уже заполненный torrent-файл; stream.rs может
        // читать его на любом offset, а librqbit заполняет недостающие куски.
        // Файл в cache не трогаем: stream отдаёт handle-backed логический файл.
        let mime = audio_mime(&file.path);
        let server = serve_torrent_stream(handle, file.clone(), mime, cancel).await?;
        let url = server.url();
        Ok(AudioStream {
            url,
            size: file.size,
            mime,
            provider: ProviderKind::BitTorrent,
            title: file
                .path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "track.flac".into()),
            server,
        })
    }

    async fn shutdown(&self) -> Result<(), P2pError> {
        self.session.stop().await;
        Ok(())
    }
}

/// Content-Type по расширению образа: у WV/APE и WAV свой MIME, а не audio/flac.
fn audio_mime(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .as_deref()
    {
        Some("wv") => "audio/x-wavpack",
        Some("ape") => "audio/x-ape",
        Some("wav") => "audio/wav",
        _ => "audio/flac",
    }
}

/// Ожидаемая магия файла по расширению: у WV/APE/WAV сигнатуры fLaC нет и быть не должно.
pub(crate) fn expected_signature(path: &Path) -> &'static [u8; 4] {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .as_deref()
    {
        Some("wv") => b"wvpk",  // WavPack
        Some("ape") => b"MAC ", // Monkey's Audio
        Some("wav") => b"RIFF", // WAV в контейнере RIFF
        _ => b"fLaC",
    }
}

/// Поток в torrent-cache: фабрика librqbit FileStream на каждый HTTP-запрос
/// (ffmpeg открывает начало и конец файла параллельно), с предварительным
/// probe первого куска — sparse-данные и мёртвые сиды отсекаются до ffmpeg.
async fn serve_torrent_stream(
    handle: ManagedTorrentHandle,
    file: TorrentFile,
    mime: &'static str,
    cancel: CancellationToken,
) -> Result<Arc<super::StreamServer>, P2pError> {
    // Probe: librqbit реально выкачивает нулевой кусок выбранного файла
    // до запуска ffmpeg. Ни Soulseek, ни BitTorrent больше не стартуют
    // ffmpeg вслепую на мёртвом пире. Сигнатура — по расширению: у WV/APE/WAV
    // магии fLaC нет и быть не должно.
    let mut probe = handle
        .clone()
        .stream(file.index)
        .await
        .map_err(|e| P2pError::Unavailable(tr_format!("librqbit: поток файла: {e:#}", "librqbit: file stream: {e:#}")))?;
    let mut signature = [0u8; 4];
    let probe_result = tokio::time::timeout(
        STREAM_PROBE_TIMEOUT,
        cancellable(probe.read_exact(&mut signature), &cancel),
    )
    .await;
    let expected = expected_signature(&file.path);
    match probe_result {
        Ok(Ok(Ok(_))) if &signature == expected => {}
        Ok(Ok(Ok(_))) => {
            return Err(P2pError::Unavailable(tr_format!("librqbit: выбранный файл не имеет сигнатуры {}", "librqbit: selected file is missing the {} signature",
                String::from_utf8_lossy(expected)
            )));
        }
        Ok(Ok(Err(e))) => {
            return Err(P2pError::Network(tr_format!("librqbit: ошибка чтения первого куска: {e:#}", "librqbit: error reading the first piece: {e:#}"
            )));
        }
        Ok(Err(cancel_err)) => return Err(cancel_err),
        Err(_) => {
            return Err(P2pError::Timeout(
                tr("librqbit: сиды не отдали первый кусок файла за 20 с", "librqbit: seeds didn't send the first piece within 20 s").into(),
            ));
        }
    }
    drop(probe);

    let index = file.index;
    let factory_handle = handle.clone();
    super::serve_seekable_factory(
        move || {
            let handle = factory_handle.clone();
            async move {
                handle
                    .stream(index)
                    .await
                    .map_err(|e| std::io::Error::other(format!("{e:#}")))
            }
        },
        file.size,
        mime,
        file.path.to_string_lossy().into_owned(),
        ProviderKind::BitTorrent,
        cancel,
    )
    .await
}

/// Дочитать `size` байт из потока librqbit. Готовым файл считается только
/// после успешного read_exact всех байтов: размер файла в кэше
/// (`metadata.len()`) не доказывает докачку — librqbit preallocate'ит
/// sparse-файл полной длины, и нули выглядели бы готовым CUE.
async fn stream_read_exact(
    mut input: impl tokio::io::AsyncRead + Unpin,
    size: u64,
    cancel: &CancellationToken,
) -> Result<Vec<u8>, P2pError> {
    let mut bytes = vec![0u8; size.min(super::cue::MAX_CUE_BYTES) as usize];
    match tokio::time::timeout(
        CUE_FILE_TIMEOUT,
        cancellable(input.read_exact(&mut bytes), cancel),
    )
    .await
    {
        Ok(Ok(Ok(_))) => Ok(bytes),
        Ok(Ok(Err(e))) => Err(P2pError::Network(tr_format!("librqbit: поток отдал не все байты: {e}", "librqbit: stream ended before all bytes arrived: {e}"
        ))),
        Ok(Err(e)) => Err(e),
        Err(_) => Err(P2pError::Timeout(tr_format!("источник не отдал все {size} байт за {CUE_FILE_TIMEOUT:?}", "source didn't deliver all {size} bytes within {CUE_FILE_TIMEOUT:?}"
        ))),
    }
}

/// Синхронный HTTP ядра в блокирующем потоке: байты .torrent-файла.
async fn fetch_torrent_bytes(
    url: &str,
    cancel: &CancellationToken,
) -> Result<bytes::Bytes, P2pError> {
    let url = url.to_string();
    let fetch_url = url.clone();
    let fetch = tokio::task::spawn_blocking(crate::net::inherit_proxy(move || {
        crate::http::get(&fetch_url)
            .timeout(TORRENT_URL_TIMEOUT.as_secs().max(1))
            .send()
    }));
    let response = tokio::select! {
        biased;
        _ = cancel.cancelled() => return Err(P2pError::Cancelled),
        result = fetch => result
            .map_err(|e| P2pError::Other(tr_format!(".torrent: поток: {e}", ".torrent: stream: {e}")))?
            .map_err(|e| P2pError::Network(format!(".torrent: {e}")))?,
    };
    if response.status != 200 {
        return Err(P2pError::Unavailable(tr_format!(".torrent: HTTP {} от {url}", ".torrent: HTTP {} from {url}",
            response.status
        )));
    }
    Ok(bytes::Bytes::from(response.body))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[tokio::test]
    async fn torrent_resume_preserves_prefix_and_isolates_writers() {
        let dir = std::env::temp_dir().join(format!("vgd-resume-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let target = dir.join("a.flac");
        let part = PartialDownload::open(&target, "abc", 1).unwrap();
        assert!(PartialDownload::open(&dir.join("b.flac"), "abc", 1).is_err());
        let (mut out, _) = part.output(10).await.unwrap();
        out.write_all(b"ABCD").await.unwrap();
        out.flush().await.unwrap();
        drop(out);
        drop(part);
        for (hash, index) in [("abc", 2), ("def", 1)] {
            let other = PartialDownload::open(&target, hash, index).unwrap();
            assert_eq!(other.output(10).await.unwrap().1, 0);
        }
        let part = PartialDownload::open(&target, "abc", 1).unwrap();
        let (mut out, have) = part.output(10).await.unwrap();
        assert_eq!(have, 4);
        out.write_all(b"EFGHIJ").await.unwrap();
        out.flush().await.unwrap();
        drop(out);
        part.publish(&target, 10).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"ABCDEFGHIJ");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn torrent_existing_file_never_becomes_a_partial() {
        let dir = std::env::temp_dir().join(format!("vgd-existing-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let target = dir.join("a.flac");
        for (index, bytes) in [b"old".as_slice(), b"unrelated!"].iter().enumerate() {
            let part = PartialDownload::open(&target, "abc", index).unwrap();
            std::fs::write(&target, bytes).unwrap();
            assert_eq!(part.output(10).await.unwrap().1, 0);
            std::fs::write(&part.path, b"ABCDEFGHIJ").unwrap();
            assert!(part.publish(&target, 10).is_err());
            assert_eq!(std::fs::read(&target).unwrap(), *bytes);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn output_join_keeps_relative_torrent_path() {
        let root = PathBuf::from("cache");
        let file = Path::new("Album/01 track.flac");
        assert_eq!(root.join(file), PathBuf::from("cache/Album/01 track.flac"));
    }

    #[tokio::test]
    async fn reads_exact_bytes_from_stream() {
        let data = b"TITLE \"x\"\nTRACK 01 AUDIO\nINDEX 01 00:00:00\n".to_vec();
        let read = stream_read_exact(&data[..], data.len() as u64, &CancellationToken::new())
            .await
            .expect("все байты читаются");
        assert_eq!(read, data);
        // Источник отдал меньше байт, чем заявлено: НЕ готовый файл, ошибка
        // вместо нулей «preallocated длины».
        assert!(
            stream_read_exact(&data[..10], data.len() as u64, &CancellationToken::new())
                .await
                .is_err()
        );
        // Отмена операции важнее чтения.
        let token = CancellationToken::new();
        token.cancel();
        assert!(matches!(
            stream_read_exact(&data[..], data.len() as u64, &token).await,
            Err(P2pError::Cancelled)
        ));
    }

    #[test]
    fn audio_mime_matches_extension() {
        let flac = Path::new("Album/Artist - Album.flac");
        let wv = Path::new("Album/Artist - Album.wv");
        let ape = Path::new("Album/Artist - Album.ape");
        let wav = Path::new("Album/Artist - Album.wav");
        assert_eq!(audio_mime(flac), "audio/flac");
        assert_eq!(audio_mime(wv), "audio/x-wavpack");
        assert_eq!(audio_mime(ape), "audio/x-ape");
        assert_eq!(audio_mime(wav), "audio/wav");
        assert_eq!(audio_mime(Path::new("noext")), "audio/flac");
    }

    #[test]
    fn signature_matches_extension() {
        let flac = Path::new("Album/Artist - Album.flac");
        let wv = Path::new("Album/Artist - Album.wv");
        let ape = Path::new("Album/Artist - Album.ape");
        let wav = Path::new("Album/01 Track.wav");
        assert_eq!(expected_signature(flac), b"fLaC");
        assert_eq!(expected_signature(wv), b"wvpk");
        assert_eq!(expected_signature(ape), b"MAC ");
        assert_eq!(expected_signature(wav), b"RIFF");
    }
}
