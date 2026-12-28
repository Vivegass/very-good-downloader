//! Bounded `upload.getFile` streaming for C11.

use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

use super::{
    candidate::TgCandidate,
    search::SourcedCandidate,
    transport::{merge_probe_terminal, OperationDeadline, TelegramTransport, TelegramTransportError},
};
use futures::{stream, StreamExt};
use grammers_tl_types::{
    enums::{messages::Messages, upload::File as UploadFile, InputMessage, InputPeer},
    functions,
    types::{InputDocumentFileLocation, InputMessageId},
};

pub(crate) mod ranges;

const CHUNK_SIZE: usize = 512 * 1024;
const FLAC_PROBE_SIZE: usize = 4096;
const FLAC_PROBE_BUDGET: Duration = Duration::from_secs(5);
const MAX_IN_FLIGHT: usize = 4;
const MAX_MIGRATIONS: usize = 2;
static PART_ID: AtomicU64 = AtomicU64::new(0);

#[derive(Debug)]
pub(crate) enum DownloadError {
    Cancelled,
    Timeout,
    ConnectionLost,
    ReviewRequired,
    FloodWait { seconds: u32 },
    Transport,
    Rpc(String),
    InvalidResponse,
    Io,
    InvalidSource,
}

impl From<TelegramTransportError> for DownloadError {
    fn from(error: TelegramTransportError) -> Self {
        match error {
            TelegramTransportError::Cancelled => Self::Cancelled,
            TelegramTransportError::Timeout => Self::Timeout,
            TelegramTransportError::ConnectionLost => Self::ConnectionLost,
            TelegramTransportError::ReviewRequired => Self::ReviewRequired,
            TelegramTransportError::FloodWait { seconds } => Self::FloodWait { seconds },
            TelegramTransportError::Rpc { name, .. } => Self::Rpc(name),
            _ => Self::Transport,
        }
    }
}

pub(crate) trait FileBackend: Send + Sync {
    fn get_chunk<'a>(
        &'a self,
        candidate: &'a TgCandidate,
        offset: u64,
        limit: usize,
        deadline: OperationDeadline,
    ) -> DownloadFuture<'a, Vec<u8>>;

    fn reconnect<'a>(
        &'a self,
        deadline: OperationDeadline,
    ) -> DownloadFuture<'a, ()>;

    fn refresh<'a>(
        &'a self,
        sourced: &'a SourcedCandidate,
        deadline: OperationDeadline,
    ) -> DownloadFuture<'a, TgCandidate>;
}

async fn get_chunk_with_retry(
    backend: &dyn FileBackend,
    candidate: &TgCandidate,
    offset: u64,
    limit: usize,
    deadline: OperationDeadline,
) -> Result<Vec<u8>, DownloadError> {
    match backend
        .get_chunk(candidate, offset, limit, deadline.clone())
        .await
    {
        Err(DownloadError::ConnectionLost) => {
            backend.reconnect(deadline.clone()).await?;
            backend
                .get_chunk(candidate, offset, limit, deadline)
                .await
        }
        result => result,
    }
}

type DownloadFuture<'a, T> =
    std::pin::Pin<Box<dyn std::future::Future<Output = Result<T, DownloadError>> + Send + 'a>>;

/// Read declared FLAC quality for ranking only. Missing headers, other formats
/// and slow probes leave candidates eligible for ordinary full verification.
/// A typed Telegram hold is not a quality miss: propagate it before the
/// shared attempt deadline can disguise it as an ordinary timeout.
pub(crate) async fn probe_flac_candidates(
    transport: &TelegramTransport,
    candidates: &[SourcedCandidate],
    deadline: OperationDeadline,
) -> Result<Vec<Option<crate::media::AudioQuality>>, TelegramTransportError> {
    let backend = GrammersFileBackend::new(transport);
    probe_flac_candidates_with_backend(transport, &backend, candidates, deadline).await
}

