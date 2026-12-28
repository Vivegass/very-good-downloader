//! Экран настроек: пять разделов, общий поиск и переходы к найденным полям.

use super::*;
use vgd::i18n::{tr, UiLang};

#[cfg(test)]
thread_local! {
    static TEST_SEARCH_FOUND: std::cell::RefCell<Vec<(String, String, String, String)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(test)]
pub(crate) fn test_take_search_found() -> Vec<(String, String, String, String)> {
    TEST_SEARCH_FOUND.with(|found| std::mem::take(&mut *found.borrow_mut()))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SettingsTab {
    General,
    Video,
    Music,
    Accounts,
    Appearance,
}

impl SettingsTab {
    const ALL: [Self; 5] = [
        Self::General,
        Self::Video,
        Self::Music,
        Self::Accounts,
        Self::Appearance,
    ];

    /// Стабильный ключ группы поиска и переходов (не зависит от языка интерфейса).
    fn label(self) -> &'static str {
        match self {
            Self::General => "общие",
            Self::Video => "видео",
            Self::Music => "музыка и источники",
            Self::Accounts => "аккаунты и доступ",
            Self::Appearance => "вид и обновления",
        }
    }

    /// Подпись чипа в интерфейсе — на текущем языке.
    fn display(self) -> &'static str {
        match self {
            Self::General => tr("общие", "general"),
            Self::Video => tr("видео", "video"),
            Self::Music => tr("музыка и источники", "music & sources"),
            Self::Accounts => tr("аккаунты и доступ", "accounts & access"),
            Self::Appearance => tr("вид и обновления", "appearance & updates"),
        }
    }

    fn from_group(group: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|tab| group.starts_with(tab.label()))
            .unwrap_or(Self::General)
    }
}

#[derive(Default)]
pub(crate) struct SettingsUi {
    mcp: Option<vgd::mcp::Policy>,
    active: Option<SettingsTab>,
    lists_open: bool,
    slsk_edit: bool,
    extension_jump_pending: bool,
    /// QR пары с телефоном: (URI `vgd://pair?d=…` для QR, когда создан — ctx.time)
    lan_qr: Option<LanPairingQr>,
    lan_qr_pending: Option<std::sync::mpsc::Receiver<LanPairingQr>>,
    telegram: TelegramUi,
}

struct LanPairingQr {
    ips: Vec<String>,
    uri: String,
    created: std::time::Instant,
    texture: Option<egui::TextureHandle>,
}

impl LanPairingQr {
    fn show(&mut self, ui: &mut egui::Ui, side: f32) {
        if self.texture.is_none() {
            self.texture = qr_texture(ui.ctx(), "phone-bridge-qr", &self.uri);
        }
        if let Some(texture) = &self.texture {
            ui.image((texture.id(), Vec2::splat(side)));
        }
    }
}

#[derive(Default)]
struct TelegramUi {
    phone: String,
    code: String,
    password: String,
    api_id: String,
    channels: String,
    initialized: bool,
    login_open: bool,
    auth_active: bool,
    local_session: bool,
    credentials_open: bool,
    phase: TelegramPhase,
    status: String,
    account: Option<String>,
    archive_connected: bool,
    bot_configured: bool,
    qr: Option<(String, std::time::Instant)>,
    qr_texture: Option<egui::TextureHandle>,
    qr_updates: Option<TelegramQrUpdates>,
    receiver: Option<std::sync::mpsc::Receiver<TelegramResult>>,
    busy_label: Option<&'static str>,
}

struct TelegramQrUpdates {
    _watch: vgd::telegram_dl::TelegramQrWatch,
    receiver: std::sync::mpsc::Receiver<TelegramResult>,
}

#[derive(Default, PartialEq, Eq)]
enum TelegramPhase {
    #[default]
    Phone,
    Code,
    Password,
    SignedIn,
}

enum TelegramResult {
    CodeSent,
    Auth(vgd::telegram_dl::TelegramAuthState),
    Qr(vgd::telegram_dl::TelegramQrChallenge, TelegramQrUpdates),
    Poll(vgd::telegram_dl::TelegramQrPoll),
    Status(vgd::telegram_dl::TelegramAccountStatus),
    Archive(bool),
    Bot(vgd::telegram_dl::TelegramBotFlacSetup),
    Message(&'static str, &'static str),
    LoggedOut,
    Error(vgd::telegram_dl::TelegramError),
}

impl TelegramUi {
    fn start(&mut self, ctx: &egui::Context, job: impl FnOnce(&vgd::telegram_dl::TelegramFacade) -> TelegramResult + Send + 'static) {
        let (tx, rx) = std::sync::mpsc::channel();
        self.receiver = Some(rx);
        self.busy_label = Some(tr("операция telegram… подождите", "working with telegram… please wait"));
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = match vgd::telegram_dl::TelegramFacade::new_in(&vgd::accounts::telegram_dir()) {
                Ok(facade) => job(&facade),
                Err(error) => TelegramResult::Error(error),
            };
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }

    fn poll(&mut self, ctx: &egui::Context) {
        let response = self.receiver.as_ref().map(|rx| rx.try_recv());
        let result = match response {
            Some(Ok(result)) => {
                self.receiver = None;
                self.busy_label = None;
                Some(result)
            }
            Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => {
                self.receiver = None;
                self.busy_label = None;
                Some(TelegramResult::Error(vgd::telegram_dl::TelegramError::Unavailable))
            }
            _ => self.qr_updates.as_ref().and_then(|updates| updates.receiver.try_recv().ok()),
        };
        if let Some(result) = result {
            let was_signed_in = self.phase == TelegramPhase::SignedIn;
            match result {
                TelegramResult::CodeSent => { self.phase = TelegramPhase::Code; self.status = tr("код отправлен", "code sent").into(); }
                TelegramResult::Auth(state) => self.auth(state),
                TelegramResult::Qr(qr, updates) => {
                    self.set_qr(qr);
                    self.qr_updates = Some(updates);
                }
                TelegramResult::Poll(poll) => match poll {
                    vgd::telegram_dl::TelegramQrPoll::Pending { refreshed } => {
                        if let Some(qr) = refreshed { self.set_qr(qr); }
                    }
                    vgd::telegram_dl::TelegramQrPoll::PasswordRequired => self.auth(vgd::telegram_dl::TelegramAuthState::PasswordRequired),
                    vgd::telegram_dl::TelegramQrPoll::SignedIn => self.auth(vgd::telegram_dl::TelegramAuthState::SignedIn),
                },
                TelegramResult::Status(status) => {
                    self.account = status.account_name;
                    self.archive_connected = status.archive_connected;
                    self.bot_configured = status.bot_flac_configured;
                    self.phase = if status.authorized { TelegramPhase::SignedIn } else { TelegramPhase::Phone };
                    self.status.clear();
                }
                TelegramResult::Archive(connected) => {
                    self.archive_connected = connected;
                    self.status.clear();
                }
                TelegramResult::Bot(result) => {
                    use vgd::telegram_dl::TelegramBotFlacSetup::*;
                    self.bot_configured = matches!(result, Configured | AlreadyConfigured);
                    self.status = match result {
                        Configured | AlreadyConfigured => "",
                        NeedsStart => tr("откройте бота и нажмите start", "open the bot and press start"),
                        UserActionRequired => tr("завершите настройку в боте", "finish setup in the bot"),
                        Unconfirmed => tr("настройка не подтверждена", "setup not confirmed"),
                    }.into();
                }
                TelegramResult::Message(ru, en) => self.status = tr(ru, en).into(),
                TelegramResult::LoggedOut => {
                    self.phase = TelegramPhase::Phone;
                    self.account = None;
                    self.archive_connected = false;
                    self.bot_configured = false;
                    self.local_session = false;
                    self.login_open = false;
                    self.auth_active = false;
                    self.stop_qr();
                    self.status = tr("выход на устройстве выполнен. запрос на сервер не отправлялся", "signed out locally. server logout was not requested").into();
                }
                TelegramResult::Error(error) => {
                    self.status = error.to_string().to_lowercase();
                    self.stop_qr();
                    if error == vgd::telegram_dl::TelegramError::Configuration {
                        self.phase = TelegramPhase::Phone;
                        self.credentials_open = true;
                    }
                    self.auth_active = self.phase != TelegramPhase::Phone;
                }
            }
            if !was_signed_in && self.phase == TelegramPhase::SignedIn && self.account.is_none() && !self.status.is_empty() {
                self.start(ctx, Self::check_status);
            }
        }
        if let Some((_, expiry)) = &self.qr {
            let remaining = expiry.saturating_duration_since(std::time::Instant::now());
            if remaining.is_zero() {
                self.qr = None;
                self.qr_texture = None;
            } else {
                ctx.request_repaint_after(remaining);
            }
        }
    }

    fn set_qr(&mut self, qr: vgd::telegram_dl::TelegramQrChallenge) {
        if self.qr.as_ref().is_none_or(|(url, _)| url != &qr.url) {
            self.qr_texture = None;
        }
        self.qr = Some((qr.url, std::time::Instant::now() + std::time::Duration::from_secs(qr.expires_in_seconds)));
    }

    fn stop_qr(&mut self) {
        self.qr_updates = None;
        self.qr = None;
        self.qr_texture = None;
    }

    fn show_qr(&mut self, ui: &mut egui::Ui, side: f32) {
        if self.qr_texture.is_none() {
            self.qr_texture = self.qr.as_ref()
                .and_then(|(url, _)| qr_texture(ui.ctx(), "telegram-login-qr", url));
        }
        if let Some(texture) = &self.qr_texture {
            ui.image((texture.id(), Vec2::splat(side)));
        } else {
            ui.allocate_exact_size(Vec2::splat(side), Sense::hover());
        }
    }

    fn start_qr(&mut self, ctx: &egui::Context) {
        self.auth_active = true;
        self.credentials_open = false;
        self.status.clear();
        let repaint = ctx.clone();
        self.start(ctx, move |f| match f.cancel_qr().and_then(|_| f.start_qr()) {
            Ok(qr) => {
                let (tx, receiver) = std::sync::mpsc::channel();
                let watch = f.watch_qr(move |result| {
                    let event = match result {
                        Ok(poll) => TelegramResult::Poll(poll),
                        Err(error) => TelegramResult::Error(error),
                    };
                    if tx.send(event).is_ok() { repaint.request_repaint(); }
                });
                TelegramResult::Qr(qr, TelegramQrUpdates { _watch: watch, receiver })
            }
            Err(error) => TelegramResult::Error(error),
        });
    }

    fn check_status(f: &vgd::telegram_dl::TelegramFacade) -> TelegramResult {
        match f.status() {
            Ok(status) => TelegramResult::Status(status),
            Err(error) => TelegramResult::Error(error),
        }
    }

    fn auth(&mut self, state: vgd::telegram_dl::TelegramAuthState) {
        self.stop_qr();
        self.phase = match state {
            vgd::telegram_dl::TelegramAuthState::Pending => TelegramPhase::Code,
            vgd::telegram_dl::TelegramAuthState::PasswordRequired => TelegramPhase::Password,
            vgd::telegram_dl::TelegramAuthState::SignedIn => TelegramPhase::SignedIn,
        };
        self.status = if self.phase == TelegramPhase::SignedIn { tr("вход выполнен", "signed in") } else { "" }.into();
        if self.phase == TelegramPhase::SignedIn {
            self.auth_active = false;
            self.login_open = false;
            self.phone.clear();
            self.code.clear();
            self.password.clear();
        }
    }

    fn cancel(&mut self, ctx: &egui::Context) {
        self.receiver = None;
        self.stop_qr();
        self.code.clear();
        self.password.clear();
        self.phase = TelegramPhase::Phone;
        self.auth_active = false;
        self.login_open = false;
        self.start(ctx, |f| match f.cancel_qr() {
            Ok(()) => TelegramResult::Message("вход отменён", "sign-in cancelled"),
            Err(e) => TelegramResult::Error(e),
        });
    }
}

impl SettingsUi {
    pub(crate) fn new(extension: bool) -> Self {
        Self {
            active: Some(if extension {
                SettingsTab::Appearance
            } else {
                SettingsTab::General
            }),
            extension_jump_pending: extension,
            ..Self::default()
        }
    }

    fn active(&self) -> SettingsTab {
        self.active.unwrap_or(SettingsTab::General)
    }
}

fn set_group(tab: SettingsTab, section: &str) {
    SET_GROUP.with(|g| *g.borrow_mut() = format!("{} / {section}", tab.label()));
}

fn section(ui: &mut egui::Ui, tab: SettingsTab, title: &str) {
    set_group(tab, title);
    ui.add_space(ui_kit::Spacing::current().md);
    ui.horizontal(|ui| {
        // На узком окне декор уступает заголовку, не сдвигая элементы управления.
        if ui.available_width() >= dens(360.0) {
            ui_kit::paint_header_mascot(ui, egui::Vec2::splat(dens(20.0)));
        }
        ui.label(ui_kit::text(title, ui_kit::TextRole::SectionHeader));
    });
    ui.add_space(ui_kit::Spacing::current().xs);
}

fn setting_group(
    ui: &mut egui::Ui,
    tab: SettingsTab,
    id: &str,
    title: &str,
    add: impl FnOnce(&mut egui::Ui),
) {
    if let Some(frame) = ui_kit::SectionFrame::load(id) {
        set_group(tab, title);
        frame.show(ui, title, add);
    } else {
        section(ui, tab, title);
        ui_kit::SettingCard::show(ui, add);
    }
}

/// Секция с действием справа в той же строке: заголовок и кнопка — на одной
/// горизонтальной линии фиксированной высоты `dens(26)` (24..28 px по контракту).
/// Никакого `with_layout` на всю оставшуюся высоту: egui отдал бы ребёнку
/// весь остаток вертикали, и карточка под шапкой уезжала бы за нижний край.
/// Группа поиска задаётся тем же `set_group`, что и у `section`.
fn section_action(
    ui: &mut egui::Ui,
    tab: SettingsTab,
    title: &str,
    action: impl FnOnce(&mut egui::Ui),
) {
    set_group(tab, title);
    ui.add_space(ui_kit::Spacing::current().md);
    ui.allocate_ui_with_layout(
        Vec2::new(ui.available_width(), dens(26.0)),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.label(ui_kit::text(title, ui_kit::TextRole::SectionHeader));
            ui.with_layout(Layout::right_to_left(Align::Center), action);
        },
    );
    ui.add_space(ui_kit::Spacing::current().xs);
}

fn paint_jump(ui: &mut egui::Ui, group: &str, label: &str, rect: egui::Rect) {
    let now = ui.input(|i| i.time);
    let hit = SET_JUMP.with(|j| {
        let mut j = j.borrow_mut();
        match j.as_mut() {
            Some((g, l, at, scrolled)) if *g == group && l == label => {
                let first = !*scrolled;
                *scrolled = true;
                let left = 2.2 - (now - *at);
                if left <= 0.0 {
                    *j = None;
                    None
                } else {
                    Some((first, left))
                }
            }
            _ => None,
        }
    });
    if let Some((first, left)) = hit {
        let rect = rect.expand2(Vec2::new(6.0, 1.0));
        if first {
            ui.scroll_to_rect(rect, Some(Align::Center));
        }
        let alpha = (left.min(1.0) * 0.55) as f32;
        ui.painter().rect_stroke(
            rect,
            rad(8),
            Stroke::new(1.5, pal().text.gamma_multiply(alpha.max(0.15))),
            StrokeKind::Outside,
        );
        ui.ctx().request_repaint();
    }
}

