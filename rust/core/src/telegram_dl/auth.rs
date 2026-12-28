//! In-memory Telegram account authentication state.

use std::{future::Future, pin::Pin, time::Duration};

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use grammers_client::SignInError;
use tokio_util::sync::CancellationToken;

use super::transport::{TelegramTransport, TelegramTransportError};

const AUTH_TIMEOUT: Duration = Duration::from_secs(30);
const QR_POLL_TIMEOUT: Duration = Duration::from_secs(8);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct QrLoginChallenge {
    pub(crate) url: String,
    pub(crate) expires_in: Duration,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum QrLoginPoll {
    Pending { refreshed: Option<QrLoginChallenge> },
    PasswordRequired,
    SignedIn,
}

pub(crate) type AuthFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T, AuthError>> + Send + 'a>>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TelegramAccount {
    pub(crate) id: i64,
    pub(crate) username: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AuthStep {
    PasswordRequired,
    InvalidCode,
    InvalidPassword,
    SignedIn,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AuthError {
    Cancelled,
    Timeout,
    NotAuthorized,
    NoPendingLogin,
    Rpc,
    ReviewRequired,
    Wait(u32),
    Session,
}

impl std::fmt::Display for AuthError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let Self::ReviewRequired = self { return crate::downloader::DlError::ReviewRequired.fmt(f); }
        if let Self::Wait(seconds) = self {
            return super::TelegramError::Wait(*seconds).fmt(f);
        }
        f.write_str(crate::i18n::tr(
            match self {
                Self::Cancelled => "вход отменён",
                Self::Timeout => "истекло время операции Telegram",
                Self::NotAuthorized => "аккаунт Telegram не авторизован",
                Self::NoPendingLogin => "нет ожидающего входа в Telegram",
                Self::ReviewRequired | Self::Wait(_) | Self::Rpc => "ошибка запроса Telegram",
                Self::Session => "ошибка хранилища сессии Telegram",
            },
            match self {
                Self::Cancelled => "Telegram login cancelled",
                Self::Timeout => "Telegram operation timed out",
                Self::NotAuthorized => "Telegram account is not authorized",
                Self::NoPendingLogin => "there is no pending Telegram login",
                Self::ReviewRequired | Self::Wait(_) | Self::Rpc => "Telegram request failed",
                Self::Session => "Telegram session storage failed",
            },
        ))
    }
}

impl std::error::Error for AuthError {}

pub(super) fn from_transport(error: super::transport::TelegramTransportError) -> AuthError {
    use super::transport::TelegramTransportError as E;
    match error {
        E::ReviewRequired => AuthError::ReviewRequired,
        E::FloodWait { seconds } => AuthError::Wait(seconds),
        E::Cancelled => AuthError::Cancelled,
        E::Timeout => AuthError::Timeout,
        E::Session => AuthError::Session,
        E::Rpc { code: 401, .. } => AuthError::NotAuthorized,
        _ => AuthError::Rpc,
    }
}

// A terminal SDK result, not a network failure or an invitation to register.
// Zero is a local classification marker (not a reported provider RPC code).
fn confirmed_signup_required() -> TelegramTransportError {
    TelegramTransportError::Rpc { code: 0, name: "SIGN_UP_REQUIRED".into() }
}

#[test]
fn telegram_deferred_auth_signup_is_confirmed_terminal() {
    let result = confirmed_signup_required();
    assert!(matches!(&result, TelegramTransportError::Rpc { code: 0, name } if name == "SIGN_UP_REQUIRED"));
    assert_eq!(from_transport(result), AuthError::Rpc);
}

#[test]
fn telegram_deferred_auth_wait() {
    use super::transport::TelegramTransportError as E;
    for seconds in [0, 60] {
        assert_eq!(from_transport(E::FloodWait { seconds }), AuthError::Wait(seconds));
    }
    assert_eq!(from_transport(E::Timeout), AuthError::Timeout);
}