async fn probe_flac_candidates_with_backend(
    transport: &TelegramTransport,
    backend: &dyn FileBackend,
    candidates: &[SourcedCandidate],
    deadline: OperationDeadline,
) -> Result<Vec<Option<crate::media::AudioQuality>>, TelegramTransportError> {
    let mut qualities = vec![None; candidates.len()];
    let mut terminal = None;
    if candidates.len() >= 2 {
        let mut probes = stream::iter(
            candidates
                .iter()
                .enumerate()
                .filter(|(_, sourced)| sourced.candidate.extension == "flac")
                .map(|(index, sourced)| {
                    let deadline = deadline.clone();
                    async move { (index, probe_flac(backend, sourced, deadline).await) }
                }),
        )
        .buffer_unordered(MAX_IN_FLIGHT);
        // Keep completed results when the optional preflight budget expires.
        // Don't pass this shorter deadline to the transport: that would close
        // its pool. Drop any unfinished leases BEFORE reprojecting the gate.
        let until = tokio::time::Instant::now() + FLAC_PROBE_BUDGET;
        while let Ok(Some((index, result))) = tokio::time::timeout_at(until, probes.next()).await {
            match result {
                Ok(quality) => qualities[index] = quality,
                Err(error) => {
                    let typed = match error {
                        DownloadError::Cancelled => TelegramTransportError::Cancelled,
                        DownloadError::ReviewRequired => TelegramTransportError::ReviewRequired,
                        DownloadError::FloodWait { seconds } => TelegramTransportError::FloodWait { seconds },
                        _ => continue, // optional metadata miss, not a hold
                    };
                    terminal = merge_probe_terminal(terminal, typed);
                    if terminal == Some(TelegramTransportError::Cancelled) { break; }
                }
            }
        }
        drop(probes);
    }
    transport.check_after_optional_probe(&deadline, terminal)?;
    Ok(qualities)
}

async fn probe_flac(
    backend: &dyn FileBackend,
    sourced: &SourcedCandidate,
    deadline: OperationDeadline,
) -> Result<Option<crate::media::AudioQuality>, DownloadError> {
    deadline.ensure_active()?;
    let bytes = match backend
        .get_chunk(&sourced.candidate, 0, FLAC_PROBE_SIZE, deadline.clone())
        .await
    {
        Err(DownloadError::Rpc(name)) if is_stale_reference(&name) => {
            let refreshed = backend.refresh(sourced, deadline.clone()).await?;
            verify_refreshed(&sourced.candidate, &refreshed)?;
            backend
                .get_chunk(&refreshed, 0, FLAC_PROBE_SIZE, deadline)
                .await?
        }
        result => result?,
    };
    Ok(flac_stream_info(&bytes))
}

fn flac_stream_info(bytes: &[u8]) -> Option<crate::media::AudioQuality> {
    // Native FLAC starts with a 34-byte STREAMINFO block (type 0).
    if bytes.len() < 42
        || &bytes[..4] != b"fLaC"
        || bytes[4] & 0x7f != 0
        || bytes[5..8] != [0, 0, 34]
    {
        return None;
    }
    // The packed field is sample rate (20), channels minus one (3), bits
    // per sample minus one (5), and total samples (36).
    let packed = u64::from_be_bytes(bytes[18..26].try_into().ok()?);
    let sample_rate = (packed >> 44) as u32;
    let bit_depth = ((packed >> 36) & 31) as u32 + 1;
    // The full probe can report the decoder's wider sample format for unusual
    // depths (e.g. 20-bit FLAC as s32), so those headers can't establish a ceiling.
    (sample_rate > 0 && matches!(bit_depth, 16 | 24 | 32)).then_some(crate::media::AudioQuality {
        bit_depth,
        sample_rate,
        padded: false,
        upsampled: false,
    })
}

/// Stream a source into a unique sibling part file. The guard removes both the
/// uncommitted part and any reserved artifacts on every exit path.
pub(crate) async fn download_candidate(
    transport: &TelegramTransport,
    sourced: &SourcedCandidate,
    directory: &Path,
    deadline: OperationDeadline,
) -> Result<PathBuf, DownloadError> {
    let backend = GrammersFileBackend::new(transport);
    download_with_backend(&backend, sourced, directory, deadline).await
}

