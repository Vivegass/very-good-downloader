//! Шпаргалка по источникам и качеству музыки.
//!
//! ВНИМАНИЕ: это контрактная заглушка (`.swarm-presets/CONTRACT.md`, раздел «GUI»).
//! Реализацию пишет воркер 3; вызовы на главном экране — воркер 2.
//! Менять сигнатуры нельзя: от них зависит главный экран.

#![allow(dead_code, unused_variables)]

use super::*;
use vgd::accounts::ReadinessSummary;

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

pub(crate) fn readiness_banner(
    ui: &mut egui::Ui,
    s: &Settings,
    summary: &ReadinessSummary,
) -> BannerEvent {
    BannerEvent::None
}

/// Мини-чип `? гид` слева от кнопки папки (когда плашка скрыта).
/// `true` — пользователь попросил открыть шпаргалку.
pub(crate) fn guide_chip(ui: &mut egui::Ui) -> bool {
    false
}

/// Модальное окно «Шпаргалка по источникам и качеству».
/// `open` — флаг видимости: функция сама ставит его в `false`, когда окно закрыли.
pub(crate) fn show_modal(ctx: &egui::Context, s: &Settings, open: &mut bool) -> GuideIntent {
    GuideIntent::None
}

/// Кнопка `? какие аккаунты нужны` в верхней части вкладки «аккаунты и доступ».
/// `true` — открыть шпаргалку.
pub(crate) fn accounts_button(ui: &mut egui::Ui) -> bool {
    false
}