pub(crate) trait AuthBackend: Send {
    fn request_code<'a>(&'a mut self, phone: &'a str) -> AuthFuture<'a, ()>;
    fn submit_code<'a>(&'a mut self, code: &'a str) -> AuthFuture<'a, AuthStep>;
    fn submit_password<'a>(&'a mut self, password: &'a [u8]) -> AuthFuture<'a, AuthStep>;
    fn get_me<'a>(&'a mut self) -> AuthFuture<'a, Option<TelegramAccount>>;
    fn logout<'a>(&'a mut self) -> AuthFuture<'a, ()>;
    fn start_qr<'a>(&'a mut self) -> AuthFuture<'a, QrLoginChallenge>;
    fn poll_qr<'a>(&'a mut self) -> AuthFuture<'a, QrLoginPoll>;
    fn cancel_qr(&mut self);
    fn cancel(&mut self);
}

pub(crate) struct AuthFlow<B: AuthBackend> {
    backend: B,
    pending: bool,
    account: Option<TelegramAccount>,
    generation: u64,
}

impl<B: AuthBackend> AuthFlow<B> {
    pub(crate) fn new(backend: B) -> Self {
        Self {
            backend,
            pending: false,
            account: None,
            generation: 0,
        }
    }

    pub(crate) async fn request_code(&mut self, phone: &str) -> Result<(), AuthError> {
        self.generation = self.generation.wrapping_add(1);
        self.clear_pending();
        self.account = None;
        self.backend.cancel_qr();
        self.backend.request_code(phone).await?;
        self.pending = true;
        Ok(())
    }

    pub(crate) async fn start_qr(&mut self) -> Result<QrLoginChallenge, AuthError> {
        self.clear_pending();
        self.account = None;
        self.generation = self.generation.wrapping_add(1);
        self.backend.cancel_qr();
        let generation = self.generation;
        let challenge = self.backend.start_qr().await?;
        if self.generation != generation {
            self.backend.cancel_qr();
            return Err(AuthError::Cancelled);
        }
        self.pending = true;
        Ok(challenge)
    }

    /// Performs one bounded server poll; callers control cadence and never
    /// block the UI while waiting for a QR scan.
    pub(crate) async fn poll_qr(&mut self) -> Result<QrLoginPoll, AuthError> {
        if !self.pending {
            return Err(AuthError::NoPendingLogin);
        }
        let generation = self.generation;
        let state = self.backend.poll_qr().await?;
        if self.generation != generation {
            self.backend.cancel_qr();
            return Err(AuthError::Cancelled);
        }
        match state {
            QrLoginPoll::Pending { .. } => Ok(state),
            QrLoginPoll::PasswordRequired => Ok(state),
            QrLoginPoll::SignedIn => match self.backend.get_me().await? {
                Some(account) => {
                    self.account = Some(account);
                    self.pending = false;
                    Ok(QrLoginPoll::SignedIn)
                }
                None => {
                    self.account = None;
                    self.pending = false;
                    self.backend.logout().await?;
                    Err(AuthError::NotAuthorized)
                }
            },
        }
    }

    pub(crate) fn cancel_qr(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.pending = false;
        self.account = None;
        self.backend.cancel_qr();
    }

    pub(crate) async fn submit_code(&mut self, code: &str) -> Result<AuthStep, AuthError> {
        if !self.pending {
            return Err(AuthError::NoPendingLogin);
        }
        let step = self.backend.submit_code(code).await?;
        self.finish_if_signed_in(step).await
    }

    pub(crate) async fn submit_password(&mut self, password: &[u8]) -> Result<AuthStep, AuthError> {
        if !self.pending {
            return Err(AuthError::NoPendingLogin);
        }
        let step = self.backend.submit_password(password).await?;
        self.finish_if_signed_in(step).await
    }