async fn download_with_backend(
    backend: &dyn FileBackend,
    sourced: &SourcedCandidate,
    directory: &Path,
    deadline: OperationDeadline,
) -> Result<PathBuf, DownloadError> {
    let size =
        usize::try_from(sourced.candidate.size).map_err(|_| DownloadError::InvalidResponse)?;
    if size == 0 || sourced.candidate.extension.is_empty() {
        return Err(DownloadError::InvalidResponse);
    }
    fs::create_dir_all(directory).map_err(|_| DownloadError::Io)?;
    let (part_path, file) = reserve_part(directory, &sourced.candidate.extension)?;
    let mut reservation = PartReservation {
        part_path: part_path.clone(),
        file: Some(file),
    };
    let mut candidate = sourced.candidate.clone();
    let mut refreshed = false;
    let mut written = 0usize;

    while written < size {
        deadline.ensure_active().map_err(DownloadError::from)?;
        let count = ((size - written).div_ceil(CHUNK_SIZE)).min(MAX_IN_FLIGHT);
        let requests = (0..count).map(|i| {
            let offset = written + i * CHUNK_SIZE;
            let backend = backend;
            let candidate = &candidate;
            let deadline = deadline.clone();
            async move {
                let expected = (size - offset).min(CHUNK_SIZE);
                let bytes = get_chunk_with_retry(
                    backend,
                    candidate,
                    offset as u64,
                    CHUNK_SIZE,
                    deadline,
                )
                .await?;
                if bytes.len() != expected {
                    return Err(DownloadError::InvalidResponse);
                }
                Ok::<_, DownloadError>((offset, bytes))
            }
        });
        let chunks = stream::iter(requests)
            .buffer_unordered(MAX_IN_FLIGHT)
            .collect::<Vec<_>>()
            .await;
        if let Some(error) = chunks.iter().find_map(|r| r.as_ref().err()) {
            if matches!(error, DownloadError::Rpc(name) if is_stale_reference(name)) && !refreshed {
                candidate = backend.refresh(sourced, deadline.clone()).await?;
                verify_refreshed(&sourced.candidate, &candidate)?;
                refreshed = true;
                continue;
            }
            return Err(match chunks.into_iter().find_map(Result::err) {
                Some(e) => e,
                None => DownloadError::InvalidResponse,
            });
        }
        let mut chunks = chunks.into_iter().map(Result::unwrap).collect::<Vec<_>>();
        chunks.sort_by_key(|(offset, _)| *offset);
        for (offset, bytes) in chunks {
            if offset != written {
                return Err(DownloadError::InvalidResponse);
            }
            reservation
                .file
                .as_mut()
                .ok_or(DownloadError::Io)?
                .write_all(&bytes)
                .map_err(|_| DownloadError::Io)?;
            written = written
                .checked_add(bytes.len())
                .ok_or(DownloadError::InvalidResponse)?;
        }
    }
    deadline.ensure_active().map_err(DownloadError::from)?;
    let file = reservation.file.as_mut().ok_or(DownloadError::Io)?;
    file.flush()
        .and_then(|_| file.sync_all())
        .map_err(|_| DownloadError::Io)?;
    drop(reservation.file.take());
    let final_path = publish(&part_path, directory, &sourced.candidate)?;
    reservation.part_path = PathBuf::new();
    Ok(final_path)
}

fn is_stale_reference(name: &str) -> bool {
    matches!(
        name,
        "FILE_REFERENCE_EXPIRED" | "FILE_REFERENCE_INVALID" | "FILE_REFERENCE_EMPTY"
    )
}

fn verify_refreshed(original: &TgCandidate, updated: &TgCandidate) -> Result<(), DownloadError> {
    if original.document_id != updated.document_id || original.size != updated.size {
        Err(DownloadError::InvalidSource)
    } else {
        Ok(())
    }
}

struct PartReservation {
    part_path: PathBuf,
    file: Option<File>,
}

impl Drop for PartReservation {
    fn drop(&mut self) {
        drop(self.file.take());
        if !self.part_path.as_os_str().is_empty() {
            let _ = fs::remove_file(&self.part_path);
        }
    }
}

fn reserve_part(directory: &Path, extension: &str) -> Result<(PathBuf, File), DownloadError> {
    loop {
        let id = PART_ID.fetch_add(1, Ordering::Relaxed);
        let path = directory.join(format!(".telegram-{id}.{extension}.part"));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((path, file)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => return Err(DownloadError::Io),
        }
    }
}

fn publish(
    part: &Path,
    directory: &Path,
    candidate: &TgCandidate,
) -> Result<PathBuf, DownloadError> {
    let stem = safe_stem(&candidate.file_name);
    loop {
        let id = PART_ID.fetch_add(1, Ordering::Relaxed);
        let suffix = if id == 0 {
            String::new()
        } else {
            format!(" ({id})")
        };
        let path = directory.join(format!("{stem}{suffix}.{}", candidate.extension));
        // A later cleanup can remove a sidecar, and explicit WAV conversion
        // writes a sibling FLAC. Never reserve a conflicting basename.
        if path.with_extension("lrc").exists()
            || (candidate.extension == "wav" && path.with_extension("flac").exists())
            || (candidate.extension == "flac" && path.with_extension("wav").exists()) {
            continue;
        }
        match fs::hard_link(part, &path) {
            Ok(()) => {
                fs::remove_file(part).map_err(|_| {
                    let _ = fs::remove_file(&path);
                    DownloadError::Io
                })?;
                return Ok(path);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => return Err(DownloadError::Io),
        }
    }
}

/// Use the same exclusive reservation and collision-free publishing as a
/// transfer. Never materialize the ZIP entry's path, even temporarily.
pub(super) fn write_member(
    dir: &Path,
    candidate: &TgCandidate,
    write: impl FnOnce(&mut File) -> std::io::Result<()>,
) -> Result<PathBuf, DownloadError> {
    let (part_path, file) = reserve_part(dir, &candidate.extension)?;
    let mut guard = PartReservation {
        part_path,
        file: Some(file),
    };
    write(guard.file.as_mut().unwrap()).map_err(|_| DownloadError::Io)?;
    drop(guard.file.take());
    let path = publish(&guard.part_path, dir, candidate)?;
    guard.part_path = PathBuf::new();
    Ok(path)
}

fn safe_stem(name: &str) -> String {
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let cleaned: String = stem
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let cleaned = cleaned.trim().trim_matches('.');
    if cleaned.is_empty() {
        "telegram-audio".into()
    } else {
        cleaned.chars().take(120).collect()
    }
}

struct GrammersFileBackend<'a> {
    transport: &'a TelegramTransport,
    replacement: tokio::sync::RwLock<Option<TelegramTransport>>,
}

