//! Very Good Downloader для Windows: окно (vgd-gui) и консоль (vgd).
//! Ядро — `vgd_core`; его модули доступны отсюда под прежними именами (`vgd::downloader`, …).

pub use vgd_core::{
    accounts, bench, catalog, downloader, fingerprint, http, i18n, media, music, net, p2p, queue,
    settings, sort, telegram_dl, update, vk, yandex_acc,
};
pub use vgd_core::tr_format;

pub mod appinfo;
pub mod ipc;
pub mod mcp;
pub mod khinsider_web;
pub mod lan;
pub mod opener;
pub mod spotify_app;
pub mod updater;
pub mod vk_web;
pub mod watch;
mod web_agent;

/// Темы: всё из ядра + инструкция «КАК СДЕЛАТЬ ТЕМУ.html» (картинки нужны только окну).
pub mod theme {
    pub use vgd_core::theme::*;
    pub mod guide;
}
