//! Very Good Downloader: ядро, общее для версии для Windows (`desktop`) и Android (`android`).
//! Окна, трея, реестра (кроме системного прокси) и WebView здесь нет.

pub mod accounts;
pub mod appinfo;
pub mod bandcamp_dl;
pub mod bench;
pub mod catalog;
pub mod db;
pub mod deezer_dl;
pub mod downloader;
pub mod fingerprint;
pub mod hitmoz_dl;
pub mod http;
pub mod i18n;
pub mod ia_dl;
pub mod khinsider_dl;
pub mod lossless_gw;
pub mod media;
pub mod music;
pub mod net;
pub mod netease_gw;
#[cfg(feature = "p2p")]
pub mod p2p;
pub mod pool_breaker;
pub mod query;
pub mod queue;
pub mod settings;
pub mod sort;
#[cfg(feature = "p2p")]
pub mod telegram_dl;
pub mod theme;
pub mod update;
pub mod vk;
pub mod yandex_acc;
pub mod zvuk_dl;