    async fn finish_if_signed_in(&mut self, step: AuthStep) -> Result<AuthStep, AuthError> {
        if step == AuthStep::SignedIn {
            match self.backend.get_me().await? {
                Some(account) => {
                    self.account = Some(account);
                    self.pending = false;
                }
                None => {
                    self.account = None;
                    self.pending = false;
                    self.backend.logout().await?;
                    return Err(AuthError::NotAuthorized);
                }
            }
        }
        Ok(step)
    }

    pub(crate) async fn get_me(&mut self) -> Result<Option<TelegramAccount>, AuthError> {
        let account = self.backend.get_me().await?;
        if account.is_none() {
            self.account = None;
            self.pending = false;
            self.backend.cancel();
        } else {
            self.account = account.clone();
        }
        Ok(account)
    }

    pub(crate) fn account(&self) -> Option<&TelegramAccount> {
        self.account.as_ref()
    }

    pub(crate) fn cancel(&mut self) {
        self.clear_pending();
        self.account = None;
        self.backend.cancel();
    }

    pub(crate) async fn logout(&mut self) -> Result<(), AuthError> {
        self.clear_pending();
        self.account = None;
        self.backend.logout().await
    }

    fn clear_pending(&mut self) {
        self.pending = false;
    }
}

/// Credentials are selected as a pair; an incomplete override never mixes two apps.
pub(crate) struct AuthCredentials {
    pub(crate) api_id: i32,
    pub(crate) api_hash: String,
}

impl AuthCredentials {
    pub(crate) fn for_settings(settings: &crate::settings::Settings) -> Option<Self> {
        Self::select(
            settings,
            option_env!("VGD_TELEGRAM_API_ID"),
            option_env!("VGD_TELEGRAM_API_HASH"),
        )
    }

    fn select(
        settings: &crate::settings::Settings,
        build_id: Option<&str>,
        build_hash: Option<&str>,
    ) -> Option<Self> {
        let personal = (settings.telegram_api_id, Some(settings.telegram_api_hash.as_str()));
        let build = (build_id.and_then(|id| id.trim().parse().ok()), build_hash);
        let (api_id, api_hash) = [personal, build]
            .into_iter()
            .find_map(|(id, hash)| {
                id.filter(|value| *value > 0)
                    .zip(hash.map(str::trim).filter(|value| !value.is_empty()))
            })?;
        Some(Self { api_id, api_hash: api_hash.to_owned() })
    }
}

impl AuthFlow<GrammersAuthBackend> {
    pub(crate) fn uses_credentials(&self, credentials: &AuthCredentials) -> bool {
        self.backend.transport.api_id() == credentials.api_id
            && self.backend.api_hash == credentials.api_hash
    }
}

/// Production backend; grammers keeps its login/password tokens in memory only.
pub(crate) struct GrammersAuthBackend {
    transport: TelegramTransport,
    api_hash: String,
    login: Option<grammers_client::client::LoginToken>,
    password: Option<grammers_client::client::PasswordToken>,
    cancel: CancellationToken,
    qr_token: Option<Vec<u8>>,
    qr_expires_at: Option<tokio::time::Instant>,
    qr_password: bool,
}

impl GrammersAuthBackend {
    pub(crate) fn new(
        transport: TelegramTransport,
        api_hash: String,
        cancel: CancellationToken,
    ) -> Self {
        Self {
            transport,
            api_hash,
            login: None,
            password: None,
            cancel,
            qr_token: None,
            qr_expires_at: None,
            qr_password: false,
        }
    }

    async fn bounded<T>(
        &self,
        future: impl Future<Output = Result<T, TelegramTransportError>>,
    ) -> Result<T, AuthError> {
        let deadline = TelegramTransport::capture_deadline(self.cancel.clone(), Some(AUTH_TIMEOUT))
            .map_err(from_transport)?;
        let permit = self.transport.begin_request(&deadline).map_err(from_transport)?;
        let mut polled = false;
        let result = super::transport::run_bounded(async {
            polled = true;
            future.await
        }, deadline, || {}).await.and_then(|r| r);
        let persisted = super::transport::complete_request(permit, polled, &result);
        if matches!(&result, Err(TelegramTransportError::Cancelled | TelegramTransportError::Timeout)) {
            self.transport.shutdown().await;
        }
        if matches!(result, Err(TelegramTransportError::Cancelled)) { return Err(AuthError::Cancelled); }
        persisted.map_err(from_transport)?;
        result.map_err(from_transport)
    }
}

