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

use super::gate;

/// Errors deliberately omit upstream error text because proxy/session errors may contain secrets.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum TelegramTransportError {
    Cancelled,
    Timeout,
    /// The socket itself was lost (standard socket I/O kinds only), as opposed
    /// to an arbitrary transport failure.
    ConnectionLost,
    Session,
    ProxyConfiguration,
    ProxyResolution,
    Network,
    ReviewRequired,
    FloodWait {
        seconds: u32,
    },
    Rpc {
        code: i32,
        name: String,
    },
}

impl std::fmt::Display for TelegramTransportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cancelled => f.write_str("Telegram operation cancelled"),
            Self::Timeout => f.write_str("Telegram operation timed out"),
            Self::ConnectionLost => f.write_str("Telegram connection lost"),
            Self::Session => f.write_str("Telegram session storage error"),
            Self::ProxyConfiguration => f.write_str("invalid Telegram SOCKS proxy configuration"),
            Self::ProxyResolution => f.write_str("Telegram SOCKS proxy could not be resolved"),
            Self::Network => f.write_str("Telegram network operation failed"),
            Self::ReviewRequired => crate::downloader::DlError::ReviewRequired.fmt(f),
            Self::FloodWait { seconds: 0 } => f.write_str("Telegram FLOOD_WAIT (duration unknown)"),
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

    pub(crate) fn remaining(&self) -> Result<Duration, TelegramTransportError> {
        let remaining = self.deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            Err(TelegramTransportError::Timeout)
        } else {
            Ok(remaining)
        }
    }

    pub(crate) fn capped(&self, duration: Duration) -> Self {
        Self {
            deadline: self.deadline.min(Instant::now() + duration),
            cancel: self.cancel.clone(),
        }
    }

    pub(crate) fn ensure_active(&self) -> Result<(), TelegramTransportError> {
        if self.cancel.is_cancelled() {
            return Err(TelegramTransportError::Cancelled);
        }
        self.remaining().map(|_| ())
    }

    /// Waits for an RAII slot from `semaphore`, bounded by this deadline and its
    /// cancellation token. Waiting for the slot and the following RPC share one
    /// deadline, so queueing can never extend the operation's total budget.
    pub(crate) async fn acquire_slot(
        &self,
        semaphore: Arc<tokio::sync::Semaphore>,
    ) -> Result<tokio::sync::OwnedSemaphorePermit, TelegramTransportError> {
        if self.cancel.is_cancelled() {
            return Err(TelegramTransportError::Cancelled);
        }
        let remaining = self.remaining()?;
        tokio::select! {
            biased;
            _ = self.cancel.cancelled() => Err(TelegramTransportError::Cancelled),
            result = tokio::time::timeout(remaining, semaphore.acquire_owned()) => match result {
                Ok(Ok(permit)) => Ok(permit),
                // The semaphore is only closed on shutdown; treat it as unavailable.
                Ok(Err(_)) => Err(TelegramTransportError::Network),
                Err(_) => Err(TelegramTransportError::Timeout),
            },
        }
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
    session: Arc<FileSession>,
    configuration: PoolConfiguration,
    lineage: Arc<()>,
    client: Client,
    handle: SenderPoolFatHandle,
    runner: StdMutex<Option<JoinHandle<()>>>,
    closed: CancellationToken,
    authorized_file_dcs: Mutex<HashSet<i32>>,
    lifecycle: StdMutex<PoolLifecycle>,
}

#[derive(Default)]
struct PoolLifecycle {
    in_flight: usize,
    suspect: bool,
    reconnectable: bool,
}

struct OperationGuard {
    entry: Arc<PoolEntry>,
}

impl PoolEntry {
    fn runner_finished(&self) -> bool {
        self.runner
            .lock()
            .ok()
            .and_then(|runner| runner.as_ref().map(JoinHandle::is_finished))
            .unwrap_or(true)
    }

    fn admit(self: &Arc<Self>) -> Result<OperationGuard, TelegramTransportError> {
        let mut lifecycle = self
            .lifecycle
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if self.closed.is_cancelled() || lifecycle.suspect {
            return Err(TelegramTransportError::ConnectionLost);
        }
        lifecycle.in_flight += 1;
        Ok(OperationGuard {
            entry: self.clone(),
        })
    }