pub(crate) fn indexed_row<'a>(
    ui: &mut egui::Ui,
    label: &'a str,
    tip: &'a str,
    badge: Option<ui_kit::StatusBadge<'a>>,
    add: impl FnOnce(&mut egui::Ui),
) {
    indexed_row_inner(ui, label, tip, None, badge, "", add);
}

fn indexed_row_with_keywords<'a>(
    ui: &mut egui::Ui,
    label: &'a str,
    tip: &'a str,
    keywords: &'a str,
    add: impl FnOnce(&mut egui::Ui),
) {
    indexed_row_inner(ui, label, tip, None, None, keywords, add);
}

fn indexed_caption_row<'a>(
    ui: &mut egui::Ui,
    label: &'a str,
    tip: &'a str,
    caption: &'a str,
    add: impl FnOnce(&mut egui::Ui),
) {
    indexed_row_inner(ui, label, tip, Some(caption), None, "", add);
}

fn indexed_row_inner<'a>(
    ui: &mut egui::Ui,
    label: &'a str,
    tip: &'a str,
    caption: Option<&'a str>,
    badge: Option<ui_kit::StatusBadge<'a>>,
    keywords: &'a str,
    add: impl FnOnce(&mut egui::Ui),
) {
    let group = SET_GROUP.with(|g| g.borrow().clone());
    SET_INDEX.with(|index| {
        if let Some(rows) = index.borrow_mut().as_mut() {
            rows.push((
                group.clone(),
                label.to_string(),
                tip.to_string(),
                keywords.to_string(),
            ));
        }
    });
    let mut row = ui_kit::SettingRow::new(label);
    if let Some(caption) = caption {
        row = row.caption(caption);
    }
    if !tip.is_empty() {
        row = row.help(tip);
    }
    if let Some(badge) = badge {
        row = row.badge(badge);
    }
    let response = row.show(ui, add);
    paint_jump(ui, &group, label, response.response.rect);
}

fn small_button(label: &str) -> ui_kit::Button<'_> {
    ui_kit::Button::new(label).size(ui_kit::ButtonSize::Small)
}

fn account_badge(logged: bool, waiting: bool, extension: bool) -> ui_kit::StatusBadge<'static> {
    if logged {
        ui_kit::StatusBadge::new(ui_kit::StatusKind::Ok, tr("вход выполнен", "signed in"))
    } else if waiting {
        ui_kit::StatusBadge::new(ui_kit::StatusKind::Warn, tr("жду браузер…", "waiting…"))
    } else if !extension {
        ui_kit::StatusBadge::new(ui_kit::StatusKind::Warn, tr("нужно расширение", "extension needed"))
    } else {
        ui_kit::StatusBadge::new(ui_kit::StatusKind::Neutral, tr("нет входа", "signed out"))
    }
}

impl App {
    fn ui_telegram(&mut self, ui: &mut egui::Ui) {
        telegram_settings(ui, &mut self.s, &mut self.settings_ui.telegram);
    }

    pub(crate) fn open_account_source(&mut self, source: &str) {
        let label = match source {
            "vk" => "vk",
            "yandex" => tr("яндекс музыка", "yandex music"),
            "ytmusic" => tr("youtube и youtube music", "youtube and youtube music"),
            "soundcloud" => "soundcloud",
            "bandcamp" => "bandcamp",
            "zvuk" => tr("звук (токен)", "zvuk (token)"),
            "netease" => "netease (music_u)",
            // быстрый переход из шпаргалки (music_guide::GoAccounts)
            "khinsider" => "khinsider (cloudflare)",
            "telegram" => "telegram",
            "trackers" => "torznab url",
            _ => "soulseek",
        };
        self.settings_ui.active = Some(SettingsTab::Accounts);
        let now = self.ctx.input(|i| i.time);
        SET_JUMP.with(|jump| {
            *jump.borrow_mut() = Some((
                format!("{} / {}", SettingsTab::Accounts.label(), tr("вход в сервисы", "sign-in")),
                label.into(),
                now,
                false,
            ));
        });
    }

    pub(crate) fn ui_settings(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let before = self.s.clone();
        if std::mem::take(&mut self.settings_ui.extension_jump_pending) {
            self.set_search.clear();
            self.settings_ui.active = Some(SettingsTab::Appearance);
            let now = ctx.input(|i| i.time);
            SET_JUMP.with(|jump| {
                *jump.borrow_mut() = Some((
                    format!("{} / {}", SettingsTab::Appearance.label(), tr("интеграции", "integrations")),
                    tr("расширение браузера", "browser extension").into(),
                    now,
                    false,
                ));
            });
        }
        let query = self.set_search.trim().to_lowercase();
        let found = if query.is_empty() {
            Vec::new()
        } else {
            SET_INDEX.with(|index| *index.borrow_mut() = Some(Vec::new()));
            SET_FORCE_OPEN.with(|force| force.set(true));
            egui::Area::new(egui::Id::unique("settings-index"))
                .fixed_pos(egui::pos2(-30000.0, -30000.0))
                .interactable(false)
                .show(&ctx, |ui| {
                    ui.set_invisible();
                    ui.set_width(700.0);
                    self.settings_body(ui, &ctx, None);
                });
            SET_FORCE_OPEN.with(|force| force.set(false));
            let all = SET_INDEX
                .with(|index| index.borrow_mut().take())
                .unwrap_or_default();
            let words: Vec<&str> = query.split_whitespace().collect();
            let mut seen = std::collections::HashSet::new();
            all.into_iter()
                .filter(|(group, label, tip, keywords)| {
                    let hay = format!("{group} {label} {tip} {keywords}")
                        .to_lowercase()
                        .replace('ё', "е");
                    words
                        .iter()
                        .all(|word| hay.contains(&word.replace('ё', "е")))
                })
                .filter(|(group, label, _, _)| seen.insert((group.clone(), label.clone())))
                .collect::<Vec<_>>()
        };
        #[cfg(test)]
        TEST_SEARCH_FOUND.with(|hits| {
            *hits.borrow_mut() = found
                .iter()
                .map(|(group, label, tip, keywords)| {
                    (group.clone(), label.clone(), tip.clone(), keywords.clone())
                })
                .collect();
        });

        egui::ScrollArea::vertical()
            .id_salt("settings")
            .auto_shrink([false, false])
            .show_auto(ui, |ui| {
                centered(ui, |ui| {
                    ui.add_space(ui_kit::Spacing::current().xl);
                    ui_kit::PageHeader::new(tr("настройки", "settings")).show(ui, |_| {});
                    ui.add_space(ui_kit::Spacing::current().lg);
                    ui_kit::SearchBar::new(
                        egui::Id::unique("settings-search"),
                        &mut self.set_search,
                        tr("поиск по настройкам…", "search settings…"),
                    )
                    .show(ui);
                    if query.is_empty() {
                        ui.add_space(ui_kit::Spacing::current().sm);
                        let active = self.settings_ui.active();
                        let mut chips = [
                            (SettingsTab::General.display(), active == SettingsTab::General),
                            (SettingsTab::Video.display(), active == SettingsTab::Video),
                            (SettingsTab::Music.display(), active == SettingsTab::Music),
                            (SettingsTab::Accounts.display(), active == SettingsTab::Accounts),
                            (
                                SettingsTab::Appearance.display(),
                                active == SettingsTab::Appearance,
                            ),
                        ];
                        if let Some(index) = ui_kit::FilterChips::show(ui, &mut chips) {
                            self.settings_ui.active = Some(SettingsTab::ALL[index]);
                        }
                        self.settings_body(ui, &ctx, Some(self.settings_ui.active()));
                    } else {
                        ui.add_space(ui_kit::Spacing::current().sm);
                        if found.is_empty() {
                            hint(
                                ui,
                                tr(
                                    tr("ничего не нашлось — попробуйте другое слово", "no matches — try a different term"),
                                    "nothing found — try another word",
                                ),
                            );
                        } else {
                            let mut go = None;
                            ui_kit::SettingCard::show(ui, |ui| {
                                let mut last_group = String::new();
                                for (group, label, tip, _) in &found {
                                    if *group != last_group {
                                        if !last_group.is_empty() {
                                            ui_kit::SettingCard::divider(ui);
                                        }
                                        ui.label(ui_kit::text(
                                            group,
                                            ui_kit::TextRole::SectionHeader,
                                        ));
                                        last_group = group.clone();
                                    }
                                    let response = ui
                                        .scope(|ui| {
                                            ui.set_width(ui.available_width());
                                            ui.add_space(6.0);
                                            ui.label(ui_kit::text(label, ui_kit::TextRole::Body));
                                            if !tip.is_empty() {
                                                let short: String = tip.chars().take(160).collect();
                                                ui.add(
                                                    egui::Label::new(ui_kit::caption(
                                                        short,
                                                        ui_kit::CaptionTone::Muted,
                                                    ))
                                                    .wrap(),
                                                );
                                            }
                                            ui.add_space(6.0);
                                        })
                                        .response;
                                    let response = ui
                                        .interact(
                                            response.rect,
                                            egui::Id::unique(("set-hit", group, label)),
                                            Sense::click(),
                                        )
                                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                                    if response.hovered() {
                                        ui.painter().rect_filled(
                                            response.rect,
                                            rad(6),
                                            pal().text.gamma_multiply(0.05),
                                        );
                                    }
                                    if response.clicked() {
                                        go = Some((group.clone(), label.clone()));
                                    }
                                }
                            });
                            if let Some((group, label)) = go {
                                self.set_search.clear();
                                self.settings_ui.active = Some(SettingsTab::from_group(&group));
                                if group.contains(tr("витрины только со списками треков", "tracklist-only services")) {
                                    self.settings_ui.lists_open = true;
                                }
                                let now = ctx.input(|i| i.time);
                                SET_JUMP.with(|jump| {
                                    *jump.borrow_mut() = Some((group, label, now, false));
                                });
                            }
                        }
                    }
                    if !self.status.is_empty() && self.side_task {
                        hint(ui, &self.status);
                    }
                    ui.add_space(14.0);
                    ui.label(
                        RichText::new(format!(
                            "{APP_NAME} {APP_VERSION} · yt-dlp + ffmpeg · {}",
                            tr(
                                "настройки сохраняются сразу",
                                "settings are saved immediately"
                            )
                        ))
                        .size(10.5)
                        .color(pal().faint),
                    );
                });
            });
        if !same(&before, &self.s) {
            self.save_settings();
        }
    }

    fn settings_body(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, only: Option<SettingsTab>) {
        for tab in SettingsTab::ALL {
            if only.is_some_and(|selected| selected != tab) {
                continue;
            }
            match tab {
                SettingsTab::General => self.ui_settings_general(ui, ctx),
                SettingsTab::Video => self.ui_settings_video(ui),
                SettingsTab::Music => self.ui_settings_music(ui, ctx),
                SettingsTab::Accounts => self.ui_settings_accounts(ui),
                SettingsTab::Appearance => self.ui_settings_appearance(ui, ctx),
            }
        }
        SET_GROUP.with(|group| group.borrow_mut().clear());
    }

    fn ui_settings_general(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        setting_group(ui, SettingsTab::General, "saving", tr("сохранение", "saving"), |ui| {
            let out_dir = self.s.out_dir.clone();
            indexed_caption_row(
                ui,
                tr("папка загрузок", "download folder"),
                tr("куда сохраняются новые загрузки", "where new downloads are saved"),
                &out_dir,
                |ui| {
                    if small_button(tr("открыть", "open")).show(ui).clicked() {
                        let _ = std::fs::create_dir_all(&self.s.out_dir);
                        open_path(Path::new(&self.s.out_dir));
                    }
                    if small_button(tr("выбрать", "choose")).show(ui).clicked() {
                        self.pick_out_dir();
                    }
                },
            );
            ui_kit::SettingCard::divider(ui);
            indexed_row(
                ui,
                tr("раскладывать по папкам категория / канал", "sort into folders by category / channel"),
                tr("категория выбирается по ключевым словам, тегам, каналу и плейлисту", "categories are based on keywords, tags, channel and playlist"),
                None,
                |ui| {
                    ui_kit::Switch::show(ui, &mut self.s.sort);
                },
            );
            ui_kit::SettingCard::divider(ui);
            indexed_row(
                ui,
                tr("категории и уже скачанное", "categories and existing downloads"),
                tr("настройте категории или разложите уже скачанные файлы после предпросмотра плана", "edit categories or preview the plan before organizing existing downloads"),
                None,
                |ui| {
                    if small_button(tr("разложить…", "organize…"))
                        .enabled(!self.side_task)
                        .show(ui)
                        .clicked()
                    {
                        self.sort_existing(ctx);
                    }
                    if small_button(tr("категории…", "categories…")).show(ui).clicked() {
                        self.open_topics();
                    }
                },
            );
            ui_kit::SettingCard::divider(ui);
            indexed_row(
                ui,
                tr("плейлисты и каналы целиком", "download full playlists and channels"),
                tr("выключено — из ссылки с плейлистом берётся только само видео", "when off — a playlist link with a video downloads only that video"),
                None,
                |ui| {
                    ui_kit::Switch::show(ui, &mut self.s.playlist);
                },
            );
            ui_kit::SettingCard::divider(ui);
            indexed_row(
                ui,
                tr("файл «откуда скачано»", "«download sources» report"),
                tr("рядом появляется «_откуда скачано.txt» с именем файла, сайтом и исходной ссылкой", "saves «_откуда скачано.txt» alongside downloads with the filename, site and original link"),
                None,
                |ui| {
                    ui_kit::Switch::show(ui, &mut self.s.source_log);
                },
            );
        });

        setting_group(ui, SettingsTab::General, "presets", tr("пресеты", "presets"), |ui| {
            let mut remove = None;
            let mut update = None;
            for (index, preset) in self.s.presets.iter().enumerate() {
                if index > 0 {
                    ui_kit::SettingCard::divider(ui);
                }
                let label = preset.name.to_lowercase();
                let summary = preset_summary(&preset.values);
                indexed_row(ui, &label, &summary, None, |ui| {
                    if small_button(tr("удалить", "delete")).show(ui).clicked() {
                        remove = Some(index);
                    }
                    if small_button(tr("взять текущие", "use current")).show(ui).clicked() {
                        update = Some(index);
                    }
                });
            }
            if let Some(index) = update {
                self.s.presets[index].values = self.s.preset_values();
            }
            if let Some(index) = remove {
                self.s.presets.remove(index);
            }
            if !self.s.presets.is_empty() {
                ui_kit::SettingCard::divider(ui);
            }
            indexed_row(
                ui,
                tr("сохранить текущие как пресет", "save current settings as a preset"),
                tr("пресет можно выбрать в параметрах на главной или у отдельной ссылки в очереди", "pick a preset in the main screen options or for an individual link in the queue"),
                None,
                |ui| {
                    let name = self.preset_new.trim().to_string();
                    if small_button(tr("сохранить", "save"))
                        .enabled(!name.is_empty())
                        .show(ui)
                        .clicked()
                        && !name.is_empty()
                    {
                        let values = self.s.preset_values();
                        match self
                            .s
                            .presets
                            .iter_mut()
                            .find(|preset| preset.name.eq_ignore_ascii_case(&name))
                        {
                            Some(preset) => preset.values = values,
                            None => self.s.presets.push(vgd::settings::Preset { name, values }),
                        }
                        self.preset_new.clear();
                    }
                    ui_kit::CompactInput::new(
                        egui::Id::unique("preset-new-name"),
                        &mut self.preset_new,
                        tr("название", "name"),
                    )
                    .width(150.0)
                    .show(ui);
                },
            );
        });

        setting_group(ui, SettingsTab::General, "system", tr("окно и система", "window and system"), |ui| {
            indexed_row(
                ui,
                tr("предлагать скачать скопированную ссылку", "offer to download copied links"),
                tr("на главной появится предложение скачать новую ссылку из буфера обмена", "the main screen offers to download new links from the clipboard"),
                None,
                |ui| {
                    ui_kit::Switch::show(ui, &mut self.s.clipboard_watch);
                },
            );
            ui_kit::SettingCard::divider(ui);
            indexed_row(
                ui,
                tr("уведомление, когда скачалось", "when a download finishes, send a notification"),
                tr("уведомление windows; щелчок открывает папку с файлом", "windows notification; click to open the file's folder"),
                None,
                |ui| {
                    ui_kit::Switch::show(ui, &mut self.s.notify_done);
                },
            );
            ui_kit::SettingCard::divider(ui);
            indexed_row(
                ui,
                tr("закрывать в трей", "close to tray"),
                tr("крестик прячет окно к часам, а загрузки и приём ссылок продолжаются", "closing the window hides it in the system tray, downloads and incoming links keep working"),
                None,
                |ui| {
                    ui_kit::Switch::show(ui, &mut self.s.tray);
                },
            );
            ui_kit::SettingCard::divider(ui);
            indexed_row(
                ui,
                tr("запускать при входе в windows", "start at windows sign-in"),
                tr("программа стартует в трее без открытия окна", "starts in the tray without opening the window"),
                None,
                |ui| {
                    if ui_kit::Switch::show(ui, &mut self.autostart) {
                        if let Ok(exe) = std::env::current_exe() {
                            vgd::appinfo::set_autostart(self.autostart, &exe);
                        }
                    }
                },
            );
        });
    }