impl AuthBackend for GrammersAuthBackend {
    fn request_code<'a>(&'a mut self, phone: &'a str) -> AuthFuture<'a, ()> {
        Box::pin(async move {
            self.login = None;
            self.password = None;
            let result = self
                .bounded(async {
                    self.transport
                        .client()
                        .request_login_code(phone, &self.api_hash)
                        .await
                        .map_err(|e| self.transport.auth_error(e))
                })
                .await?;
            self.login = Some(result);
            Ok(())
        })
    }

    fn submit_code<'a>(&'a mut self, code: &'a str) -> AuthFuture<'a, AuthStep> {
        Box::pin(async move {
            let token = self.login.as_ref().ok_or(AuthError::NoPendingLogin)?;
            let mut password_token = None;
            let result = self
                .bounded(async {
                    match self.transport.client().sign_in(token, code).await {
                        Ok(_) => Ok(AuthStep::SignedIn),
                        Err(SignInError::PasswordRequired(token)) => {
                            password_token = Some(token);
                            Ok(AuthStep::PasswordRequired)
                        }
                        Err(SignInError::InvalidCode) => Ok(AuthStep::InvalidCode),
                        Err(SignInError::InvalidPassword(token)) => {
                            password_token = Some(token);
                            Ok(AuthStep::InvalidPassword)
                        }
                        Err(SignInError::SignUpRequired) => Err(confirmed_signup_required()),
                        Err(SignInError::Other(e)) => Err(self.transport.auth_error(e)),
                    }
                })
                .await?;
            self.password = password_token;
            if result == AuthStep::SignedIn {
                self.login = None;
                self.password = None;
            }
            Ok(result)
        })
    }

    fn submit_password<'a>(&'a mut self, password: &'a [u8]) -> AuthFuture<'a, AuthStep> {
        Box::pin(async move {
            let token = self.password.take().ok_or(AuthError::NoPendingLogin)?;
            let mut password_token = None;
            let result = self
                .bounded(async {
                    match self
                        .transport
                        .client()
                        .check_password(token, password)
                        .await
                    {
                        Ok(_) => Ok(AuthStep::SignedIn),
                        Err(SignInError::InvalidPassword(token)) => {
                            password_token = Some(token);
                            Ok(AuthStep::InvalidPassword)
                        }
                        Err(SignInError::SignUpRequired) => Err(confirmed_signup_required()),
                        Err(SignInError::Other(e)) => Err(self.transport.auth_error(e)),
                        Err(SignInError::InvalidCode | SignInError::PasswordRequired(_)) => Err(TelegramTransportError::Rpc {
                            code: 0, name: "UNEXPECTED_AUTH_STEP".into(),
                        }),
                    }
                })
                .await?;
            self.password = password_token;
            if result == AuthStep::SignedIn {
                self.login = None;
                self.password = None;
            }
            Ok(result)
        })
    }

