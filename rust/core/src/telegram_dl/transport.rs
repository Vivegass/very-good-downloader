//! Bounded, cancellable grammers transport and per-directory pool ownership.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{Arc, Mutex as StdMutex, OnceLock},
    time::Duration,
};

use grammers_client::Client;
use grammers_mtsender::{
    ConnectionParams, InvocationError, NoRetries, SenderPool, SenderPoolFatHandle,
};
use tokio::{sync::Mutex, task::JoinHandle, time::Instant};
use tokio_util::sync::CancellationToken;

use super::session::{FileSession, SessionError};

const DEFAULT_OPERATION_TIMEOUT: Duration = Duration::from_secs(30);

/// Errors deliberately omit upstream error text because proxy/session errors may contain secrets.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum TelegramTransportError {
    Cancelled,
    Timeout,
    Session,
    ProxyConfiguration,
    ProxyResolution,
    Network,
    FloodWait { seconds: u32 },
    Rpc { code: i32, name: String },
}

impl std::fmt::Display for TelegramTransportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cancelled => f.write_str("Telegram operation cancelled"),
            Self::Timeout => f.write_str("Telegram operation timed out"),
            Self::Session => f.write_str("Telegram session storage error"),
            Self::ProxyConfiguration => f.write_str("invalid Telegram SOCKS proxy configuration"),
            Self::ProxyResolution => f.write_str("Telegram SOCKS proxy could not be resolved"),
            Self::Network => f.write_str("Telegram network operation failed"),
            Self::FloodWait { seconds } => write!(f, "Telegram FLOOD_WAIT ({seconds}s)"),
            Self::Rpc { code, name } => write!(f, "Telegram RPC error {code}: {name}"),
        }
    }
}

impl std::error::Error for TelegramTransportError {}

/// A deadline snapshot must be made on the synchronous queue thread before the
/// operation is spawned; no MusicStep thread-local is accessed after an await.
#[derive(Clone)]
pub(crate) struct OperationDeadline {
    deadline: Instant,
    cancel: CancellationToken,
}

impl OperationDeadline {
    pub(crate) fn capture(
        cancel: CancellationToken,
        requested: Option<Duration>,
    ) -> Result<Self, TelegramTransportError> {
        if cancel.is_cancelled() || crate::downloader::music_step_cancelled() {
            return Err(TelegramTransportError::Cancelled);
        }
        let remaining = crate::downloader::music_step_remaining();
        let duration = requested.unwrap_or(DEFAULT_OPERATION_TIMEOUT);
        let duration = remaining.map_or(duration, |remaining| duration.min(remaining));
        if duration.is_zero() {
            return Err(TelegramTransportError::Timeout);
        }
        Ok(Self {
            deadline: Instant::now() + duration,
            cancel,
        })
    }

    fn remaining(&self) -> Result<Duration, TelegramTransportError> {
        let remaining = self.deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            Err(TelegramTransportError::Timeout)
        } else {
            Ok(remaining)
        }
    }

    pub(crate) fn ensure_active(&self) -> Result<(), TelegramTransportError> {
        if self.cancel.is_cancelled() {
            return Err(TelegramTransportError::Cancelled);
        }
        self.remaining().map(|_| ())
    }
}

struct PoolConfiguration {
    api_id: i32,
    proxy_url: Option<String>,
}

impl PartialEq for PoolConfiguration {
    fn eq(&self, other: &Self) -> bool {
        self.api_id == other.api_id && self.proxy_url == other.proxy_url
    }
}

struct PoolEntry {
    configuration: PoolConfiguration,
    client: Client,
    handle: SenderPoolFatHandle,
    runner: StdMutex<Option<JoinHandle<()>>>,
    closed: CancellationToken,
    authorized_file_dcs: Mutex<HashSet<i32>>,
}

impl PoolEntry {
    fn shutdown(&self) {
        if self.closed.is_cancelled() {
            return;
        }
        self.closed.cancel();
        let _ = self.handle.quit();
        if let Ok(mut runner) = self.runner.lock() {
            if let Some(task) = runner.take() {
                // SenderPoolRunner::run joins active sender tasks. Aborting the
                // owner task drops those connections even if socket I/O stalled.
                task.abort();
            }
        }
    }
}

impl Drop for PoolEntry {
    fn drop(&mut self) {
        self.closed.cancel();
        let _ = self.handle.quit();
        let runner = self
            .runner
            .get_mut()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(task) = runner.take() {
            task.abort();
        }
    }
}

