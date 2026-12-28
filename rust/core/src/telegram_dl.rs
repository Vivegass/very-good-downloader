//! Telegram client support.

pub(crate) mod archive;
pub(crate) mod auth;
pub(crate) mod bot;
pub(crate) mod cache;
pub(crate) mod candidate;
pub(crate) mod download;
pub(crate) mod error_policy;
mod gate;
pub use gate::{profile_hold, Hold};
pub(crate) mod peers;
pub(crate) mod search;
pub(crate) mod session;
pub(crate) mod transport;

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock},
    time::{SystemTime, UNIX_EPOCH},
};

use tokio::sync::Mutex as AsyncMutex;
use tokio_util::sync::CancellationToken;

/// Stable, localized facade errors. Upstream RPC text and credentials are never
/// included in these values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TelegramError {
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
    ReviewRequired,
    Wait(u32),
}

impl std::fmt::Display for TelegramError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (ru, en) = match self {
            Self::Configuration => ("не настроены учётные данные Telegram API", "Telegram API credentials are not configured"),
            Self::NotAuthorized => ("аккаунт Telegram не авторизован", "Telegram account is not authorized"),
            Self::NoPendingLogin => ("нет ожидающего входа в Telegram", "there is no pending Telegram login"),
            Self::InvalidCode => ("неверный код Telegram", "invalid Telegram login code"),
            Self::InvalidPassword => ("неверный пароль 2FA Telegram", "invalid Telegram 2FA password"),
            Self::Cancelled => ("операция Telegram отменена", "Telegram operation was cancelled"),
            Self::Timeout => ("истекло время операции Telegram", "Telegram operation timed out"),
            Self::Network => ("ошибка запроса Telegram", "Telegram request failed"),
            Self::Storage => ("ошибка хранилища Telegram", "Telegram storage failed"),
            Self::ReviewRequired => return crate::downloader::DlError::ReviewRequired.fmt(f),
            Self::Wait(seconds) => return crate::downloader::DlError::Deferred {
                retry_after: (*seconds != 0).then_some(*seconds),
            }.fmt(f),
            Self::Unavailable => ("операция Telegram недоступна", "Telegram operation is unavailable"),
        };
        f.write_str(crate::i18n::tr(ru, en))
    }
}