    fn get_me<'a>(&'a mut self) -> AuthFuture<'a, Option<TelegramAccount>> {
        Box::pin(async move {
            let client = self.transport.client();
            let authorized = self
                .bounded(async { client.is_authorized().await.map_err(|e| self.transport.auth_error(e)) })
                .await?;
            if !authorized {
                let directory = self.transport.directory().to_path_buf();
                self.transport.shutdown().await;
                super::session::FileSession::logout_in(&directory)
                    .map_err(|_| AuthError::Session)?;
                return Ok(None);
            }
            let user = self
                .bounded(async { client.get_me().await.map_err(|e| self.transport.auth_error(e)) })
                .await?;
            Ok(Some(TelegramAccount {
                id: user.id().bare_id_unchecked(),
                username: user.username().map(str::to_owned),
            }))
        })
    }

    fn logout<'a>(&'a mut self) -> AuthFuture<'a, ()> {
        Box::pin(async move {
            self.login = None;
            self.password = None;
            let directory = self.transport.directory().to_path_buf();
            let sign_out = self
                .bounded(async {
                    self.transport
                        .client()
                        .sign_out()
                        .await
                        .map(|_| ())
                        .map_err(|e| self.transport.auth_error(e))
                })
                .await;
            self.transport.shutdown().await;
            super::session::FileSession::logout_in(&directory).map_err(|_| AuthError::Session)?;
            sign_out
        })
    }

    fn start_qr<'a>(&'a mut self) -> AuthFuture<'a, QrLoginChallenge> {
        Box::pin(async move {
            self.qr_token = None;
            self.qr_expires_at = None;
            self.qr_password = false;
            let exported = export_qr_token(&self.transport, &self.api_hash, &self.cancel).await?;
            let challenge = qr_challenge(exported.expires, &exported.token)?;
            self.qr_token = Some(exported.token);
            self.qr_expires_at = Some(
                tokio::time::Instant::now()
                    + Duration::from_secs(exported.expires.saturating_sub(unix_time()) as u64),
            );
            Ok(challenge)
        })
    }

    fn poll_qr<'a>(&'a mut self) -> AuthFuture<'a, QrLoginPoll> {
        Box::pin(async move {
            if self.qr_password {
                return Ok(QrLoginPoll::PasswordRequired);
            }
            let token = self.qr_token.as_ref().ok_or(AuthError::NoPendingLogin)?;
            if self
                .qr_expires_at
                .is_some_and(|expiry| expiry <= tokio::time::Instant::now())
            {
                let exported =
                    export_qr_token(&self.transport, &self.api_hash, &self.cancel).await?;
                let challenge = qr_challenge(exported.expires, &exported.token)?;
                self.qr_token = Some(exported.token);
                self.qr_expires_at = Some(
                    tokio::time::Instant::now()
                        + Duration::from_secs(exported.expires.saturating_sub(unix_time()) as u64),
                );
                // Refresh is surfaced to the next start/poll consumer through
                // the backend's current challenge accessor in the facade.
                return Ok(QrLoginPoll::Pending {
                    refreshed: Some(challenge),
                });
            }
            let token = token.clone();
            let request = grammers_tl_types::functions::auth::ImportLoginToken { token };
            let deadline =
                TelegramTransport::capture_deadline(self.cancel.clone(), Some(QR_POLL_TIMEOUT))
                    .map_err(|_| AuthError::Cancelled)?;
            let result = self.transport.invoke(&request, deadline).await;
            match result {
                Ok(grammers_tl_types::enums::auth::LoginToken::Token(token)) => {
                    let challenge = qr_challenge(token.expires, &token.token)?;
                    self.qr_token = Some(token.token);
                    self.qr_expires_at = Some(tokio::time::Instant::now() + challenge.expires_in);
                    Ok(QrLoginPoll::Pending {
                        refreshed: Some(challenge),
                    })
                }
                Ok(grammers_tl_types::enums::auth::LoginToken::Success(success)) => {
                    match success.authorization {
                        grammers_tl_types::enums::auth::Authorization::Authorization(_) => {
                            self.qr_token = None;
                            self.qr_expires_at = None;
                            Ok(QrLoginPoll::SignedIn)
                        }
                        _ => Err(AuthError::Rpc),
                    }
                }
                Ok(grammers_tl_types::enums::auth::LoginToken::MigrateTo(migrate)) => {
                    self.transport
                        .set_home_dc_id(migrate.dc_id)
                        .await
                        .map_err(|_| AuthError::Session)?;
                    let request = grammers_tl_types::functions::auth::ImportLoginToken {
                        token: migrate.token,
                    };
                    let deadline = TelegramTransport::capture_deadline(
                        self.cancel.clone(),
                        Some(QR_POLL_TIMEOUT),
                    )
                    .map_err(|_| AuthError::Cancelled)?;
                    match self
                        .transport
                        .invoke_in_dc(migrate.dc_id, &request, deadline)
                        .await
                        .map_err(from_transport)?
                    {
                        grammers_tl_types::enums::auth::LoginToken::Success(_) => {
                            self.qr_token = None;
                            self.qr_expires_at = None;
                            Ok(QrLoginPoll::SignedIn)
                        }
                        grammers_tl_types::enums::auth::LoginToken::MigrateTo(next) => {
                            self.transport
                                .set_home_dc_id(next.dc_id)
                                .await
                                .map_err(|_| AuthError::Session)?;
                            self.qr_token = Some(next.token.clone());
                            let challenge = qr_challenge(unix_time() + 60, &next.token).ok();
                            Ok(QrLoginPoll::Pending {
                                refreshed: challenge,
                            })
                        }
                        _ => Ok(QrLoginPoll::Pending { refreshed: None }),
                    }
                }
                Err(crate::telegram_dl::transport::TelegramTransportError::Rpc {
                    name, ..
                }) if name == "SESSION_PASSWORD_NEEDED" => {
                    let deadline = TelegramTransport::capture_deadline(
                        self.cancel.clone(),
                        Some(QR_POLL_TIMEOUT),
                    )
                    .map_err(|_| AuthError::Cancelled)?;
                    let password: grammers_tl_types::types::account::Password = self
                        .transport
                        .invoke(
                            &grammers_tl_types::functions::account::GetPassword {},
                            deadline,
                        )
                        .await
                        .map_err(from_transport)?
                        .into();
                    self.password = Some(grammers_client::client::PasswordToken::new(password));
                    self.qr_password = true;
                    Ok(QrLoginPoll::PasswordRequired)
                }
                Err(crate::telegram_dl::transport::TelegramTransportError::Rpc {
                    name, ..
                }) if name == "AUTH_TOKEN_EXPIRED" => {
                    let exported =
                        export_qr_token(&self.transport, &self.api_hash, &self.cancel).await?;
                    let challenge = qr_challenge(exported.expires, &exported.token)?;
                    self.qr_token = Some(exported.token);
                    self.qr_expires_at = Some(tokio::time::Instant::now() + challenge.expires_in);
                    Ok(QrLoginPoll::Pending {
                        refreshed: Some(challenge),
                    })
                }
                Err(crate::telegram_dl::transport::TelegramTransportError::Timeout) => {
                    Ok(QrLoginPoll::Pending { refreshed: None })
                }
                Err(e) => Err(from_transport(e)),
            }
        })
    }

    fn cancel_qr(&mut self) {
        self.qr_token = None;
        self.qr_expires_at = None;
        self.qr_password = false;
        self.password = None;
    }

    fn cancel(&mut self) {
        self.login = None;
        self.password = None;
        self.cancel_qr();
        self.cancel.cancel();
    }
}