    fn ui_settings_video(&mut self, ui: &mut egui::Ui) {
        let force = SET_FORCE_OPEN.with(|force| force.get());
        setting_group(ui, SettingsTab::Video, "video_quality", tr("качество и монтаж", "quality and editing"), |ui| {
            indexed_row(
                ui,
                tr("качество", "quality"),
                tr("по меньшей стороне кадра; если нужного разрешения нет, берётся ближайшее ниже", "based on the shorter side of the frame; if that resolution isn't available, use the next lower one"),
                None,
                |ui| {
                    let options: Vec<(u32, String)> = vgd::settings::HEIGHTS
                        .iter()
                        .map(|height| (*height, height_short(*height).to_string()))
                        .collect();
                    ui_kit::SegmentedControl::show(ui, &mut self.s.max_height, &options);
                },
            );
            ui_kit::SettingCard::divider(ui);
            indexed_row(
                ui,
                tr("макс. fps", "max. FPS"),
                tr("если нужной частоты нет, видео пересчитывается в h.264 mp4", "if the requested frame rate isn't available, re-encode as h.264 MP4"),
                None,
                |ui| {
                    let options: Vec<(u32, String)> = vgd::settings::FPS_LIMITS
                        .iter()
                        .map(|fps| {
                            (
                                *fps,
                                if *fps == 0 {
                                    tr("нет", "none").into()
                                } else {
                                    fps.to_string()
                                },
                            )
                        })
                        .collect();
                    ui_kit::SegmentedControl::show(ui, &mut self.s.max_fps, &options);
                },
            );
            ui_kit::SettingCard::divider(ui);
            indexed_row(
                ui,
                tr("копия для монтажа", "editing copy"),
                tr("рядом с оригиналом создаётся h.264 mp4 или prores mov; hdr переводится в sdr", "create an h.264 MP4 or prores MOV alongside the original; convert HDR to SDR"),
                None,
                |ui| {
                    let options = vec![
                        ("none".to_string(), tr("нет", "off").into()),
                        ("h264".to_string(), "h.264".into()),
                        ("prores".to_string(), "prores".into()),
                    ];
                    ui_kit::SegmentedControl::show(ui, &mut self.s.edit, &options);
                },
            );
            if self.s.edit != "none" || force {
                ui_kit::SettingCard::divider(ui);
                indexed_row(
                    ui,
                    tr("вместо оригинала", "replace original"),
                    tr("сохранить только выбранную монтажную версию без исходного mkv", "keep only the editing copy and discard the original MKV"),
                    None,
                    |ui| {
                        ui_kit::Switch::show(ui, &mut self.s.edit_replace);
                    },
                );
            }
            ui_kit::SettingCard::divider(ui);
            indexed_row(
                ui,
                tr("обложка .jpg", ".jpg thumbnail"),
                tr("сохранить картинку-обложку рядом с видео", "save the thumbnail alongside the video"),
                None,
                |ui| {
                    ui_kit::Switch::show(ui, &mut self.s.thumbnail);
                },
            );
            ui_kit::SettingCard::divider(ui);
            indexed_row(
                ui,
                tr("субтитры", "subtitles"),
                tr("языки через запятую; автосубтитры берутся только на языке оригинала", "comma-separated languages; auto-generated subtitles are only available in the original language"),
                None,
                |ui| {
                    if self.s.subs || force {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.s.sub_langs)
                                .desired_width(70.0)
                                .align(Align2::CENTER_CENTER),
                        );
                    }
                    ui_kit::Switch::show(ui, &mut self.s.subs);
                },
            );
            if self.s.subs || force {
                ui_kit::SettingCard::divider(ui);
                indexed_row(
                    ui,
                    tr("автосубтитры (язык оригинала)", "auto subtitles (original language)"),
                    tr("сохранять автоматические субтитры языка оригинала", "save auto-generated subtitles in the original language"),
                    None,
                    |ui| {
                        ui_kit::Switch::show(ui, &mut self.s.auto_subs);
                    },
                );
            }
            ui_kit::SettingCard::divider(ui);
            indexed_row(
                ui,
                tr("вырезать рекламу (sponsorblock)", "remove sponsor segments (sponsorblock)"),
                tr("вырезать спонсорские вставки и саморекламу по базе sponsorblock для youtube", "remove sponsorships and self-promotion using sponsorblock's youtube database"),
                None,
                |ui| {
                    ui_kit::Switch::show(ui, &mut self.s.sponsorblock);
                },
            );
            ui_kit::SettingCard::divider(ui);
            indexed_row(
                ui,
                tr("разбить по главам", "split by chapter"),
                tr("сохранить каждую главу отдельным файлом в папке рядом с видео", "save each chapter as a separate file in a folder next to the video"),
                None,
                |ui| {
                    ui_kit::Switch::show(ui, &mut self.s.split_chapters);
                },
            );
        });
    }

    fn ui_settings_music(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let force = SET_FORCE_OPEN.with(|force| force.get());
        setting_group(ui, SettingsTab::Music, "music_files", tr("формат и файлы", "format and files"), |ui| {
            indexed_row(
                ui,
                tr("формат", "format"),
                tr("«как есть» — лучший звук без перекодирования; mp3 320 и m4a — для совместимости", "«as is» — keep the best audio without re-encoding; MP3 320 and M4A — for compatibility"),
                None,
                |ui| {
                    let options = vec![
                        ("best".to_string(), tr("как есть", "as is").into()),
                        ("mp3".to_string(), "mp3 320".into()),
                        ("m4a".to_string(), "m4a".into()),
                        ("flac".to_string(), "flac".into()),
                    ];
                    ui_kit::SegmentedControl::show(ui, &mut self.s.music_format, &options);
                },
            );
            ui_kit::SettingCard::divider(ui);
            indexed_row(
                ui,
                tr("номер трека в имени файла", "track number in filename"),
                tr("«01 - исполнитель - название» сохраняет порядок плейлиста в любой папке", "«01 - artist - title» keeps playlist order in any folder"),
                None,
                |ui| {
                    ui_kit::Switch::show(ui, &mut self.s.music_numbers);
                },
            );
            ui_kit::SettingCard::divider(ui);
            indexed_row(
                ui,
                tr("тексты песен", "lyrics"),
                tr("сохранить текст внутри файла и .lrc рядом с ним", "embed lyrics in the file and save a .lrc alongside it"),
                None,
                |ui| {
                    ui_kit::Switch::show(ui, &mut self.s.lyrics);
                },
            );
            ui_kit::SettingCard::divider(ui);
            indexed_row(
                ui,
                tr("сверять замену по звуку", "verify replacement audio"),
                tr("сравнить найденный трек с 30-секундным отрывком оригинала deezer", "compare the match against a 30-second clip of the original from deezer"),
                None,
                |ui| {
                    ui_kit::Switch::show(ui, &mut self.s.music_verify);
                },
            );
            ui_kit::SettingCard::divider(ui);
            indexed_row(
                ui,
                tr("отсеивать фейковый flac", "reject fake FLAC"),
                tr("проверяет спектр высоких частот и пропускает пережатые из mp3 файлы, продолжая поиск настоящего lossless", "checks the high-frequency spectrum, skips FLAC files upscaled from lossy audio, and keeps looking for a genuine lossless source"),
                None,
                |ui| {
                    ui_kit::Switch::show(ui, &mut self.s.music_anti_fake_flac);
                },
            );
            ui_kit::SettingCard::divider(ui);
            indexed_row(
                ui,
                tr("искать замену недоступным трекам", "find replacements for unavailable tracks"),
                tr("искать трек на других поддерживаемых сервисах, если оригинал недоступен", "if the original is unavailable, search other supported services for the track"),
                None,
                |ui| {
                    let mut enabled = !self.s.music_no_replace;
                    if ui_kit::Switch::show(ui, &mut enabled) {
                        self.s.music_no_replace = !enabled;
                    }
                },
            );
            ui_kit::SettingCard::divider(ui);
            indexed_row_with_keywords(
                ui,
                tr(
                    "дозаполнить обложки и теги в папке",
                    "backfill missing covers & tags in folder",
                ),
                tr(
                    "найти и добавить недостающие обложки и теги файлов в папке музыки без перекодирования",
                    "find and add missing covers and tags to audio files in a music folder without re-encoding",
                ),
                "обложки теги retag covers tags backfill",
                |ui| {
                    if small_button(tr("выбрать папку…", "choose folder…"))
                        .enabled(!self.side_task && !self.busy() && !self.retag_in_flight)
                        .show(ui)
                        .clicked()
                    {
                        self.retag_music(ctx);
                    }
                },
            );
            if !self.s.music_no_replace || force {
                ui_kit::SettingCard::divider(ui);
                indexed_row(
                    ui,
                    tr("замены — в отдельную папку", "replacements — separate folder"),
                    tr("класть найденные на других сервисах треки в «_из других мест»", "put tracks found on other services in «_из других мест»"),
                    None,
                    |ui| {
                        ui_kit::Switch::show(ui, &mut self.s.music_replace_dir);
                    },
                );
            }
        });
        self.ui_source_priority(ui);
    }

    fn ui_source_priority(&mut self, ui: &mut egui::Ui) {
        let title = tr("приоритет источников звука", "audio source priority");
        let order_caption = tr("ищет звук строго по вашему порядку, перебивая даже родной сервис", "searches in your order, even ahead of the original service");
        let frame = ui_kit::SectionFrame::load("source_priority");
        let perched = frame.is_some() || ui_kit::has_perched_mascot();
        let mut go_account = None;
        let mut content = |ui: &mut egui::Ui| {
            let label = tr("свой список приоритетов", "custom source order");
            let tip = tr("строго следовать составу и порядку списка; без автоматического подъёма аккаунтов и p2p", "use only the sources listed in this order; don't automatically bump accounts or P2P to the top");
            let toggle = |ui: &mut egui::Ui| {
                let mut custom = self.s.custom_source_priority;
                if ui_kit::Switch::show(ui, &mut custom) && custom {
                    self.s.music_order = vgd::accounts::user_order(&self.s)
                        .iter()
                        .map(|key| key.to_string())
                        .collect();
                }
                self.s.custom_source_priority = custom;
            };
            if perched {
                indexed_row(ui, label, tip, None, toggle);
            } else {
                indexed_caption_row(ui, label, tip, order_caption, toggle);
            }
            let custom = self.s.custom_source_priority;
            let included = vgd::accounts::custom_order(&self.s);
            let mut order: Vec<String> = vgd::accounts::user_order(&self.s)
                .into_iter()
                .map(str::to_string)
                .collect();
            if custom {
                order.sort_by_key(|key| !included.contains(&key.as_str()));
            }
            let draggable: Vec<bool> = order
                .iter()
                .map(|key| !custom || included.contains(&key.as_str()))
                .collect();
            let original = order.clone();
            let mut include_change = None;
            let t = ui.ctx().animate_bool_with_time_and_easing(
                ui.make_persistent_id("src_prio_anim"),
                self.s.custom_source_priority,
                0.24,
                egui::emath::easing::cubic_out,
            );
            if t > 0.001 {
                ui_kit::SettingCard::divider_with_opacity(ui, t);
                let full_h = ui_kit::reorderable_list_height(order.len());
                let fully_open = t >= 0.999;
                let anim_h = if fully_open {
                    full_h
                } else {
                    (full_h * t).round()
                };
                let (clip_rect, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), anim_h), Sense::hover());
                let list_rect =
                    egui::Rect::from_min_size(clip_rect.min, Vec2::new(clip_rect.width(), full_h));
                let mut list_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(list_rect)
                        .layout(Layout::top_down(Align::LEFT)),
                );
                if !fully_open {
                    list_ui.set_clip_rect(clip_rect);
                }
                list_ui.set_opacity(t);
                ui_kit::ReorderableList::new(egui::Id::unique("music-source-order"), &mut order)
                    .drag_enabled(draggable)
                    .show(&mut list_ui, |ui, key| {
                        let excluded = custom && !included.contains(&key.as_str());
                        let name = vgd::accounts::source_name(key).to_lowercase();
                        let p = pal();
                        let source_color = if excluded { p.faint } else { p.text };
                        ui.label(ui_kit::text(name, ui_kit::TextRole::Body).color(source_color));
                        let mut exclusions = Vec::new();
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = ui_kit::Spacing::current().sm;
                            if custom {
                                let mut enabled = included.contains(&key.as_str());
                                let switch = ui.scope(|ui| {
                                    if ui_kit::Switch::show(ui, &mut enabled) {
                                        include_change = Some((key.clone(), enabled));
                                    }
                                });
                                exclusions.push(switch.response.rect);
                            }
                            let logged = match key.as_str() {
                                "vk" => vgd::vk_web::logged_in(),
                                "yandex" => vgd::yandex_acc::logged_in(),
                                "ytmusic" => vgd::accounts::logged_in("youtube"),
                                "soundcloud" => vgd::accounts::logged_in("soundcloud"),
                                "soulseek" => {
                                    !self.s.slsk_username.is_empty()
                                        && !self.s.slsk_password.is_empty()
                                }
                                "trackers" => vgd::accounts::p2p_available(),
                                // Звук активен только со своим токеном.
                                "zvuk" => !self.s.zvuk_token.trim().is_empty(),
                                "netease" => vgd::accounts::netease_ready(&self.s),
                                // Bandcamp готов и без входа ($0 релизы — FLAC);
                                // купленные подключаются галочкой bc_acc в аккаунтах.
                                "bandcamp" => true,
                                _ => true,
                            };
                            let requires_login = matches!(
                                key.as_str(),
                                "vk" | "yandex" | "ytmusic" | "soundcloud" | "soulseek"
                            );
                            let lossless_only =
                                matches!(key.as_str(), "hires" | "ia" | "netease" | "bandcamp")
                                    && !vgd::accounts::lossless(&self.s);
                            let inactive_token = key == "zvuk" && !logged;
                            let badge = if excluded {
                                ui_kit::StatusBadge::new(ui_kit::StatusKind::Neutral, tr("отключён", "off"))
                            } else if requires_login && !logged {
                                ui_kit::StatusBadge::new(ui_kit::StatusKind::Neutral, tr("нет входа", "signed out"))
                                    .clickable()
                            } else if key == "netease" && !logged {
                                ui_kit::StatusBadge::new(
                                    ui_kit::StatusKind::Neutral,
                                    tr("нужна настройка", "setup needed"),
                                )
                                .clickable()
                            } else if logged && requires_login {
                                ui_kit::StatusBadge::new(ui_kit::StatusKind::Ok, tr("вход выполнен", "signed in"))
                            } else if lossless_only {
                                ui_kit::StatusBadge::new(
                                    ui_kit::StatusKind::Neutral,
                                    tr("только lossless", "lossless only"),
                                )
                            } else if inactive_token {
                                ui_kit::StatusBadge::new(ui_kit::StatusKind::Neutral, tr("нужен токен", "token needed"))
                                    .clickable()
                            } else {
                                ui_kit::StatusBadge::new(ui_kit::StatusKind::Ok, tr("готов", "ready"))
                            };
                            let badge_response = badge.show(ui);
                            if !excluded
                                && (requires_login && !logged
                                    || inactive_token
                                    || key == "netease" && !logged)
                            {
                                exclusions.push(badge_response.rect);
                                if badge_response.clicked() {
                                    go_account = Some(key.clone());
                                }
                            }
                        });
                        exclusions
                    });
            }
            if t > 0.0 && t < 1.0 {
                ui.ctx().request_repaint();
            }
            if let Some((key, enabled)) = &include_change {
                if *enabled && !self.s.music_order.iter().any(|item| item == key) {
                    self.s.music_order.push(key.clone());
                } else if !*enabled {
                    self.s.music_order.retain(|item| item != key);
                }
            }
            if custom {
                if order != original || include_change.is_some() {
                    self.s.music_order = order
                        .into_iter()
                        .filter(|key| {
                            if let Some((changed, enabled)) = &include_change {
                                if changed == key {
                                    return *enabled;
                                }
                            }
                            included.contains(&key.as_str())
                        })
                        .collect();
                }
            } else if order != original {
                self.s.music_order = order;
            }
        };
        if perched {
            set_group(SettingsTab::Music, title);
            let heading = theme_assets::apply_text_case(title, Some(theme::TextCase::Sentence));
            if let Some(frame) = frame {
                frame.show_featured(ui, &heading, order_caption, &mut content);
            } else {
                ui_kit::SettingCard::show_perched(ui, &heading, order_caption, &mut content);
            }
        } else {
            section(ui, SettingsTab::Music, title);
            ui_kit::SettingCard::show(ui, &mut content);
        }
        if let Some(source) = go_account {
            self.open_account_source(&source);
        }
    }

    fn ui_settings_accounts(&mut self, ui: &mut egui::Ui) {
        let now = ui.input(|i| i.time);
        let waiting = match self.acc_wait {
            Some((key, at)) if !vgd::accounts::logged_in(key) && now - at < 180.0 => {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_secs(1));
                Some(key)
            }
            Some(_) => {
                self.acc_wait = None;
                None
            }
            None => None,
        };
        let extension = ipc::extension_version().is_some() || !self.s.ext_version.is_empty();
        // Шапка «вход в сервисы» и кнопка шпаргалки — одной строкой высотой 26 px:
        // раньше `with_layout` растягивался на всю оставшуюся высоту вкладки.
        let title = tr("вход в сервисы", "sign-in");
        let frame = ui_kit::SectionFrame::load("accounts");
        let framed = frame.is_some();
        let help_button = |ui: &mut egui::Ui| {
            if music_guide::accounts_button(ui) {
                music_guide::request_open();
            }
        };
        if framed {
            set_group(SettingsTab::Accounts, title);
        } else {
            section_action(ui, SettingsTab::Accounts, title, help_button);
        }
        let content = |ui: &mut egui::Ui| {
            if framed {
                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), dens(26.0)),
                    Layout::right_to_left(Align::Center),
                    help_button,
                );
                ui_kit::SettingCard::divider(ui);
            }
            let logged = vgd::vk_web::logged_in();
            indexed_row(
                ui,
                "vk",
                tr("звук и поиск замены от вашего аккаунта; пароль вводится только на странице vk", "audio and replacement search through your account; enter your password on vk only"),
                Some(ui_kit::StatusBadge::new(
                    if logged {
                        ui_kit::StatusKind::Ok
                    } else {
                        ui_kit::StatusKind::Neutral
                    },
                    if logged {
                        tr("вход выполнен", "signed in")
                    } else {
                        tr("нет входа", "signed out")
                    },
                )),
                |ui| {
                    ui_kit::Switch::show(ui, &mut self.s.vk_search);
                    if small_button(if logged {
                        tr("войти заново", "reconnect")
                    } else {
                        tr("войти в vk", "vk sign-in")
                    })
                    .min_width(dens(156.0))
                    .show(ui)
                    .clicked()
                    {
                        if let Err(error) = vgd::vk_web::open_login() {
                            self.status = format!("vk: {error}");
                        }
                    }
                },
            );
            ui_kit::SettingCard::divider(ui);
            let logged = vgd::yandex_acc::logged_in();
            indexed_row(
                ui,
                tr("яндекс музыка", "yandex music"),
                tr("вход кодом на странице яндекса; с подпиской плюс доступны прямые треки и поиск замены", "sign in with a code on yandex; a plus subscription enables direct downloads and replacement search"),
                Some(ui_kit::StatusBadge::new(
                    if logged {
                        ui_kit::StatusKind::Ok
                    } else {
                        ui_kit::StatusKind::Neutral
                    },
                    if logged {
                        tr("вход выполнен", "signed in")
                    } else {
                        tr("нет входа", "signed out")
                    },
                )),
                |ui| {
                    ui_kit::Switch::show(ui, &mut self.s.yandex_acc);
                    if logged {
                        if small_button(tr("выйти", "sign out"))
                            .min_width(dens(156.0))
                            .show(ui)
                            .clicked()
                        {
                            vgd::yandex_acc::logout();
                        }
                    } else {
                        if small_button(tr("войти в яндекс", "yandex sign-in"))
                            .min_width(dens(156.0))
                            .enabled(!self.side_task)
                            .show(ui)
                            .clicked()
                            && !self.side_task
                        {
                            self.side_task = true;
                            let (tx, ctx) = (self.tx.clone(), ui.ctx().clone());
                            std::thread::spawn(move || {
                                let stx = tx.clone();
                                let sctx = ctx.clone();
                                let result = vgd::yandex_acc::login(&|code, url, expires| {
                                    let deadline = std::time::SystemTime::now()
                                        .duration_since(std::time::UNIX_EPOCH)
                                        .map(|t| t.as_secs())
                                        .unwrap_or(0)
                                        + expires;
                                    let _ = stx.send(Event::YandexCode(Some((
                                        code.to_string(),
                                        url.to_string(),
                                        deadline,
                                    ))));
                                    let _ = stx.send(Event::Log(vgd::i18n::trf(
                                        "Вход в Яндекс Музыку: код {code} — {url}",
                                        "yandex music sign-in: code {code} — {url}",
                                        &[("code", code), ("url", url)],
                                    )));
                                    vgd::appinfo::open_url(url);
                                    sctx.request_repaint();
                                });
                                let _ = tx.send(Event::YandexCode(None));
                                let _ = tx.send(Event::Status(match result {
                                    Ok(()) => tr("яндекс музыка: вход выполнен", "yandex music: signed in").into(),
                                    Err(error) => format!("{}: {error}", tr("яндекс музыка", "yandex music")),
                                }));
                                ctx.request_repaint();
                            });
                        }
                    }
                },
            );
            if let Some((code, url, deadline)) = self.ya_code.clone() {
                let now_unix = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|t| t.as_secs())
                    .unwrap_or(0);
                let left = deadline.saturating_sub(now_unix);
                egui::Frame::new()
                    .fill(pal().surface_hi)
                    .corner_radius(rad(10))
                    .inner_margin(margin(12.0, 10.0))
                    .show(ui, |ui| {
                        ui.label(ui_kit::caption(
                            tr("введите этот код на странице яндекса:", "enter this code on the yandex page:"),
                            ui_kit::CaptionTone::Muted,
                        ));
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&code).size(26.0).color(pal().text).strong());
                            if small_button(tr("открыть страницу", "open page")).show(ui).clicked() {
                                vgd::appinfo::open_url(&url);
                            }
                            if small_button(tr("копировать", "copy")).show(ui).clicked() {
                                if let Ok(mut clipboard) = arboard::Clipboard::new() {
                                    let _ = clipboard.set_text(code.clone());
                                }
                            }
                        });
                        ui.label(
                            RichText::new(format!(
                                "{} {}:{:02}",
                                tr("код действует ещё", "code expires in"),
                                left / 60,
                                left % 60
                            ))
                            .size(11.0)
                            .color(pal().faint),
                        );
                    });
                // Обратный отсчёт живёт, пока код не подтверждён.
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_secs(1));
            }
            for (key, label, url) in [
                (
                    "youtube",
                    tr("youtube и youtube music", "youtube and youtube music"),
                    "https://music.youtube.com/#vgd-login",
                ),
                (
                    "soundcloud",
                    "soundcloud",
                    "https://soundcloud.com/#vgd-login",
                ),
                ("bandcamp", "bandcamp", "https://bandcamp.com/#vgd-login"),
            ] {
                ui_kit::SettingCard::divider(ui);
                let logged = vgd::accounts::logged_in(key);
                let tip = acc_gives(key);
                indexed_row(
                    ui,
                    label,
                    tip,
                    Some(account_badge(logged, waiting == Some(key), extension)),
                    |ui| {
                        let enabled = if key == "youtube" {
                            &mut self.s.ytm_acc
                        } else if key == "soundcloud" {
                            &mut self.s.sc_acc
                        } else {
                            &mut self.s.bc_acc
                        };
                        let mut start = ui_kit::Switch::show(ui, enabled) && *enabled && !logged;
                        if logged {
                            if small_button(tr("выйти", "sign out"))
                                .min_width(dens(156.0))
                                .show(ui)
                                .clicked()
                            {
                                vgd::accounts::logout(key);
                                *enabled = false;
                            }
                        } else if small_button(tr("войти через браузер", "browser sign-in"))
                            .min_width(dens(156.0))
                            .show(ui)
                            .clicked()
                        {
                            *enabled = true;
                            start = true;
                        }
                        if start {
                            vgd::appinfo::open_url(url);
                            self.acc_wait = Some((key, now));
                        }
                    },
                );
            }
            ui_kit::SettingCard::divider(ui);
            self.ui_telegram(ui);
            ui_kit::SettingCard::divider(ui);
            self.ui_soulseek_row(ui);
            ui_kit::SettingCard::divider(ui);
            self.ui_proxy_mode_row(ui);
            ui_kit::SettingCard::divider(ui);
            self.ui_p2p_socks_row(ui);
            ui_kit::SettingCard::divider(ui);
            self.ui_torznab_row(ui);
            ui_kit::SettingCard::divider(ui);
            self.ui_dht_fallback_row(ui);
            ui_kit::SettingCard::divider(ui);
            self.ui_deezer_arl_row(ui);
            ui_kit::SettingCard::divider(ui);
            self.ui_netease_row(ui);
            ui_kit::SettingCard::divider(ui);
            self.ui_khinsider_row(ui);
            ui_kit::SettingCard::divider(ui);
            self.ui_zvuk_row(ui);
            ui_kit::SettingCard::divider(ui);
            indexed_row(
                ui,
                tr("куки для 18+ и закрытых", "cookies for 18+ and private videos"),
                tr("берутся только при необходимости; firefox или cookies.txt обычно удобнее зашифрованных кук chrome", "used only when needed; firefox or cookies.txt is usually easier than chrome's encrypted cookies"),
                None,
                |ui| {
                    let previous = self.s.cookies.clone();
                    egui::ComboBox::from_id_salt("cookies")
                        .width(120.0)
                        .selected_text(browser_name(&self.s.cookies))
                        .show_ui(ui, |ui| {
                            for browser in BROWSERS {
                                ui.selectable_value(
                                    &mut self.s.cookies,
                                    browser.to_string(),
                                    browser_name(browser),
                                );
                            }
                        });
                    if self.s.cookies == "file" && previous != "file" {
                        match rfd::FileDialog::new()
                            .set_title(tr("Файл cookies.txt (формат Netscape)", "cookies.txt file (netscape format)"))
                            .add_filter("cookies.txt", &["txt"])
                            .pick_file()
                        {
                            Some(file) => self.s.cookies_file = file.display().to_string(),
                            None => self.s.cookies = previous,
                        }
                    }
                },
            );
        };
        if let Some(frame) = frame {
            frame.show(ui, title, content);
        } else {
            ui_kit::SettingCard::show(ui, content);
        }
        self.ui_lan(ui);
        self.ui_mcp(ui);
        self.ui_list_accounts(ui, extension);
        // модальное окно шпаргалки, открытое кнопкой вкладки (или раньше):
        // show_modal сам синхронизирует переданный флаг
        let ctx = ui.ctx().clone();
        let mut guide_open = music_guide::is_open();
        match music_guide::show_modal(&ctx, &self.s, &mut guide_open) {
            music_guide::GuideIntent::GoAccounts(source) => self.open_account_source(source),
            _ => {}
        }
    }

    /// Мост с телефоном (W5): включение LAN listener, QR пары и токен.
    fn ui_lan(&mut self, ui: &mut egui::Ui) {
        let paired = !ipc::lan_token().is_empty();
        setting_group(ui, SettingsTab::Accounts, "phone_bridge", tr("мост с телефоном", "phone bridge"), |ui| {
            indexed_row(
                ui,
                tr("приём с телефона", "receive from phone"),
                tr("телефон отправляет ссылки на этот пк по wi-fi. С чужих адресов работает только токен пары: без него (и расширениям с других машин) всё отклоняется. Переключение действует сразу, без перезапуска", "your phone sends links to this pc over Wi-Fi. other addresses need the pairing token: without it (including browser extensions on other devices) requests are rejected. changes take effect immediately, no restart required"),
                Some(ui_kit::StatusBadge::new(
                    if paired {
                        ui_kit::StatusKind::Ok
                    } else {
                        ui_kit::StatusKind::Neutral
                    },
                    if paired {
                        tr("телефон спарен", "paired")
                    } else {
                        tr("выключено", "off")
                    },
                )),
                |ui| {
                    if ui_kit::Switch::show(ui, &mut self.s.lan_bridge_enabled) {
                        ipc::set_lan_enabled(self.s.lan_bridge_enabled);
                        if self.s.lan_bridge_enabled {
                            self.settings_ui.lan_qr = None; // новый QR с новым кодом
                            if let Some(hint) = ipc::lan_firewall_hint() {
                                self.status = hint;
                            }
                        }
                    }
                },
            );
            if self.s.lan_bridge_enabled {
                if let Some(hint) = ipc::lan_firewall_hint() {
                    // Порт может закрывать брандмауэр — подсказка рядом с переключателем.
                    ui.add_space(ui_kit::Spacing::current().xs);
                    ui.add(
                        egui::Label::new(RichText::new(hint).size(12.0).color(pal().warn)).wrap(),
                    );
                }
                ui_kit::SettingCard::divider(ui);
                self.ui_lan_qr(ui);
                ui_kit::SettingCard::divider(ui);
                indexed_row(
                    ui,
                    tr("токен пары", "pairing token"),
                    tr("его знает только телефон, спаренный по qr. Сменится при следующем удачном паровании; в sync bundle не входит", "only the paired phone knows the token, which it gets by scanning the QR code. it changes next time pairing succeeds; not included in the sync bundle"),
                    Some(ui_kit::StatusBadge::new(
                        if paired {
                            ui_kit::StatusKind::Ok
                        } else {
                            ui_kit::StatusKind::Warn
                        },
                        if paired {
                            tr("выдан", "issued")
                        } else {
                            tr("будет создан сам", "auto-generated")
                        },
                    )),
                    |ui| {
                        if paired && small_button(tr("отозвать доступ", "revoke access")).show(ui).clicked() {
                            match ipc::revoke_pair() {
                                Ok(()) => self.settings_ui.lan_qr = None,
                                Err(e) => self.status = format!("settings.json: {e}"),
                            }
                        }
                    },
                );
                ui_kit::SettingCard::divider(ui);
                indexed_row(
                    ui,
                    tr("имя пк в qr", "pc name in QR"),
                    tr("как телефон подписывает этот компьютер", "how this computer appears on your phone"),
                    None,
                    |ui| {
                        let name = ui.add(
                            egui::TextEdit::singleline(&mut self.s.lan_device_name)
                                .hint_text(vgd::lan::default_device_name())
                                .desired_width(160.0),
                        );
                        if name.lost_focus() {
                            self.settings_ui.lan_qr = None;
                        }
                        if small_button(tr("по умолчанию", "use default")).show(ui).clicked()
                            && !self.s.lan_device_name.is_empty()
                        {
                            self.s.lan_device_name.clear();
                            self.settings_ui.lan_qr = None;
                        }
                    },
                );
            }
        });
    }

    fn ui_mcp(&mut self, ui: &mut egui::Ui) {
        let p = self.settings_ui.mcp.get_or_insert_with(|| {
            if cfg!(test) { Default::default() } else { vgd::mcp::Policy::load() }
        });
        let mut changed = false;
        setting_group(ui, SettingsTab::Accounts, "mcp", tr("интеграция с ии", "ai integration"), |ui| {
            let mut switch = |ui: &mut egui::Ui, label, tip, value: &mut bool| {
                indexed_row_with_keywords(ui, label, tip, "mcp ии нейросеть ai assistant codex claude", |ui| {
                    changed |= ui_kit::Switch::show(ui, value);
                });
            };
            switch(ui, tr("локальный mcp", "local mcp"), tr("разрешения общие для всех подключённых клиентов. изменения действуют сразу", "permissions apply to all connected clients immediately"), &mut p.enabled);
            for (label, tip, value) in [
                (tr("поиск", "search"), tr("искать видео и музыку, читать метаданные", "search for video and music and read metadata"), &mut p.search),
                (tr("загрузки", "downloads"), tr("добавлять ссылки и проверять статус по номеру", "enqueue links and check status by id"), &mut p.download),
                (tr("управление очередью", "queue control"), tr("смотреть очередь, отменять и повторять задания", "list active jobs, cancel and retry jobs"), &mut p.control),
                (tr("история сеанса", "session history"), tr("показывать завершённые задания до очистки очереди", "show finished jobs until cleared"), &mut p.history),
                (tr("пакеты без запроса", "automatic batches"), tr("разрешать списки, альбомы и дискографии без подтверждения", "allow lists, albums and discographies without confirmation"), &mut p.auto_batch),
            ] {
                ui_kit::SettingCard::divider(ui);
                switch(ui, label, tip, value);
            }
            ui_kit::SettingCard::divider(ui);
            indexed_row(ui, tr("настройки клиента", "client configuration"), tr("скопировать json для клиента mcp со stdio", "copy json for an stdio mcp client"), None, |ui| {
                if ui.button(tr("копировать", "copy")).clicked() {
                    let exe = vgd::appinfo::app_dir().join("vgd-mcp.exe");
                    ui.ctx().copy_text(serde_json::json!({"mcpServers":{"vgd":{"command":exe}}}).to_string());
                }
            });
        });
        if changed && !cfg!(test) && p.save().is_err() {
            *p = vgd::mcp::Policy::load();
            self.status = tr("не удалось сохранить настройки mcp", "could not save mcp settings").into();
        }
    }

    /// QR пары: свежий одноразовый код и одна текстура на время жизни кода.
    /// В QR — URI `vgd://pair?d=…`: системная камера телефона откроет его как deep link.
    fn ui_lan_qr(&mut self, ui: &mut egui::Ui) {
        // Заголовок настройки остаётся стандартным и регистрирует строку в поиске.
        indexed_row(
            ui,
            tr("qr для телефона", "phone QR code"),
            tr("настройки телефона → «подключить пк» → навести камеру. Код живёт 2 минуты и сгорает после первой удачной пары", "phone settings → «connect pc» → point your camera at the code. the code expires after 2 minutes and can only be used to pair once"),
            Some(ui_kit::StatusBadge::new(
                ui_kit::StatusKind::Neutral,
                tr("одноразовый", "single-use"),
            )),
            |_| {},
        );
        if SET_INDEX.with(|index| index.borrow().is_some()) {
            return;
        }

        let pending = self.settings_ui.lan_qr_pending.as_ref().map(|rx| rx.try_recv());
        match pending {
            Some(Ok(qr)) => {
                self.settings_ui.lan_qr = Some(qr);
                self.settings_ui.lan_qr_pending = None;
            }
            Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => {
                self.settings_ui.lan_qr_pending = None;
            }
            _ => {}
        }
        let ttl = std::time::Duration::from_secs(vgd::lan::PAIR_TTL_SECS as u64);
        if self.settings_ui.lan_qr.as_ref().is_some_and(|qr| qr.created.elapsed() >= ttl) {
            self.settings_ui.lan_qr = None;
        }
        if self.settings_ui.lan_qr.is_none() && self.settings_ui.lan_qr_pending.is_none() {
            let (tx, rx) = std::sync::mpsc::channel();
            let ctx = ui.ctx().clone();
            self.settings_ui.lan_qr_pending = Some(rx);
            std::thread::spawn(move || {
                let ips = vgd::lan::lan_ips();
                let code = ipc::new_pair_code();
                let uri = vgd::lan::qr_uri(&ips, &code);
                let _ = tx.send(LanPairingQr {
                    ips, uri, created: std::time::Instant::now(), texture: None,
                });
                ctx.request_repaint();
            });
        }
        let Some(qr) = self.settings_ui.lan_qr.as_mut() else { return; };
        let left = ttl.saturating_sub(qr.created.elapsed());
        ui.ctx().request_repaint_after(left.min(std::time::Duration::from_secs(1)));
        let ips = &qr.ips;

        // QR живёт в отдельном контейнере с реальной высотой, а не в
        // стандартной однострочной SettingRow.
        let spacing = ui_kit::Spacing::current();
        let body_font = ui_kit::font(ui_kit::TextRole::Body);
        let caption_font = ui_kit::font(ui_kit::TextRole::Caption);
        let body_h = ui.fonts_mut(|fonts| fonts.row_height(&body_font));
        let small_h = ui_kit::Heights::current().small;
        let ip_lines = ips.len().max(1) as f32;
        let left_h = ip_lines * (body_h + spacing.xs) + spacing.sm + small_h + spacing.xs + small_h;

        let avail_w = ui.available_width();
        let pad_x = spacing.md;
        let pad_y = spacing.sm;
        let inner_w = (avail_w - 2.0 * pad_x).max(0.0);
        let gap = spacing.lg;
        let min_left = dens(120.0);
        let qr_side = dens(168.0);
        let qr_w = qr_side.min((inner_w - gap - min_left).max(0.0));
        let show_qr = qr_w >= dens(48.0);
        let left_w = if show_qr {
            (inner_w - qr_w - gap).max(0.0)
        } else {
            inner_w
        };
        let left_text = left.as_secs().saturating_add(1).to_string();
        let timer_text = vgd::i18n::trf(
            "код ещё {left} с — потом сам сменится",
            "code expires in {left} s — then refreshes automatically",
            &[("left", &left_text)],
        );
        let timer_h = if show_qr {
            ui.fonts_mut(|fonts| {
                fonts
                    .layout(timer_text.clone(), caption_font.clone(), pal().muted, qr_w)
                    .rect
                    .height()
            })
        } else {
            0.0
        };
        let right_h = qr_w + spacing.xs + timer_h;
        let content_h = left_h.max(right_h).ceil();
        let (block, _) =
            ui.allocate_exact_size(Vec2::new(avail_w, content_h + 2.0 * pad_y), Sense::hover());
        let inner = egui::Rect::from_min_size(
            block.min + Vec2::new(pad_x, pad_y),
            Vec2::new(inner_w, content_h),
        );

        let left_rect = egui::Rect::from_min_size(inner.min, Vec2::new(left_w, content_h));
        let mut left_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(left_rect)
                .layout(Layout::top_down(Align::Min)),
        );
        left_ui.spacing_mut().item_spacing.y = 0.0;
        if ips.is_empty() {
            left_ui.label(ui_kit::caption(
                tr("адрес пк не определился — телефон и пк в одной сети?", "couldn't find this pc's address — are the phone and pc on the same network?"),
                ui_kit::CaptionTone::Muted,
            ));
            left_ui.add_space(spacing.xs);
        } else {
            for ip in ips {
                left_ui.label(ui_kit::text(
                    format!("{}:{}", ip, vgd::lan::PORT),
                    ui_kit::TextRole::Body,
                ));
                left_ui.add_space(spacing.xs);
            }
        }
        left_ui.add_space(spacing.sm);
        let refresh = small_button(tr("новый код", "new code")).show(&mut left_ui).clicked();
        left_ui.add_space(spacing.xs);
        if small_button(tr("копировать код", "copy code")).show(&mut left_ui).clicked() {
            if let Ok(mut clipboard) = arboard::Clipboard::new() {
                if let Err(e) = clipboard.set_text(qr.uri.clone()) {
                    self.status = e.to_string();
                }
            }
        }

        if show_qr {
            let qr_rect = egui::Rect::from_min_size(
                egui::pos2(left_rect.right() + gap, inner.top()),
                Vec2::new(qr_w, content_h),
            );
            let mut qr_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(qr_rect)
                    .layout(Layout::top_down(Align::Min)),
            );
            qr_ui.spacing_mut().item_spacing.y = 0.0;
            qr.show(&mut qr_ui, qr_w);
            qr_ui.add_space(spacing.xs);
            qr_ui.label(ui_kit::caption(timer_text, ui_kit::CaptionTone::Muted));
        }
        if refresh {
            self.settings_ui.lan_qr = None;
            ui.ctx().request_repaint();
        }
    }

    fn ui_soulseek_row(&mut self, ui: &mut egui::Ui) {
        let filled = !self.s.slsk_username.is_empty() && !self.s.slsk_password.is_empty();
        let editing = !filled || self.settings_ui.slsk_edit;
        indexed_row(
            ui,
            "soulseek",
            tr("логин и пароль для поиска отдельных flac-треков; после смены данных перезапустите программу", "username and password for finding individual FLAC tracks; restart the app after changing them"),
            Some(ui_kit::StatusBadge::new(
                if filled {
                    ui_kit::StatusKind::Ok
                } else {
                    ui_kit::StatusKind::Neutral
                },
                if filled {
                    tr("данные заданы", "set")
                } else {
                    tr("нет входа", "signed out")
                },
            )),
            |ui| {
                if editing {
                    if filled {
                        if small_button(tr("готово", "done")).show(ui).clicked() {
                            self.settings_ui.slsk_edit = false;
                        }
                    }
                    ui.add(
                        egui::TextEdit::singleline(&mut self.s.slsk_password)
                            .password(true)
                            .hint_text(tr("пароль", "password"))
                            .desired_width(100.0),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut self.s.slsk_username)
                            .hint_text(tr("логин", "login"))
                            .desired_width(100.0),
                    );
                } else {
                    if small_button(tr("очистить", "clear")).show(ui).clicked() {
                        self.s.slsk_username.clear();
                        self.s.slsk_password.clear();
                    }
                    if small_button(tr("изменить", "edit")).show(ui).clicked() {
                        self.settings_ui.slsk_edit = true;
                    }
                }
            },
        );
    }

    /// Прокси для сервисов: youtube и стриминги с бот-защитой — по доменам через прокси,
    /// soulseek-пиеры и российские сервисы всегда напрямую; «весь трафик» и «напрямую» — крайние режимы.
    fn ui_proxy_mode_row(&mut self, ui: &mut egui::Ui) {
        indexed_row(
            ui,
            tr("прокси для сервисов", "service proxy"),
            tr("«авто по доменам»: youtube и стриминги с бот-защитой идут через прокси, soulseek-пиеры и российские сервисы (яндекс, vk, звук, hitmoz) — напрямую. «весь трафик» — через прокси всё, «напрямую» — прокси не используется", "«by domain»: youtube and streaming services with bot protection use the proxy, soulseek peers and russian services (yandex, vk, zvuk, hitmoz) — connect directly. «all traffic» — proxy everything, «direct» — no proxy"),
            None,
            |ui| {
                ui_kit::SegmentedControl::show(
                    ui,
                    &mut self.s.proxy_mode,
                    &[
                        (ProxyMode::AutoSelective, tr("авто по доменам", "by domain").to_string()),
                        (ProxyMode::Global, tr("весь трафик", "all traffic").to_string()),
                        (ProxyMode::Direct, tr("напрямую", "direct").to_string()),
                    ],
                );
            },
        );
    }

    fn ui_p2p_socks_row(&mut self, ui: &mut egui::Ui) {
        let filled = !self.s.p2p_socks.trim().is_empty();
        indexed_row(
            ui,
            tr("p2p через socks5", "P2P over SOCKS5"),
            tr("прокси для P2P-трафика (Soulseek + BitTorrent): обходит резку peer-протокола провайдером. Пусто — найти локальный прокси автоматически (v2rayN, Clash, Nekoray…); можно задать свой адрес вида 127.0.0.1:10808. Применяется после перезапуска", "proxy for P2P traffic (soulseek + bittorrent): keeps your isp from blocking peer traffic. leave blank — find a local proxy automatically (v2rayn, clash, nekoray…); or enter an address like 127.0.0.1:10808. takes effect after a restart"),
            Some(ui_kit::StatusBadge::new(
                if filled {
                    ui_kit::StatusKind::Ok
                } else {
                    ui_kit::StatusKind::Neutral
                },
                if filled {
                    tr("задан", "set")
                } else {
                    tr("напрямую", "direct")
                },
            )),
            |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.s.p2p_socks)
                        .hint_text("127.0.0.1:10808")
                        .desired_width(160.0),
                );
            },
        );
    }

    /// Torznab (Prowlarr/Jackett): адреса API и общий ключ, кнопка проверки
    /// `t=caps`. Сеть — в отдельной нити, результат приходит через `Event::Status`.
    fn ui_torznab_row(&mut self, ui: &mut egui::Ui) {
        let env_override = std::env::var("VGD_TORZNAB_URL")
            .ok()
            .is_some_and(|v| !v.trim().is_empty());
        let filled = !self.s.torznab_url.trim().is_empty() || env_override;
        indexed_row(
            ui,
            "torznab url",
            tr("адреса api индексаторов (prowlarr / jackett) для поиска flac на приватных трекерах; несколько — через запятую или с новой строки. переменная окружения vgd_torznab_url переопределяет поле", "indexer API endpoints (prowlarr / jackett) for finding FLAC on private trackers; for multiple addresses — use commas or newlines. the vgd_torznab_url environment variable overrides this field"),
            Some(ui_kit::StatusBadge::new(
                if filled {
                    ui_kit::StatusKind::Ok
                } else {
                    ui_kit::StatusKind::Neutral
                },
                if env_override {
                    tr("задан в env", "from env")
                } else if filled {
                    tr("задан", "set")
                } else {
                    tr("не задан", "not set")
                },
            )),
            |ui| {
                if small_button(tr("проверить", "check"))
                    .enabled(!self.side_task)
                    .show(ui)
                    .clicked()
                {
                    let (url, key) = (self.s.torznab_url.clone(), self.s.torznab_api_key.clone());
                    if url.trim().is_empty() {
                        self.status = tr("torznab: адрес не задан", "torznab: no address set").into();
                    } else {
                        self.side_task = true;
                        self.status = tr("torznab: проверяю…", "torznab: checking…").into();
                        let (tx, ctx) = (self.tx.clone(), ui.ctx().clone());
                        std::thread::spawn(move || {
                            let _ = tx.send(Event::Status(
                                match vgd::p2p::torznab_check_caps(&url, &key) {
                                    Ok(text) => format!("torznab: {text}"),
                                    Err(e) => format!("torznab: {e}"),
                                },
                            ));
                            ctx.request_repaint();
                        });
                    }
                }
                let spacing = ui_kit::Spacing::current();
                let input_points =
                    (ui.max_rect().width() - dens(90.0) - spacing.sm - dens(120.0) - spacing.lg)
                        .clamp(dens(70.0), dens(150.0));
                let input_width = input_points / pal().lay.density.max(0.01);
                ui_kit::CompactInput::new(
                    egui::Id::unique("torznab-url"),
                    &mut self.s.torznab_url,
                    "http://127.0.0",
                )
                .width(input_width)
                .show(ui);
            },
        );
        ui_kit::SettingCard::divider(ui);
        indexed_row(
            ui,
            "torznab api key",
            tr("общий apikey для всех адресов; пусто — если ключ уже внутри адреса. переменная окружения vgd_torznab_key переопределяет поле", "use one API key for all endpoints. leave this blank if the key is already in the URL. the vgd_torznab_key environment variable overrides this field"),
            None,
            |ui| {
                ui_kit::CompactInput::new(
                    egui::Id::unique("torznab-key"),
                    &mut self.s.torznab_api_key,
                    "apikey",
                )
                .width(150.0)
                .password(true)
                .show(ui);
            },
        );
    }

    /// Необязательный dht-fallback (bitsearch) — тихий поиск, если трекеры пусты.
    fn ui_dht_fallback_row(&mut self, ui: &mut egui::Ui) {
        indexed_row(
            ui,
            "dht-fallback (bitsearch)",
            tr("если трекеры и p2p-индексаторы ничего не нашли — тихий поиск по dht-индексу bitsearch (4 секунды на запрос, любая ошибка — пусто). медленнее и ненадёжнее, по умолчанию выключен", "if trackers and P2P indexers don't find a match — try the bitsearch DHT index in the background (4 seconds per request, fail quietly — no results on error). slower and less reliable, off by default"),
            None,
            |ui| {
                ui_kit::Switch::show(ui, &mut self.s.dht_fallback_enabled);
            },
        );
    }

    fn ui_deezer_arl_row(&mut self, ui: &mut egui::Ui) {
        let filled = !self.s.deezer_arl.trim().is_empty();
        indexed_row(
            ui,
            "deezer (arl)",
            tr("токен своего аккаунта: с ним Deezer отдаёт flac; без него — общедоступные токены, обычно mp3 320. Проверяется при первом скачивании, перезапуск не нужен", "use your account token for FLAC. without it, the app tries public tokens, which usually give you MP3 320. checked on the first download, no restart needed"),
            Some(ui_kit::StatusBadge::new(
                if filled {
                    ui_kit::StatusKind::Ok
                } else {
                    ui_kit::StatusKind::Neutral
                },
                if filled {
                    tr("задан", "set")
                } else {
                    tr("не задан", "not set")
                },
            )),
            |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.s.deezer_arl)
                        .password(true)
                        .hint_text("arl")
                        .desired_width(160.0),
                );
            },
        );
    }

    fn ui_netease_row(&mut self, ui: &mut egui::Ui) {
        let filled = !self.s.netease_music_u.trim().is_empty();
        indexed_row(
            ui,
            "netease (music_u)",
            tr(
                "для аудио netease нужна cookie music_u или собственный пул шлюзов meting/ncma через VGD_NETEASE_GATEWAYS; после смены переменной перезапустите программу. cookie: music.163.com → войти → f12 → application → cookies → music_u. настройка не гарантирует доступность трека или flac.",
                "netease audio needs a music_u cookie or your own meting/ncma gateway pool via VGD_NETEASE_GATEWAYS; restart the app after changing the variable. cookie: music.163.com → sign in → f12 → application → cookies → music_u. configuration does not guarantee track availability or flac.",
            ),
            Some(ui_kit::StatusBadge::new(
                if filled {
                    ui_kit::StatusKind::Ok
                } else {
                    ui_kit::StatusKind::Neutral
                },
                if filled {
                    tr("задана", "set")
                } else {
                    tr("не задана", "not set")
                },
            )),
            |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.s.netease_music_u)
                        .password(true)
                        .hint_text("music_u")
                        .desired_width(160.0),
                );
            },
        );
    }

    fn ui_khinsider_row(&mut self, ui: &mut egui::Ui) {
        let state = vgd::khinsider_web::state(); // "ready" | "expired" | "none"
        let (kind, label) = match state.as_str() {
            "ready" => (ui_kit::StatusKind::Ok, tr("активен", "active")),
            "expired" => (ui_kit::StatusKind::Warn, tr("нужно обновить", "update needed")),
            _ => (ui_kit::StatusKind::Neutral, tr("не пройден", "unverified")),
        };
        indexed_row(
            ui,
            "khinsider (cloudflare)",
            tr("осты игр с khinsider.com: flac в lossless и mp3 в lossy; сайт за cloudflare — раз в пару недель подтверждайте проверку", "game soundtracks from khinsider.com are available as FLAC or MP3. renew the site’s cloudflare verification every couple of weeks"),
            Some(ui_kit::StatusBadge::new(kind, label)),
            |ui| {
                if small_button(tr("пройти проверку", "verify"))
                    .min_width(dens(156.0))
                    .show(ui)
                    .clicked()
                {
                    if let Err(error) = vgd::khinsider_web::open_login() {
                        self.status = format!("khinsider: {error}");
                    }
                }
            },
        );
    }

    fn ui_zvuk_row(&mut self, ui: &mut egui::Ui) {
        let filled = !self.s.zvuk_token.trim().is_empty();
        indexed_row(
            ui,
            tr("звук (токен)", "zvuk (token)"),
            tr("x-auth-token своего аккаунта: без него источник «звук» пропускается, с ним — прямой flac без drm и свои плейлисты по ссылке. Взять: zvuk.com → войти → f12 → network → любой запрос → заголовок x-auth-token", "add your x-auth-token to download DRM-free FLAC and open your own playlist links. the app skips zvuk without it. to get it: zvuk.com → sign in → f12 → network → any request → x-auth-token header"),
            Some(ui_kit::StatusBadge::new(
                if filled {
                    ui_kit::StatusKind::Ok
                } else {
                    ui_kit::StatusKind::Neutral
                },
                if filled {
                    tr("задан", "set")
                } else {
                    tr("не задан", "not set")
                },
            )),
            |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.s.zvuk_token)
                        .password(true)
                        .hint_text("x-auth-token")
                        .desired_width(160.0),
                );
            },
        );
    }

    fn ui_integrations(&mut self, ui: &mut egui::Ui) {
        let title = tr("интеграции", "integrations");
        if let Some(frame) = ui_kit::SectionFrame::load("integrations") {
            set_group(SettingsTab::Appearance, title);
            frame.show(ui, title, |ui| self.ui_integration_controls(ui, true));
        } else {
            section(ui, SettingsTab::Appearance, title);
            self.ui_integration_controls(ui, false);
        }
    }

    fn ui_integration_controls(&mut self, ui: &mut egui::Ui, framed: bool) {
        self.ui_extension_wizard(ui);
        // Ровно две строки: расширение браузера и приложение spotify. Аддон spicetify
        // (`vgd.js`) — та же интеграция: его статус объединён со состоянием кнопок
        // (см. `ui_spotify_row`), отдельной строки у него больше нет.
        let mut content = |ui: &mut egui::Ui| {
            self.ui_extension_row(ui);
            ui_kit::SettingCard::divider(ui);
            self.ui_spotify_row(ui);
        };
        if framed {
            content(ui);
        } else {
            ui_kit::SettingCard::show(ui, content);
        }
        self.ui_extension_steps(ui);
    }

    fn browser_buttons(&mut self, ui: &mut egui::Ui) {
        let browsers = vgd::appinfo::browsers();
        let firefox = vgd::appinfo::firefox();
        if browsers.is_empty() && firefox.is_none() {
            // Ни один браузер не найден: открыть страницу за пользователя нельзя.
            // Даём оба адреса по отдельности — адрес страницы и путь папки расширения.
            ui.label(ui_kit::caption(
                tr("поддерживаемые браузеры не найдены — установите расширение вручную", "no supported browsers found — install the extension manually"),
                ui_kit::CaptionTone::Muted,
            ));
            if small_button(tr("адрес страницы", "page address"))
                .show(ui)
                .on_hover_text(
                    tr("копирует адрес страницы расширений (chrome://extensions/) в буфер обмена", "copies the extensions page address (chrome://extensions/) to the clipboard"),
                )
                .clicked()
            {
                if let Ok(mut c) = arboard::Clipboard::new() {
                    let _ = c.set_text("chrome://extensions/");
                }
                self.status = tr("адрес страницы расширений скопирован — вставьте его в адресную строку браузера, включите «режим разработчика» и перетащите папку extension (путь — кнопкой «папка»)", "extensions page address copied — paste it into your browser's address bar, turn on «developer mode» and drag in the extension folder (for its path — click «folder»)").into();
                self.ext_steps = Some(tr("браузер не найден (вручную)", "browser not found (manual install)"));
            }
            if small_button(tr("папка", "folder"))
                .show(ui)
                .on_hover_text(tr("копирует путь к папке extension в буфер обмена", "copies the extension folder path to the clipboard"))
                .clicked()
            {
                self.copy_extension_folder();
            }
            return;
        }
        if let Some(browser) = firefox {
            if small_button("firefox").show(ui).clicked() {
                self.install_firefox(&browser);
            }
        }
        for (name, exe, page) in browsers.iter().rev() {
            // Подписи браузеров — в строчных: lowercase-типографика всего приложения.
            let label: &'static str = match *name {
                "Яндекс.Браузер" => "яндекс",
                "Chrome" => "chrome",
                "Brave" => "brave",
                "Edge" => "edge",
                other => other,
            };
            if small_button(label)
                .show(ui)
                .on_hover_text(vgd::i18n::trf(
                    "установить расширение: скопирует адрес {page} — вставьте его в адресную строку браузера",
                    "install the extension: copies {page} — paste it into your browser's address bar",
                    &[("page", page)],
                ))
                .clicked()
            {
                self.install_extension(label, &exe.clone(), page);
            }
        }
        // Путь к папке extension — отдельной кнопкой: при клике на браузер в буфер
        // обмена идёт адрес страницы расширений, а не путь (см. `install_extension`).
        if small_button(tr("папка", "folder"))
            .show(ui)
            .on_hover_text(tr("копирует путь к папке extension в буфер обмена", "copies the extension folder path to the clipboard"))
            .clicked()
        {
            self.copy_extension_folder();
        }
    }

    /// Скопировать путь к папке extension (после установки — постоянная копия) в буфер обмена.
    fn copy_extension_folder(&mut self) {
        match vgd::appinfo::install_extension_files() {
            Ok(dst) => {
                if let Ok(mut c) = arboard::Clipboard::new() {
                    let _ = c.set_text(dst.display().to_string());
                }
                self.status = tr("путь папки extension скопирован — вставьте его в адресную строку Проводника или перетащите папку на страницу расширений", "extension folder path copied — paste it into file explorer's address bar or drag the folder onto the extensions page").into();
            }
            Err(e) => self.status = e,
        }
    }

    /// Мастер первого запуска: выбор браузера до появления строки в настройках.
    fn ui_extension_wizard(&mut self, ui: &mut egui::Ui) {
        let seen = ipc::extension_version()
            .or_else(|| (!self.s.ext_version.is_empty()).then(|| self.s.ext_version.clone()));
        if self.ext_wizard && seen.is_none() {
            egui::Frame::new()
                .fill(pal().ok_bg)
                .corner_radius(rad(12))
                .inner_margin(margin(14.0, 10.0))
                .show(ui, |ui| {
                    ui.label(ui_kit::text(
                        tr("поставьте расширение — на сайтах появятся кнопки ↓", "install the extension — get ↓ buttons on supported sites"),
                        ui_kit::TextRole::Body,
                    ));
                    ui.horizontal_wrapped(|ui| {
                        self.browser_buttons(ui);
                        if small_button(tr("позже", "later")).show(ui).clicked() {
                            self.ext_wizard = false;
                        }
                    });
                });
            ui.add_space(6.0);
        }
    }

    /// Одна строка: название + статус слева, компактные кнопки установки справа.
    fn ui_extension_row(&mut self, ui: &mut egui::Ui) {
        let seen = ipc::extension_version()
            .or_else(|| (!self.s.ext_version.is_empty()).then(|| self.s.ext_version.clone()));
        indexed_row(
            ui,
            tr("расширение браузера", "browser extension"),
            tr("кнопки ↓ на youtube, spotify, soundcloud, яндекс музыке, apple music, vk и других сайтах; установка в chrome, edge, яндекс браузер и firefox", "↓ buttons on youtube, spotify, soundcloud, yandex music, apple music, vk and other sites; works in chrome, edge, yandex browser and firefox"),
            Some(ui_kit::StatusBadge::new(
                if seen.is_some() {
                    ui_kit::StatusKind::Ok
                } else {
                    ui_kit::StatusKind::Neutral
                },
                if seen.is_some() {
                    tr("подключено", "connected")
                } else {
                    tr("не подключено", "disconnected")
                },
            )),
            |ui| {
                self.browser_buttons(ui);
            },
        );
    }

    fn ui_extension_steps(&mut self, ui: &mut egui::Ui) {
        if let Some(name) = self.ext_steps {
            ui.add_space(6.0);
            egui::Frame::new()
                .fill(pal().ok_bg)
                .corner_radius(rad(12))
                .inner_margin(margin(12.0, 8.0))
                .show(ui, |ui| {
                    let firefox = name == "Firefox";
                    // Метка могла быть создана до смены языка — понимаем обе формы.
                    let manual = name.contains("(вручную)") || name.contains("(manual");
                    let steps: &[&str] = if firefox {
                        &[
                            tr("1. подтвердите «добавить» в firefox;", "1. choose «add» in firefox;"),
                            tr("2. разрешите доступ к сайтам;", "2. allow access to sites;"),
                            tr("3. при первом запуске разрешите открытие ссылок vgd://.", "3. allow vgd:// links to open the first time you're asked."),
                        ]
                    } else if manual {
                        &[
                            tr("1. вставьте скопированный адрес (chrome://extensions/) в адресную строку браузера;", "1. paste the copied address (chrome://extensions/) into your browser's address bar;"),
                            tr("2. включите «режим разработчика»;", "2. turn on «developer mode»;"),
                            tr("3. нажмите «папка» выше и перетащите папку extension на страницу расширений.", "3. click «folder» above and drag the extension folder onto the extensions page."),
                        ]
                    } else {
                        &[
                            tr("1. вставьте скопированный адрес в адресную строку браузера (chromium не открывает chrome:// извне);", "1. paste the copied address into your browser's address bar (chromium won't open chrome:// links from other apps);"),
                            tr("2. включите «режим разработчика»;", "2. turn on «developer mode»;"),
                            tr("3. нажмите «папка» выше и перетащите папку extension на страницу расширений (если расширение уже было — обновите его).", "3. click «folder» above and drag the extension folder onto the extensions page (if it's already installed — update it)."),
                        ]
                    };
                    let header = if manual {
                        tr("установка расширения вручную", "manual extension install").to_string()
                    } else {
                        vgd::i18n::trf("установка в {name}", "install in {name}", &[("name", name)])
                    };
                    ui.label(ui_kit::text(header, ui_kit::TextRole::Body));
                    for step in steps {
                        ui.add(
                            egui::Label::new(ui_kit::caption(*step, ui_kit::CaptionTone::Muted))
                                .wrap(),
                        );
                    }
                    if small_button(tr("понятно, скрыть", "ok, hide")).show(ui).clicked() {
                        self.ext_steps = None;
                    }
                });
        }
    }

    /// Строка «приложение spotify» — вся интеграция Spicetify (`vgd.js`) в одной строке.
    /// Статус объединяется по приоритету: кнопок нет → «не установлено»; кнопки на месте,
    /// но `%APPDATA%\spicetify\Extensions\vgd.js` отличается от вшитого `EXTENSION_JS` →
    /// «нужно обновить»; кнопки на месте и аддон совпадает → «актуально».
    /// «обновить» и «переустановить» делают одно и то же: свежий `vgd.js` + `spicetify apply`.
    fn ui_spotify_row(&mut self, ui: &mut egui::Ui) {
        use vgd::spotify_app::Status;
        let now = ui.input(|i| i.time);
        // Оба статуса (кнопки и сверка аддона) читаются вместе и не чаще раза в 3 с.
        let id = egui::Id::unique("spotify-status");
        let cached: Option<(f64, u8, u8)> = ui.data(|data| data.get_temp(id));
        let (status, addon) = match cached {
            Some((time, status, addon)) if now - time < 3.0 => (status, addon),
            _ => {
                let status = vgd::spotify_app::status() as u8;
                let addon = match vgd::spotify_app::extension_match() {
                    Some(true) => 1,
                    Some(false) => 2,
                    None => 0,
                };
                ui.data_mut(|data| data.insert_temp(id, (now, status, addon)));
                (status, addon)
            }
        };
        let status = [Status::NoSpotify, Status::Store, Status::Off, Status::On][status as usize];
        let fresh = addon == 1; // vgd.js совпадает со вшитым в программу
        let (text, kind, primary, refresh) = match status {
            Status::On if fresh => (tr("актуально", "up to date"), ui_kit::StatusKind::Ok, tr("переустановить", "reinstall"), true),
            Status::On => (tr("нужно обновить", "update needed"), ui_kit::StatusKind::Warn, tr("обновить", "update"), true),
            Status::Off => (
                tr("не установлено", "not installed"),
                ui_kit::StatusKind::Neutral,
                tr("установить", "install"),
                false,
            ),
            Status::NoSpotify => (
                tr("spotify не найден", "spotify missing"),
                ui_kit::StatusKind::Neutral,
                tr("установить", "install"),
                false,
            ),
            Status::Store => (
                tr("microsoft store не поддерживается", "store unsupported"),
                ui_kit::StatusKind::Error,
                tr("установить", "install"),
                false,
            ),
        };
        indexed_row(
            ui,
            tr("приложение spotify", "spotify app"),
            tr("кнопки скачивания в интерфейсе spotify через spicetify: аддон vgd.js сверяется со встроенным в программу и обновляется без переустановки всего spicetify; после обновления spotify кнопки возвращаются сами", "download buttons in spotify via spicetify: vgd.js is checked against the bundled add-on and updated without reinstalling spicetify; the buttons come back automatically after spotify updates"),
            Some(ui_kit::StatusBadge::new(kind, text)),
            |ui| {
                if self.s.spotify_app && small_button(tr("не следить", "stop monitoring")).show(ui).clicked() {
                    self.s.spotify_app = false;
                    if let Ok(exe) = std::env::current_exe() {
                        vgd::spotify_app::set_autorepair(false, &exe);
                    }
                }
                let can = !self.side_task && matches!(status, Status::On | Status::Off);
                if small_button(primary).enabled(can).show(ui).clicked() && can {
                    self.side_task = true;
                    let (tx, ctx) = (self.tx.clone(), ui.ctx().clone());
                    if refresh {
                        // Единое действие «обновить»/«переустановить»:
                        // перезапись свежего vgd.js + spicetify apply.
                        self.status = tr("обновляю аддон spicetify…", "updating the spicetify add-on…").into();
                        std::thread::spawn(move || {
                            let log_tx = tx.clone();
                            let result = vgd::spotify_app::refresh_extension(&|message| {
                                let _ = log_tx.send(Event::Log(message));
                            });
                            let _ = tx.send(Event::Status(match result {
                                Ok(()) => tr("аддон spicetify обновлён", "spicetify add-on updated").into(),
                                Err(error) => format!("spicetify: {error}"),
                            }));
                            ctx.request_repaint();
                        });
                    } else {
                        // Полная установка: spicetify + vgd.js + apply (spotify перезапустится).
                        self.status = tr("ставлю кнопки в spotify (spotify перезапустится)…", "installing download buttons in spotify (spotify will restart)…").into();
                        std::thread::spawn(move || {
                            let log_tx = tx.clone();
                            let result = vgd::spotify_app::install(true, &|message| {
                                let _ = log_tx.send(Event::Log(message));
                            });
                            let _ = tx.send(Event::SpotifyDone(result));
                            ctx.request_repaint();
                        });
                    }
                }
            },
        );
    }

    fn ui_list_accounts(&mut self, ui: &mut egui::Ui, extension: bool) {
        let title = tr("витрины только со списками треков", "tracklist-only services");
        let frame = ui_kit::SectionFrame::load("tracklist_services");
        let framed = frame.is_some();
        if framed {
            set_group(SettingsTab::Accounts, title);
        } else {
            section(ui, SettingsTab::Accounts, title);
        }
        let force = SET_FORCE_OPEN.with(|force| force.get());
        let mut open = force || self.settings_ui.lists_open;
        let mut disclosure = |ui: &mut egui::Ui| ui_kit::Disclosure::show(
            ui,
            egui::Id::unique("settings-list-accounts"),
            tr("показать список сервисов", "show services"),
            &mut open,
            |ui| {
                let rows = |ui: &mut egui::Ui| {
                    for (index, account) in vgd::accounts::ACCOUNTS
                        .iter()
                        .filter(|account| !account.audio)
                        .enumerate()
                    {
                        if index > 0 {
                            ui_kit::SettingCard::divider(ui);
                        }
                        let label = vgd::accounts::account_name(account.key).to_lowercase();
                        indexed_row(
                            ui,
                            &label,
                            acc_gives(account.key),
                            Some(ui_kit::StatusBadge::new(
                                if extension {
                                    ui_kit::StatusKind::Neutral
                                } else {
                                    ui_kit::StatusKind::Warn
                                },
                                if extension {
                                    tr("через браузер", "in browser")
                                } else {
                                    tr("нужно расширение", "extension needed")
                                },
                            )),
                            |ui| {
                                if small_button(tr("открыть", "open")).show(ui).clicked() {
                                    vgd::appinfo::open_url(list_site(account.key));
                                }
                            },
                        );
                    }
                };
                if framed {
                    rows(ui);
                } else {
                    ui_kit::SettingCard::show(ui, rows);
                }
            },
        );
        if let Some(frame) = frame {
            frame.show(ui, title, |ui| { disclosure(ui); });
        } else {
            disclosure(ui);
        }
        if !force {
            self.settings_ui.lists_open = open;
        }
    }

    fn ui_settings_appearance(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        setting_group(ui, SettingsTab::Appearance, "about_vgd", tr("о программе", "about"), |ui| {
            let repo = format!("https://github.com/{}", vgd::update::REPO);
            indexed_row_with_keywords(ui, tr("расширение для браузера", "browser add-on"),
                tr("официальная папка проекта и мастер установки", "official project folder and setup wizard"),
                "расширение extension browser download скачать", |ui| {
                    if small_button(tr("установить", "install")).show(ui).clicked() {
                        self.settings_ui.extension_jump_pending = true;
                    }
                    if small_button("github").show(ui).clicked() {
                        vgd::appinfo::open_url(&format!("{repo}/tree/main/extension"));
                    }
                });
            ui_kit::SettingCard::divider(ui);
            indexed_row_with_keywords(ui, tr("автор · vivegass", "credits · vivegass"),
                tr("репозиторий very good downloader", "very good downloader repository"),
                "автор credits author проект project github", |ui| {
                    if small_button(tr("проект", "project")).show(ui).clicked() {
                        vgd::appinfo::open_url(&repo);
                    }
                });
        });
        setting_group(ui, SettingsTab::Appearance, "language", tr("язык", "language"), |ui| {
            indexed_row(
                ui,
                tr("язык", "language"),
                // Поиск обязан находить строку и по русским, и по английским словам.
                "язык language интерфейс interface русский russian english localization locale системный system",
                None,
                |ui| {
                    // «русский» и «english» всегда на родном языке: из любого языка
                    // пользователь узнает, куда вернуться.
                    let options: Vec<(UiLang, String)> = vec![
                        (UiLang::System, tr("системный", "system").to_string()),
                        (UiLang::Ru, "русский".to_string()),
                        (UiLang::En, "english".to_string()),
                    ];
                    let mut current = self.s.language;
                    if ui_kit::SegmentedControl::show(ui, &mut current, &options) {
                        self.s.language = current;
                        // Атомарный резолвер меняет язык сразу: следующие строки
                        // этого же кадра egui рисуются уже на новом языке.
                        vgd::i18n::set(current);
                        ctx.request_repaint();
                    }
                },
            );
        });
        setting_group(ui, SettingsTab::Appearance, "interface_scale", tr("масштаб интерфейса", "interface scale"), |ui| {
            indexed_row(
                ui,
                tr("масштаб", "scale"),
                tr("размер интерфейса в обычном окне", "interface size in a regular window"),
                None,
                |ui| {
                    let options: Vec<(u32, String)> = [80_u32, 90, 100, 110, 125, 150]
                        .iter()
                        .map(|value| (*value, format!("{value}%")))
                        .collect();
                    let mut current = (self.s.ui_scale * 100.0).round() as u32;
                    if ui_kit::SegmentedControl::show(ui, &mut current, &options) {
                        self.s.ui_scale = current as f32 / 100.0;
                        self.pending_zoom = Some(self.s.ui_scale);
                    }
                },
            );
            ui_kit::SettingCard::divider(ui);
            indexed_row(
                ui,
                tr("подстраивать масштаб под окно", "scale to window size"),
                tr("узкое окно — мельче, развёрнутое — крупнее; выключено — фиксированный масштаб", "narrow window — smaller ui, maximized window — larger ui; off — fixed scale"),
                None,
                |ui| {
                    ui_kit::Switch::show(ui, &mut self.s.auto_scale);
                },
            );
        });
        let title = tr("оформление", "appearance");
        let frame = ui_kit::SectionFrame::load("appearance");
        if frame.is_some() {
            set_group(SettingsTab::Appearance, title);
        } else {
            section(ui, SettingsTab::Appearance, title);
        }
        self.ui_appearance(ui, title, frame);
        self.ui_integrations(ui);
        setting_group(ui, SettingsTab::Appearance, "updates", tr("обновления", "updates"), |ui| {
            let version = format!("yt-dlp {}", self.ytdlp);
            indexed_row(
                ui,
                &version,
                tr("если видео перестали скачиваться, обновите yt-dlp", "if videos stop downloading, update yt-dlp"),
                None,
                |ui| {
                    if small_button(tr("обновить", "update"))
                        .enabled(!self.side_task && !self.busy())
                        .show(ui)
                        .clicked()
                    {
                        self.update_ytdlp(ctx);
                    }
                },
            );
            self.ui_update_rows(ui);
        });
    }
}