#[derive(Default)]
struct PoolRegistry {
    by_directory: HashMap<PathBuf, Arc<PoolEntry>>,
}

fn registry() -> &'static Mutex<PoolRegistry> {
    static REGISTRY: OnceLock<Mutex<PoolRegistry>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(PoolRegistry::default()))
}

/// One active pool per canonicalized directory; changing effective proxy/API
/// configuration replaces and closes the previous pool instead of reusing it.
pub(crate) struct TelegramTransport {
    entry: Arc<PoolEntry>,
    directory: PathBuf,
}

impl TelegramTransport {
    /// Captures the current MusicStep budget synchronously; callers should call
    /// this before moving work to the shared P2P runtime.
    pub(crate) fn capture_deadline(
        cancel: CancellationToken,
        timeout: Option<Duration>,
    ) -> Result<OperationDeadline, TelegramTransportError> {
        OperationDeadline::capture(cancel, timeout)
    }

    pub(crate) async fn open(
        directory: &Path,
        settings: &crate::settings::Settings,
        api_id: i32,
        deadline: OperationDeadline,
    ) -> Result<Self, TelegramTransportError> {
        let directory = canonical_session_directory(directory)?;
        let proxy_url = proxy_url(settings, &deadline).await?;
        let configuration = PoolConfiguration { api_id, proxy_url };

        let mut registry = registry().lock().await;
        if let Some(entry) = registry.by_directory.get(&directory) {
            if entry.configuration == configuration && !entry.closed.is_cancelled() {
                return Ok(Self {
                    entry: entry.clone(),
                    directory,
                });
            }
        }

        // Do not permit a stale generation to survive a proxy/API change for
        // this directory. Other directories have independent sessions/runners.
        if let Some(old) = registry.by_directory.remove(&directory) {
            old.shutdown();
        }
        let session = Arc::new(
            FileSession::open_in(&directory)
                .map_err(|_: SessionError| TelegramTransportError::Session)?,
        );
        let mut params = ConnectionParams::default();
        params.retry_policy = Box::new(NoRetries);
        params.proxy_url = configuration.proxy_url.clone();
        let pool = SenderPool::with_configuration(session, api_id, params);
        let handle = pool.handle;
        let client = Client::new(handle.clone());
        let task = crate::p2p::runtime().spawn(pool.runner.run());
        let entry = Arc::new(PoolEntry {
            configuration,
            client,
            handle,
            runner: StdMutex::new(Some(task)),
            closed: CancellationToken::new(),
            authorized_file_dcs: Mutex::new(HashSet::new()),
        });
        registry
            .by_directory
            .insert(directory.clone(), entry.clone());
        Ok(Self { entry, directory })
    }

    /// Requests are bounded by the synchronously captured total deadline.
    /// Cancellation or a stalled read closes this pool generation to guarantee
    /// the underlying socket is dropped; no retry/sleep is performed here.
    pub(crate) async fn invoke<R>(
        &self,
        request: &R,
        deadline: OperationDeadline,
    ) -> Result<R::Return, TelegramTransportError>
    where
        R: grammers_tl_types::RemoteCall + Sync,
    {
        self.run_client(self.entry.client.invoke(request), deadline).await
    }

    pub(crate) async fn run_client<T>(
        &self,
        operation: impl std::future::Future<Output = Result<T, InvocationError>>,
        deadline: OperationDeadline,
    ) -> Result<T, TelegramTransportError> {
        if self.entry.closed.is_cancelled() {
            return Err(TelegramTransportError::Network);
        }
        run_bounded(operation, deadline, || self.entry.shutdown())
            .await?
            .map_err(map_invocation_error)
    }

    /// Invoke an authorization request on a specific DC (used by QR login
    /// migration). The same captured deadline/cancellation policy applies.
    pub(crate) async fn invoke_in_dc<R>(
        &self,
        dc_id: i32,
        request: &R,
        deadline: OperationDeadline,
    ) -> Result<R::Return, TelegramTransportError>
    where
        R: grammers_tl_types::RemoteCall + Sync,
    {
        if self.entry.closed.is_cancelled() {
            return Err(TelegramTransportError::Network);
        }
        let operation = self.entry.handle.invoke_in_dc(dc_id, request);
        let response = run_bounded(operation, deadline, || self.entry.shutdown()).await?;
        response.map_err(map_invocation_error)
    }