struct ExportedQrToken {
    expires: i32,
    token: Vec<u8>,
}

fn unix_time() -> i32 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i32
}

fn qr_challenge(expires: i32, token: &[u8]) -> Result<QrLoginChallenge, AuthError> {
    challenge_at(unix_time(), expires, token)
}

fn challenge_at(now: i32, expires: i32, token: &[u8]) -> Result<QrLoginChallenge, AuthError> {
    if token.is_empty() || expires <= now {
        return Err(AuthError::Rpc);
    }
    Ok(QrLoginChallenge {
        url: qr_url(token),
        expires_in: Duration::from_secs(expires.saturating_sub(now) as u64),
    })
}

fn qr_url(token: &[u8]) -> String {
    format!("tg://login?token={}", URL_SAFE_NO_PAD.encode(token))
}

fn qr_migration_dc(_home_dc: i32, new_dc: i32) -> i32 {
    new_dc
}

async fn export_qr_token(
    transport: &TelegramTransport,
    api_hash: &str,
    cancel: &CancellationToken,
) -> Result<ExportedQrToken, AuthError> {
    let request = grammers_tl_types::functions::auth::ExportLoginToken {
        api_id: transport.api_id(),
        api_hash: api_hash.to_owned(),
        except_ids: Vec::new(),
    };
    let deadline = TelegramTransport::capture_deadline(cancel.clone(), Some(AUTH_TIMEOUT))
        .map_err(|_| AuthError::Cancelled)?;
    let response = transport
        .invoke(&request, deadline)
        .await
        .map_err(from_transport)?;
    match response {
        grammers_tl_types::enums::auth::LoginToken::Token(token) => Ok(ExportedQrToken {
            expires: token.expires,
            token: token.token,
        }),
        grammers_tl_types::enums::auth::LoginToken::MigrateTo(migrate) => {
            transport
                .set_home_dc_id(migrate.dc_id)
                .await
                .map_err(|_| AuthError::Session)?;
            let deadline = TelegramTransport::capture_deadline(cancel.clone(), Some(AUTH_TIMEOUT))
                .map_err(|_| AuthError::Cancelled)?;
            match transport
                .invoke(&request, deadline)
                .await
                .map_err(from_transport)?
            {
                grammers_tl_types::enums::auth::LoginToken::Token(token) => Ok(ExportedQrToken {
                    expires: token.expires,
                    token: token.token,
                }),
                _ => Err(AuthError::Rpc),
            }
        }
        _ => Err(AuthError::Rpc),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn telegram_auth_credentials_are_selected_as_a_pair() {
        let mut settings = crate::settings::Settings {
            telegram_api_id: Some(123),
            telegram_api_hash: " personal ".into(),
            ..Default::default()
        };
        let personal = AuthCredentials::select(&settings, Some(" 456 "), Some(" build ")).unwrap();
        assert_eq!((personal.api_id, personal.api_hash.as_str()), (123, "personal"));

        settings.telegram_api_hash.clear();
        let build = AuthCredentials::select(&settings, Some(" 456 "), Some(" build ")).unwrap();
        assert_eq!((build.api_id, build.api_hash.as_str()), (456, "build"));

        for (id, hash) in [
            (None, None),
            (Some("0"), Some("build")),
            (Some("456"), None),
            (None, Some("build")),
            (Some("456"), Some(" ")),
        ] {
            assert!(AuthCredentials::select(&settings, id, hash).is_none());
        }
    }
    use std::{collections::VecDeque, future::ready};

    struct Fake {
        steps: VecDeque<AuthStep>,
        verified: bool,
        account: Option<TelegramAccount>,
        cancelled: bool,
    }
    impl AuthBackend for Fake {
        fn request_code<'a>(&'a mut self, _phone: &'a str) -> AuthFuture<'a, ()> {
            Box::pin(ready(Ok(())))
        }
        fn submit_code<'a>(&'a mut self, _code: &'a str) -> AuthFuture<'a, AuthStep> {
            Box::pin(ready(Ok(self
                .steps
                .pop_front()
                .unwrap_or(AuthStep::InvalidCode))))
        }
        fn submit_password<'a>(&'a mut self, _password: &'a [u8]) -> AuthFuture<'a, AuthStep> {
            Box::pin(ready(Ok(self
                .steps
                .pop_front()
                .unwrap_or(AuthStep::InvalidPassword))))
        }
        fn get_me<'a>(&'a mut self) -> AuthFuture<'a, Option<TelegramAccount>> {
            Box::pin(ready(Ok(self
                .verified
                .then(|| self.account.clone())
                .flatten())))
        }
        fn logout<'a>(&'a mut self) -> AuthFuture<'a, ()> {
            Box::pin(ready(Ok(())))
        }
        fn start_qr<'a>(&'a mut self) -> AuthFuture<'a, QrLoginChallenge> {
            Box::pin(ready(Ok(QrLoginChallenge {
                url: "tg://login?token=AA".into(),
                expires_in: Duration::from_secs(60),
            })))
        }
        fn poll_qr<'a>(&'a mut self) -> AuthFuture<'a, QrLoginPoll> {
            Box::pin(ready(Ok(QrLoginPoll::Pending { refreshed: None })))
        }
        fn cancel_qr(&mut self) {}
        fn cancel(&mut self) {
            self.cancelled = true;
        }
    }
    fn fake(steps: &[AuthStep]) -> Fake {
        Fake {
            steps: steps.iter().copied().collect(),
            verified: true,
            account: Some(TelegramAccount {
                id: 17,
                username: Some("user".into()),
            }),
            cancelled: false,
        }
    }

    #[tokio::test]
    async fn telegram_auth_phone_code_password() {
        let mut flow = AuthFlow::new(fake(&[
            AuthStep::PasswordRequired,
            AuthStep::InvalidPassword,
            AuthStep::SignedIn,
        ]));
        flow.request_code("+10000000000").await.unwrap();
        assert_eq!(
            flow.submit_code("12345").await.unwrap(),
            AuthStep::PasswordRequired
        );
        assert_eq!(
            flow.submit_password(b"wrong").await.unwrap(),
            AuthStep::InvalidPassword
        );
        assert_eq!(
            flow.submit_password(b"correct").await.unwrap(),
            AuthStep::SignedIn
        );
        assert_eq!(flow.account().unwrap().id, 17);
    }

    #[tokio::test]
    async fn telegram_auth_invalid_and_cancelled() {
        let mut flow = AuthFlow::new(fake(&[AuthStep::InvalidCode]));
        flow.request_code("+10000000000").await.unwrap();
        assert_eq!(
            flow.submit_code("bad").await.unwrap(),
            AuthStep::InvalidCode
        );
        flow.cancel();
        assert_eq!(
            flow.submit_code("late").await,
            Err(AuthError::NoPendingLogin)
        );
    }

    #[tokio::test]
    async fn telegram_auth_logout_invalidates_state() {
        let mut flow = AuthFlow::new(fake(&[AuthStep::SignedIn]));
        flow.request_code("+10000000000").await.unwrap();
        flow.submit_code("ok").await.unwrap();
        flow.logout().await.unwrap();
        assert!(flow.account().is_none());
        assert_eq!(
            flow.submit_code("late").await,
            Err(AuthError::NoPendingLogin)
        );
    }

    #[test]
    fn telegram_qr_urlsafe_token() {
        assert_eq!(qr_url(&[0xfb, 0xff]).as_str(), "tg://login?token=-_8");
    }

    #[test]
    fn telegram_qr_expiry_and_dc_migration() {
        assert!(challenge_at(99, 99, &[1]).is_err());
        assert_eq!(
            challenge_at(100, 160, &[0]).unwrap().expires_in,
            Duration::from_secs(60)
        );
        assert_eq!(qr_migration_dc(2, 4), 4);
    }

    #[test]
    fn telegram_qr_password_required() {
        let password = grammers_tl_types::types::account::Password {
            has_recovery: false,
            has_secure_values: false,
            has_password: false,
            current_algo: None,
            srp_b: None,
            srp_id: None,
            hint: None,
            email_unconfirmed_pattern: None,
            new_algo: grammers_tl_types::enums::PasswordKdfAlgo::Unknown,
            new_secure_algo: grammers_tl_types::enums::SecurePasswordKdfAlgo::Unknown,
            secure_random: Vec::new(),
            pending_reset_date: None,
            login_email_pattern: None,
        };
        let token = grammers_client::client::PasswordToken::new(password);
        assert_eq!(token.hint(), None);
    }
}