impl<'a> GrammersFileBackend<'a> {
    fn new(transport: &'a TelegramTransport) -> Self {
        Self {
            transport,
            replacement: tokio::sync::RwLock::new(None),
        }
    }

    async fn reconnect(&self, deadline: OperationDeadline) -> Result<(), DownloadError> {
        let mut replacement = self.replacement.write().await;
        let transport = replacement.as_ref().unwrap_or(self.transport);
        *replacement = Some(transport.reconnect(deadline).await?);
        Ok(())
    }
}

impl FileBackend for GrammersFileBackend<'_> {
    fn get_chunk<'a>(
        &'a self,
        candidate: &'a TgCandidate,
        offset: u64,
        limit: usize,
        deadline: OperationDeadline,
    ) -> DownloadFuture<'a, Vec<u8>> {
        Box::pin(async move {
            if offset % 4096 != 0 || limit > 1024 * 1024 || limit % 4096 != 0 {
                return Err(DownloadError::InvalidResponse);
            }
            let location = InputDocumentFileLocation {
                id: candidate.document_id,
                access_hash: candidate.access_hash,
                file_reference: candidate.file_reference.clone(),
                thumb_size: String::new(),
            };
            let request = functions::upload::GetFile {
                precise: false,
                cdn_supported: false,
                location: location.into(),
                offset: i64::try_from(offset).map_err(|_| DownloadError::InvalidResponse)?,
                limit: i32::try_from(limit).map_err(|_| DownloadError::InvalidResponse)?,
            };
            let mut dc = candidate.dc_id;
            let mut migrations = 0;
            let mut auth_attempted = None;
            let replacement = self.replacement.read().await;
            let transport = replacement.as_ref().unwrap_or(self.transport);
            loop {
                match transport
                    .invoke_in_dc(dc, &request, deadline.clone())
                    .await
                {
                    Ok(UploadFile::File(file)) => return Ok(file.bytes),
                    Ok(UploadFile::CdnRedirect(_)) => {
                        return Err(DownloadError::Rpc("FILE_CDN_UNSUPPORTED".into()));
                    }
                    Err(TelegramTransportError::Rpc { name, .. })
                        if name.starts_with("FILE_MIGRATE_") && migrations < MAX_MIGRATIONS =>
                    {
                        dc = name["FILE_MIGRATE_".len()..]
                            .parse()
                            .map_err(|_| DownloadError::Rpc(name))?;
                        migrations += 1;
                    }
                    Err(TelegramTransportError::Rpc { name, .. })
                        if name == "AUTH_KEY_UNREGISTERED"
                            && auth_attempted != Some(dc)
                            && dc != transport.home_dc_id()? =>
                    {
                        transport.authorize_file_dc(dc, deadline.clone()).await?;
                        auth_attempted = Some(dc);
                    }
                    Err(error) => return Err(error.into()),
                }
            }
        })
    }

    fn reconnect<'a>(
        &'a self,
        deadline: OperationDeadline,
    ) -> DownloadFuture<'a, ()> {
        Box::pin(async move { GrammersFileBackend::reconnect(self, deadline).await })
    }

    fn refresh<'a>(
        &'a self,
        sourced: &'a SourcedCandidate,
        deadline: OperationDeadline,
    ) -> DownloadFuture<'a, TgCandidate> {
        Box::pin(async move {
            let id: InputMessage = InputMessageId {
                id: sourced.candidate.message_id,
            }
            .into();
            let replacement = self.replacement.read().await;
            let transport = replacement.as_ref().unwrap_or(self.transport);
            let result = match &sourced.source_peer {
                InputPeer::Channel(channel) => {
                    let request = functions::channels::GetMessages {
                        channel: grammers_tl_types::types::InputChannel {
                            channel_id: channel.channel_id,
                            access_hash: channel.access_hash,
                        }
                        .into(),
                        id: vec![id],
                    };
                    transport.invoke(&request, deadline).await?
                }
                _ => {
                    let request = functions::messages::GetMessages { id: vec![id] };
                    transport.invoke(&request, deadline).await?
                }
            };
            let messages = match result {
                Messages::Messages(m) => m.messages,
                Messages::Slice(m) => m.messages,
                Messages::ChannelMessages(m) => m.messages,
                Messages::NotModified(_) => return Err(DownloadError::InvalidSource),
            };
            for message in messages {
                if let grammers_tl_types::enums::Message::Message(message) = message {
                    if message.id != sourced.candidate.message_id {
                        continue;
                    }
                    if let Some(grammers_tl_types::enums::MessageMedia::Document(media)) =
                        message.media
                    {
                        if let Some(grammers_tl_types::enums::Document::Document(document)) =
                            media.document
                        {
                            let refreshed = if sourced.source_peer_key == "bot" {
                                super::candidate::bot_candidate(message.id, &document)
                            } else if matches!(sourced.source_peer_key.as_str(), "saved" | "archive") {
                                super::candidate::library_document(message.id, &document)
                            } else {
                                super::candidate::candidate_from_document(message.id, &document)
                            }.map_err(|_| DownloadError::InvalidSource)?;
                            verify_refreshed(&sourced.candidate, &refreshed)?;
                            return Ok(refreshed);
                        }
                    }
                }
            }
            Err(DownloadError::InvalidSource)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        sync::{
            atomic::{AtomicBool, AtomicUsize, Ordering as AtomicOrdering},
            Mutex,
        },
        time::Duration,
    };
    use tokio_util::sync::CancellationToken;

    struct Fake {
        bytes: Vec<u8>,
        refresh_to: Option<TgCandidate>,
        calls: Mutex<Vec<(u64, usize)>>,
        attempts: Mutex<Vec<(u64, usize)>>,
        cancel: Option<CancellationToken>,
        stale_once: AtomicBool,
        reset_offset: Option<u64>,
        resets_remaining: AtomicUsize,
    }

    impl FileBackend for Fake {
        fn get_chunk<'a>(
            &'a self,
            _c: &'a TgCandidate,
            offset: u64,
            limit: usize,
            _d: OperationDeadline,
        ) -> DownloadFuture<'a, Vec<u8>> {
            Box::pin(async move {
                if self
                    .cancel
                    .as_ref()
                    .is_some_and(CancellationToken::is_cancelled)
                {
                    return Err(DownloadError::Cancelled);
                }
                if offset == 0 && !self.stale_once.swap(true, AtomicOrdering::SeqCst) {
                    return Err(DownloadError::Rpc("FILE_REFERENCE_EXPIRED".into()));
                }
                self.attempts.lock().unwrap().push((offset, limit));
                if self.reset_offset == Some(offset)
                    && self
                        .resets_remaining
                        .try_update(
                            AtomicOrdering::SeqCst,
                            AtomicOrdering::SeqCst,
                            |remaining| remaining.checked_sub(1),
                        )
                        .is_ok()
                {
                    return Err(DownloadError::ConnectionLost);
                }
                tokio::time::sleep(Duration::from_millis(
                    4u64.saturating_sub(offset as u64 / CHUNK_SIZE as u64),
                ))
                .await;
                self.calls.lock().unwrap().push((offset, limit));
                let start = offset as usize;
                Ok(self.bytes[start..(start + limit).min(self.bytes.len())].to_vec())
            })
        }
        fn reconnect<'a>(
            &'a self,
            _d: OperationDeadline,
        ) -> DownloadFuture<'a, ()> {
            Box::pin(async { Ok(()) })
        }
        fn refresh<'a>(
            &'a self,
            _s: &'a SourcedCandidate,
            _d: OperationDeadline,
        ) -> DownloadFuture<'a, TgCandidate> {
            Box::pin(async move { self.refresh_to.clone().ok_or(DownloadError::InvalidSource) })
        }
    }

    fn sourced(size: usize) -> SourcedCandidate {
        SourcedCandidate {
            candidate: TgCandidate {
                message_id: 8,
                document_id: 55,
                access_hash: 3,
                file_reference: vec![1],
                dc_id: 2,
                size: size as i64,
                mime_type: "audio/flac".into(),
                file_name: "test.flac".into(),
                extension: "flac".into(),
                title: "test".into(),
                performer: "artist".into(),
                duration: 1,
                bitrate_bps: 1,
            },
            source_peer: InputPeer::Chat(grammers_tl_types::types::InputPeerChat { chat_id: 7 }),
            source_peer_key: "test".into(),
        }
    }

    fn deadline(cancel: CancellationToken) -> OperationDeadline {
        TelegramTransport::capture_deadline(cancel, Some(Duration::from_secs(10))).unwrap()
    }

    fn temp() -> PathBuf {
        std::env::temp_dir().join(format!(
            "vgd-telegram-download-{}",
            PART_ID.fetch_add(1, Ordering::Relaxed)
        ))
    }

    #[test]
    fn telegram_zip_selects_only_matching_pages() {
        let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        writer.start_file("disc/Test (Radio Edit).flac", opts).unwrap();
        writer.write_all(b"selected").unwrap();
        writer.start_file("disc/Test (Original Mix).flac", opts).unwrap();
        writer.write_all(&vec![1; CHUNK_SIZE * 5]).unwrap();
        let bytes = writer.finish().unwrap().into_inner();
        let mut src = sourced(bytes.len());
        src.candidate.extension = "zip".into();
        let fake = Fake {
            bytes,
            refresh_to: Some(src.candidate.clone()),
            calls: Mutex::new(Vec::new()),
            attempts: Mutex::new(Vec::new()),
            cancel: None,
            stale_once: AtomicBool::new(false),
            reset_offset: Some(0),
            resets_remaining: AtomicUsize::new(1),
        };
        let dir = temp();
        fs::create_dir_all(&dir).unwrap();
        crate::p2p::block_on(async {
            let cancel = CancellationToken::new();
            let operation = deadline(cancel.clone());
            let select = |name| ranges::selected_with(
                &fake, &src, &dir, &operation, name, |_| {},
            );
            assert!(select("missing").unwrap().is_err());
            assert!(fake.calls.lock().unwrap().iter().all(|(off,_)| *off > 0));
            let paths = select("Test Radio Edit").unwrap().unwrap();
            assert_eq!(paths.len(), 1);
            assert_eq!(fs::read(&paths[0]).unwrap(), b"selected");
            fs::remove_file(&paths[0]).unwrap();
            assert!(fake.calls.lock().unwrap().iter().all(|(off,_)|
                *off == 0 || *off >= (CHUNK_SIZE * 4) as u64));
            cancel.cancel();
            assert!(matches!(select("Test"), Err(DownloadError::Cancelled)));
        });
        fs::remove_dir(dir).unwrap();
    }

    #[tokio::test]
    async fn telegram_flac_probe_reads_only_header_and_refreshes_reference() {
        let src = sourced(CHUNK_SIZE * 3);
        let mut bytes = vec![0; src.candidate.size as usize];
        bytes[..8].copy_from_slice(b"fLaC\x80\x00\x00\x22");
        let packed = (96_000_u64 << 44) | (1 << 41) | (23 << 36) | 22_560_000;
        bytes[18..26].copy_from_slice(&packed.to_be_bytes());
        assert!(flac_stream_info(&bytes[..41]).is_none());
        assert!(flac_stream_info(&bytes[4..]).is_none());
        let mut unusual = bytes[..42].to_vec();
        let packed_20_bit = (packed & !(31 << 36)) | (19 << 36);
        unusual[18..26].copy_from_slice(&packed_20_bit.to_be_bytes());
        assert!(flac_stream_info(&unusual).is_none());
        let mut refreshed = src.candidate.clone();
        refreshed.file_reference = vec![2];
        let fake = Fake {
            bytes,
            refresh_to: Some(refreshed),
            calls: Mutex::new(Vec::new()),
            attempts: Mutex::new(Vec::new()),
            cancel: None,
            stale_once: AtomicBool::new(false),
            reset_offset: None,
            resets_remaining: AtomicUsize::new(0),
        };
        let quality = probe_flac(&fake, &src, deadline(CancellationToken::new()))
            .await
            .unwrap()
            .unwrap();
        assert_eq!((quality.bit_depth, quality.sample_rate), (24, 96_000));
        assert_eq!(*fake.calls.lock().unwrap(), [(0, 4096)]);
    }

    // Exercise the real transport admission/completion journal with a
    // synthetic future only; no SDK request, user profile or network.
    struct ProbeTransport<'a> {
        transport: &'a TelegramTransport,
        polls: AtomicUsize,
        fail_wait_write: bool,
        cancel_after_wait: Option<CancellationToken>,
    }

    impl FileBackend for ProbeTransport<'_> {
        fn get_chunk<'a>(
            &'a self, candidate: &'a TgCandidate, _offset: u64, _limit: usize,
            deadline: OperationDeadline,
        ) -> DownloadFuture<'a, Vec<u8>> {
            Box::pin(async move {
                let wait = candidate.document_id == 56;
                let result = self.transport.run_client(async {
                    self.polls.fetch_add(1, AtomicOrdering::SeqCst);
                    if wait {
                        tokio::time::sleep(Duration::from_millis(50)).await;
                        if self.fail_wait_write {
                            crate::telegram_dl::gate::FAIL_WRITE.with(|flag| flag.set(true));
                        }
                        Err(grammers_mtsender::InvocationError::Transport(
                            grammers_mtproto::transport::Error::BadStatus { status: 429 }))
                    } else {
                        std::future::pending::<Result<Vec<u8>, grammers_mtsender::InvocationError>>().await
                    }
                }, deadline).await;
                if wait {
                    if let Some(cancel) = &self.cancel_after_wait { cancel.cancel(); }
                }
                result.map_err(DownloadError::from)
            })
        }
        fn reconnect<'a>(&'a self, _d: OperationDeadline) -> DownloadFuture<'a, ()> {
            Box::pin(async { panic!("optional preflight must not reconnect") })
        }
        fn refresh<'a>(&'a self, _s: &'a SourcedCandidate, _d: OperationDeadline) -> DownloadFuture<'a, TgCandidate> {
            Box::pin(async { panic!("synthetic probe must not refresh") })
        }
    }

    #[tokio::test]
    async fn telegram_flac_probe_shared_deadline_projects_polled_review() {
        use crate::telegram_dl::{gate, Hold};
        let dir = temp();
        fs::create_dir_all(&dir).unwrap();
        let transport = TelegramTransport::open(&dir, &Default::default(), 1234,
            deadline(CancellationToken::new())).await.unwrap();
        let backend = ProbeTransport {
            transport: &transport, polls: AtomicUsize::new(0),
            fail_wait_write: false, cancel_after_wait: None,
        };
        let mut other = sourced(4096);
        other.candidate.extension = "mp3".into();
        let shared = OperationDeadline::capture(CancellationToken::new(),
            Some(Duration::from_millis(500))).unwrap();
        let result = probe_flac_candidates_with_backend(&transport, &backend,
            &[sourced(4096), other], shared.clone()).await;
        assert_eq!(backend.polls.load(AtomicOrdering::SeqCst), 1);
        assert!(matches!(result, Err(TelegramTransportError::ReviewRequired)));
        assert_eq!(shared.ensure_active(), Err(TelegramTransportError::Timeout));
        assert_eq!(gate::profile_hold(&dir), Hold::NeedsReview);
        // Even when no completed typed probe result is available, project the
        // persisted hold before an expired shared deadline.
        assert_eq!(transport.check_after_optional_probe(&shared, None),
            Err(TelegramTransportError::ReviewRequired));
        drop(backend);
        transport.shutdown().await;
        drop(transport);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn telegram_flac_probe_confirmed_unknown_dominates_review_and_cancel_wins() {
        use crate::telegram_dl::{gate, Hold};
        for (fail_write, cancel_after_wait) in [(false, false), (true, false), (false, true)] {
            let dir = temp();
            fs::create_dir_all(&dir).unwrap();
            let cancel = CancellationToken::new();
            let transport = TelegramTransport::open(&dir, &Default::default(), 1234,
                deadline(CancellationToken::new())).await.unwrap();
            let backend = ProbeTransport {
                transport: &transport, polls: AtomicUsize::new(0),
                fail_wait_write: fail_write,
                cancel_after_wait: cancel_after_wait.then(|| cancel.clone()),
            };
            let mut other = sourced(4096);
            other.candidate.document_id = 56;
            let shared = OperationDeadline::capture(cancel,
                Some(Duration::from_millis(500))).unwrap();
            let result = probe_flac_candidates_with_backend(&transport, &backend,
                &[sourced(4096), other], shared.clone()).await;
            assert_eq!(backend.polls.load(AtomicOrdering::SeqCst), 2);
            if cancel_after_wait {
                assert!(matches!(result, Err(TelegramTransportError::Cancelled)));
                assert_eq!(gate::profile_hold(&dir), Hold::Unknown);
            } else {
                assert!(matches!(result, Err(TelegramTransportError::FloodWait { seconds: 0 })));
                assert_eq!(shared.ensure_active(), Err(TelegramTransportError::Timeout));
                // With a failed confirmed wait write, the unmatched lease
                // conservatively becomes review. The observed typed zero wait
                // must still dominate that conservative projection.
                assert_eq!(gate::profile_hold(&dir),
                    if fail_write { Hold::NeedsReview } else { Hold::Unknown });
            }
            drop(backend);
            transport.shutdown().await;
            drop(transport);
            fs::remove_dir_all(&dir).unwrap();
        }
    }

    #[tokio::test]
    async fn telegram_download_out_of_order_chunks() {
        let dir = temp();
        let src = sourced(CHUNK_SIZE * 5 + 13);
        let bytes: Vec<u8> = (0..src.candidate.size as usize)
            .map(|n| (n % 251) as u8)
            .collect();
        let fake = Fake {
            bytes: bytes.clone(),
            refresh_to: None,
            calls: Mutex::new(Vec::new()),
            attempts: Mutex::new(Vec::new()),
            cancel: None,
            stale_once: AtomicBool::new(true),
            reset_offset: None,
            resets_remaining: AtomicUsize::new(0),
        };
        let output = download_with_backend(&fake, &src, &dir, deadline(CancellationToken::new()))
            .await
            .unwrap();
        assert_eq!(fs::read(&output).unwrap(), bytes);
        let calls = fake.calls.lock().unwrap();
        assert!(
            calls.windows(2).any(|w| w[0].0 > w[1].0),
            "fake completions are deliberately interleaved"
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn telegram_download_short_tail_and_reference_refresh() {
        let dir = temp();
        let src = sourced(CHUNK_SIZE + 17);
        let bytes = vec![19; src.candidate.size as usize];
        let mut refreshed = src.candidate.clone();
        refreshed.file_reference = vec![2];
        let fake = Fake {
            bytes: bytes.clone(),
            refresh_to: Some(refreshed),
            calls: Mutex::new(Vec::new()),
            attempts: Mutex::new(Vec::new()),
            cancel: None,
            stale_once: AtomicBool::new(false),
            reset_offset: None,
            resets_remaining: AtomicUsize::new(0),
        };
        let output = download_with_backend(&fake, &src, &dir, deadline(CancellationToken::new()))
            .await
            .unwrap();
        assert_eq!(fs::read(&output).unwrap(), bytes);
        assert_eq!(output.extension().and_then(|e| e.to_str()), Some("flac"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn telegram_download_connection_reset_retries_once_after_committed_batch() {
        let dir = temp();
        let src = sourced(CHUNK_SIZE * 5);
        let bytes: Vec<u8> = (0..src.candidate.size as usize)
            .map(|n| (n % 239) as u8)
            .collect();
        let fake = Fake {
            bytes: bytes.clone(),
            refresh_to: None,
            calls: Mutex::new(Vec::new()),
            attempts: Mutex::new(Vec::new()),
            cancel: None,
            stale_once: AtomicBool::new(true),
            reset_offset: Some((CHUNK_SIZE * 4) as u64),
            resets_remaining: AtomicUsize::new(1),
        };
        let output = download_with_backend(&fake, &src, &dir, deadline(CancellationToken::new()))
            .await
            .unwrap();
        assert_eq!(fs::read(&output).unwrap(), bytes);
        let calls = fake.attempts.lock().unwrap();
        assert_eq!(
            calls
                .iter()
                .filter(|(offset, _)| *offset == (CHUNK_SIZE * 4) as u64)
                .count(),
            2
        );
        assert_eq!(
            calls.iter().filter(|(offset, _)| *offset < (CHUNK_SIZE * 4) as u64).count(),
            4,
            "previously committed chunks must not be fetched again"
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn telegram_download_persistent_connection_reset_fails_and_removes_part() {
        let dir = temp();
        let src = sourced(CHUNK_SIZE);
        let fake = Fake {
            bytes: vec![7; src.candidate.size as usize],
            refresh_to: None,
            calls: Mutex::new(Vec::new()),
            attempts: Mutex::new(Vec::new()),
            cancel: None,
            stale_once: AtomicBool::new(true),
            reset_offset: Some(0),
            resets_remaining: AtomicUsize::new(2),
        };
        assert!(matches!(
            download_with_backend(&fake, &src, &dir, deadline(CancellationToken::new())).await,
            Err(DownloadError::ConnectionLost)
        ));
        assert_eq!(fake.attempts.lock().unwrap().len(), 2);
        assert!(fs::read_dir(&dir).map_or(true, |mut entries| entries.next().is_none()));
        let _ = fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn telegram_download_cancel_removes_part() {
        let dir = temp();
        let cancel = CancellationToken::new();
        let src = sourced(1_000_000);
        let fake = Fake {
            bytes: vec![1; src.candidate.size as usize],
            refresh_to: None,
            calls: Mutex::new(Vec::new()),
            attempts: Mutex::new(Vec::new()),
            cancel: Some(cancel.clone()),
            stale_once: AtomicBool::new(true),
            reset_offset: None,
            resets_remaining: AtomicUsize::new(0),
        };
        let captured = deadline(cancel.clone());
        cancel.cancel();
        assert!(download_with_backend(&fake, &src, &dir, captured)
            .await
            .is_err());
        assert!(fs::read_dir(&dir).map_or(true, |mut entries| entries.next().is_none()));
        let _ = fs::remove_dir_all(dir);
    }
}
