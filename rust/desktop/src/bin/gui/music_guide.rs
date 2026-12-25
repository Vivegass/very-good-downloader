//! Шпаргалка по источникам и качеству музыки.
//!
//! Три точки входа на главном экране (плашка готовности, чип `? гид`,
//! кнопка на вкладке «аккаунты и доступ») и одно модальное окно с тремя
//! карточками источников. Живые статусы берутся из `vgd::accounts` и
//! `Settings`. Сигнатуры зафиксированы контрактом (`.swarm-presets/CONTRACT.md`),
//! вызовы на главном экране делает воркер 2.
// Публичное API для воркера 2 (плашка, чип) до его интеграции висит неиспользованным.
#![allow(dead_code)]

use super::*;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use vgd::accounts::ReadinessSummary;
use vgd::i18n::tr;

/// Что пользователь попросил из плашки, чипа или модального окна.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GuideIntent {
    /// ничего не менять
    None,
    /// открыть шпаргалку
    Open,
    /// закрыть шпаргалку
    Close,
    /// перейти в «настройки → аккаунты и доступ» к строке источника
    /// (ключ из `accounts::SOURCES` / `accounts::BASE_SOURCES`)
    GoAccounts(&'static str),
}

/// Плашка под строкой пресетов:
/// `источники: готовы X из 5 основных · [ как выжать максимум? ] [×]`.
/// Возвращает `Open` по кнопке-ссылке и `Dismiss` — по крестику.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BannerEvent {
    None,
    Open,
    Dismiss,
}

// ---------- общее состояние открытия ----------

/// Единая точка правды: открыто ли модальное окно. Сюда пишут и
/// `request_open()` изнутри (вкладка аккаунтов), и флаг `open` воркера 2 —
/// поэтому окно открывается и от флага главного экрана, и от кнопки настроек.
static OPEN: AtomicBool = AtomicBool::new(false);
/// Кадр, в котором модальное окно уже рисовалось: страховка от двойного
/// вызова `show_modal` (главный экран + вкладка аккаунтов) в одном кадре.
static SHOWN_FRAME: AtomicU64 = AtomicU64::new(f64::NAN.to_bits());

/// Попросить открыть шпаргалку из любого места (например, из настроек).
pub(crate) fn request_open() {
    OPEN.store(true, Ordering::Relaxed);
}

/// Открыта ли шпаргалка прямо сейчас.
pub(crate) fn is_open() -> bool {
    OPEN.load(Ordering::Relaxed)
}

fn close() {
    OPEN.store(false, Ordering::Relaxed);
}

// ---------- плашка готовности ----------

pub(crate) fn readiness_banner(
    ui: &mut egui::Ui,
    s: &Settings,
    summary: &ReadinessSummary,
) -> BannerEvent {
    // Воркер 2 сам решает, показывать ли плашку; здесь та же страховка,
    // чтобы скрытая пользователем плашка не всплыла при полной готовности.
    if s.guide_dismissed && summary.ready >= 2 {
        return BannerEvent::None;
    }
    let mut event = BannerEvent::None;
    ui.horizontal(|ui| {
        ui.label(ui_kit::caption(
            vgd::i18n::trf(
                "источники: готовы {n} из {total} основных",
                "sources: {n} of {total} core ready",
                &[
                    ("n", &summary.ready.to_string()),
                    ("total", &summary.total.to_string()),
                ],
            ),
            ui_kit::CaptionTone::Muted,
        ));
        ui.label(ui_kit::caption("·", ui_kit::CaptionTone::Faint));
        if link(ui, tr("как выжать максимум?", "how do i get the best quality?")).clicked() {
            event = BannerEvent::Open;
        }
        if icon_button(ui, I_CLOSE, tr("скрыть плашку", "hide banner")).clicked() {
            event = BannerEvent::Dismiss;
        }
    });
    event
}

// ---------- чип на главном экране ----------

/// Мини-чип `? гид` слева от кнопки папки (когда плашка скрыта).
/// `true` — пользователь попросил открыть шпаргалку.
pub(crate) fn guide_chip(ui: &mut egui::Ui) -> bool {
    // `?` в обычном тексте: в значковом шрифте Segoe MDL2 ASCII `?` отсутствует —
    // иконкой он рисуется квадратиком (тофу).
    ui_kit::Button::new(tr("? гид", "? guide"))
        .variant(ui_kit::ButtonVariant::Tonal)
        .size(ui_kit::ButtonSize::Small)
        .tooltip(tr("шпаргалка по источникам и качеству", "guide to sources and quality"))
        .show(ui)
        .clicked()
}