    pub(crate) fn home_dc_id(&self) -> Result<i32, TelegramTransportError> {
        self.entry
            .handle
            .session
            .home_dc_id()
            .map_err(|_| TelegramTransportError::Session)
    }

    /// File servers use their own MTProto keys. Import the signed-in user's
    /// authorization once after the first AUTH_KEY_UNREGISTERED for that DC.
    pub(crate) async fn authorize_file_dc(
        &self,
        dc_id: i32,
        deadline: OperationDeadline,
    ) -> Result<(), TelegramTransportError> {
        let mut authorized = tokio::select! {
            biased;
            _ = deadline.cancel.cancelled() => return Err(TelegramTransportError::Cancelled),
            guard = tokio::time::timeout(deadline.remaining()?, self.entry.authorized_file_dcs.lock()) => {
                guard.map_err(|_| TelegramTransportError::Timeout)?
            }
        };
        if authorized.contains(&dc_id) {
            return Ok(());
        }
        use grammers_tl_types::{enums::auth::ExportedAuthorization, functions::auth};
        let ExportedAuthorization::Authorization(exported) =
            self.invoke(&auth::ExportAuthorization { dc_id }, deadline.clone()).await?;
        self.invoke_in_dc(dc_id, &auth::ImportAuthorization {
            id: exported.id,
            bytes: exported.bytes,
        }, deadline).await?;
        authorized.insert(dc_id);
        Ok(())
    }

    pub(crate) fn api_id(&self) -> i32 {
        self.entry.configuration.api_id
    }

    pub(crate) async fn set_home_dc_id(&self, dc_id: i32) -> Result<(), TelegramTransportError> {
        self.entry
            .handle
            .session
            .set_home_dc_id(dc_id)
            .await
            .map_err(|_| TelegramTransportError::Session)
    }

    pub(crate) fn client(&self) -> &Client {
        &self.entry.client
    }

    pub(crate) fn directory(&self) -> &Path {
        &self.directory
    }

    pub(crate) async fn shutdown(&self) {
        let mut registry = registry().lock().await;
        if registry
            .by_directory
            .get(&self.directory)
            .is_some_and(|active| Arc::ptr_eq(active, &self.entry))
        {
            registry.by_directory.remove(&self.directory);
        }
        self.entry.shutdown();
    }
}

fn canonical_session_directory(directory: &Path) -> Result<PathBuf, TelegramTransportError> {
    std::fs::create_dir_all(directory).map_err(|_| TelegramTransportError::Session)?;
    std::fs::canonicalize(directory).map_err(|_| TelegramTransportError::Session)
}

async fn proxy_url(
    settings: &crate::settings::Settings,
    deadline: &OperationDeadline,
) -> Result<Option<String>, TelegramTransportError> {
    let remaining = deadline.remaining()?;
    // MTProto does not use HTTP proxy/no_proxy routing or the P2P port sweep.
    // Honor an explicit SOCKS endpoint without silently falling back to direct.
    let configured = if !settings.p2p_socks.trim().is_empty() {
        Some(settings.p2p_socks.clone())
    } else {
        crate::net::detected_proxy_url(settings).filter(|url| {
            url.to_ascii_lowercase().starts_with("socks5://")
                || url.to_ascii_lowercase().starts_with("socks5h://")
        })
    };
    let resolved = configured.as_deref().map(crate::p2p::SocksEndpoint::parse_setting)
        .transpose().map_err(|_| TelegramTransportError::ProxyConfiguration)?.flatten();
    let Some(endpoint) = resolved else {
        return Ok(None);
    };

    let domain = endpoint.host.parse::<std::net::IpAddr>().is_err();
    if !domain {
        return Ok(Some(endpoint.to_socks5_url()));
    }

    // grammers-mtsender 0.12's proxy path unwraps Hickory resolver creation.
    // Resolve here under the caller deadline and pass an IP literal upstream.
    let lookup = tokio::net::lookup_host((endpoint.host.as_str(), endpoint.port));
    let addresses = tokio::select! {
        biased;
        _ = deadline.cancel.cancelled() => return Err(TelegramTransportError::Cancelled),
        result = tokio::time::timeout(remaining.min(deadline.remaining()?).min(Duration::from_secs(4)), lookup) => {
            result.map_err(|_| TelegramTransportError::Timeout)?
                .map_err(|_| TelegramTransportError::ProxyResolution)?
                .collect::<Vec<_>>()
        }
    };
    let address = addresses
        .first()
        .ok_or(TelegramTransportError::ProxyResolution)?;
    let mut url = url::Url::parse(&endpoint.to_socks5_url())
        .map_err(|_| TelegramTransportError::ProxyConfiguration)?;
    url.set_host(Some(&address.ip().to_string()))
        .map_err(|_| TelegramTransportError::ProxyConfiguration)?;
    Ok(Some(url.to_string()))
}