impl std::error::Error for TelegramError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TelegramAuthState {
    Pending,
    PasswordRequired,
    SignedIn,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TelegramQrChallenge {
    /// Short-lived login URL; no auth token is exposed separately.
    pub url: String,
    pub expires_in_seconds: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TelegramAccountStatus {
    pub authorized: bool,
    pub account_id: Option<i64>,
    pub account_name: Option<String>,
    pub archive_connected: bool,
    pub bot_flac_configured: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TelegramQrPoll {
    Pending { refreshed: Option<TelegramQrChallenge> },
    PasswordRequired,
    SignedIn,
}

/// Dropping the watch stops background polling; cancelling the login itself
/// remains an explicit operation so a completed QR can continue into 2FA.
pub struct TelegramQrWatch(CancellationToken);

impl Drop for TelegramQrWatch {
    fn drop(&mut self) {
        self.0.cancel();
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TelegramArchiveJoin {
    Joined,
    AlreadyJoined,
    ApprovalPending,
    NotFound,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TelegramBotFlacSetup {
    Configured,
    AlreadyConfigured,
    NeedsStart,
    UserActionRequired,
    Unconfirmed,
}

struct AuthSlot {
    flow: AsyncMutex<Option<auth::AuthFlow<auth::GrammersAuthBackend>>>,
    cancel: Mutex<CancellationToken>,
}

fn auth_slots() -> &'static Mutex<HashMap<PathBuf, Arc<AuthSlot>>> {
    static SLOTS: OnceLock<Mutex<HashMap<PathBuf, Arc<AuthSlot>>>> = OnceLock::new();
    SLOTS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn auth_slot(directory: &Path) -> Result<(PathBuf, Arc<AuthSlot>), TelegramError> {
    std::fs::create_dir_all(directory).map_err(|_| TelegramError::Storage)?;
    let path = std::fs::canonicalize(directory).map_err(|_| TelegramError::Storage)?;
    let mut slots = auth_slots().lock().map_err(|_| TelegramError::Storage)?;
    let slot = slots.entry(path.clone()).or_insert_with(|| Arc::new(AuthSlot {
        flow: AsyncMutex::new(None),
        cancel: Mutex::new(CancellationToken::new()),
    })).clone();
    Ok((path, slot))
}

fn peer_error(e: peers::PeerError) -> TelegramError {
    match e {
        peers::PeerError::ReviewRequired => TelegramError::ReviewRequired,
        peers::PeerError::Wait(s) => TelegramError::Wait(s),
        peers::PeerError::Cancelled => TelegramError::Cancelled,
        _ => TelegramError::Unavailable,
    }
}

fn facade_error(error: auth::AuthError) -> TelegramError {
    match error {
        auth::AuthError::Cancelled => TelegramError::Cancelled,
        auth::AuthError::Timeout => TelegramError::Timeout,
        auth::AuthError::NotAuthorized => TelegramError::NotAuthorized,
        auth::AuthError::NoPendingLogin => TelegramError::NoPendingLogin,
        auth::AuthError::ReviewRequired => TelegramError::ReviewRequired,
        auth::AuthError::Wait(seconds) => TelegramError::Wait(seconds),
        auth::AuthError::Rpc => TelegramError::Network,
        auth::AuthError::Session => TelegramError::Storage,
    }
}

async fn make_auth_flow(
    directory: &Path,
    settings: &crate::settings::Settings,
    creds: auth::AuthCredentials,
    cancel: CancellationToken,
) -> Result<auth::AuthFlow<auth::GrammersAuthBackend>, TelegramError> {
    let deadline = transport::TelegramTransport::capture_deadline(cancel.clone(), None)
        .map_err(|_| TelegramError::Cancelled)?;
    let transport = transport::TelegramTransport::open(directory, settings, creds.api_id, deadline)
        .await.map_err(|e| facade_error(auth::from_transport(e)))?;
    Ok(auth::AuthFlow::new(auth::GrammersAuthBackend::new(transport, creds.api_hash, cancel)))
}

fn now_seconds() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() as i64
}

enum FacadeDb {
    Global(&'static crate::db::Db),
    Injected(crate::db::Db),
}

impl FacadeDb {
    fn for_directory(directory: &Path) -> Result<Self, TelegramError> {
        let configured = crate::appinfo::data_dir();
        if std::fs::canonicalize(&configured).ok().as_deref() == Some(directory) {
            return crate::db::Db::global().map(Self::Global).map_err(|_| TelegramError::Storage);
        }
        crate::db::Db::open_in(directory).map(Self::Injected).map_err(|_| TelegramError::Storage)
    }

    fn db(&self) -> &crate::db::Db {
        match self {
            Self::Global(db) => db,
            Self::Injected(db) => db,
        }
    }
}

/// Per-profile Telegram facade. Synchronous methods are intended for a worker
/// thread; internal network awaits use the shared async runtime and never hold
/// the process-wide profile registry lock.
pub struct TelegramFacade {
    directory: PathBuf,
}

impl TelegramFacade {
    pub fn new_in(directory: &Path) -> Result<Self, TelegramError> {
        std::fs::create_dir_all(directory).map_err(|_| TelegramError::Storage)?;
        Ok(Self { directory: std::fs::canonicalize(directory).map_err(|_| TelegramError::Storage)? })
    }

    fn run<T: Send>(&self, f: impl FnOnce(PathBuf, Arc<AuthSlot>) -> Result<T, TelegramError> + Send + 'static) -> Result<T, TelegramError> {
        let (directory, slot) = auth_slot(&self.directory)?;
        let init_directory = directory.clone();
        let init_slot = slot.clone();
        crate::p2p::runtime().block_on(async move {
            let mut flow = init_slot.flow.lock().await;
            let settings = crate::settings::Settings::load();
            let creds = auth::AuthCredentials::for_settings(&settings)
                .ok_or(TelegramError::Configuration)?;
            if !flow.as_ref().is_some_and(|active| active.uses_credentials(&creds)) {
                let cancel = init_slot.cancel.lock().map_err(|_| TelegramError::Storage)?.clone();
                *flow = Some(make_auth_flow(&init_directory, &settings, creds, cancel).await?);
            }
            Ok::<(), TelegramError>(())
        })?;
        f(directory, slot)
    }

    pub fn request_phone_code(&self, phone: String) -> Result<(), TelegramError> {
        let phone = phone.trim().to_owned();
        self.run(move |_, slot| crate::p2p::runtime().block_on(async move {
            let mut flow = slot.flow.lock().await;
            flow.as_mut().ok_or(TelegramError::Unavailable)?.request_code(&phone).await.map_err(facade_error)
        }))
    }

    pub fn submit_code(&self, code: String) -> Result<TelegramAuthState, TelegramError> {
        let code = code.trim().to_owned();
        self.run(move |_, slot| crate::p2p::runtime().block_on(async move {
            let mut flow = slot.flow.lock().await;
            match flow.as_mut().ok_or(TelegramError::Unavailable)?.submit_code(&code).await.map_err(facade_error)? {
                auth::AuthStep::PasswordRequired => Ok(TelegramAuthState::PasswordRequired),
                auth::AuthStep::SignedIn => Ok(TelegramAuthState::SignedIn),
                auth::AuthStep::InvalidCode => Err(TelegramError::InvalidCode),
                auth::AuthStep::InvalidPassword => Err(TelegramError::InvalidPassword),
            }
        }))
    }

    pub fn submit_password(&self, password: String) -> Result<TelegramAuthState, TelegramError> {
        self.run(move |_, slot| crate::p2p::runtime().block_on(async move {
            let mut flow = slot.flow.lock().await;
            match flow.as_mut().ok_or(TelegramError::Unavailable)?.submit_password(password.as_bytes()).await.map_err(facade_error)? {
                auth::AuthStep::SignedIn => Ok(TelegramAuthState::SignedIn),
                auth::AuthStep::InvalidPassword => Err(TelegramError::InvalidPassword),
                auth::AuthStep::PasswordRequired => Ok(TelegramAuthState::PasswordRequired),
                auth::AuthStep::InvalidCode => Err(TelegramError::InvalidCode),
            }
        }))
    }

    pub fn start_qr(&self) -> Result<TelegramQrChallenge, TelegramError> {
        self.run(|_, slot| crate::p2p::runtime().block_on(async move {
            let mut flow = slot.flow.lock().await;
            let challenge = flow.as_mut().ok_or(TelegramError::Unavailable)?.start_qr().await.map_err(facade_error)?;
            Ok(TelegramQrChallenge { url: challenge.url, expires_in_seconds: challenge.expires_in.as_secs() })
        }))
    }

    pub fn poll_qr(&self) -> Result<TelegramQrPoll, TelegramError> {
        self.run(|_, slot| crate::p2p::runtime().block_on(async move { Self::poll_qr_slot(&slot).await }))
    }

    async fn poll_qr_slot(slot: &AuthSlot) -> Result<TelegramQrPoll, TelegramError> {
        let mut flow = slot.flow.lock().await;
        match flow.as_mut().ok_or(TelegramError::Unavailable)?.poll_qr().await.map_err(facade_error)? {
            auth::QrLoginPoll::Pending { refreshed } => Ok(TelegramQrPoll::Pending {
                refreshed: refreshed.map(|c| TelegramQrChallenge { url: c.url, expires_in_seconds: c.expires_in.as_secs() }),
            }),
            auth::QrLoginPoll::PasswordRequired => Ok(TelegramQrPoll::PasswordRequired),
            auth::QrLoginPoll::SignedIn => Ok(TelegramQrPoll::SignedIn),
        }
    }

    pub fn watch_qr(
        &self,
        mut publish: impl FnMut(Result<TelegramQrPoll, TelegramError>) + Send + 'static,
    ) -> TelegramQrWatch {
        let directory = self.directory.clone();
        let cancel = CancellationToken::new();
        let task_cancel = cancel.clone();
        crate::p2p::runtime().spawn(async move {
            let slot = match auth_slot(&directory) {
                Ok((_, slot)) => slot,
                Err(error) => {
                    if !task_cancel.is_cancelled() { publish(Err(error)); }
                    return;
                }
            };
            loop {
                let result = tokio::select! {
                    biased;
                    _ = task_cancel.cancelled() => return,
                    result = async {
                        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                        Self::poll_qr_slot(&slot).await
                    } => result,
                };
                match result {
                    Ok(TelegramQrPoll::Pending { refreshed: None }) => {}
                    Ok(pending @ TelegramQrPoll::Pending { .. }) => publish(Ok(pending)),
                    finished => {
                        publish(finished);
                        return;
                    }
                }
            }
        });
        TelegramQrWatch(cancel)
    }

    pub fn cancel_qr(&self) -> Result<(), TelegramError> {
        let (_, slot) = auth_slot(&self.directory)?;
        let mut token = slot.cancel.lock().map_err(|_| TelegramError::Storage)?;
        token.cancel();
        *token = CancellationToken::new();
        drop(token);
        crate::p2p::runtime().block_on(async {
            let mut flow = slot.flow.lock().await;
            if let Some(active) = flow.as_mut() { active.cancel_qr(); }
            *flow = None;
        });
        Ok(())
    }

    pub fn status(&self) -> Result<TelegramAccountStatus, TelegramError> {
        self.run(|directory, slot| crate::p2p::runtime().block_on(async move {
            let mut flow = slot.flow.lock().await;
            let account = flow.as_mut().ok_or(TelegramError::Unavailable)?.get_me().await.map_err(facade_error)?;
            let account_id = account.as_ref().map(|a| a.id);
            let (archive_connected, bot_flac_configured) = account_id
                .and_then(|id| FacadeDb::for_directory(&directory).ok().map(|db| {
                    let now = now_seconds();
                    let archive = cache::load_peer(db.db(), id, cache::PeerVisibility::Private,
                        peers::ARCHIVE_PEER_KEY, now).ok().flatten().is_some();
                    let bot = cache::load_bot_flac_configured(db.db(), id, now).ok().flatten().unwrap_or(false);
                    (archive, bot)
                }))
                .unwrap_or_default();
            Ok(TelegramAccountStatus {
                authorized: account.is_some(),
                account_id,
                account_name: account.and_then(|a| a.username),
                archive_connected,
                bot_flac_configured,
            })
        }))
    }

    /// Local revocation is independent of credentials and server availability.
    /// No server logout RPC is attempted or claimed.
    pub fn logout(&self) -> Result<(), TelegramError> {
        let (directory, slot) = auth_slot(&self.directory)?;
        {
            let mut cancel = slot.cancel.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            cancel.cancel();
            *cancel = CancellationToken::new();
        }
        crate::p2p::runtime().block_on(async {
            let mut active = slot.flow.lock().await;
            *active = None;
            transport::TelegramTransport::revoke_local(&directory).await.map_err(|_| TelegramError::Storage)
        })
    }

    pub fn check_private_archive(&self) -> Result<bool, TelegramError> {
        self.private_archive(false).map(|result| result != TelegramArchiveJoin::NotFound)
    }

    pub fn join_private_archive(&self) -> Result<TelegramArchiveJoin, TelegramError> {
        self.private_archive(true)
    }

    fn private_archive(&self, join: bool) -> Result<TelegramArchiveJoin, TelegramError> {
        self.run(move |directory, slot| crate::p2p::runtime().block_on(async move {
            let settings = crate::settings::Settings::load();
            let creds = auth::AuthCredentials::for_settings(&settings)
                .ok_or(TelegramError::Configuration)?;
            let cancel = CancellationToken::new();
            let deadline = transport::TelegramTransport::capture_deadline(cancel.clone(), None).map_err(|_| TelegramError::Cancelled)?;
            let transport = transport::TelegramTransport::open(&directory, &settings, creds.api_id, deadline).await.map_err(|e| facade_error(auth::from_transport(e)))?;
            let db = FacadeDb::for_directory(&directory)?;
            let account_id = {
                let mut flow = slot.flow.lock().await;
                flow.as_mut().ok_or(TelegramError::Unavailable)?.get_me().await.map_err(facade_error)?
                    .ok_or(TelegramError::NotAuthorized)?.id
            };
            let backend = peers::GrammersPeerBackend::new(transport, cancel);
            if join {
                match peers::join_archive(&backend, db.db(), account_id, now_seconds()).await.map_err(peer_error)? {
                    peers::ArchiveJoin::Joined(_) => Ok(TelegramArchiveJoin::Joined),
                    peers::ArchiveJoin::AlreadyJoined(_) => Ok(TelegramArchiveJoin::AlreadyJoined),
                    peers::ArchiveJoin::ApprovalPending => Ok(TelegramArchiveJoin::ApprovalPending),
                }
            } else {
                Ok(if peers::check_archive_peer(&backend, db.db(), account_id, now_seconds()).await.map_err(peer_error)?.is_some() {
                    TelegramArchiveJoin::AlreadyJoined
                } else {
                    TelegramArchiveJoin::NotFound
                })
            }
        }))
    }

    pub fn configure_bot_flac(&self, force: bool) -> Result<TelegramBotFlacSetup, TelegramError> {
        self.run(move |directory, slot| crate::p2p::runtime().block_on(async move {
            let settings = crate::settings::Settings::load();
            let creds = auth::AuthCredentials::for_settings(&settings)
                .ok_or(TelegramError::Configuration)?;
            let cancel = CancellationToken::new();
            let deadline = transport::TelegramTransport::capture_deadline(cancel.clone(), None).map_err(|_| TelegramError::Cancelled)?;
            let transport = transport::TelegramTransport::open(&directory, &settings, creds.api_id, deadline).await.map_err(|e| facade_error(auth::from_transport(e)))?;
            let account_id = {
                let mut flow = slot.flow.lock().await;
                let account = flow.as_mut().ok_or(TelegramError::Unavailable)?.get_me().await.map_err(facade_error)?
                    .ok_or(TelegramError::NotAuthorized)?;
                account.id
            };
            let db = FacadeDb::for_directory(&directory)?;
            let backend = bot::GrammersBotBackend::new(transport, cancel.clone());
            match bot::configure_bot(&backend, db.db(), account_id, now_seconds(), force, cancel).await {
                bot::BotSetupOutcome::Configured { .. } => Ok(TelegramBotFlacSetup::Configured),
                bot::BotSetupOutcome::AlreadyConfigured => Ok(TelegramBotFlacSetup::AlreadyConfigured),
                bot::BotSetupOutcome::NeedsStart => Ok(TelegramBotFlacSetup::NeedsStart),
                bot::BotSetupOutcome::UserActionRequired => Ok(TelegramBotFlacSetup::UserActionRequired),
                bot::BotSetupOutcome::Unconfirmed => Ok(TelegramBotFlacSetup::Unconfirmed),
                bot::BotSetupOutcome::Error(bot::BotError::ReviewRequired) => Err(TelegramError::ReviewRequired),
                bot::BotSetupOutcome::Error(bot::BotError::FloodWait { seconds }) => Err(TelegramError::Wait(seconds)),
                bot::BotSetupOutcome::Error(bot::BotError::Cancelled) => Err(TelegramError::Cancelled),
                bot::BotSetupOutcome::Error(_) => Err(TelegramError::Unavailable),
            }
        }))
    }
}