// ---------- кнопка на вкладке аккаунтов ----------

/// Кнопка `? какие аккаунты нужны` в верхней части вкладки «аккаунты и доступ».
/// `true` — открыть шпаргалку.
pub(crate) fn accounts_button(ui: &mut egui::Ui) -> bool {
    // `?` в обычном тексте — по той же причине, что и у `guide_chip`.
    ui_kit::Button::new(tr("? какие аккаунты нужны", "? which accounts do i need"))
        .variant(ui_kit::ButtonVariant::Tonal)
        .size(ui_kit::ButtonSize::Small)
        .tooltip(tr("шпаргалка по источникам и качеству", "guide to sources and quality"))
        .show(ui)
        .clicked()
}

// ---------- модальное окно ----------

/// Модальное окно «Шпаргалка по источникам и качеству».
/// `open` — флаг видимости: функция сама ставит его в `false`, когда окно закрыли.
pub(crate) fn show_modal(ctx: &egui::Context, s: &Settings, open: &mut bool) -> GuideIntent {
    // Флаг главного экрана принимаем: воркер 2 открыл окно на своей стороне.
    if *open {
        OPEN.store(true, Ordering::Relaxed);
    }
    // В одном кадре окно должно рисоваться один раз (главный экран и вкладка
    // аккаунтов могут звать show_modal параллельно) — второй вызов только
    // синхронизирует флаг вызывающего. Время кадра внутри кадра неизменно.
    let now = ctx.time().to_bits();
    if SHOWN_FRAME.load(Ordering::Relaxed) == now {
        *open = OPEN.load(Ordering::Relaxed);
        return GuideIntent::None;
    }
    if !OPEN.load(Ordering::Relaxed) {
        *open = false;
        return GuideIntent::None;
    }
    SHOWN_FRAME.store(now, Ordering::Relaxed);

    let screen = ctx.content_rect();
    let width = dens(520.0).min((screen.width() - pad(24.0)).max(dens(280.0)));
    // Плашка над контентом ≈ шапка + разделители; контент скроллится.
    let scroll_h = dens(620.0)
        .min(screen.height() - dens(160.0))
        .max(dens(200.0));

    let mut closed = false;
    let mut target: Option<&'static str> = None;

    let modal = egui::Modal::new(egui::Id::unique("vgd_music_guide"))
        .backdrop_color(Color32::from_black_alpha(120))
        .frame(
            egui::Frame::new()
                .fill(pal().window)
                .stroke(Stroke::new(1.0, pal().border))
                .corner_radius(rad(12))
                .inner_margin(margin(16.0, 12.0))
                .shadow(card_shadow()),
        )
        .show(ctx, |ui| {
            ui.set_width(width);

            // заголовок и крестик на одной оси
            ui.horizontal(|ui| {
                ui.label(ui_kit::text(
                    tr("шпаргалка по источникам и качеству", "guide to sources and quality"),
                    ui_kit::TextRole::PageTitle,
                ));
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if icon_button(ui, I_CLOSE, tr("закрыть", "close")).clicked() {
                        closed = true;
                    }
                });
            });
            ui.add_space(ui_kit::Spacing::current().sm);

            egui::ScrollArea::vertical()
                .id_salt("vgd_guide_content")
                .auto_shrink([false, true])
                .max_height(scroll_h)
                .show_auto(ui, |ui| {
                    guide_card(ui, tr("база на каждый день — быстро и без заморочек (средний / высокий)", "everyday picks — fast and easy (medium / high)"), |ui| {
                        // вк: вход есть, но галочка может быть выключена
                        let logged = vgd::vk::logged_in();
                        source_row(
                            ui,
                            tr("вк", "vk"),
                            tr("находит 70%+ любых треков, ремиксов и русской сцены за ~8 сек. лучшая база для старта.", "finds 70%+ of tracks, including remixes and russian releases in ~8 sec. start here."),
                            if vgd::accounts::active(s, "vk") {
                                SourceStatus::Ready(tr("✓ активен", "✓ active"))
                            } else if logged {
                                SourceStatus::Off(tr("выключено", "off"))
                            } else {
                                SourceStatus::Action(tr("войти", "sign in"), "vk")
                            },
                            &mut target,
                        );
                        ui_kit::SettingCard::divider(ui);
                        let logged = vgd::yandex_acc::logged_in();
                        source_row(
                            ui,
                            tr("яндекс музыка", "yandex music"),
                            tr("с подпиской плюс мгновенно отдаёт официальный cd-flac за 5–8 сек.", "with plus, get official CD-quality FLAC in 5–8 sec."),
                            if vgd::accounts::active(s, "yandex") {
                                SourceStatus::Ready(tr("✓ активен", "✓ active"))
                            } else if logged {
                                SourceStatus::Off(tr("выключено", "off"))
                            } else {
                                SourceStatus::Action(tr("войти", "sign in"), "yandex")
                            },
                            &mut target,
                        );
                        ui_kit::SettingCard::divider(ui);
                        let netease_ready = vgd::accounts::netease_ready(s);
                        source_row(
                            ui,
                            tr("netease (шлюз)", "netease (gateway)"),
                            tr(
                                "для аудио нужна cookie music_u или собственный пул шлюзов meting/ncma через VGD_NETEASE_GATEWAYS; после смены переменной перезапустите программу. настройка не гарантирует доступность трека или flac.",
                                "audio needs a music_u cookie or your own meting/ncma gateway pool via VGD_NETEASE_GATEWAYS; restart the app after changing the variable. configuration does not guarantee track availability or flac.",
                            ),
                            if netease_ready {
                                SourceStatus::Ready(tr("✓ настроен", "✓ set up"))
                            } else {
                                SourceStatus::Action(tr("настроить", "set up"), "netease")
                            },
                            &mut target,
                        );
                        ui_kit::SettingCard::divider(ui);
                        // hitmoz — русские и поп-треки mp3 за секунды, без входа; участвует только в lossy
                        source_row(
                            ui,
                            "hitmoz",
                            tr("в «среднем» качает русские и поп-треки за секунды из коробки, даже без аккаунтов; только lossy (mp3).", "on «medium» it grabs russian and pop tracks in seconds out of the box, no account needed; lossy only (MP3)."),
                            SourceStatus::Ready(tr("✓ из коробки", "✓ ready")),
                            &mut target,
                        );
                    });

                    guide_card(
                        ui,
                        tr("охота за честным flac, hi-res 24-bit и редкостями (высокий / hi-res)", "find genuine FLAC, 24-bit hi-res and rarities (high / hi-res)"),
                        |ui| {
                            source_row(
                                ui,
                                "soulseek",
                                tr("главная p2p-сеть аудиофилов (винил-рипы 24/192, редкие японские cd, инди). регистрация не нужна — просто впиши любой придуманный логин и пароль в настройках.", "the go-to P2P network for audiophiles (24/192 vinyl rips, rare japanese CDs, indie releases). no registration required — pick a username and password in settings."),
                                if vgd::accounts::active(s, "soulseek") {
                                    SourceStatus::Ready(tr("✓ настроен", "✓ set up"))
                                } else {
                                    SourceStatus::Action(tr("ввести логин", "enter login"), "soulseek")
                                },
                                &mut target,
                            );
                            ui_kit::SettingCard::divider(ui);
                            source_row(
                                ui,
                                "telegram",
                                tr("войдите в telegram, подключите архивы или бота и настройте flac в аккаунтах.", "sign in to telegram, connect archives or the bot, and configure flac in accounts."),
                                if vgd::accounts::active(s, "telegram") {
                                    SourceStatus::Ready(tr("активен", "active"))
                                } else {
                                    SourceStatus::Action(tr("настроить", "set up"), "telegram")
                                },
                                &mut target,
                            );
                            ui_kit::SettingCard::divider(ui);
                            let status = match vgd::khinsider_web::state().as_str() {
                                "ready" => SourceStatus::Ready(tr("✓ активен", "✓ active")),
                                "expired" => SourceStatus::Action(tr("нужно обновить", "update needed"), "khinsider"),
                                _ => SourceStatus::Action(tr("пройти проверку", "verify"), "khinsider"),
                            };
                            source_row(
                                ui,
                                "khinsider",
                                tr("крупнейший архив игровых саундтреков (ost) во flac. нужно один раз кликнуть галочку cloudflare.", "the largest archive of game soundtracks (osts) in FLAC. just complete the cloudflare check once."),
                                status,
                                &mut target,
                            );
                            ui_kit::SettingCard::divider(ui);
                            // bandcamp и звук в одной строке: оба бесплатные,
                            // вход нужен только для купленного и токена сберпрайма
                            let bc_ready = s.bc_acc && vgd::accounts::logged_in("bandcamp");
                            let zv_ready = !s.zvuk_token.trim().is_empty();
                            let status = if bc_ready && zv_ready {
                                SourceStatus::Ready(tr("✓ готово", "✓ ready"))
                            } else if bc_ready {
                                SourceStatus::Action(tr("настроить", "set up"), "zvuk")
                            } else {
                                SourceStatus::Action(tr("настроить", "set up"), "bandcamp")
                            };
                            source_row(
                                ui,
                                tr("bandcamp и звук", "bandcamp and zvuk"),
                                tr("бесплатные ($0) инди-релизы bandcamp и архив internet archive работают сами; вход нужен только для купленных альбомов bandcamp или русского flac по токену сберпрайма.", "free ($0) indie releases from bandcamp and the internet archive work out of the box; sign in only for bandcamp purchases or russian FLAC with a sberprime token."),
                                status,
                                &mut target,
                            );
                        },
                    );

                    guide_card(ui, tr("торрент-индексаторы (необязательно)", "torrent indexers (optional)"), |ui| {
                        source_row(
                            ui,
                            tr("трекеры", "trackers"),
                            tr("открытые трекеры уже встроены.", "public trackers are built in."),
                            if vgd::accounts::p2p_available() {
                                SourceStatus::Ready(tr("✓ активны", "✓ active"))
                            } else {
                                SourceStatus::Note(tr("нет p2p", "no P2P"))
                            },
                            &mut target,
                        );
                        ui_kit::SettingCard::divider(ui);
                        source_row(
                            ui,
                            "torznab",
                            tr("поле torznab (prowlarr / jackett) нужно только тем, у кого уже есть свой сервер для rutracker и закрытых трекеров — обычному пользователю ставить ничего не нужно.", "torznab (prowlarr / jackett) is for advanced setups, like an existing indexer for rutracker or private trackers — most users don't need to install anything."),
                            if !s.torznab_url.trim().is_empty() {
                                SourceStatus::Ready(tr("✓ настроен", "✓ set up"))
                            } else {
                                SourceStatus::Action(tr("настроить", "set up"), "trackers")
                            },
                            &mut target,
                        );
                    });
                });
        });

    // строка источника, по которой кликнули, — в настройки, окно закрыть
    let mut intent = GuideIntent::None;
    if let Some(key) = target {
        intent = GuideIntent::GoAccounts(key);
    }
    if modal.should_close() || closed {
        if intent == GuideIntent::None {
            intent = GuideIntent::Close;
        }
    }
    if intent != GuideIntent::None {
        close();
    }
    *open = OPEN.load(Ordering::Relaxed);
    intent
}