fn map_invocation_error(error: InvocationError) -> TelegramTransportError {
    match error {
        InvocationError::Session(_) => TelegramTransportError::Session,
        InvocationError::Rpc(error) if error.code == 420 && error.is("FLOOD_WAIT") => {
            TelegramTransportError::FloodWait {
                seconds: error.value.unwrap_or(0),
            }
        }
        InvocationError::Rpc(error) if error.name == "FILE_MIGRATE" && error.value.is_some() => {
            TelegramTransportError::Rpc {
                code: error.code,
                name: format!("FILE_MIGRATE_{}", error.value.unwrap_or_default()),
            }
        }
        InvocationError::Rpc(error) => TelegramTransportError::Rpc {
            code: error.code,
            name: error.name,
        },
        _ => TelegramTransportError::Network,
    }
}

async fn run_bounded<T>(
    future: impl std::future::Future<Output = T>,
    deadline: OperationDeadline,
    shutdown: impl FnOnce(),
) -> Result<T, TelegramTransportError> {
    tokio::select! {
        biased;
        _ = deadline.cancel.cancelled() => {
            shutdown();
            Err(TelegramTransportError::Cancelled)
        }
        result = tokio::time::timeout(deadline.remaining()?, future) => match result {
            Ok(value) => Ok(value),
            Err(_) => {
                shutdown();
                Err(TelegramTransportError::Timeout)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        future::pending,
        sync::atomic::{AtomicBool, Ordering},
    };

    #[tokio::test]
    async fn telegram_transport_cancel_inflight() {
        let cancel = CancellationToken::new();
        let deadline =
            OperationDeadline::capture(cancel.clone(), Some(Duration::from_secs(2))).unwrap();
        let did_shutdown = Arc::new(AtomicBool::new(false));
        let shutdown_flag = did_shutdown.clone();
        let work_cancel = cancel.clone();
        let work = async move {
            tokio::select! {
                _ = pending::<()>() => (),
                _ = work_cancel.cancelled() => (),
            }
        };
        let task = tokio::spawn(run_bounded(work, deadline, move || {
            shutdown_flag.store(true, Ordering::SeqCst);
        }));
        cancel.cancel();
        assert_eq!(task.await.unwrap(), Err(TelegramTransportError::Cancelled));
        assert!(did_shutdown.load(Ordering::SeqCst));
    }

    #[tokio::test]
    async fn telegram_transport_deadline_and_disconnect() {
        let deadline =
            OperationDeadline::capture(CancellationToken::new(), Some(Duration::from_millis(10)))
                .unwrap();
        let did_shutdown = Arc::new(AtomicBool::new(false));
        let shutdown_flag = did_shutdown.clone();
        let result = run_bounded(pending::<()>(), deadline, move || {
            shutdown_flag.store(true, Ordering::SeqCst);
        })
        .await;
        assert_eq!(result, Err(TelegramTransportError::Timeout));
        assert!(did_shutdown.load(Ordering::SeqCst));
    }

    #[tokio::test]
    async fn telegram_transport_socks_policy() {
        let settings = crate::settings::Settings {
            p2p_socks: "socks5://user:secret@127.0.0.1:10808".into(),
            ..crate::settings::Settings::default()
        };
        let deadline =
            OperationDeadline::capture(CancellationToken::new(), Some(Duration::from_secs(2)))
                .unwrap();
        let proxy = proxy_url(&settings, &deadline).await.unwrap();
        let proxy = proxy.expect("configured proxy must never silently become direct");
        let parsed = url::Url::parse(&proxy).unwrap();
        assert_eq!(parsed.scheme(), "socks5");
        assert_eq!(parsed.host_str(), Some("127.0.0.1"));
        assert_eq!(parsed.port(), Some(10808));
        assert_eq!(parsed.username(), "user");
        assert_eq!(parsed.password(), Some("secret"));
        assert_eq!(
            TelegramTransportError::ProxyConfiguration
                .to_string()
                .contains("secret"),
            false
        );
    }
}