    fn mark_suspect(&self) {
        let close = {
            let mut lifecycle = self
                .lifecycle
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            lifecycle.suspect = true;
            lifecycle.reconnectable = true;
            lifecycle.in_flight == 0
        };
        if close {
            self.close_generation();
        }
    }

    fn close_generation(&self) {
        if self.closed.is_cancelled() {
            return;
        }
        self.closed.cancel();
        let _ = self.handle.quit();
        if let Ok(mut runner) = self.runner.lock() {
            if let Some(task) = runner.take() {
                task.abort();
            }
        }
    }

    fn shutdown(&self) {
        {
            let mut lifecycle = self
                .lifecycle
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            lifecycle.suspect = true;
            lifecycle.reconnectable = false;
        }
        self.close_generation();
    }
}

impl Drop for OperationGuard {
    fn drop(&mut self) {
        let close = {
            let mut lifecycle = self
                .entry
                .lifecycle
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            lifecycle.in_flight = lifecycle.in_flight.saturating_sub(1);
            lifecycle.suspect && lifecycle.in_flight == 0
        };
        if close {
            self.entry.close_generation();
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

fn create_entry(
    directory: &Path,
    configuration: PoolConfiguration,
    lineage: Arc<()>,
) -> Result<Arc<PoolEntry>, TelegramTransportError> {
    let session = Arc::new(
        FileSession::open_in(directory)
            .map_err(|_: SessionError| TelegramTransportError::Session)?,
    );
    let mut params = ConnectionParams::default();
    params.retry_policy = Box::new(NoRetries);
    params.proxy_url = configuration.proxy_url.clone();
    let pool = SenderPool::with_configuration(session.clone(), configuration.api_id, params);
    let handle = pool.handle;
    let client = Client::new(handle.clone());
    let task = crate::p2p::runtime().spawn(pool.runner.run());
    Ok(Arc::new(PoolEntry {
        session,
        configuration,
        lineage,
        client,
        handle,
        runner: StdMutex::new(Some(task)),
        closed: CancellationToken::new(),
        authorized_file_dcs: Mutex::new(HashSet::new()),
        lifecycle: StdMutex::new(PoolLifecycle::default()),
    }))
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
        deadline.ensure_active()?;
        let directory = canonical_session_directory(directory)?;
        gate::check(&directory)?;
        let proxy_url = proxy_url(settings, &deadline).await?;
        let configuration = PoolConfiguration { api_id, proxy_url };

        let mut registry = registry().lock().await;
        deadline.ensure_active()?;
        gate::check(&directory)?;
        if let Some(entry) = registry.by_directory.get(&directory) {
            if entry.configuration == configuration {
                let transport = Self {
                    entry: entry.clone(),
                    directory,
                };
                drop(registry);
                return transport.reconnect(deadline).await;
            }
        }

        // Do not permit a stale generation to survive a proxy/API change for
        // this directory. Other directories have independent sessions/runners.
        if let Some(old) = registry.by_directory.remove(&directory) {
            old.shutdown();
        }
        let entry = {
            deadline.ensure_active()?;
            create_entry(&directory, configuration, Arc::new(()))?
        };
        registry
            .by_directory
            .insert(directory.clone(), entry.clone());
        Ok(Self { entry, directory })
    }

    /// Reuses or rebuilds the pool for this session and configuration. Old
    /// handles may adopt a recovered pool, but not one opened after logout or
    /// after a change of API/proxy configuration.
    pub(crate) async fn reconnect(
        &self,
        deadline: OperationDeadline,
    ) -> Result<Self, TelegramTransportError> {
        loop {
            self.check_request(&deadline)?;
            let active = {
                let mut registry = registry().lock().await;
                self.check_request(&deadline)?;
                let Some(active) = registry.by_directory.get(&self.directory).cloned() else {
                    return Err(TelegramTransportError::Network);
                };
                if !Arc::ptr_eq(&active.lineage, &self.entry.lineage) {
                    return Err(TelegramTransportError::Network);
                }
                if active.runner_finished() {
                    active.mark_suspect();
                }
                let (suspect, reconnectable, drained) = {
                    let lifecycle = active
                        .lifecycle
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    (lifecycle.suspect, lifecycle.reconnectable, lifecycle.in_flight == 0)
                };
                if !suspect {
                    return Ok(Self { entry: active, directory: self.directory.clone() });
                }
                if !reconnectable {
                    return Err(TelegramTransportError::Network);
                }
                if drained && active.closed.is_cancelled() {
                    deadline.ensure_active()?;
                    let entry = create_entry(
                        &self.directory,
                        PoolConfiguration {
                            api_id: active.configuration.api_id,
                            proxy_url: active.configuration.proxy_url.clone(),
                        },
                        active.lineage.clone(),
                    )?;
                    registry
                        .by_directory
                        .insert(self.directory.clone(), entry.clone());
                    return Ok(Self {
                        entry,
                        directory: self.directory.clone(),
                    });
                }
                active
            };

            let remaining = deadline.remaining()?;
            tokio::select! {
                biased;
                _ = deadline.cancel.cancelled() => return Err(TelegramTransportError::Cancelled),
                result = tokio::time::timeout(remaining, active.closed.cancelled()) => {
                    result.map_err(|_| TelegramTransportError::Timeout)?;
                }
            }
        }
    }

    /// Requests are bounded by the synchronously captured total deadline.
    /// After cancellation or a stalled read this generation lets in-flight
    /// operations drain before closing. Invocations are never replayed here.
    pub(crate) async fn invoke<R>(
        &self,
        request: &R,
        deadline: OperationDeadline,
    ) -> Result<R::Return, TelegramTransportError>
    where
        R: grammers_tl_types::RemoteCall + Sync,
    {
        self.run_client_mode(self.entry.client.invoke(request), deadline, true)
            .await
    }

    pub(crate) async fn run_client<T>(
        &self,
        operation: impl std::future::Future<Output = Result<T, InvocationError>>,
        deadline: OperationDeadline,
    ) -> Result<T, TelegramTransportError> {
        self.run_client_mode(operation, deadline, false).await
    }

    async fn run_client_mode<T>(
        &self,
        operation: impl std::future::Future<Output = Result<T, InvocationError>>,
        deadline: OperationDeadline,
        single: bool,
    ) -> Result<T, TelegramTransportError> {
        let _admitted = self.entry.admit()?;
        let permit = self.begin_request(&deadline)?;
        let (raw, polled, cancelled) = if single {
            run_single_bounded(operation, deadline, || self.entry.mark_suspect()).await
        } else {
            let mut polled = false;
            let raw = run_bounded(async {
                polled = true;
                operation.await
            }, deadline, || self.entry.mark_suspect()).await;
            (raw, polled, false)
        };
        let result = raw.and_then(|r| r.map_err(map_invocation_error));
        let persisted = complete_request(permit, polled, &result);
        if cancelled || matches!(result, Err(TelegramTransportError::Cancelled)) {
            return Err(TelegramTransportError::Cancelled);
        }
        // Preserve connection-generation retirement even when the durable
        // possible-send journal changes the caller's result to a review hold.
        let result = result.map_err(|mapped| {
            if mapped == TelegramTransportError::ConnectionLost || self.entry.runner_finished() {
                self.entry.mark_suspect();
                if mapped == TelegramTransportError::Network {
                    return TelegramTransportError::ConnectionLost;
                }
            }
            mapped
        });
        persisted?;
        if cancelled { Err(TelegramTransportError::Cancelled) } else { result }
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
        self.run_client_mode(self.entry.handle.invoke_in_dc(dc_id, request), deadline, true).await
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
        let ExportedAuthorization::Authorization(exported) = self
            .invoke(&auth::ExportAuthorization { dc_id }, deadline.clone())
            .await?;
        self.invoke_in_dc(
            dc_id,
            &auth::ImportAuthorization {
                id: exported.id,
                bytes: exported.bytes,
            },
            deadline,
        )
        .await?;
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

    pub(crate) fn check_request(&self, deadline: &OperationDeadline) -> Result<(), TelegramTransportError> {
        deadline.ensure_active()?;
        gate::check(&self.directory)?;
        self.entry.session.ensure_current().map_err(|_| TelegramTransportError::Session)
    }

    /// Optional probes may finish exactly when their shared attempt budget
    /// expires, or be dropped after a shorter preflight budget. Reproject the
    /// durable hold after those leases are dropped, before reporting ordinary
    /// timeout. A confirmed unknown wait must survive a journal write failure.
    /// This is a read/validation boundary, never admission of another RPC.
    pub(super) fn check_after_optional_probe(
        &self, deadline: &OperationDeadline, observed: Option<TelegramTransportError>,
    ) -> Result<(), TelegramTransportError> {
        if deadline.cancel.is_cancelled() || observed == Some(TelegramTransportError::Cancelled) {
            return Err(TelegramTransportError::Cancelled);
        }
        let persisted = gate::check(&self.directory);
        // Cancellation arriving during the synchronous journal check still wins.
        if deadline.cancel.is_cancelled() {
            return Err(TelegramTransportError::Cancelled);
        }
        let terminal = match persisted {
            Ok(()) => observed,
            Err(error) => merge_probe_terminal(observed, error),
        };
        if let Some(error) = terminal { return Err(error); }
        deadline.ensure_active()?;
        self.entry.session.ensure_current().map_err(|_| TelegramTransportError::Session)
    }

    pub(super) fn begin_request(&self, deadline: &OperationDeadline) -> Result<gate::Permit, TelegramTransportError> {
        deadline.ensure_active()?;
        let permit = gate::Permit::begin(&self.directory)?;
        if let Err(e) = deadline.ensure_active().and_then(|_| {
            self.entry.session.ensure_current().map_err(|_| TelegramTransportError::Session)
        }) {
            let persisted = permit.finish(None);
            if e != TelegramTransportError::Cancelled { persisted?; }
            return Err(e);
        }
        Ok(permit)
    }

    pub(crate) fn auth_error(&self, error: InvocationError) -> TelegramTransportError {
        map_invocation_error(error)
    }

    pub(super) async fn revoke_local(directory: &Path) -> Result<(), SessionError> {
        let mut registry = registry().lock().await;
        if let Some(entry) = registry.by_directory.remove(directory) {
            entry.shutdown();
        }
        FileSession::logout_in(directory)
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
            .is_some_and(|active| Arc::ptr_eq(&active.lineage, &self.entry.lineage))
        {
            if let Some(active) = registry.by_directory.remove(&self.directory) {
                active.shutdown();
            }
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
    let resolved = configured
        .as_deref()
        .map(crate::p2p::SocksEndpoint::parse_setting)
        .transpose()
        .map_err(|_| TelegramTransportError::ProxyConfiguration)?
        .flatten();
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
        InvocationError::Transport(grammers_mtproto::transport::Error::BadStatus { status: 429 }) =>
            TelegramTransportError::FloodWait { seconds: 0 },
        InvocationError::Rpc(error) if matches!(error.code, 420 | 429) => {
            use super::error_policy::{classify_rpc, ApiFailure};
            match classify_rpc(error.code, &error.name, error.value) {
                ApiFailure::Deferred { retry_after } => TelegramTransportError::FloodWait {
                    seconds: retry_after.unwrap_or(0),
                },
                _ => TelegramTransportError::Rpc { code: error.code, name: "RATE_LIMIT_UNKNOWN".into() },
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
            name: if !error.name.is_empty() && error.name.len() <= 128 &&
                error.name.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_') {
                error.name
            } else {
                "RPC_UNKNOWN".into()
            },
        },
        // Only standard socket I/O kinds mean the connection itself was lost;
        // an arbitrary transport error stays a generic network failure.
        InvocationError::Io(error) => match error.kind() {
            std::io::ErrorKind::TimedOut => TelegramTransportError::Timeout,
            std::io::ErrorKind::ConnectionReset
            | std::io::ErrorKind::ConnectionAborted
            | std::io::ErrorKind::BrokenPipe
            | std::io::ErrorKind::NotConnected
            | std::io::ErrorKind::UnexpectedEof => TelegramTransportError::ConnectionLost,
            _ => TelegramTransportError::Network,
        },
        _ => TelegramTransportError::Network,
    }
}

/// Combine only terminal probe results. Keep the same hold precedence as
/// the profile journal: confirmed indefinite wait > review > finite wait;
/// caller cancellation supersedes all. Ordinary optional probe misses do not
/// become terminal errors.
pub(super) fn merge_probe_terminal(
    current: Option<TelegramTransportError>, next: TelegramTransportError,
) -> Option<TelegramTransportError> {
    use TelegramTransportError::{Cancelled, FloodWait, ReviewRequired};
    if !matches!(next, Cancelled | FloodWait { .. } | ReviewRequired) { return current; }
    match (current, next) {
        (Some(Cancelled), _) | (_, Cancelled) => Some(Cancelled),
        (Some(FloodWait { seconds: 0 }), _) | (_, FloodWait { seconds: 0 }) =>
            Some(FloodWait { seconds: 0 }),
        (Some(ReviewRequired), _) | (_, ReviewRequired) => Some(ReviewRequired),
        (Some(FloodWait { seconds: a }), FloodWait { seconds: b }) =>
            Some(FloodWait { seconds: super::error_policy::merge_wait_seconds(a, b) }),
        (_, error) => Some(error),
    }
}

/// A first poll is a conservative possible-send boundary: the transport
/// cannot prove a request was not sent once the client future was polled.
pub(super) fn complete_request<T>(
    permit: gate::Permit,
    polled: bool,
    result: &Result<T, TelegramTransportError>,
) -> Result<(), TelegramTransportError> {
    match result {
        Err(TelegramTransportError::FloodWait { seconds }) => permit.finish(Some(*seconds)),
        Ok(_) | Err(TelegramTransportError::Rpc { .. }) => permit.finish(None),
        Err(TelegramTransportError::Cancelled) if polled => {
            let _ = permit.finish_ambiguous();
            Ok(())
        }
        Err(_) if polled => permit.finish_ambiguous(),
        Err(_) => permit.finish(None),
    }
}

/// Only direct, single SDK invokes use this: the sender pool is configured
/// NoRetries, and its raw invoke enqueues one request before awaiting the
/// response. Never use this for authentication sequences or dialog iterators.
/// User cancellation before the first poll never dispatches anything; after
/// admission allow a short grace for that same response, bounded by the
/// original deadline. Preserve outcome for the journal, not for the caller.
async fn run_single_bounded<T>(
    future: impl std::future::Future<Output = T>,
    deadline: OperationDeadline,
    shutdown: impl FnOnce(),
) -> (Result<T, TelegramTransportError>, bool, bool) {
    use std::sync::atomic::{AtomicBool, Ordering};
    if let Err(e) = deadline.ensure_active() {
        return (Err(e), false, false);
    }
    let polled = AtomicBool::new(false);
    let future = async {
        polled.store(true, Ordering::Relaxed);
        future.await
    };
    tokio::pin!(future);
    tokio::select! {
        biased;
        _ = deadline.cancel.cancelled() => {
            if !polled.load(Ordering::Relaxed) {
                return (Err(TelegramTransportError::Cancelled), false, true);
            }
            let grace = deadline.deadline.min(Instant::now() + Duration::from_secs(2));
            match tokio::time::timeout_at(grace, &mut future).await {
                Ok(value) => (Ok(value), true, true),
                Err(_) => {
                    shutdown();
                    (Err(TelegramTransportError::Cancelled), true, true)
                }
            }
        }
        result = tokio::time::timeout_at(deadline.deadline, &mut future) => match result {
            Ok(value) => (Ok(value), polled.load(Ordering::Relaxed), false),
            Err(_) => {
                shutdown();
                (Err(TelegramTransportError::Timeout), polled.load(Ordering::Relaxed), false)
            }
        }
    }
}

pub(super) async fn run_bounded<T>(
    future: impl std::future::Future<Output = T>,
    deadline: OperationDeadline,
    shutdown: impl FnOnce(),
) -> Result<T, TelegramTransportError> {
    deadline.ensure_active()?;
    let remaining = deadline.remaining()?;
    tokio::select! {
        biased;
        _ = deadline.cancel.cancelled() => {
            shutdown();
            Err(TelegramTransportError::Cancelled)
        }
        result = tokio::time::timeout(remaining, future) => match result {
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

    struct TestDirectory(PathBuf);

    impl TestDirectory {
        fn new() -> Self {
            static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "vgd-telegram-transport-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[tokio::test]
    async fn telegram_gate_single_cancel_drains_only_admitted_response() {
        use TelegramTransportError as E;
        let cancel = CancellationToken::new();
        let deadline = OperationDeadline::capture(cancel.clone(), Some(Duration::from_secs(2))).unwrap();
        cancel.cancel();
        let (result, polled, _) = run_single_bounded(async { panic!("pre-cancel dispatch"); #[allow(unreachable_code)] () }, deadline, || {}).await;
        assert_eq!(result, Err(E::Cancelled));
        assert!(!polled);

        let dir = TestDirectory::new();
        let cancel = CancellationToken::new();
        let deadline = OperationDeadline::capture(cancel.clone(), Some(Duration::from_secs(2))).unwrap();
        let (result, polled, cancelled) = run_single_bounded(async {
            cancel.cancel();
            tokio::task::yield_now().await;
            Ok::<(), E>(())
        }, deadline, || panic!("confirmed response must not close transport")).await;
        assert!(polled && cancelled);
        complete_request(gate::Permit::begin(&dir.0).unwrap(), polled, &result.unwrap()).unwrap();
        assert_eq!(gate::profile_hold(&dir.0), gate::Hold::Clear);

        let dir = TestDirectory::new();
        let cancel = CancellationToken::new();
        let deadline = OperationDeadline::capture(cancel.clone(), Some(Duration::from_secs(2))).unwrap();
        let (result, polled, cancelled) = run_single_bounded(async {
            cancel.cancel();
            tokio::task::yield_now().await;
            Err::<(), E>(E::FloodWait { seconds: 0 })
        }, deadline, || panic!("confirmed wait must be persisted")).await;
        assert!(polled && cancelled);
        assert!(complete_request(gate::Permit::begin(&dir.0).unwrap(), polled, &result.unwrap()).is_err());
        assert_eq!(gate::profile_hold(&dir.0), gate::Hold::Unknown);

        let dir = TestDirectory::new();
        let cancel = CancellationToken::new();
        let deadline = OperationDeadline::capture(cancel.clone(), Some(Duration::from_millis(100))).unwrap();
        let (result, polled, cancelled) = run_single_bounded(async {
            cancel.cancel();
            pending::<()>().await
        }, deadline, || {}).await;
        assert!(polled && cancelled);
        assert_eq!(result, Err(E::Cancelled));
        complete_request(gate::Permit::begin(&dir.0).unwrap(), polled, &result).unwrap();
        assert_eq!(gate::profile_hold(&dir.0), gate::Hold::NeedsReview);
    }

    #[tokio::test]
    async fn telegram_gate_completion_possible_send_boundary() {
        use TelegramTransportError as E;
        for (polled, result, expected) in [
            (false, Err(E::Cancelled), gate::Hold::Clear),
            (false, Err(E::Timeout), gate::Hold::Clear),
            (true, Ok(()), gate::Hold::Clear),
            (true, Err(E::Rpc { code: 400, name: "FIXTURE".into() }), gate::Hold::Clear),
            (true, Err(E::Cancelled), gate::Hold::NeedsReview),
            (true, Err(E::Timeout), gate::Hold::NeedsReview),
            (true, Err(E::Network), gate::Hold::NeedsReview),
            (true, Err(E::ConnectionLost), gate::Hold::NeedsReview),
            (true, Err(E::Session), gate::Hold::NeedsReview),
        ] {
            let dir = TestDirectory::new();
            let saved = complete_request(gate::Permit::begin(&dir.0).unwrap(), polled, &result);
            if expected == gate::Hold::NeedsReview && result != Err(E::Cancelled) {
                assert_eq!(saved, Err(E::ReviewRequired));
            } else { saved.unwrap(); }
            assert_eq!(gate::profile_hold(&dir.0), expected);
        }
        let dir = TestDirectory::new();
        let cancel = CancellationToken::new();
        let deadline = OperationDeadline::capture(cancel.clone(), Some(Duration::from_secs(2))).unwrap();
        let mut polled = false;
        let result = run_bounded(async {
            polled = true;
            cancel.cancel();
            pending::<()>().await
        }, deadline, || {}).await;
        assert!(polled);
        assert_eq!(result, Err(E::Cancelled));
        complete_request(gate::Permit::begin(&dir.0).unwrap(), polled, &result).unwrap();
        assert_eq!(gate::profile_hold(&dir.0), gate::Hold::NeedsReview);

        let dir = TestDirectory::new();
        let deadline = OperationDeadline::capture(CancellationToken::new(), Some(Duration::from_millis(20))).unwrap();
        let mut polled = false;
        let result = run_bounded(async { polled = true; pending::<()>().await }, deadline, || {}).await;
        assert!(polled);
        assert_eq!(result, Err(E::Timeout));
        assert_eq!(complete_request(gate::Permit::begin(&dir.0).unwrap(), polled, &result), Err(E::ReviewRequired));
        assert_eq!(gate::profile_hold(&dir.0), gate::Hold::NeedsReview);
    }

    #[tokio::test]
    async fn telegram_deferred_new_transport_respects_disk_before_open() {
        let dir = TestDirectory::new();
        assert!(gate::Permit::begin(&dir.0).unwrap().finish(Some(120)).is_err());
        let deadline = OperationDeadline::capture(CancellationToken::new(), None).unwrap();
        let result = TelegramTransport::open(&dir.0, &Default::default(), 1234, deadline).await;
        assert!(matches!(result, Err(TelegramTransportError::FloodWait { seconds: 1..=121 })));
        assert!(!dir.0.join("telegram.session").exists());
    }

    #[tokio::test]
    async fn telegram_gate_zero_dispatch_on_storage_failure_and_unknown() {
        let dir = TestDirectory::new();
        let deadline = || OperationDeadline::capture(CancellationToken::new(), None).unwrap();
        let transport = TelegramTransport::open(&dir.0, &Default::default(), 1234, deadline()).await.unwrap();
        let called = AtomicBool::new(false);
        for before in [true, false] {
            if before {
                gate::FAIL_WRITE.with(|flag| flag.set(true));
            } else {
                assert!(gate::Permit::begin(&dir.0).unwrap().finish(Some(0)).is_err());
            }
            let result = transport.run_client(async {
                called.store(true, Ordering::SeqCst);
                Ok::<_, InvocationError>(())
            }, deadline()).await;
            assert_eq!(result, Err(if before { TelegramTransportError::ReviewRequired } else { TelegramTransportError::FloodWait { seconds: 0 } }));
            assert!(!called.load(Ordering::SeqCst));
        }
        transport.shutdown().await;
    }

    #[tokio::test]
    async fn telegram_transport_cancel_inflight() {
        let cancel = CancellationToken::new();
        let deadline =
            OperationDeadline::capture(cancel.clone(), Some(Duration::from_secs(2))).unwrap();
        let did_shutdown = Arc::new(AtomicBool::new(false));
        let shutdown_flag = did_shutdown.clone();
        let (started, ready) = tokio::sync::oneshot::channel();
        let work = async move {
            started.send(()).unwrap();
            pending::<()>().await;
        };
        let task = tokio::spawn(run_bounded(work, deadline, move || {
            shutdown_flag.store(true, Ordering::SeqCst);
        }));
        ready.await.unwrap();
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
    async fn telegram_transport_timeout_preserves_admitted_sibling() {
        let directory = TestDirectory::new();
        let deadline =
            OperationDeadline::capture(CancellationToken::new(), Some(Duration::from_secs(2)))
                .unwrap();
        let transport = TelegramTransport::open(
            &directory.0,
            &crate::settings::Settings::default(),
            1234,
            deadline,
        )
        .await
        .unwrap();

        let timed = transport.run_client(
            std::future::pending::<Result<(), InvocationError>>(),
            OperationDeadline::capture(CancellationToken::new(), Some(Duration::from_millis(100)))
                .unwrap(),
        );
        let sibling = transport.run_client(
            async {
                tokio::time::sleep(Duration::from_millis(250)).await;
                Ok::<_, InvocationError>(7_u8)
            },
            OperationDeadline::capture(CancellationToken::new(), Some(Duration::from_secs(1)))
                .unwrap(),
        );
        let (timed, sibling) = tokio::join!(timed, sibling);

        // Polled without a confirmed response. Keep the admitted sibling alive,
        // but block any new request even after reopening the profile.
        assert_eq!(timed, Err(TelegramTransportError::ReviewRequired));
        assert_eq!(gate::check(&directory.0), Err(TelegramTransportError::ReviewRequired));
        assert_eq!(sibling, Ok(7));
        assert!(transport.entry.closed.is_cancelled());
    }

    #[tokio::test]
    async fn telegram_transport_connection_lost_retires_before_persisted_review() {
        let dir = TestDirectory::new();
        let deadline = || OperationDeadline::capture(CancellationToken::new(),
            Some(Duration::from_secs(2))).unwrap();
        let transport = TelegramTransport::open(&dir.0, &Default::default(), 1234,
            deadline()).await.unwrap();
        let result = transport.run_client(async {
            Err::<(), _>(InvocationError::Io(std::io::ErrorKind::BrokenPipe.into()))
        }, deadline()).await;
        assert_eq!(result, Err(TelegramTransportError::ReviewRequired));
        assert_eq!(gate::profile_hold(&dir.0), gate::Hold::NeedsReview);
        assert!(transport.entry.closed.is_cancelled());
        transport.shutdown().await;
    }

    #[tokio::test]
    async fn telegram_transport_reconnect_is_generation_and_logout_safe() {
        let directory = TestDirectory::new();
        let deadline = || {
            OperationDeadline::capture(CancellationToken::new(), Some(Duration::from_secs(2)))
                .unwrap()
        };
        let original = TelegramTransport::open(
            &directory.0,
            &crate::settings::Settings::default(),
            1234,
            deadline(),
        )
        .await
        .unwrap();
        let old_entry = original.entry.clone();
        old_entry.mark_suspect();
        assert!(old_entry.closed.is_cancelled());

        let replacement = original.reconnect(deadline()).await.unwrap();
        assert!(!Arc::ptr_eq(&old_entry, &replacement.entry));
        let concurrent_retry = original.reconnect(deadline()).await.unwrap();
        assert!(Arc::ptr_eq(&concurrent_retry.entry, &replacement.entry));
        original.shutdown().await;
        assert!(matches!(
            replacement.reconnect(deadline()).await,
            Err(TelegramTransportError::Network)
        ));
        let new_login = TelegramTransport::open(
            &directory.0, &crate::settings::Settings::default(), 1234, deadline(),
        )
        .await
        .unwrap();
        assert!(!Arc::ptr_eq(&replacement.entry.lineage, &new_login.entry.lineage));
        assert!(matches!(
            original.reconnect(deadline()).await,
            Err(TelegramTransportError::Network)
        ));
    }

    #[test]
    fn telegram_transport_maps_safe_reasons() {
        use grammers_mtsender::RpcError;
        use std::io::ErrorKind;

        let io =
            |kind| map_invocation_error(InvocationError::Io(std::io::Error::new(kind, "socket")));
        assert_eq!(
            io(ErrorKind::ConnectionReset),
            TelegramTransportError::ConnectionLost
        );
        assert_eq!(
            io(ErrorKind::BrokenPipe),
            TelegramTransportError::ConnectionLost
        );
        assert_eq!(io(ErrorKind::Other), TelegramTransportError::Network);
        assert_eq!(io(ErrorKind::TimedOut), TelegramTransportError::Timeout);

        let flood = map_invocation_error(InvocationError::Rpc(RpcError {
            code: 420,
            name: "FLOOD_WAIT".into(),
            value: Some(12),
            caused_by: None,
        }));
        assert_eq!(flood, TelegramTransportError::FloodWait { seconds: 12 });
        let transport_rate = map_invocation_error(InvocationError::Transport(
            grammers_mtproto::transport::Error::BadStatus { status: 429 }
        ));
        assert_eq!(transport_rate, TelegramTransportError::FloodWait { seconds: 0 });
        assert!(transport_rate.to_string().contains("duration unknown"));
        let transport_other = map_invocation_error(InvocationError::Transport(
            grammers_mtproto::transport::Error::BadStatus { status: 404 }
        ));
        assert_eq!(transport_other, TelegramTransportError::Network);

        let rpc = map_invocation_error(InvocationError::Rpc(RpcError {
            code: 400,
            name: "CHANNEL_INVALID".into(),
            value: None,
            caused_by: None,
        }));
        assert_eq!(
            rpc,
            TelegramTransportError::Rpc {
                code: 400,
                name: "CHANNEL_INVALID".into()
            }
        );
        // The safe display never echoes the upstream payload or proxy secrets.
        assert_eq!(flood.to_string(), "Telegram FLOOD_WAIT (12s)");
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