// ---------- локальные помощники модального окна ----------

/// Состояние одного источника в карточке.
enum SourceStatus {
    /// готов — зелёный бейдж
    Ready(&'static str),
    /// вход есть, но источник выключен галочкой — предупреждение
    Off(&'static str),
    /// нейтральная пометка без действия
    Note(&'static str),
    /// нужна настройка — кнопка быстрого действия с ключом для `GoAccounts`
    Action(&'static str, &'static str),
}

/// Строка источника: название и описание слева, живой статус справа.
fn source_row(
    ui: &mut egui::Ui,
    title: &'static str,
    desc: &'static str,
    status: SourceStatus,
    target: &mut Option<&'static str>,
) {
    ui_kit::SettingRow::new(title)
        .caption(desc)
        .show(ui, |ui| match status {
            SourceStatus::Ready(label) => {
                ui_kit::StatusBadge::ok(label).show(ui);
            }
            SourceStatus::Off(label) => {
                ui_kit::StatusBadge::new(ui_kit::StatusKind::Warn, label).show(ui);
            }
            SourceStatus::Note(label) => {
                ui_kit::StatusBadge::new(ui_kit::StatusKind::Neutral, label).show(ui);
            }
            SourceStatus::Action(label, key) => {
                if ui_kit::Button::new(label)
                    .variant(ui_kit::ButtonVariant::Tonal)
                    .size(ui_kit::ButtonSize::Small)
                    .show(ui)
                    .clicked()
                {
                    *target = Some(key);
                }
            }
        });
}

/// Карточка шпаргалки: заголовок раздела над карточкой (как `section` в настройках)
/// и строки источников на `SettingCard`.
fn guide_card(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.add_space(ui_kit::Spacing::current().md);
    ui.label(ui_kit::text(title, ui_kit::TextRole::SectionHeader));
    ui.add_space(ui_kit::Spacing::current().xs);
    ui_kit::SettingCard::show(ui, add);
}