#[cfg(test)]
thread_local! {
    static TELEGRAM_ROWS: std::cell::RefCell<Vec<egui::Rect>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn telegram_row(ui: &mut egui::Ui, label: &str, tip: &str, keywords: &str, badge: Option<ui_kit::StatusBadge<'_>>, add: impl FnOnce(&mut egui::Ui)) {
    let top = ui.cursor().top();
    indexed_row_inner(ui, label, tip, None, badge, keywords, add);
    #[cfg(test)]
    TELEGRAM_ROWS.with(|rows| rows.borrow_mut().push(egui::Rect::from_min_max(
        egui::pos2(ui.min_rect().left(), top),
        egui::pos2(ui.max_rect().right(), ui.cursor().top()),
    )));
    #[cfg(not(test))]
    let _ = top;
}

fn telegram_settings(ui: &mut egui::Ui, s: &mut Settings, state: &mut TelegramUi) {
    let indexing = SET_INDEX.with(|index| index.borrow().is_some());
    if !indexing && !state.initialized {
        state.api_id = s.telegram_api_id.map(|id| id.to_string()).unwrap_or_default();
        state.channels = s.telegram_custom_channels.join(", ");
        state.initialized = true;
        if vgd::accounts::telegram_dir().join("telegram.session").is_file() {
            state.local_session = true;
            state.start(ui.ctx(), TelegramUi::check_status);
        }
    }
    if !indexing {
        state.poll(ui.ctx());
    }
    let busy = state.receiver.is_some();
    let signed_in = state.phase == TelegramPhase::SignedIn;
    let (connected, disconnected) = vgd::i18n::telegram_connection_labels();
    let account = if signed_in {
        state.account.as_ref().map(|name| format!("@{}", name.trim_start_matches('@').to_lowercase()))
            .unwrap_or_else(|| connected.into())
    } else {
        disconnected.into()
    };
    let badge = |ready, label| ui_kit::StatusBadge::new(
        if ready { ui_kit::StatusKind::Ok } else { ui_kit::StatusKind::Neutral }, label,
    );
    let check = tr("проверить", "check");
    telegram_row(ui, "telegram",
        tr("вход по qr или номеру телефона; свои api ключи в панели входа", "sign in by qr or phone; personal api credentials are in the sign-in panel"),
        "телеграм аккаунт телефон код ключи вход выход account phone code credentials login logout 2fa",
        Some(badge(signed_in, &account)), |ui| {
            if signed_in || state.local_session {
                if small_button(tr("выйти на устройстве", "sign out locally")).enabled(!busy).show(ui).clicked() {
                    state.start(ui.ctx(), |f| match f.logout() {
                        Ok(()) => TelegramResult::LoggedOut,
                        Err(error) => TelegramResult::Error(error),
                    });
                }
                if small_button(check).enabled(!busy).show(ui).clicked() {
                    state.start(ui.ctx(), TelegramUi::check_status);
                }
            } else {
                let label = if state.login_open { tr("свернуть", "collapse") } else { tr("войти", "sign in") };
                if small_button(label).enabled(!busy || state.auth_active).show(ui).clicked() {
                    if state.login_open && state.auth_active {
                        state.cancel(ui.ctx());
                    } else {
                        state.login_open = !state.login_open;
                        if state.login_open {
                            state.start_qr(ui.ctx());
                        }
                    }
                }
            }
        });
    let panel_visible = state.login_open && !signed_in && !indexing;
    if panel_visible {
        ui.indent("telegram-login", |ui| telegram_login_panel(ui, s, state));
    }
    ui_kit::SettingCard::divider(ui);
    telegram_row(ui, tr("режим поиска", "search mode"),
        tr("искать в каналах, через бота или обоими способами", "search channels, use the bot, or enable both"),
        "поиск каналы бот search channels deezload bot", None, |ui| {
            let mut modes = [
                (tr("каналы", "channels"), s.telegram_channels_enabled),
                (tr("бот deezload", "deezload bot"), s.telegram_bot_enabled),
            ];
            ui.horizontal(|ui| ui_kit::FilterChips::show(ui, &mut modes));
            s.telegram_channels_enabled = modes[0].1;
            s.telegram_bot_enabled = modes[1].1;
        });
    ui_kit::SettingCard::divider(ui);
    telegram_row(ui, tr("свои каналы", "custom channels"),
        tr("имена или ссылки через запятую; избранное тоже участвует в поиске", "names or links separated by commas; saved messages are also searched"),
        "каналы избранное channels custom saved messages", None, |ui| {
            if ui.add_sized([dens(155.0), dens(28.0)], egui::TextEdit::singleline(&mut state.channels)).changed() {
                s.telegram_custom_channels = state.channels.split(',').map(str::trim)
                    .filter(|value| !value.is_empty()).map(str::to_owned).collect();
            }
        });
    ui_kit::SettingCard::divider(ui);
    telegram_row(ui, tr("архив flac music", "flac music archive"),
        tr("вступите по приглашению и проверьте доступ; резервная ссылка — в подсказке кнопки", "join by invitation and check access; the backup link is in the button tooltip"),
        "архив archive flac join вступить tgstat", Some(badge(state.archive_connected,
            if state.archive_connected { connected } else { disconnected })), |ui| {
            let check_response = small_button(check).enabled(!busy && signed_in).show(ui);
            if check_response.clicked() {
                state.start(ui.ctx(), |f| match f.check_private_archive() {
                    Ok(connected) => TelegramResult::Archive(connected),
                    Err(error) => TelegramResult::Error(error),
                });
            }
            let reserve = |ui: &mut egui::Ui| {
                ui.hyperlink_to(tr("резерв: tgstat", "backup: tgstat"), "https://tgstat.ru");
            };
            if state.archive_connected {
                check_response.on_hover_ui(reserve);
            } else {
                let join = small_button(tr("вступить", "join")).show(ui);
                if join.clicked() {
                    vgd::appinfo::open_url("https://t.me/+znafqvGCHmMyM2Vi");
                }
                join.on_hover_ui(reserve);
            }
        });
    ui_kit::SettingCard::divider(ui);
    telegram_row(ui, tr("бот deezload", "deezload bot"),
        tr("нажмите start в боте, затем настройте flac", "press start in the bot, then configure flac"),
        "бот bot flac deezload настройки configure", Some(badge(state.bot_configured,
            if state.bot_configured { tr("flac готов", "flac ready") } else { tr("не настроен", "not configured") })), |ui| {
            if small_button(tr("настроить", "configure")).enabled(!busy && signed_in).show(ui).clicked() {
                state.start(ui.ctx(), |f| match f.configure_bot_flac(true) {
                    Ok(result) => TelegramResult::Bot(result),
                    Err(error) => TelegramResult::Error(error),
                });
                state.busy_label = Some(tr("жду ответ deezload и проверяю flac…", "waiting for deezload and checking flac…"));
            }
            if small_button(tr("открыть", "open")).show(ui).clicked() {
                vgd::appinfo::open_url("tg://resolve?domain=deezload2bot");
            }
        });
    if !panel_visible {
        telegram_work_label(ui, state);
    }
}

fn telegram_login_panel(ui: &mut egui::Ui, s: &mut Settings, state: &mut TelegramUi) {
    let busy = state.receiver.is_some();
    let qr_side = dens(110.0).min(ui.available_width());
    ui.horizontal_top(|ui| {
        if state.phase == TelegramPhase::Phone {
            state.show_qr(ui, qr_side);
        }
        ui.vertical(|ui| {
            let (password_label, password_hint) = vgd::i18n::telegram_cloud_password_labels();
            let (field, label, action) = match state.phase {
                TelegramPhase::Phone => (&mut state.phone, tr("телефон", "phone"), tr("получить код", "send code")),
                TelegramPhase::Code => (&mut state.code, tr("код", "code"), tr("подтвердить", "confirm")),
                TelegramPhase::Password => (&mut state.password, password_label, tr("подтвердить", "confirm")),
                TelegramPhase::SignedIn => return,
            };
            if state.phase == TelegramPhase::Phone {
                ui.label(ui_kit::caption(tr("отсканируйте qr в настройках устройств telegram", "scan the qr in telegram device settings"), ui_kit::CaptionTone::Muted));
            }
            ui.label(ui_kit::caption(label, ui_kit::CaptionTone::Muted));
            ui.add(egui::TextEdit::singleline(field).password(state.phase != TelegramPhase::Phone)
                .desired_width(dens(145.0).min(ui.available_width())));
            if state.phase == TelegramPhase::Password {
                ui.label(ui_kit::caption(password_hint, ui_kit::CaptionTone::Muted));
            }
            if small_button(action).enabled(!busy && !field.trim().is_empty()).show(ui).clicked() {
                let value = field.clone();
                let phone = state.phase == TelegramPhase::Phone;
                let password = state.phase == TelegramPhase::Password;
                if !phone { field.clear(); }
                state.auth_active = true;
                state.stop_qr();
                state.start(ui.ctx(), move |f| {
                    if phone {
                        return match f.cancel_qr().and_then(|_| f.request_phone_code(value.trim().into())) {
                            Ok(()) => TelegramResult::CodeSent,
                            Err(error) => TelegramResult::Error(error),
                        };
                    }
                    match if password { f.submit_password(value) } else { f.submit_code(value) } {
                        Ok(auth) => TelegramResult::Auth(auth),
                        Err(error) => TelegramResult::Error(error),
                    }
                });
                if password {
                    state.busy_label = Some(tr("проверяю облачный пароль… подождите", "checking the cloud password… please wait"));
                }
            }
            if state.auth_active && small_button(tr("отмена", "cancel")).show(ui).clicked() {
                state.cancel(ui.ctx());
            }
        });
    });
    if state.phase != TelegramPhase::Password {
        ui.horizontal_wrapped(|ui| {
            if small_button(tr("свои api ключи", "personal api credentials")).show(ui).clicked() {
                state.credentials_open = !state.credentials_open;
            }
            if s.telegram_api_id.is_some_and(|id| id > 0) && !s.telegram_api_hash.trim().is_empty() {
                ui_kit::StatusBadge::ok(tr("свои ключи заданы", "personal credentials set")).show(ui);
            }
        });
        if state.credentials_open {
            ui.label(ui_kit::caption(tr("если в сборке нет ключей, укажите свои с my.telegram.org — они хранятся локально", "if the build has no api credentials, enter your own from my.telegram.org — they are stored locally"), ui_kit::CaptionTone::Muted));
            if ui.add(egui::TextEdit::singleline(&mut state.api_id).password(true).hint_text("api_id").desired_width(dens(145.0))).changed() {
                s.telegram_api_id = state.api_id.trim().parse::<i32>().ok().filter(|id| *id > 0);
            }
            ui.add(egui::TextEdit::singleline(&mut s.telegram_api_hash).password(true).hint_text("api_hash").desired_width(dens(145.0)));
        }
    }
    telegram_work_label(ui, state);
}

fn telegram_work_label(ui: &mut egui::Ui, state: &TelegramUi) {
    let message = match state.busy_label {
        Some(label) => label,
        None => state.status.as_str(),
    };
    if !message.is_empty() {
        ui.label(ui_kit::caption(message, ui_kit::CaptionTone::Muted));
    }
}

#[cfg(test)]
mod telegram_ui_tests {
    use super::*;

    #[test]
    fn telegram_ui_phone_bridge_qr_uploads_once() {
        let ctx = egui::Context::default();
        let mut qr = LanPairingQr {
            ips: vec!["192.0.2.1".into()],
            uri: "vgd://pair?d=fixture".into(),
            created: std::time::Instant::now(),
            texture: None,
        };
        let mut render = || ctx.run_pass(egui::RawInput::default(), &mut |ctx: &egui::Context| {
            let mut ui = egui::Ui::new(ctx.clone(), egui::Id::unique("cached-bridge-qr"), egui::UiBuilder::new());
            qr.show(&mut ui, 168.0);
        });
        let mut first = render();
        let mut second = render();
        let texture = qr.texture.as_ref().unwrap().id();
        let uploaded = first.textures_delta.set.iter().any(|(id, _)| *id == texture);
        let reuploaded = second.textures_delta.set.iter().any(|(id, _)| *id == texture);
        first.textures_delta.clear();
        second.textures_delta.clear();
        assert!(uploaded);
        assert!(!reuploaded);
    }

    fn render(ctx: &egui::Context, state: &mut TelegramUi, settings: &mut Settings, indexing: bool) -> (Vec<egui::Rect>, Vec<(String, String, String, String)>) {
        TELEGRAM_ROWS.with(|rows| rows.borrow_mut().clear());
        SET_INDEX.with(|index| *index.borrow_mut() = if indexing { Some(Vec::new()) } else { None });
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(560.0, 2400.0))),
            ..Default::default()
        };
        let mut output = ctx.run_pass(input, &mut |ctx: &egui::Context| {
            let mut root = egui::Ui::new(ctx.clone(), egui::Id::unique("telegram-test"), egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(560.0, 2400.0))));
            egui::CentralPanel::default().show(&mut root, |ui| {
                ui_kit::SettingCard::show(ui, |ui| telegram_settings(ui, settings, state));
            });
        });
        output.textures_delta.clear();
        let rows = TELEGRAM_ROWS.with(|rows| std::mem::take(&mut *rows.borrow_mut()));
        let index = SET_INDEX.with(|index| index.borrow_mut().take()).unwrap_or_default();
        (rows, index)
    }

    #[test]
    fn telegram_ui_560_layout_and_bilingual_search() {
        let ctx = egui::Context::default();
        let mut settings = Settings::default();
        let mut state = TelegramUi { initialized: true, ..Default::default() };
        assert_eq!(render(&ctx, &mut state, &mut settings, false).0.len(), 5);
        state.login_open = true;
        state.set_qr(vgd::telegram_dl::TelegramQrChallenge {
            url: "tg://login?token=fixture".into(),
            expires_in_seconds: 60,
        });
        for expanded in [false, true] {
            state.credentials_open = expanded;
            let (rows, _) = render(&ctx, &mut state, &mut settings, false);
            assert_eq!(rows.len(), 5);
            for rect in &rows {
                assert!(rect.left() >= 0.0 && rect.right() <= 560.0, "{rect:?}");
            }
            for pair in rows.windows(2) {
                assert!(pair[0].bottom() <= pair[1].top(), "overlapping rows: {pair:?}");
            }
        }
        let texture_id = state.qr_texture.as_ref().expect("QR texture").id();
        render(&ctx, &mut state, &mut settings, false);
        assert_eq!(state.qr_texture.as_ref().map(egui::TextureHandle::id), Some(texture_id));
        state.auth(vgd::telegram_dl::TelegramAuthState::SignedIn);
        state.account = Some("long_telegram_username_123456789".into());
        state.archive_connected = true;
        state.bot_configured = true;
        let (rows, _) = render(&ctx, &mut state, &mut settings, false);
        assert_eq!(rows.len(), 5);
        assert!(rows.iter().all(|rect| rect.left() >= 0.0 && rect.right() <= 560.0));
        for lang in [UiLang::Ru, UiLang::En] {
            vgd::i18n::set(lang);
            let (_, rows) = render(&ctx, &mut state, &mut settings, true);
            let found = rows.iter().find(|(_, label, _, _)| label == "telegram").expect("account row");
            let hay = format!("{} {} {}", found.1, found.2, found.3).to_lowercase();
            assert!(hay.contains("ключи") && hay.contains("credentials"));
            assert!(rows.iter().all(|(_, label, tip, _)| *label == label.to_lowercase() && *tip == tip.to_lowercase()));
        }
        vgd::i18n::set(UiLang::Ru);
    }

    #[test]
    fn telegram_ui_auth_state_and_qr_expiry() {
        let mut state = TelegramUi::default();
        state.code = "secret".into();
        state.set_qr(vgd::telegram_dl::TelegramQrChallenge { url: "tg://login?token=secret".into(), expires_in_seconds: 0 });
        state.poll(&egui::Context::default());
        assert!(state.qr.is_none());
        state.auth(vgd::telegram_dl::TelegramAuthState::PasswordRequired);
        assert!(state.phase == TelegramPhase::Password);
        assert!(state.qr_updates.is_none());
        assert!(state.qr_texture.is_none());
        state.auth(vgd::telegram_dl::TelegramAuthState::SignedIn);
        assert!(state.phase == TelegramPhase::SignedIn);
    }
}

// ---------- QR пары с телефоном ----------

/// Один пиксель на модуль, плюс тихая зона; egui масштабирует без сглаживания.
fn qr_texture(ctx: &egui::Context, name: &str, payload: &str) -> Option<egui::TextureHandle> {
    let code = qrcode::QrCode::new(payload.as_bytes()).ok()?;
    let quiet = 4usize;
    let width = code.width() + quiet * 2;
    let mut pixels = vec![Color32::WHITE; width * width];
    for (i, color) in code.to_colors().into_iter().enumerate() {
        if color == qrcode::Color::Dark {
            let (x, y) = (i % code.width() + quiet, i / code.width() + quiet);
            pixels[y * width + x] = Color32::BLACK;
        }
    }
    Some(ctx.load_texture(name, egui::ColorImage::new([width, width], pixels), egui::TextureOptions::NEAREST))
}
