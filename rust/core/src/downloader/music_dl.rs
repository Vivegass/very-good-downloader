//! Скачивание музыки: список треков (music.rs) → для каждого трека звук с самого сервиса,
//! а если его там нет или он заблокирован — с YouTube Music, SoundCloud или YouTube.

use serde_json::{json, Value};
use std::path::{Path, PathBuf};

use super::{
    fail, first_line, kill_tree, rand_u64, str_of, CascadeAttempt, DlError, Downloader, Progress, R,
};
use crate::bandcamp_dl::BandcampRoute;
use crate::i18n::tr;
use crate::music::{self, MusicList, Track};
use crate::net::is_network_error;
use crate::settings::{MusicFolderLayout, MusicPreset, NoFlacAction};
use crate::sort::safe_name;
use crate::tr_format;

#[path = "source_ledger.rs"]
mod source_ledger;
use source_ledger::{effective_force, CatalogChecks, CatalogReply, Skip, TrackLedger};

#[cfg(test)]
pub(crate) struct MusicFixture {
    list: MusicList,
    start: Box<dyn Fn() -> R<()> + Send + Sync>,
    fetch: Box<dyn Fn(&str, &Path) -> R<(Got, crate::media::AudioQuality)> + Send + Sync>,
    fallback: Box<dyn Fn(&Path) -> R<Got> + Send + Sync>,
    finalize: Box<dyn Fn(&Path) -> R<()> + Send + Sync>,
}

const ARCHIVE: &str = ".music_archive.txt";

#[cfg(feature = "p2p")]
fn torrent_destination(
    dir: &Path,
    name: &str,
    index: usize,
    used: &mut std::collections::HashSet<String>,
) -> std::io::Result<PathBuf> {
    let stem = Path::new(name).file_stem().unwrap_or_default().to_string_lossy();
    for attempt in 0u64.. {
        let prefix = match attempt {
            0 => String::new(),
            1 => format!("{index}-"),
            n => format!("{index}-{n}-"),
        };
        let base = safe_name(&format!("{prefix}{stem}"), 145);
        let candidate = format!("{base}.flac");
        let path = dir.join(&candidate);
        match std::fs::symlink_metadata(&path) {
            Ok(_) => continue,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        if used.insert(candidate.to_lowercase()) {
            return Ok(path);
        }
    }
    Err(std::io::ErrorKind::AlreadyExists.into())
}
/// Подпапка для треков, найденных не там, где их просили (настройка «замены — в отдельную папку»).
pub const REPLACED_DIR: &str = "_из других мест";
/// Причина пропуска замороженного YouTube-breaker'ом источника.
fn yt_frozen_message() -> &'static str {
    tr(
        "YouTube временно заморожен на 15 мин (анти-бот / таймаут)",
        "YouTube on cooldown for 15 min (bot protection / timeout)",
    )
}

/// Откуда скачан трек: файл, сервис, ссылка.
struct Got {
    path: PathBuf,
    from: String,
    url: String,
}

type SearchHit = (String, String, String, Option<f64>);

struct CatalogSearch {
    candidates: Vec<SearchHit>,
    reply: CatalogReply,
}

#[derive(Clone, Copy)]
struct SourceSpectrum<'a> {
    ledger: &'a TrackLedger,
    kind: &'static str,
    tournament: bool,
}

impl SourceSpectrum<'_> {
    fn accept(self, downloader: &mut Downloader, want: &Track, got: &Got) -> bool {
        downloader.check_source_spectrum(
            &got.path,
            want,
            crate::i18n::music_source_label(self.kind),
            self.ledger,
            self.kind,
            self.tournament,
        )
    }

    fn finish_catalog(self, checks: CatalogChecks, downloader: &Downloader) {
        if !downloader.cancel.is_cancelled()
            && !super::music_step_remaining().is_some_and(|left| left.is_zero())
        {
            checks.finish(self.ledger, self.kind);
        }
    }
}

impl CatalogSearch {
    fn new(candidates: Vec<SearchHit>, confirmed_empty: bool) -> Self {
        let reply = if !candidates.is_empty() {
            CatalogReply::HasResults
        } else if confirmed_empty {
            CatalogReply::Empty
        } else {
            CatalogReply::Inconclusive
        };
        Self { candidates, reply }
    }

    fn reply(search: &R<Self>) -> CatalogReply {
        search
            .as_ref()
            .map_or(CatalogReply::Inconclusive, |search| search.reply)
    }
}

fn parse_yandex_catalog(value: &Value) -> CatalogSearch {
    let rows = value
        .pointer("/result/tracks/results")
        .and_then(Value::as_array);
    let candidates = rows
        .into_iter()
        .flatten()
        .take(6)
        .filter_map(|row| {
            if row["available"].as_bool() == Some(false) {
                return None;
            }
            let id = row["id"]
                .as_str()
                .map(str::to_string)
                .or_else(|| row["id"].as_i64().map(|id| id.to_string()))?;
            let mut title = music::s(row, "title");
            if let Some(version) = row["version"].as_str().filter(|v| !v.is_empty()) {
                title = format!("{title} ({version})");
            }
            let artist = row["artists"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|artist| artist["name"].as_str())
                .collect::<Vec<_>>()
                .join(", ");
            let duration = row["durationMs"].as_f64().map(|ms| ms / 1000.0);
            Some((format!("yandexid:{id}"), title, artist, duration))
        })
        .collect();
    CatalogSearch::new(candidates, rows.is_some_and(Vec::is_empty))
}

fn search_yandex_catalog(q: &str) -> R<CatalogSearch> {
    // The shared search adapter filters unavailable tracks and drops the
    // response shape. Retain the actual empty results array for the ledger.
    let token = crate::yandex_acc::token().ok_or_else(|| {
        DlError::Failed(tr("нет входа в Яндекс Музыку", "not signed in to Yandex Music").into())
    })?;
    let response = crate::http::get(&format!(
        "https://api.music.yandex.net/search?text={}&type=track&page=0&nocorrect=false",
        urlencode(q),
    ))
    .header("Authorization", &format!("OAuth {token}"))
    .timeout(30)
    .retries(2)
    .send()
    .map_err(DlError::Failed)?;
    let value: Value = serde_json::from_slice(&response.body).map_err(|_| {
        DlError::Failed(tr("Яндекс ответил непонятно", "unexpected response from Yandex").into())
    })?;
    if let Some(error) = value.get("error").filter(|e| e.is_object() || e.is_string()) {
        let msg = error["message"]
            .as_str()
            .or_else(|| error.as_str())
            .unwrap_or(tr("ошибка", "error"));
        if msg.contains("session-expired")
            || msg.contains("Unauthorized")
            || msg.contains("not-allowed")
        {
            return fail(tr_format!(
                "Яндекс: вход устарел — войдите снова ({msg})",
                "Yandex: session expired — sign in again ({msg})"
            ));
        }
        return fail(tr_format!("Яндекс: {msg}", "Yandex: {msg}"));
    }
    if !(200..300).contains(&response.status) {
        let status = response.status;
        return fail(tr_format!("Яндекс: HTTP {status}", "Yandex: HTTP {status}"));
    }
    Ok(parse_yandex_catalog(&value))
}

fn search_ia_catalog(
    q: &str,
    rows: usize,
) -> Result<(Vec<crate::ia_dl::Candidate>, CatalogReply), String> {
    let response = crate::http::get(&format!(
        "https://archive.org/advancedsearch.php?q={}&fl%5B%5D=identifier&fl%5B%5D=title&fl%5B%5D=creator&fl%5B%5D=downloads&rows={}&sort%5B%5D=downloads+desc&output=json",
        urlencode(q),
        rows.clamp(1, 50),
    ))
    .ua("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0 Safari/537.36")
    .timeout(40)
    .retries(2)
    .send()?;
    if !(200..300).contains(&response.status) {
        return Err(format!("HTTP {}", response.status));
    }
    let value: Value = serde_json::from_slice(&response.body).map_err(|e| e.to_string())?;
    let candidates = crate::ia_dl::parse_search(&value);
    let reply = if !candidates.is_empty() {
        CatalogReply::HasResults
    } else if value["response"]["numFound"].as_u64() == Some(0)
        && value["response"]["docs"]
            .as_array()
            .is_some_and(Vec::is_empty)
        && value.get("error").is_none()
    {
        CatalogReply::Empty
    } else {
        CatalogReply::Inconclusive
    };
    Ok((candidates, reply))
}

/// Первый исполнитель трека (до запятой) — для раскладки «артист / альбом».
fn artist1_of(t: &Track) -> String {
    t.artist.split(',').next().unwrap_or("").trim().to_string()
}

/// Ссылка ведёт на YouTube / YouTube Music (поддомены включены).
fn is_yt_url(url: &str) -> bool {
    ["youtube.com", "youtu.be", "music.youtube.com"]
        .iter()
        .any(|h| crate::net::host_matches(&crate::net::url_host(url), h))
}

/// Аргументы `--extractor-args` для yt-dlp: клиент mweb у YouTube —
/// меньше анти-бота (полный клиент всегда требует вход). Токен `yt_po_token`
/// приписывается к клиенту, если задан. Для не-YouTube ссылок — пусто.
pub fn yt_extractor_args(s: &crate::settings::Settings, url: &str) -> Vec<String> {
    if !is_yt_url(url) {
        return Vec::new();
    }
    let mut v = String::from("youtube:player_client=mweb,default");
    let token = s.yt_po_token.trim();
    if !token.is_empty() {
        v.push_str(&format!(",po_token={token}"));
    }
    vec!["--extractor-args".into(), v]
}

/// Скопировать уже скачанный трек в папку плейлиста под именем «NN - Исполнитель - Название» (и .lrc рядом).
fn copy_track(src: &Path, dir: &Path, t: &Track, prefix: Option<&str>, owner: &Publication,
              expected: &(Vec<u8>, Option<Vec<u8>>), cancel: &super::CancelHandle,
              cut: &mut dyn FnMut(u8) -> std::io::Result<()>) -> R<PathBuf> {
    let ext = src.extension().and_then(|e| e.to_str()).ok_or_else(|| io_failure(conflict()))?;
    let stage = create_hires_stage_dir(dir, "copy").map_err(io_failure)?;
    let mut cleanup = TmpFiles::default();
    cleanup.track_dir(&stage);
    let dst = stage.join(format!("{}.{ext}", track_stem(t, prefix)));
    cleanup.track(&dst);
    std::fs::copy(src, &dst).map_err(io_failure)?;
    if expected.1.is_some() {
        std::fs::copy(src.with_extension("lrc"), dst.with_extension("lrc")).map_err(io_failure)?;
    }
    // The donor was finalized before its receipt was committed. Re-tagging a
    // copy could change the chosen version. Recheck both staged bytes instead.
    if &pair_hash(&dst).map_err(io_failure)? != expected { return Err(io_failure(conflict())); }
    let path = publish_job(&dst, dir, owner, cancel, cut)?;
    cleanup.release(&dst);
    Ok(path)
}

/// Имя файла трека без расширения: «01 - Исполнитель - Название» или «Исполнитель - Название».
fn track_stem(t: &Track, prefix: Option<&str>) -> String {
    let base = t.display().replace(" — ", " - ");
    safe_name(
        &match prefix {
            Some(p) => format!("{p} - {base}"),
            None => base,
        }
        .replace(['/', '\\'], "_"),
        150,
    )
}

/// Ярлык эталона из отрывка самого сервиса — по ключу трека (для журнала сверки).
fn own_reference_label(want: &Track) -> &'static str {
    if want.key.starts_with("spotify:") {
        tr("эталон Spotify", "Spotify reference")
    } else if want.key.starts_with("bandcamp:") {
        tr("эталон Bandcamp", "Bandcamp reference")
    } else {
        tr("эталон сервиса", "source reference")
    }
}

/// Название сервиса по ссылке — для журнала «откуда скачано».
fn site_of(url: &str) -> String {
    let host = url
        .split("://")
        .nth(1)
        .unwrap_or(url)
        .split('/')
        .next()
        .unwrap_or("")
        .trim_start_matches("www.");
    match host {
        h if h.contains("vk.com") || h.contains("vkuseraudio") || h.contains("vk.me") => {
            "VK".into()
        }
        h if h.contains("music.youtube") => "YouTube Music".into(),
        h if h.contains("youtube") || h.contains("youtu.be") => "YouTube".into(),
        h if h.contains("soundcloud") || h.contains("sndcdn") => "SoundCloud".into(),
        h if h.contains("audius") => "Audius".into(),
        h if h.contains("yandex") => tr("Яндекс Музыка", "Yandex Music").into(),
        h if h.contains("bandcamp") || h.contains("bcbits") => "Bandcamp".into(),
        "" => tr("сайт", "source site").into(),
        h => h.to_string(),
    }
}

/// Где искать замену, по порядку: YouTube Music (официальные аудио), SoundCloud, обычный YouTube.
/// Название источника для «Ищу на …» / «взял с …».
fn urlencode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Строгая проверка кандидата Яндекса ДО скачивания файла: мусор из поиска («2», пусто)
/// отсеивается, не тратя трафик. `music::matches` в одиночку пропускает всё подряд, когда
/// у нужного трека пустое название, — для Яндекса кандидат-огрызок совпадением не считается,
/// а длительность сверяется окном ±4 с (в выдаче точные `durationMs`).
fn yandex_candidate_ok(want: &Track, title: &str, artist: &str, dur: Option<f64>) -> bool {
    // Кандидат без осмысленного названия («2», «—», пусто) — не трек, а мусор выдачи.
    let cand = music::normalize(&format!("{artist} {title}"));
    if cand.split_whitespace().all(|w| w.chars().count() < 2) {
        return false;
    }
    // Название/исполнитель: обычное мягкое совпадение (у пустого названия — не судим по словам).
    if !music::normalize(&want.title).is_empty()
        && !music::matches(want, title, artist, None)
        && !music::matches(want, &format!("{} {}", want.artist, title), artist, None)
    {
        return false;
    }
    // Длительность ±4 с — строже общего окна matches (максимум 5% + 8 с).
    match (want.duration, dur) {
        (Some(a), Some(b)) => (a - b).abs() <= 4.0,
        _ => true,
    }
}

/// Сколько осталось от общего бюджета поиска Bandcamp в каскаде (секунды, ≤6):
/// один запрос — не дольше этого, а вся проверка (поиск + до двух страниц
/// кандидатов) укладывается в бюджет целиком — платный релиз отваливается
/// за секунды и каскад идёт дальше.
fn bandcamp_timeout_left(deadline: std::time::Instant) -> Option<u64> {
    let left = deadline.saturating_duration_since(std::time::Instant::now());
    (left > std::time::Duration::from_millis(300)).then(|| {
        left.as_secs()
            .clamp(1, crate::bandcamp_dl::SEARCH_TIMEOUT_SECS)
    })
}

/// Годится ли кодек Яндекса для формата: «как есть» берёт нативный поток как отдал сервис
/// (FLAC, а если lossless у трека нет — mp3/aac), строгий «flac» — только lossless.
fn yandex_codec_ok(format: &str, codec: &str) -> bool {
    if format == "flac" {
        crate::yandex_acc::is_flac_codec(codec)
    } else {
        true
    }
}

fn telegram_cascade_allowed(preset: MusicPreset, lossless: bool, lossy_fallback: bool) -> bool {
    lossless && preset != MusicPreset::Medium && !lossy_fallback
}

#[cfg(feature = "p2p")]
fn verify_bot_file(
    path: &Path,
    want: &Track,
    file: &crate::telegram_dl::candidate::TgCandidate,
) -> Result<(), &'static str> {
    verify_telegram_file(path, want, file, true, false)
}

#[cfg(feature = "p2p")]
fn verify_telegram_file(
    path: &Path,
    want: &Track,
    file: &crate::telegram_dl::candidate::TgCandidate,
    bot: bool,
    variants: bool,
) -> Result<(), &'static str> {
    use std::io::Read;
    let ext = path
        .extension()
        .and_then(|v| v.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    // Reject disguised playlists and nested archives before invoking a decoder.
    let mut head = [0; 12];
    let native = std::fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut head))
        .is_ok()
        && match ext.as_str() {
            "flac" => &head[..4] == b"fLaC",
            "aiff" | "aif" => &head[..4] == b"FORM" && matches!(&head[8..], b"AIFF" | b"AIFC"),
            "wav" => matches!(&head[..4], b"RIFF" | b"RF64") && &head[8..] == b"WAVE",
            "m4a" | "mp4" => &head[4..8] == b"ftyp",
            "ape" => &head[..4] == b"MAC ",
            "wv" => &head[..4] == b"wvpk",
            _ => false,
        };
    if bot && (!native || ext != "flac") {
        return Err(tr(
            "вложение не является нативным flac",
            "attachment is not native flac",
        ));
    }
    if !native {
        return Err(tr(
            "содержимое не соответствует контейнеру",
            "content does not match the container",
        ));
    }
    let tags = crate::media::probe_tags(path);
    if !tags.has_audio || tags.audio_codec.is_empty() || tags.duration <= 0.0 {
        return Err(tr(
            "не удалось прочитать аудиоданные или длительность",
            "could not read audio stream or duration",
        ));
    }
    if !telegram_candidate_codec_ok(&ext, &tags.audio_codec) {
        return Err(tr(
            "кодек не соответствует lossless-контейнеру",
            "codec does not match lossless container",
        ));
    }
    if bot && file.duration == 0 && (tags.title.is_empty() || tags.artist.is_empty()) {
        return Err(tr(
            "не удалось подтвердить запись по тегам файла",
            "could not verify recording from file tags",
        ));
    }
    let (_, name_artist, name_title) = crate::media::parse_filename_meta(
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default(),
    );
    let member = file.extension == "zip";
    let title = if tags.title.is_empty() {
        if member {
            &name_title
        } else {
            &file.title
        }
    } else {
        &tags.title
    };
    let artist = if tags.artist.is_empty() {
        if member {
            &name_artist
        } else {
            &file.performer
        }
    } else {
        &tags.artist
    };
    let matches = if variants && !bot && file.duration != 0 {
        crate::music::matches_ex(true, false, want, title, artist, Some(tags.duration))
    } else {
        crate::telegram_dl::bot::same_recording(want, title, artist, tags.duration)
    };
    if !matches
        || (file.duration != 0 && (tags.duration - f64::from(file.duration)).abs() > 3.0)
        || want.isrc.as_deref().is_some_and(|id| {
            !id.is_empty()
                && !tags.isrc.is_empty()
                && !crate::telegram_dl::bot::same_isrc(id, &tags.isrc)
        })
    {
        return Err(tr(
            "теги или длительность файла не совпадают",
            "file tags or duration do not match",
        ));
    }
    Ok(())
}

fn telegram_candidate_codec_ok(extension: &str, codec: &str) -> bool {
    let extension = extension
        .trim()
        .trim_start_matches('.')
        .to_ascii_lowercase();
    let codec = codec.trim().to_ascii_lowercase();
    if extension == "flac" {
        return codec == "flac";
    }
    // M4A/MP4 is only a container: a probed AAC stream must never pass as ALAC
    // just because the extension says "m4a".
    if matches!(extension.as_str(), "m4a" | "mp4") {
        return codec == "alac";
    }
    match extension.as_str() {
        "wav" | "aiff" | "aif" => ["pcm_s", "pcm_u", "pcm_f"]
            .iter()
            .any(|prefix| codec.starts_with(prefix)),
        "ape" => codec == "ape",
        "wv" => matches!(codec.as_str(), "wv" | "wavpack"),
        _ => false,
    }
}

/// VK id из ключа трека: `vk:{owner_id}_{audio_id}` (расширение) или
/// `vkname:{owner_id}_{audio_id}` (ссылка без входа) → «{owner_id}_{audio_id}»
/// для `vk::by_id`. Хвост после первых двух сегментов (ключ доступа) не теряем.
fn vk_audio_id_from_key(key: &str) -> Option<String> {
    let id = key
        .strip_prefix("vk:")
        .or_else(|| key.strip_prefix("vkname:"))?
        .trim();
    let mut parts = id.split('_');
    let owner = parts.next()?;
    let audio = parts.next()?;
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(owner.trim_start_matches('-')) || !digits(audio) {
        return None;
    }
    if !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        Some(id.to_string())
    } else {
        Some(format!("{owner}_{audio}"))
    }
}

/// Id трека Яндекс Музыки: из ключа `yandex:{id}` или из страницы
/// `music.yandex.*/track/{id}` / `.../album/{aid}/track/{tid}` в `source`.
fn yandex_track_id(t: &Track) -> Option<String> {
    if let Some(id) = t.key.strip_prefix("yandex:") {
        let id = id.trim();
        if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) {
            return Some(id.to_string());
        }
    }
    let src = t.source.as_deref()?;
    if !src.contains("music.yandex.") {
        return None;
    }
    let segs: Vec<&str> = src.split('/').collect();
    for (i, seg) in segs.iter().enumerate() {
        if *seg == "track" {
            if let Some(next) = segs.get(i + 1) {
                let id: String = next.chars().take_while(|c| c.is_ascii_digit()).collect();
                if !id.is_empty() {
                    return Some(id);
                }
            }
        }
    }
    None
}

/// `source` — уже прямая ссылка на поток (CDN/медиа URL), а не страница сервиса:
/// её можно сразу отдать в ffmpeg-окно эталона, без резолверов.
fn is_direct_stream_url(u: &str) -> bool {
    let u = u.trim();
    if !u.starts_with("http") {
        return false;
    }
    let host = crate::http::host(u).to_ascii_lowercase();
    host.contains("sndcdn")
        || host.contains("vkuseraudio")
        || u.contains("/media/soundcloud:tracks:")
        || u.split(['?', '#']).next().is_some_and(|p| {
            let p = p.to_ascii_lowercase();
            p.ends_with(".m3u8") || p.ends_with(".mp3")
        })
}

/// FLAC, спрятанный в контейнере MP4/M4A, надо пересобрать в обычный .flac: Яндекс отдаёт
/// такой контейнер кодеком «flac-mp4», а если кодек не назван — FLAC видно по ffmpeg-пробе.
fn is_flac_in_mp4(ext: &str, codec: &str, probed_codec: Option<&str>) -> bool {
    matches!(ext, "mp4" | "m4a")
        && (codec.eq_ignore_ascii_case("flac-mp4") || probed_codec == Some("flac"))
}

/// Пересобрать FLAC из MP4/M4A в обычный .flac без перекодирования (`-c:a copy`):
/// у готового файла валидный заголовок `fLaC`. Вшитая в MP4 обложка переносится потоком
/// с attached_pic. `Ok` — путь к .flac (исходный удалён); `Err` — ничего не вышло,
/// исходный файл не тронут, временный убран.
fn flac_mp4_remux_file(ffmpeg: &Path, src: &Path, cancel: &super::CancelHandle) -> Result<PathBuf, String> {
    let probe = crate::media::probe(src);
    if probe.audio_codec != "flac" {
        // Не FLAC (aac/без аудио) — пересобирать нечего, файл не тронут.
        return Ok(src.to_path_buf());
    }
    let dst = src.with_extension("flac");
    let tmp = super::staged::Staged::new(&dst).map_err(|e| e.to_string())?;
    let mut cmd = crate::appinfo::command(ffmpeg);
    cmd.args(["-hide_banner", "-loglevel", "error", "-nostdin", "-y", "-i"])
        .arg(src)
        .args(["-map", "0:a", "-c:a", "copy", "-map_metadata", "0"]);
    // Keep an existing attached picture if present, but don't map arbitrary video.
    cmd.args([
        "-map",
        "0:v:disp:attached_pic?",
        "-c:v",
        "copy",
    ]);
    let out = crate::media::command_output(
        cmd.arg(&tmp.0),
        std::time::Duration::from_secs(20),
        Some(&cancel.flag),
    )
    .map_err(|e| e.to_string())?;
    if !out.status.success()
        || !super::staged::flac_header(&tmp.0).map_err(|e| e.to_string())?
        || crate::media::probe(&tmp.0).audio_codec != "flac"
    {
        let err = String::from_utf8_lossy(&out.stderr)
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("")
            .trim()
            .to_string();
        return Err(if err.is_empty() {
            tr("ffmpeg не собрал FLAC", "ffmpeg couldn't remux FLAC").into()
        } else {
            err
        });
    }
    if cancel.is_cancelled() {
        return Err(tr("отменено", "cancelled").into());
    }
    tmp.publish(&dst, false).map_err(|e| format!("{}: {e}", dst.display()))?;
    std::fs::remove_file(src).map_err(|e| e.to_string())?;
    Ok(dst)
}

/// RAII-уборка временных файлов турнира Hi-Res и ремукса: пути, добавленные через
/// `track`, удаляются при уходе guard'а — на успехе, ошибке, отмене и даже панике.
/// Файл-результат снимается с учёта через `release` и живёт дальше.
struct TmpFiles {
    paths: Vec<PathBuf>,
    dirs: Vec<PathBuf>,
}

impl TmpFiles {
    fn track(&mut self, p: &Path) {
        self.paths.push(p.to_path_buf());
    }

    fn release(&mut self, p: &Path) {
        self.paths.retain(|x| x.as_path() != p);
    }

    #[cfg(feature = "p2p")]
    fn discard(&mut self, p: &Path) {
        if std::fs::remove_file(p).is_ok() {
            self.release(p);
        }
    }

    fn track_dir(&mut self, p: &Path) {
        self.dirs.push(p.to_path_buf());
    }
}

impl Default for TmpFiles {
    fn default() -> Self {
        Self {
            paths: Vec::new(),
            dirs: Vec::new(),
        }
    }
}

impl Drop for TmpFiles {
    fn drop(&mut self) {
        for p in self.paths.drain(..) {
            let _ = std::fs::remove_file(&p);
            let _ = std::fs::remove_file(p.with_extension("lrc"));
        }
        for dir in self.dirs.drain(..).rev() {
            let _ = std::fs::remove_dir(dir);
        }
    }
}

/// Стабильный ключ источника, откуда трек взяли сразу (по его ключу в архиве): «vk:…» → «vk».
fn source_key(t: &Track) -> String {
    let prefix = t.key.split(':').next().unwrap_or("").to_string();
    match prefix.as_str() {
        "vkname" => "vk".into(),
        "youtubemusic" => "ytmusic".into(),
        other => other.to_string(),
    }
}

fn direct_source_kind(url: &str) -> Option<&'static str> {
    let host = crate::net::url_host(url);
    if host == "music.youtube.com" {
        return Some("ytmusic");
    }
    if is_yt_url(url) {
        return Some("youtube");
    }
    [
        ("soundcloud.com", "soundcloud"),
        ("vk.com", "vk"),
        ("vk.ru", "vk"),
        ("vkuseraudio.net", "vk"),
        ("music.yandex.ru", "yandex"),
        ("music.yandex.com", "yandex"),
        ("music.yandex.kz", "yandex"),
        ("music.yandex.by", "yandex"),
        ("bandcamp.com", "bandcamp"),
        ("deezer.com", "deezer"),
        ("downloads.khinsider.com", "khinsider"),
        ("archive.org", "ia"),
    ]
    .into_iter()
    .find_map(|(domain, kind)| crate::net::host_matches(&host, domain).then_some(kind))
}

/// Preserve useful fields from the actual source info rather than throwing them
/// away when the resolved catalog winner differs from the original playlist row.
fn fill_missing_track_metadata(want: &mut Track, info: &Value) {
    if want.title.is_empty() {
        want.title = str_of(info, &["track", "title"]);
    }
    if want.artist.is_empty() {
        want.artist = str_of(info, &["artist", "creator", "uploader", "channel"])
            .trim_end_matches(" - Topic")
            .to_string();
    }
    if want.album.is_empty() {
        want.album = str_of(info, &["album"]);
    }
    if want.duration.is_none() {
        want.duration = info.get("duration").and_then(Value::as_f64);
    }
    if want.year.is_none() {
        want.year = info
            .get("release_year")
            .and_then(Value::as_u64)
            .or_else(|| info.get("year").and_then(Value::as_u64))
            .or_else(|| {
                str_of(info, &["upload_date"])
                    .get(..4)
                    .and_then(|y| y.parse().ok())
            })
            .and_then(|y| u32::try_from(y).ok());
    }
    if want.track_number.is_none() {
        want.track_number = info
            .get("track_number")
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok());
    }
}

/// Временный сбой сервера: 5xx или истёк срок ожидания ответа.
fn is_temporary_http(m: &str) -> bool {
    [
        "HTTP Error 500",
        "HTTP Error 502",
        "HTTP Error 503",
        "HTTP Error 504",
        "Gateway Time-out",
        "Read timed out",
        "timed out",
    ]
    .iter()
    .any(|s| m.contains(s))
}

/// «исполнитель|название» для поиска уже скачанного (только первый исполнитель).
fn track_key(artist: &str, title: &str) -> String {
    let a = artist.split([',', '，', '&']).next().unwrap_or("").trim();
    format!("{}|{}", music::normalize(a), music::normalize(title))
}

/// Треки в папке (со вложенными) по именам файлов «01 - Исполнитель - Название.ext»:
/// ключ → все найденные файлы (может быть несколько: пользователь скачал в разных форматах).
fn existing_tracks(root: &Path) -> std::collections::HashMap<String, Vec<PathBuf>> {
    let mut out: std::collections::HashMap<String, Vec<PathBuf>> = Default::default();
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                if e.file_name().to_string_lossy().starts_with(".vgd-hires-") { continue; }
                stack.push(p);
                continue;
            }
            let ext = p
                .extension()
                .map(|x| x.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            if ![
                "opus", "m4a", "mp3", "flac", "ogg", "webm", "wav", "aiff", "aif", "ape", "wv",
            ]
            .contains(&ext.as_str())
                || e.metadata().map(|m| m.len()).unwrap_or(0) == 0
            {
                continue;
            }
            let stem = p
                .file_stem()
                .map(|x| x.to_string_lossy().into_owned())
                .unwrap_or_default();
            let mut parts: Vec<&str> = stem.split(" - ").collect();
            if parts.len() >= 3 && parts[0].chars().all(|c| c.is_ascii_digit()) {
                parts.remove(0);
            }
            if parts.len() >= 2 {
                out.entry(track_key(parts[0], &parts[1..].join(" - ")))
                    .or_default()
                    .push(p);
            }
        }
    }
    out
}

/// Совпадает ли расширение файла с целевым форматом задачи (`None` — «как есть»,
/// любой формат совпадает).
fn ext_matches_format(p: &Path, want: Option<&str>) -> bool {
    match want {
        Some(w) => {
            let e = p
                .extension()
                .map(|x| x.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            e == w
        }
        None => true,
    }
}

/// Трек «уже есть»: файл найден и формат совпал. `force` («скачивать заново»)
/// перекачивает всегда; подписочный прогон не смотрит формат — старое не перекачивается.
#[cfg(test)]
fn already_have(
    files: Option<&Vec<PathBuf>>,
    want_ext: Option<&str>,
    sub_run: bool,
    force: bool,
) -> bool {
    if force {
        return false;
    }
    let Some(files) = files else {
        return false;
    };
    if sub_run {
        return true;
    }
    files.iter().any(|p| ext_matches_format(p, want_ext))
}

/// A retry is never consent to duplicate a pre-journal file. Only a separate
/// forced run opts into redownloading. A legacy name is not proof of success.
fn batch_needs_download(
    journal: &crate::queue::batch::Journal<'_>,
    i: usize,
    files: Option<&Vec<PathBuf>>,
    album_dir: Option<&Path>,
    want_ext: Option<&str>,
    force: bool,
) -> bool {
    if force {
        return true;
    }
    if journal.reuse(i) {
        return false;
    }
    if files.is_some_and(|paths| paths.iter().any(|p| {
        album_dir.is_none_or(|dir| p.parent() == Some(dir))
            && !journal.known.contains(p)
            && ext_matches_format(p, want_ext)
    })) {
        journal.record(i, crate::queue::batch::Status::Review, "", None);
        return false;
    }
    true
}

/// Убрать из архива записи текущего списка, для которых на диске не осталось аудиофайла.
/// Вызывается до запуска рабочих потоков; дальше они только передают результаты главному потоку.
fn reconcile_archive(
    db: &crate::db::Db,
    entries: &[(String, i64)],
    tracks: &[Track],
    have: &std::collections::HashMap<String, Vec<PathBuf>>,
) -> crate::db::Result<()> {
    let keys: std::collections::HashMap<&str, String> = tracks
        .iter()
        .map(|t| (t.key.as_str(), track_key(&t.artist, &t.title)))
        .collect();
    let stale: Vec<i64> = entries
        .iter()
        .filter(|(key, _)| keys.get(key.as_str()).is_some_and(|tk| !have.contains_key(tk)))
        .map(|(_, row_id)| *row_id)
        .collect();
    crate::db::music_archive_remove(db, &stale)
}

fn music_archive_error(message: &str) -> String {
    tr_format!("Архив музыки недоступен: {message}", "music archive unavailable: {message}")
}

// A canonical directory cannot start with a NUL code unit. These rows are never
// reconciled against files, including when a subscription changes output folder.
fn subscription_scope(url: &str) -> Vec<u8> {
    let mut scope = b"\0\0subscription:".to_vec();
    scope.extend_from_slice(url.as_bytes());
    scope
}

fn subscription_seen(
    db: &crate::db::Db,
    scope: &[u8],
    keys: &[String],
    legacy: &[(String, i64)],
) -> crate::db::Result<std::collections::HashSet<String>> {
    let mut seen: std::collections::HashSet<_> = crate::db::music_archive_keys(db, scope, keys)?
        .into_iter().map(|(key, _)| key).collect();
    // Import old seed rows before directory reconciliation removes them.
    let migrated: Vec<_> = legacy.iter().filter_map(|(key, _)| {
        seen.insert(key.clone()).then(|| key.clone())
    }).collect();
    crate::db::music_archive_insert(db, scope, &migrated)?;
    Ok(seen)
}

/// Состояние перебора запросов Internet Archive в каскаде: уже проверенные раздачи
/// (не проверять повторно в следующем запросе) и последняя причина отказа.
struct IaSearchState {
    checked: std::collections::HashSet<String>,
    last: String,
    catalog: CatalogChecks,
}

impl Downloader {
    /// Копия загрузчика для параллельной работы: те же настройки, отмена и вывод.
    fn fork(&self) -> Downloader {
        Downloader {
            s: self.s.clone(),
            on_progress: self.on_progress.clone(),
            log: self.log.clone(),
            cancel: self.cancel.clone(),
            p: Progress {
                notice: self.p.notice.clone(),
                ..Default::default()
            },
            errors: 0,
            results: Vec::new(),
            use_cookies: self.use_cookies,
            cookies_broken: self.cookies_broken,
            limit: None,
            opts: self.opts.clone(),
            batch: None,
            #[cfg(test)]
            music_fixture: self.music_fixture.clone(),
            queued_subscription: self.queued_subscription,
            tiktok: false,
            asked: self.asked.clone(),
            player_sources: self.player_sources,
        }
    }

    /// Заметить попытку источника в каскаде и сразу показать цепочку на карточке.
    fn cascade(&mut self, source: &str, status: &str, reason: impl Into<String>) {
        let attempt = CascadeAttempt {
            source: source.into(),
            status: status.into(),
            reason: first_line(&reason.into()),
        };
        if status == "failed" && self.p.cascade.last() == Some(&attempt) {
            return;
        }
        self.p.cascade.push(attempt);
        self.emit();
    }

    fn ledger_skips(
        &mut self,
        ledger: &TrackLedger,
        kind: &str,
        lossless: bool,
        best: Option<u8>,
    ) -> bool {
        // Telegram's SQLite hard miss is bot-scoped and must never suppress
        // later channel searches; transient/fake candidate observations are
        // intentionally not persisted by the generic JSON ledger either.
        if kind == "telegram" {
            return false;
        }
        let reason = match ledger.skip(kind, lossless, best) {
            Some(Skip::CatalogAbsent) => tr("ничего похожего не нашлось", "no match found"),
            Some(Skip::FakeSpectrum) => tr(
                "flac пережат из lossy (спектр)",
                "fake lossless upscaled from lossy (spectrum check)",
            ),
            Some(Skip::Ceiling) => tr(
                "у турнира уже есть кандидат не хуже",
                "shootout already has an equal or better candidate",
            ),
            None => return false,
        };
        self.cascade(kind, "skipped", reason);
        true
    }

    /// Сетевая ошибка одного источника: если интернет в целом жив, это мёртвый узел/шлюз
    /// (strm-*.strm.yandex.net, tracks.monochrome.st, qobuz.squid.wtf), а не оффлайн —
    /// источник помечается проваленным в каскаде, и перебор идёт дальше. `true` — каскад
    /// продолжается; `false` — связи нет в целом: внешнему циклу надо ждать сеть и повторить.
    fn net_source_down(&mut self, kind: &str, label: &str, m: &str) -> bool {
        let _online_step =
            super::MusicStep::independent(&self.cancel, std::time::Duration::from_secs(10));
        if self.check_cancel().is_err() || !crate::net::online() {
            return false;
        }
        let line = first_line(m);
        self.log(tr_format!(
            "{label}: нет связи ({line}) — интернет в целом жив, идём дальше по каскаду.",
            "can't reach {label} ({line}) — internet is up, moving on to the next source."
        ));
        self.cascade(kind, "failed", line.clone());
        true
    }

    pub(super) fn run_music(&mut self, url: &str) -> R<Vec<String>> {
        self.p.stage = "info".into();
        self.p.message = tr("Получаю список треков…", "loading tracklist…").into();
        self.emit();
        let log = self.log.clone();
        let mut tries = 0;
        let mut list = loop {
            #[cfg(test)]
            if let Some(mock) = &self.music_fixture { break mock.list.clone(); }
            let r = match music::resolve(url, &self.s, &|m| log(m)) {
                Some(Ok(l)) => Ok(l),
                Some(Err(e)) => Err(DlError::Failed(e)),
                None => self.music_list_ytdlp(url),
            };
            match r {
                // Нет связи при получении списка — ждём сеть и пробуем ещё раз.
                Err(DlError::Failed(m)) if is_network_error(&m) && tries < 20 => {
                    tries += 1;
                    self.wait_online()?;
                }
                other => break other?,
            }
        };
        if list.tracks.is_empty() {
            return fail(tr(
                "В ссылке нет треков (плейлист пустой или закрыт).",
                "no tracks in this link (playlist is empty or private).",
            ));
        }
        if let Some(c) = list.tracks.iter().find_map(|t| t.cover.clone()) {
            self.p.thumb = c;
            self.emit();
        }
        if let Some(n) = &list.note {
            self.log(tr_format!("Внимание: {n}", "caution: {n}"));
            self.p.notice = n.clone();
            self.emit();
        }
        let total = list.tracks.len();
        if let Some(lim) = self.limit {
            list.tracks.truncate(lim);
        }
        let root = music::music_root(&self.s);
        // Структура папки (пресет/карточка задачи): «плейлист» — <музыка>/<плейлист>,
        // «артист / альбом» — раскладка по трекам ниже, «в одну» — прямо в <музыка>.
        let layout = self.folder_layout();
        let sub_run = self.subscription_run();
        let force = effective_force(self.opts.force_redownload, sub_run);
        if !sub_run {
            if let Some(view) = &self.batch {
                // Capture before the output folder, collection journal or any
                // publication key is derived. Retrying preserves the admission
                // even if the resolver corrects duration/year/track number.
                // Force may be cleared on a retry, but a new force submission
                // uses a new Batch, just like a different processing policy.
                let binding = format!("{:?}", (&self.asked, &root,
                    self.publication_policy("admission"), self.s.music_numbers, layout, self.limit));
                if !view.freeze_music(&binding, &mut list, force, stable_recording) {
                    return fail(tr(
                        "Задание изменилось. Создайте новую загрузку.",
                        "The admitted music job changed. Start a new download.",
                    ));
                }
            }
        }
        let dir = match layout {
            MusicFolderLayout::Flat => root.clone(),
            _ if list.single => root.join(safe_name(
                list.tracks[0].artist.split(',').next().unwrap_or("").trim(),
                80,
            )),
            _ => root.join(safe_name(&list.name, 80)),
        };
        std::fs::create_dir_all(&dir).map_err(|e| {
            DlError::Failed(tr_format!(
                "Не удалось создать папку: {e}",
                "couldn't create folder: {e}"
            ))
        })?;
        // SQLite-журнал задачи и одноразовый импорт старого корневого архива.
        let archive_db = match crate::db::Db::global() {
            Ok(db) => Some(db),
            Err(error) => {
                self.log(tr_format!(
                    "Архив музыки недоступен: {error}",
                    "music archive unavailable: {error}"
                ));
                None
            }
        };
        let dir_scope = archive_db.and_then(|db| match crate::db::dir_key(&dir) {
            Ok(scope) => Some((db, scope)),
            Err(error) => {
                self.log(tr_format!("Архив музыки недоступен: {error}", "music archive unavailable: {error}"));
                None
            }
        });
        let root_scope = if dir == root {
            None
        } else {
            archive_db.and_then(|db| match crate::db::dir_key(&root) {
                Ok(scope) => Some((db, scope)),
                Err(error) => {
                    self.log(tr_format!("Архив музыки недоступен: {error}", "music archive unavailable: {error}"));
                    None
                }
            })
        };
        if let Some((db, scope)) = &dir_scope {
            if let Err(error) =
                crate::db::music_archive_migrate_legacy(db, scope, &dir.join(ARCHIVE))
            {
                self.log(music_archive_error(&error.to_string()));
            }
        }
        if dir != root {
            if let Some((db, scope)) = &root_scope {
                if let Err(error) = crate::db::music_archive_migrate_legacy(db, scope, &root.join(ARCHIVE)) {
                    self.log(music_archive_error(&error.to_string()));
                }
            }
        }
        if !list.single {
            self.log(tr_format!(
                "{} «{}»: {total} трек(ов){}",
                "{} «{}»: {total} track(s){}",
                list.service,
                list.name,
                if list.tracks.len() < total {
                    tr_format!(
                        ", качаю первые {}",
                        ", downloading the first {}",
                        list.tracks.len()
                    )
                } else {
                    String::new()
                }
            ));
        }

        let history = if sub_run {
            let Some(db) = archive_db else {
                return fail(tr(
                    "Не удалось записать архив подписки: база данных недоступна.",
                    "couldn't write subscription archive: database unavailable.",
                ));
            };
            Some((db, subscription_scope(&self.asked)))
        } else {
            None
        };
        // Первая проверка подписки на плейлист: запоминаем всё, что уже есть.
        if let Some((db, scope)) = history.as_ref().filter(|_| self.opts.seed_only) {
            let seeded = crate::db::music_archive_insert(
                db,
                scope,
                &list.tracks.iter().map(|t| t.key.clone()).collect::<Vec<_>>(),
            );
            if let Err(error) = seeded {
                return fail(tr_format!(
                    "Не удалось записать архив подписки: {error}",
                    "couldn't write subscription archive: {error}"
                ));
            }
            let msg = tr_format!(
                "Подписка «{}»: запомнил {} трек(ов) — дальше буду качать только новые.",
                "subscription «{}»: recorded {} track(s) — only new tracks will download.",
                list.name,
                list.tracks.len()
            );
            self.log(msg.clone());
            self.p = Progress {
                stage: "done".into(),
                percent: 100.0,
                message: msg,
                title: list.name.clone(),
                ..Default::default()
            };
            self.emit();
            return Ok(Vec::new());
        }
        let n = list.tracks.len();
        let width = n.to_string().len().max(2);
        // Уже есть в этой папке (с любого сервиса, по «исполнитель — название» в именах файлов) — пропускаем.
        // Есть в другой папке «Музыка» — копируем оттуда, а не качаем заново.
        // Фоновые прогоны подписок (ссылка — подписка) старое не перекачивают: удалили
        // файл — не заливаем всё заново. «Скачивать заново» — только у ручных задач.
        if force {
            self.log(tr("«скачивать заново» — скачаю треки заново, даже если они уже в папке.", "«re-download» — downloading tracks again, even if they already exist in the folder."));
        }
        // Целевой формат задачи (`music_file_format`/пресет): файл на диске в другом
        // формате «уже есть» не считается — opus не закрывает запрос flac.
        // «Как есть»/«best» — любой формат совпадает по определению.
        let want_ext = match self.audio_format().as_str() {
            "best" => None,
            f => Some(f.to_string()),
        };
        use crate::queue::batch::{Journal, ScopeLock, Status};
        let journal = if !list.single && !sub_run && cfg!(target_os = "windows") {
            if let Some(view) = self.batch.clone() {
                let collection = if self.asked.starts_with("vgdlist:") {
                    format!("list:{:?}", (&list.service, &list.name))
                } else {
                    self.asked.clone()
                };
                let scope = format!("{:?}", (collection, &dir, self.publication_policy("collection"), self.s.music_numbers, layout));
                let db = archive_db.ok_or_else(|| DlError::Failed(tr("архив недоступен", "archive unavailable").into()))?;
                let lease = ScopeLock::acquire_in(&crate::appinfo::data_dir(), &scope, || self.check_cancel())?;
                Some(Journal::begin(db, view, lease, &list.name, &list.tracks, force)
                    .map_err(|e| DlError::Failed(music_archive_error(&e.to_string())))?)
            } else { None }
        } else { None };
        // Take both archive and filesystem snapshots after acquiring the collection lock.
        let archive_keys: Vec<String> = list.tracks.iter().map(|t| t.key.clone()).collect();
        let dir_snapshot = dir_scope.as_ref().and_then(|(db, scope)| {
            match crate::db::music_archive_keys(db, scope, &archive_keys) {
                Ok(rows) => Some((*db, rows)),
                Err(error) => {
                    self.log(music_archive_error(&error.to_string()));
                    None
                }
            }
        });
        let root_snapshot = root_scope.as_ref().and_then(|(db, scope)| {
            match crate::db::music_archive_keys(db, scope, &archive_keys) {
                Ok(rows) => Some((*db, rows)),
                Err(error) => {
                    self.log(music_archive_error(&error.to_string()));
                    None
                }
            }
        });
        let seen = match &history {
            Some((db, scope)) => subscription_seen(
                db, scope, &archive_keys,
                dir_snapshot.as_ref().map_or(&[], |(_, rows)| rows.as_slice()),
            ).map_err(|e| DlError::Failed(music_archive_error(&e.to_string())))?,
            None => Default::default(),
        };
        let have_here = existing_tracks(&dir);
        let have_all = existing_tracks(&root);
        if let Some((db, entries)) = &dir_snapshot {
            if let Err(error) = reconcile_archive(db, entries, &list.tracks, &have_here) {
                self.log(music_archive_error(&error.to_string()));
            }
        }
        if let Some((db, entries)) = &root_snapshot {
            if dir != root {
                if let Err(error) = reconcile_archive(db, entries, &list.tracks, &have_all) {
                    self.log(music_archive_error(&error.to_string()));
                }
            }
        }
        let numbers = self.s.music_numbers && !list.single;
        // Queue retries retain the admission. Direct CLI runs are separate admissions.
        let admission = self.batch.clone().unwrap_or_default();
        let ledger_dir = crate::appinfo::data_dir().join("source-ledger");
        let policy = self.publication_policy(&admission.1);
        let donors = std::sync::Arc::new(have_all);
        let mut skipped = 0;
        let mut todo = std::collections::VecDeque::new();
        let mut album_pos: std::collections::HashMap<String, usize> =
            std::collections::HashMap::new();
        for (i, t) in list.tracks.iter().enumerate() {
            // Номер: по порядку в списке, а в дискографии — по порядку внутри альбома.
            let num = if list.by_album {
                let c = album_pos.entry(t.album.clone()).or_insert(0);
                *c += 1;
                *c
            } else {
                i + 1
            };
            let policy = row_policy(&policy, t, i);
            let dest = track_directory(layout, &root, &dir, list.by_album, t);
            let prefix = numbers.then(|| format!("{:0width$}", num, width = if list.by_album { 2 } else { width }));
            let key = Publication::key(&dest, t, prefix.as_deref(), &policy);
            // Resolve interrupted commits before legacy title-only disk heuristics.
            if present(&Publication::receipt(&ledger_dir, &key))
                || present(&Publication::barrier(&ledger_dir, &dest, t, prefix.as_deref(), &policy)) {
                let owner = Publication::acquire(&ledger_dir, &dest, t, prefix.as_deref(), &policy, || self.check_cancel())?;
                if let (Some(path), Some(log)) = (owner.resume()?, journal.as_ref()) {
                    if !force {
                        log.record(i, Status::Verified, tr("уже проверено", "already verified"), Some(&path));
                        skipped += 1;
                        continue;
                    }
                }
                todo.push_back((i, num, t.clone()));
                continue;
            }
            if let Some(log) = &journal {
                self.check_cancel().inspect_err(|_| log.cancel())?;
                let tk = track_key(&t.artist, &t.title);
                let album_dir = matches!(layout, MusicFolderLayout::ArtistAlbum)
                    .then(|| root.join(safe_name(&artist1_of(t), 80)).join(safe_name(&t.album, 100)));
                let files = if album_dir.is_some() { donors.get(&tk) } else { have_here.get(&tk) };
                // A proven version is checked by the worker. A different source
                // with the same title must not be satisfied by the old row.
                let known_identity = stable_recording(t);
                if batch_needs_download(log, i, if known_identity { None } else { files }, album_dir.as_deref(), want_ext.as_deref(), force) {
                    todo.push_back((i, num, t.clone()));
                } else {
                    skipped += 1;
                }
                continue;
            }
            if seen.contains(&t.key) {
                skipped += 1;
                continue;
            }
            todo.push_back((i, num, t.clone()));
        }
        if skipped > 0 && !todo.is_empty() {
            self.log(tr_format!(
                "Уже есть в этой папке: {skipped} — пропускаю.",
                "already in this folder: {skipped} — skipping."
            ));
        }
        let mut m3u: Vec<(usize, String)> = Vec::new();
        let total = todo.len();
        let queue = std::sync::Arc::new(std::sync::Mutex::new(todo));
        let started = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let (tx, rx) = std::sync::mpsc::channel::<(usize, Track, R<Got>, String)>();
        // Раскладка «артист / альбом» идёт от корня музыки — копия для воркеров.
        let track_root = root.clone();
        // Несколько треков сразу: поиск и скачивание идут параллельно (быстрее в 2–3 раза).
        let workers = if list.single { 1 } else { 4 }.min(total.max(1));
        let mut handles = Vec::new();
        for _ in 0..workers {
            let mut w = self.fork();
            let (queue, started, tx) = (queue.clone(), started.clone(), tx.clone());
            let (dir, single, by_album) = (dir.clone(), list.single, list.by_album);
            let (layout, track_root) = (layout, track_root.clone());
            let ledger_dir = ledger_dir.clone();
            let policy = policy.clone();
            let donors = donors.clone();
            // Номер в имени файла — можно выключить в настройках музыки.
            let numbers = w.s.music_numbers && !single;
            handles.push(std::thread::spawn(crate::net::inherit_proxy(move || loop {
                let Some((i, num, t)) = queue.lock().unwrap().pop_front() else {
                    break;
                };
                if w.check_cancel().is_err() {
                    break;
                }
                if let Err(e) = w.wait_proxy() {
                    let _ = tx.send((i, t, Err(e), String::new()));
                    break;
                }
                let k = started.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
                w.p = Progress {
                    notice: w.p.notice.clone(),
                    stage: "info".into(),
                    title: t.display(),
                    item: if single {
                        String::new()
                    } else {
                        format!("{k}/{total}")
                    },
                    message: tr_format!("Ищу: {}", "searching: {}", t.display()),
                    ..Default::default()
                };
                w.emit();
                let tdir = track_directory(layout, &track_root, &dir, by_album, &t);
                let policy = row_policy(&policy, &t, i);
                let prefix = numbers
                    .then(|| format!("{:0width$}", num, width = if by_album { 2 } else { width }));
                // Обрыв связи (переключили VPN) — ждём сеть и повторяем этот же трек, а не пропускаем его.
                let hints = donors.get(&track_key(&t.artist, &t.title)).map(Vec::as_slice).unwrap_or_default();
                let result = w.execute_music_job(&ledger_dir, &tdir, &t, num, prefix.as_deref(), &policy, force, hints);
                let stop = matches!(result, Err(DlError::Cancelled(_) | DlError::ReviewRequired | DlError::Deferred { .. }));
                let source = w.p.cascade.last().map(|a| a.source.clone()).unwrap_or_default();
                let _ = tx.send((i, t, result, source));
                if stop {
                    break;
                }
            })));
        }
        drop(tx);
        let mut published_paths = std::collections::HashSet::new();
        let mut final_format = None;
        let mut not_found: Vec<String> = Vec::new();
        let mut cancelled: Option<DlError> = None;
        let mut deferred: Option<DlError> = None;
        for (i, t, result, source) in rx {
            if let Some(log) = &journal {
                match &result {
                    Ok(got) => log.record(i, Status::Saved, &got.from, Some(&got.path)),
                    Err(DlError::Failed(m)) => log.record(i, Status::failure(m), &source, None),
                    Err(DlError::Cancelled(_)) => log.record(i, Status::Cancelled, "", None),
                    Err(DlError::ReviewRequired) => log.record_hold(i, None, true),
                    Err(DlError::Deferred { retry_after }) => log.record_deferred(i, *retry_after),
                }
            }
            match result {
                Ok(Got { path, from, url }) => {
                    if self.music_preset() == MusicPreset::HiRes {
                        let description = saved_audio_format(&path);
                        self.log(format!("«{}» — {from}: {description}", t.display()));
                        final_format = Some(format!("{from} · {description}"));
                    }
                    // Пустые базовые теги FLAC дописываются из трека (любой источник).
                    for (db, scope) in dir_scope.iter().chain(history.iter()) {
                        if let Err(error) =
                            crate::db::music_archive_insert(db, scope, &[t.key.clone()])
                        {
                            self.log(music_archive_error(&error.to_string()));
                        }
                    }
                    if self.s.source_log && !url.is_empty() {
                        super::note_source(&path, &from, &url, &self.asked);
                    }
                    if let Ok(rel) = path.strip_prefix(&dir) {
                        m3u.push((i, rel.to_string_lossy().replace('\\', "/")));
                    }
                    let saved = path.to_string_lossy().into_owned();
                    if published_paths.insert(saved.clone()) { self.results.push(saved); }
                }
                Err(DlError::ReviewRequired) => {
                    if !matches!(deferred, Some(DlError::Deferred { retry_after: None })) {
                        deferred = Some(DlError::ReviewRequired);
                    }
                }
                Err(e @ DlError::Deferred { retry_after }) => {
                    if retry_after.is_some() && matches!(deferred, Some(DlError::ReviewRequired)) { continue; }
                    self.log(e.to_string());
                    let retry_after = match deferred.take() {
                        Some(DlError::Deferred { retry_after: previous }) => match (previous, retry_after) {
                            (Some(a), Some(b)) => Some(a.max(b)),
                            _ => None,
                        },
                        _ => retry_after,
                    };
                    deferred = Some(DlError::Deferred { retry_after });
                }
                Err(DlError::Cancelled(m)) => cancelled = Some(DlError::Cancelled(m)),
                Err(DlError::Failed(m)) => {
                    self.errors += 1;
                    not_found.push(if list.single && self.music_preset() == MusicPreset::HiRes {
                        // The job title already names the track. Keep the specific cause
                        // inside the queue's 200-character error preview.
                        first_line(&m)
                    } else {
                        t.display()
                    });
                    self.log(tr_format!(
                        "Ошибка: не скачался «{}»: {}",
                        "error: couldn't download «{}»: {}",
                        t.display(),
                        first_line(&m)
                    ));
                }
            }
        }
        for h in handles {
            let _ = h.join();
        }
        // Only clean owned attempt directories. Other jobs can still be active.
        if let Some(c) = cancelled.or_else(|| self.check_cancel().err()) {
            if let Some(log) = &journal { log.cancel(); }
            return Err(c);
        }
        if !list.single && !m3u.is_empty() && layout == MusicFolderLayout::Playlist {
            // Плейлист для плеера: дописываем новые треки к уже скачанным раньше.
            let p = dir.join(format!("{}.m3u8", safe_name(&list.name, 80)));
            let mut lines: Vec<String> = std::fs::read_to_string(&p)
                .map(|t| {
                    t.lines()
                        .map(String::from)
                        .filter(|l| !l.is_empty() && l != "#EXTM3U")
                        .collect()
                })
                .unwrap_or_default();
            // Порядок плейлиста: с номерами — по именам файлов, без номеров — новые треки в порядке списка.
            m3u.sort();
            for (_, f) in m3u {
                if !lines.contains(&f) {
                    lines.push(f);
                }
            }
            if self.s.music_numbers {
                lines.sort();
            }
            let _ = std::fs::write(&p, format!("#EXTM3U\n{}\n", lines.join("\n")));
        }
        super::remove_empty_dirs(&root.join(".parts"));
        if let Some(e) = deferred { return Err(e); }
        self.finish_music(&list.name, &dir, sub_run, skipped, &not_found, final_format)
    }

    fn finish_music(
        &mut self,
        title: &str,
        dir: &Path,
        sub_run: bool,
        skipped: usize,
        not_found: &[String],
        final_format: Option<String>,
    ) -> R<Vec<String>> {
        if let Some(t) = self.batch.as_ref().and_then(|b| b.totals()).filter(|t| t.successful != t.total) {
            let msg = tr_format!("получено {} из {} · не скачано {}", "received {} of {} · missing {}", t.successful, t.total, t.total - t.successful);
            self.log(msg.clone());
            self.p.title = title.into();
            self.p.message = msg;
            self.emit();
            return Ok(self.results.clone());
        }
        if self.results.is_empty() && self.errors > 0 {
            return fail(tr_format!(
                "Ни один трек не скачался: {}",
                "no tracks downloaded: {}",
                not_found.join("; ")
            ));
        }
        let mut msg = if self.results.is_empty() && sub_run {
            tr("Новых треков нет.", "no new tracks.").to_string()
        } else if self.results.is_empty() {
            tr(
                "Новых треков нет — всё уже есть в этой папке.",
                "no new tracks — they're all in this folder already.",
            )
            .to_string()
        } else {
            tr_format!(
                "Готово: {} трек(ов) в {}",
                "done: {} track(s) in {}",
                self.results.len(),
                dir.display()
            )
        };
        if self.results.len() == 1 {
            if let Some(format) = final_format {
                // Queue::apply_finish replaces the transient message with a file
                // count. The notice survives and also preserves any playlist warning.
                if !self.p.notice.is_empty() {
                    self.p.notice.push('\n');
                }
                self.p.notice.push_str(&format);
            }
        }
        if skipped > 0 && !self.results.is_empty() {
            msg += &tr_format!(
                ", скачано раньше: {skipped}",
                ", previously downloaded: {skipped}"
            );
        }
        if !not_found.is_empty() {
            msg += &tr_format!(", не найдено: {}", ", not found: {}", not_found.len());
        }
        self.log(msg.clone());
        self.p = Progress {
            stage: "done".into(),
            percent: 100.0,
            files: self.results.clone(),
            message: msg,
            title: title.into(),
            notice: self.p.notice.clone(),
            ..Default::default()
        };
        self.emit();
        Ok(self.results.clone())
    }

    /// SoundCloud и YouTube Music: список разворачивает yt-dlp, звук берётся прямо оттуда.
    fn music_list_ytdlp(&mut self, url: &str) -> R<MusicList> {
        let args = super::preview::LIST_ARGS.map(str::to_owned);
        let info = self.json_with_login_retry(&args, url)?;
        let kind = info.get("_type").and_then(Value::as_str).unwrap_or("video");
        let service = if url.contains("soundcloud") {
            "SoundCloud"
        } else {
            "YouTube Music"
        };
        let to_track = |e: &Value| -> Option<Track> {
            let src = str_of(e, &["url", "webpage_url"]);
            let id = str_of(e, &["id"]);
            if src.is_empty() && id.is_empty() {
                return None;
            }
            let ie = str_of(e, &["ie_key", "extractor_key"]).to_lowercase();
            Some(Track {
                artist: str_of(e, &["artist", "creator", "uploader", "channel"])
                    .trim_end_matches(" - Topic")
                    .to_string(),
                title: str_of(e, &["track", "title"]),
                album: str_of(e, &["album"]),
                duration: e.get("duration").and_then(Value::as_f64),
                year: None,
                track_number: None,
                isrc: None,
                preview_url: None,
                cover: None,
                source: Some(if src.is_empty() {
                    format!("https://music.youtube.com/watch?v={id}")
                } else {
                    src
                }),
                key: format!(
                    "{}:{}",
                    if ie.is_empty() {
                        service.to_lowercase().replace(' ', "")
                    } else {
                        ie
                    },
                    if id.is_empty() {
                        str_of(e, &["url"])
                    } else {
                        id
                    }
                ),
            })
        };
        if kind == "playlist" || kind == "multi_video" {
            let tracks = info
                .get("entries")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(to_track)
                .collect();
            Ok(MusicList {
                name: str_of(&info, &["title", "id"]),
                service: service.into(),
                tracks,
                note: None,
                by_album: false,
                single: false,
            })
        } else {
            let mut t = to_track(&info).ok_or_else(|| {
                DlError::Failed(tr("не понял ссылку", "couldn't read link").into())
            })?;
            t.source = Some(str_of(&info, &["webpage_url"]).if_empty_else(url));
            Ok(MusicList {
                name: t.display(),
                service: service.into(),
                tracks: vec![t],
                note: None,
                by_album: false,
                single: true,
            })
        }
    }

    /// Финализация выполняется только после принятия победителя: ни один кандидат
    /// турнира не запускает повторные каталоги текстов/обложек или ffmpeg-теги.
    pub(super) fn acquire_one(&mut self, track: &Track, dir: &Path) -> R<(PathBuf, String)> {
        self.check_cancel()?;
        let policy = self.publication_policy(&self.batch.clone().unwrap_or_default().1);
        let got = self.execute_music_job(&crate::appinfo::data_dir().join("source-ledger"),
            dir, track, 1, None, &policy, self.opts.force_redownload, &[])?;
        Ok((got.path, got.from))
    }

    fn publication_policy(&self, admission: &str) -> String {
        format!("{admission}\n{:?}", (self.music_preset(), self.audio_format(), self.no_flac_action(),
            self.allow_variants_on(), self.prefer_uncensored_on(), self.verify_audio_on(),
            self.fingerprint_on(), self.anti_fake_on(), self.lyrics_on(),
            self.s.music_replace_dir, self.s.music_no_replace,
            (self.s.custom_source_priority, &self.s.music_order,
             self.player_sources.map(|p| (p.telegram, p.soulseek, p.trackers)))))
    }

    fn execute_music_job(&mut self, profile: &Path, dir: &Path, t: &Track, num: usize,
                         prefix: Option<&str>, policy: &str, force: bool, hints: &[PathBuf]) -> R<Got> {
        std::fs::create_dir_all(dir).map_err(io_failure)?;
        let mut owner = Publication::acquire(profile, dir, t, prefix, policy, || self.check_cancel())?;
        owner.forced = force;
        if !force && stable_recording(t) {
            owner.origin = Some(Publication::origin(profile, dir, t, prefix, policy));
        }
        if let Some(path) = owner.resume()? {
            return Ok(Got { path, from: tr("уже проверено", "already verified").into(), url: String::new() });
        }
        if let Some(origin) = &owner.origin {
            if present(origin) {
                let (path, state) = Publication::validated(origin, dir).map_err(io_failure)?;
                self.check_cancel()?;
                owner.write(&state).map_err(io_failure)?;
                return Ok(Got { path, from: tr("уже проверено", "already verified").into(), url: String::new() });
            }
            for hint in hints {
                self.check_cancel()?;
                let Some(parent) = hint.parent() else { continue };
                if parent == dir { continue; }
                let proof = Publication::origin(profile, parent, t, None, policy);
                if !present(&proof) { continue; }
                let (source, state) = Publication::validated(&proof, parent).map_err(io_failure)?;
                if source != *hint { continue; }
                let Commit::Saved {audio, lyrics, selected, forced: false, ..} = state else { return Err(io_failure(conflict())); };
                owner.selected = selected;
                let path = copy_track(&source, dir, t, prefix, &owner, &(audio, lyrics), &self.cancel, &mut |_| Ok(()))?;
                return Ok(Got {path, from: tr("копия уже скачанного", "copy of an existing download").into(),
                    url: source.to_string_lossy().into_owned()});
            }
        }
        let mut ledger = TrackLedger::open_in(profile, t);
        ledger.reset_if_forced(force);
        let mut dead = Default::default();
        let mut cleanup = TmpFiles::default();
        let workspace = create_hires_stage_dir(dir, "job").map_err(io_failure)?;
        cleanup.track_dir(&workspace);
        for attempt in 0..=30 {
            self.check_cancel()?;
            let stage = create_hires_stage_dir(&workspace, "attempt").map_err(io_failure)?;
            let mut files = TmpFiles::default();
            files.track_dir(&stage);
            files.track_dir(&stage.join(REPLACED_DIR));
            match self.music_track(t, num, &stage, prefix, &mut dead, &ledger) {
                Err(DlError::Failed(m)) if is_network_error(&m) && attempt < 30 => {
                    drop(files);
                    self.log(tr_format!("Связь оборвалась ({}) — повторю этот трек.",
                        "Connection lost ({}) — retrying this track.", first_line(&m)));
                    #[cfg(test)]
                    if self.music_fixture.is_some() { continue; }
                    self.wait_online()?;
                    ledger.reload();
                }
                result => {
                    let mut got = result?;
                    let replaced = got.path.parent() == Some(stage.join(REPLACED_DIR).as_path());
                    let dest = if replaced { dir.join(REPLACED_DIR) } else { dir.to_owned() };
                    std::fs::create_dir_all(&dest).map_err(io_failure)?;
                    files.track(&got.path);
                    self.check_cancel()?;
                    // Retain a fingerprint of the chosen source, never its raw URL.
                    use sha2::{Digest, Sha256};
                    let mut selected = Sha256::new();
                    selected.update(got.from.as_bytes());
                    selected.update([0]);
                    selected.update(got.url.as_bytes());
                    owner.selected = selected.finalize().to_vec();
                    let target = publish_job(&got.path, &dest, &owner, &self.cancel, &mut |_| Ok(()))?;
                    files.release(&got.path);
                    got.path = target;
                    return Ok(got);
                }
            }
        }
        unreachable!()
    }

    fn music_track(
        &mut self,
        t: &Track,
        num: usize,
        dir: &Path,
        name: Option<&str>,
        dead_hosts: &mut std::collections::HashSet<String>,
        ledger: &TrackLedger,
    ) -> R<Got> {
        let mut want = t.clone();
        let result = self.music_track_inner(t, &mut want, num, dir, name, dead_hosts, ledger)?;
        let replacement = dir.join(REPLACED_DIR);
        if !plain(dir, true) || !(owned_pair(dir, &result.path) || owned_pair(&replacement, &result.path)) {
            return Err(io_failure(conflict()));
        }
        let mut guard = TmpFiles::default();
        guard.track(&result.path);
        self.check_cancel()?;
        let _step = super::MusicStep::new(&self.cancel, std::time::Duration::from_secs(40));
        self.p.message = tr(
            "сохраняю теги и обложку / .lrc",
            "saving tags, cover art / .lrc",
        )
        .into();
        self.p.percent = 0.0;
        self.p.speed.clear();
        self.p.eta.clear();
        self.emit();
        #[cfg(test)]
        if let Some(mock) = &self.music_fixture {
            (mock.finalize)(&result.path)?;
        } else { self.finalize_music_track(&result.path, &mut want, num, &result.from)?; }
        #[cfg(not(test))]
        self.finalize_music_track(&result.path, &mut want, num, &result.from)?;
        self.check_cancel()?;
        if !crate::media::probe(&result.path).has_audio {
            return fail(tr("проверить файл", "check file"));
        }
        guard.release(&result.path);
        Ok(result)
    }

    /// Telegram channels first, then the optional configured bot. The C10
    /// matcher receives this job's explicit variant flags and every candidate
    /// is locally downloaded and verified before it can become a Got.
    #[cfg(feature = "p2p")]
    fn music_telegram_track(
        &mut self,
        want: &Track,
        _num: usize,
        dir: &Path,
        _name: Option<&str>,
        ledger: &TrackLedger,
        sample: &mut crate::fingerprint::ReferenceCache,
        hires: bool,
        mut bench_evidence: Option<&mut crate::bench::TelegramBenchEvidence>,
    ) -> R<Got> {
        if !self.source_allowed("telegram") { return Err(DlError::Cancelled(String::new())); }
        use crate::telegram_dl::{
            bot::{self, BotTrackOutcome, GrammersBotBackend},
            download,
            peers::{GrammersPeerBackend, PeerResolver, TokioPacing},
            search::{self, GrammersSearchBackend, SearchError},
            transport::{OperationDeadline, TelegramTransport},
        };
        use std::sync::Arc;
        use tokio_util::sync::CancellationToken;

        // Capture the MusicStep budget on the synchronous queue thread. All
        // Telegram work runs on the shared runtime and may not consult its TLS.
        let budget = super::music_step_remaining()
            .unwrap_or(std::time::Duration::from_secs(240));
        let token = CancellationToken::new();
        let deadline = match OperationDeadline::capture(token.clone(), Some(budget)) {
            Ok(deadline) => deadline,
            Err(error) => {
                if let Some(evidence) = bench_evidence.as_deref_mut() {
                    evidence.set_failure(telegram_transport_bench_failure(&error));
                }
                return Err(telegram_transport_dl_error(error));
            }
        };
        let settings = self.s.clone();
        let api_id = match crate::telegram_dl::auth::AuthCredentials::for_settings(&settings) {
            Some(credentials) => credentials.api_id,
            None => {
                if let Some(evidence) = bench_evidence.as_deref_mut() {
                    evidence.set_failure(crate::bench::TelegramBenchFailure::Access);
                }
                return fail(crate::telegram_dl::TelegramError::Configuration.to_string());
            }
        };
        let want = want.clone();
        let directory = dir.to_path_buf();
        let variants = self.allow_variants_on();
        let uncensored = self.prefer_uncensored_on();
        let data_dir = crate::accounts::telegram_dir();
        let account_id = std::fs::read(data_dir.join("telegram.session"))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
            .and_then(|value| value.get("authorized_user_id").and_then(Value::as_i64))
            .ok_or_else(|| DlError::Failed(tr("аккаунт Telegram не авторизован", "Telegram account is not authorized").into()));
        let account_id = match account_id {
            Ok(id) => id,
            Err(error) => {
                if let Some(evidence) = bench_evidence.as_deref_mut() {
                    evidence.set_failure(crate::bench::TelegramBenchFailure::Access);
                }
                return Err(error);
            }
        };
        let database = match crate::db::Db::global() {
            Ok(database) => database,
            Err(error) => {
                if let Some(evidence) = bench_evidence.as_deref_mut() {
                    evidence.set_failure(crate::bench::TelegramBenchFailure::Other);
                }
                return Err(DlError::Failed(error.to_string()));
            }
        };
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        let effective_force = effective_force(
            self.opts.force_redownload,
            self.subscription_run(),
        );
        let (watch_token, cancel_handle) = (token.clone(), self.cancel.clone());
        let watcher = std::thread::spawn(move || {
            while !watch_token.is_cancelled() {
                // The absolute OperationDeadline reports Timeout. This watcher
                // mirrors only caller cancellation, preserving Cancelled vs Timeout.
                if cancel_handle.is_cancelled() {
                    watch_token.cancel();
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        });
        let result = crate::p2p::block_on(async {
            let transport = TelegramTransport::open(
                &data_dir,
                &settings,
                api_id,
                deadline.clone(),
            )
            .await
            .map_err(|e| {
                if let Some(evidence) = bench_evidence.as_deref_mut() {
                    evidence.set_failure(telegram_transport_bench_failure(&e));
                }
                telegram_transport_dl_error(e)
            })?;
            let outcome = if settings.telegram_channels_enabled {
                self.p.message = tr("ищу в каналах telegram…", "searching telegram channels…").into();
                self.emit();
                let peer_transport = TelegramTransport::open(
                    &data_dir, &settings, api_id, deadline.clone(),
                )
                .await
                .map_err(|e| {
                    if let Some(evidence) = bench_evidence.as_deref_mut() {
                        evidence.set_failure(telegram_transport_bench_failure(&e));
                    }
                    telegram_transport_dl_error(e)
                })?;
                let peer_backend = GrammersPeerBackend::new(peer_transport, token.clone())
                    .with_deadline(deadline.clone());
                let resolver = PeerResolver::new(
                    Arc::new(peer_backend), Arc::new(TokioPacing), token.clone(),
                );
                let search_transport = TelegramTransport::open(
                    &data_dir, &settings, api_id, deadline.clone(),
                )
                .await
                .map_err(|e| {
                    if let Some(evidence) = bench_evidence.as_deref_mut() {
                        evidence.set_failure(telegram_transport_bench_failure(&e));
                    }
                    telegram_transport_dl_error(e)
                })?;
                let search_backend: Arc<dyn search::SearchBackend> =
                    if bench_evidence.is_some() {
                        Arc::new(BenchSearchBackend {
                        inner: Arc::new(GrammersSearchBackend::new(
                            search_transport,
                            deadline.clone(),
                        )),
                        stop_after_flood_wait: tokio_util::sync::CancellationToken::new(),
                        flood_wait_seen: std::sync::Arc::new(
                            std::sync::atomic::AtomicBool::new(false),
                        ),
                        })
                    } else {
                        Arc::new(GrammersSearchBackend::new(
                            search_transport,
                            deadline.clone(),
                        ))
                    };
                let outcome = search::search_music(
                    search_backend,
                    &resolver,
                    database,
                    account_id,
                    now,
                    &settings,
                    &want,
                    variants,
                    uncensored,
                    token.clone(),
                )
                .await;
                let search_flood_wait = outcome.failures.iter().any(|failure| {
                    matches!(
                        &failure.reason,
                        SearchError::ReviewRequired | SearchError::FloodWait { .. }
                    )
                });
                (outcome, search_flood_wait)
            } else {
                (search::SearchOutcome::default(), false)
            };
            let (outcome, search_flood_wait) = outcome;
            if self.cancel.is_cancelled() {
                if let Some(evidence) = bench_evidence.as_deref_mut() {
                    evidence.set_failure(crate::bench::TelegramBenchFailure::Cancelled);
                }
                return Err(DlError::Cancelled(String::new()));
            }
            let track = want.display();
            for (peer, reason) in &outcome.rejected {
                let source = telegram_source_label(peer);
                self.log(format!("«{track}» — {source}: {reason}"));
            }
            for failure in &outcome.failures {
                if let Some(evidence) = bench_evidence.as_deref_mut() {
                    use crate::telegram_dl::search::SearchError;
                    if matches!(&failure.reason, SearchError::Cancelled)
                        && !self.cancel.is_cancelled()
                        && search_flood_wait
                    {
                        continue;
                    }
                    evidence.set_failure(match &failure.reason {
                        SearchError::Cancelled => crate::bench::TelegramBenchFailure::Cancelled,
                        SearchError::Timeout | SearchError::ConnectionLost | SearchError::Unavailable
                        | SearchError::Proxy => crate::bench::TelegramBenchFailure::Network,
                        SearchError::ReviewRequired => crate::bench::TelegramBenchFailure::ReviewRequired,
                        SearchError::FloodWait { seconds } => crate::bench::TelegramBenchFailure::FloodWait {
                            seconds: *seconds,
                        },
                        SearchError::Session | SearchError::Rpc { .. } => {
                            crate::bench::TelegramBenchFailure::Access
                        }
                    });
                }
                if failure.reason != SearchError::Cancelled {
                    let source = telegram_source_label(&failure.peer_key);
                    let reason = telegram_search_error(&failure.reason);
                    self.log(tr_format!(
                        "«{track}» — {source}: ошибка поиска ({reason}).",
                        "«{track}» — {source}: search failed ({reason})."
                    ));
                }
            }
            let review = outcome.failures.iter().any(|f| matches!(f.reason, SearchError::ReviewRequired));
            if let Some(seconds) = outcome.failures.iter().filter_map(|failure| match &failure.reason {
                SearchError::FloodWait { seconds } => Some(*seconds),
                _ => None,
            }).reduce(crate::telegram_dl::error_policy::merge_wait_seconds) {
                if seconds > 0 && review { return Err(DlError::ReviewRequired); }
                return Err(telegram_deferred(seconds));
            }
            if review { return Err(DlError::ReviewRequired); }
            let mut best: Option<(_, Got, _, crate::bench::TelegramBenchAnalysis)> = None;
            let mut files = TmpFiles::default();
            let mut verified = 0;
            let had_candidates = !outcome.candidates.is_empty();
            let mut channel_transfer_failed = false;
            let headers = if bench_evidence.is_some() {
                // Keep the bench path without additional optional requests.
                transport.check_request(&deadline)
                    .map_err(telegram_transport_dl_error)?;
                vec![None; outcome.candidates.len()]
            } else {
                // The probe reprojects the persisted hold after draining/dropping
                // leases and carries terminal errors even at the deadline.
                download::probe_flac_candidates(
                    &transport,
                    &outcome.candidates,
                    deadline.clone(),
                )
                .await
                .map_err(telegram_transport_dl_error)?
            };
            let mut candidates: Vec<_> = outcome
                .candidates
                .into_iter()
                .zip(headers)
                .map(|(sourced, header)| {
                    let ceiling = header.as_ref().map(|quality| {
                        telegram_quality_score(Some(quality), sourced.candidate.bitrate_bps)
                    });
                    (ceiling, sourced)
                })
                .collect();
            candidates.sort_by_key(|(ceiling, _)| std::cmp::Reverse(*ceiling));
            let mut provisional_count = 0;
            'sources: for (ceiling, sourced) in candidates {
                if sourced.candidate.duration == 0 {
                    provisional_count += 1;
                    if provisional_count > 3 {
                        if provisional_count == 4 { self.log(tr("telegram: лимит проверки документов", "telegram: document verification limit")); }
                        continue;
                    }
                }
                if bench_evidence
                    .as_deref()
                    .is_some_and(|evidence| crate::bench::telegram_attempt_should_stop(evidence.failure))
                {
                    break;
                }
                self.check_cancel()?;
                if deadline.ensure_active().is_err() {
                    break;
                }
                // Verification can only lower declared FLAC quality. Never
                // prune a candidate whose header couldn't establish a ceiling.
                if ceiling.is_some_and(|ceiling| {
                    best.as_ref().is_some_and(|(score, _, _, _)| ceiling <= *score)
                }) {
                    continue;
                }
                let source = telegram_source_label(&sourced.source_peer_key);
                let transfer = if sourced.candidate.extension == "zip"
                    && sourced.candidate.size > crate::telegram_dl::candidate::MAX_DIRECT
                {
                    download::ranges::selected_zip(
                        &transport, &sourced, &directory, &deadline, &want.title, |p| files.track(p),
                    )
                } else {
                    download::download_candidate(&transport, &sourced, &directory, deadline.clone())
                        .await
                        .map(|path| {
                            files.track(&path);
                            if sourced.candidate.extension != "zip" {
                                return Ok(vec![path]);
                            }
                            let result = crate::telegram_dl::archive::extract(
                                &path, &sourced.candidate, &deadline, |p| files.track(p),
                            );
                            files.discard(&path);
                            result
                        })
                };
                let paths = match transfer {
                    Ok(Ok(paths)) => paths,
                    Ok(Err(reason)) => {
                        self.log(format!("«{track}» — {source}: {reason}"));
                        continue;
                    }
                    Err(crate::telegram_dl::download::DownloadError::Cancelled)
                        if self.cancel.is_cancelled() =>
                    {
                        return Err(DlError::Cancelled(String::new()));
                    }
                    Err(crate::telegram_dl::download::DownloadError::Cancelled) => {
                        if let Some(evidence) = bench_evidence.as_deref_mut() {
                            evidence.set_failure(crate::bench::TelegramBenchFailure::Cancelled);
                        }
                        continue;
                    }
                    Err(error) => {
                        channel_transfer_failed = true;
                        if let Some(evidence) = bench_evidence.as_deref_mut() {
                            evidence.set_failure(telegram_download_bench_failure(&error));
                        }
                        if matches!(&error, crate::telegram_dl::download::DownloadError::ReviewRequired) {
                            if best.is_some() { break 'sources; }
                            return Err(DlError::ReviewRequired);
                        }
                        if let crate::telegram_dl::download::DownloadError::FloodWait { seconds } = &error {
                            // Preserve an already verified local candidate; no further RPC.
                            if best.is_some() { break 'sources; }
                            return Err(telegram_deferred(*seconds));
                        }
                        let reason = telegram_download_error(&error);
                        self.log(tr_format!(
                            "«{track}» — {source}: кандидат не скачался ({reason}).",
                            "«{track}» — {source}: candidate download failed ({reason})."
                        ));
                        continue;
                    }
                };
                for path in paths {
                    self.check_cancel()?;
                    if deadline.ensure_active().is_err() { break 'sources; }
                    if let Err(reason) = verify_telegram_file(&path, &want, &sourced.candidate, false, variants) {
                        self.log(format!("«{track}» — {source}: {reason}"));
                        files.discard(&path);
                        continue;
                    }
                    let got = Got {
                        path: path.clone(),
                        from: source.clone(),
                        url: format!(
                            "telegram://{}/{}/{}",
                            sourced.source_peer_key,
                            sourced.candidate.message_id,
                            sourced.candidate.document_id
                        ),
                    };
                    let analysis = if bench_evidence.is_some() {
                        match self.bench_telegram_candidate_analysis(sample, &want, &path, &source) {
                            Ok(analysis)
                                if analysis.fft != crate::bench::verification::FftVerdict::Fake
                                    && !(analysis.fft
                                        == crate::bench::verification::FftVerdict::Error
                                        && hires) =>
                            {
                                Some(analysis)
                            }
                            Ok(_) => {
                                files.discard(&path);
                                continue;
                            }
                            Err(error) => {
                                self.log(tr_format!(
                                    "«{track}» — {source}: звук кандидата не совпал ({error}).",
                                    "«{track}» — {source}: candidate audio did not match ({error})."
                                ));
                                files.discard(&path);
                                continue;
                            }
                        }
                    } else {
                        if !self.check_source_spectrum(&path, &want, &source, ledger, "telegram", hires) {
                            files.discard(&path);
                            continue;
                        }
                        if let Err(reason) = self.sample_check(sample, &want, &path, &source) {
                            self.log(tr_format!(
                                "«{track}» — {source}: звук кандидата не совпал ({reason}).",
                                "«{track}» — {source}: candidate audio did not match ({reason})."
                            ));
                            files.discard(&path);
                            continue;
                        }
                        None
                    };
                    let quality = hires_quality(&path);
                    if quality.is_none() {
                        let reason = tr("не удалось проверить качество аудио", "audio quality could not be verified");
                        self.log(format!("«{track}» — {source}: {reason}"));
                        files.discard(&path);
                        continue;
                    }
                    let analysis = analysis.unwrap_or(crate::bench::TelegramBenchAnalysis {
                        fft: crate::bench::verification::FftVerdict::NotRun,
                        similarity: None,
                        reference_available: sample.frames().is_some(),
                        fft_ms: 0,
                        fingerprint_ms: 0,
                    });
                    let score = telegram_quality_score(quality.as_ref(), sourced.candidate.bitrate_bps);
                    if crate::bench::telegram_candidate_should_replace(
                        score,
                        best.as_ref().map(|(old, _, _, _)| *old),
                    ) {
                        if let Some((_, old, _, _)) = best.take() {
                            files.discard(&old.path);
                        }
                        best = Some((score, got, quality, analysis));
                    } else {
                        files.discard(&path);
                    }
                    verified += 1;
                    // High remains a speed-oriented preset; the Hi-Res tournament
                    // can compare every matching version within its existing deadline.
                    if !hires && verified == 3 {
                        break 'sources;
                    }
                }
            }
            self.check_cancel()?;
            if let Some((_, mut got, quality, analysis)) = best {
                let converted = self.wav_to_flac(&got.path)?;
                files.release(&converted);
                got.path = converted;
                if let Some(evidence) = bench_evidence.as_deref_mut() {
                    evidence.set_analysis(analysis);
                }
                self.log(telegram_selected(&track, &got, quality.as_ref()));
                return Ok(got);
            }
            if let Some(evidence) = bench_evidence.as_deref() {
                if matches!(
                    evidence.failure,
                    Some(crate::bench::TelegramBenchFailure::FloodWait { .. })
                ) {
                    return fail(evidence.fail_reason());
                }
            }
            if let Err(error) = deadline.ensure_active() {
                if let Some(evidence) = bench_evidence.as_deref_mut() {
                    evidence.set_failure(telegram_transport_bench_failure(&error));
                }
                return fail(error.to_string());
            }
            let should_stop_attempt = bench_evidence
                .as_deref()
                .is_some_and(|evidence| crate::bench::telegram_attempt_should_stop(evidence.failure));
            if !should_stop_attempt
                && crate::bench::telegram_should_use_bot(false, settings.telegram_bot_enabled)
            {
                let source = telegram_source_label("bot");
                self.log(tr_format!(
                    "«{track}» — {source}: запрашиваю flac.",
                    "«{track}» — {source}: requesting flac."
                ));
                self.p.message = tr("жду flac от deezload…", "waiting for flac from deezload…").into();
                self.emit();
                let bot_transport = TelegramTransport::open(
                    &data_dir,
                    &settings,
                    api_id,
                    deadline.clone(),
                )
                .await
                .map_err(|e| {
                    if let Some(evidence) = bench_evidence.as_deref_mut() {
                        evidence.set_failure(telegram_transport_bench_failure(&e));
                    }
                    telegram_transport_dl_error(e)
                })?;
                let backend = GrammersBotBackend::new_with_deadline(
                    TelegramTransport::open(
                        &data_dir,
                        &settings,
                        api_id,
                        deadline.clone(),
                    )
                    .await
                    .map_err(|e| {
                        if let Some(evidence) = bench_evidence.as_deref_mut() {
                            evidence.set_failure(telegram_transport_bench_failure(&e));
                        }
                        telegram_transport_dl_error(e)
                    })?,
                    token.clone(),
                    deadline.clone(),
                ).with_catalog(&settings, self.log.clone());
                let mut bot_track = want.clone();
                if let Some(key) = source_ledger::recording_key(&bot_track) {
                    bot_track.key = key;
                }
                match bot::request_track_until(
                    &backend,
                    database,
                    account_id,
                    now,
                    &bot_track,
                    settings.telegram_channels_enabled && outcome.definitive_empty,
                    effective_force,
                    token.clone(),
                    deadline.clone(),
                )
                .await
                {
                    BotTrackOutcome::Candidate(sourced) => {
                        let path = download::download_candidate(
                            &bot_transport,
                            &sourced,
                            &directory,
                            deadline.clone(),
                        )
                        .await
                        .map_err(|error| {
                            if self.cancel.is_cancelled() {
                                if let Some(evidence) = bench_evidence.as_deref_mut() {
                                    evidence.set_failure(crate::bench::TelegramBenchFailure::Cancelled);
                                }
                                return DlError::Cancelled(String::new());
                            }
                            if let Some(evidence) = bench_evidence.as_deref_mut() {
                                evidence.set_failure(telegram_download_bench_failure(&error));
                            }
                            if matches!(&error, download::DownloadError::ReviewRequired) { return DlError::ReviewRequired; }
                            if let download::DownloadError::FloodWait { seconds } = &error {
                                return telegram_deferred(*seconds);
                            }
                            let reason = telegram_download_error(&error);
                            DlError::Failed(tr_format!(
                                "«{track}» — {source}: файл не скачался ({reason}).",
                                "«{track}» — {source}: file download failed ({reason})."
                            ))
                        })?;
                        files.track(&path);
                        self.check_cancel()?;
                        if let Err(reason) = verify_bot_file(&path, backend.confirmed.get().unwrap_or(&want), &sourced.candidate) {
                            if let Some(evidence) = bench_evidence.as_deref_mut() {
                                evidence.set_failure(crate::bench::TelegramBenchFailure::RejectedCandidate);
                            }
                            return fail(format!("«{track}» — {source}: {reason}"));
                        }
                        let got = Got {
                            path,
                            from: source.clone(),
                            url: format!("telegram://bot/{}/{}", sourced.candidate.message_id, sourced.candidate.document_id),
                        };
                        let analysis = if bench_evidence.is_some() {
                            match self.bench_telegram_candidate_analysis(
                                sample,
                                &want,
                                &got.path,
                                &source,
                            ) {
                                Ok(analysis)
                                    if analysis.fft
                                        != crate::bench::verification::FftVerdict::Fake
                                        && !(analysis.fft
                                            == crate::bench::verification::FftVerdict::Error
                                            && hires) =>
                                {
                                    Some(analysis)
                                }
                                Ok(_) => {
                                    if let Some(evidence) = bench_evidence.as_deref_mut() {
                                        evidence.set_failure(crate::bench::TelegramBenchFailure::RejectedCandidate);
                                    }
                                    return fail(tr(
                                        "кандидат не прошёл проверку спектра",
                                        "candidate failed spectrum verification",
                                    ));
                                }
                                Err(error) => {
                                    if let Some(evidence) = bench_evidence.as_deref_mut() {
                                        evidence.set_failure(crate::bench::TelegramBenchFailure::RejectedCandidate);
                                    }
                                    return fail(error);
                                }
                            }
                        } else {
                            if !self.check_source_spectrum(&got.path, &want, &source, ledger, "telegram", hires) {
                                return fail(tr_format!(
                                "«{track}» — {source}: кандидат отклонён (спектр).",
                                "«{track}» — {source}: candidate rejected (spectrum)."
                                ));
                            }
                            if let Err(error) = self.sample_check(sample, &want, &got.path, &source) {
                                return fail(error);
                            }
                            None
                        };
                        let quality = hires_quality(&got.path);
                        if hires && quality.is_none() {
                            return fail(tr("не удалось проверить разрядность, частоту или декодировать flac", "could not verify bit depth, sample rate or decode flac"));
                        }
                        let converted = self.wav_to_flac(&got.path)?;
                        files.release(&converted);
                        let got = Got { path: converted, ..got };
                        if let Some(evidence) = bench_evidence.as_deref_mut() {
                            if let Some(analysis) = analysis {
                                evidence.set_analysis(analysis);
                            }
                        }
                        self.log(telegram_selected(&track, &got, quality.as_ref()));
                        return Ok(got);
                    }
                    BotTrackOutcome::Error(bot::BotError::Cancelled)
                        if self.cancel.is_cancelled() =>
                    {
                        return Err(DlError::Cancelled(String::new()));
                    }
                    BotTrackOutcome::UserActionRequired { guidance } => {
                        if let Some(evidence) = bench_evidence.as_deref_mut() {
                            evidence.set_failure(crate::bench::TelegramBenchFailure::Access);
                        }
                        return Err(DlError::Failed(guidance.into()));
                    }
                    BotTrackOutcome::Error(error) => {
                        if let Some(evidence) = bench_evidence.as_deref_mut() {
                            evidence.set_failure(telegram_bot_bench_failure(&error));
                        }
                        if matches!(&error, bot::BotError::ReviewRequired) { return Err(DlError::ReviewRequired); }
                        if let bot::BotError::FloodWait { seconds } = &error {
                            return Err(telegram_deferred(*seconds));
                        }
                        return fail(format!("«{track}» — {source}: {error}"));
                    }
                    BotTrackOutcome::Unconfirmed(reason) => {
                        return fail(format!("«{track}» — {source}: {reason}"));
                    }
                    BotTrackOutcome::Inconclusive => {
                        return fail(tr_format!(
                            "«{track}» — {source}: настройка или поиск трека у бота не подтверждены.",
                            "«{track}» — {source}: bot setup or track lookup was not confirmed."
                        ));
                    }
                    BotTrackOutcome::HardMiss | BotTrackOutcome::SkippedHardMiss => {
                        if let Some(evidence) = bench_evidence.as_deref_mut() {
                            evidence.set_failure(crate::bench::TelegramBenchFailure::NoMatch);
                        }
                        let reason = tr("бот сообщил, что трек недоступен", "bot reported track unavailable");
                        return fail(format!("«{track}» — {source}: {reason}"));
                    }
                }
            }
            if outcome.inconclusive {
                if let Some(evidence) = bench_evidence.as_deref_mut() {
                    evidence.set_failure(crate::bench::TelegramBenchFailure::Other);
                }
                return fail(tr("поиск в telegram завершился не полностью", "telegram search did not complete"));
            }
            if channel_transfer_failed {
                if let Some(evidence) = bench_evidence.as_deref_mut() {
                    if evidence.failure.is_none() {
                        evidence.set_failure(crate::bench::TelegramBenchFailure::Network);
                    }
                }
                return fail(tr("файлы кандидатов не скачались", "candidate files could not be downloaded"));
            }
            if had_candidates {
                if let Some(evidence) = bench_evidence.as_deref_mut() {
                    evidence.set_failure(crate::bench::TelegramBenchFailure::RejectedCandidate);
                }
                return fail(tr("кандидаты не прошли проверку аудио", "candidates did not pass audio verification"));
            }
            if let Some(evidence) = bench_evidence.as_deref_mut() {
                evidence.set_failure(crate::bench::TelegramBenchFailure::NoMatch);
            }
            Err(DlError::Failed(tr("ничего похожего не нашлось в Telegram", "no Telegram match found").into()))
        });
        token.cancel();
        let _ = watcher.join();
        // The durable gate may have recorded a possible-send hold while an
        // actual Telegram operation was cancelled. A shared, attempt-local
        // marker carries that hold to the queue's system-pause path without
        // replacing the caller's Cancelled error or blocking unrelated jobs.
        use crate::telegram_dl::Hold;
        let observed = match &result {
            Err(DlError::ReviewRequired) => Hold::NeedsReview,
            Err(DlError::Deferred { retry_after }) => Hold::after(*retry_after),
            _ => Hold::Clear,
        };
        if self.cancel.is_cancelled() || observed != Hold::Clear {
            self.cancel.remember_telegram_hold(observed.merge(crate::telegram_dl::profile_hold(&data_dir)));
        }
        if let Some(evidence) = bench_evidence.as_deref_mut() {
            if self.cancel.is_cancelled() {
                evidence.set_failure(crate::bench::TelegramBenchFailure::Cancelled);
            } else if result.is_err() && evidence.analysis.is_none() && evidence.failure.is_none() {
                evidence.set_failure(crate::bench::TelegramBenchFailure::Other);
            }
        }
        result
    }

    #[cfg(not(feature = "p2p"))]
    fn music_telegram_track(
        &mut self,
        _want: &Track,
        _num: usize,
        _dir: &Path,
        _name: Option<&str>,
        _ledger: &TrackLedger,
        _sample: &mut crate::fingerprint::ReferenceCache,
        _hires: bool,
        mut evidence: Option<&mut crate::bench::TelegramBenchEvidence>,
    ) -> R<Got> {
        if let Some(evidence) = evidence.as_deref_mut() {
            evidence.failure = Some(crate::bench::TelegramBenchFailure::Access);
        }
        fail(tr("P2P нет в этой сборке", "Telegram unavailable in this build"))
    }

    /// Один трек: в обычном режиме сначала прямой источник; в строгом — только список пользователя.
    fn music_track_inner(
        &mut self,
        t: &Track,
        want: &mut Track,
        num: usize,
        dir: &Path,
        name: Option<&str>,
        dead_hosts: &mut std::collections::HashSet<String>,
        ledger: &TrackLedger,
    ) -> R<Got> {
        // «фиты, ремиксы и каверы» — общий вход каскада музыки: строгий отсев
        // гостей/ремиксов или разрешение вариантов на каждый трек задачи.
        crate::music::set_variants_allowed(self.allow_variants_on());
        // «оригинал без цензуры» — на каждый трек задачи: очищенные версии
        // отсекаются по названию, на Soulseek открытые поднимаются.
        crate::music::set_uncensored_preferred(self.prefer_uncensored_on());
        // Каскад начинается заново у каждого трека (обрыв связи повторяет этот же трек —
        // попытки прошлого захода не должны прилипать к нему).
        self.p.cascade.clear();
        #[cfg(test)]
        if self.music_fixture.is_some() {
            let mut bc = BandcampRoute::new(None, Default::default());
            return self.run_hires_tournament(t, want, num, dir, name, dead_hosts, ledger, &mut bc);
        }
        // Маршрут Bandcamp на этот трек: кука входа и общий индекс коллекции
        // (грузится только когда он реально нужен).
        let mut bc = self.bandcamp_route();
        // Ранний путь «как есть» с собственного сервиса трека: в lossless-пресетах
        // (High/HiRes) сначала ищется честный FLAC — прямой lossy-источник берёт
        // эшелон 3 каскада (если no_flac_action == BestLossy).
        let early_direct = matches!(
            self.music_preset(),
            MusicPreset::Medium | MusicPreset::Custom
        ) && !self.s.custom_source_priority
            && !t.key.starts_with("bandcamp:");
        // Bandcamp: yt-dlp по source идёт фоллбэком после каскада (поток mp3-128 хуже
        // прямого FLAC со страницы релиза), поэтому в ранний путь не попадает.
        let direct = t
            .source
            .as_deref()
            .filter(|_| early_direct)
            .and_then(|src| {
                let kind = direct_source_kind(src).unwrap_or_default();
                // This path accepts the service's native lossy stream, even
                // when the requested output format is FLAC.
                (!self.ledger_skips(ledger, kind, false, None)).then_some((src, kind))
            });
        if let Some((src, kind)) = direct {
            // Сервер ответил 5xx / не дождались ответа (у VK бывает 504) — повторяем, а не ищем замену сразу.
            let mut info = self.music_info(src);
            for wait in [3, 8] {
                match &info {
                    Err(DlError::Failed(m)) if is_temporary_http(m) => {
                        self.log(tr_format!(
                            "«{}»: сервер не ответил ({}) — повторю через {wait} с.",
                            "«{}»: server didn't respond ({}) — retrying in {wait} s.",
                            want.display(),
                            first_line(m)
                        ));
                        self.sleep(std::time::Duration::from_secs(wait))?;
                        info = self.music_info(src);
                    }
                    _ => break,
                }
            }
            match info {
                Ok(info) => {
                    if want.title.is_empty() {
                        want.title = str_of(&info, &["track", "title"]);
                    }
                    if want.artist.is_empty() {
                        want.artist = str_of(&info, &["artist", "creator", "uploader"])
                            .trim_end_matches(" - Topic")
                            .to_string();
                    }
                    fill_missing_track_metadata(want, &info);
                    let page = str_of(&info, &["webpage_url", "original_url"]).if_empty_else(src);
                    let blocked = crate::media::info_has_lossless_audio(&info)
                        && self.ledger_skips(ledger, kind, true, None);
                    match (!blocked).then(|| self.music_download(info, want, num, dir, name, false))
                    {
                        None => {}
                        Some(Ok(p)) => {
                            // Фейковый lossless (апскейл из mp3) — выбрасываем и ищем настоящий дальше.
                            if !self.check_source_spectrum(&p, want, &page, ledger, kind, false) {
                                self.log(tr_format!("«{}» не подошёл с сервиса — ищу замену.", "«{}» didn't match on the source service — looking for a replacement.",
                                    want.display()
                                ));
                                self.cascade(
                                    &source_key(t),
                                    "failed",
                                    tr(
                                        "flac пережат из lossy (спектр)",
                                        "fake lossless upscaled from lossy (spectrum check)",
                                    ),
                                );
                            } else {
                                if t.key.starts_with("vk:") {
                                    self.log(tr_format!(
                                        "«{}» — взял из VK.",
                                        "«{}» — downloaded from VK.",
                                        want.display()
                                    ));
                                }
                                let from = if t.key.starts_with("vk:") {
                                    "VK".to_string()
                                } else {
                                    site_of(&page)
                                };
                                self.cascade(&source_key(t), "ok", format!("взял с {from}"));
                                return Ok(Got {
                                    path: p,
                                    from,
                                    url: page,
                                });
                            }
                        }
                        Some(Err(e @ (DlError::Deferred { .. } | DlError::ReviewRequired))) => return Err(e),
                        Some(Err(DlError::Cancelled(m))) => return Err(DlError::Cancelled(m)),
                        // Обрыв связи — не повод искать замену: вернёмся к этому же треку, когда сеть появится.
                        Some(Err(DlError::Failed(m))) if is_network_error(&m) => return fail(m),
                        Some(Err(DlError::Failed(m))) => {
                            self.log(tr_format!("«{}» не скачался с сервиса ({}) — ищу замену.", "«{}» couldn't download from the source ({}) — looking for a replacement.",
                                want.display(),
                                first_line(&m)
                            ));
                            self.cascade(&source_key(t), "failed", first_line(&m));
                        }
                    }
                }
                Err(e @ (DlError::Deferred { .. } | DlError::ReviewRequired)) => return Err(e),
                Err(DlError::Cancelled(m)) => return Err(DlError::Cancelled(m)),
                Err(DlError::Failed(m)) if is_network_error(&m) => return fail(m),
                Err(DlError::Failed(m)) => {
                    // В плейлисте SoundCloud у дальних треков нет названия (только api-v2…/tracks/ID), а защищённый
                    // (DRM) трек не отдаёт сведений обычным запросом — спросим без форматов: название и автор есть.
                    if want.title.is_empty() || want.artist.is_empty() {
                        if let Ok(meta) = self.music_meta(src) {
                            if want.title.is_empty() {
                                want.title = str_of(&meta, &["track", "title"]);
                            }
                            if want.artist.is_empty() {
                                want.artist = str_of(&meta, &["artist", "creator", "uploader"])
                                    .trim_end_matches(" - Topic")
                                    .to_string();
                            }
                            if want.duration.is_none() {
                                want.duration = meta.get("duration").and_then(Value::as_f64);
                            }
                        }
                    }
                    if want.title.is_empty() && !src.contains("/tracks/") {
                        // Название из ссылки: soundcloud.com/автор/название-трека
                        want.title = src
                            .trim_end_matches('/')
                            .rsplit('/')
                            .next()
                            .unwrap_or("")
                            .replace('-', " ");
                    }
                    self.log(tr_format!(
                        "«{}» недоступен на сервисе ({}) — ищу замену.",
                        "«{}» unavailable at source ({}) — looking for a replacement.",
                        want.display(),
                        first_line(&m)
                    ));
                    self.cascade(&source_key(t), "failed", first_line(&m));
                }
            }
        }
        // В строгом режиме исходный сервис не получает привилегии: замена нужна, если его нет
        // в списке или очередь до него ещё не дошла. Поэтому music_no_replace применяется только к обычному режиму.
        // Bandcamp — до этой проверки: прямой FLAC со страницы релиза это сам сервис, а не замена.
        if !self.s.custom_source_priority {
            if let Some(page) = t
                .key
                .strip_prefix("bandcamp:")
                .filter(|_| !self.ledger_skips(ledger, "bandcamp", true, None))
            {
                self.bandcamp_load(&mut bc);
                match self.music_bandcamp_key(page, &want, num, dir, name, &mut bc) {
                    Ok(g) => {
                        if self.check_source_spectrum(
                            &g.path, want, "Bandcamp", ledger, "bandcamp", false,
                        ) {
                            return Ok(g);
                        }
                        self.log(tr_format!(
                            "«{}» не подошёл с Bandcamp — ищу замену.",
                            "«{}» didn't match on Bandcamp — looking for a replacement.",
                            want.display()
                        ));
                        self.cascade(
                            "bandcamp",
                            "failed",
                            tr(
                                "flac пережат из lossy (спектр)",
                                "fake lossless upscaled from lossy (spectrum check)",
                            ),
                        );
                    }
                    Err(e @ (DlError::Deferred { .. } | DlError::ReviewRequired)) => return Err(e),
                    Err(DlError::Cancelled(m)) => return Err(DlError::Cancelled(m)),
                    Err(DlError::Failed(m)) if is_network_error(&m) => {
                        // Мёртвый узел (bandcamp/CDN) — не оффлайн: если интернет жив, это
                        // провал источника, а не глобальный сбой — каскад идёт дальше.
                        if !self.net_source_down("bandcamp", "Bandcamp", &m) {
                            return fail(m);
                        }
                    }
                    // Платный некуюпленный релиз: не ошибка, а штатный пропуск;
                    // страница уже помечена, поздний yt-dlp её не повторит.
                    Err(DlError::Failed(m))
                        if m.contains(crate::bandcamp_dl::paid_skip_reason()) =>
                    {
                        self.cascade(
                            "bandcamp",
                            "skipped",
                            crate::bandcamp_dl::paid_skip_reason(),
                        );
                        self.log(tr_format!(
                            "«{}»: Bandcamp — {} — ищу дальше.",
                            "«{}»: Bandcamp — {} — trying other sources.",
                            want.display(),
                            crate::bandcamp_dl::paid_skip_reason()
                        ));
                    }
                    // Прямого скачивания нет (не $0 и не куплен) — это не ошибка,
                    // а штатный пропуск: дальше трек ищут обычные источники.
                    Err(DlError::Failed(m)) if m.contains("нет прямого скачивания") =>
                    {
                        self.cascade("bandcamp", "skipped", first_line(&m));
                        self.log(tr_format!("«{}»: нет прямого скачивания с Bandcamp (не $0 и не куплен) — ищу замену.", "«{}»: no direct download from Bandcamp (neither $0 nor purchased) — looking for a replacement.",
                            want.display()
                        ));
                    }
                    Err(DlError::Failed(m)) => self.log(tr_format!(
                        "«{}» не скачался с Bandcamp ({}) — ищу замену.",
                        "«{}» couldn't download from Bandcamp ({}) — looking for a replacement.",
                        want.display(),
                        first_line(&m)
                    )),
                }
            }
        }
        if !self.s.custom_source_priority && t.source.is_some() && self.s.music_no_replace {
            return fail(tr(
                "недоступен на сервисе, замену не ищу (выключено в настройках музыки)",
                "unavailable at source, not looking for a replacement (disabled in music settings)",
            ));
        }
        // В обычном режиме трек Яндекса скачивается напрямую до поиска замен.
        if !self.s.custom_source_priority {
            if let (Some(id), true) = (
                t.key.strip_prefix("yandex:"),
                self.s.yandex_acc
                    && crate::yandex_acc::logged_in()
                    && !self.ledger_skips(ledger, "yandex", self.yandex_strict(), None),
            ) {
                // lossless-пресеты берут с Яндекса сначала только FLAC; «средний» — нативный поток.
                let lossy_only = ledger.skip("yandex", true, None) == Some(Skip::FakeSpectrum);
                match self.yandex_download(
                    id,
                    want,
                    num,
                    dir,
                    name,
                    self.yandex_strict(),
                    lossy_only,
                ) {
                    Ok(g) => {
                        if self.check_source_spectrum(
                            &g.path,
                            want,
                            tr("Яндекс Музыка", "Yandex Music"),
                            ledger,
                            "yandex",
                            false,
                        ) {
                            self.cascade(
                                "yandex",
                                "ok",
                                tr("взял с Яндекс Музыки", "downloaded from Yandex Music"),
                            );
                            return Ok(g);
                        }
                        self.log(tr_format!(
                            "«{}» не подошёл с Яндекса — ищу замену.",
                            "«{}» didn't match on Yandex — looking for a replacement.",
                            want.display()
                        ));
                        self.cascade(
                            "yandex",
                            "failed",
                            tr(
                                "flac пережат из lossy (спектр)",
                                "fake lossless upscaled from lossy (spectrum check)",
                            ),
                        );
                    }
                    Err(e @ (DlError::Deferred { .. } | DlError::ReviewRequired)) => return Err(e),
                    Err(DlError::Cancelled(m)) => return Err(DlError::Cancelled(m)),
                    Err(DlError::Failed(m)) if is_network_error(&m) => {
                        // Мёртвый узел CDN (strm-*.strm.yandex.net) — не оффлайн: если интернет
                        // в целом жив, это провал источника, каскад идёт дальше.
                        if !self.net_source_down("yandex", tr("Яндекс Музыка", "Yandex Music"), &m)
                        {
                            return fail(m);
                        }
                    }
                    Err(DlError::Failed(m)) => {
                        self.log(tr_format!(
                            "«{}» не скачался с Яндекса ({}) — ищу замену.",
                            "«{}» couldn't download from Yandex ({}) — looking for a replacement.",
                            want.display(),
                            first_line(&m)
                        ));
                        self.cascade("yandex", "failed", first_line(&m));
                    }
                }
            }
            // KHInsider: трек из их альбома — качаем прямо с его страницы (FLAC в lossless, MP3 в lossy).
            if let Some(k) = t.key.strip_prefix("khinsider:").filter(|_| {
                !self.ledger_skips(ledger, "khinsider", crate::accounts::lossless(&self.s), None)
            }) {
                match self.music_khinsider_key(k, &want, num, dir, name) {
                    Ok(g) => {
                        if self.check_source_spectrum(
                            &g.path, want, "KHInsider", ledger, "khinsider", false,
                        ) {
                            return Ok(g);
                        }
                        self.log(tr_format!(
                            "«{}» не подошёл с KHInsider — ищу замену.",
                            "«{}» didn't match on KHInsider — looking for a replacement.",
                            want.display()
                        ));
                        self.cascade(
                            "khinsider",
                            "failed",
                            tr(
                                "flac пережат из lossy (спектр)",
                                "fake lossless upscaled from lossy (spectrum check)",
                            ),
                        );
                    }
                    Err(e @ (DlError::Deferred { .. } | DlError::ReviewRequired)) => return Err(e),
                    Err(DlError::Cancelled(m)) => return Err(DlError::Cancelled(m)),
                    Err(DlError::Failed(m)) if is_network_error(&m) => {
                        if !self.net_source_down("khinsider", "KHInsider", &m) {
                            return fail(m);
                        }
                    }
                    Err(DlError::Failed(m)) => self.log(tr_format!(
                        "«{}» не скачался с KHInsider ({}) — ищу замену.",
                        "«{}» couldn't download from KHInsider ({}) — looking for a replacement.",
                        want.display(),
                        first_line(&m)
                    )),
                }
            }
            // Internet Archive: файл уже выбран при разборе раздачи — качаем напрямую.
            if let Some(k) = t
                .key
                .strip_prefix("ia:")
                .filter(|_| !self.ledger_skips(ledger, "ia", true, None))
            {
                match self.music_ia_key(k, &want, num, dir, name) {
                    Ok(g) => {
                        if self.check_source_spectrum(
                            &g.path, want, "Internet Archive", ledger, "ia", false,
                        ) {
                            return Ok(g);
                        }
                        self.log(tr_format!("«{}» не подошёл с Internet Archive — ищу замену.", "«{}» didn't match on Internet Archive — looking for a replacement.",
                            want.display()
                        ));
                        self.cascade("ia", "failed", tr("flac пережат из lossy (спектр)", "fake lossless upscaled from lossy (spectrum check)"));
                    }
                    Err(e @ (DlError::Deferred { .. } | DlError::ReviewRequired)) => return Err(e),
                    Err(DlError::Cancelled(m)) => return Err(DlError::Cancelled(m)),
                    Err(DlError::Failed(m)) if is_network_error(&m) => {
                        if !self.net_source_down("ia", "Internet Archive", &m) {
                            return fail(m);
                        }
                    }
                    Err(DlError::Failed(m)) => self.log(tr_format!("«{}» не скачался с Internet Archive ({}) — ищу замену.", "«{}» couldn't download from Internet Archive ({}) — looking for a replacement.",
                        want.display(),
                        first_line(&m)
                    )),
                }
            }
        }
        // Если прямой источник намеренно пропущен, для поиска по списку могут понадобиться его метаданные.
        if self.s.custom_source_priority && want.title.is_empty() {
            if let Some(src) = t.source.as_ref().filter(|src| {
                !self.ledger_skips(
                    ledger,
                    direct_source_kind(src).unwrap_or_default(),
                    false,
                    None,
                )
            }) {
                if let Ok(meta) = self.music_meta(src) {
                    want.title = str_of(&meta, &["track", "title"]);
                    want.artist = str_of(&meta, &["artist", "creator", "uploader"])
                        .trim_end_matches(" - Topic")
                        .to_string();
                    want.duration = meta.get("duration").and_then(Value::as_f64);
                }
            }
        }
        if want.title.is_empty() {
            return fail(tr("нет названия для поиска", "no title to search for"));
        }
        // Замены — в отдельную подпапку (только для сервисов, где у трека есть свой звук: VK, SoundCloud…).
        let replaced_dir;
        let dir = if t.source.is_some() && self.s.music_replace_dir {
            replaced_dir = dir.join(REPLACED_DIR);
            let _ = std::fs::create_dir_all(&replaced_dir);
            replaced_dir.as_path()
        } else {
            dir
        };
        // Нет ISRC (Spotify без ключа, VK, Яндекс) — узнаём его у Deezer: так находится точная запись.
        if want.isrc.is_none() && !want.artist.is_empty() {
            self.p.message =
                tr_format!("Уточняю трек: {}", "identifying track: {}", want.display());
            self.emit();
            // Список со страницы Deezer (расширение) — без id трека: тогда ищем ISRC по названию.
            want.isrc = match want
                .key
                .strip_prefix("deezer:")
                .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
            {
                Some(id) => music::deezer_track_isrc(id), // трек из каталога Deezer — ISRC одним запросом
                None => music::deezer_isrc(&want),
            };
        }
        // Эталон для проверки по звуку: строится один раз при первом кандидате
        // (preview сервиса → Deezer/iTunes → ленивый нативный поток), дальше — кэш.
        // Сверка выключена настройкой — кэш сразу resolved-None, шагов каскада нет.
        let mut sample = if self.fingerprint_on() {
            crate::fingerprint::ReferenceCache::new()
        } else {
            crate::fingerprint::ReferenceCache::disabled()
        };
        // Маршрутизация пресетов (CONTRACT.md 2.1). «Свой» — прежний порядок
        // источников из настроек; «средний» — нативный lossy без P2P и шлюзов;
        // «высокий» — эшелоны честного FLAC с фоллбэком на lossy; «hi-res» — турнир.
        // Регион трека (кириллица/CJK) двигает порядок внутри пресета; «свой»
        // (ручной порядок пользователя) не трогается никогда.
        let region = crate::music::detect_track_region(&want.artist, &want.title);
        match self.music_preset() {
            MusicPreset::High => {
                if !self.lossless_now() {
                    // Явный lossy-формат («mp3»/«opus») при «высоком»: FLAC-эшелоны зря
                    // скачали бы файл ради перекодирования — берём нативный lossy сразу.
                    let order = lossy_order_for(&self.s, region);
                    return self.run_cascade(t, want, num, dir, name, &order, false, &mut sample, dead_hosts, ledger, &mut bc);
                }
                let mut order = high_order_region(
                    high_order(&self.s),
                    region,
                    self.prefer_uncensored_on(),
                    self.lossless_now(),
                );
                if region == music::TrackRegion::Global {
                    prioritize_global_lossless_sources(&mut order);
                    move_after(&mut order, "ia", "bandcamp");
                }
                // Региональная перестановка уже сделана: подтверждённый коллекцией
                // купленный трек/альбом поднимает bandcamp на 0, остальные не двигаются.
                self.bandcamp_load(&mut bc);
                {
                    let active = self.bandcamp_active();
                    let mut fetch = |url: &str, timeout: u64| {
                        crate::bandcamp_dl::fetch_tralbum_fast(url, active, timeout, &|m| {
                            self.log(m)
                        })
                    };
                    bc.promote(
                        &mut order,
                        MusicPreset::High,
                        self.s.custom_source_priority,
                        true,
                        want,
                        &mut fetch,
                    );
                }
                if region != music::TrackRegion::Global {
                    move_after(&mut order, "bandcamp", "telegram");
                }
                match self.run_cascade(t, want, num, dir, name, &order, true, &mut sample, dead_hosts, ledger, &mut bc) {
                    Ok(g) => Ok(g),
                    Err(e @ (DlError::Deferred { .. } | DlError::ReviewRequired)) => Err(e),
                    Err(DlError::Cancelled(m)) => Err(DlError::Cancelled(m)),
                    Err(DlError::Failed(m)) => match self.no_flac_action() {
                        NoFlacAction::Skip => {
                            self.log(tr_format!(
                                "Честный FLAC не нашёлся: {}",
                                "no genuine FLAC found: {}",
                                first_line(&m)
                            ));
                            fail(tr("честный FLAC не найден", "no genuine FLAC found"))
                        }
                        NoFlacAction::BestLossy => {
                            self.log(tr_format!("Честный FLAC не нашёлся ({}) — беру лучший lossy без апконверта.", "no genuine FLAC found ({}) — using best lossy with no upconversion.",
                                first_line(&m)
                            ));
                            let order = lossy_order_for(&self.s, region);
                            self.run_cascade(t, want, num, dir, name, &order, false, &mut sample, dead_hosts, ledger, &mut bc)
                        }
                    },
                }
            }
            MusicPreset::Medium => {
                let order = lossy_order_for(&self.s, region);
                self.run_cascade(t, want, num, dir, name, &order, false, &mut sample, dead_hosts, ledger, &mut bc)
            }
            MusicPreset::HiRes => {
                self.run_hires_tournament(t, want, num, dir, name, dead_hosts, ledger, &mut bc)
            }
            MusicPreset::Custom => {
                let order = crate::accounts::source_order_for_format(&self.s, self.lossless_now());
                // Строгий порядок не меняем, но коллекцию для права на платную
                // покупку читаем, если bandcamp вообще участвует и нужен lossless.
                if order.contains(&"bandcamp") && self.lossless_now() {
                    self.bandcamp_load(&mut bc);
                }
                self.run_cascade(t, want, num, dir, name, &order, false, &mut sample, dead_hosts, ledger, &mut bc)
            }
        }
    }

    /// Каскад по заданному порядку источников (пресет или настройки): у каждого
    /// источника — свой обработчик (yt-dlp-поиск или прямой), спектральная проверка
    /// и сверка по звуку. `yandex_strict` — Яндекс участвует только lossless-потоком
    /// (эшелон 1 «высокого»); в lossy-проходе он отдаёт нативный поток как есть.
    #[allow(clippy::too_many_arguments)]
    fn run_cascade(
        &mut self,
        t: &Track,
        want: &mut Track,
        num: usize,
        dir: &Path,
        name: Option<&str>,
        order: &[&'static str],
        yandex_strict: bool,
        mut sample: &mut crate::fingerprint::ReferenceCache,
        dead_hosts: &mut std::collections::HashSet<String>,
        ledger: &TrackLedger,
        bc: &mut BandcampRoute,
    ) -> R<Got> {
        let mut queries: Vec<(&str, &str, String)> = Vec::new();
        let base = format!(
            "{} {}",
            want.artist.split(',').next().unwrap_or("").trim(),
            want.title
        )
        .trim()
        .to_string();
        let artist1 = want
            .artist
            .split(',')
            .next()
            .unwrap_or("")
            .trim()
            .to_string();
        // Порядок задаёт вызывающий (пресет или source_order). P2P и hi-res не участвуют
        // вне lossless — молчаливый пропуск выглядел как «не качается», поэтому одна
        // строка в журнал на трек.
        let mut lossless_skip_said = false;
        let lossy_fallback = !yandex_strict
            && matches!(self.music_preset(), MusicPreset::High | MusicPreset::HiRes);
        for kind in order.iter().copied() {
            if !self.source_allowed(kind) { continue; }
            let label = crate::i18n::music_source_label(kind);
            #[cfg(not(feature = "p2p"))]
            if matches!(kind, "soulseek" | "trackers") {
                self.cascade(
                    kind,
                    "skipped",
                    tr("P2P нет в этой сборке", "P2P unavailable in this build"),
                );
                continue;
            }
            #[cfg(feature = "p2p")]
            if matches!(kind, "soulseek" | "trackers")
                && (!self.lossless_now() // P2P отдаёт только lossless
                    || (kind == "soulseek" && (self.s.slsk_username.is_empty() || self.s.slsk_password.is_empty())))
            {
                if !self.lossless_now() && !lossless_skip_said {
                    self.log(tr_format!("soulseek, трекеры, hi-res и Internet Archive участвуют только в формате flac/«как есть» — «{}» ищу в lossy.", "Soulseek, trackers, Hi-Res and Internet Archive are only used for FLAC/«as is» — looking for a lossy copy of «{}».",
                        want.display()
                    ));
                    lossless_skip_said = true;
                }
                self.cascade(
                    kind,
                    "skipped",
                    if kind == "soulseek"
                        && (self.s.slsk_username.is_empty() || self.s.slsk_password.is_empty())
                    {
                        tr("нужен вход Soulseek", "Soulseek sign-in needed")
                    } else {
                        tr(
                            "участвует только в flac/«как есть»",
                            "only used for FLAC/«as is»",
                        )
                    },
                );
                continue;
            }
            // Hi-Res шлюз отдаёт только настоящий lossless — в lossy-формате пропускается.
            if kind == "hires" && !self.lossless_now() {
                self.cascade(
                    kind,
                    "skipped",
                    tr(
                        "участвует только в flac/«как есть»",
                        "only used for FLAC/«as is»",
                    ),
                );
                continue;
            }
            // Internet Archive отдаёт только FLAC (оригиналы) — в lossy-формате пропускается.
            if kind == "ia" && !self.lossless_now() {
                if !lossless_skip_said {
                    self.log(tr_format!("soulseek, трекеры, hi-res и Internet Archive участвуют только в формате flac/«как есть» — «{}» ищу в lossy.", "Soulseek, trackers, Hi-Res and Internet Archive are only used for FLAC/«as is» — looking for a lossy copy of «{}».",
                        want.display()
                    ));
                    lossless_skip_said = true;
                }
                self.cascade(
                    kind,
                    "skipped",
                    tr(
                        "участвует только в flac/«как есть»",
                        "only used for FLAC/«as is»",
                    ),
                );
                continue;
            }
            // Звук качает напрямую только по своему токену и только lossless (FLAC).
            if kind == "zvuk"
                && (!self.lossless_now() || crate::zvuk_dl::token_of(&self.s).is_none())
            {
                self.cascade(
                    kind,
                    "skipped",
                    if crate::zvuk_dl::token_of(&self.s).is_none() {
                        tr("нужен токен Звука", "Zvuk token needed")
                    } else {
                        tr(
                            "участвует только в flac/«как есть»",
                            "only used for FLAC/«as is»",
                        )
                    },
                );
                continue;
            }
            // Bandcamp-трек из прямой ссылки уже пробовали привилегированным путём
            // выше — второй поиск того же релиза в каскаде не нужен.
            if kind == "bandcamp"
                && !self.s.custom_source_priority
                && t.key.starts_with("bandcamp:")
            {
                continue;
            }
            // Bandcamp в каскаде отдаёт только FLAC ($0/купленные) — в lossy-формате
            // пропускается, как hires/ia/netease/zvuk.
            if kind == "bandcamp" && !self.lossless_now() {
                self.cascade(
                    kind,
                    "skipped",
                    tr(
                        "участвует только в flac/«как есть»",
                        "only used for FLAC/«as is»",
                    ),
                );
                continue;
            }
            // Hitmoz отдаёт только lossy MP3 — в строгом lossless-проходе «высокого»
            // пропускается (в Medium/lossy-фоллбэке yandex_strict == false и он работает).
            if kind == "hitmoz" && yandex_strict {
                self.cascade(
                    kind,
                    "skipped",
                    tr("hitmoz — только lossy (MP3)", "Hitmoz — lossy only (MP3)"),
                );
                continue;
            }
            match kind {
                // В обычном режиме исходный VK/Яндекс уже пробовали выше. В строгом — ищем на его позиции.
                "vk" if !self.s.custom_source_priority && t.key.starts_with("vk:") => {}
                "yandex" if !self.s.custom_source_priority && t.key.starts_with("yandex:")
                    && !lossy_fallback => {}
                "vk" | "yandex" => queries.push((kind, label, base.clone())),
                // P2P: один запрос на источник, без дублей с кавычками.
                #[cfg(feature = "p2p")]
                "soulseek" | "trackers" if !base.is_empty() => {
                    queries.push((kind, label, base.clone()))
                }
                // Deezer, Hi-Res шлюз, KHInsider, Internet Archive, NetEase, Звук,
                // Bandcamp и Hitmoz качают напрямую через свои страницы/API —
                // строка поиска им нужна только внутри.
            "deezer" | "hires" | "khinsider" | "ia" | "netease" | "zvuk" | "bandcamp" | "telegram"
                | "hitmoz" => queries.push((kind, label, base.clone())),
                _ => {
                    if let (Some(isrc), "ytmusic") = (&want.isrc, kind) {
                        queries.push(("ytmusic", label, format!("\"{isrc}\"")));
                    }
                    queries.push((kind, label, base.clone()));
                    // Редкие треки находятся точнее, если исполнитель в кавычках.
                    if !artist1.is_empty() && kind != "soundcloud" && kind != "audius" {
                        queries.push((kind, label, format!("\"{artist1}\" {}", want.title)));
                    }
                }
            }
        }
        // Для проверки отдельного источника: VGD_ONLY_SOURCE=audius (или ytmusic, soundcloud, youtube).
        if let Ok(only) = std::env::var("VGD_ONLY_SOURCE") {
            queries.retain(|(k, _, _)| *k == only.as_str());
        }
        // Deezer без личного ARL/своих фидов не пробуем: публичные фиды ARL мертвы,
        // и каждый трек ждал бы их таймауты по 20–30 секунд до открытия breaker'а.
        if !crate::accounts::active(&self.s, "deezer") {
            queries.retain(|(k, _, _)| *k != "deezer");
        }
        let mut last_err = String::from(tr("ничего похожего не нашлось", "no match found"));
        let mut tried = std::collections::HashSet::new();
        // «skipped» по заморозке уже говорили (не дублируем на второй quoted-запрос).
        let mut yt_skip_said: std::collections::HashSet<&str> = std::collections::HashSet::new();
        // P2P-запрос: один на источник (Soulseek или трекеры) — качает напрямую,
        // минуя yt-dlp-цикл кандидатов. Жёсткий таймаут — в движке P2P.
        #[cfg(feature = "p2p")]
        let p2p_query = crate::p2p::SearchQuery {
            artist: want
                .artist
                .split(',')
                .next()
                .unwrap_or("")
                .trim()
                .to_string(),
            title: want.title.clone(),
            album: (!want.album.is_empty()).then(|| want.album.clone()),
            duration: want.duration.map(std::time::Duration::from_secs_f64),
            limit: 4,
        };
        #[cfg(feature = "p2p")]
        let p2p_only = std::env::var("VGD_ONLY_SOURCE").ok();
        // Попытка источника из yt-dlp-поиска копится по его запросам (обычный и в кавычках) —
        // в каскад уходит одна запись на источник; перед переходом к следующему она выгружается.
        let mut pending: Option<(&str, String, String)> = None;
        let mut current = None;
        let mut catalog = CatalogChecks::default();
        let mut ledger_blocked = false;
        let mut lossy_only = false;
        let result = 'search: {
            for (kind, label, q) in queries {
                if !self.source_allowed(kind) { continue; }
                if let Err(c) = self.check_cancel() {
                    break 'search Err(c);
                }
                // Защитная проверка конфигурации до pending и ledger. Формат
                // уже учтён при построении списка шагов.
                if kind == "netease" && !crate::accounts::netease_ready(&self.s) {
                    continue;
                }
                // Новый источник: попытка предыдущего (если ещё не выгружена) — в каскад.
                if pending.as_ref().is_some_and(|(pk, _, _)| *pk != kind) {
                    let (pk, st, rs) = pending.take().unwrap();
                    self.cascade(pk, &st, rs);
                }
                if current != Some(kind) {
                    if let Some(previous) = current.replace(kind) {
                        std::mem::take(&mut catalog).finish(ledger, previous);
                    }
                    let lossless = match kind {
                        "yandex" => {
                            yandex_strict
                                || (self.music_preset() == MusicPreset::Custom
                                    && self.audio_format() == "flac")
                        }
                        "deezer" => yandex_strict,
                        "khinsider" => crate::accounts::lossless(&self.s),
                        "soulseek" | "trackers" | "hires" | "ia" | "netease" | "zvuk"
                        | "bandcamp" => true,
                        _ => false,
                    };
                    ledger_blocked = self.ledger_skips(ledger, kind, lossless, None);
                    lossy_only = lossy_fallback
                        || (!lossless && ledger.skip(kind, true, None) == Some(Skip::FakeSpectrum));
                }
                if ledger_blocked {
                    continue;
                }
                // Telegram is lossless-only and never participates in Medium or
                // the High/Hi-Res lossy fallback pass.
                if kind == "telegram"
                    && !telegram_cascade_allowed(
                        self.music_preset(),
                        self.lossless_now(),
                        lossy_fallback,
                    )
                {
                    self.cascade(
                        kind,
                        "skipped",
                        tr("участвует только в lossless-режиме", "lossless modes only"),
                    );
                    continue;
                }
                // YouTube breaker: анти-бот/таймауты замораживают источник на 15 минут —
                // пропускаем мгновенно все его запросы (обычный и «в кавычках»).
                if matches!(kind, "youtube" | "ytmusic") && crate::pool_breaker::yt_is_open(kind) {
                    catalog.observe(CatalogReply::Inconclusive);
                    if yt_skip_said.insert(kind) {
                        self.cascade(kind, "skipped", yt_frozen_message());
                    }
                    continue;
                }
                let _step =
                    super::MusicStep::new(&self.cancel, std::time::Duration::from_secs(240));
                let spectrum = SourceSpectrum {
                    ledger,
                    kind,
                    tournament: false,
                };
                // Soulseek/трекеры: поиск и скачивание одним вызовом движка P2P.
                #[cfg(feature = "p2p")]
                if matches!(kind, "soulseek" | "trackers") {
                    if p2p_only.as_deref().is_some_and(|o| o != kind) {
                        continue;
                    }
                    let location = crate::i18n::music_source_location(kind);
                    self.p.message = tr_format!(
                        "Ищу {location}: {}",
                        "searching {location}: {}",
                        want.display()
                    );
                    self.emit();
                    match self.music_p2p_track(&p2p_query, &want, dir, name, kind, None) {
                        Ok(g) => {
                            if !self.check_source_spectrum(&g.path, want, &g.from, ledger, kind, false) {
                                self.cascade(
                                    kind,
                                    "failed",
                                    tr(
                                        "flac пережат из lossy (спектр)",
                                        "fake lossless upscaled from lossy (spectrum check)",
                                    ),
                                );
                                last_err = tr(
                                    "нашёлся flac, но пережат из lossy",
                                    "found FLAC, but it was upscaled from lossy",
                                )
                                .into();
                            } else {
                                // Тот ли это трек по звуку (эталон — каскад
                                // preview/каталоги/ленивый нативный, один на всех кандидатов).
                                match self.sample_check(&mut sample, &want, &g.path, label) {
                                    Ok(_) => {
                                        self.cascade(
                                            kind,
                                            "ok",
                                            tr_format!("взял {location}", "downloaded {location}"),
                                        );
                                        break 'search Ok(g);
                                    }
                                    Err(reason) => {
                                        self.cascade(kind, "failed", reason.clone());
                                        last_err = reason;
                                    }
                                }
                            }
                        }
                        Err(e @ (DlError::Deferred { .. } | DlError::ReviewRequired)) => break 'search Err(e),
                        Err(DlError::Cancelled(m)) => break 'search Err(DlError::Cancelled(m)),
                        Err(DlError::Failed(m)) if is_network_error(&m) => {
                            if !self.net_source_down(kind, label, &m) {
                                break 'search fail(m);
                            }
                            last_err = m;
                            continue;
                        }
                        Err(DlError::Failed(m)) => {
                            let line = first_line(&m);
                            // Причина в журнал: «искал, не нашёл» без пояснения сбивает с толку.
                            self.log(format!("{label}: {line}"));
                            self.cascade(kind, "failed", line.clone());
                            last_err = format!("{label}: {line}");
                        }
                    }
                    continue;
                }
                // Deezer: пул публичных ARL качает напрямую, без yt-dlp. Сбой его фида
                // не должен ронять остальные источники — идём дальше.
                if kind == "deezer" {
                    self.p.message =
                        tr_format!("Ищу: {label} — {}", "searching {label}: {}", want.display());
                    self.emit();
                    match self.music_deezer_track(want, dir, name, Some(spectrum), lossy_only) {
                        Ok(g) => match self.sample_check(&mut sample, &want, &g.path, label) {
                            Ok(_) => {
                                self.cascade(
                                    kind,
                                    "ok",
                                    tr_format!("взял: {label}", "downloaded from {label}"),
                                );
                                break 'search Ok(g);
                            }
                            Err(reason) => {
                                self.cascade(kind, "failed", reason.clone());
                                last_err = reason;
                            }
                        },
                        Err(e @ (DlError::Deferred { .. } | DlError::ReviewRequired)) => break 'search Err(e),
                        Err(DlError::Cancelled(m)) => break 'search Err(DlError::Cancelled(m)),
                        Err(DlError::Failed(m)) => {
                            // Причина в журнал: молчаливый переход к следующему источнику
                            // выглядит как «не захотел брать flac».
                            self.log(format!("{label}: {}", first_line(&m)));
                            self.cascade(kind, "failed", first_line(&m));
                            last_err = m;
                        }
                    }
                    continue;
                }
                // Hi-Res шлюз (Tidal/Qobuz): настоящий lossless без входа пользователя.
                if kind == "hires" {
                    self.p.message =
                        tr_format!("Ищу: {label} — {}", "searching {label}: {}", want.display());
                    self.emit();
                    match self.music_hires_track(&want, dir, name, dead_hosts) {
                        Ok(g) => {
                            if !self.check_source_spectrum(
                                &g.path,
                                want,
                                tr("Hi-Res шлюз", "Hi-Res gateway"),
                                ledger, kind, false,
                            ) {
                                self.cascade(
                                    kind,
                                    "failed",
                                    tr(
                                        "flac пережат из lossy (спектр)",
                                        "fake lossless upscaled from lossy (spectrum check)",
                                    ),
                                );
                                last_err = tr(
                                    "нашёлся flac, но пережат из lossy",
                                    "found FLAC, but it was upscaled from lossy",
                                )
                                .into();
                            } else {
                                match self.sample_check(&mut sample, &want, &g.path, label) {
                                    Ok(_) => {
                                        self.cascade(
                                            kind,
                                            "ok",
                                            tr_format!("взял: {label}", "downloaded from {label}"),
                                        );
                                        break 'search Ok(g);
                                    }
                                    Err(reason) => {
                                        self.cascade(kind, "failed", reason.clone());
                                        last_err = reason;
                                    }
                                }
                            }
                        }
                        Err(e @ (DlError::Deferred { .. } | DlError::ReviewRequired)) => break 'search Err(e),
                        Err(DlError::Cancelled(m)) => break 'search Err(DlError::Cancelled(m)),
                        Err(DlError::Failed(m)) => {
                            self.log(format!("{label}: {}", first_line(&m)));
                            self.cascade(kind, "failed", first_line(&m));
                            last_err = m;
                        }
                    }
                    continue;
                }
                // KHInsider: осты игр, FLAC (в lossless) или MP3 (в lossy), без входа.
                if kind == "khinsider" {
                    self.p.message =
                        tr_format!("Ищу: {label} — {}", "searching {label}: {}", want.display());
                    self.emit();
                    match self.music_khinsider_track(want, num, dir, name, Some(spectrum)) {
                        Ok(g) => {
                            self.cascade(
                                kind,
                                "ok",
                                tr_format!("взял: {label}", "downloaded from {label}"),
                            );
                            break 'search Ok(g);
                        }
                        Err(e @ (DlError::Deferred { .. } | DlError::ReviewRequired)) => break 'search Err(e),
                        Err(DlError::Cancelled(m)) => break 'search Err(DlError::Cancelled(m)),
                        Err(DlError::Failed(m)) => {
                            self.log(format!("{label}: {}", first_line(&m)));
                            self.cascade(kind, "failed", first_line(&m));
                            last_err = m;
                        }
                    }
                    continue;
                }
                // Internet Archive: только оригинальные FLAC-раздачи (в lossless).
                if kind == "ia" {
                    self.p.message =
                        tr_format!("Ищу: {label} — {}", "searching {label}: {}", want.display());
                    self.emit();
                    match self.music_ia_track(want, num, dir, name, 10, Some(spectrum)) {
                        Ok(g) => {
                            self.cascade(
                                kind,
                                "ok",
                                tr_format!("взял: {label}", "downloaded from {label}"),
                            );
                            break 'search Ok(g);
                        }
                        Err(e @ (DlError::Deferred { .. } | DlError::ReviewRequired)) => break 'search Err(e),
                        Err(DlError::Cancelled(m)) => break 'search Err(DlError::Cancelled(m)),
                        Err(DlError::Failed(m)) => {
                            self.log(format!("{label}: {}", first_line(&m)));
                            self.cascade(kind, "failed", first_line(&m));
                            last_err = m;
                        }
                    }
                    continue;
                }
                // NetEase: пул публичных шлюзов, только настоящий FLAC (jymaster → lossless).
                if kind == "netease" {
                    self.p.message =
                        tr_format!("Ищу: {label} — {}", "searching {label}: {}", want.display());
                    self.emit();
                    match self.music_netease_track(&want, dir, name) {
                        Ok(g) => {
                            if !self.check_source_spectrum(&g.path, want, label, ledger, kind, false) {
                                self.cascade(
                                    kind,
                                    "failed",
                                    tr(
                                        "flac пережат из lossy (спектр)",
                                        "fake lossless upscaled from lossy (spectrum check)",
                                    ),
                                );
                                last_err = tr(
                                    "нашёлся flac, но пережат из lossy",
                                    "found FLAC, but it was upscaled from lossy",
                                )
                                .into();
                            } else {
                                match self.sample_check(&mut sample, &want, &g.path, label) {
                                    Ok(_) => {
                                        self.cascade(
                                            kind,
                                            "ok",
                                            tr_format!("взял: {label}", "downloaded from {label}"),
                                        );
                                        break 'search Ok(g);
                                    }
                                    Err(reason) => {
                                        self.cascade(kind, "failed", reason.clone());
                                        last_err = reason;
                                    }
                                }
                            }
                        }
                        Err(e @ (DlError::Deferred { .. } | DlError::ReviewRequired)) => break 'search Err(e),
                        Err(DlError::Cancelled(m)) => break 'search Err(DlError::Cancelled(m)),
                        Err(DlError::Failed(m)) => {
                            self.log(format!("{label}: {}", first_line(&m)));
                            self.cascade(kind, "failed", first_line(&m));
                            last_err = m;
                        }
                    }
                    continue;
                }
                // Звук: прямой FLAC по своему токену (без токена источник пропущен выше).
                if kind == "zvuk" {
                    self.p.message =
                        tr_format!("Ищу: {label} — {}", "searching {label}: {}", want.display());
                    self.emit();
                    match self.music_zvuk_track(&want, dir, name) {
                        Ok(g) => {
                            if !self.check_source_spectrum(&g.path, want, label, ledger, kind, false) {
                                self.cascade(
                                    kind,
                                    "failed",
                                    tr(
                                        "flac пережат из lossy (спектр)",
                                        "fake lossless upscaled from lossy (spectrum check)",
                                    ),
                                );
                                last_err = tr(
                                    "нашёлся flac, но пережат из lossy",
                                    "found FLAC, but it was upscaled from lossy",
                                )
                                .into();
                            } else {
                                match self.sample_check(&mut sample, &want, &g.path, label) {
                                    Ok(_) => {
                                        self.cascade(
                                            kind,
                                            "ok",
                                            tr_format!("взял: {label}", "downloaded from {label}"),
                                        );
                                        break 'search Ok(g);
                                    }
                                    Err(reason) => {
                                        self.cascade(kind, "failed", reason.clone());
                                        last_err = reason;
                                    }
                                }
                            }
                        }
                        Err(e @ (DlError::Deferred { .. } | DlError::ReviewRequired)) => break 'search Err(e),
                        Err(DlError::Cancelled(m)) => break 'search Err(DlError::Cancelled(m)),
                        Err(DlError::Failed(m)) => {
                            self.log(format!("{label}: {}", first_line(&m)));
                            self.cascade(kind, "failed", first_line(&m));
                            last_err = m;
                        }
                    }
                    continue;
                }
                // Hitmoz: зеркала с прямыми MP3, без входа. Теги ставит сама
                // track-функция; спектральная проверка для lossy MP3 не нужна.
                if kind == "hitmoz" {
                    self.p.message =
                        tr_format!("Ищу: {label} — {}", "searching {label}: {}", want.display());
                    self.emit();
                    match self.music_hitmoz_track(&want, num, dir, name) {
                        Ok(g) => match self.sample_check(&mut sample, &want, &g.path, label) {
                            Ok(_) => {
                                self.cascade(
                                    kind,
                                    "ok",
                                    tr_format!("взял: {label}", "downloaded from {label}"),
                                );
                                break 'search Ok(g);
                            }
                            Err(reason) => {
                                self.cascade(kind, "failed", reason.clone());
                                last_err = reason;
                            }
                        },
                        Err(e @ (DlError::Deferred { .. } | DlError::ReviewRequired)) => break 'search Err(e),
                        Err(DlError::Cancelled(m)) => break 'search Err(DlError::Cancelled(m)),
                        Err(DlError::Failed(m)) => {
                            self.log(format!("{label}: {}", first_line(&m)));
                            self.cascade(kind, "failed", first_line(&m));
                            last_err = m;
                        }
                    }
                    continue;
                }
                // Bandcamp: быстрый поиск/$0-куплен проверка в общем бюджете ~8 с;
                // платный релиз — мгновенный `skipped`, превью не качается никогда.
                if kind == "bandcamp" {
                    self.p.message =
                        tr_format!("Ищу: {label} — {}", "searching {label}: {}", want.display());
                    self.emit();
                    match self.music_bandcamp_track(want, num, dir, name, Some(spectrum), bc) {
                        Ok(g) => match self.sample_check(&mut sample, &want, &g.path, label) {
                            Ok(_) => {
                                self.cascade(
                                    kind,
                                    "ok",
                                    tr_format!("взял: {label}", "downloaded from {label}"),
                                );
                                break 'search Ok(g);
                            }
                            Err(reason) => {
                                self.cascade(kind, "failed", reason.clone());
                                last_err = reason;
                            }
                        },
                        Err(e @ (DlError::Deferred { .. } | DlError::ReviewRequired)) => break 'search Err(e),
                        Err(DlError::Cancelled(m)) => break 'search Err(DlError::Cancelled(m)),
                        Err(DlError::Failed(m))
                            if m.contains(crate::bandcamp_dl::paid_skip_reason()) =>
                        {
                            self.log(tr_format!(
                                "«{}»: Bandcamp — {} — ищу дальше.",
                                "«{}»: Bandcamp — {} — trying other sources.",
                                want.display(),
                                crate::bandcamp_dl::paid_skip_reason()
                            ));
                            self.cascade(kind, "skipped", crate::bandcamp_dl::paid_skip_reason());
                            last_err = m;
                        }
                        Err(DlError::Failed(m)) if is_network_error(&m) => {
                            if !self.net_source_down(kind, label, &m) {
                                break 'search fail(m);
                            }
                            last_err = m;
                        }
                        Err(DlError::Failed(m)) => {
                            self.log(format!("{label}: {}", first_line(&m)));
                            self.cascade(kind, "failed", first_line(&m));
                            last_err = m;
                        }
                    }
                    continue;
                }
                if kind == "telegram" {
                    match self.music_telegram_track(
                        want, num, dir, name, ledger, &mut sample, false, None,
                    ) {
                        Ok(g) => break 'search Ok(g),
                        Err(e @ (DlError::Deferred { .. } | DlError::ReviewRequired)) => {
                            self.cascade(kind, "deferred", e.to_string());
                            break 'search Err(e);
                        }
                        Err(DlError::Cancelled(m)) => break 'search Err(DlError::Cancelled(m)),
                        Err(DlError::Failed(m)) => {
                            self.cascade(kind, "failed", first_line(&m));
                            last_err = m;
                        }
                    }
                    continue;
                }
                self.p.message =
                    tr_format!("Ищу: {label} — {}", "searching {label}: {}", want.display());
                self.emit();
                // YouTube: замер времени поиска и учёт провалов breaker'а
                // (анти-бот открывает сразу, таймауты — счётчиком).
                let yt_kind = matches!(kind, "youtube" | "ytmusic");
                let started = std::time::Instant::now();
                let search = self.music_search(kind, &q);
                let elapsed = started.elapsed();
                if yt_kind {
                    match &search {
                        Err(DlError::Failed(m)) => {
                            crate::pool_breaker::record_yt_failure(
                                kind,
                                m,
                                elapsed,
                                crate::net::online(),
                            );
                        }
                        Ok(_) => crate::pool_breaker::record_yt_success(),
                        _ => {}
                    }
                }
                catalog.observe(if super::music_step_remaining().is_some_and(|left| left.is_zero()) {
                    CatalogReply::Inconclusive
                } else {
                    CatalogSearch::reply(&search)
                });
                let cands = match search {
                    Ok(search) => search.candidates,
                    Err(e @ (DlError::Deferred { .. } | DlError::ReviewRequired)) => break 'search Err(e),
                    Err(DlError::Cancelled(m)) => break 'search Err(DlError::Cancelled(m)),
                    Err(DlError::Failed(m)) if is_network_error(&m) => {
                        if !self.net_source_down(kind, label, &m) {
                            break 'search fail(m);
                        }
                        pending = Some((kind, "failed".into(), first_line(&m)));
                        last_err = m;
                        continue;
                    }
                    Err(DlError::Failed(m)) => {
                        pending = Some((kind, "failed".into(), first_line(&m)));
                        last_err = m;
                        continue;
                    }
                };
                for (url, title, uploader, dur) in cands.into_iter().take(4) {
                    if super::music_step_remaining().is_some_and(|left| left.is_zero()) {
                        let reason =
                            tr("время источника вышло", "source time budget expired").to_string();
                        pending = Some((kind, "failed".into(), reason.clone()));
                        last_err = reason;
                        break;
                    }
                    // Один и тот же кандидат из разных запросов — проверяем один раз.
                    if !tried.insert(url.clone()) {
                        continue;
                    }
                    // Дешёвая проверка по выдаче (название, автор, длительность), полная — по сведениям трека.
                    if !title.is_empty()
                        && !music::matches(&want, &title, &uploader, dur)
                        && !music::matches(
                            &want,
                            &format!("{} {}", want.artist, title),
                            &uploader,
                            dur,
                        )
                    {
                        continue;
                    }
                    // Трек Яндекса: ссылку на файл берём только для подходящего по названию кандидата.
                    let url = match url.strip_prefix("yandexid:") {
                        Some(id) => {
                            // Строгая проверка ДО скачивания: у Яндекса в выдаче точные
                            // длительности и бывают мусорные названия («2») — отсеиваем без трафика.
                            if !yandex_candidate_ok(&want, &title, &uploader, dur) {
                                continue;
                            }
                            match crate::yandex_acc::file_url(id, self.lossless_now() && !lossy_only) {
                                Ok((u, codec)) => {
                                    if lossy_only && crate::yandex_acc::is_flac_codec(&codec) {
                                        continue;
                                    }
                                    // Строгий проход (эшелон 1 «высокого»/«hi-res») не берёт
                                    // сжатый поток: Яндекс отдал mp3/aac — lossless у трека
                                    // нет, каскад ищет настоящий FLAC дальше.
                                    let yformat = if lossy_only {
                                        "best".to_string()
                                    } else if yandex_strict {
                                        "flac".to_string()
                                    } else {
                                        self.audio_format()
                                    };
                                    if !yandex_codec_ok(&yformat, &codec) {
                                        let m = tr_format!(
                                            "Яндекс отдал {codec}, а нужен формат «{yformat}»",
                                            "Yandex returned {codec}, need «{yformat}»"
                                        );
                                        pending = Some((kind, "failed".into(), m.clone()));
                                        last_err = m;
                                        continue;
                                    }
                                    u
                                }
                                Err(e) => {
                                    pending = Some((kind, "failed".into(), first_line(&e)));
                                    last_err = e;
                                    continue;
                                }
                            }
                        }
                        None => url,
                    };
                    let info = match self.music_info(&url) {
                        Ok(i) => i,
                        Err(e @ (DlError::Deferred { .. } | DlError::ReviewRequired)) => break 'search Err(e),
                        Err(DlError::Cancelled(m)) => break 'search Err(DlError::Cancelled(m)),
                        Err(DlError::Failed(m)) if is_network_error(&m) => {
                            if matches!(kind, "youtube" | "ytmusic") {
                                // Бот-маркер (elapsed 0) замораживает оба yt-источника сразу.
                                crate::pool_breaker::record_yt_failure(
                                    kind,
                                    &m,
                                    std::time::Duration::ZERO,
                                    crate::net::online(),
                                );
                            }
                            if !self.net_source_down(kind, label, &m) {
                                break 'search fail(m);
                            }
                            pending = Some((kind, "failed".into(), first_line(&m)));
                            last_err = m;
                            continue;
                        }
                        Err(DlError::Failed(m)) => {
                            if matches!(kind, "youtube" | "ytmusic") {
                                crate::pool_breaker::record_yt_failure(
                                    kind,
                                    &m,
                                    std::time::Duration::ZERO,
                                    crate::net::online(),
                                );
                            }
                            pending = Some((kind, "failed".into(), first_line(&m)));
                            last_err = m;
                            continue;
                        }
                    };
                    if lossy_only && crate::media::info_has_lossless_audio(&info) {
                        continue;
                    }
                    let ct = str_of(&info, &["track", "title"]);
                    let ca = str_of(&info, &["artist", "creator", "uploader", "channel"]);
                    let cd = info.get("duration").and_then(Value::as_f64);
                    let candidate_album = str_of(&info, &["album"]);
                    let candidate_year = info
                        .get("release_year")
                        .and_then(Value::as_u64)
                        .or_else(|| info.get("year").and_then(Value::as_u64))
                        .or_else(|| {
                            str_of(&info, &["upload_date"])
                                .get(..4)
                                .and_then(|y| y.parse().ok())
                        })
                        .and_then(|y| u32::try_from(y).ok());
                    let candidate_track = info
                        .get("track_number")
                        .and_then(Value::as_u64)
                        .and_then(|n| u32::try_from(n).ok());
                    // «оригинал без цензуры»: на YouTube/YouTube Music/SoundCloud релизы
                    // после 2026-05-01 — это очищенные версии по умолчанию, открытая
                    // попадает в выдачу редко. Ранние — пропускаем гейт целиком.
                    if self.prefer_uncensored_on()
                        && crate::music::detect_track_region(&want.artist, &want.title)
                            == crate::music::TrackRegion::Cyrillic
                        && matches!(kind, "youtube" | "ytmusic" | "soundcloud")
                    {
                        let upload_date = info.get("upload_date").and_then(Value::as_str);
                        let cand_title = if ct.is_empty() {
                            title.as_str()
                        } else {
                            ct.as_str()
                        };
                        if !crate::music::uncensored_upload_ok(cand_title, upload_date) {
                            let m = tr("релиз после 2026-05-01 без пометки uncensored — при «оригинал без цензуры» пропуск", "release after 2026-05-01 not marked uncensored — skipped with «uncensored original» on").to_string();
                            pending = Some((kind, "failed".into(), m.clone()));
                            last_err = m;
                            continue;
                        }
                    }
                    // У Audius и VK ссылка ведёт прямо на звук — сведения уже проверены по ответу поиска.
                    if !matches!(kind, "audius" | "vk" | "yandex")
                        && !music::matches(&want, &ct, &ca, cd)
                    {
                        continue;
                    }
                    // У CDN-файла Яндекса название из имени файла (может быть «2»), а длительность
                    // настоящая: не совпала — это не тот трек, тратить трафик не будем.
                    if kind == "yandex" {
                        if let (Some(a), Some(b)) = (want.duration, cd) {
                            if (a - b).abs() > 4.0 {
                                pending = Some((
                                    kind,
                                    "failed".into(),
                                    tr("длительность файла не та", "file duration mismatch").into(),
                                ));
                                last_err = tr(
                                    "на Яндексе длительность файла не совпала",
                                    "Yandex file duration mismatch",
                                )
                                .into();
                                continue;
                            }
                        }
                    }
                    let page = str_of(&info, &["webpage_url", "original_url"]).if_empty_else(&url);
                    match self.music_download(info, &want, num, dir, name, false) {
                        Ok(p) => {
                            // flac-mp4 Яндекса (FLAC в контейнере MP4) — в чистый .flac
                            // без перекодирования, чтобы спектр видел обычный FLAC.
                            let p = if kind == "yandex" {
                                self.flac_mp4_remux(&p)?
                            } else {
                                p
                            };
                            // Апскейл из lossy в .flac — выбрасываем и идём к следующему источнику.
                            if !self.check_source_spectrum(&p, want, label, ledger, kind, false) {
                                pending = Some((
                                    kind,
                                    "failed".into(),
                                    tr(
                                        "flac пережат из lossy",
                                        "fake lossless upscaled from lossy",
                                    )
                                    .into(),
                                ));
                                last_err = tr(
                                    "нашёлся flac, но пережат из lossy",
                                    "found FLAC, but it was upscaled from lossy",
                                )
                                .into();
                                continue;
                            }
                            // Проверка по звуку: тот ли это трек, а не кавер, ремикс или «sped up».
                            // Эталон строится один раз на весь каскад кандидатов
                            // (preview сервиса → Deezer/iTunes → ленивый нативный поток).
                            let mut note = String::new();
                            if let Some(sim) = self.reference_similarity(&mut sample, &want, &p) {
                                // Вариант (гость/ремикс в названии кандидата, разрешён
                                // настройкой) — порог сверки чуть мягче: припев у фита
                                // совпадает с оригиналом частично.
                                let cand = if ct.is_empty() {
                                    p.file_stem()
                                        .and_then(|s| s.to_str())
                                        .unwrap_or("")
                                        .to_string()
                                } else {
                                    ct.clone()
                                };
                                if sim < self.same_min(&cand) {
                                    self.log(tr_format!("«{}» — {label}: нашёлся «{ct}», но звук не совпал с оригиналом (сходство {:.0}%{}) — ищу дальше.", "«{}»: {label} returned «{ct}», but the audio didn't match the original (similarity {:.0}%{}) — still looking.",
                                        want.display(),
                                        sim * 100.0,
                                        sample
                                            .source()
                                            .map(|s| format!(", {s}"))
                                            .unwrap_or_default()
                                    ));
                                    let _ = std::fs::remove_file(&p);
                                    let _ = std::fs::remove_file(p.with_extension("lrc"));
                                    pending = Some((
                                        kind,
                                        "failed".into(),
                                        tr(
                                            "звук не совпал с оригиналом",
                                            "audio didn't match the original",
                                        )
                                        .into(),
                                    ));
                                    last_err =
                                        tr("нашлись похожие, но звук не совпал с оригиналом", "found similar tracks, but the audio didn't match the original").into();
                                    continue;
                                }
                                note = tr_format!(
                                    ", звук совпал с оригиналом на {:.0}%{}",
                                    ", audio matched the original at {:.0}%{}",
                                    sim * 100.0,
                                    sample
                                        .source()
                                        .map(|s| format!(" ({s})"))
                                        .unwrap_or_default()
                                );
                            }
                            if t.source.is_some() || !label.is_empty() {
                                self.log(tr_format!(
                                    "{label}: скачал «{}»{note}.",
                                    "{label}: downloaded «{}»{note}.",
                                    want.display()
                                ));
                            }
                            if want.title.is_empty() && !ct.is_empty() {
                                want.title = ct;
                            }
                            if want.artist.is_empty() && !ca.is_empty() {
                                want.artist = ca.trim_end_matches(" - Topic").to_string();
                            }
                            if want.duration.is_none() {
                                want.duration = cd;
                            }
                            if want.album.is_empty() && !candidate_album.is_empty() {
                                want.album = candidate_album;
                            }
                            if want.year.is_none() {
                                want.year = candidate_year;
                            }
                            if want.track_number.is_none() {
                                want.track_number = candidate_track;
                            }
                            let from = if t.source.is_some() {
                                tr_format!("{label} (замена)", "{label} (replacement)")
                            } else {
                                label.to_string()
                            };
                            self.cascade(
                                kind,
                                "ok",
                                tr_format!("взял: {label}", "downloaded from {label}"),
                            );
                            break 'search Ok(Got {
                                path: p,
                                from,
                                url: page,
                            });
                        }
                        Err(e @ (DlError::Deferred { .. } | DlError::ReviewRequired)) => break 'search Err(e),
                        Err(DlError::Cancelled(m)) => break 'search Err(DlError::Cancelled(m)),
                        Err(DlError::Failed(m)) if is_network_error(&m) => {
                            if !self.net_source_down(kind, label, &m) {
                                break 'search fail(m);
                            }
                            pending = Some((kind, "failed".into(), first_line(&m)));
                            last_err = m;
                        }
                        Err(DlError::Failed(m)) => {
                            pending = Some((kind, "failed".into(), first_line(&m)));
                            last_err = m;
                        }
                    }
                }
                // Кандидаты кончились, ничего не взяли — попытка источника не удалась.
                if pending.is_none() {
                    pending = Some((
                        kind,
                        "failed".into(),
                        tr("ничего похожего не нашлось", "no match found").into(),
                    ));
                }
            }
            self.check_cancel()?;
            if let Some(previous) = current {
                catalog.finish(ledger, previous);
            }
            // Последняя попытка, не выгруженная в каскад, — она же причина отказа.
            if let Some((pk, st, rs)) = pending.take() {
                self.cascade(pk, &st, rs);
            }
            // Bandcamp: каскад не нашёл — yt-dlp по странице трека, в самую последнюю
            // очередь: оригинальный поток сервиса (mp3-128) без апконверта во FLAC.
            if t.key.starts_with("bandcamp:") {
                if let Some(src) = t.source.as_ref()
                    .filter(|_| !self.ledger_skips(ledger, "bandcamp", false, None))
                    // Платный релиз уже отсечён выше: yt-dlp его не повторяет.
                    .filter(|src| bc.fallback_page(src).is_some())
                {
                    self.p.message = tr_format!(
                        "Пробую сам Bandcamp: {}",
                        "trying Bandcamp directly: {}",
                        want.display()
                    );
                    self.emit();
                    let got = self.music_info(src);
                    match got {
                        Ok(info) => {
                            if crate::media::info_has_lossless_audio(&info)
                                && ledger.skip("bandcamp", true, None) == Some(Skip::FakeSpectrum)
                            {
                                break 'search fail(last_err);
                            }
                            let got = self.music_download(info, &want, num, dir, name, true);
                            match got {
                                Ok(p) => {
                                    if self.check_source_spectrum(&p, want, "Bandcamp", ledger, "bandcamp", false) {
                                        self.cascade(
                                            "bandcamp",
                                            "ok",
                                            tr("взял с Bandcamp", "downloaded from Bandcamp"),
                                        );
                                        break 'search Ok(Got {
                                            path: p,
                                            from: "Bandcamp".into(),
                                            url: src.clone(),
                                        });
                                    }
                                    last_err = tr(
                                        "нашёлся flac, но пережат из lossy",
                                        "found FLAC, but it was upscaled from lossy",
                                    )
                                    .into();
                                    self.cascade(
                                        "bandcamp",
                                        "failed",
                                        tr(
                                            "flac пережат из lossy (спектр)",
                                            "fake lossless upscaled from lossy (spectrum check)",
                                        ),
                                    );
                                }
                                Err(e @ (DlError::Deferred { .. } | DlError::ReviewRequired)) => break 'search Err(e),
                                Err(DlError::Cancelled(m)) => {
                                    break 'search Err(DlError::Cancelled(m))
                                }
                                Err(DlError::Failed(m)) if is_network_error(&m) => {
                                    if !self.net_source_down("bandcamp", "Bandcamp", &m) {
                                        break 'search fail(m);
                                    }
                                    last_err = m;
                                }
                                Err(DlError::Failed(m)) => {
                                    let line = first_line(&m);
                                    self.log(format!("Bandcamp (yt-dlp): {line}"));
                                    self.cascade("bandcamp", "failed", line.clone());
                                    last_err = format!("Bandcamp: {line}");
                                }
                            }
                        }
                        Err(e @ (DlError::Deferred { .. } | DlError::ReviewRequired)) => break 'search Err(e),
                        Err(DlError::Cancelled(m)) => break 'search Err(DlError::Cancelled(m)),
                        Err(DlError::Failed(m)) if is_network_error(&m) => {
                            if !self.net_source_down("bandcamp", "Bandcamp", &m) {
                                break 'search fail(m);
                            }
                            last_err = m;
                        }
                        Err(DlError::Failed(m)) => {
                            let line = first_line(&m);
                            self.log(format!("Bandcamp (yt-dlp): {line}"));
                            self.cascade("bandcamp", "failed", line.clone());
                            last_err = format!("Bandcamp: {line}");
                        }
                    }
                }
            }
            // SoundCloud Go+ и лицензированные треки зашифрованы — yt-dlp их не скачивает.
            if last_err.contains("DRM") {
                last_err = tr("нашлась только защищённая версия (DRM, обычно SoundCloud Go+) — её скачать нельзя, на других сайтах трека нет", "only a protected version found (DRM, usually SoundCloud Go+) — it can't be downloaded, and no other site has the track").into();
            }
            // Все источники перебраны. Если последний сбой сетевой, но интернет в целом жив
            // (мёртвые отдельные шлюзы), это провал источников, а не оффлайн: иначе внешний
            // цикл «Связь оборвалась — жду» будет крутиться при живой сети.
            if is_network_error(&last_err) && crate::net::online() {
                self.log(tr_format!(
                    "Последняя ошибка источников: {}",
                    "last source error: {}",
                    first_line(&last_err)
                ));
                last_err = tr(
                    "источники не отвечают (сеть в порядке)",
                    "sources aren't responding (network is fine)",
                )
                .into();
            }
            fail(last_err)
        };
        // Временный файл образца больше не нужен: эталон живёт кадрами в кэше.
        result
    }

    /// Magnet-раздача: P2P-движок скачивает все FLAC-файлы в `Settings.out_dir`.
    #[cfg(feature = "p2p")]
    pub(super) fn run_p2p_torrent(&mut self, url: &str) -> R<Vec<String>> {
        use tokio_util::sync::CancellationToken;
        let locator =
            crate::p2p::torrent_locator(url).map_err(|e| DlError::Failed(e.to_string()))?;
        let (magnet, torrent_url) = match &locator {
            crate::p2p::SourceLocator::Torrent {
                magnet,
                torrent_url,
                ..
            } => (magnet.clone(), torrent_url.clone()),
            _ => unreachable!("torrent_locator возвращает Torrent"),
        };
        let btih = crate::p2p::magnet_param(&magnet, "xt")
            .and_then(|v| v.rsplit(':').next().map(str::to_string))
            .unwrap_or_else(|| format!("bt-{}", rand_u64()));
        self.p.stage = "info".into();
        self.p.message = tr("Получаю метаданные раздачи…", "loading torrent metadata…").into();
        self.emit();
        let dir = self.out();
        std::fs::create_dir_all(&dir).map_err(|e| {
            DlError::Failed(tr_format!(
                "Не удалось создать папку: {e}",
                "couldn't create folder: {e}"
            ))
        })?;
        // Токен отмены для async-кода: следим за CancelHandle задания из потока.
        let token = CancellationToken::new();
        let (watch_token, cancel_handle) = (token.clone(), self.cancel.clone());
        let watcher = std::thread::spawn(move || {
            while !watch_token.is_cancelled() {
                if cancel_handle.is_cancelled() {
                    watch_token.cancel();
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(300));
            }
        });
        let result = crate::p2p::block_on(async {
            crate::p2p::register_cache_async_for_downloader(&self.asked, locator.clone(), token.clone()).await?;
            let engine = crate::p2p::engine().await?;
            let files = engine
                .torrent_files(&magnet, torrent_url.as_deref(), token.clone())
                .await?;
            if files.is_empty() {
                return Err(crate::p2p::P2pError::NotFound(
                    tr("в раздаче нет FLAC-файлов", "torrent has no FLAC files").into(),
                ));
            }
            let mut done = Vec::new();
            let mut used_names = std::collections::HashSet::new();
            for (i, file) in files.iter().enumerate() {
                let name = file
                    .path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| format!("track{i}.flac"));
                let destination = torrent_destination(&dir, &name, file.index, &mut used_names)?;
                let request = crate::p2p::DownloadRequest {
                    locator: crate::p2p::SourceLocator::Torrent {
                        magnet: magnet.clone(),
                        file_index: file.index,
                        torrent_url: torrent_url.clone(),
                    },
                    destination,
                    progress: None,
                    cancel: token.clone(),
                };
                match engine.download(request).await {
                    Ok(audio) => done.push(audio),
                    Err(crate::p2p::P2pError::Cancelled) => {
                        return Err(crate::p2p::P2pError::Cancelled)
                    }
                    Err(e) => return Err(e),
                }
            }
            // Очистку после Finish(Done) выполняет Queue: там видно другие активные
            // карточки с тем же URL, которые могут использовать общий кэш раздачи.
            Ok(done)
        });
        token.cancel();
        let _ = watcher.join();
        let done = result.map_err(|e: crate::p2p::P2pError| {
            if e.is_cancelled() {
                DlError::Cancelled(String::new())
            } else {
                DlError::Failed(e.to_string())
            }
        })?;
        let mut files: Vec<String> = Vec::new();
        for audio in &done {
            let p = &audio.path;
            if self.s.source_log {
                super::note_source(p, &audio.source_description, &magnet, &self.asked);
            }
            files.push(p.to_string_lossy().into_owned());
        }
        self.results.extend(files.iter().cloned());
        let msg = tr_format!(
            "BitTorrent: {} файл(ов) в {}",
            "BitTorrent: {} file(s) in {}",
            files.len(),
            dir.display()
        );
        self.log(msg.clone());
        self.p = Progress {
            stage: "done".into(),
            percent: 100.0,
            files: self.results.clone(),
            message: msg,
            title: format!("BitTorrent {btih}"),
            ..Default::default()
        };
        self.emit();
        Ok(self.results.clone())
    }

    /// Deezer без входа: общий пул публичных ARL сам находит и обновляет токены,
    /// FLAC (если формат lossless и токены умеют), иначе MP3 320.
    fn music_deezer_track(
        &mut self,
        want: &Track,
        dir: &Path,
        name: Option<&str>,
        spectrum: Option<SourceSpectrum<'_>>,
        lossy_only: bool,
    ) -> R<Got> {
        fn dl(
            pool: &crate::deezer_dl::ArlPool,
            queries: &[crate::deezer_dl::Query],
            target: &Path,
            lossless: bool,
            logged: &std::cell::RefCell<Vec<String>>,
        ) -> Result<crate::deezer_dl::Downloaded, String> {
            // Журнал пула приходит колбеком без &mut self — копим и прокидываем после.
            crate::deezer_dl::download_with(pool, queries, target, lossless, &|m| {
                logged.borrow_mut().push(m)
            })
        }
        let _ = std::fs::create_dir_all(dir);
        // Свой ARL из настроек — в пул один раз (проверенный кешируется, повторной
        // валидации на каждый трек нет).
        let own = self.s.deezer_arl.trim().to_ascii_lowercase();
        let pool = crate::deezer_dl::global();
        if !own.is_empty() && !pool.contains(&own) {
            if let Err(e) = pool.add_arl(&own) {
                self.log(tr_format!(
                    "Deezer: свой ARL не принят — {e}",
                    "Deezer: your ARL token was rejected — {e}"
                ));
            }
        }
        // Расширение подставится по факту: .flac или .mp3.
        let target = dir.join(track_stem(want, name));
        let artist = want.artist.split(',').next().unwrap_or("").trim();
        let lossless = !lossy_only && crate::accounts::lossless(&self.s);
        // ISRC точнее поиска по названию, но есть не у каждого трека.
        let isrc = want
            .isrc
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let search_query = crate::deezer_dl::Query::search(artist, &want.title);
        let queries: Vec<crate::deezer_dl::Query> = match &isrc {
            Some(isrc) => vec![crate::deezer_dl::Query::Isrc(isrc.clone()), search_query],
            None => vec![search_query],
        };
        let logged = std::cell::RefCell::new(Vec::new());
        let mut err = String::new();
        let mut downloaded = false;
        // Личный ARL breaker не открывает: у пользователя свой канал, его отказ —
        // повод разобраться, а не молча пропустить источник.
        let guarded = own.is_empty();
        // The API returns the first successful download. In the cascade or
        // shootout, validate it before falling back to the next catalog query.
        let batch_size = if spectrum.is_some() { 1 } else { queries.len() };
        for batch in queries.chunks(batch_size) {
            self.check_cancel()?;
            if super::music_step_remaining().is_some_and(|left| left.is_zero()) {
                return fail(tr("время источника вышло", "source time budget expired"));
            }
            let result = dl(pool, batch, &target, lossless, &logged);
            for m in logged.borrow_mut().drain(..) {
                self.log(m);
            }
            let d = match result {
                Ok(d) => d,
                Err(e) => {
                    err = e;
                    continue;
                }
            };
            downloaded = true;
            crate::pool_breaker::record_success("deezer");
            let got = Got {
                path: d.path,
                from: "Deezer".into(),
                url: format!("https://www.deezer.com/track/{}", d.sng_id),
            };
            if spectrum.is_some_and(|check| !check.accept(self, want, &got)) {
                err = spectrum_rejected().into();
                continue;
            }
            self.log(tr_format!(
                "«{}» — взял с Deezer ({}).",
                "«{}» — downloaded from Deezer ({}).",
                want.display(),
                d.format
            ));
            return Ok(got);
        }
        if !downloaded {
            // Публичный пул умер (нет токенов, сеть) — считаем провал; два подряд
            // открывают breaker на 20 минут, и пул пропускается мгновенно.
            crate::pool_breaker::record_pool_failure("deezer", !guarded, &err);
        }
        fail(err)
    }

    /// Hi-Res шлюз (Tidal/Qobuz): настоящий lossless-FLAC без входа пользователя.
    /// Шлюзы перебираются сами, непригодные (lossy/чужой трек) отбрасываются внутри.
    fn music_hires_track(&mut self, want: &Track, dir: &Path, name: Option<&str>,
        dead_hosts: &mut std::collections::HashSet<String>) -> R<Got> {
        let _ = std::fs::create_dir_all(dir);
        let dst = dir.join(format!("{}.flac", track_stem(want, name)));
        let artist = want.artist.split(',').next().unwrap_or("").trim();
        let q = crate::lossless_gw::TrackQuery {
            artist,
            title: want.title.as_str(),
            duration: want.duration,
            isrc: want
                .isrc
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty()),
        };
        // Кастомные шлюзы из окружения breaker не открывают: это свой канал пользователя.
        let custom_gw = std::env::var(crate::lossless_gw::ENV_GATEWAYS)
            .map(|v| !v.trim().is_empty())
            .unwrap_or(false);
        match crate::lossless_gw::download_lossless_gateway_track(&q, &dst, dead_hosts) {
            Ok(true) => {
                crate::pool_breaker::record_success("hires");
                self.log(tr_format!(
                    "«{}» — взял с Hi-Res шлюза (Tidal/Qobuz).",
                    "«{}» — downloaded from a Hi-Res gateway (Tidal/Qobuz).",
                    want.display()
                ));
                Ok(Got {
                    path: dst,
                    from: "Hi-Res (Tidal/Qobuz)".into(),
                    url: format!("hires:{}", want.display()),
                })
            }
            Ok(false) => {
                // «Не нашлось» — штатная работа поиска, счётчик breaker'а не двигает.
                fail(tr(
                    "на Hi-Res шлюзах lossless не нашлось",
                    "lossless not found on Hi-Res gateways",
                ))
            }
            Err(e) => {
                crate::pool_breaker::record_pool_failure("hires", custom_gw, &e);
                fail(e)
            }
        }
    }

    /// Эталон звука трека для сверки по отпечатку — строгий каскад: 1) `preview_url`
    /// самого сервиса, 2) каталоги Deezer → iTunes, 3) лениво — нативный поток
    /// исходного сервиса (ВК/Яндекс/SoundCloud; только 30-секундное окно через
    /// ffmpeg). Шаг 3 вызывается только если шаги 1–2 не дали кадров. Любая
    /// ошибка — эталона нет (сверять нечем). Второе значение — ярлык источника
    /// эталона для журнала сверки («эталон Spotify» / «эталон Bandcamp» /
    /// «эталон Deezer» / «эталон iTunes» / «эталон сервиса»).
    fn build_reference_frames(
        &self,
        want: &Track,
    ) -> (Option<crate::fingerprint::ReferenceFrames>, &'static str) {
        // Отрывок самого сервиса — эталон той записи, что пользователь видит.
        let own = |frames| (Some(frames), own_reference_label(want));
        if let Some(f) =
            music::own_preview_url(want).and_then(|u| crate::fingerprint::frames_of_preview_url(&u))
        {
            return own(f);
        }
        // Ленивый эталон Spotify: у трека из списка есть 22-символьный id, но нет
        // `preview_url` (vgdlist GraphQL плейлиста превью пачкой не отдаёт) — быстрый
        // запрос родного audioPreview со встраиваемого плеера, до похода в каталоги.
        if let Some(u) = music::spotify_preview_lazy(want) {
            if let Some(f) = crate::fingerprint::frames_of_preview_url(&u) {
                return (Some(f), tr("эталон Spotify", "Spotify reference"));
            }
        }
        // Deezer, затем iTunes: распаковался только URL, но кадры не вышли —
        // пробуем следующий каталог, а не сдаёмся сразу.
        if let Some(u) = music::deezer_preview(want) {
            if let Some(f) = crate::fingerprint::frames_of_preview_url(&u) {
                return (Some(f), tr("эталон Deezer", "Deezer reference"));
            }
        }
        if let Some(u) = music::itunes_preview(want) {
            if let Some(f) = crate::fingerprint::frames_of_preview_url(&u) {
                return (Some(f), tr("эталон iTunes", "iTunes reference"));
            }
        }
        // Нативный поток исходного сервиса — ленивый шаг 3.
        (
            self.native_reference_frames(want),
            tr("эталон сервиса", "source reference"),
        )
    }

    /// Шаг 3 каскада: эталон из нативного потока исходного сервиса — только его
    /// 30-секундное окно (`-ss 10 -t 30`), весь трек не скачивается.
    fn native_reference_frames(&self, want: &Track) -> Option<crate::fingerprint::ReferenceFrames> {
        let url = self.native_reference_stream_url(want)?;
        crate::fingerprint::frames_of_native_window(&url)
    }

    /// Прямая ссылка на поток исходного сервиса для шага 3 — только по контексту
    /// самого трека (`key`/`source`), без поиска по названию:
    /// * ВК (`vk:`/`vkname:` или ссылка vk в `source`, агент активен) — свежий
    ///   поток через `vk::by_id`; запасной путь — уже лежащий в `source` поток от
    ///   расширения. Ошибка/нет входа — `None`, не сбой.
    /// * Яндекс (`yandex:{id}` или страница в `source`, аккаунт активен) —
    ///   `yandex_acc::file_url` (не lossless: для окна эталона хватает hq-потока).
    /// * SoundCloud (страница в `source`) — прямой медиа-URL как есть, иначе
    ///   `yt-dlp -g --no-playlist` с общим таймаутом 6 с (`ytdlp_stream_url`).
    fn native_reference_stream_url(&self, want: &Track) -> Option<String> {
        // --- ВК ---
        let source = want.source.as_deref().unwrap_or("").trim();
        let host = crate::http::host(source).to_ascii_lowercase();
        let vk_by_source = host.contains("vk.com")
            || host.contains("vk.ru")
            || host.contains("vkuseraudio")
            || host.contains("vk.me");
        let vk_id = vk_audio_id_from_key(&want.key);
        if vk_id.is_some() || vk_by_source {
            if let Some(id) = &vk_id {
                if crate::accounts::active(&self.s, "vk") {
                    if let Ok(hits) = crate::vk::by_id(id) {
                        if let Some(hit) =
                            hits.into_iter().find(|h| h.url.trim().starts_with("http"))
                        {
                            return Some(hit.url);
                        }
                    }
                }
            }
            // Поток от расширения уже в `source` (страница vk.com/audio — не поток).
            let page_like = host.contains("vk.com") || host.contains("vk.ru");
            if !source.is_empty() && is_direct_stream_url(source) && !page_like {
                return Some(source.to_string());
            }
            if vk_id.is_some() {
                return None; // это ВК-трек, других исходных сервисов у него нет
            }
        }
        // --- Яндекс Музыка ---
        if let Some(id) = yandex_track_id(want) {
            if self.s.yandex_acc && crate::yandex_acc::logged_in() {
                if let Ok((url, _codec)) = crate::yandex_acc::file_url(&id, false) {
                    if url.trim().starts_with("http") {
                        return Some(url);
                    }
                }
            }
            return None; // Яндекс-трек без активного аккаунта: нативного потока нет
        }
        // --- SoundCloud ---
        let sc_source = want.source.as_deref().map(str::trim).filter(|u| {
            let h = crate::http::host(u).to_ascii_lowercase();
            h.contains("soundcloud.com") || h.contains("sndcdn")
        });
        if sc_source.is_some() || want.key.starts_with("soundcloud:") {
            if let Some(src) = sc_source {
                if is_direct_stream_url(src) {
                    return Some(src.to_string());
                }
                if let Some(url) = self.ytdlp_stream_url(src) {
                    return Some(url);
                }
            }
        }
        None
    }

    /// `yt-dlp -g --no-playlist <страница>` с общим таймаутом 6 с: процесс
    /// старше срока (или отменённый) гасится по дереву, ответ — первая
    /// http-строка. Любой сбой — `None` (шаг 3 тихий по контракту).
    fn ytdlp_stream_url(&self, page: &str) -> Option<String> {
        use std::io::Read;
        use std::process::Stdio;
        let mut cmd = crate::appinfo::command(crate::appinfo::tool("yt-dlp"));
        cmd.args([
            "--no-warnings",
            "-g",
            "--no-playlist",
            "-f",
            "bestaudio/best",
            "--",
            page,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
        let mut child = cmd.spawn().ok()?;
        let pid = child.id();
        self.cancel
            .child
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(pid);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(6);
        let status = loop {
            match child.try_wait() {
                Ok(Some(s)) => break Some(s),
                Ok(None) => {
                    if self.cancel.is_cancelled() || std::time::Instant::now() >= deadline {
                        kill_tree(pid);
                        let _ = child.wait();
                        break None;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                Err(_) => break None,
            }
        };
        let mut pids = self.cancel.child.lock().unwrap_or_else(|e| e.into_inner());
        pids.retain(|p| *p != pid);
        drop(pids);
        let status = status?;
        if !status.success() {
            return None;
        }
        let mut out = String::new();
        child.stdout.take()?.read_to_string(&mut out).ok()?;
        out.lines()
            .map(str::trim)
            .find(|l| l.starts_with("http"))
            .map(String::from)
    }

    /// KHInsider для каскада: поиск альбома по названию → трек с совпадающим названием
    /// (и длительностью) → прямая ссылка с его страницы: `.flac` в lossless, `.mp3` в lossy.
    fn music_khinsider_track(
        &mut self,
        want: &Track,
        num: usize,
        dir: &Path,
        name: Option<&str>,
        spectrum: Option<SourceSpectrum<'_>>,
    ) -> R<Got> {
        let _ = std::fs::create_dir_all(dir);
        let base = format!(
            "{} {}",
            want.artist.split(',').next().unwrap_or("").trim(),
            want.title
        )
        .trim()
        .to_string();
        let lossless = crate::accounts::lossless(&self.s);
        let mut albums = crate::khinsider_dl::search_albums(&base).map_err(DlError::Failed)?;
        // Альбом, к которому трек относится, точнее совпадения только по названию.
        if !want.album.is_empty() {
            let album = music::normalize(&want.album);
            albums.sort_by_key(|(_, title)| (music::normalize(title) != album) as u8);
        }
        let mut last = String::from(tr(
            "на KHInsider похожего трека нет",
            "no match on KHInsider",
        ));
        // Эталон звука строится один раз — при первом скачанном кандидате.
        let mut sample = crate::fingerprint::ReferenceCache::new();
        for (album, _) in albums.into_iter().take(3) {
            let html = match crate::khinsider_dl::fetch(&crate::khinsider_dl::album_url(&album)) {
                Ok(h) => h,
                Err(e) => {
                    last = e;
                    continue;
                }
            };
            let a = match crate::khinsider_dl::parse_album(&html) {
                Ok(a) => a,
                Err(e) => {
                    last = e;
                    continue;
                }
            };
            // В lossless-формате альбомы без FLAC не подходят: MP3 туда не апскейлится.
            if lossless && !a.has_flac() {
                last = tr_format!(
                    "в альбоме «{album}» нет FLAC",
                    "album «{album}» has no FLAC"
                );
                continue;
            }
            for row in a
                .tracks
                .iter()
                .filter(|t| music::matches(want, &t.title, "", t.duration))
            {
                self.check_cancel()?;
                let page = crate::khinsider_dl::track_page_url(&album, &row.slug);
                self.log(tr_format!(
                    "KHInsider: альбом «{}», трек «{}»",
                    "KHInsider: album «{}», track «{}»",
                    a.title,
                    row.title
                ));
                // Обложка альбома KHInsider идёт в теги (локальная копия трека —
                // внешние данные не мутируем).
                let mut tagged = want.clone();
                tagged.cover = a.cover.clone();
                match self.music_khinsider_page(&page, &tagged, num, dir, name, &mut sample) {
                    Ok(g) if spectrum.is_none_or(|check| check.accept(self, want, &g)) => {
                        return Ok(g);
                    }
                    Ok(_) => last = spectrum_rejected().into(),
                    Err(e @ (DlError::Deferred { .. } | DlError::ReviewRequired)) => return Err(e),
                    Err(DlError::Cancelled(m)) => return Err(DlError::Cancelled(m)),
                    Err(DlError::Failed(m)) => last = m,
                }
            }
        }
        fail(last)
    }

    /// Трек KHInsider по ключу списка (`khinsider:альбом:слаг`) — страница трека напрямую.
    fn music_khinsider_key(
        &mut self,
        key: &str,
        want: &Track,
        num: usize,
        dir: &Path,
        name: Option<&str>,
    ) -> R<Got> {
        let _ = std::fs::create_dir_all(dir);
        let Some((album, slug)) = key.split_once(':') else {
            return fail(tr(
                "не понял ключ трека KHInsider",
                "couldn't read the KHInsider track key",
            ));
        };
        let mut sample = crate::fingerprint::ReferenceCache::new();
        self.music_khinsider_page(
            &crate::khinsider_dl::track_page_url(album, slug),
            want,
            num,
            dir,
            name,
            &mut sample,
        )
    }

    /// Скачать трек KHInsider с его страницы: выбрать файл по формату и проверить магию.
    fn music_khinsider_page(
        &mut self,
        page_url: &str,
        want: &Track,
        _num: usize,
        dir: &Path,
        name: Option<&str>,
        sample: &mut crate::fingerprint::ReferenceCache,
    ) -> R<Got> {
        let html = crate::khinsider_dl::fetch(page_url).map_err(DlError::Failed)?;
        let page = crate::khinsider_dl::parse_track_page(&html).map_err(DlError::Failed)?;
        let lossless = crate::accounts::lossless(&self.s);
        let (url, ext) =
            crate::khinsider_dl::pick_file(&page.files, lossless).ok_or_else(|| {
                DlError::Failed(if lossless {
                    tr(
                        "на KHInsider нет FLAC (только MP3) — в lossless не годится",
                        "no FLAC on KHInsider (MP3 only) — skipped for lossless",
                    )
                    .into()
                } else {
                    tr("на KHInsider нет MP3", "no MP3 on KHInsider").into()
                })
            })?;
        let dst = dir.join(format!("{}.{ext}", track_stem(want, name)));
        self.p.message = tr_format!(
            "Скачиваю с KHInsider: {}",
            "downloading from KHInsider: {}",
            want.display()
        );
        self.emit();
        crate::khinsider_dl::download(&url, &ext, &dst).map_err(DlError::Failed)?;
        // Проверка по звуку: тот ли это трек, а не однофамилец из чужого альбома
        // (эталон — каскад preview/каталоги/нативный, как у остальных источников).
        if let Some(sim) = self.reference_similarity(sample, want, &dst) {
            if sim < crate::fingerprint::SAME_MIN {
                self.log(tr_format!("«{}»: на KHInsider нашёлся {}, но звук не совпал с оригиналом (сходство {:.0}%) — ищу дальше.", "«{}»: found {} on KHInsider, but the audio didn't match the original (similarity {:.0}%) — still looking.",
                    want.display(),
                    ext,
                    sim * 100.0
                ));
                let _ = std::fs::remove_file(&dst);
                let _ = std::fs::remove_file(dst.with_extension("lrc"));
                return fail(tr(
                    "звук не совпал с оригиналом",
                    "audio didn't match the original",
                ));
            }
        }
        self.log(tr_format!(
            "«{}» — взял с KHInsider ({}).",
            "«{}» — downloaded from KHInsider ({}).",
            want.display(),
            ext.to_uppercase()
        ));
        Ok(Got {
            path: dst,
            from: "KHInsider".into(),
            url: page_url.to_string(),
        })
    }

    /// Трек Hitmoz: поиск по зеркалам → первый подходящий MP3 → скачивание
    /// с проверкой магии и длительности. Теги ставятся здесь же (прямой файл).
    fn music_hitmoz_track(
        &mut self,
        want: &Track,
        _num: usize,
        dir: &Path,
        name: Option<&str>,
    ) -> R<Got> {
        let _ = std::fs::create_dir_all(dir);
        let hits = crate::hitmoz_dl::search(&want.artist, &want.title).map_err(DlError::Failed)?;
        // Совпадение по словам названия/исполнителя и длительности; обе длительности
        // известны — жёсткое окно ±4 с (у каталога точные хронометражи).
        let mut cands: Vec<crate::hitmoz_dl::HitmozHit> = hits
            .into_iter()
            .filter(|h| music::matches(want, &h.title, &h.artist, h.duration))
            .filter(|h| match (want.duration, h.duration) {
                (Some(a), Some(b)) => (a - b).abs() <= 4.0,
                _ => true,
            })
            .collect();
        if cands.is_empty() {
            return fail(tr("на Hitmoz похожего не нашлось", "no match on Hitmoz"));
        }
        let hit = cands.remove(0);
        let dst = dir.join(format!("{}.mp3", track_stem(want, name)));
        self.p.message = tr_format!(
            "Скачиваю с Hitmoz: {}",
            "downloading from Hitmoz: {}",
            want.display()
        );
        self.emit();
        crate::hitmoz_dl::download_hit(&hit, &dst, want.duration).map_err(DlError::Failed)?;
        self.log(tr_format!(
            "«{}» — взял с Hitmoz (MP3).",
            "«{}» — downloaded from Hitmoz (MP3).",
            want.display()
        ));
        Ok(Got {
            path: dst,
            from: "Hitmoz (MP3)".into(),
            url: if hit.page_url.is_empty() {
                hit.url
            } else {
                hit.page_url
            },
        })
    }

    /// Internet Archive для каскада: поиск FLAC-раздач → файл с совпадающими
    /// названием, автором и длительностью → прямое скачивание.
    ///
    /// Порядок запросов: точный по названию (совпадение тонет под популярными
    /// сборниками артиста) → алиасы ромадзи/английского написания — всегда, когда
    /// в первичной выдаче не нашлось подходящего FLAC (даже если раздач было 10) →
    /// широкий запрос «исполнитель ИЛИ название» (сборники в нём идут первыми).
    fn music_ia_track(
        &mut self,
        want: &Track,
        num: usize,
        dir: &Path,
        name: Option<&str>,
        rows: usize,
        spectrum: Option<SourceSpectrum<'_>>,
    ) -> R<Got> {
        let _ = std::fs::create_dir_all(dir);
        let artist = want.artist.split(',').next().unwrap_or("").trim();
        // Расширение выбирается по найденному файлу раздачи: FLAC или резервный WAV.
        let stem = track_stem(want, name);
        let mut state = IaSearchState {
            checked: std::collections::HashSet::new(),
            catalog: CatalogChecks::default(),
            last: String::from(tr(
                "в Internet Archive похожего FLAC нет",
                "no matching FLAC on Internet Archive",
            )),
        };
        let mut got: Option<Got> = None;
        // Латинские алиасы исполнителя: авторы раздач archive.org обычно латиницей,
        // кириллические/CJK-запросы без них исполнителя не сверят.
        let artist_aliases = crate::ia_dl::artist_alias_variants(artist);
        // Эталон звука строится один раз — при первом скачанном кандидате.
        let mut sample = crate::fingerprint::ReferenceCache::new();
        // 1) Точный запрос по названию трека.
        let title_q = crate::ia_dl::build_title_query(&want.title);
        if !title_q.is_empty() {
            got = self.music_ia_search(
                &title_q,
                &[],
                want,
                num,
                dir,
                &stem,
                &artist_aliases,
                &mut sample,
                &mut state,
                rows,
                spectrum,
            )?;
        }
        // 2) Алиасы (ромадзи/английское написание, MusicBrainz → iTunes): названия
        // на другом языке есть у части раздач, и без алиасов они не находятся.
        let mut aliases = Vec::new();
        if got.is_none() {
            aliases = crate::ia_dl::alias_variants(artist, &want.title);
            for alias in &aliases {
                let q = crate::ia_dl::build_query(alias, alias);
                if q.is_empty() {
                    continue;
                }
                got = self.music_ia_search(
                    &q,
                    &aliases,
                    want,
                    num,
                    dir,
                    &stem,
                    &artist_aliases,
                    &mut sample,
                    &mut state,
                    rows,
                    spectrum,
                )?;
                if got.is_some() {
                    break;
                }
            }
        }
        // 3) Широкий запрос «исполнитель ИЛИ название»: в нём сверху популярные
        // сборники артиста, поэтому он последний.
        if got.is_none() {
            let base = crate::ia_dl::build_query(artist, &want.title);
            if !base.is_empty() {
                got = self.music_ia_search(
                    &base,
                    &aliases,
                    want,
                    num,
                    dir,
                    &stem,
                    &artist_aliases,
                    &mut sample,
                    &mut state,
                    rows,
                    spectrum,
                )?;
            }
        }
        match got {
            Some(g) => Ok(g),
            None => {
                if let Some(check) = spectrum {
                    check.finish_catalog(state.catalog, self);
                }
                fail(state.last)
            }
        }
    }

    /// Один запрос к поиску Internet Archive: перебор раздач выдачи (`rows` строк;
    /// турнир Hi-Res берёт 25 вместо базовых 10), подходящий оригинальный FLAC
    /// (или резервный WAV) — скачивание. `Ok(None)` —
    /// подходящего нет (причина — в `state.last`); раздачи из `checked` пропускаются,
    /// они уже проверялись в предыдущем запросе. Обрыв связи — `Err`: загрузчик
    /// дождётся сети и повторит трек целиком.
    #[allow(clippy::too_many_arguments)]
    fn music_ia_search(
        &mut self,
        q: &str,
        aliases: &[String],
        want: &Track,
        _num: usize,
        dir: &Path,
        stem: &str,
        artist_aliases: &[String],
        sample: &mut crate::fingerprint::ReferenceCache,
        state: &mut IaSearchState,
        rows: usize,
        spectrum: Option<SourceSpectrum<'_>>,
    ) -> R<Option<Got>> {
        let cands = match search_ia_catalog(q, rows) {
            Ok((candidates, reply)) => {
                state.catalog.observe(reply);
                candidates
            }
            Err(e) => {
                state.catalog.observe(CatalogReply::Inconclusive);
                if crate::net::is_network_error(&e) {
                    return Err(DlError::Failed(e));
                }
                state.last = e;
                return Ok(None);
            }
        };
        for cand in cands {
            if super::music_step_remaining().is_some_and(|left| left.is_zero()) {
                state.last = tr("время источника вышло", "source time budget expired").into();
                break;
            }
            if !state.checked.insert(cand.id.clone()) {
                continue; // уже проверяли в предыдущем запросе
            }
            // Шеллак-78 (`78_…`) — мимо ещё до запроса метаданных.
            if crate::ia_dl::junk_identifier(&cand.id, want) {
                continue;
            }
            self.p.message = tr_format!(
                "Internet Archive: «{}» — проверяю раздачу…",
                "Internet Archive: «{}» — checking item…",
                if cand.title.is_empty() {
                    cand.id.clone()
                } else {
                    cand.title
                }
            );
            self.emit();
            let item = match crate::ia_dl::fetch_item(&cand.id) {
                Ok(i) => i,
                Err(e) => {
                    state.last = e;
                    continue;
                }
            };
            let Some(f) = crate::ia_dl::find_file_precise(&item, want, aliases, artist_aliases)
            else {
                continue;
            };
            // Резервный WAV скачивается в .wav и перекодируется в FLAC; FLAC — сразу в .flac.
            let is_wav = f.name.to_ascii_lowercase().ends_with(".wav");
            let dst = dir.join(format!("{stem}.{}", if is_wav { "wav" } else { "flac" }));
            let url = crate::ia_dl::download_url(&item.id, &f.name);
            self.log(tr_format!(
                "Internet Archive: «{}» — файл «{}»{}",
                "Internet Archive: «{}» — file «{}»{}",
                item.title,
                crate::ia_dl::file_title(f),
                if is_wav {
                    tr(" (WAV — перекодирую в FLAC)", "(WAV — converting to FLAC)")
                } else {
                    ""
                }
            ));
            self.p.message = tr_format!(
                "Скачиваю с Internet Archive: {}",
                "downloading from Internet Archive: {}",
                want.display()
            );
            self.emit();
            match crate::ia_dl::download(&url, &dst) {
                Ok(()) => {
                    // Длительности в метаданных раздачи не было — сверяется реальная
                    // (ffmpeg): дальше ±7 с от искомой это точно не тот трек.
                    if let Some(wd) = want.duration.filter(|d| *d > 0.0) {
                        if f.length.is_none() {
                            let real = crate::media::probe(&dst).duration;
                            if real > 0.0 && (real - wd).abs() > 7.0 {
                                self.log(tr_format!("Internet Archive: «{}» — длительность файла {:.0} с не совпала с искомой ({:.0} с) — мимо.", "Internet Archive: «{}» — file duration {:.0} s doesn't match the target ({:.0} s) — skipping.",
                                    item.title, real, wd
                                ));
                                let _ = std::fs::remove_file(&dst);
                                let _ = std::fs::remove_file(dst.with_extension("lrc"));
                                state.last = tr_format!(
                                    "длительность не совпала ({real:.0} с вместо {wd:.0} с)",
                                    "duration mismatch ({real:.0} s instead of {wd:.0} s)"
                                );
                                continue;
                            }
                        }
                    }
                    // Проверка по звуку: тот ли это трек, а не однофамилец из чужого
                    // альбома (эталон — каскад preview/каталоги/нативный, как везде).
                    if let Some(sim) = self.reference_similarity(sample, want, &dst) {
                        if sim < crate::fingerprint::SAME_MIN {
                            self.log(tr_format!("«{}»: на Internet Archive нашёлся {}, но звук не совпал с оригиналом (сходство {:.0}%) — ищу дальше.", "«{}»: found {} on Internet Archive, but the audio didn't match the original (similarity {:.0}%) — still looking.",
                                want.display(),
                                if is_wav { "wav" } else { "flac" },
                                sim * 100.0
                            ));
                            let _ = std::fs::remove_file(&dst);
                            let _ = std::fs::remove_file(dst.with_extension("lrc"));
                            state.last = tr(
                                "звук не совпал с оригиналом",
                                "audio didn't match the original",
                            )
                            .into();
                            continue;
                        }
                    }
                    let path = self.wav_to_flac(&dst)?;
                    self.log(tr_format!(
                        "«{}» — взял с Internet Archive («{}»).",
                        "«{}» — downloaded from Internet Archive («{}»).",
                        want.display(),
                        item.title
                    ));
                    let g = Got {
                        path,
                        from: "Internet Archive".into(),
                        url: crate::ia_dl::details_url(&item.id),
                    };
                    if spectrum.is_none_or(|check| check.accept(self, want, &g)) {
                        return Ok(Some(g));
                    }
                    state.last = spectrum_rejected().into();
                }
                Err(e) => state.last = e,
            }
        }
        Ok(None)
    }

    /// Файл Internet Archive по ключу списка (`ia:identifier:путь`) — напрямую.
    fn music_ia_key(
        &mut self,
        key: &str,
        want: &Track,
        _num: usize,
        dir: &Path,
        name: Option<&str>,
    ) -> R<Got> {
        let _ = std::fs::create_dir_all(dir);
        let Some((id, file)) = key.split_once(':') else {
            return fail(tr(
                "не понял ключ трека Internet Archive",
                "couldn't read the Internet Archive track key",
            ));
        };
        // Только FLAC-файлы и только archive.org: ключ мог прийти из старого списка.
        if !file.to_ascii_lowercase().ends_with(".flac") {
            return fail(tr(
                "в ключе Internet Archive не FLAC-файл",
                "Internet Archive key doesn't point to a FLAC file",
            ));
        }
        let dst = dir.join(format!("{}.flac", track_stem(want, name)));
        self.p.message = tr_format!(
            "Скачиваю с Internet Archive: {}",
            "downloading from Internet Archive: {}",
            want.display()
        );
        self.emit();
        let url = crate::ia_dl::download_url(id, file);
        crate::ia_dl::download(&url, &dst).map_err(DlError::Failed)?;
        self.log(tr_format!(
            "«{}» — взял с Internet Archive.",
            "«{}» — downloaded from Internet Archive.",
            want.display()
        ));
        Ok(Got {
            path: dst,
            from: "Internet Archive".into(),
            url: crate::ia_dl::details_url(id),
        })
    }

    /// Вход Bandcamp активен: кука identity есть и включена галочка «Bandcamp от аккаунта».
    fn bandcamp_active(&self) -> bool {
        crate::accounts::logged_in("bandcamp") && crate::accounts::wanted(&self.s, "bandcamp")
    }

    /// Маршрут Bandcamp текущего трека: кука активного аккаунта и пустой индекс
    /// коллекции (грузится лениво, один раз на аккаунт за задачу).
    fn bandcamp_route(&mut self) -> BandcampRoute {
        let cookie = if self.bandcamp_active() {
            crate::accounts::cookies_file("bandcamp")
                .and_then(|f| crate::bandcamp_dl::cookie_header(&f))
        } else {
            None
        };
        BandcampRoute::new(cookie, Default::default())
    }

    /// Дочитать коллекцию купленного в общий индекс маршрута: без куки запросов
    /// ноль, отмена задачи и таймауты запросов соблюдаются внутри загрузки.
    fn bandcamp_load(&mut self, route: &mut BandcampRoute) {
        if route.owned_loaded() || route.cookie().is_none() {
            return;
        }
        let cancel = self.cancel.clone();
        let owned = crate::bandcamp_dl::load_collection(
            true,
            route.cookie(),
            || cancel.is_cancelled(),
        );
        route.set_owned(owned);
    }

    /// Трек Bandcamp по ключу списка (`bandcamp:<страница трека>`): FLAC со страницы
    /// релиза, если он $0 (freeDownloadPage), куплен по странице/коллекции или
    /// включён вход (кука identity). Файл приходит во временной папке — переносится
    /// в `dir` под именем трека.
    fn music_bandcamp_key(
        &mut self,
        page: &str,
        want: &Track,
        num: usize,
        dir: &Path,
        name: Option<&str>,
        route: &mut BandcampRoute,
    ) -> R<Got> {
        let _ = std::fs::create_dir_all(dir);
        let logged = self.bandcamp_active();
        let html = crate::bandcamp_dl::fetch(page, logged, &|m| self.log(m))
            .map_err(DlError::Failed)?;
        // Платный некуюпленный релиз отсекается до страницы скачивания и yt-dlp;
        // купленный по коллекции получает подтверждение покупки.
        let tr = route
            .parse_candidate(page, &html, crate::bandcamp_dl::preview_of)
            .map_err(DlError::Failed)?;
        // Прямой путь: обычный (не быстрый) фетчер страницы скачивания и куки,
        // как было до каскадного поиска; доступность релиза решает общий хелпер.
        self.music_bandcamp_tralbum(
            &tr,
            page,
            want,
            num,
            dir,
            name,
            logged,
            logged,
            false,
            Some(&want.title),
        )
    }

    /// FLAC уже разобранного релиза Bandcamp: доступность ($0/куплен/аккаунт),
    /// скачивание (+WAV→FLAC), теги, перенос под именем трека в `dir`.
    /// `fast` — страница скачивания быстрым запросом каскада (≤6 с, без ретраев);
    /// `use_cookies` — куки identity только когда вход включён (`bc_acc`).
    #[allow(clippy::too_many_arguments)]
    fn music_bandcamp_tralbum(
        &mut self,
        tr: &crate::bandcamp_dl::Tralbum,
        page: &str,
        want: &Track,
        _num: usize,
        dir: &Path,
        name: Option<&str>,
        account_active: bool,
        use_cookies: bool,
        fast: bool,
        pick_title: Option<&str>,
    ) -> R<Got> {
        let _ = std::fs::create_dir_all(dir);
        // Временная папка Bandcamp живёт ровно до конца этой попытки — успех,
        // paid-skip («нет прямого скачивания»), ошибка скачивания или отмена —
        // и убирается целиком (RAII), вместе с мусором прошлых запусков.
        // Файл-результат к возврату уже перенесён в `dst`.
        let _tmp = crate::bandcamp_dl::TmpGuard::take(dir);
        // Есть страница скачивания и (вход активен или релиз $0/куплен) — качаем FLAC.
        if !tr.downloadable_for(account_active) {
            return fail(crate::i18n::tr(
                "нет прямого скачивания (не $0 и не куплен)",
                "no direct download (neither $0 nor purchased)",
            ));
        }
        let got = if fast {
            crate::bandcamp_dl::download_flac_fast(
                tr,
                dir,
                pick_title,
                &|m| self.log(m),
                use_cookies,
            )
        } else {
            crate::bandcamp_dl::download_flac(tr, dir, pick_title, &|m| self.log(m))
        };
        let raw = got.map_err(DlError::Failed)?;
        // WAV (резервный lossless-формат) при формате «flac» перекодируется в FLAC.
        let path = self.wav_to_flac(&raw)?;
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("flac")
            .to_string();
        let dst = dir.join(format!("{}.{ext}", track_stem(want, name)));
        std::fs::copy(&path, &dst).map_err(|e| {
            DlError::Failed(tr_format!(
                "не перенести файл: {e}",
                "couldn't move file: {e}"
            ))
        })?;
        let _ = std::fs::remove_file(&path); // временная папка целиком уберёт guard `_tmp`
        self.log(tr_format!(
            "«{}» — взял с Bandcamp ({}).",
            "«{}» — downloaded from Bandcamp ({}).",
            want.display(),
            ext.to_uppercase()
        ));
        Ok(Got {
            path: dst,
            from: "Bandcamp".into(),
            url: page.to_string(),
        })
    }

    /// Bandcamp для каскада: поиск `/search` (≤6 с/запрос, 0 ретраев, общий бюджет
    /// ~8 с на поиск и проверку ТОП-2 кандидатов), мгновенный отсев платных
    /// некуюпленных релизов без скачивания превью. Доступный $0/`redownload`
    /// качается `music_bandcamp_tralbum`; спектр (`media.rs`) и сверку по звуку
    /// (`fingerprint.rs`) делает вызывающий — как у остальных прямых источников.
    fn music_bandcamp_track(
        &mut self,
        want: &Track,
        num: usize,
        dir: &Path,
        name: Option<&str>,
        spectrum: Option<SourceSpectrum<'_>>,
        route: &mut BandcampRoute,
    ) -> R<Got> {
        let _ = std::fs::create_dir_all(dir);
        let artist = want.artist.split(',').next().unwrap_or("").trim();
        let base = format!("{artist} {}", want.title).trim().to_string();
        if base.is_empty() {
            return fail(tr(
                "на Bandcamp похожего не нашлось",
                "no match on Bandcamp",
            ));
        }
        // Вход активен: кука identity есть и включена галочка «Bandcamp от аккаунта» —
        // только тогда запросы уходят с куками и видны купленные релизы.
        let account_active = self.bandcamp_active();
        // Подтверждённый коллекцией купленный релиз уже разобран при подъёме
        // bandcamp в порядке: страницу заново не ищем и превью не качаем.
        if let Some((page, tr)) = route.prepared_release() {
            if let Some(m) = crate::bandcamp_dl::matching_track(&tr, want) {
                let pick = m.title.clone();
                match self.music_bandcamp_tralbum(
                    &tr,
                    &page,
                    want,
                    num,
                    dir,
                    name,
                    account_active,
                    account_active,
                    true,
                    Some(&pick),
                ) {
                    Ok(g) => {
                        if spectrum.is_none_or(|check| check.accept(self, want, &g)) {
                            return Ok(g);
                        }
                    }
                    Err(e @ (DlError::Deferred { .. } | DlError::ReviewRequired)) => return Err(e),
                    Err(DlError::Cancelled(m)) => return Err(DlError::Cancelled(m)),
                    Err(DlError::Failed(_)) => {}
                }
            }
        }
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
        let Some(t0) = bandcamp_timeout_left(deadline) else {
            return fail(tr(
                "сеть: Bandcamp не ответил вовремя",
                "network: Bandcamp timed out",
            ));
        };
        let raw =
            crate::bandcamp_dl::search_candidates(&base, account_active, t0, &|m| self.log(m))
                .map_err(DlError::Failed)?;
        let mut want_q = want.clone();
        let mut picked = crate::bandcamp_dl::pick_search_candidates(want, &raw);
        // Запрос на CJK/кириллице дал ноль результатов — один быстрый фолбэк по
        // латинскому алиасу из query.rs в том же бюджете; сверка тогда по алиасу.
        if raw.is_empty()
            && (crate::query::has_native_script(artist)
                || crate::query::has_native_script(&want.title))
        {
            if let Some(alias) = crate::query::latin_variants(artist, &want.title, deadline)
                .into_iter()
                .next()
                .filter(|a| !a.trim().is_empty())
            {
                if let Some(t1) = bandcamp_timeout_left(deadline) {
                    let mut aw = want.clone();
                    aw.title = alias.clone();
                    aw.artist = String::new();
                    match crate::bandcamp_dl::search_candidates(&alias, account_active, t1, &|m| {
                        self.log(m)
                    }) {
                        Ok(raw2) => {
                            picked = crate::bandcamp_dl::pick_search_candidates(&aw, &raw2);
                            want_q = aw;
                        }
                        Err(e) if is_network_error(&e) => return fail(e),
                        Err(_) => {}
                    }
                }
            }
        }
        if picked.is_empty() {
            return fail(tr(
                "на Bandcamp похожего не нашлось",
                "no match on Bandcamp",
            ));
        }
        let mut last = tr("на Bandcamp похожего не нашлось", "no match on Bandcamp").to_string();
        let mut paid_seen = false;
        for cand in picked {
            self.check_cancel()?;
            let Some(timeout) = bandcamp_timeout_left(deadline) else {
                break;
            };
            self.p.message = tr_format!(
                "Bandcamp: проверяю «{}»…",
                "Bandcamp: checking «{}»…",
                cand.title
            );
            self.emit();
            let html = match crate::bandcamp_dl::fetch_fast(
                &cand.url,
                account_active,
                timeout,
                &|m| self.log(m),
            ) {
                Ok(h) => h,
                Err(e) if is_network_error(&e) => return fail(e),
                Err(e) => {
                    last = e;
                    continue;
                }
            };
            // Единая проверка прав: платный некуюпленный релиз отсекается здесь,
            // до извлечения потока/страницы скачивания; страница помечается.
            let tr = match route.parse_candidate(
                &cand.url,
                &html,
                crate::bandcamp_dl::preview_of,
            ) {
                Ok(t) => t,
                Err(e) if e == crate::bandcamp_dl::paid_skip_reason() => {
                    paid_seen = true;
                    last = e;
                    continue;
                }
                Err(e) => {
                    last = e;
                    continue;
                }
            };
            let matched = crate::bandcamp_dl::matching_track(&tr, &want_q);
            if tr.tracks.len() > 1 && matched.is_none() {
                last = tr_format!(
                    "на Bandcamp нет трека «{}»",
                    "Bandcamp doesn't have the track «{}»",
                    want.title
                );
                continue;
            }
            if let Some(m) = matched {
                if !crate::bandcamp_dl::duration_ok(want.duration, m.duration) {
                    last = crate::i18n::tr(
                        "на Bandcamp длительность не совпала",
                        "duration mismatch on Bandcamp",
                    )
                    .into();
                    continue;
                }
            }
            // Страница без страницы скачивания (не $0 и не куплена) — не качаем.
            if !tr.downloadable_for(account_active) {
                last = crate::i18n::tr(
                    "нет прямого скачивания (не $0 и не куплен)",
                    "no direct download (neither $0 nor purchased)",
                )
                .into();
                continue;
            }
            let pick = matched
                .map(|m| m.title.clone())
                .unwrap_or_else(|| want.title.clone());
            let g = self.music_bandcamp_tralbum(
                &tr,
                &cand.url,
                want,
                num,
                dir,
                name,
                account_active,
                account_active,
                true,
                Some(&pick),
            )?;
            if spectrum.is_none_or(|check| check.accept(self, want, &g)) {
                return Ok(g);
            }
            last = spectrum_rejected().into();
        }
        if paid_seen {
            return fail(crate::bandcamp_dl::paid_skip_reason());
        }
        fail(last)
    }

    /// NetEase использует только явно настроенный пул и/или пользовательскую cookie.
    fn music_netease_track(&mut self, want: &Track, dir: &Path, name: Option<&str>) -> R<Got> {
        self.check_cancel()?;
        if super::music_step_remaining().is_some_and(|left| left.is_zero()) {
            return fail(tr(
                "время шага NetEase истекло",
                "NetEase step budget expired",
            ));
        }
        if !crate::accounts::netease_ready(&self.s) {
            return fail(tr("нужно настроить NetEase", "NetEase must be configured"));
        }
        let _ = std::fs::create_dir_all(dir);
        let dst = dir.join(format!("{}.flac", track_stem(want, name)));
        let artist = want.artist.split(',').next().unwrap_or("").trim();
        let q = crate::netease_gw::TrackQuery {
            artist,
            title: want.title.as_str(),
            duration: want.duration,
            isrc: want
                .isrc
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty()),
        };
        let cookie = self.s.netease_music_u.trim();
        let cookie = (!cookie.is_empty()).then_some(cookie);
        let result = crate::netease_gw::download_lossless_controlled(&q, &dst, cookie, || {
            !self.cancel.is_cancelled()
                && !super::music_step_remaining().is_some_and(|left| left.is_zero())
        });
        match result {
            Ok(Some(route)) => {
                self.log(tr_format!(
                    "«{}» — взял с NetEase ({}).",
                    "«{}» — downloaded from NetEase ({}).",
                    want.display(),
                    match route {
                        crate::netease_gw::AudioRoute::Gateway => {
                            tr("шлюз Meting/NCMA", "Meting/NCMA gateway")
                        }
                        crate::netease_gw::AudioRoute::Official => {
                            tr("официальный API", "official API")
                        }
                    }
                ));
                Ok(Got {
                    path: dst,
                    from: "NetEase".into(),
                    url: format!("netease:{}", want.display()),
                })
            }
            no_result => {
                self.check_cancel()?;
                if super::music_step_remaining().is_some_and(|left| left.is_zero()) {
                    return fail(tr(
                        "время шага NetEase истекло",
                        "NetEase step budget expired",
                    ));
                }
                match no_result {
                    Ok(None) => fail(tr(
                        "в NetEase lossless не нашёлся",
                        "lossless not found on NetEase",
                    )),
                    Err(error) => fail(error),
                    Ok(Some(_)) => unreachable!("successful NetEase result handled above"),
                }
            }
        }
    }

    /// Звук: прямой FLAC по своему токену (x-auth-token); id из каталога
    /// «Звука» качается без поиска, остальное ищется по ISRC/исполнителю и названию.
    fn music_zvuk_track(&mut self, want: &Track, dir: &Path, name: Option<&str>) -> R<Got> {
        let _ = std::fs::create_dir_all(dir);
        let dst = dir.join(format!("{}.flac", track_stem(want, name)));
        let Some(token) = crate::zvuk_dl::token_of(&self.s).map(str::to_string) else {
            return fail(tr(
                "нужен токен «Звука» (Настройки → Аккаунты → Звук)",
                "«Zvuk» token needed (settings → accounts → zvuk)",
            ));
        };
        // Трек из каталога «Звука» — прямой id, замена не нужна.
        let id = want
            .key
            .strip_prefix("zvuk:")
            .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
            .map(str::to_string);
        let artist = want.artist.split(',').next().unwrap_or("").trim();
        let q = crate::zvuk_dl::Query {
            artist,
            title: want.title.as_str(),
            duration: want.duration,
            isrc: want.isrc.as_deref(),
        };
        match crate::zvuk_dl::download(&token, &q, id.as_deref(), &dst, &|m| self.log(m)) {
            Ok(true) => {
                self.log(tr_format!(
                    "«{}» — взял со Звука (flac).",
                    "«{}» — downloaded from Zvuk (FLAC).",
                    want.display()
                ));
                Ok(Got {
                    path: dst,
                    from: tr("Звук", "Zvuk").into(),
                    url: match id.as_deref() {
                        Some(id) => format!("https://zvuk.com/track/{id}"),
                        None => format!("zvuk:{}", want.display()),
                    },
                })
            }
            Ok(false) => fail(tr(
                "на «Звуке» FLAC недоступен (нет подписки или прав)",
                "on «Zvuk» FLAC unavailable (no subscription or permissions)",
            )),
            Err(e) => fail(e),
        }
    }

    /// Сходство кандидата с эталоном из кэша каскада: эталон строится один раз
    /// при первом кандидате (каскад preview → каталоги → ленивый нативный поток,
    /// см. `build_reference_frames`), дальше — только кэш `ReferenceCache`.
    /// `None` — эталона нет (или кандидат не читается): сверять нечем.
    fn reference_similarity(
        &mut self,
        sample: &mut crate::fingerprint::ReferenceCache,
        want: &Track,
        candidate: &Path,
    ) -> Option<f32> {
        if !sample.is_resolved() {
            self.p.message = tr_format!(
                "Беру образец звука: {}",
                "fetching audio preview: {}",
                want.display()
            );
            self.emit();
            let (frames, source) = self.build_reference_frames(want);
            sample.set_with_source(frames, source);
        }
        if sample.frames().is_none() {
            return None;
        }
        self.p.message = tr_format!(
            "Сверяю по звуку: {}",
            "checking audio match: {}",
            want.display()
        );
        self.emit();
        sample.compare_candidate(candidate)
    }

    /// Порог сходства «это тот же трек» для кандидата: для варианта (гость или
    /// ремикс/микс/кавер в названии, разрешённого настройкой «фиты, ремиксы и
    /// каверы») — чуть мягче, припев у фита совпадает с оригиналом частично.
    /// В строгом режиме порог обычный — такие кандидаты отсекаются раньше, в `matches`.
    fn same_min(&self, cand_title: &str) -> f32 {
        if crate::music::variants_allowed() && crate::music::is_variant_title(cand_title) {
            crate::fingerprint::variant_same_min()
        } else {
            crate::fingerprint::SAME_MIN
        }
    }

    /// Сверка скачанного кандидата по звуку с эталоном каскада. `Ok(note)` —
    /// совпало (или сверять нечем); `Err` — не совпал: кандидат удалён вместе
    /// с его .lrc, каскад идёт дальше. В журнал идёт и ярлык источника эталона.
    fn sample_check(
        &mut self,
        sample: &mut crate::fingerprint::ReferenceCache,
        want: &Track,
        p: &Path,
        label: &str,
    ) -> Result<String, String> {
        self.sample_check_with_similarity(sample, want, p, label, None)
    }

    fn sample_check_with_similarity(
        &mut self,
        sample: &mut crate::fingerprint::ReferenceCache,
        want: &Track,
        p: &Path,
        label: &str,
        mut captured_similarity: Option<&mut Option<f32>>,
    ) -> Result<String, String> {
        let min = self.same_min(&p.file_stem().and_then(|s| s.to_str()).unwrap_or(""));
        let similarity = self.reference_similarity(sample, want, p);
        if let Some(captured) = captured_similarity.as_deref_mut() {
            *captured = similarity;
        }
        match similarity {
            Some(sim) if sim < min => {
                // «…не совпал с оригиналом (сходство 40%, эталон Deezer) — ищу дальше.»
                // Ярлык читается ПОСЛЕ сверки: на первом кандидате эталон строится
                // прямо внутри `reference_similarity` — до вызова его ещё нет.
                self.log(tr_format!("«{}» — {label}: нашёлся трек, но звук не совпал с оригиналом (сходство {:.0}%{}) — ищу дальше.", "«{}»: found a track on {label}, but the audio didn't match the original (similarity {:.0}%{}) — still looking.",
                    want.display(),
                    sim * 100.0,
                    sample
                        .source()
                        .map(|s| format!(", {s}"))
                        .unwrap_or_default()
                ));
                let _ = std::fs::remove_file(p);
                let _ = std::fs::remove_file(p.with_extension("lrc"));
                Err(tr(
                    "нашлись похожие, но звук не совпал с оригиналом",
                    "found similar tracks, but the audio didn't match the original",
                )
                .into())
            }
            Some(sim) => {
                // «…, звук совпал с оригиналом на 95% (эталон Deezer)»
                let mark = sample
                    .source()
                    .map(|s| format!(" ({s})"))
                    .unwrap_or_default();
                Ok(tr_format!(
                    ", звук совпал с оригиналом на {:.0}%{}",
                    ", audio matched the original at {:.0}%{}",
                    sim * 100.0,
                    mark
                ))
            }
            None => Ok(String::new()),
        }
    }

    #[cfg(feature = "p2p")]
    fn bench_telegram_candidate_analysis(
        &mut self,
        sample: &mut crate::fingerprint::ReferenceCache,
        want: &Track,
        path: &Path,
        source: &str,
    ) -> Result<crate::bench::TelegramBenchAnalysis, String> {
        let mut sample_error = None;
        let mut similarity = None;
        let analysis = crate::bench::analyze_telegram_candidate(
            || match crate::media::is_authentic_lossless(
                &crate::appinfo::tool("ffmpeg"),
                path,
            ) {
                Ok(true) => crate::bench::verification::FftVerdict::Authentic,
                Ok(false) => crate::bench::verification::FftVerdict::Fake,
                Err(_) => crate::bench::verification::FftVerdict::Error,
            },
            || {
                match self.sample_check_with_similarity(
                    sample,
                    want,
                    path,
                    source,
                    Some(&mut similarity),
                ) {
                    Ok(_) => {}
                    Err(error) => sample_error = Some(error),
                }
                (similarity, sample.frames().is_some())
            },
        );
        match sample_error {
            Some(error) => Err(error),
            None => Ok(analysis),
        }
    }

    /// Soulseek/трекеры: FLAC идёт через локальный Hyper Range в нативный FFmpeg.
    #[cfg(feature = "p2p")]
    fn music_p2p_track(
        &mut self,
        query: &crate::p2p::SearchQuery,
        want: &Track,
        dir: &Path,
        name: Option<&str>,
        kind: &str,
        cache_owner: Option<&str>,
    ) -> R<Got> {
        if !self.source_allowed(kind) { return Err(DlError::Cancelled(String::new())); }
        use tokio_util::sync::CancellationToken;
        let _ = std::fs::create_dir_all(dir);
        let destination = dir.join(format!("{}.flac", track_stem(want, name)));
        // Отмена задания (std) → токен Tokio: тот же watcher, что у magnet-раздач.
        let token = CancellationToken::new();
        let (watch_token, cancel_handle) = (token.clone(), self.cancel.clone());
        let watcher = std::thread::spawn(move || {
            while !watch_token.is_cancelled() {
                if cancel_handle.is_cancelled() {
                    watch_token.cancel();
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(300));
            }
        });
        let owner = cache_owner.unwrap_or(&self.asked);
        let search_timeout =
            super::music_step_remaining().unwrap_or(std::time::Duration::from_secs(240));
        let result = crate::p2p::block_on(async {
            tokio::time::timeout(search_timeout, async {
                if self.player_sources.is_some() {
                    return crate::p2p::player_stream(&self.s,kind=="soulseek",query,token.clone(),owner).await;
                }
                match kind {
                    "soulseek" => crate::p2p::stream_soulseek(query, token.clone(), owner).await,
                    _ => crate::p2p::stream_tracker_track(query, token.clone(), owner).await,
                }
            })
            .await
        });
        let streamed = match result {
            Ok(Ok(stream)) => stream,
            Ok(Err(e)) => {
                token.cancel();
                let _ = watcher.join();
                return Err(if e.is_cancelled() {
                    DlError::Cancelled(String::new())
                } else {
                    DlError::Failed(e.to_string())
                });
            }
            Err(_) => {
                token.cancel();
                let _ = watcher.join();
                return fail(tr("время источника вышло", "source time budget expired"));
            }
        };
        let crate::p2p::StreamedAudio {
            stream,
            source_description,
            locator,
            section,
        } = streamed;
        self.log(format!(
            "P2P → FFmpeg ({}): {}",
            stream.provider, stream.url
        ));
        let total = stream.size;
        // Длительность секции для прогресса: out_time против INDEX-границ трека.
        let section_total = section.and_then(|s| s.end_sec.map(|end| (end - s.start_sec).max(0.0)));
        let mut args: Vec<String> = vec![
            "-hide_banner".into(),
            "-loglevel".into(),
            "warning".into(),
            "-y".into(),
        ];
        match section {
            // Целый файл: FLAC копируется побайтово; WAV перекодируется в FLAC
            // (музыкальный загрузчик всегда ждёт .flac) — без смены частоты и битности.
            None => {
                if stream.mime == "audio/wav" {
                    args.extend([
                        "-i".into(),
                        stream.url.clone(),
                        "-map".into(),
                        "0:a:0".into(),
                        "-map".into(),
                        "0:v:disp:attached_pic?".into(),
                        "-c:a".into(),
                        "flac".into(),
                        "-c:v".into(),
                        "copy".into(),
                        "-compression_level".into(),
                        "5".into(),
                        "-f".into(),
                        "flac".into(),
                    ]);
                } else {
                    args.extend([
                        "-i".into(),
                        stream.url.clone(),
                        "-map".into(),
                        "0:a:0".into(),
                        "-map".into(),
                        "0:v:disp:attached_pic?".into(),
                        "-c:a".into(),
                        "copy".into(),
                        "-c:v".into(),
                        "copy".into(),
                        "-f".into(),
                        "flac".into(),
                    ]);
                }
            }
            // Трек из CUE+образа: секция вырезается декодированием и
            // перекодируется в FLAC — слепой copy отрезал бы произвольные
            // байты, а не аудио. FLAC encoder сохраняет входные sample rate
            // и bits_per_raw_sample сам; спектра в живом потоке нет.
            Some(sec) => {
                args.extend([
                    "-ss".into(),
                    format!("{:.3}", sec.start_sec),
                    "-i".into(),
                    stream.url.clone(),
                ]);
                args.extend([
                    "-map".into(),
                    "0:a:0".into(),
                    "-map".into(),
                    "0:v:disp:attached_pic?".into(),
                    "-c:v".into(),
                    "copy".into(),
                ]);
                if let Some(dur) = section_total {
                    args.extend(["-t".into(), format!("{dur:.3}")]);
                }
                args.extend(["-c:a".into(), "flac".into(), "-f".into(), "flac".into()]);
                // Штатные теги: исполнитель/название/альбом запроса.
                for (key, value) in [
                    ("artist", want.artist.trim()),
                    ("title", want.title.trim()),
                    ("album", want.album.trim()),
                ] {
                    if !value.is_empty() {
                        args.extend(["-metadata".into(), format!("{key}={value}")]);
                    }
                }
            }
        }
        args.extend([
            "-progress".into(),
            "pipe:1".into(),
            "-nostats".into(),
            destination.to_string_lossy().into_owned(),
        ]);
        let mut last_ffmpeg_error = String::new();
        let ffmpeg = self.spawn_lines(
            crate::appinfo::tool("ffmpeg"),
            &args,
            false,
            |me, line, is_err| {
                if let Some(written) = line
                    .strip_prefix("total_size=")
                    .and_then(|v| v.parse::<u64>().ok())
                {
                    me.p.stage = "audio".into();
                    me.p.percent = if total > 0 {
                        (written as f32 / total as f32 * 100.0).min(100.0)
                    } else {
                        0.0
                    };
                    me.p.message = format!("P2P → FFmpeg: {}", want.display());
                    me.emit();
                } else if let Some((done, span)) = line
                    .strip_prefix("out_time_us=")
                    .or_else(|| line.strip_prefix("out_time_ms="))
                    .and_then(|v| v.parse::<f64>().ok())
                    .zip(section_total.filter(|d| *d > 0.0))
                {
                    // Секция: прогресс по времени воспроизведения, размер
                    // вывода заранее неизвестен.
                    me.p.stage = "audio".into();
                    me.p.percent = ((done / 1e6) as f32 / span as f32 * 100.0).min(100.0);
                    me.p.message = format!("P2P → FFmpeg: {}", want.display());
                    me.emit();
                } else if is_err && !line.trim().is_empty() {
                    last_ffmpeg_error = line.to_string();
                }
            },
        );
        // Сначала останавливаем writer и закрываем HTTP, затем очищаем именно этот источник.
        token.cancel();
        crate::p2p::block_on(async {
            let _ = tokio::time::timeout(std::time::Duration::from_secs(3), stream.close()).await;
        });
        let _ = watcher.join();
        let cleanup = || {
            crate::p2p::block_on(async {
                let _ = tokio::time::timeout(
                    std::time::Duration::from_secs(3),
                    crate::p2p::cleanup_locator(&locator),
                )
                .await;
            });
        };
        let (ok, code) = match ffmpeg {
            Ok(done) => done,
            Err(e) => {
                let _ = std::fs::remove_file(&destination);
                return Err(e);
            }
        };
        if !ok {
            let _ = std::fs::remove_file(&destination);
            cleanup();
            return fail(if last_ffmpeg_error.is_empty() {
                tr_format!(
                    "FFmpeg завершился с кодом {code:?}",
                    "FFmpeg exited with code {code:?}"
                )
            } else {
                last_ffmpeg_error
            });
        }
        let valid_flac = std::fs::File::open(&destination)
            .and_then(|mut file| {
                let mut signature = [0; 4];
                std::io::Read::read_exact(&mut file, &mut signature).map(|_| signature == *b"fLaC")
            })
            .unwrap_or(false);
        if !valid_flac {
            let _ = std::fs::remove_file(&destination);
            cleanup();
            return fail(tr(
                "FFmpeg не создал корректный FLAC-файл",
                "FFmpeg didn't produce a valid FLAC file",
            ));
        }
        cleanup();
        let location = crate::i18n::music_source_location(kind);
        self.log(tr_format!(
            "«{}» — взял {location} ({source_description}).",
            "«{}» — downloaded {location} ({source_description}).",
            want.display()
        ));
        Ok(Got {
            path: destination,
            from: crate::i18n::music_source_label(kind).into(),
            url: format!("{kind}:{}", query.text()),
        })
    }

    /// Звук трека прямо с Яндекс Музыки (вход пользователя): flac для «как есть» и «flac», иначе лучший сжатый.
    fn yandex_download(
        &mut self,
        id: &str,
        want: &Track,
        num: usize,
        dir: &Path,
        name: Option<&str>,
        strict: bool,
        lossy_only: bool,
    ) -> R<Got> {
        self.p.message = tr_format!(
            "Беру с Яндекса: {}",
            "downloading from Yandex: {}",
            want.display()
        );
        self.emit();
        // strict — lossless-пресет на первом проходе: Яндекс отдаёт FLAC или трек пропускается.
        let fmt = self.audio_format();
        let strict_flac = fmt == "flac" || (strict && fmt == "best");
        let lossless = !lossy_only && (strict_flac || fmt == "best");
        let (url, codec) = crate::yandex_acc::file_url(id, lossless).map_err(DlError::Failed)?;
        // Строгий проход («flac») берёт только lossless-потоки; «как есть» берёт нативный поток как есть
        // (FLAC, а если lossless у трека нет — mp3/aac).
        let codec_format = if strict_flac { "flac" } else { fmt.as_str() };
        if (lossy_only && crate::yandex_acc::is_flac_codec(&codec))
            || !yandex_codec_ok(codec_format, &codec)
        {
            return fail(tr_format!(
                "Яндекс отдал {codec}, а нужен lossless — ищу настоящий FLAC дальше.",
                "Yandex returned {codec}, need lossless — still looking for genuine FLAC."
            ));
        }
        let info = self.music_info(&url)?;
        let p = self.music_download(info, want, num, dir, name, false)?;
        // flac-mp4: FLAC в контейнере MP4 — пересобрать в обычный .flac без перекодирования.
        let p = self.flac_mp4_remux(&p)?;
        self.log(tr_format!(
            "«{}» — взял с Яндекс Музыки ({codec}).",
            "«{}» — downloaded from Yandex Music ({codec}).",
            want.display()
        ));
        Ok(Got {
            path: p,
            from: tr_format!("Яндекс Музыка ({codec})", "Yandex Music ({codec})"),
            url: format!("https://music.yandex.ru/track/{id}"),
        })
    }

    /// FLAC в контейнере MP4/M4A (Яндекс отдаёт кодеком «flac-mp4») — пересобрать в обычный
    /// .flac со стрим-копированием аудио (`-c:a copy`): звук не тронут, у файла валидный
    /// заголовок `fLaC`, спектральная проверка видит его как обычный FLAC. Пересобирать не
    /// нужно (или не удалось) — файл остаётся как есть, сбой только в журнал.
    fn flac_mp4_remux(&mut self, src: &Path) -> R<PathBuf> {
        let ext = src
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if !matches!(ext.as_str(), "mp4" | "m4a") || !src.is_file() {
            return Ok(src.to_path_buf());
        }
        let probed = crate::media::probe(src);
        let probed_codec = (!probed.audio_codec.is_empty()).then_some(probed.audio_codec.clone());
        if !is_flac_in_mp4(&ext, "", probed_codec.as_deref()) {
            return Ok(src.to_path_buf()); // обычный aac/m4a — не трогаем
        }
        self.check_cancel()?;
        self.p.message = tr_format!(
            "Собираю FLAC из MP4: {}",
            "extracting FLAC from MP4: {}",
            src.display()
        );
        self.emit();
        match flac_mp4_remux_file(&crate::appinfo::tool("ffmpeg"), src, &self.cancel) {
            Ok(dst) => {
                self.log(tr_format!(
                    "FLAC из MP4 собран: {}",
                    "extracted FLAC from MP4: {}",
                    dst.display()
                ));
                Ok(dst)
            }
            Err(m) => {
                self.check_cancel()?;
                self.log(tr_format!(
                    "FLAC из MP4 собрать не удалось ({m}) — файл оставлен как есть.",
                    "couldn't extract FLAC from MP4 ({m}) — kept the original file."
                ));
                Ok(src.to_path_buf())
            }
        }
    }

    /// Спектральная проверка lossless-кандидата (настройка «отсеивать фейковый flac»).
    /// false — файл выброшен (удалён, причина в журнале); true — проверки не было или файл настоящий.
    fn check_source_spectrum(
        &mut self,
        p: &Path,
        want: &Track,
        label: &str,
        ledger: &TrackLedger,
        kind: &str,
        reject_unreadable: bool,
    ) -> bool {
        let verdict = self.anti_fake_check(p, want, label, reject_unreadable);
        if !self.cancel.is_cancelled() && kind != "telegram" {
            ledger.record_spectrum(kind, &verdict);
        }
        verdict.accepted(reject_unreadable)
    }

    fn anti_fake_check(
        &mut self,
        p: &Path,
        want: &Track,
        source: &str,
        reject_unreadable: bool,
    ) -> TournamentAudioVerdict {
        if !self.anti_fake_on() {
            return TournamentAudioVerdict::NotChecked;
        }
        // Формат «flac» — проверяем любой lossless-файл, «как есть» — только .flac;
        // lossy (mp3/m4a/opus) спектром не судят, там срез и так есть.
        let ext = p
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let applies = match self.audio_format().as_str() {
            "flac" => crate::media::is_lossless_extension(&ext),
            "best" => ext == "flac",
            _ => false,
        };
        if !applies {
            return TournamentAudioVerdict::NotChecked;
        }
        self.p.message = tr_format!(
            "Проверяю спектр: {}",
            "checking spectrum: {}",
            want.display()
        );
        self.emit();
        let verdict = classify_tournament_audio(crate::media::is_authentic_lossless(
            &crate::appinfo::tool("ffmpeg"),
            p,
        ));
        match &verdict {
            TournamentAudioVerdict::Fake => {
                self.log(tr_format!(
                    "пропуск фейкового FLAC (апскейл из lossy): {source}",
                    "skipping fake lossless (upscaled from lossy): {source}"
                ));
                let _ = std::fs::remove_file(p);
                let _ = std::fs::remove_file(p.with_extension("lrc"));
            }
            TournamentAudioVerdict::Unreadable(m) if reject_unreadable => {
                self.log(tr_format!(
                    "не удалось прочитать аудио при спектральной проверке ({m}): {source}",
                    "couldn't read audio during spectrum check ({m}): {source}"
                ));
                let _ = std::fs::remove_file(p);
                let _ = std::fs::remove_file(p.with_extension("lrc"));
            }
            TournamentAudioVerdict::Unreadable(m) => {
                self.log(tr_format!(
                    "Проверку спектра не удалось сделать ({m}) — оставляю файл.",
                    "spectrum check failed ({m}) — keeping the file."
                ));
            }
            TournamentAudioVerdict::Genuine | TournamentAudioVerdict::NotChecked => {}
        }
        verdict
    }

    /// WAV is converted to FLAC only when FLAC is explicitly selected. Native
    /// Telegram containers (aiff/aif/ape/wv/m4a) and "as is" keep their file.
    fn wav_to_flac_selected(ext: &str, audio_format: &str) -> bool {
        ext.eq_ignore_ascii_case("wav") && audio_format == "flac"
    }

    /// Скачанный `.wav` при формате «flac» перекодируется через ffmpeg в чистый FLAC —
    /// без изменения частоты дискретизации и битности (`-c:a flac`). Возвращает путь
    /// к `.flac` (или исходный путь, если перекодировать не нужно). Временный `.wav`
    /// удаляется только после успешного ffmpeg и непустого результата; обложки в
    /// результат не вшиваются — дальше файл идёт по обычному пути каскада.
    fn wav_to_flac(&mut self, src: &Path) -> R<PathBuf> {
        let ext = src
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if !Self::wav_to_flac_selected(&ext, &self.audio_format()) {
            return Ok(src.to_path_buf());
        }
        self.check_cancel()?;
        let dst = src.with_extension("flac");
        self.p.message = tr_format!(
            "Перекодирую WAV → FLAC: {}",
            "converting WAV → FLAC: {}",
            src.display()
        );
        self.emit();
        let out = crate::appinfo::command(crate::appinfo::tool("ffmpeg"))
            .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-y", "-i"])
            .arg(src)
            .args(["-c:a", "flac", "-compression_level", "5"])
            .arg(&dst)
            .output()
            .map_err(|e| {
                DlError::Failed(tr_format!(
                    "ffmpeg не запустился: {e}",
                    "couldn't start ffmpeg: {e}"
                ))
            })?;
        let size = std::fs::metadata(&dst).map(|m| m.len()).unwrap_or(0);
        if !out.status.success() || size == 0 {
            let _ = std::fs::remove_file(&dst);
            let err = String::from_utf8_lossy(&out.stderr)
                .lines()
                .rev()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("")
                .trim()
                .to_string();
            return fail(tr_format!(
                "WAV → FLAC: ffmpeg не перекодировал{}",
                "WAV → FLAC: ffmpeg couldn't convert{}",
                if err.is_empty() {
                    String::new()
                } else {
                    format!(": {err}")
                }
            ));
        }
        let _ = std::fs::remove_file(src);
        self.log(tr_format!(
            "Перекодировал WAV → FLAC: {}",
            "converted WAV → FLAC: {}",
            dst.display()
        ));
        Ok(dst)
    }

    /// Общая постобработка только принятого победителя: заполнение недостающей
    /// метаинформации, обложка, теги и текст. Все этапы best-effort.
    fn finalize_music_track(&mut self, path: &Path, want: &mut Track, _num: usize, from: &str) -> R<()> {
        self.check_cancel()?;
        if !plain(path, false) { return Err(io_failure(conflict())); }
        let mut tagged = false;
        let mut cover_path = None;
        {
            let _metadata_step =
                super::MusicStep::new(&self.cancel, std::time::Duration::from_secs(20));
            music::enrich_metadata(want, &self.cancel.flag, |url| {
                if self.cancel.is_cancelled() {
                    return false;
                }
                let root = music::music_root(&self.s).join(".parts");
                let _ = std::fs::create_dir_all(&root);
                let Ok(response) = crate::http::get(url)
                    .connect_timeout(2)
                    .timeout(4)
                    .send_limited(12 * 1024 * 1024)
                else {
                    return false;
                };
                if !(200..300).contains(&response.status) || response.body.is_empty() {
                    return false;
                }
                let bytes = response.body;
                let ext = if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
                    "jpg"
                } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
                    "png"
                } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
                    "webp"
                } else {
                    return false;
                };
                let cover = root.join(format!("cover-{}.{}", rand_u64(), ext));
                if std::fs::write(&cover, &bytes).is_err() {
                    let _ = std::fs::remove_file(&cover);
                    return false;
                }
                cover_path = Some(cover);
                true
            });
        }

        let lyrics = {
            let _lyrics_step =
                super::MusicStep::new(&self.cancel, std::time::Duration::from_secs(7));
            if self.lyrics_on() && !want.title.is_empty() && !self.cancel.is_cancelled() {
                let found = music::lrclib(want);
                if found.is_none() {
                    if self.cancel.is_cancelled()
                        || super::music_step_remaining().is_some_and(|left| left.is_zero())
                    {
                        None
                    } else {
                        crate::netease_gw::lyrics_lrc_controlled(
                            want,
                            Some(&self.s.netease_music_u),
                            &|| {
                                !self.cancel.is_cancelled()
                                    && !super::music_step_remaining()
                                        .is_some_and(|left| left.is_zero())
                            },
                        )
                        .map(|lrc| (Some(lrc.clone()), Some(lrc_to_plain(&lrc))))
                    }
                } else {
                    found.map(|(synced, plain)| {
                        let plain = plain.or_else(|| synced.as_deref().map(lrc_to_plain));
                        (synced, plain)
                    })
                }
            } else {
                None
            }
        };
        let plain_lyrics = lyrics
            .as_ref()
            .and_then(|(_, plain)| plain.as_deref())
            .filter(|text| !text.trim().is_empty());
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        let needs_tags = crate::media::supports_tag_finalize(&ext);
        if needs_tags {
            let cover = cover_path.as_deref().filter(|p| p.is_file());
            let tmp = path.with_extension(format!("vgdtag-{}.{}", rand_u64(), ext));
            let run_tag = |cover: Option<&Path>, tmp: &Path| {
                let mut args = crate::media::tag_ffmpeg_args(path, tmp, cover, want);
                if let Some(lyrics) = plain_lyrics {
                    if let Some(output) = args.pop() {
                        args.extend(["-metadata".into(), format!("lyrics={lyrics}"), output]);
                    }
                }
                let mut cmd = crate::appinfo::command(crate::appinfo::tool("ffmpeg"));
                cmd.args(args);
                crate::media::command_output(
                    &mut cmd,
                    super::music_step_remaining().unwrap_or(std::time::Duration::from_secs(40)),
                    Some(&self.cancel.flag),
                )
            };
            if !self.cancel.is_cancelled() {
                match run_tag(cover, &tmp) {
                    Ok(out)
                        if out.status.success()
                            && std::fs::metadata(&tmp).map(|m| m.len()).unwrap_or(0) > 0 =>
                    {
                        if let Err(e) = std::fs::rename(&tmp, path) {
                            let _ = std::fs::remove_file(&tmp);
                            self.log(tr_format!(
                                "{from}: теги вписаны, но файл не заменить ({e}).",
                                "{from}: tags written, but couldn't replace the file ({e})."
                            ));
                        } else { tagged = true; }
                    }
                    _ if cover.is_some() && !self.cancel.is_cancelled() => {
                        let _ = std::fs::remove_file(&tmp);
                        // External artwork can be rejected by some muxers; retry tags
                        // without it so an embedded donor picture is retained.
                        if let Ok(out) = run_tag(None, &tmp) {
                            if out.status.success()
                                && std::fs::metadata(&tmp).map(|m| m.len()).unwrap_or(0) > 0
                            {
                                if std::fs::rename(&tmp, path).is_err() {
                                    let _ = std::fs::remove_file(&tmp);
                                } else { tagged = true; }
                            } else {
                                let _ = std::fs::remove_file(&tmp);
                            }
                        } else {
                            let _ = std::fs::remove_file(&tmp);
                        }
                    }
                    _ => {
                        let _ = std::fs::remove_file(&tmp);
                        self.log(tr_format!(
                            "{from}: теги вписать не удалось — файл оставлен как есть.",
                            "{from}: couldn't write tags — kept the original file."
                        ));
                    }
                }
            }
        }

        if let Some(cover) = cover_path { let _ = std::fs::remove_file(cover); }
        self.check_cancel()?;
        if needs_tags && !tagged {
            return fail(tr("Не удалось сохранить теги", "Could not save tags"));
        }
        if let Some((synced, plain)) = lyrics {
            if let Some(lrc) = synced.filter(|l| !l.trim().is_empty()) {
                crate::settings::atomic_profile_write(&path.with_extension("lrc"), lrc.as_bytes()).map_err(io_failure)?;
                self.log(tr_format!(
                    "{from}: текст песни найден (.lrc рядом).",
                    "{from}: lyrics found (.lrc saved alongside track)."
                ));
            } else if let Some(plain) = plain.filter(|s| !s.trim().is_empty()) {
                // Plain lyrics retain their old embedded-tag behavior; don't create
                // a timestamp-free .lrc sidecar.
                self.log(tr_format!(
                    "{from}: текст песни найден.",
                    "{from}: lyrics found."
                ));
                let _ = plain;
            }
        }
        self.check_cancel()
    }

    /// Поиск: (ссылка, название) лучших совпадений.
    fn music_search(&mut self, kind: &str, q: &str) -> R<CatalogSearch> {
        if kind == "audius" {
            return music::audius_search(q)
                .map(|hits| CatalogSearch::new(hits, false))
                .map_err(DlError::Failed);
        }
        if kind == "yandex" {
            return search_yandex_catalog(q);
        }
        if kind == "vk" {
            return crate::vk::search(q, 8)
                .map(|v| {
                    let hits = v
                        .into_iter()
                        .map(|h| (h.url, h.title, h.artist, h.duration))
                        .collect();
                    // The WebView adapters can filter entries without playable
                    // URLs; an empty filtered list doesn't prove absence.
                    CatalogSearch::new(hits, false)
                })
                .map_err(DlError::Failed);
        }
        let target = match kind {
            "ytmusic" => format!("https://music.youtube.com/search?q={}#songs", urlencode(q)),
            "soundcloud" => format!("scsearch4:{q}"),
            _ => format!("ytsearch4:{q}"),
        };
        let mut args = vec![
            "-J".to_string(),
            "--flat-playlist".to_string(),
            "--playlist-end".to_string(),
            "4".to_string(),
        ];
        // mweb-клиент только для yt-целей: у ytmusic цель — ссылка music.youtube.com
        // (совпадает по хосту), у youtube цель — `ytsearch4:` без ссылки, поэтому
        // подсовываем домен YouTube (хост-проверка в yt_extractor_args та же).
        if matches!(kind, "youtube" | "ytmusic") {
            let probe = if kind == "ytmusic" {
                target.as_str()
            } else {
                "https://www.youtube.com/"
            };
            args.extend(yt_extractor_args(&self.s, probe));
        }
        args.push("--".into());
        args.push(target.clone());
        let page = match kind {
            "ytmusic" => target.as_str(),
            "soundcloud" => "https://soundcloud.com/",
            _ => "https://www.youtube.com/",
        };
        let r = self.ytdlp(&args, Some(page), |_, _| {})?;
        if !r.ok {
            return fail(
                r.errors
                    .last()
                    .cloned()
                    .unwrap_or_else(|| tr("поиск не удался", "search failed").into()),
            );
        }
        let v = super::parse_json(&r.stdout)?;
        let entries = v.get("entries").and_then(Value::as_array);
        // Empty *playlist response*, not an unrelated or malformed JSON
        // object, a filtered list, or a partial response with yt-dlp errors.
        let empty = r.errors.is_empty() && entries.is_some_and(Vec::is_empty);
        let candidates = entries
            .into_iter()
            .flatten()
            .filter_map(|e| {
                let url = str_of(e, &["url", "webpage_url"]);
                (!url.is_empty()).then(|| {
                    (
                        url,
                        str_of(e, &["title"]),
                        str_of(e, &["uploader", "channel"]),
                        e.get("duration").and_then(Value::as_f64),
                    )
                })
            })
            .collect();
        Ok(CatalogSearch::new(candidates, empty))
    }

    /// Только название, автор, длительность — даже у защищённого (DRM) трека, который не скачать.
    fn music_meta(&mut self, url: &str) -> R<Value> {
        let args = vec![
            "-j".to_string(),
            "--no-playlist".to_string(),
            "--skip-download".to_string(),
            "--ignore-no-formats-error".to_string(),
            "--".to_string(),
            url.to_string(),
        ];
        let r = self.ytdlp(&args, Some(url), |_, _| {})?;
        super::parse_json(&r.stdout)
    }

    /// Сведения о треке (`yt-dlp -j`), только звук. Есть вход в YouTube / SoundCloud (и он включён) —
    /// сначала с куками аккаунта: Premium / Go+ дают AAC 256. Не вышло — как обычно, без входа.
    fn music_info(&mut self, url: &str) -> R<Value> {
        if let Some((key, file)) = crate::accounts::for_url(&self.s, url) {
            let mut args = vec![
                "-j".to_string(),
                "--no-playlist".to_string(),
                "-f".to_string(),
                account_format(key).to_string(),
                "--cookies".to_string(),
                file.to_string_lossy().into_owned(),
            ];
            // mweb-клиент YouTube — одинаково с куками и без (см. yt_extractor_args).
            args.extend(yt_extractor_args(&self.s, url));
            args.push("--".to_string());
            args.push(url.to_string());
            let err = match self.ytdlp(&args, Some(url), |_, _| {}) {
                Ok(r) if r.ok => match super::parse_json(&r.stdout) {
                    Ok(mut v) => {
                        v["_vgd_account"] = json!(key);
                        return Ok(v);
                    }
                    Err(DlError::Failed(m)) => m,
                    Err(c) => return Err(c),
                },
                Ok(r) => r.errors.last().cloned().unwrap_or_else(|| {
                    tr("yt-dlp завершился с ошибкой", "yt-dlp exited with an error").into()
                }),
                Err(DlError::Failed(m)) if is_network_error(&m) => return fail(m),
                Err(DlError::Failed(m)) => m,
                Err(c) => return Err(c),
            };
            self.log(tr_format!(
                "С вашим аккаунтом не открылось ({}) — пробую без входа.",
                "couldn't access with your account ({}) — trying without signing in.",
                first_line(&err)
            ));
        }
        let mut args = vec![
            "-j".to_string(),
            "--no-playlist".to_string(),
            "-f".to_string(),
            "bestaudio/best".to_string(),
        ];
        // json_with_login_retry дописывает куки и «-- url» после этих аргументов.
        args.extend(yt_extractor_args(&self.s, url));
        self.json_with_login_retry(&args, url)
    }

    /// Скачать звук по сведениям, вписав правильные теги и обложку.
    /// `keep_original` — не перекодировать в формат настройки даже для lossless
    /// источника (фоллбэк Bandcamp: качается оригинальный поток, а не транскод).
    fn music_download(
        &mut self,
        mut info: Value,
        t: &Track,
        _num: usize,
        dir: &Path,
        prefix: Option<&str>,
        keep_original: bool,
    ) -> R<PathBuf> {
        // Сведения взяты от аккаунта пользователя — и качаем с его куками (и тем же выбором формата).
        let account = info
            .as_object_mut()
            .and_then(|o| o.remove("_vgd_account"))
            .and_then(|v| v.as_str().map(String::from))
            .and_then(|k| crate::accounts::cookies_file(&k).map(|f| (k, f)));
        if let Some((key, _)) = &account {
            if let Some(q) = account_quality(key, &info) {
                self.log(format!("«{}»: {q}", t.display()));
            }
        }
        // Имя файла: «01 - Исполнитель - Название» (в плейлисте) или «Исполнитель - Название».
        let name = track_stem(t, prefix);
        if !t.title.is_empty() {
            info["title"] = json!(t.title);
            info["track"] = json!(t.title);
        }
        if !t.artist.is_empty() {
            info["artist"] = json!(t.artist);
            info["artists"] = json!(t.artist.split(", ").collect::<Vec<_>>());
            info["creator"] = json!(t.artist);
        }
        if !t.album.is_empty() {
            info["album"] = json!(t.album);
        }
        // Yt-dlp keeps its native thumbnail fallback. Catalog art and lyrics are
        // resolved once, only after this file wins the source tournament.
        let root = music::music_root(&self.s);
        let parts = root.join(".parts");
        crate::appinfo::hidden_dir(&parts);
        let json_path = parts.join(format!("music-{}.json", rand_u64()));
        std::fs::write(&json_path, serde_json::to_vec(&info).unwrap_or_default()).map_err(|e| {
            DlError::Failed(tr_format!("временный файл: {e}", "temporary file: {e}"))
        })?;
        let mut args: Vec<String> = vec![
            "--load-info-json".into(), json_path.to_string_lossy().into_owned(),
            "-f".into(), account.as_ref().map(|(k, _)| account_format(k)).unwrap_or("bestaudio/best").into(), "-x".into(),
            "-P".into(), format!("home:{}", dir.display()),
            "-P".into(), format!("temp:{}", parts.display()),
            "-o".into(), format!("{}.%(ext)s", name.replace('%', "%%")),
            "--windows-filenames".into(), "--force-overwrites".into(),
            "--retries".into(), "15".into(), "--fragment-retries".into(), "30".into(),
            "--retry-sleep".into(), "http:exp=1:20".into(), "--retry-sleep".into(), "fragment:exp=1:20".into(),
            "--embed-metadata".into(), "--embed-thumbnail".into(), "--convert-thumbnails".into(), "jpg".into(),
            // Кадр из видео 16:9 → квадрат по центру, как обложка альбома.
            "--ppa".into(), r#"ThumbnailsConvertor+ffmpeg_o:-vf "crop=min(iw\,ih):min(iw\,ih)""#.into(),
            "--newline".into(), "--progress".into(),
            "--progress-template".into(),
            "download:VGDP|%(progress.status)s|%(progress.downloaded_bytes)s|%(progress.total_bytes)s|%(progress.total_bytes_estimate)s|%(progress.speed)s|%(progress.eta)s|none|%(info.format_note)s|%(info.format_id)s".into(),
            "--print".into(), "after_move:VGDF|%(filepath)s".into(),
        ];
        if keep_original {
            // Оригинальный поток без перекодирования (фоллбэк Bandcamp).
        } else {
            match self.audio_format().as_str() {
                "mp3" => args
                    .extend(["--audio-format", "mp3", "--audio-quality", "320K"].map(String::from)),
                "m4a" => {
                    args.extend(["--audio-format", "m4a", "--audio-quality", "0"].map(String::from))
                }
                "opus" => args.extend(["--audio-format", "opus"].map(String::from)),
                "flac" if crate::media::info_has_lossless_audio(&info) => {
                    // Настоящий lossless можно привести к FLAC; yt-dlp не перекодирует уже готовый FLAC зря.
                    args.extend(["--audio-format", "flac"].map(String::from));
                }
                "flac" => {
                    // Как в режиме best: оставить исходный opus/aac/mp3, только вшить метаданные и обложку.
                    self.log(format!(
                        "«{}»: источник lossy — сохраняю исходный формат без апконверта в FLAC.",
                        t.display()
                    ));
                }
                _ => {} // как есть: лучший звук без перекодирования (opus / m4a)
            }
        }
        if let Some((_, f)) = &account {
            args.extend(["--cookies".to_string(), f.to_string_lossy().into_owned()]);
        } else if self.use_cookies {
            args.extend(self.cookie_args());
        }
        self.p.stage = "audio".into();
        self.p.message = tr_format!("Скачиваю: {}", "downloading: {}", t.display());
        self.emit();
        let mut final_path: Option<String> = None;
        let mut finished = 0;
        let r = self.ytdlp(&args, super::media_page(&info), |me, line| {
            if let Some(rest) = line.strip_prefix("VGDF|") {
                final_path = Some(rest.trim().to_string());
            } else if let Some(rest) = line.strip_prefix("VGDP|") {
                me.on_progress_line(rest, &Value::Null, &mut finished);
            }
        });
        let _ = std::fs::remove_file(&json_path);
        let r = r?;
        if !r.ok {
            return fail(r.errors.last().cloned().unwrap_or_else(|| {
                tr("yt-dlp завершился с ошибкой", "yt-dlp exited with an error").into()
            }));
        }
        match final_path {
            Some(p) if Path::new(&p).exists() => {
                self.log(tr_format!("Трек: {}", "track: {}", p));
                let path = PathBuf::from(p);
                Ok(path)
            }
            _ => fail(
                r.errors
                    .last()
                    .cloned()
                    .unwrap_or_else(|| tr("файл не появился", "output file missing").into()),
            ),
        }
    }

    // ---------- бенчмарк (`vgd bench`, bench.rs): принудительно один источник ----------

    /// Эталон звука для бенчмарка с подписью шага каскада: превью самого сервиса
    /// (Spotify/Bandcamp/…) → каталоги Deezer → iTunes → ленивый нативный поток.
    /// Та же семантика, что `build_reference_frames`, только с `ref_source` для отчёта.
    pub(crate) fn bench_build_reference(
        &self,
        want: &Track,
    ) -> (Option<crate::fingerprint::ReferenceFrames>, &'static str) {
        if let Some(u) = music::own_preview_url(want) {
            if let Some(f) = crate::fingerprint::frames_of_preview_url(&u) {
                let label = if want.key.starts_with("bandcamp:") {
                    "bandcamp_preview"
                } else {
                    "spotify_preview"
                };
                return (Some(f), label);
            }
        }
        if let Some(u) = music::deezer_preview(want) {
            if let Some(f) = crate::fingerprint::frames_of_preview_url(&u) {
                return (Some(f), "deezer");
            }
        }
        if let Some(u) = music::itunes_preview(want) {
            if let Some(f) = crate::fingerprint::frames_of_preview_url(&u) {
                return (Some(f), "itunes");
            }
        }
        if let Some(f) = self.native_reference_frames(want) {
            let vk = want.key.starts_with("vk:") || want.key.starts_with("vkname:");
            return (Some(f), if vk { "native_vk" } else { "native" });
        }
        (None, "none")
    }

    /// Одна попытка одного источника в бенчмарке — мимо каскадного раннего выхода:
    /// yt-dlp-источники повторяют ветку каскада (поиск/info отдельно от скачивания),
    /// прямые зовут штатные `music_*_track` (граница поиск/скачивание — поллингом
    /// каталога, см. `bench_direct`). Антифейк и сверку по звуку делает раннер
    /// бенчмарка одинаково для всех источников уже после возврата.
    pub(crate) fn bench_try_source(
        &mut self,
        want: &Track,
        source: &str,
        dir: &Path,
        num: usize,
        phases: &mut crate::bench::PhaseTimings,
        reference: &mut crate::fingerprint::ReferenceCache,
        ledger_dir: &Path,
        telegram_evidence: &mut crate::bench::TelegramBenchEvidence,
    ) -> Result<crate::bench::BenchAttempt, String> {
        let _ = std::fs::create_dir_all(dir);
        match source {
            "vk" | "yandex" | "ytmusic" | "soundcloud" | "audius" | "youtube" => {
                self.bench_ytdlp_source(want, source, dir, num, phases)
            }
            "deezer" => self.bench_direct(dir, phases, |me| {
                me.music_deezer_track(want, dir, None, None, false)
                    .map_err(bench_dl_string)
            }),
            "hires" => self.bench_direct(dir, phases, |me| {
                me.music_hires_track(want, dir, None, &mut std::collections::HashSet::new())
                    .map_err(bench_dl_string)
            }),
            "netease" => self.bench_direct(dir, phases, |me| {
                me.music_netease_track(want, dir, None)
                    .map_err(bench_dl_string)
            }),
            "zvuk" => self.bench_direct(dir, phases, |me| {
                me.music_zvuk_track(want, dir, None)
                    .map_err(bench_dl_string)
            }),
            "khinsider" => self.bench_direct(dir, phases, |me| {
                me.music_khinsider_track(want, num, dir, None, None)
                    .map_err(bench_dl_string)
            }),
            "ia" => self.bench_direct(dir, phases, |me| {
                me.music_ia_track(want, num, dir, None, 10, None)
                    .map_err(bench_dl_string)
            }),
            "bandcamp" => self.bench_direct(dir, phases, |me| {
                let mut bc = me.bandcamp_route();
                me.music_bandcamp_track(want, num, dir, None, None, &mut bc)
                    .map_err(bench_dl_string)
            }),
            "hitmoz" => self.bench_direct(dir, phases, |me| {
                me.music_hitmoz_track(want, num, dir, None)
                    .map_err(bench_dl_string)
            }),
            "telegram" => {
                let _step =
                    super::MusicStep::new(&self.cancel, std::time::Duration::from_secs(240));
                let ledger = TrackLedger::open_in(ledger_dir, want);
                self.bench_direct(dir, phases, |me| {
                    me.music_telegram_track(
                        want,
                        num,
                        dir,
                        None,
                        &ledger,
                        reference,
                        false,
                        Some(telegram_evidence),
                    )
                    .map_err(bench_dl_string)
                })
            }
            #[cfg(feature = "p2p")]
            "soulseek" | "trackers" => {
                let query = crate::p2p::SearchQuery {
                    artist: want
                        .artist
                        .split(',')
                        .next()
                        .unwrap_or("")
                        .trim()
                        .to_string(),
                    title: want.title.clone(),
                    album: (!want.album.is_empty()).then(|| want.album.clone()),
                    duration: want.duration.map(std::time::Duration::from_secs_f64),
                    limit: 4,
                };
                // У бенчмарка нет карточки очереди, которая владела бы кэшем.
                let owner = format!("bench:p2p:{}:{num}:{source}:{}", std::process::id(), rand_u64());
                let result = self.bench_direct(dir, phases, |me| {
                    me.music_p2p_track(&query, want, dir, None, source, Some(&owner))
                        .map_err(bench_dl_string)
                });
                crate::p2p::cleanup_owner_async(owner);
                result
            }
            #[cfg(not(feature = "p2p"))]
            "soulseek" | "trackers" => {
                Err(tr("P2P нет в этой сборке", "P2P unavailable in this build").into())
            }
            other => Err(tr_format!(
                "неизвестный источник «{other}»",
                "unknown source «{other}»"
            )),
        }
    }

    /// Прямой источник одним вызовом: поиск+скачивание внутри `music_*_track` не
    /// разделяются снаружи, поэтому поллинг-поток смотрит каталог попытки — первый
    /// непустой файл ≈ конец поиска, остальное — скачивание (внутри него у ia/
    /// khinsider/bandcamp остаются ремукс и теги, у P2P — ffmpeg-поток).
    fn bench_direct<F>(
        &mut self,
        dir: &Path,
        phases: &mut crate::bench::PhaseTimings,
        call: F,
    ) -> Result<crate::bench::BenchAttempt, String>
    where
        F: FnOnce(&mut Self) -> Result<Got, String>,
    {
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::{Arc, Mutex};
        let done = Arc::new(AtomicBool::new(false));
        let first_seen: Arc<Mutex<Option<std::time::Instant>>> = Arc::new(Mutex::new(None));
        let started = std::time::Instant::now();
        let poll = {
            let done = Arc::clone(&done);
            let first_seen = Arc::clone(&first_seen);
            let dir = dir.to_path_buf();
            std::thread::spawn(move || {
                while !done.load(Ordering::SeqCst) {
                    if bench_dir_has_file(&dir, 2) {
                        *first_seen.lock().unwrap_or_else(|e| e.into_inner()) =
                            Some(std::time::Instant::now());
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
            })
        };
        let result = call(self);
        done.store(true, Ordering::SeqCst);
        let _ = poll.join();
        let total = started.elapsed();
        let search = match *first_seen.lock().unwrap_or_else(|e| e.into_inner()) {
            Some(t) => t.duration_since(started),
            None => total,
        };
        phases.add_search(search);
        phases.download_ms += total.as_millis().saturating_sub(search.as_millis()) as u64;
        result.map(|g| crate::bench::BenchAttempt {
            path: g.path,
            from: g.from,
            url: g.url,
        })
    }

    /// yt-dlp-источник в бенчмарке: повтор ветки каскада `music_track`, но с фазами:
    /// поиск+info → `t_search`, скачивание → `t_download`, ремукс flac-mp4 (Яндекс) →
    /// `t_remux_encode`. Берётся первый кандидат, который скачался; его и судит раннер.
    fn bench_ytdlp_source(
        &mut self,
        want: &Track,
        kind: &str,
        dir: &Path,
        num: usize,
        phases: &mut crate::bench::PhaseTimings,
    ) -> Result<crate::bench::BenchAttempt, String> {
        let label = crate::i18n::music_source_label(kind);
        let artist1 = want
            .artist
            .split(',')
            .next()
            .unwrap_or("")
            .trim()
            .to_string();
        let base = format!("{artist1} {}", want.title).trim().to_string();
        let mut queries: Vec<String> = Vec::new();
        if kind == "ytmusic" {
            if let Some(isrc) = &want.isrc {
                queries.push(format!("\"{isrc}\""));
            }
        }
        queries.push(base);
        if !artist1.is_empty() && kind != "soundcloud" && kind != "audius" {
            queries.push(format!("\"{artist1}\" {}", want.title));
        }
        let mut last_err = tr("ничего похожего не нашлось", "no match found").to_string();
        for q in &queries {
            self.p.message =
                tr_format!("Ищу: {label} — {}", "searching {label}: {}", want.display());
            self.emit();
            let t0 = std::time::Instant::now();
            let cands = match self.music_search(kind, q) {
                Ok(search) => search.candidates,
                Err(e) => {
                    phases.add_search(t0.elapsed());
                    last_err = bench_dl_string(e);
                    continue;
                }
            };
            phases.add_search(t0.elapsed());
            for (url, title, uploader, dur) in cands.into_iter().take(4) {
                if !title.is_empty()
                    && !music::matches(want, &title, &uploader, dur)
                    && !music::matches(want, &format!("{} {}", want.artist, title), &uploader, dur)
                {
                    continue;
                }
                // Яндекс: кандидат — только id, прямую ссылку и кодек проверяем до трафика.
                let url = match url.strip_prefix("yandexid:") {
                    Some(id) => {
                        if !yandex_candidate_ok(want, &title, &uploader, dur) {
                            continue;
                        }
                        let t0 = std::time::Instant::now();
                        let resolved = crate::yandex_acc::file_url(id, self.lossless_now());
                        phases.add_search(t0.elapsed());
                        match resolved {
                            Ok((u, codec)) => {
                                if !yandex_codec_ok(&self.audio_format(), &codec) {
                                    last_err = tr_format!(
                                        "Яндекс отдал {codec}, а нужен lossless",
                                        "Yandex returned {codec}, need lossless"
                                    );
                                    continue;
                                }
                                u
                            }
                            Err(e) => {
                                last_err = e;
                                continue;
                            }
                        }
                    }
                    None => url,
                };
                let t0 = std::time::Instant::now();
                let info = match self.music_info(&url) {
                    Ok(i) => i,
                    Err(e) => {
                        phases.add_search(t0.elapsed());
                        last_err = bench_dl_string(e);
                        continue;
                    }
                };
                phases.add_search(t0.elapsed());
                let ct = str_of(&info, &["track", "title"]);
                let ca = str_of(&info, &["artist", "creator", "uploader", "channel"]);
                let cd = info.get("duration").and_then(Value::as_f64);
                if !matches!(kind, "audius" | "vk" | "yandex")
                    && !music::matches(want, &ct, &ca, cd)
                {
                    continue;
                }
                if kind == "yandex" {
                    if let (Some(a), Some(b)) = (want.duration, cd) {
                        if (a - b).abs() > 4.0 {
                            last_err = tr(
                                "на Яндексе длительность файла не совпала",
                                "Yandex file duration mismatch",
                            )
                            .into();
                            continue;
                        }
                    }
                }
                let page = str_of(&info, &["webpage_url", "original_url"]).if_empty_else(&url);
                let t0 = std::time::Instant::now();
                match self.music_download(info, want, num, dir, None, false) {
                    Ok(p) => {
                        phases.add_download(t0.elapsed());
                        let p = if kind == "yandex" {
                            let t0 = std::time::Instant::now();
                            let p = self.flac_mp4_remux(&p).map_err(bench_dl_string)?;
                            phases.remux_ms += t0.elapsed().as_millis() as u64;
                            p
                        } else {
                            p
                        };
                        return Ok(crate::bench::BenchAttempt {
                            path: p,
                            from: label.to_string(),
                            url: page,
                        });
                    }
                    Err(e) => {
                        phases.add_download(t0.elapsed());
                        last_err = bench_dl_string(e);
                    }
                }
            }
        }
        Err(last_err)
    }

    // ---------- турнир Hi-Res (пресет «hi-res», CONTRACT.md 2.2) ----------

    /// Двухфазный турнир 24-bit: источники опрашиваются по порядку вероятности
    /// Hi-Res, каждый скачанный кандидат верифицируется (анти-фейк, сверка по
    /// звуку, реальная разрядность и спектр). Побеждает лучший ранг; ранний выход —
    /// найден честный 24-bit при >= 88,2 кГц (ранг 4). Временные кандидаты
    /// удаляются, остаётся только победитель.
    fn run_hires_tournament(
        &mut self,
        t: &Track,
        want: &mut Track,
        num: usize,
        dir: &Path,
        name: Option<&str>,
        dead_hosts: &mut std::collections::HashSet<String>,
        ledger: &TrackLedger,
        bc: &mut BandcampRoute,
    ) -> R<Got> {
        let mut sample = if self.fingerprint_on() {
            crate::fingerprint::ReferenceCache::new()
        } else {
            crate::fingerprint::ReferenceCache::disabled()
        };
        // Регион трека двигает порядок турнира так же, как «высокого»
        // (турнир всегда lossless); «оригинал без цензуры» — Soulseek и
        // трекеры выше Яндекс/Звук и для кириллицы.
        let region = crate::music::detect_track_region(&want.artist, &want.title);
        let uncensored = self.prefer_uncensored_on();
        let mut hires_order = hires_order(&self.s);
        exclude_netease_for_audio_format(&mut hires_order, &self.audio_format());
        let mut order = high_order_region(hires_order, region, uncensored, true);
        if region == music::TrackRegion::Global {
            prioritize_global_lossless_sources(&mut order);
        }
        #[cfg(test)]
        let fixture = self.music_fixture.clone();
        #[cfg(test)]
        let use_catalog = fixture.is_none();
        #[cfg(not(test))]
        let use_catalog = true;
        if use_catalog {
            // После региональной перестановки: подтверждённый коллекцией купленный
            // трек/альбом поднимает bandcamp на 0, остальной порядок турнира цел.
            self.bandcamp_load(bc);
            {
                let active = self.bandcamp_active();
                let mut fetch = |url: &str, timeout: u64| {
                    crate::bandcamp_dl::fetch_tralbum_fast(url, active, timeout, &|m| self.log(m))
                };
                bc.promote(
                    &mut order,
                    MusicPreset::HiRes,
                    self.s.custom_source_priority,
                    true,
                    want,
                    &mut fetch,
                );
            }
            if region != music::TrackRegion::Global {
                move_after(&mut order, "hires", "telegram");
            }
        }
        #[cfg(test)]
        if let Some(mock) = &fixture {
            (mock.start)()?;
            order = vec!["mock-a", "mock-b", "mock-c", "mock-d", "mock-e", "mock-f"];
        }
        let winner = self.rank_hires_sources(want, dir, order, ledger, |dl, kind, stage| {
            #[cfg(test)]
            if let Some(mock) = &fixture { return (mock.fetch)(kind, stage); }
            dl.try_hires_source(kind, want, num, stage, name, &mut sample, dead_hosts, ledger, bc)
        })?;
        if let Some(got) = winner {
            return Ok(got);
        }
        #[cfg(test)]
        if let Some(mock) = &fixture { return (mock.fallback)(dir); }
        let order = lossy_order_for(&self.s, region);
        self.run_cascade(t, want, num, dir, name, &order, false, &mut sample, dead_hosts, ledger, bc)
    }

    /// None authorizes the native lossy cascade only after all permitted sources failed.
    fn rank_hires_sources(
        &mut self,
        want: &Track,
        dir: &Path,
        order: Vec<&'static str>,
        ledger: &TrackLedger,
        mut fetch: impl FnMut(&mut Self, &'static str, &Path) -> R<(Got, crate::media::AudioQuality)>,
    ) -> R<Option<Got>> {
        let mut best: Option<(u8, Got, String)> = None;
        // Все кандидаты турнира — под RAII-guard: любой ранний выход (отмена, ошибка
        // сети, паника) убирает скачанное и не оставляет полугигабайтный мусор.
        let mut tmps = TmpFiles::default();
        if let Err(e) = std::fs::create_dir_all(dir) {
            return fail(tr_format!(
                "не удалось создать папку загрузки: {e}",
                "couldn't create download directory: {e}"
            ));
        }
        let drop_candidate = |g: &Got| {
            let _ = std::fs::remove_file(&g.path);
            let _ = std::fs::remove_file(g.path.with_extension("lrc"));
        };
        let mut telegram_failure = None;
        for kind in order {
            if !self.source_allowed(kind) { continue; }
            self.check_cancel()?;
            if best.as_ref().is_some_and(|(r, _, _)| *r >= 4) {
                break; // ранний выход: честный 24-bit/96 уже есть и верифицирован
            }
            let label = crate::i18n::music_source_label(kind);
            // За время предыдущих шагов другой трек мог открыть breaker пула.
            if kind == "hires" && crate::pool_breaker::is_open("hires") {
                self.cascade(
                    kind,
                    "skipped",
                    tr("шлюзы Hi-Res на кулдауне", "Hi-Res gateways are on cooldown"),
                );
                continue;
            }
            if self.ledger_skips(ledger, kind, true, best.as_ref().map(|(rank, _, _)| *rank)) {
                continue;
            }
            self.p.message = tr_format!(
                "Турнир Hi-Res, {label}: {}",
                "Hi-Res shootout, {label}: {}",
                want.display()
            );
            self.emit();
            let stage_dir = match create_hires_stage_dir(dir, kind) {
                Ok(path) => path,
                Err(e) => {
                self.log(tr_format!("не удалось создать временную папку турнира: {e}", "couldn't create shootout staging directory: {e}"));
                self.cascade(kind, "failed", first_line(&e.to_string()));
                continue;
                }
            };
            tmps.track_dir(&stage_dir);
            let fetched = fetch(self, kind, &stage_dir);
            if fetched.is_err() && std::fs::remove_dir(&stage_dir).is_ok() { tmps.dirs.pop(); }
            match fetched {
                Ok((g, q)) => {
                    if !owned_pair(&stage_dir, &g.path) { return Err(io_failure(conflict())); }
                    tmps.track(&g.path);
                    self.check_cancel()?;
                    let label = if kind == "telegram" { &g.from } else { label };
                    let rank = crate::media::hires_rank(&q);
                    ledger.record_quality(kind, rank);
                    let text = crate::media::hires_quality_text(&q);
                    let beaten = best.as_ref().is_some_and(|(r, _, _)| *r >= rank);
                    if beaten {
                        let keep = best.as_ref().map(|(r, _, _)| *r).unwrap_or(0);
                        self.log(tr_format!("«{}»: {label} — {text} (ранг {rank}), но уже есть кандидат ранга {keep} — удаляю.", "«{}»: {label} — {text} (rank {rank}), already have rank {keep} — deleting this copy.",
                            want.display()
                        ));
                        self.cascade(
                            kind,
                            "failed",
                            tr_format!("качество ниже: {text}", "lower quality: {text}"),
                        );
                        drop_candidate(&g);
                        tmps.release(&g.path);
                        if std::fs::remove_dir(&stage_dir).is_ok() { tmps.dirs.pop(); }
                        continue;
                    }
                    if let Some((_, old, _)) = best.take() {
                        drop_candidate(&old);
                        tmps.release(&old.path);
                    }
                    self.log(tr_format!(
                        "«{}»: {label} — {text} (ранг {rank}) — лучший кандидат пока.",
                        "«{}»: {label} — {text} (rank {rank}) — best candidate so far.",
                        want.display()
                    ));
                    self.cascade(
                        kind,
                        "ok",
                        tr_format!("кандидат: {text}", "candidate: {text}"),
                    );
                    best = Some((rank, g, text));
                }
                Err(e @ (DlError::Deferred { .. } | DlError::ReviewRequired)) => {
                    self.cascade(kind, "deferred", e.to_string());
                    if best.is_some() { break; }
                    return Err(e);
                }
                Err(DlError::Cancelled(m)) => {
                    if let Some((_, old, _)) = best.take() {
                        drop_candidate(&old);
                        tmps.release(&old.path);
                    }
                    return Err(DlError::Cancelled(m));
                }
                Err(DlError::Failed(m)) => {
                    if is_network_error(&m) && !self.net_source_down(kind, label, &m) {
                        if let Some((_, old, _)) = best.take() {
                            drop_candidate(&old);
                            tmps.release(&old.path);
                        }
                        return fail(m);
                    }
                    if kind == "telegram" {
                        telegram_failure = Some(first_line(&m).to_owned());
                    }
                    self.log(format!("{label}: {}", first_line(&m)));
                    self.cascade(kind, "failed", first_line(&m));
                }
            }
        }
        self.check_cancel()?;
        match best {
            Some((_, mut g, text)) => {
                match promote_hires_winner(&g.path, dir) {
                    Ok((path, sidecar_warning)) => {
                        tmps.release(&g.path);
                        g.path = path;
                        if let Some(warning) = sidecar_warning {
                            self.log(warning);
                        }
                    }
                    Err(e) => {
                        return fail(tr_format!("не удалось сохранить победителя турнира: {e}", "couldn't promote shootout winner: {e}"));
                    }
                }
                self.log(tr_format!(
                    "«{}» — победил в турнире Hi-Res: {} ({text}).",
                    "«{}» — Hi-Res shootout winner: {} ({text}).",
                    want.display(),
                    g.from
                ));
                Ok(Some(g))
            }
            // Турнир строгий: lossy не участвует. Только если пользователь сам
            // переключил «лучший lossy» — забираем нативный lossy без апконверта.
            None => match self.no_flac_action() {
                NoFlacAction::Skip => {
                    let msg = tr("честный FLAC не найден", "no genuine FLAC found");
                    fail(match telegram_failure {
                        Some(reason) => format!("{msg} — {reason}"),
                        None => msg.to_owned(),
                    })
                }
                NoFlacAction::BestLossy => {
                    self.log(
                        tr("Турнир Hi-Res не нашёл честный FLAC — беру лучший lossy без апконверта.", "Hi-Res shootout found no genuine FLAC — using best lossy with no upconversion."),
                    );
                    Ok(None)
                }
            },
        }
    }

    /// Одна попытка источника турнира: поиск + скачивание + проверки. Для Яндекса
    /// берутся только FLAC-кандидаты (кодек проверяется до скачивания); Soulseek
    /// в турнире собирает до 20 кандидатов.
    fn try_hires_source(
        &mut self,
        kind: &'static str,
        want: &Track,
        num: usize,
        dir: &Path,
        name: Option<&str>,
        sample: &mut crate::fingerprint::ReferenceCache,
        dead_hosts: &mut std::collections::HashSet<String>,
        ledger: &TrackLedger,
        bc: &mut BandcampRoute,
    ) -> R<(Got, crate::media::AudioQuality)> {
        let _step = super::MusicStep::new(&self.cancel, std::time::Duration::from_secs(240));
        let label = crate::i18n::music_source_label(kind);
        let spectrum = SourceSpectrum {
            ledger,
            kind,
            tournament: true,
        };
        let _ = std::fs::create_dir_all(dir);
        let g = match kind {
            // Яндекс: кандидаты с кодеком FLAC — остальные не турнирные.
            "yandex" => {
                let base = format!(
                    "{} {}",
                    want.artist.split(',').next().unwrap_or("").trim(),
                    want.title
                )
                .trim()
                .to_string();
                let search = self.music_search(kind, &base)?;
                let mut catalog = CatalogChecks::default();
                catalog.observe(search.reply);
                spectrum.finish_catalog(catalog, self);
                let mut last =
                    String::from(tr("на Яндексе FLAC не нашёлся", "FLAC not found on Yandex"));
                for (url, title, uploader, dur) in search.candidates.into_iter().take(4) {
                    self.check_cancel()?;
                    if super::music_step_remaining().is_some_and(|left| left.is_zero()) {
                        break;
                    }
                    let Some(id) = url.strip_prefix("yandexid:") else {
                        continue;
                    };
                    if !yandex_candidate_ok(want, &title, &uploader, dur) {
                        continue;
                    }
                    let (u, codec) =
                        crate::yandex_acc::file_url(id, true).map_err(DlError::Failed)?;
                    if !yandex_codec_ok("flac", &codec) {
                        continue; // mp3/aac — lossless у трека нет на Яндексе
                    }
                    let info = self.music_info(&u)?;
                    let p = self.music_download(info, want, num, dir, name, false)?;
                    let p = self.flac_mp4_remux(&p)?;
                    let g = Got {
                        path: p,
                        from: label.into(),
                        url: u,
                    };
                    match self.verify_hires_candidate(g, want, spectrum, sample, false) {
                        Ok(verified) => return Ok(verified),
                        Err(DlError::Failed(reason)) => last = reason,
                        Err(e) => return Err(e),
                    }
                }
                return fail(last);
            }
            // P2P: один вызов движка; Soulseek — широкое окно и до 20 кандидатов.
            #[cfg(feature = "p2p")]
            "soulseek" | "trackers" => {
                let query = crate::p2p::SearchQuery {
                    artist: want
                        .artist
                        .split(',')
                        .next()
                        .unwrap_or("")
                        .trim()
                        .to_string(),
                    title: want.title.clone(),
                    album: (!want.album.is_empty()).then(|| want.album.clone()),
                    duration: want.duration.map(std::time::Duration::from_secs_f64),
                    limit: if kind == "soulseek" { 20 } else { 4 },
                };
                self.music_p2p_track(&query, want, dir, name, kind, None)?
            }
            #[cfg(not(feature = "p2p"))]
            "soulseek" | "trackers" => {
                return fail(tr("P2P нет в этой сборке", "P2P unavailable in this build"));
            }
            // Прямые FLAC-источники: поиск и скачивание внутри своих функций.
            "deezer" => self.music_deezer_track(want, dir, name, Some(spectrum), false)?,
            "hires" => self.music_hires_track(want, dir, name, dead_hosts)?,
            "netease" => self.music_netease_track(want, dir, name)?,
            "zvuk" => self.music_zvuk_track(want, dir, name)?,
            "bandcamp" => self.music_bandcamp_track(want, num, dir, name, Some(spectrum), bc)?,
            "telegram" => {
                let got = self.music_telegram_track(
                    want, num, dir, name, ledger, sample, true, None,
                )?;
                let Some(quality) = hires_quality(&got.path) else {
                    let _ = std::fs::remove_file(&got.path);
                    return fail(tr("файл не читается", "audio file is unreadable"));
                };
                return Ok((got, quality));
            }
            "ia" => self.music_ia_track(want, num, dir, name, 25, Some(spectrum))?,
            "khinsider" => self.music_khinsider_track(want, num, dir, name, Some(spectrum))?,
            other => {
                return fail(tr_format!(
                    "неизвестный источник турнира «{other}»",
                    "unknown shootout source «{other}»"
                ));
            }
        };
        let spectrum_checked = matches!(kind, "deezer" | "bandcamp" | "ia" | "khinsider");
        self.verify_hires_candidate(g, want, spectrum, sample, spectrum_checked)
    }

    fn verify_hires_candidate(
        &mut self,
        g: Got,
        want: &Track,
        spectrum: SourceSpectrum<'_>,
        sample: &mut crate::fingerprint::ReferenceCache,
        spectrum_checked: bool,
    ) -> R<(Got, crate::media::AudioQuality)> {
        self.check_cancel()?;
        if !spectrum_checked && !spectrum.accept(self, want, &g) {
            return fail(spectrum_rejected());
        }
        let label = crate::i18n::music_source_label(spectrum.kind);
        self.sample_check(sample, want, &g.path, label)
            .map_err(DlError::Failed)?;
        let Some(quality) = hires_quality(&g.path) else {
            self.log(tr_format!(
                "«{}»: {label} — файл не удалось прочитать как аудио, удаляю.",
                "«{}»: {label} — audio file is unreadable, deleting it.",
                want.display()
            ));
            let _ = std::fs::remove_file(&g.path);
            let _ = std::fs::remove_file(g.path.with_extension("lrc"));
            return fail(tr("файл не читается", "audio file is unreadable"));
        };
        Ok((g, quality))
    }
}

fn spectrum_rejected() -> &'static str {
    tr("поиск не удался", "search failed")
}

#[derive(Debug, PartialEq, Eq)]
enum TournamentAudioVerdict {
    NotChecked,
    Genuine,
    Fake,
    Unreadable(String),
}

impl TournamentAudioVerdict {
    fn accepted(&self, reject_unreadable: bool) -> bool {
        match self {
            Self::NotChecked | Self::Genuine => true,
            Self::Fake => false,
            Self::Unreadable(_) => !reject_unreadable,
        }
    }
}

fn classify_tournament_audio(result: Result<bool, String>) -> TournamentAudioVerdict {
    match result {
        Ok(true) => TournamentAudioVerdict::Genuine,
        Ok(false) => TournamentAudioVerdict::Fake,
        Err(cause) => TournamentAudioVerdict::Unreadable(cause),
    }
}

#[cfg(feature = "p2p")]
fn telegram_deferred(seconds: u32) -> DlError {
    DlError::Deferred { retry_after: (seconds > 0).then_some(seconds) }
}

#[cfg(feature = "p2p")]
fn telegram_transport_dl_error(error: crate::telegram_dl::transport::TelegramTransportError) -> DlError {
    use crate::telegram_dl::transport::TelegramTransportError;
    match error {
        TelegramTransportError::Cancelled => DlError::Cancelled(String::new()),
        TelegramTransportError::ReviewRequired => DlError::ReviewRequired,
        TelegramTransportError::FloodWait { seconds } => telegram_deferred(seconds),
        other => DlError::Failed(other.to_string()),
    }
}

fn bench_dl_string(e: DlError) -> String {
    match e {
        DlError::Failed(m) | DlError::Cancelled(m) => m,
        e @ (DlError::Deferred { .. } | DlError::ReviewRequired) => e.to_string(),
    }
}

/// Есть ли в каталоге (рекурсивно до глубины `depth`) непустой файл.
fn bench_dir_has_file(dir: &Path, depth: u32) -> bool {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return false;
    };
    for entry in rd.flatten() {
        let path = entry.path();
        if path.is_file() && entry.metadata().map(|m| m.len()).unwrap_or(0) > 0 {
            return true;
        }
        if depth > 0 && path.is_dir() && bench_dir_has_file(&path, depth - 1) {
            return true;
        }
    }
    false
}

/// Выбор формата с аккаунтом: у YouTube Music Premium — AAC 256 kbps (141), иначе лучший звук.
fn account_format(key: &str) -> &'static str {
    if key == "youtube" {
        "141/bestaudio/best"
    } else {
        "bestaudio/best"
    }
}

/// Что дал аккаунт (для журнала): «YouTube Music Premium: AAC 256 kbps».
fn account_quality(key: &str, info: &Value) -> Option<String> {
    let id = str_of(info, &["format_id"]);
    let abr = info.get("abr").and_then(Value::as_f64).unwrap_or(0.0);
    match key {
        "youtube" if id == "141" => Some("YouTube Music Premium — AAC 256 kbps".into()),
        "soundcloud" if id == "download" => Some(
            tr(
                "SoundCloud — оригинальный файл автора",
                "SoundCloud — original file from the creator",
            )
            .into(),
        ),
        "soundcloud" if abr >= 250.0 => Some("SoundCloud Go+ — AAC 256 kbps".into()),
        _ => None,
    }
}

/// Legacy test adapter for the shared media arguments. Playlist indexes are
/// deliberately not converted into track numbers.
#[cfg(test)]
fn tag_ffmpeg_args(
    src: &Path,
    tmp: &Path,
    cover: Option<&Path>,
    t: &Track,
    _num: usize,
) -> Vec<String> {
    crate::media::tag_ffmpeg_args(src, tmp, cover, t)
}

/// Базовые Vorbis-теги FLAC по выводу `ffmpeg -i` (строки вида «    title  : …»).
/// Пусто/отсутствует — тега нет или он пустой.
#[cfg(test)]
fn flac_base_tags(path: &Path) -> std::collections::HashMap<String, String> {
    let out = crate::appinfo::command(crate::appinfo::tool("ffmpeg"))
        .args(["-hide_banner", "-nostdin", "-i"])
        .arg(path)
        .output();
    let text = out
        .map(|o| String::from_utf8_lossy(&o.stderr).into_owned())
        .unwrap_or_default();
    let mut m = std::collections::HashMap::new();
    for l in text.lines() {
        let Some((k, v)) = l.trim().split_once(':') else {
            continue;
        };
        let k = k.trim().to_ascii_lowercase();
        if matches!(k.as_str(), "title" | "artist") {
            m.insert(k, v.trim().to_string());
        }
    }
    m
}

/// Текст без меток времени из .lrc («[00:12.34] строка» → «строка»).
fn lrc_to_plain(lrc: &str) -> String {
    lrc.lines()
        .map(|l| {
            if l.starts_with('[') {
                l.splitn(2, ']').nth(1).unwrap_or("").trim()
            } else {
                l.trim()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

// ---------- пресеты качества (CONTRACT.md 2.1) ----------

/// Быстрые lossy-источники: yandex (as-is) → vk → hitmoz → soundcloud → youtube → ytmusic,
/// без неактивных аккаунтов (у SoundCloud, YouTube и Hitmoz поиск работает и без входа).
/// Это и весь каскад «среднего», и эшелон 3 «высокого»/фоллбэк турнира.
fn lossy_order(s: &crate::settings::Settings) -> Vec<&'static str> {
    ["yandex", "vk", "hitmoz", "soundcloud", "youtube", "ytmusic"]
        .into_iter()
        .filter(|k| {
            crate::accounts::active(s, k) || matches!(*k, "hitmoz" | "soundcloud" | "youtube")
        })
        .collect()
}

/// Кириллица сохраняет приоритет локальных каталогов; для Global Hitmoz
/// идёт после YouTube. NetEase в lossy-список не входит.
fn lossy_order_for(
    s: &crate::settings::Settings,
    region: crate::music::TrackRegion,
) -> Vec<&'static str> {
    let mut out = lossy_order(s);
    match region {
        crate::music::TrackRegion::Cyrillic => {
            move_after(&mut out, "yandex", "hitmoz");
            move_after(&mut out, "hitmoz", "vk");
        }
        crate::music::TrackRegion::Cjk => move_front(&mut out, "netease"),
        crate::music::TrackRegion::Global => move_after(&mut out, "youtube", "hitmoz"),
    }
    out
}

/// Перестановка списка каскада под регион и «оригинал без цензуры». Работает
/// поверх готового порядка (`high_order`/`hires_order`), ничего не добавляя:
/// источника, которого в списке нет (например, hitmoz у W3 ещё не в каскаде),
/// перестановки не создают. `Custom` (ручной порядок пользователя) сюда не
/// попадает. `Global` без «без цензуры» — порядок не меняется вовсе.
fn high_order_region(
    mut order: Vec<&'static str>,
    region: crate::music::TrackRegion,
    prefer_uncensored: bool,
    lossless: bool,
) -> Vec<&'static str> {
    match region {
        crate::music::TrackRegion::Cyrillic => {
            // Тяжёлые каталоги для англоязычных релизов (bandcamp, khinsider)
            // уходят в хвост: кириллицу они находят в последнюю очередь,
            // а экономные источники успевают ответить и так.
            move_tail(&mut order, "bandcamp");
            move_tail(&mut order, "khinsider"); // khinsider — последним
            if prefer_uncensored && lossless {
                // Открытые версии живут на P2P: Soulseek и трекеры — в начало
                // всего списка, выше Яндекс/Звук (в этом порядке).
                move_front(&mut order, "trackers");
                move_front(&mut order, "soulseek");
            }
        }
        crate::music::TrackRegion::Cjk => {
            // NetEase — главный источник японского/китайского каталога.
            move_front(&mut order, "netease");
            // KHInsider — почти только оригинальные саундтреки игр: после
            // Soulseek, но до трекеров/архива (если Soulseek не участвует —
            // прямо перед трекерами, без них — перед ia).
            insert_after_soulseek(&mut order, "khinsider");
        }
        crate::music::TrackRegion::Global => {}
    }
    order
}

/// Поставить `key` сразу после `after`. Если одного из них в списке нет —
/// no-op (источник ещё не добавлен в каскад, например hitmoz).
fn move_after(order: &mut Vec<&'static str>, after: &str, key: &str) {
    let Some(pos) = order.iter().position(|k| *k == key) else {
        return;
    };
    if order.iter().position(|k| *k == after).is_none() {
        return;
    }
    let item = order.remove(pos);
    // Позиция якоря могла сместиться после удаления — пересчитать.
    let Some(anchor) = order.iter().position(|k| *k == after) else {
        order.push(item);
        return;
    };
    order.insert((anchor + 1).min(order.len()), item);
}

/// Поставить `key` первым, если он есть в списке.
fn move_front(order: &mut Vec<&'static str>, key: &str) {
    if let Some(pos) = order.iter().position(|k| *k == key) {
        let item = order.remove(pos);
        order.insert(0, item);
    }
}

/// Основные lossless-источники глобального каталога. Купленный Bandcamp
/// при необходимости поднимается выше после этой перестановки.
fn prioritize_global_lossless_sources(order: &mut Vec<&'static str>) {
    move_front(order, "soulseek");
    move_front(order, "telegram");
}

/// Поставить `key` последним, если он есть в списке.
fn move_tail(order: &mut Vec<&'static str>, key: &str) {
    if let Some(pos) = order.iter().position(|k| *k == key) {
        let item = order.remove(pos);
        order.push(item);
    }
}

/// Вставить `key` (если есть) после soulseek; без него — перед trackers, ещё
/// раньше — перед ia; совсем без тяжеловесов — в конец списка.
fn insert_after_soulseek(order: &mut Vec<&'static str>, key: &str) {
    let Some(pos) = order.iter().position(|k| *k == key) else {
        return;
    };
    let item = order.remove(pos);
    let at = order
        .iter()
        .position(|k| *k == "soulseek")
        .map(|i| i + 1)
        .or_else(|| order.iter().position(|k| *k == "trackers"))
        .or_else(|| order.iter().position(|k| *k == "ia"))
        .unwrap_or(order.len());
    order.insert(at, item);
}

/// Каскад «высокого»: эшелон 1 (FLAC-спринтеры) + эшелон 2 (FLAC-тяжеловесы).
/// Эшелон 3 (лучший lossy) строится отдельно — [`lossy_order`] — и запускается
/// только при `no_flac_action == BestLossy`.
fn high_order(s: &crate::settings::Settings) -> Vec<&'static str> {
    high_order_steps(
        s,
        crate::accounts::active(s, "yandex"),
        crate::khinsider_dl::state_ready(),
    )
}

/// То же с явными флагами «яндекс готов» и «проверка khinsider пройдена»: тест
/// порядка каскада не зависит от файлов аккаунтов и state-файла на машине.
fn high_order_steps(
    s: &crate::settings::Settings,
    yandex_ready: bool,
    khinsider_ready: bool,
) -> Vec<&'static str> {
    let mut out = Vec::new();
    // Эшелон 1: спринтеры — дают честный FLAC за секунды.
    if yandex_ready {
        out.push("yandex");
    }
    if crate::zvuk_dl::token_of(s).is_some() {
        out.push("zvuk");
    }
    // Deezer — только с личным ARL или своими фидами (`VGD_DEEZER_FEEDS`): публичные
    // фиды мертвы, и без токена каждый трек ждал бы их таймауты по 20–30 секунд.
    if crate::accounts::active(s, "deezer") {
        out.push("deezer");
    }
    if crate::accounts::netease_ready(s) {
        out.push("netease");
    }
    out.push("bandcamp"); // $0/купленное мгновенно, платное отсекается без трафика
    if crate::accounts::active(s, "telegram") {
        out.push("telegram");
    }
                          // Эшелон 2: тяжеловесы — медленнее, но находят редкости.
    if !s.slsk_username.trim().is_empty() && !s.slsk_password.trim().is_empty() {
        out.push("soulseek");
    }
    out.push("ia");
    // KHInsider — самый медленный каталог (паузы против Cloudflare): в самом конце,
    // после быстрых универсальных каталогов.
    if khinsider_ready {
        out.push("khinsider");
    }
    // В «высоком» трекеры только с Torznab: публичные дают 1.7% хитов за 20–79 с.
    if !s.torznab_url.trim().is_empty() {
        out.push("trackers");
    }
    if !crate::pool_breaker::is_open("hires") {
        out.push("hires");
    }
    out
}

/// Источники турнира «hi-res»: сначала вероятные носители 24-bit, затем тяжёлые
/// P2P и архивы. Трекеры включены всегда (включая CUE+образ), даже без Torznab.
fn hires_order(s: &crate::settings::Settings) -> Vec<&'static str> {
    hires_order_steps(
        s,
        crate::accounts::active(s, "telegram"),
        crate::accounts::active(s, "yandex"),
        crate::khinsider_dl::state_ready(),
    )
}

/// То же с явными флагами «яндекс готов» и «проверка khinsider пройдена» — для теста.
fn hires_order_steps(
    s: &crate::settings::Settings,
    telegram_ready: bool,
    yandex_ready: bool,
    khinsider_ready: bool,
) -> Vec<&'static str> {
    let mut out = Vec::new();
    if !crate::pool_breaker::is_open("hires") {
        out.push("hires"); // Tidal/Qobuz master — самый вероятный 24-bit
    }
    if telegram_ready {
        out.push("telegram");
    }
    if crate::zvuk_dl::token_of(s).is_some() {
        out.push("zvuk");
    }
    if crate::accounts::netease_ready(s) {
        out.push("netease"); // br=999: Hi-Res там, где он есть
    }
    out.push("bandcamp");
    // Deezer — только с личным ARL или своими фидами (публичные мертвы, см. high_order_steps).
    if crate::accounts::active(s, "deezer") {
        out.push("deezer");
    }
    if yandex_ready {
        out.push("yandex"); // только FLAC-кандидаты
    }
    if !s.slsk_username.trim().is_empty() && !s.slsk_password.trim().is_empty() {
        out.push("soulseek"); // широкое окно сбора, до 20 кандидатов
    }
    out.push("ia"); // rows = 25
                    // KHInsider — самый медленный каталог (паузы против Cloudflare): после быстрых
                    // универсальных каталогов, перед трекерами.
    if khinsider_ready {
        out.push("khinsider");
    }
    out.push("trackers"); // всегда, включая CUE+образ
    out
}

/// NetEase отдаёт только lossless; проверить эффективный формат до CJK-перестановки.
fn exclude_netease_for_audio_format(order: &mut Vec<&'static str>, audio_format: &str) {
    if !matches!(audio_format, "flac" | "best") {
        order.retain(|kind| *kind != "netease");
    }
}

/// Один порядок для заявленного потолка FLAC и качества после проверки.
#[cfg(feature = "p2p")]
#[cfg(feature = "p2p")]
struct BenchSearchBackend {
    inner: std::sync::Arc<dyn crate::telegram_dl::search::SearchBackend>,
    stop_after_flood_wait: tokio_util::sync::CancellationToken,
    flood_wait_seen: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

#[cfg(feature = "p2p")]
impl crate::telegram_dl::search::SearchBackend for BenchSearchBackend {
    fn search_page<'a>(
        &'a self,
        peer: &'a grammers_tl_types::enums::InputPeer,
        query: &'a str,
        offset_id: i32,
        filter: grammers_tl_types::enums::MessagesFilter,
    ) -> crate::telegram_dl::search::SearchFuture<'a, crate::telegram_dl::search::SearchPage> {
        Box::pin(async move {
            if self.flood_wait_seen.load(std::sync::atomic::Ordering::SeqCst) {
                return Err(crate::telegram_dl::search::SearchError::Cancelled);
            }
            let result = tokio::select! {
                result = self.inner.search_page(peer, query, offset_id, filter) => result,
                _ = self.stop_after_flood_wait.cancelled() => {
                    return Err(crate::telegram_dl::search::SearchError::Cancelled);
                }
            };
            if matches!(
                &result,
                Err(crate::telegram_dl::search::SearchError::ReviewRequired | crate::telegram_dl::search::SearchError::FloodWait { .. })
            ) {
                self.flood_wait_seen
                    .store(true, std::sync::atomic::Ordering::SeqCst);
                self.stop_after_flood_wait.cancel();
            }
            result
        })
    }
}

#[cfg(feature = "p2p")]
fn telegram_source_label(peer: &str) -> String {
    match peer {
        "bot" => "Telegram (DeezLoad)".into(),
        "archive" => tr("Telegram (архив FLAC Music)", "Telegram (FLAC Music archive)").into(),
        "saved" => tr("Telegram (избранное)", "Telegram (saved messages)").into(),
        username => tr_format!("Telegram (канал @{username})", "Telegram (channel @{username})"),
    }
}

#[cfg(feature = "p2p")]
fn telegram_selected(track: &str, got: &Got, quality: Option<&crate::media::AudioQuality>) -> String {
    let Got { from, .. } = got;
    if let Some(quality) = quality {
        let quality = crate::media::hires_quality_text(quality);
        tr_format!(
            "«{track}» — {from}: выбран вариант {quality}.",
            "«{track}» — {from}: selected {quality}."
        )
    } else {
        tr_format!(
            "«{track}» — {from}: файл принят.",
            "«{track}» — {from}: file accepted."
        )
    }
}

#[cfg(feature = "p2p")]
fn telegram_search_error(error: &crate::telegram_dl::search::SearchError) -> String {
    use crate::telegram_dl::search::SearchError::*;
    match error {
        Cancelled => tr("поиск отменён", "search cancelled").into(),
        Timeout => tr("истекло время ожидания", "request timed out").into(),
        ConnectionLost => tr("соединение оборвалось", "connection lost").into(),
        ReviewRequired => DlError::ReviewRequired.to_string(),
        FloodWait { seconds: 0 } => DlError::Deferred { retry_after: None }.to_string(),
        FloodWait { seconds } => tr_format!("FLOOD_WAIT: {seconds} с", "FLOOD_WAIT: {seconds}s"),
        Rpc { code, name } => format!("{name} ({code})"),
        Session => tr("ошибка сессии", "session error").into(),
        Proxy => tr("ошибка прокси", "proxy error").into(),
        Unavailable => tr("сервер недоступен", "server unavailable").into(),
    }
}

#[cfg(feature = "p2p")]
fn telegram_download_error(error: &crate::telegram_dl::download::DownloadError) -> String {
    use crate::telegram_dl::download::DownloadError::*;
    match error {
        Cancelled => tr("скачивание отменено", "download cancelled").into(),
        Timeout => tr("истекло время ожидания", "request timed out").into(),
        ConnectionLost => tr("соединение оборвалось", "connection lost").into(),
        ReviewRequired => DlError::ReviewRequired.to_string(),
        FloodWait { seconds: 0 } => DlError::Deferred { retry_after: None }.to_string(),
        FloodWait { seconds } => tr_format!("FLOOD_WAIT: {seconds} с", "FLOOD_WAIT: {seconds}s"),
        Transport => tr("ошибка передачи", "transport error").into(),
        Rpc(_) => tr("ошибка запроса файла telegram", "telegram file request failed").into(),
        InvalidResponse => tr("некорректный ответ", "invalid response").into(),
        Io => tr("не удалось сохранить файл", "could not save file").into(),
        InvalidSource => tr("исходный файл недоступен", "source file unavailable").into(),
    }
}

#[cfg(feature = "p2p")]
fn telegram_download_bench_failure(
    error: &crate::telegram_dl::download::DownloadError,
) -> crate::bench::TelegramBenchFailure {
    use crate::telegram_dl::download::DownloadError::*;
    match error {
        Cancelled => crate::bench::TelegramBenchFailure::Cancelled,
        ReviewRequired => crate::bench::TelegramBenchFailure::ReviewRequired,
        FloodWait { seconds } => crate::bench::TelegramBenchFailure::FloodWait {
            seconds: *seconds,
        },
        Timeout | ConnectionLost | Transport | Io => crate::bench::TelegramBenchFailure::Network,
        Rpc(_) | InvalidResponse | InvalidSource => crate::bench::TelegramBenchFailure::Access,
    }
}

#[cfg(feature = "p2p")]
fn telegram_transport_bench_failure(
    error: &crate::telegram_dl::transport::TelegramTransportError,
) -> crate::bench::TelegramBenchFailure {
    use crate::telegram_dl::transport::TelegramTransportError::*;
    match error {
        Cancelled => crate::bench::TelegramBenchFailure::Cancelled,
        ReviewRequired => crate::bench::TelegramBenchFailure::ReviewRequired,
        FloodWait { seconds } => crate::bench::TelegramBenchFailure::FloodWait {
            seconds: *seconds,
        },
        Timeout | ConnectionLost | ProxyConfiguration | ProxyResolution | Network => {
            crate::bench::TelegramBenchFailure::Network
        }
        Session | Rpc { .. } => crate::bench::TelegramBenchFailure::Access,
    }
}

#[cfg(feature = "p2p")]
fn telegram_bot_bench_failure(
    error: &crate::telegram_dl::bot::BotError,
) -> crate::bench::TelegramBenchFailure {
    use crate::telegram_dl::bot::BotError::*;
    match error {
        Cancelled => crate::bench::TelegramBenchFailure::Cancelled,
        ReviewRequired => crate::bench::TelegramBenchFailure::ReviewRequired,
        FloodWait { seconds } => crate::bench::TelegramBenchFailure::FloodWait {
            seconds: *seconds,
        },
        Timeout | ConnectionLost => crate::bench::TelegramBenchFailure::Network,
        Cache | Rpc { .. } | Unavailable => crate::bench::TelegramBenchFailure::Access,
    }
}

fn telegram_quality_score(
    quality: Option<&crate::media::AudioQuality>,
    bitrate: u64,
) -> (u8, u32, u32, u64) {
    match quality {
        Some(quality) if !quality.upsampled => (
            crate::media::hires_rank(quality) + 2,
            quality.bit_depth,
            quality.sample_rate,
            bitrate,
        ),
        // For an unknown format a measured upsample is still less desirable.
        Some(_) => (0, 0, 0, bitrate),
        None => (1, 0, 0, bitrate),
    }
}

fn saved_audio_format(path: &Path) -> String {
    let probe = crate::media::probe(path);
    let ext = path.extension().and_then(|v| v.to_str()).unwrap_or_default();
    let codec = probe.audio_codec;
    if codec.is_empty() {
        return tr("кодек не определён", "unknown codec").into();
    }
    if ext.eq_ignore_ascii_case(&codec) {
        return codec;
    }
    format!("{ext} ({codec})")
}

/// Реальное качество скачанного кандидата: эффективная разрядность, частота,
/// апсэмпл. `None` — качество не удалось определить.
fn hires_quality(path: &Path) -> Option<crate::media::AudioQuality> {
    let probe = crate::bench::probe_downloaded(path);
    // lossy (без заявленной разрядности) — турниру не участник.
    if !crate::media::is_lossless_codec(&probe.raw_codec)
        || probe.declared_bit_depth == 0
        || probe.sample_rate_hz == 0
        || probe.actual_duration_s <= 0.0
    {
        return None;
    }
    let dur = probe.actual_duration_s;
    // A genuinely short/quiet file can lack enough samples for a useful spectral
    // verdict; retain its declared quality. A failed decode of a normal window is
    // not evidence that the candidate is readable.
    let (bit_depth, padded) = match crate::media::decode_s32_middle(path, dur) {
        Some(samples) if !samples.is_empty() => {
            crate::media::effective_bit_depth(&samples, probe.declared_bit_depth)
        }
        _ if dur < 1.0 => (probe.declared_bit_depth, false),
        _ => return None,
    };
    let upsampled = match crate::media::decode_f32_middle(path, dur) {
        Some(s) if !s.is_empty() => crate::media::is_upsampled_hires(&s, probe.sample_rate_hz),
        _ if dur < 1.0 => false,
        _ => return None,
    };
    Some(crate::media::AudioQuality {
        bit_depth,
        sample_rate: probe.sample_rate_hz,
        padded,
        upsampled,
    })
}

fn io_failure(e: std::io::Error) -> DlError {
    DlError::Failed(e.to_string())
}

fn stable_recording(t: &Track) -> bool {
    source_ledger::recording_key(t).is_some() || t.source.as_deref().is_some_and(|s| !s.trim().is_empty())
}

fn row_policy(policy: &str, t: &Track, i: usize) -> String {
    if stable_recording(t) {
        policy.to_owned()
    } else {
        format!("{policy}/row/{i}")
    }
}

fn track_directory(layout: MusicFolderLayout, root: &Path, dir: &Path, by_album: bool, t: &Track) -> PathBuf {
    match layout {
        MusicFolderLayout::ArtistAlbum => root.join(safe_name(&artist1_of(t), 80)).join(safe_name(&t.album, 100)),
        _ if by_album => dir.join(safe_name(&t.album, 100)),
        _ => dir.to_owned(),
    }
}

fn conflict() -> std::io::Error {
    std::io::Error::other(tr("Файл или текст изменён либо сохранение прервано. Проверьте папку.",
                             "File or lyrics changed, or saving was interrupted. Check the folder."))
}

fn plain(path: &Path, directory: bool) -> bool {
    let Ok(meta) = path.symlink_metadata() else { return false };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 { return false; }
    }
    if directory { meta.is_dir() } else { meta.is_file() }
}

fn present(path: &Path) -> bool {
    !matches!(path.symlink_metadata(), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
}

fn owned_pair(dir: &Path, path: &Path) -> bool {
    let lyrics = path.with_extension("lrc");
    path.parent() == Some(dir) && plain(dir, true) && plain(path, false)
        && (!present(&lyrics) || plain(&lyrics, false))
        && dir.canonicalize().is_ok_and(|base| path.canonicalize().is_ok_and(|p| p.parent() == Some(&base)))
}

// File contents (including encoding and tags) identify the actual selected output.
// Pending is a barrier only. It never certifies ownership, even for equal bytes.
#[derive(serde::Serialize, serde::Deserialize)]
enum Commit {
    Pending,
    Saved {
        name: String, replaced: bool, audio: Vec<u8>, lyrics: Option<Vec<u8>>,
        #[serde(default)]
        selected: Vec<u8>,
        #[serde(default)]
        forced: bool,
    },
}

struct Publication {
    _lease: crate::queue::batch::ScopeLock,
    receipt: PathBuf,
    origin: Option<PathBuf>,
    selected: Vec<u8>,
    forced: bool,
    barrier: PathBuf,
    dir: PathBuf,
}

impl Publication {
    fn key(dir: &Path, t: &Track, prefix: Option<&str>, policy: &str) -> String {
        use sha2::{Digest, Sha256};
        let identity = format!("{:?}", (
            dir.canonicalize().unwrap_or_else(|_| dir.to_owned()), prefix, policy,
            &t.key, &t.artist, &t.title, &t.album, &t.isrc, t.duration, t.year, t.track_number,
        ));
        let mut h = Sha256::new();
        h.update(identity.as_bytes());
        if let Some(src) = &t.source { h.update(src.as_bytes()); }
        h.finalize().iter().map(|b| format!("{b:02x}")).collect()
    }

    // Independent of the volatile admission token. After host restart an
    // interrupted publication must not be trusted by title-only legacy checks.
    fn barrier(profile: &Path, dir: &Path, t: &Track, prefix: Option<&str>, policy: &str) -> PathBuf {
        let stable = policy.split_once('\n').map_or(policy, |(_, flags)| flags);
        let key = Self::key(dir, t, prefix, stable);
        profile.join(format!("pending-v2-{key}"))
    }

    fn origin(profile: &Path, dir: &Path, t: &Track, prefix: Option<&str>, policy: &str) -> PathBuf {
        let flags = policy.split_once('\n').map_or(policy, |(_, flags)| flags);
        let id = Self::key(dir, t, prefix, flags);
        profile.join(format!("verified-v3-{id}.json"))
    }

    fn receipt(profile: &Path, key: &str) -> PathBuf {
        profile.join(format!("job-v2-{key}.json"))
    }

    fn acquire(profile: &Path, dir: &Path, t: &Track, prefix: Option<&str>, policy: &str,
               cancel: impl FnMut() -> R<()>) -> R<Self> {
        let key = Self::key(dir, t, prefix, policy);
        let lock_key = if stable_recording(t) && policy.contains('\n') {
            format!("job:{}", Self::origin(profile, dir, t, prefix, policy).display())
        } else { key.clone() };
        let lease = crate::queue::batch::ScopeLock::acquire_in(profile, &lock_key, cancel)?;
        Ok(Self {
            _lease: lease, receipt: Self::receipt(profile, &key), dir: dir.to_owned(), origin: None, selected: Vec::new(), forced: false,
            barrier: Self::barrier(profile, dir, t, prefix, policy),
        })
    }

    fn write(&self, state: &Commit) -> std::io::Result<()> {
        crate::settings::atomic_profile_write(&self.receipt, &serde_json::to_vec(state)?)
    }

    fn resume(&self) -> R<Option<PathBuf>> {
        self.read_commit().map_err(io_failure)
    }

    fn read_commit(&self) -> std::io::Result<Option<PathBuf>> {
        if !present(&self.receipt) {
            return if present(&self.barrier) { Err(conflict()) } else { Ok(None) };
        }
        Self::validated(&self.receipt, &self.dir).map(|(p, _)| Some(p))
    }

    fn validated(proof: &Path, root: &Path) -> std::io::Result<(PathBuf, Commit)> {
        if !plain(proof, false) { return Err(conflict()); }
        let state: Commit = serde_json::from_slice(&std::fs::read(proof)?).map_err(|_| conflict())?;
        let Commit::Saved { name, replaced, audio, lyrics, .. } = &state else { return Err(conflict()); };
        if Path::new(name).file_name() != Some(name.as_ref()) || name.contains(':') { return Err(conflict()); }
        let dir = if *replaced { root.join(REPLACED_DIR) } else { root.to_owned() };
        let path = dir.join(name);
        if !owned_pair(&dir, &path) || pair_hash(&path)? != (audio.clone(), lyrics.clone()) { return Err(conflict()); }
        Ok((path, state))
    }
}

fn pair_hash(path: &Path) -> std::io::Result<(Vec<u8>, Option<Vec<u8>>)> {
    let digest = |p: &Path| crate::queue::batch::digest(p).ok_or_else(conflict);
    let lrc = path.with_extension("lrc");
    Ok((digest(path)?, present(&lrc).then(|| digest(&lrc)).transpose()?))
}

// Same volume as the job workspace. Never copy into a visible partial file.
fn install_new(src: &Path, dst: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        #[link(name = "kernel32")]
        unsafe extern "system" { fn MoveFileW(src: *const u16, dst: *const u16) -> i32; }
        let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
        let (a, b) = (wide(src), wide(dst));
        // SAFETY: both UTF-16 buffers live through the synchronous call. No replace flag.
        if unsafe { MoveFileW(a.as_ptr(), b.as_ptr()) } == 0 { return Err(std::io::Error::last_os_error()); }
    }
    #[cfg(not(windows))]
    {
        std::fs::hard_link(src, dst)?;
        std::fs::remove_file(src)?;
    }
    Ok(())
}

fn occupied(path: &Path) -> bool {
    present(path) || ["lrc","flac","mp3","ogg","m4a","opus","wav","aac","webm","aif","aiff","ape","wv","alac","mp4"]
        .iter().any(|e| present(&path.with_extension(e)))
}

fn publish_job(src: &Path, dir: &Path, job: &Publication, cancel: &super::CancelHandle,
               cut: &mut dyn FnMut(u8) -> std::io::Result<()>) -> R<PathBuf> {
    publish_transaction(src, dir, Some(job), cancel, cut).map_err(|err| {
        if err.kind() == std::io::ErrorKind::Interrupted && cancel.is_cancelled() {
            DlError::Cancelled(String::new())
        } else { io_failure(err) }
    })
}

fn publish_once(src: &Path, dir: &Path, owner: Option<&Publication>) -> std::io::Result<PathBuf> {
    let mut noop = |_| Ok(());
    publish_checked(src, dir, owner, &mut noop)
}

fn publish_checked(src: &Path, dir: &Path, owner: Option<&Publication>,
                   cut: &mut dyn FnMut(u8) -> std::io::Result<()>) -> std::io::Result<PathBuf> {
    publish_transaction(src, dir, owner, &super::CancelHandle::default(), cut)
}

fn publish_transaction(src: &Path, dir: &Path, owner: Option<&Publication>, cancel: &super::CancelHandle,
                       cut: &mut dyn FnMut(u8) -> std::io::Result<()>) -> std::io::Result<PathBuf> {
    let check = || if cancel.is_cancelled() { Err(std::io::Error::from(std::io::ErrorKind::Interrupted)) } else { Ok(()) };
    check()?;
    let parent = src.parent().ok_or_else(conflict)?;
    if parent == dir || !owned_pair(parent, src) || !plain(dir, true) { return Err(conflict()); }
    let _directory = if let Some(job) = owner {
        if dir != job.dir && dir != job.dir.join(REPLACED_DIR) { return Err(conflict()); }
        if let Some(path) = job.read_commit()? {
            if pair_hash(&path)? != pair_hash(src)? { return Err(conflict()); }
            return Ok(path);
        }
        let scope = format!("publish:{:?}", dir.canonicalize()?);
        let lease = crate::queue::batch::ScopeLock::acquire_in(job.receipt.parent().unwrap(), &scope, || {
            if cancel.is_cancelled() { Err(DlError::Cancelled(String::new())) } else { Ok(()) }
        }).map_err(|e| match e {
            DlError::Cancelled(_) => std::io::Error::from(std::io::ErrorKind::Interrupted),
            other => std::io::Error::other(other.to_string()),
        })?;
        check()?;
        Some(lease)
    } else { None };
    let base = dir.join(src.file_name().ok_or_else(conflict)?);
    let mut path = base.clone();
    for index in 2.. {
        check()?;
        if !occupied(&path) { break; }
        path = base.with_file_name(format!("{} ({index}).{}", base.file_stem().unwrap().to_string_lossy(),
            base.extension().unwrap_or_default().to_string_lossy()));
    }
    #[allow(unused_mut)]
    let mut hash = |p: &Path| {
        let value = crate::queue::batch::digest_checked(p, || {
            #[cfg(test)]
            if cut(5).is_err() { return false; }
            !cancel.is_cancelled()
        });
        check()?;
        value.ok_or_else(conflict)
    };
    let audio = hash(src)?;
    let lrc = src.with_extension("lrc");
    let lyrics = present(&lrc).then(|| hash(&lrc)).transpose()?;
    cut(0)?;
    check()?;
    // Commit point. Finish the pair or retain the barrier, even on cancellation.
    if let Some(job) = owner {
        let barrier = std::fs::File::create_new(&job.barrier)?;
        barrier.sync_all()?;
        job.write(&Commit::Pending)?;
    }
    cut(1)?;
    if lyrics.is_some() {
        install_new(&src.with_extension("lrc"), &path.with_extension("lrc"))?;
    }
    cut(2)?;
    install_new(src, &path)?;
    cut(3)?;
    if let Some(job) = owner {
        if !owned_pair(dir, &path) || pair_hash(&path)? != (audio.clone(), lyrics.clone()) { return Err(conflict()); }
        let saved = Commit::Saved {
            name: path.file_name().and_then(|n| n.to_str()).ok_or_else(conflict)?.to_owned(),
            replaced: dir != job.dir, audio, lyrics, selected: job.selected.clone(), forced: job.forced,
        };
        if let Some(origin) = &job.origin {
            crate::settings::atomic_profile_write(origin, &serde_json::to_vec(&saved)?)?;
        }
        job.write(&saved)?;
        std::fs::remove_file(&job.barrier)?;
    }
    cut(4)?;
    Ok(path)
}

#[cfg(test)]
fn publish_batch_file(src: &Path, dir: &Path) -> std::io::Result<PathBuf> {
    publish_once(src, dir, None)
}

fn promote_hires_winner(source: &Path, output_dir: &Path) -> Result<(PathBuf, Option<String>), String> {
    publish_once(source, output_dir, None).map(|p| (p, None)).map_err(|e| e.to_string())
}

fn create_hires_stage_dir(output_dir: &Path, source: &str) -> std::io::Result<PathBuf> {
    static NEXT_STAGE: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(1);
    loop {
        let stage = output_dir.join(format!(
            ".vgd-hires-{}-{}-{}",
            std::process::id(),
            NEXT_STAGE.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            safe_name(source, 24)
        ));
        match std::fs::create_dir(&stage) {
            Ok(()) => return Ok(stage),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
}

trait IfEmptyElse {
    fn if_empty_else(self, o: &str) -> String;
}

impl IfEmptyElse for String {
    fn if_empty_else(self, o: &str) -> String {
        if self.is_empty() {
            o.to_string()
        } else {
            self
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "p2p")]
    #[test]
    fn torrent_destination_rechecks_fallback_and_disk() {
        let dir = TestDir::new("torrent-names");
        let mut used = std::collections::HashSet::new();
        for (index, name) in ["a.flac", "2-a.flac", "a.flac"].iter().enumerate() {
            torrent_destination(&dir.0, name, index, &mut used).unwrap();
        }
        assert_eq!(used.len(), 3);
        assert!(used.contains("2-2-a.flac"));
        std::fs::write(dir.0.join("3-A.flac"), b"keep").unwrap();
        let path = torrent_destination(&dir.0, "A.flac", 3, &mut used).unwrap();
        assert_eq!(path, dir.0.join("3-2-A.flac"));
    }

    #[test]
    fn music_p2p_policy_separates_player_and_standalone() {
        use crate::downloader::PlayerSources;
        let mut dl=dl_for_test(Default::default());
        let kinds=["telegram","soulseek","trackers","youtube"];
        assert_eq!(kinds.map(|k|dl.source_allowed(k)),[true;4]);
        for mask in 0..8 {
            dl.set_player_sources(PlayerSources{telegram:mask&1!=0,soulseek:mask&2!=0,trackers:mask&4!=0});
            let worker=dl.fork();
            assert_eq!(kinds.map(|k|worker.source_allowed(k)),[mask&1!=0,mask&2!=0,mask&4!=0,true]);
        }
    }
    use crate::settings::{JobOpts, MusicFileFormat, Settings};
    use std::sync::Arc;

    #[cfg(feature = "p2p")]
    #[test]
    fn telegram_fixture_ffmpeg_files_and_hires_tournament() {
        use crate::telegram_dl::candidate::TgCandidate;
        let dir = TestDir::new("deezload-fixture");
        let want = Track {
            artist: "Test Performer".into(),
            title: "Signal - Ending: North".into(),
            duration: Some(5.0),
            ..Default::default()
        };
        let file = TgCandidate {
            message_id: 1,
            document_id: 2,
            access_hash: 3,
            file_reference: vec![],
            dc_id: 1,
            size: 1,
            mime_type: "application/octet-stream".into(),
            file_name: "test.flac".into(),
            extension: "flac".into(),
            title: "Signal (Ending: North)".into(),
            performer: want.artist.clone(),
            duration: 5,
            bitrate_bps: 1,
        };
        let make = |name: &str, codec: &str, title: &str| {
            let path = dir.0.join(name);
            let out = crate::media::command_output(
                crate::appinfo::command(crate::appinfo::tool("ffmpeg"))
                    .args([
                        "-nostdin",
                        "-v",
                        "error",
                        "-f",
                        "lavfi",
                        "-i",
                        "anoisesrc=duration=5:sample_rate=44100:seed=14",
                        "-metadata",
                        "artist=Test Performer",
                        "-metadata",
                        &format!("title={title}"),
                        "-c:a",
                        codec,
                    ])
                    .arg(&path),
                std::time::Duration::from_secs(15),
                None,
            )
            .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            path
        };
        let good = make("good.flac", "flac", &file.title);
        let wrong = make("wrong.flac", "flac", "Signal (Ending: South)");
        let aac = make("lossy.m4a", "aac", &file.title);
        let alac = make("lossless.m4a", "alac", &file.title);
        let fake = dir.0.join("fake.flac");
        std::fs::copy(&aac, &fake).unwrap();
        assert!(verify_bot_file(&good, &want, &file).is_ok());
        let bare = TgCandidate {
            duration: 0,
            ..file.clone()
        };
        assert!(verify_bot_file(&good, &want, &bare).is_ok());
        assert!(verify_bot_file(&wrong, &want, &bare).is_err());
        for path in [&wrong, &fake, &aac, &alac] {
            assert!(verify_bot_file(path, &want, &file).is_err());
        }
        assert!(hires_quality(&fake).is_none());
        assert!(hires_quality(&aac).is_none());
        assert!(hires_quality(&alac).is_some());
        assert_eq!(saved_audio_format(&aac), "m4a (aac)");
        assert!(saved_audio_format(&alac).contains("alac"));
        assert_eq!(saved_audio_format(&good), "flac");
        std::fs::write(&fake, b"fLaC").unwrap();
        assert!(verify_bot_file(&fake, &want, &file).is_err());
        let ledger = TrackLedger::open_in(&dir.0, &want);
        let mut dl = dl_for_test(Settings::default());
        dl.opts.music_preset = Some(MusicPreset::HiRes);
        let mut seen = Vec::new();
        let result = dl
            .rank_hires_sources(
                &want,
                &dir.0,
                vec!["telegram", "soulseek"],
                &ledger,
                |_, kind, stage| {
                    seen.push(kind);
                    let path = stage.join("winner.flac");
                    std::fs::copy(&good, &path).unwrap();
                    let quality = hires_quality(&path).unwrap();
                    assert_eq!(quality.sample_rate, 44100);
                    assert_eq!(quality.bit_depth, 24);
                    Ok((
                        Got {
                            path,
                            from: kind.into(),
                            url: String::new(),
                        },
                        quality,
                    ))
                },
            )
            .unwrap()
            .unwrap();
        assert_eq!(seen, ["telegram", "soulseek"]);
        assert_eq!(result.from, "telegram");
        assert!(result.path.is_file());
        assert_eq!(dl.p.cascade[0].status, "ok");
        assert_eq!(dl.p.cascade[1].status, "failed");
        let better = dl
            .rank_hires_sources(
                &want,
                &dir.0,
                vec!["telegram", "soulseek"],
                &ledger,
                |_, kind, stage| {
                    let path = stage.join("higher.flac");
                    std::fs::copy(&good, &path).unwrap();
                    let quality = crate::media::AudioQuality {
                        bit_depth: if kind == "telegram" { 16 } else { 24 },
                        sample_rate: 44100,
                        padded: false,
                        upsampled: false,
                    };
                    Ok((
                        Got {
                            path,
                            from: kind.into(),
                            url: String::new(),
                        },
                        quality,
                    ))
                },
            )
            .unwrap()
            .unwrap();
        assert_eq!(better.from, "soulseek");
        let run_empty = |dl: &mut Downloader| {
            dl.rank_hires_sources(&want, &dir.0, vec!["telegram"], &ledger, |_, _, _| {
                fail("fixture rejected")
            })
        };
        assert!(
            matches!(run_empty(&mut dl), Err(DlError::Failed(m)) if m.contains("fixture rejected"))
        );
        dl.opts.no_flac_action = Some(NoFlacAction::BestLossy);
        assert!(matches!(run_empty(&mut dl), Ok(None)));
    }

    #[cfg(feature = "p2p")]
    fn zip_fixture() -> crate::telegram_dl::candidate::TgCandidate {
        crate::telegram_dl::candidate::TgCandidate {
            message_id: 1,
            document_id: 2,
            access_hash: 3,
            file_reference: vec![],
            dc_id: 1,
            size: 1,
            mime_type: "application/zip".into(),
            file_name: "library.zip".into(),
            extension: "zip".into(),
            title: "library".into(),
            performer: String::new(),
            duration: 0,
            bitrate_bps: 0,
        }
    }

    #[cfg(feature = "p2p")]
    #[test]
    #[ignore = "requires VGD_QA_ZIP, VGD_QA_TITLE and VGD_QA_COUNT for a local FLAC collection"]
    fn telegram_large_zip_local_audit() {
        use crate::telegram_dl::{archive, download::ranges::Pages, transport::OperationDeadline};
        use std::{fs, io::{Read, Seek, SeekFrom}, time::{Duration, Instant}};
        use tokio_util::sync::CancellationToken;
        let dir = TestDir::new("telegram-zip-audit");
        let path = std::env::var_os("VGD_QA_ZIP").unwrap();
        let title = std::env::var("VGD_QA_TITLE").unwrap();
        let expected: usize = std::env::var("VGD_QA_COUNT").unwrap().parse().unwrap();
        let mut file = fs::File::open(&path).unwrap();
        let size = file.metadata().unwrap().len();
        let mut source = zip_fixture();
        source.size = size as i64;
        let deadline = OperationDeadline::capture(CancellationToken::new(), Some(Duration::from_secs(900))).unwrap();
        let start = Instant::now();
        let mut traffic = 0;
        let mut requests = 0;
        let reader = Pages::new(size, |off| {
            file.seek(SeekFrom::Start(off))?;
            let mut data = vec![0; (size - off).min(512 << 10) as usize];
            file.read_exact(&mut data)?;
            requests += 1;
            traffic += data.len();
            Ok(data)
        });
        let mut selected = Vec::new();
        archive::visit(reader, &dir.0, &source, &deadline, Some(&title), |p| {
            selected.push(fs::read(p).unwrap());
            fs::remove_file(p).unwrap();
            Ok(())
        }).unwrap();
        assert_eq!(selected.len(), 1);
        assert!(traffic < size as usize);
        eprintln!("selective bytes={traffic} pages={requests} member={} elapsed={:?}",selected[0].len(), start.elapsed());
        let mut count = 0;
        let mut identical = 0;
        let mut total = 0;
        let mut qualities = std::collections::BTreeMap::new();
        archive::visit(file, &dir.0, &source, &deadline, None, |p| {
            let data = fs::read(p).unwrap();
            assert_eq!(&data[..4], b"fLaC");
            total += data.len();
            if data == selected[0] { identical += 1; }
            let q = hires_quality(p).expect("lossless probe");
            *qualities.entry((q.bit_depth,q.sample_rate)).or_insert(0) += 1;
            let output = crate::media::command_output(
                crate::appinfo::command(crate::appinfo::tool("ffmpeg"))
                    .args(["-nostdin", "-v", "error", "-xerror", "-i"]).arg(p)
                    .args(["-map","0:a:0","-f","null","-"]),
                Duration::from_secs(60), None,
            ).unwrap();
            assert!(output.status.success());
            fs::remove_file(p).unwrap();
            count += 1;
            Ok(())
        }).unwrap();
        eprintln!("full count={count} bytes={total} identical={identical} qualities={qualities:?} elapsed={:?}",start.elapsed());
        assert_eq!(count,expected);
        assert_eq!(identical,1);
    }

    #[cfg(feature = "p2p")]
    #[test]
    fn telegram_library_zip_native_audio_and_safety() {
        use crate::telegram_dl::{archive, transport::OperationDeadline};
        use std::{fs, io::Write, time::Duration};
        use tokio_util::sync::CancellationToken;
        use zip::write::SimpleFileOptions;
        let dir = TestDir::new("telegram-zip");
        let path = dir.0.join("library.zip");
        let source = zip_fixture();
        // Same local playlist entry point used by the desktop extension.
        let list = dir.0.join("request.json");
        fs::write(&list, serde_json::json!({"service":"Spotify","name":"fixture","tracks":[{
                "id":"1234567890123456789012","artist":"Fixture","title":"Test - Ending: Alone","duration":4.0
            }]}).to_string()).unwrap();
        let want = crate::music::resolve(
            &format!("vgdlist:{}", list.display()),
            &Settings::default(),
            &|_| {},
        )
        .unwrap()
        .unwrap()
        .tracks
        .remove(0);
        assert_eq!(want.key, "spotify:1234567890123456789012");
        let cancel = CancellationToken::new();
        let deadline =
            OperationDeadline::capture(cancel.clone(), Some(Duration::from_secs(60))).unwrap();
        let mut files = TmpFiles::default();
        let make = |ext: &str, codec: &str| {
            let audio = dir.0.join(format!("noise.{ext}"));
            let mut command = crate::appinfo::command(crate::appinfo::tool("ffmpeg"));
            command.args([
                "-nostdin",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "anoisesrc=duration=4:sample_rate=48000:seed=13",
                "-metadata",
                "title=Test (Ending: Alone)",
                "-c:a",
                codec,
            ]);
            if ext != "aif" {
                command.args(["-metadata", "artist=Fixture"]);
            }
            if ext == "aiff" {
                command.args(["-write_id3v2", "1"]);
            }
            let out = crate::media::command_output(command.arg(&audio), Duration::from_secs(15), None)
                .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            fs::read(audio).unwrap()
        };
        let aiff = make("aiff", "pcm_s24be");
        let title_only = make("aif", "pcm_s24be");
        let flac = make("flac", "flac");
        let wav = make("wav", "pcm_s16le");
        let aac = make("m4a", "aac");
        let build = |rows: &[(&str, &[u8])]| {
            let mut writer = zip::ZipWriter::new(fs::File::create(&path).unwrap());
            for &(name, bytes) in rows {
                writer
                    .start_file(name, SimpleFileOptions::default())
                    .unwrap();
                writer.write_all(bytes).unwrap();
            }
            writer.finish().unwrap();
        };
        build(&[
            ("disc/side1/a.AIFF", &aiff),
            ("disc/side2/b.aif", &aiff),
            ("disc/c.flac", &flac),
            ("audio.wav", &wav),
            ("fake.aiff", &aac),
            ("art.jpg", b"ignored"),
        ]);
        let paths = archive::extract(&path, &source, &deadline, |p| files.track(p)).unwrap();
        assert_eq!(paths.len(), 5);
        let mut dl = dl_for_test(Settings::default());
        for (i, p) in paths.iter().enumerate() {
            if i == 4 {
                assert!(verify_telegram_file(p, &want, &source, false, false).is_err());
                continue;
            }
            verify_telegram_file(p, &want, &source, false, false).unwrap();
            let q = hires_quality(p).unwrap();
            assert_eq!(q.sample_rate, 48000);
            assert_eq!(q.bit_depth, if i == 3 { 16 } else { 24 });
            assert_eq!(dl.wav_to_flac(p).unwrap(), *p);
            if i < 2 {
                assert_eq!(fs::read(p).unwrap(), aiff);
            }
            let wrong = Track {
                title: "Test - Ending: Death".into(),
                ..want.clone()
            };
            assert!(verify_telegram_file(p, &wrong, &source, false, false).is_err());
        }
        build(&[
            ("disc/Fixture - Test (Ending Alone).aif", &title_only),
            ("unidentified.aif", &title_only),
        ]);
        let partial = archive::extract(&path, &source, &deadline, |p| files.track(p)).unwrap();
        verify_telegram_file(&partial[0], &want, &source, false, false).unwrap();
        assert!(verify_telegram_file(&partial[1], &want, &source, false, false).is_err());
        drop(files);
        assert!(paths.iter().chain(partial.iter()).all(|p| !p.exists()));
        let reject = || {
            assert!(archive::extract(&path, &source, &deadline, |_| panic!(
                "published before preflight"
            ))
            .is_err())
        };
        for name in [
            "../escape.aif",
            "/escape.flac",
            "C:/evil.wav",
            r"dir\..\evil.aiff",
            "x.flac:stream",
            "nested/again.zip",
        ] {
            build(&[("first.flac", b"first"), (name, b"bad")]);
            reject();
        }
        let mut writer = zip::ZipWriter::new(fs::File::create(&path).unwrap());
        writer
            .add_symlink("alias.aiff", "../other", SimpleFileOptions::default())
            .unwrap();
        writer.finish().unwrap();
        reject();
        build(&[("bomb.flac", &vec![0; 2 << 20])]);
        reject();
        let mut writer = zip::ZipWriter::new(fs::File::create(&path).unwrap());
        for n in 0..513 {
            writer
                .start_file(format!("{n}.txt"), SimpleFileOptions::default())
                .unwrap();
        }
        writer.finish().unwrap();
        reject();
        fs::write(&path, b"broken").unwrap();
        reject();
        build(&[("one.flac", &flac)]);
        cancel.cancel();
        reject();
    }

    #[test]
    fn telegram_hires_queue_keeps_final_format_and_failure() {
        use crate::queue::{Event, Queue, State};
        let dir = TestDir::new("deezload-queue");
        for success in [true, false] {
            let mut queue = Queue::new(Settings::default(), Arc::new(|_| {}));
            let id = queue.add("spotify:fixture".into(), JobOpts::default(), None, None);
            queue.handle(Event::AttemptStarted(id, 1));
            let (tx, rx) = std::sync::mpsc::channel();
            let mut dl = Downloader::new(
                Settings::default(),
                Arc::new(move |p: &Progress| tx.send(Event::AttemptProgress(id, 1, p.clone())).unwrap()),
                Arc::new(|_| {}),
            );
            dl.opts.music_preset = Some(MusicPreset::HiRes);
            dl.p.notice = "existing".into();
            let reason = "Telegram (DeezLoad): attachment timed out";
            let mut failed = Vec::new();
            if success {
                dl.results.push("test.m4a".into());
            } else {
                dl.errors = 1;
                failed.push(reason.into());
            }
            let result = dl.finish_music("fixture", &dir.0, false, 0, &failed,
                success.then(|| "fixture · m4a (aac)".into()));
            for event in rx.try_iter() {
                queue.handle(event);
            }
            queue.handle(match result {
                Ok(files) => Event::AttemptFinish(id, 1, State::Done, files, None),
                Err(DlError::Failed(m)) => Event::AttemptFinish(id, 1, State::Error, vec![], Some(m)),
                Err(e) => panic!("{e}"),
            });
            let job = queue.job(id).unwrap();
            if success {
                assert_eq!(job.state, State::Done);
                assert_eq!(job.notice, "existing\nfixture · m4a (aac)");
                assert_eq!(job.files, ["test.m4a"]);
            } else {
                assert_eq!(job.state, State::Error);
                assert!(job.error.contains(reason));
                assert!(job.files.is_empty());
            }
        }
    }

    #[test]
    fn telegram_cascade_preset_matrix() {
        assert!(!telegram_cascade_allowed(MusicPreset::Medium, false, false));
        assert!(!telegram_cascade_allowed(MusicPreset::Medium, true, false));
        assert!(telegram_cascade_allowed(MusicPreset::High, true, false));
        assert!(!telegram_cascade_allowed(MusicPreset::High, false, true));
        assert!(!telegram_cascade_allowed(MusicPreset::HiRes, true, true));
        assert!(telegram_cascade_allowed(MusicPreset::Custom, true, false));
    }

    #[test]
    fn telegram_hires_admits_bot_only_and_compares_actual_quality() {
        let settings = Settings {
            telegram_channels_enabled: false,
            telegram_bot_enabled: true,
            music_preset: MusicPreset::HiRes,
            ..Settings::default()
        };
        assert!(hires_order_steps(&settings, true, false, false).contains(&"telegram"));
        assert!(!hires_order_steps(&settings, false, false, false).contains(&"telegram"));
        let rank = |bit_depth, sample_rate| {
            crate::media::hires_rank(&crate::media::AudioQuality {
                bit_depth,
                sample_rate,
                padded: false,
                upsampled: false,
            })
        };
        assert_eq!(rank(16, 44_100), 1);
        assert!(rank(24, 44_100) > rank(16, 44_100));
        assert!(rank(24, 96_000) > rank(16, 44_100));
    }

    #[cfg(feature = "p2p")]
    #[test]
    fn telegram_review_chain() {
        use crate::telegram_dl::transport::TelegramTransportError as T;
        assert!(matches!(telegram_transport_dl_error(T::ReviewRequired), DlError::ReviewRequired));
        assert!(matches!(telegram_transport_dl_error(T::FloodWait { seconds: 0 }), DlError::Deferred { retry_after: None }));
        assert!(matches!(telegram_transport_dl_error(T::FloodWait { seconds: 8 }), DlError::Deferred { retry_after: Some(8) }));
        assert!(matches!(telegram_transport_dl_error(T::Cancelled), DlError::Cancelled(_)));
    }

    #[test]
    fn telegram_journal_distinguishes_sources_and_flood_wait() {
        assert_eq!(telegram_source_label("bot"), "Telegram (DeezLoad)");
        assert!(telegram_source_label("test_channel").contains("@test_channel"));
        assert!(telegram_source_label("archive").contains("FLAC Music"));
        assert_ne!(telegram_source_label("saved"), telegram_source_label("archive"));
        let reason = telegram_search_error(
            &crate::telegram_dl::search::SearchError::FloodWait { seconds: 17 },
        );
        assert!(reason.starts_with("FLOOD_WAIT: 17"));
        assert_eq!(
            reason,
            telegram_download_error(
                &crate::telegram_dl::download::DownloadError::FloodWait { seconds: 17 }
            )
        );
    }

    #[cfg(feature = "p2p")]
    #[test]
    fn telegram_quality_prefers_verified_audio_over_advertised_bitrate() {
        let cd = crate::media::AudioQuality {
            bit_depth: 16,
            sample_rate: 44_100,
            padded: false,
            upsampled: false,
        };
        let studio = crate::media::AudioQuality { bit_depth: 24, sample_rate: 96_000, ..cd };
        let upsample = crate::media::AudioQuality { upsampled: true, ..studio };
        let padded = crate::media::AudioQuality { bit_depth: 16, padded: true, ..studio };
        let score = |quality, bitrate| telegram_quality_score(Some(quality), bitrate);
        assert!(score(&studio, 1_000_000) > score(&cd, 1_400_000));
        assert!(score(&studio, 1_000_000) > score(&padded, 2_000_000));
        assert!(score(&cd, 700_000) > score(&upsample, 2_500_000));
    }

    #[cfg(feature = "p2p")]
    #[test]
    fn telegram_cascade_hard_miss_skips_bot_only() {
        let db = crate::db::Db::in_memory().unwrap();
        let track = Track {
            key: "spotify:5XuU9htN358NTMCcqRvfDV".into(),
            artist: "Artist".into(),
            title: "Title".into(),
            ..Default::default()
        };
        crate::telegram_dl::cache::record_telegram_hard_miss(&db, &track.key, 100, 1)
            .unwrap();
        assert!(crate::telegram_dl::cache::telegram_hard_miss(
            &db, &track.key, 100, 2, false
        )
        .unwrap());
        assert!(!crate::telegram_dl::cache::telegram_hard_miss(
            &db, &track.key, 101, 2, false
        )
        .unwrap());
        let directory = std::env::temp_dir().join(format!(
            "vgd-telegram-ledger-{}-{}",
            std::process::id(),
            rand_u64()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let ledger = TrackLedger::open_in(&directory, &track);
        assert_eq!(ledger.skip("telegram", true, None), None);
        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn telegram_cascade_rejected_candidate_continues() {
        let first = [("m4a", "aac"), ("m4a", "ALAC"), ("flac", "flac")]
            .into_iter()
            .find(|(extension, codec)| telegram_candidate_codec_ok(extension, codec));
        assert_eq!(first, Some(("m4a", "ALAC")));
        assert!(!telegram_candidate_codec_ok("m4a", "aac"));
        assert!(!telegram_candidate_codec_ok("flac", "aac"));
    }

    #[test]
    fn telegram_native_extensions_in_archive() {
        let dir = TestDir::new("telegram-native");
        let native = ["aiff", "aif", "ape", "wv", "flac", "wav", "m4a"];
        for ext in native {
            let file = format!("01 - Artist - Title.{ext}");
            std::fs::write(dir.0.join(&file), b"audio").unwrap();
            // Legacy archive import classifies native containers as audio.
            assert!(crate::db::is_audio_ext(&file), "archive: {ext}");
        }
        let have = existing_tracks(&dir.0);
        let files = have.get(&track_key("Artist", "Title")).expect("track");
        for ext in native {
            assert!(
                files
                    .iter()
                    .any(|p| p.extension().and_then(|e| e.to_str()) == Some(ext)),
                "dedup: {ext}"
            );
        }
        // Format filtering sees native containers by their own extension.
        for ext in ["aiff", "aif", "ape", "wv"] {
            assert!(ext_matches_format(Path::new(&format!("x.{ext}")), Some(ext)));
        }
        // Zero-length native files are not "downloaded".
        std::fs::write(dir.0.join("02 - Artist - Empty.ape"), b"").unwrap();
        assert!(!existing_tracks(&dir.0).contains_key(&track_key("Artist", "Empty")));
        // Finalization supports the native muxers it can write, and preserves
        // `.ape` (no ffmpeg muxer) instead of replacing it with a broken file.
        for ext in ["aiff", "aif", "wv", "flac", "wav", "m4a"] {
            assert!(crate::media::supports_tag_finalize(ext), "tag: {ext}");
        }
        assert!(!crate::media::supports_tag_finalize("ape"));
    }

    #[test]
    fn telegram_native_alac_is_not_aac() {
        // An M4A/MP4 extension alone proves nothing: only a probed ALAC stream
        // may pass, a probed AAC stream is rejected.
        assert!(telegram_candidate_codec_ok("m4a", "alac"));
        assert!(telegram_candidate_codec_ok("mp4", "ALAC"));
        assert!(!telegram_candidate_codec_ok("m4a", "aac"));
        assert!(!telegram_candidate_codec_ok("mp4", "aac"));
        // Native containers are judged by the probed codec, including the
        // big-endian PCM an AIFF carries.
        for (ext, codec) in [
            ("aiff", "pcm_s16be"),
            ("aif", "pcm_s24be"),
            ("ape", "ape"),
            ("wv", "wavpack"),
            ("flac", "flac"),
            ("wav", "pcm_s16le"),
            ("wav", "pcm_f32le"),
        ] {
            assert!(telegram_candidate_codec_ok(ext, codec), "{ext}: {codec}");
        }
        assert!(!telegram_candidate_codec_ok("mp3", "mp3"));
        assert!(!telegram_candidate_codec_ok("ogg", "vorbis"));
    }

    #[test]
    fn telegram_native_wav_conversion_policy() {
        // WAV becomes FLAC only when FLAC is explicitly selected.
        assert!(Downloader::wav_to_flac_selected("wav", "flac"));
        assert!(Downloader::wav_to_flac_selected("WAV", "flac"));
        assert!(!Downloader::wav_to_flac_selected("wav", "best"));
        assert!(!Downloader::wav_to_flac_selected("wav", "mp3"));
        assert!(!Downloader::wav_to_flac_selected("wav", "opus"));
        for ext in ["aiff", "aif", "ape", "wv", "m4a", "flac"] {
            assert!(
                !Downloader::wav_to_flac_selected(ext, "flac"),
                "native {ext} must never be re-encoded"
            );
        }

        let dir = TestDir::new("telegram-wav-policy");
        let mut dl = dl_for_test(Settings::default());
        let native = dir.0.join("01 - Artist - Title.aiff");
        std::fs::write(&native, b"audio").unwrap();
        assert_eq!(dl.wav_to_flac(&native).unwrap(), native);
        assert!(native.exists());
        // Default format is "best": WAV stays WAV (no ffmpeg call, no rewrite).
        let wav = dir.0.join("02 - Artist - Title.wav");
        std::fs::write(&wav, b"audio").unwrap();
        assert_eq!(dl.wav_to_flac(&wav).unwrap(), wav);
        assert!(wav.exists());
    }

    // ---------- yt_extractor_args: mweb-клиент YouTube ----------

    /// YouTube-хосты (включая поддомены и youtu.be) получают mweb; прочие — пусто;
    /// непустой `yt_po_token` дописывается к клиенту.
    #[test]
    fn yt_extractor_args_by_host_and_token() {
        let s = Settings::default();
        assert_eq!(
            yt_extractor_args(&s, "https://www.youtube.com/watch?v=abc"),
            vec![
                "--extractor-args".to_string(),
                "youtube:player_client=mweb,default".to_string()
            ]
        );
        assert_eq!(
            yt_extractor_args(&s, "https://Music.YouTube.com/watch?v=x"),
            yt_extractor_args(&s, "https://www.youtube.com/watch?v=abc"),
            "поддомен music.youtube.com — тот же yt-клиент"
        );
        assert_eq!(
            yt_extractor_args(&s, "https://youtu.be/abc?t=1"),
            vec![
                "--extractor-args".to_string(),
                "youtube:player_client=mweb,default".to_string()
            ]
        );
        // Не-YouTube: пусто (никаких лишних аргументов).
        assert!(yt_extractor_args(&s, "https://soundcloud.com/a/b").is_empty());
        assert!(yt_extractor_args(&s, "https://vk.com/audio1_x").is_empty());
        // Токен дописывается к клиенту.
        let s = Settings {
            yt_po_token: "AbCdEf".into(),
            ..Settings::default()
        };
        let args = yt_extractor_args(&s, "https://www.youtube.com/watch?v=abc");
        assert!(
            args[1].contains("player_client=mweb,default,po_token=AbCdEf"),
            "{args:?}"
        );
        // Пустой/пробельный токен не дописывается.
        let s = Settings {
            yt_po_token: "  ".into(),
            ..Settings::default()
        };
        assert_eq!(
            yt_extractor_args(&s, "https://www.youtube.com/watch?v=abc")[1],
            "youtube:player_client=mweb,default"
        );
    }

    // ---------- пресеты качества: маршрутизация ----------

    /// Загрузчик с настройками без сети: колбэки — заглушки.
    fn dl_for_test(s: Settings) -> Downloader {
        Downloader::new(s, Arc::new(|_: &Progress| {}), Arc::new(|_: String| {}))
    }

    // ---------- регион трека и «оригинал без цензуры»: маршрутизация ----------

    /// Перестановки под регион поверх готового порядка; Global — порядок не
    /// меняется. hitmoz на этой сборке в каскаде ещё нет (добавит W3) —
    /// его перестановка честный no-op.
    #[test]
    fn region_reorders_high_cascade() {
        // Синтетический порядок «высокого» (как high_order_steps при готовых
        // яндексе/soulseek/torznab/khinsider и закрытых пулах — синтетика
        // детерминированнее глобального breaker-состояния).
        let base = || {
            vec![
                "yandex",
                "zvuk",
                "deezer",
                "netease",
                "bandcamp",
                "soulseek",
                "ia",
                "khinsider",
                "trackers",
                "hires",
            ]
        };
        let cyr = crate::music::TrackRegion::Cyrillic;
        let cjk = crate::music::TrackRegion::Cjk;
        let glob = crate::music::TrackRegion::Global;
        // Global — как было (и с «без цензуры» тоже: она меняет только P2P).
        assert_eq!(high_order_region(base(), glob, false, true), base());
        assert_eq!(high_order_region(base(), glob, true, true), base());
        // Кириллица: bandcamp и khinsider в хвосте, khinsider — последним;
        // hires/trackers остаются на своих местах до них.
        let o = high_order_region(base(), cyr, false, true);
        let pos = |o: &Vec<&str>, k: &str| o.iter().position(|x| *x == k).unwrap();
        assert_eq!(o.last(), Some(&"khinsider"), "{o:?}");
        assert!(pos(&o, "bandcamp") > pos(&o, "hires"), "{o:?}");
        // Кириллица + «оригинал без цензуры» + lossless: soulseek и trackers
        // в начале (soulseek перед trackers), выше yandex/zvuk.
        let o = high_order_region(base(), cyr, true, true);
        assert_eq!(&o[..2], &["soulseek", "trackers"], "{o:?}");
        assert!(pos(&o, "soulseek") < pos(&o, "yandex"), "{o:?}");
        // ...и только при lossless: в lossy-проходе P2P не тянут наверх.
        let o = high_order_region(base(), cyr, true, false);
        assert_ne!(&o[..2], &["soulseek", "trackers"], "{o:?}");
        assert!(pos(&o, "bandcamp") > pos(&o, "hires"), "{o:?}");
        // CJK: netease первым, khinsider после soulseek и до trackers/ia.
        let o = high_order_region(base(), cjk, false, true);
        assert_eq!(o.first(), Some(&"netease"), "{o:?}");
        assert!(pos(&o, "khinsider") == pos(&o, "soulseek") + 1, "{o:?}");
        assert!(pos(&o, "khinsider") < pos(&o, "trackers"), "{o:?}");
        assert!(pos(&o, "khinsider") < pos(&o, "ia"), "{o:?}");
        // CJK без soulseek: khinsider перед trackers; без trackers — перед ia.
        let no_slsk = || {
            base()
                .into_iter()
                .filter(|k| *k != "soulseek")
                .collect::<Vec<&'static str>>()
        };
        let o = high_order_region(no_slsk(), cjk, false, true);
        let pos = |o: &Vec<&str>, k: &str| o.iter().position(|x| *x == k).unwrap();
        assert!(pos(&o, "khinsider") == pos(&o, "trackers") - 1, "{o:?}");
        let no_slsk_no_trackers = || {
            base()
                .into_iter()
                .filter(|k| !matches!(*k, "soulseek" | "trackers"))
                .collect::<Vec<&'static str>>()
        };
        let o = high_order_region(no_slsk_no_trackers(), cjk, false, true);
        let pos = |o: &Vec<&str>, k: &str| o.iter().position(|x| *x == k).unwrap();
        assert!(pos(&o, "khinsider") < pos(&o, "ia"), "{o:?}");
    }

    /// Hitmoz остаётся ранним локальным источником для кириллицы,
    /// но в глобальном порядке идёт после YouTube.
    #[test]
    fn region_reorders_lossy_cascade() {
        let s = Settings::default();
        assert_eq!(
            lossy_order_for(&s, crate::music::TrackRegion::Global),
            vec!["soundcloud", "youtube", "hitmoz"]
        );
        // Кириллица: hitmoz (16-й источник) после yandex — без аккаунтов первым.
        let o = lossy_order_for(&s, crate::music::TrackRegion::Cyrillic);
        assert_eq!(o, vec!["hitmoz", "soundcloud", "youtube"]);
        // И он встанет после yandex, vk следом.
        let mut with_hitmoz: Vec<&'static str> =
            vec!["yandex", "vk", "hitmoz", "soundcloud", "youtube"];
        move_after(&mut with_hitmoz, "yandex", "hitmoz");
        move_after(&mut with_hitmoz, "hitmoz", "vk");
        assert_eq!(
            with_hitmoz,
            vec!["yandex", "hitmoz", "vk", "soundcloud", "youtube"]
        );
        // CJK: netease в lossy не участвует — no-op.
        assert_eq!(
            lossy_order_for(&s, crate::music::TrackRegion::Cjk),
            lossy_order(&s)
        );
        // move_after честно no-op при отсутствии любого из участников.
        let mut o: Vec<&'static str> = vec!["yandex", "vk"];
        move_after(&mut o, "yandex", "hitmoz");
        assert_eq!(o, vec!["yandex", "vk"]);
        move_after(&mut o, "hitmoz", "vk");
        assert_eq!(o, vec!["yandex", "vk"]);
    }

    /// Интеграция: «высокий» при готовых аккаунтах с регионом и «оригиналом
    /// без цензуры» — soulseek выше yandex, khinsider/bandcamp в хвосте.
    #[test]
    fn high_cascade_with_region_and_uncensored() {
        let _g = crate::pool_breaker::test_lock();
        crate::pool_breaker::reset_for_tests();
        let mut s = Settings::default();
        s.slsk_username = "user".into();
        s.slsk_password = "pass".into();
        s.torznab_url = "http://prowlarr/api/v1/search".into();
        s.netease_music_u = "test-cookie".into();
        let order = high_order_region(
            high_order_steps(&s, true, true),
            crate::music::TrackRegion::Cyrillic,
            true,
            true,
        );
        let pos = |k: &str| order.iter().position(|x| *x == k).unwrap();
        assert!(pos("soulseek") < pos("yandex"), "{order:?}");
        assert_eq!(&order[..2], &["soulseek", "trackers"], "{order:?}");
        assert_eq!(order.last(), Some(&"khinsider"), "{order:?}");
        assert!(pos("bandcamp") > pos("netease"), "{order:?}");
        crate::pool_breaker::reset_for_tests();
    }

    /// «Средний»: только нативный lossy-источники, без P2P и тяжёлых шлюзов.
    #[test]
    fn medium_preset_routes_native_lossy_only() {
        let s = Settings::default();
        let order = lossy_order_for(&s, music::TrackRegion::Global);
        assert_eq!(order, vec!["soundcloud", "youtube", "hitmoz"]);
        // Порядок при активных аккаунтах не проверяем (нужен вход в VK/Яндекс) —
        // главное, что heavy-источники в order не попадают никогда.
        assert!(!order.iter().any(|k| {
            matches!(
                *k,
                "soulseek" | "trackers" | "deezer" | "hires" | "netease" | "zvuk" | "ia"
            )
        }));
    }

    #[test]
    fn global_lossless_prioritizes_telegram_then_soulseek() {
        let mut high = vec!["yandex", "bandcamp", "telegram", "soulseek", "ia"];
        prioritize_global_lossless_sources(&mut high);
        assert_eq!(high, ["telegram", "soulseek", "yandex", "bandcamp", "ia"]);

        let mut hires = vec!["hires", "bandcamp", "yandex", "soulseek", "ia"];
        prioritize_global_lossless_sources(&mut hires);
        assert_eq!(hires, ["soulseek", "hires", "bandcamp", "yandex", "ia"]);
    }

    /// «Высокий»: эшелоны FLAC, trackers только с Torznab, breaker пропускает
    /// мёртвые пулы, личный ARL Deezer оставляет источник.
    #[test]
    fn high_preset_routes_flac_echelons() {
        let _g = crate::pool_breaker::test_lock();
        crate::pool_breaker::reset_for_tests();
        // Без личного ARL/своих фидов deezer не в каскаде: публичные фиды мертвы
        // и вешали бы старт на таймауты по 20–30 секунд.
        assert!(!high_order(&Settings::default()).contains(&"deezer"));
        let s = Settings {
            deezer_arl: "a".into(),
            netease_music_u: "test-cookie".into(),
            ..Settings::default()
        };
        let order = high_order(&s);
        // Спринтеры (deezer/netease/bandcamp) идут до тяжеловесов (ia/hires).
        let pos = |k: &str| order.iter().position(|x| *x == k).unwrap();
        assert!(
            pos("deezer") < pos("ia"),
            "эшелон 1 до эшелона 2: {order:?}"
        );
        assert!(
            pos("bandcamp") < pos("hires"),
            "эшелон 1 до эшелона 2: {order:?}"
        );
        assert!(order.contains(&"hires"));
        // Hitmoz — только lossy: в строгом FLAC-каскаде «высокого» его нет.
        assert!(!order.contains(&"hitmoz"));
        // Без Torznab трекеров в «высоком» нет (публичные дают 1.7% хитов за 20–79 с).
        assert!(!order.contains(&"trackers"));
        // С Torznab — есть.
        let s = Settings {
            torznab_url: "http://prowlarr/api/v1/search".into(),
            ..Settings::default()
        };
        assert!(high_order(&s).contains(&"trackers"));
        // Без токена Звука zvuk нет; с токеном — есть (после yandex/deezer).
        assert!(!order.contains(&"zvuk"));
        let s = Settings {
            zvuk_token: "t".into(),
            ..Settings::default()
        };
        assert!(high_order(&s).contains(&"zvuk"));
        crate::pool_breaker::reset_for_tests();
    }

    /// Circuit breaker в маршрутизации: два провала пула — источник пропущен,
    /// личный ARL его сохраняет.
    #[test]
    fn breaker_skips_dead_pools_in_routing() {
        let _g = crate::pool_breaker::test_lock();
        crate::pool_breaker::reset_for_tests();
        crate::pool_breaker::record_failure("deezer");
        crate::pool_breaker::record_failure("deezer");
        crate::pool_breaker::record_failure("hires");
        crate::pool_breaker::record_failure("hires");
        let s = Settings::default();
        assert!(!high_order(&s).contains(&"deezer"));
        assert!(!high_order(&s).contains(&"hires"));
        assert!(!hires_order(&s).contains(&"deezer"));
        assert!(!hires_order(&s).contains(&"hires"));
        // Личный ARL / успех пул возвращают в маршрутизацию.
        crate::pool_breaker::record_success("deezer");
        crate::pool_breaker::record_success("hires");
        // Без личного ARL deezer не возвращается даже после «успеха»:
        // в каскаде он только с личным каналом (публичные фиды мертвы).
        assert!(!high_order(&Settings::default()).contains(&"deezer"));
        assert!(!hires_order(&Settings::default()).contains(&"deezer"));
        // Личный ARL возвращает источник в оба каскада.
        let s = Settings {
            deezer_arl: "a".into(),
            ..Settings::default()
        };
        assert!(high_order(&s).contains(&"deezer"));
        assert!(hires_order(&s).contains(&"deezer"));
        assert!(hires_order(&s).contains(&"hires"));
        crate::pool_breaker::reset_for_tests();
    }

    /// «Hi-res»: трекеры всегда, даже без Torznab; расширенный порядок тяжёлых.
    #[test]
    fn hires_preset_includes_trackers_always() {
        let _g = crate::pool_breaker::test_lock();
        crate::pool_breaker::reset_for_tests();
        let configured = Settings {
            netease_music_u: "test-cookie".into(),
            ..Settings::default()
        };
        let order = hires_order(&configured);
        assert!(order.contains(&"trackers"), "{order:?}");
        assert!(order.contains(&"ia"));
        assert!(order.contains(&"netease"));
        // Сначала вероятные носители 24-bit, потом тяжёлые P2P/архивы.
        let pos = |k: &str| order.iter().position(|x| *x == k);
        if let (Some(h), Some(s)) = (pos("hires"), pos("soulseek")) {
            assert!(
                h < s,
                "турнир идёт от шансов на 24-bit к тяжёлым: {order:?}"
            );
        }
        if let (Some(h), Some(i)) = (pos("hires"), pos("ia")) {
            assert!(
                h < i,
                "турнир идёт от шансов на 24-bit к тяжёлым: {order:?}"
            );
        }
        crate::pool_breaker::reset_for_tests();
    }

    /// KHInsider — самый медленный каталог (паузы против Cloudflare): в «высоком»
    /// и «hi-res» он строго ПОСЛЕ быстрых универсальных каталогов
    /// (yandex, netease, soulseek) и всегда при готовой проверке.
    #[test]
    fn khinsider_comes_after_fast_catalogs() {
        let mut s = Settings::default();
        s.slsk_username = "user".into();
        s.slsk_password = "pass".into();
        s.netease_music_u = "test-cookie".into();
        let order = high_order_steps(&s, true, true);
        let pos = |k: &str| order.iter().position(|x| *x == k).unwrap();
        assert!(pos("khinsider") > pos("yandex"), "{order:?}");
        assert!(pos("khinsider") > pos("netease"), "{order:?}");
        assert!(pos("khinsider") > pos("soulseek"), "{order:?}");
        let order = hires_order_steps(&s, false, true, true);
        let pos = |k: &str| order.iter().position(|x| *x == k).unwrap();
        assert!(pos("khinsider") > pos("yandex"), "{order:?}");
        assert!(pos("khinsider") > pos("netease"), "{order:?}");
        assert!(pos("khinsider") > pos("soulseek"), "{order:?}");
        // без готовой проверки khinsider в каскаде нет (как и было)
        assert!(!high_order_steps(&s, true, false).contains(&"khinsider"));
        assert!(!hires_order_steps(&s, false, true, false).contains(&"khinsider"));
    }

    #[test]
    fn c02_ready_preset_and_region_steps_require_configuration() {
        let empty = Settings::default();
        let configured = Settings {
            netease_music_u: "test-cookie".into(),
            ..Settings::default()
        };
        let cjk = crate::music::TrackRegion::Cjk;
        for (order, expected) in [
            (high_order_steps(&empty, false, false), false),
            (hires_order_steps(&empty, false, false, false), false),
            (high_order_steps(&configured, false, false), true),
            (hires_order_steps(&configured, false, false, false), true),
        ] {
            assert_eq!(order.contains(&"netease"), expected, "{order:?}");
        }

        let no_config = high_order_region(high_order_steps(&empty, false, false), cjk, false, true);
        assert!(!no_config.contains(&"netease"), "{no_config:?}");
        let ready = high_order_region(
            high_order_steps(&configured, false, false),
            cjk,
            false,
            true,
        );
        assert_eq!(ready.first(), Some(&"netease"), "{ready:?}");

        // Even configured NetEase is absent from lossy steps and CJK cannot add it.
        assert!(!lossy_order_for(&configured, cjk).contains(&"netease"));
        assert!(!lossy_order_for(&empty, cjk).contains(&"netease"));

        // Hi-Res preset itself stays strict, but a lossy output override removes
        // just NetEase before CJK; the regional pass cannot reintroduce it.
        let base = vec!["bandcamp", "netease", "soulseek", "trackers"];
        let regional_base = high_order_region(base.clone(), cjk, false, true);
        for (format, should_include) in [
            ("flac", true),
            ("best", true),
            ("mp3", false),
            ("opus", false),
        ] {
            let mut selected = base.clone();
            exclude_netease_for_audio_format(&mut selected, format);
            let actual = high_order_region(selected, cjk, false, true);
            let mut expected = regional_base.clone();
            if !should_include {
                expected.retain(|kind| *kind != "netease");
            }
            assert_eq!(actual, expected, "{format}: {actual:?}");
        }

        // Per-task format wins over saved settings in both directions. The
        // strict user list remains authoritative and does not gain omitted sources.
        let mut saved_mp3 = Settings {
            custom_source_priority: true,
            music_order: vec!["youtube".into(), "netease".into()],
            music_format: "mp3".into(),
            netease_music_u: "test-cookie".into(),
            ..Settings::default()
        };
        let mut dl = dl_for_test(saved_mp3.clone());
        dl.opts.music_file_format = Some(MusicFileFormat::Flac);
        assert!(dl.lossless_now());
        assert_eq!(
            crate::accounts::source_order_for_format(&dl.s, dl.lossless_now()),
            vec!["youtube", "netease"]
        );

        saved_mp3.music_format = "flac".into();
        let mut dl = dl_for_test(saved_mp3.clone());
        dl.opts.music_file_format = Some(MusicFileFormat::Mp3);
        assert!(!dl.lossless_now());
        assert_eq!(
            crate::accounts::source_order_for_format(&dl.s, dl.lossless_now()),
            vec!["youtube"]
        );

        saved_mp3.music_order = vec!["youtube".into()];
        let order = crate::accounts::source_order_for_format(&saved_mp3, true);
        assert_eq!(order, vec!["youtube"]);
    }

    /// Разрешение per-task значений в загрузчике (CONTRACT.md, раздел 1).
    #[test]
    fn job_opts_resolve_over_settings() {
        let mut dl = dl_for_test(Settings::default());
        assert_eq!(dl.music_preset(), MusicPreset::High);
        assert_eq!(dl.audio_format(), "best");
        assert_eq!(dl.no_flac_action(), NoFlacAction::BestLossy);
        assert!(dl.fingerprint_on());
        assert!(dl.anti_fake_on());
        // Строгий пользовательский порядок всегда означает пресет «свой».
        let mut s = Settings::default();
        s.custom_source_priority = true;
        assert_eq!(dl_for_test(s).music_preset(), MusicPreset::Custom);
        // HiRes: дефолт no_flac_action — Skip (никакого lossy), явное значение сильнее.
        dl.opts.music_preset = Some(MusicPreset::HiRes);
        assert_eq!(dl.no_flac_action(), NoFlacAction::Skip);
        dl.opts.no_flac_action = Some(NoFlacAction::BestLossy);
        assert_eq!(dl.no_flac_action(), NoFlacAction::BestLossy);
        dl.opts.no_flac_action = None;
        // Формат задания перекрывает настройки (opus реально идёт в yt-dlp).
        dl.opts.music_file_format = Some(MusicFileFormat::Opus);
        assert_eq!(dl.audio_format(), "opus");
        dl.opts.music_file_format = None;
        // «Средний» — lossy-пресет: тяжёлые FLAC-источники и строгий Яндекс выключены.
        dl.opts.music_preset = Some(MusicPreset::Medium);
        assert!(!dl.lossless_now());
        assert!(!dl.yandex_strict());
        dl.opts.music_preset = Some(MusicPreset::High);
        assert!(dl.lossless_now());
        assert!(dl.yandex_strict());
        // Структура папки и тексты песен: задание сильнее настроек.
        dl.opts = JobOpts {
            music_folder_layout: Some(MusicFolderLayout::Flat),
            lyrics_lrc: Some(true),
            ..Default::default()
        };
        assert_eq!(dl.folder_layout(), MusicFolderLayout::Flat);
        assert!(dl.lyrics_on());
        dl.opts = JobOpts::default();
        assert_eq!(dl.folder_layout(), MusicFolderLayout::Playlist);
        assert!(!dl.lyrics_on());
        // verify_audio — главный выключатель поверх старых флагов.
        dl.opts.verify_audio = Some(false);
        assert!(!dl.fingerprint_on());
        assert!(!dl.anti_fake_on());
        dl.opts.verify_audio = None;
        let mut s = Settings::default();
        s.music_verify = false;
        assert!(!dl_for_test(s).fingerprint_on());
        let mut s = Settings::default();
        s.music_anti_fake_flac = false;
        assert!(!dl_for_test(s).anti_fake_on());
    }

    struct TestDir(PathBuf);

    #[test]
    fn subscription_history_survives_two_checks_without_files() {
        let dir = TestDir::new("subscription-history");
        let mut dl = dl_for_test(Settings::default());
        dl.asked = "https://example.invalid/list".into();
        dl.s.subscriptions.push(crate::settings::Subscription {
            url: dl.asked.clone(),
            ..Default::default()
        });
        dl.queued_subscription = Some(false);
        assert!(!dl.subscription_run());
        dl.queued_subscription = Some(true);
        assert!(dl.subscription_run());
        let scope = subscription_scope("https://example.invalid/list");
        let keys = vec!["old".to_owned()];
        let db = crate::db::Db::open_in(&dir.0).unwrap();
        crate::db::music_archive_insert(&db, &scope, &keys).unwrap();
        drop(db);
        let db = crate::db::Db::open_in(&dir.0).unwrap();
        let pending = |keys: &[String]| {
            let seen = subscription_seen(&db, &scope, keys, &[]).unwrap();
            keys.iter().filter(|k| !seen.contains(*k)).cloned().collect::<Vec<_>>()
        };
        assert!(pending(&keys).is_empty());
        let current = vec!["old".to_owned(), "new".to_owned()];
        assert_eq!(pending(&current), ["new"]);
        crate::db::music_archive_insert(&db, &scope, &current[1..]).unwrap();
        assert!(pending(&current).is_empty());
        assert!(subscription_seen(&db, &subscription_scope("other"), &current, &[]).unwrap().is_empty());
    }

    impl TestDir {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir()
                .join(format!("vgd-music-archive-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn track() -> Track {
        Track {
            artist: "Artist".into(),
            title: "Title".into(),
            key: "test:1".into(),
            ..Default::default()
        }
    }

    #[test]
    fn cascade_suppresses_only_identical_consecutive_attempts() {
        let mut dl = Downloader::new(
            crate::settings::Settings::default(),
            std::sync::Arc::new(|_| {}),
            std::sync::Arc::new(|_| {}),
        );
        dl.cascade("youtube", "failed", "timeout\nextra detail");
        dl.cascade("youtube", "failed", "timeout\nanother detail");
        assert_eq!(dl.p.cascade.len(), 1);
        dl.cascade("youtube", "skipped", "timeout");
        dl.cascade("youtube", "failed", "timeout");
        assert_eq!(dl.p.cascade.len(), 3);
        assert_eq!(dl.p.cascade[0].reason, "timeout");
    }

    #[test]
    fn batch_legacy_files_stay_review_on_restart_and_ordinary_retry() {
        use crate::queue::batch::{Batch, Journal, ScopeLock, Status};
        let dir = TestDir::new("batch-legacy-review");
        let tracks: Vec<_> = (0..2959)
            .map(|i| Track {
                key: format!("fixture:{i}"),
                title: format!("Song {i:04}"),
                ..track()
            })
            .collect();
        for t in &tracks[..2389] {
            std::fs::write(dir.0.join(format!("Artist - {}.flac", t.title)), b"fixture").unwrap();
        }
        let profile = dir.0.join("db");
        for _ in 0..2 {
            let db = crate::db::Db::open_in(&profile).unwrap();
            let view = Batch::default();
            let lease = ScopeLock::acquire_in(&profile, "legacy", || Ok(())).unwrap();
            let journal = Journal::begin(&db, view.clone(), lease, "legacy", &tracks, false).unwrap();
            let existing = existing_tracks(&dir.0);
            let todo: Vec<_> = tracks.iter().enumerate().filter_map(|(i, t)| {
                let paths = existing.get(&track_key(&t.artist, &t.title));
                batch_needs_download(&journal, i, paths, None, Some("flac"), false).then_some(i)
            }).collect();
            assert_eq!(todo, (2389..2959).collect::<Vec<_>>());
            let totals = view.totals().unwrap();
            assert_eq!((totals.successful, totals.missing, totals.pending), (0, 2389, 570));
            assert!(view.rows()[..2389].iter().all(|r| r.status == Status::Review && r.attempts == 0));
        }
        assert_eq!(existing_tracks(&dir.0).values().map(Vec::len).sum::<usize>(), 2389);
        assert_eq!(std::fs::read(dir.0.join("Artist - Song 0000.flac")).unwrap(), b"fixture");
    }

    #[test]
    fn batch_force_is_separate_from_retry_and_altered_files_require_review() {
        use crate::queue::batch::{Batch, Journal, ScopeLock, Status};
        let dir = TestDir::new("batch-explicit-force");
        let db = crate::db::Db::open_in(&dir.0).unwrap();
        let album = dir.0.join("album");
        std::fs::create_dir(&album).unwrap();
        let path = album.join("Artist - Title.flac");
        std::fs::write(&path, b"old").unwrap();
        let files = vec![path.clone()];
        let tracks = [track()];
        for (run, requested) in [false, true, false, false].into_iter().enumerate() {
            let force = effective_force(requested, false);
            let view = Batch::default();
            let lease = ScopeLock::acquire_in(&dir.0, "force", || Ok(())).unwrap();
            let j = Journal::begin(&db, view.clone(), lease, "force", &tracks, force).unwrap();
            let planned = batch_needs_download(&j, 0, Some(&files), Some(&album), None, force);
            assert_eq!(planned, requested);
            match run {
                1 => j.record(0, Status::Saved, "fixture", Some(&path)),
                2 => {
                    assert_eq!(view.rows()[0].status, Status::Verified);
                    std::fs::write(&path, b"new").unwrap();
                }
                _ => assert_eq!(view.rows()[0].status, Status::Review),
            }
        }
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
    }

    #[test]
    fn batch_parallel_scopes_serialize_reordered_history_and_allow_cancellation() {
        use crate::queue::batch::{Batch, Journal, ScopeLock, Status};
        use std::{sync::mpsc, time::Duration};
        let dir = TestDir::new("batch-scope-lock");
        let profile = &dir.0;
        let db = crate::db::Db::open_in(profile).unwrap();
        let mut tracks = [track(), Track { key: "test:2".into(), title: "Other".into(), ..track() }];
        let file = profile.join("fixture");
        std::fs::write(&file, b"synthetic").unwrap();
        let first = Journal::begin(&db, Batch::default(),
            ScopeLock::acquire_in(profile, "same", || Ok(())).unwrap(),
            "same", &tracks, false).unwrap();
        tracks.reverse();
        std::thread::scope(|s| {
            let (send, receive) = mpsc::channel();
            let tracks = &tracks;
            let waiter = s.spawn(move || {
                let connection = crate::db::Db::open_in(profile).unwrap();
                let mut checks = 0;
                let lease = ScopeLock::acquire_in(profile, "same", || {
                    checks += 1;
                    if checks == 2 { send.send(()).unwrap(); }
                    if checks > 100 { return Err(DlError::Cancelled(String::new())); }
                    Ok(())
                }).unwrap();
                let view = Batch::default();
                let second = Journal::begin(&connection, view.clone(), lease, "same", tracks, false).unwrap();
                assert!(!second.reuse(0));
                assert!(second.reuse(1));
                assert_eq!(view.rows()[1].status, Status::Verified);
                second.record(0, Status::Timeout, "fixture", None);
            });
            receive.recv_timeout(Duration::from_secs(5)).unwrap();
            let mut checks = 0;
            let cancelled = ScopeLock::acquire_in(profile, "same", || {
                checks += 1;
                if checks > 1 { Err(DlError::Cancelled(String::new())) } else { Ok(()) }
            });
            assert!(matches!(cancelled, Err(DlError::Cancelled(_))));
            let other = Journal::begin(&db, Batch::default(),
                ScopeLock::acquire_in(profile, "different", || Ok(())).unwrap(),
                "different", tracks, false).unwrap();
            other.record(0, Status::Denied, "fixture", None);
            first.record(0, Status::Saved, "fixture", Some(&file));
            assert!(!waiter.is_finished());
            drop(first);
            waiter.join().unwrap();
        });
        drop(db);
        let reopened = crate::db::Db::open_in(profile).unwrap();
        let recent: std::collections::HashMap<_, _> = Batch::recent(&reopened).unwrap().into_iter().collect();
        let rows = recent["same"].rows();
        assert_eq!(rows[0].title, tracks[0].display());
        assert_eq!(rows[0].status, Status::Timeout);
        assert_eq!(rows[1].title, tracks[1].display());
        assert_eq!(rows[1].status, Status::Verified);
        assert_eq!(recent["different"].rows()[0].status, Status::Denied);
    }

    fn publication_fixture(root: &Path, album: &str, source: &str, size: usize, queued: bool,
                           audio: &[u8], lyrics: bool, calls: Arc<std::sync::atomic::AtomicUsize>) -> Downloader {
        let mut s = Settings::default();
        s.out_dir = root.to_string_lossy().into_owned();
        s.music_out_dir = root.join("outputs").to_string_lossy().into_owned();
        s.source_log = false;
        s.music_numbers = false;
        s.lyrics = false;
        s.lyrics_lrc = lyrics;
        let mut t = track();
        t.source = Some(format!("fixture:{source}"));
        t.key = "deezer:12345".into();
        let list = MusicList { name:album.into(),service:"fixture".into(),single:size==0,
            tracks:vec![t;size.max(1)],..Default::default() };
        let mut dl = dl_for_test(s);
        if queued { dl.batch = Some(Default::default()); }
        dl.set_subscription_run(false);
        dl.opts.music_preset = Some(MusicPreset::HiRes);
        let audio = audio.to_owned();
        let text = source.to_owned();
        dl.music_fixture = Some(Arc::new(MusicFixture {
            list,
            start:Box::new(move || { calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst); Ok(()) }),
            fetch:Box::new(move |_, stage| {
                let path = stage.join("Artist - Title.flac");
                std::fs::write(&path, &audio).unwrap();
                Ok((Got {path,from:"fixture".into(),url:String::new()},crate::media::AudioQuality {
                    bit_depth:24,sample_rate:96000,padded:false,upsampled:false }))
            }),
            fallback:Box::new(|_| panic!("unexpected fallback")),
            finalize:Box::new(move |p| {
                if lyrics { std::fs::write(p.with_extension("lrc"), &text).unwrap(); }
                Ok(())
            }),
        }));
        dl
    }

    fn synthetic_flac(dir: &Path, seed: u32) -> Vec<u8> {
        let path = dir.join(format!("noise-{seed}.flac"));
        let result = crate::media::command_output(
            crate::appinfo::command(crate::appinfo::tool("ffmpeg"))
                .args(["-nostdin", "-v", "error", "-f", "lavfi", "-i",
                    &format!("anoisesrc=duration=1:sample_rate=96000:seed={seed}"), "-c:a", "flac"])
                .arg(&path), std::time::Duration::from_secs(15), None).unwrap();
        assert!(result.status.success());
        std::fs::read(path).unwrap()
    }

    #[test]
    fn publication_run_proven_sibling_single_cli_list_numbers_and_stale_lrc() {
        use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
        let root = TestDir::new("r3-donor");
        let a = synthetic_flac(&root.0, 10);
        let calls = Arc::new(AtomicUsize::new(0));
        let build = |name, size, queued| publication_fixture(&root.0, name, "A", size, queued, &a, true, calls.clone());
        let url = "vgdlist:QA";
        let donor = PathBuf::from(&build("Donor", 1, false).run(url).unwrap()[0]);
        for (album, size, queued) in [("Artist",0,true), ("CLI",2,false), ("Batch",2,true)] {
            let mut dl = build(album,size,queued);
            let result = dl.run(url).unwrap();
            assert_eq!(result.len(), 1, "{album}");
            let path = PathBuf::from(&result[0]);
            assert_eq!(path,root.0.join("outputs").join(album).join("Artist - Title.flac"));
            assert_eq!(std::fs::read(&path).unwrap(), a);
            assert_eq!(std::fs::read(path.with_extension("lrc")).unwrap(), b"A");
            if let Some(view) = &dl.batch { dl.batch = Some(view.retry_view()); }
            dl.run(url).unwrap();
            assert!(!path.with_file_name("Artist - Title (2).flac").exists());
        }
        let mut numbered = build("Numbered",2,false);
        numbered.s.music_numbers = true;
        let results = numbered.run(url).unwrap();
        assert_eq!(results.len(),2);
        for n in ["01", "02"] {
            let p = root.0.join("outputs/Numbered").join(format!("{n} - Artist - Title.flac"));
            assert_eq!(std::fs::read(&p).unwrap(), a);
            assert_eq!(std::fs::read(p.with_extension("lrc")).unwrap(), b"A");
        }
        assert_eq!(calls.load(SeqCst),1);
        let lrc = donor.with_extension("lrc");
        std::fs::write(&lrc, b"user changed it").unwrap();
        assert!(build("Donor",1,false).run(url).is_err());
        assert_eq!(std::fs::read(&lrc).unwrap(), b"user changed it");
        assert_eq!(calls.load(SeqCst),1);
    }

    #[test]
    fn publication_run_admitted_single_metadata_drift_after_commit_cancel() {
        use std::sync::atomic::{AtomicBool,AtomicUsize,Ordering::SeqCst};
        let root = TestDir::new("r4-single-drift");
        let a = synthetic_flac(&root.0,41);
        let calls = Arc::new(AtomicUsize::new(0));
        let build = || publication_fixture(&root.0,"Single","A",0,true,&a,true,calls.clone());
        let url = "vgdlist:QA-r4-single";
        let mut first = build();
        let admitted = &mut Arc::get_mut(first.music_fixture.as_mut().unwrap()).unwrap().list.tracks[0];
        admitted.duration = Some(180.0);
        let original_track = admitted.clone();
        let view = first.batch.as_ref().unwrap().clone();
        let cancel = first.cancel_handle();
        let path = root.0.join("outputs").join("Artist").join("Artist - Title.flac");
        let committed = path.clone();
        let seen = Arc::new(AtomicBool::new(false));
        let seen_by_log = seen.clone();
        // Observable callback after the worker completed the owned pair
        // commit, before run_music returns its final result.
        first.log = Arc::new(move |_| {
            if committed.is_file() && committed.with_extension("lrc").is_file() {
                seen_by_log.store(true,SeqCst);
                cancel.request_cancel();
            }
        });
        assert!(matches!(first.run(url),Err(DlError::Cancelled(_))));
        assert!(seen.load(SeqCst));
        let saved = pair_hash(&path).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(),a);
        assert_eq!(std::fs::read(path.with_extension("lrc")).unwrap(),b"A");
        let policy = first.publication_policy(&view.1);
        let profile = crate::appinfo::data_dir().join("source-ledger");
        let receipt = Publication::receipt(&profile,&Publication::key(path.parent().unwrap(),&original_track,None,&policy));
        let original_receipt = std::fs::read(&receipt).unwrap();
        let mut retry = build();
        retry.batch = Some(view.retry_view());
        Arc::get_mut(retry.music_fixture.as_mut().unwrap()).unwrap().list.tracks[0].duration = Some(180.05);
        assert_eq!(retry.run(url).unwrap(),vec![path.to_string_lossy().into_owned()]);
        assert_eq!(calls.load(SeqCst),1,"same admitted retry called a provider");
        assert_eq!(pair_hash(&path).unwrap(),saved);
        assert_eq!(std::fs::read(&receipt).unwrap(),original_receipt);
        assert!(!path.with_file_name("Artist - Title (2).flac").exists());
        assert!(!path.with_file_name("Artist - Title (2).lrc").exists());
        assert_eq!(std::fs::read_dir(path.parent().unwrap()).unwrap().count(),2);
    }

    #[test]
    fn publication_run_admitted_collection_metadata_drift_partial_retry() {
        use crate::queue::batch::Status;
        use std::sync::atomic::{AtomicUsize,Ordering::SeqCst};
        let root = TestDir::new("r4-partial-drift");
        let a = synthetic_flac(&root.0,42);
        let calls = Arc::new(AtomicUsize::new(0));
        let build = || {
            let mut dl = publication_fixture(&root.0,"Mix","A",2,true,&a,true,calls.clone());
            dl.opts.music_folder_layout = Some(MusicFolderLayout::ArtistAlbum);
            let tracks = &mut Arc::get_mut(dl.music_fixture.as_mut().unwrap()).unwrap().list.tracks;
            for (i,t) in tracks.iter_mut().enumerate() {
                t.key = format!("deezer:{}",12345+i);
                t.source = Some(format!("fixture:occurrence-{i}"));
                t.album = format!("Album {i}");
                t.duration = Some(180.0);
            }
            dl
        };
        let url = "vgdlist:QA-r4-collection";
        let mut first = build();
        let view = first.batch.as_ref().unwrap().clone();
        let counter = calls.clone();
        Arc::get_mut(first.music_fixture.as_mut().unwrap()).unwrap().start = Box::new(move || {
            if counter.fetch_add(1,SeqCst)==0 { Ok(()) }
            else { Err(DlError::Deferred {retry_after:Some(1)}) }
        });
        assert!(matches!(first.run(url),Err(DlError::Deferred {..})));
        let rows = view.rows();
        assert_eq!(rows.len(),2);
        let saved = rows.iter().position(|r| r.status == Status::Saved).unwrap();
        assert_eq!(rows[1-saved].status,Status::Pending);
        assert_eq!(view.totals().unwrap().successful,1);
        let original = root.0.join("outputs/Artist").join(format!("Album {saved}")).join("Artist - Title.flac");
        let pair = pair_hash(&original).unwrap();
        let original_track = first.music_fixture.as_ref().unwrap().list.tracks[saved].clone();
        let policy = first.publication_policy(&view.1);
        let profile = crate::appinfo::data_dir().join("source-ledger");
        let receipt = Publication::receipt(&profile,&Publication::key(original.parent().unwrap(),&original_track,None,&policy));
        let original_receipt = std::fs::read(&receipt).unwrap();
        let mut retry = build();
        retry.batch = Some(view.retry_view());
        Arc::get_mut(retry.music_fixture.as_mut().unwrap()).unwrap().list.tracks[saved].duration = Some(180.05);
        retry.run(url).unwrap();
        let new_view = retry.batch.as_ref().unwrap();
        assert_eq!(new_view.totals().unwrap().successful,2);
        assert_eq!(new_view.rows()[saved].status,Status::Verified);
        assert_eq!(new_view.rows()[1-saved].status,Status::Saved);
        assert_eq!(calls.load(SeqCst),3,"only previously deferred occurrence should fetch");
        assert_eq!(pair_hash(&original).unwrap(),pair);
        assert_eq!(std::fs::read(&receipt).unwrap(),original_receipt);
        for i in 0..2 {
            let dir = root.0.join("outputs/Artist").join(format!("Album {i}"));
            let path = dir.join("Artist - Title.flac");
            assert_eq!(std::fs::read(&path).unwrap(),a);
            assert_eq!(std::fs::read(path.with_extension("lrc")).unwrap(),b"A");
            assert_eq!(std::fs::read_dir(&dir).unwrap().count(),2);
        }
    }

    #[test]
    fn publication_run_admission_drift_conflicts_distinct_identity_force() {
        use std::sync::atomic::{AtomicUsize,Ordering::SeqCst};
        let root = TestDir::new("r4-identity-force");
        let a = synthetic_flac(&root.0,43);
        let b = synthetic_flac(&root.0,44);
        let calls = Arc::new(AtomicUsize::new(0));
        let build = |source:&str| {
            let mut dl = publication_fixture(&root.0,"Single",source,0,true,
                if source=="A" {&a} else {&b},true,calls.clone());
            let t = &mut Arc::get_mut(dl.music_fixture.as_mut().unwrap()).unwrap().list.tracks[0];
            t.duration = Some(180.0);
            t.isrc = Some(if source=="A" {"USQAA2600001"} else {"USQAA2600002"}.into());
            if source=="B" {t.key = "deezer:12346".into();}
            dl
        };
        let url = "vgdlist:QA-r4-variant";
        let mut first = build("A");
        let original = PathBuf::from(&first.run(url).unwrap()[0]);
        let view = first.batch.as_ref().unwrap().clone();
        let pair = pair_hash(&original).unwrap();
        for change in 0..5 {
            let mut conflict = build(if change==0 {"B"} else {"A"});
            conflict.batch = Some(view.retry_view());
            let t = &mut Arc::get_mut(conflict.music_fixture.as_mut().unwrap()).unwrap().list.tracks[0];
            match change {
                1 => t.isrc = Some("USQAA2600999".into()),
                2 => t.title = "Title (Remix)".into(),
                3 => conflict.opts.verify_audio = Some(!conflict.verify_audio_on()),
                4 => conflict.opts.force_redownload = true,
                _ => {}
            }
            assert!(conflict.run(url).is_err(),"unexpected same-admission change {change}");
            assert_eq!(pair_hash(&original).unwrap(),pair);
            assert_eq!(calls.load(SeqCst),1);
            assert_eq!(std::fs::read_dir(original.parent().unwrap()).unwrap().count(),2);
        }
        let other = PathBuf::from(&build("B").run(url).unwrap()[0]);
        assert_ne!(other,original);
        assert_eq!(std::fs::read(&other).unwrap(),b);
        assert_eq!(std::fs::read(other.with_extension("lrc")).unwrap(),b"B");
        assert_eq!(build("A").run(url).unwrap(),vec![original.to_string_lossy().into_owned()]);
        assert_eq!(calls.load(SeqCst),2);
        let mut force = build("A");
        force.opts.force_redownload = true;
        let forced = PathBuf::from(&force.run(url).unwrap()[0]);
        assert_ne!(forced,original);
        assert_ne!(forced,other);
        let mut retry = build("A");
        retry.batch = Some(force.batch.as_ref().unwrap().retry_view());
        Arc::get_mut(retry.music_fixture.as_mut().unwrap()).unwrap().list.tracks[0].duration = Some(180.05);
        assert_eq!(retry.run(url).unwrap(),vec![forced.to_string_lossy().into_owned()]);
        assert_eq!(calls.load(SeqCst),3);
        assert_eq!(pair_hash(&original).unwrap(),pair);
        assert_eq!(pair_hash(&forced).unwrap(),pair);
        assert_eq!(std::fs::read_dir(original.parent().unwrap()).unwrap().count(),6);
    }

    #[test]
    fn publication_run_a_b_a_source_policy_and_forced_retry() {
        use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
        let root = TestDir::new("r3-variants");
        let a = synthetic_flac(&root.0, 11);
        let b = synthetic_flac(&root.0, 12);
        for (name,size,queued) in [("single",0,true), ("cli",1,false), ("journal",1,true)] {
            let dir = root.0.join(name);
            let calls = Arc::new(AtomicUsize::new(0));
            let build = |source,lyrics| publication_fixture(&dir,"Same",source,size,queued,
                if source=="A" { &a } else { &b },lyrics,calls.clone());
            let url = "vgdlist:QA";
            let original = PathBuf::from(&build("A",true).run(url).unwrap()[0]);
            let other = PathBuf::from(&build("B",true).run(url).unwrap()[0]);
            assert_ne!(original,other);
            assert_eq!(std::fs::read(&other).unwrap(),b);
            assert_eq!(std::fs::read(other.with_extension("lrc")).unwrap(), b"B");
            build("A",true).run(url).unwrap();
            assert_eq!(calls.load(SeqCst),2);
            let dry = PathBuf::from(&build("A",false).run(url).unwrap()[0]);
            assert_ne!(dry, original);
            assert!(!dry.with_extension("lrc").exists());
            let mut processed = build("A",true);
            processed.opts.verify_audio = Some(!processed.verify_audio_on());
            let changed = PathBuf::from(&processed.run(url).unwrap()[0]);
            assert_ne!(changed,original);
            build("A",true).run(url).unwrap();
            assert_eq!(calls.load(SeqCst),4);
            if queued {
                let mut forced = build("A",true);
                forced.opts.force_redownload = true;
                let copy = PathBuf::from(&forced.run(url).unwrap()[0]);
                assert_ne!(copy, original);
                forced.opts.force_redownload = false;
                forced.batch = Some(forced.batch.as_ref().unwrap().retry_view());
                forced.run(url).unwrap();
                assert_eq!(calls.load(SeqCst),5);
                assert_eq!(std::fs::read(copy).unwrap(),a);
            }
            assert_eq!(std::fs::read(&original).unwrap(),a);
            assert_eq!(std::fs::read(original.with_extension("lrc")).unwrap(),b"A");
        }
    }

    #[test]
    fn publication_copy_partial_and_directory_lock_cancellation() {
        let root = TestDir::new("r3-copy-cut");
        let profile = root.0.join("profile");
        let src = root.0.join("input.flac");
        std::fs::write(&src,vec![42u8; 200000]).unwrap();
        std::fs::write(src.with_extension("lrc"),b"lyrics").unwrap();
        let hash = pair_hash(&src).unwrap();
        for point in [0,1,2,5] {
            let out = root.0.join(format!("out-{point}"));
            std::fs::create_dir(&out).unwrap();
            let acquire = || Publication::acquire(&profile,&out,&track(),None,"copy",|| Ok(())).unwrap();
            let owner = acquire();
            let cancel = super::super::CancelHandle::default();
            let result = copy_track(&src,&out,&track(),None,&owner,&hash,&cancel,&mut |at| {
                if at == point {
                    if at == 2 { return Err(conflict()); }
                    cancel.request_cancel();
                }
                Ok(())
            });
            match point {
                0 | 5 => {
                    assert!(matches!(result,Err(DlError::Cancelled(_))));
                    assert!(!owner.barrier.exists() && !owner.receipt.exists());
                    assert_eq!(std::fs::read_dir(&out).unwrap().count(),0);
                }
                1 => assert_eq!(pair_hash(&result.unwrap()).unwrap(),hash),
                _ => {
                    assert!(result.is_err());
                    assert!(owner.barrier.exists());
                    drop(owner);
                    assert!(acquire().resume().is_err());
                    assert_eq!(std::fs::read(out.join("Artist - Title.lrc")).unwrap(),b"lyrics");
                    assert_eq!(std::fs::read_dir(&out).unwrap().count(),1);
                }
            }
        }
        assert_eq!(pair_hash(&src).unwrap(),hash);
    }

    #[test]
    fn publication_run_cancel_while_directory_locked() {
        use std::time::{Duration,Instant};
        let root = TestDir::new("r3-cancel");
        let audio = synthetic_flac(&root.0,13);
        let mut dl = publication_fixture(&root.0,"Album","A",0,true,&audio,true,Default::default());
        let cancel = dl.cancel_handle();
        let out = root.0.join("outputs/Artist");
        std::fs::create_dir_all(&out).unwrap();
        let profile = crate::appinfo::data_dir().join("source-ledger");
        let scope = format!("publish:{:?}",out.canonicalize().unwrap());
        let lock = crate::queue::batch::ScopeLock::acquire_in(&profile,&scope,|| Ok(())).unwrap();
        let t = &dl.music_fixture.as_ref().unwrap().list.tracks[0];
        let policy = dl.publication_policy(&dl.batch.as_ref().unwrap().1);
        let receipt = Publication::receipt(&profile,&Publication::key(&out,t,None,&policy));
        let barrier = Publication::barrier(&profile,&out,t,None,&policy);
        let (tx,rx) = std::sync::mpsc::channel();
        Arc::get_mut(dl.music_fixture.as_mut().unwrap()).unwrap().finalize = Box::new(move |path| {
            std::fs::write(path.with_extension("lrc"), b"mine").unwrap();
            tx.send(()).unwrap();
            Ok(())
        });
        let (done,result) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || { let _ = done.send(dl.run("vgdlist:QA")); });
        rx.recv_timeout(Duration::from_secs(15)).unwrap();
        std::thread::sleep(Duration::from_millis(500));
        assert!(!worker.is_finished());
        let start = Instant::now();
        cancel.request_cancel();
        let response = result.recv_timeout(Duration::from_secs(4));
        drop(lock);
        worker.join().unwrap();
        assert!(matches!(response,Ok(Err(DlError::Cancelled(_)))));
        assert!(start.elapsed() < Duration::from_secs(4));
        assert!(!receipt.exists() && !barrier.exists());
        assert_eq!(std::fs::read_dir(&out).unwrap().count(),0);
    }

    #[test]
    fn publication_copy_and_download_race_one_stem() {
        let root = TestDir::new("r3-copy-race");
        let out = root.0.join("album");
        std::fs::create_dir(&out).unwrap();
        let src = root.0.join("source.flac");
        std::fs::write(&src,b"donor").unwrap();
        std::fs::write(src.with_extension("lrc"),b"original").unwrap();
        let hash = pair_hash(&src).unwrap();
        let stage = create_hires_stage_dir(&out,"download").unwrap();
        let audio = stage.join("Artist - Title.mp3");
        std::fs::write(&audio,b"other").unwrap();
        std::fs::write(audio.with_extension("lrc"),b"alternate").unwrap();
        let download = pair_hash(&audio).unwrap();
        let gate = std::sync::Barrier::new(2);
        let cancel = super::super::CancelHandle::default();
        std::thread::scope(|s| {
            let a = s.spawn(|| {
                let owner = Publication::acquire(&root.0,&out,&track(),None,"copy",|| Ok(())).unwrap();
                gate.wait();
                copy_track(&src,&out,&track(),None,&owner,&hash,&cancel,&mut |_| Ok(())).unwrap()
            });
            let b = s.spawn(|| {
                let owner = Publication::acquire(&root.0,&out,&track(),None,"download",|| Ok(())).unwrap();
                gate.wait();
                publish_job(&audio,&out,&owner,&cancel,&mut |_| Ok(())).unwrap()
            });
            let (a,b) = (a.join().unwrap(),b.join().unwrap());
            assert_ne!(a.file_stem(),b.file_stem());
            assert_eq!(pair_hash(&a).unwrap(),hash);
            assert_eq!(pair_hash(&b).unwrap(),download);
            assert_eq!(pair_hash(&src).unwrap(),hash);
        });
    }

    #[test]
    fn publication_crash_cuts_never_claim_foreign_pairs() {
        let root = TestDir::new("cuts");
        for cut in 0..=4 {
            let out = root.0.join(format!("out-{cut}"));
            std::fs::create_dir(&out).unwrap();
            let stage = create_hires_stage_dir(&out, "attempt").unwrap();
            let src = stage.join("same.flac");
            let dst = out.join("same.flac");
            std::fs::write(&src, b"bytes").unwrap();
            std::fs::write(src.with_extension("lrc"), b"lyrics").unwrap();
            let acquire = || Publication::acquire(&root.0, &out, &track(), None, "job B", || Ok(())).unwrap();
            let owner = acquire();
            assert!(publish_checked(&src, &out, Some(&owner), &mut |at|
                if at == cut { Err(conflict()) } else { Ok(()) }).is_err());
            drop(owner);
            if cut == 1 {
                // A different job wins the same name with exactly the same bytes.
                let a = Publication::acquire(&root.0, &out, &track(), None, "job A", || Ok(())).unwrap();
                assert_eq!(publish_once(&src, &out, Some(&a)).unwrap(), dst);
            }
            let again = acquire();
            if (1..=3).contains(&cut) {
                let fresh = Publication::acquire(&root.0, &out, &track(), None, "fresh\njob B", || Ok(())).unwrap();
                assert!(fresh.resume().is_err());
            }
            match cut {
                0 => assert!(again.resume().unwrap().is_none()),
                4 => {
                    assert_eq!(again.resume().unwrap(), Some(dst.clone()));
                    std::fs::write(dst.with_extension("lrc"), b"user").unwrap();
                    assert!(again.resume().is_err());
                    assert!(publish_once(&src, &out, Some(&again)).is_err());
                    assert_eq!(std::fs::read(dst.with_extension("lrc")).unwrap(), b"user");
                }
                _ => assert!(again.resume().is_err()),
            }
            if cut != 0 && cut != 2 { assert_eq!(std::fs::read(dst).unwrap(), b"bytes"); }
            assert!(!out.join("same (2).flac").exists());
        }
    }

    #[test]
    fn publication_distinct_jobs_formats_orphans_and_versions() {
        let root = TestDir::new("versions");
        let out = root.0.join("album");
        std::fs::create_dir(&out).unwrap();
        std::fs::write(out.join("track.lrc"), b"user").unwrap();
        let run = |policy: &str, ext: &str| {
            let owner = Publication::acquire(&root.0, &out, &track(), None, policy, || Ok(())).unwrap();
            if let Some(p) = owner.resume().unwrap() { return p; }
            let stage = create_hires_stage_dir(&out, "version").unwrap();
            let src = stage.join(format!("track.{ext}"));
            std::fs::write(&src, policy).unwrap();
            if ext != "mp3" { std::fs::write(src.with_extension("lrc"), policy).unwrap(); }
            let p = publish_once(&src, &out, Some(&owner)).unwrap();
            std::fs::remove_dir(stage).unwrap();
            p
        };
        let a = run("original", "mp3");
        assert_eq!(a, out.join("track (2).mp3"));
        std::thread::scope(|s| {
            let remix = s.spawn(|| run("remix", "flac"));
            let edit = s.spawn(|| run("edit", "wav"));
            let r = remix.join().unwrap();
            let e = edit.join().unwrap();
            assert_ne!(r.file_stem(), e.file_stem());
            for (p, bytes) in [(r, b"remix".as_slice()), (e, b"edit".as_slice())] {
                assert_eq!(std::fs::read(&p).unwrap(), bytes);
                assert_eq!(std::fs::read(p.with_extension("lrc")).unwrap(), bytes);
            }
        });
        assert_eq!(run("original", "mp3"), a);
        assert_eq!(std::fs::read(out.join("track.lrc")).unwrap(), b"user");
        assert_eq!(std::fs::read_dir(out).unwrap().count(), 6);
        let mut dl = dl_for_test(Settings::default());
        let policy = dl.publication_policy("same");
        dl.opts.allow_variants = Some(!dl.allow_variants_on());
        assert_ne!(policy, dl.publication_policy("same"));
        let policy = dl.publication_policy("same");
        dl.opts.lyrics_lrc = Some(!dl.lyrics_on());
        assert_ne!(policy, dl.publication_policy("same"));
    }

    #[test]
    fn publication_tournament_refuses_external_winner() {
        let root = TestDir::new("outside");
        let p = root.0.join("foreign.flac");
        std::fs::write(&p, b"foreign").unwrap();
        std::fs::write(p.with_extension("lrc"), b"user").unwrap();
        let t = track();
        let ledger = TrackLedger::open_in(&root.0, &t);
        let mut dl = dl_for_test(Settings::default());
        let r = dl.rank_hires_sources(&t, &root.0, vec!["telegram"], &ledger, |_, _, _|
            Ok((Got {path:p.clone(), from:"fixture".into(),url:String::new()},
                crate::media::AudioQuality { bit_depth:24, sample_rate:96000, padded:false, upsampled:false })));
        assert!(r.is_err());
        assert_eq!(std::fs::read(&p).unwrap(), b"foreign");
        assert_eq!(std::fs::read(p.with_extension("lrc")).unwrap(), b"user");
    }

    #[test]
    fn publication_run_single_retry_cancel_fallback_force_and_batch() {
        use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
        let root = TestDir::new("admission");
        let make = |name: &str, codec: &str| {
            let path = root.0.join(name);
            let result = crate::media::command_output(
                crate::appinfo::command(crate::appinfo::tool("ffmpeg"))
                    .args(["-nostdin", "-v", "error", "-f", "lavfi", "-i",
                           "anoisesrc=duration=1:sample_rate=44100:seed=9", "-c:a", codec])
                    .arg(&path), std::time::Duration::from_secs(15), None).unwrap();
            assert!(result.status.success());
            std::fs::read(path).unwrap()
        };
        let flac = make("synth.flac", "flac");
        let mp3 = make("synth.mp3", "libmp3lame");
        for mode in ["desktop", "cli", "fallback", "batch"] {
            let out = root.0.join(mode);
            let mut s = Settings::default();
            s.out_dir = root.0.to_string_lossy().into_owned();
            s.music_out_dir = out.to_string_lossy().into_owned();
            s.source_log = false;
            s.music_numbers = false;
            let mut t = track();
            t.key = format!("deezer:{}", rand_u64());
            let batch = mode == "batch";
            let fallback = mode == "fallback";
            let list = MusicList { name: "Mix".into(), service: "fixture".into(),
                tracks: vec![t; if batch { 6 } else { 1 }], single: !batch, ..Default::default() };
            let url = "https://www.deezer.com/track/123";
            let mut q = crate::queue::Queue::new(s.clone(), Arc::new(|_| {}));
            let id = q.add(url.into(), Default::default(), None, None);
            let mut dl = dl_for_test(s);
            if mode != "cli" { dl.batch = Some(q.job(id).unwrap().batch.clone()); }
            dl.opts.music_preset = Some(MusicPreset::HiRes);
            dl.opts.no_flac_action = Some(NoFlacAction::BestLossy);
            let attempts = Arc::new(AtomicUsize::new(0));
            let calls = Arc::new(AtomicUsize::new(0));
            let count = calls.clone();
            let runs = attempts.clone();
            let audio = flac.clone();
            let lossy = mp3.clone();
            let finalized = Arc::new(AtomicUsize::new(0));
            let counter = finalized.clone();
            let attempted = Arc::new(std::sync::Mutex::new(PathBuf::new()));
            let saved = attempted.clone();
            dl.music_fixture = Some(Arc::new(MusicFixture {
                list,
                start: Box::new(move || {
                    let n = runs.fetch_add(1, SeqCst);
                    if n == 0 { return fail("connection reset"); }
                    Ok(())
                }),
                fetch: Box::new(move |kind, stage| {
                        count.fetch_add(1, SeqCst);
                        if fallback || kind == "mock-c" { return fail("fixture rejected"); }
                        let path = stage.join("Artist - Title.flac");
                        std::fs::write(&path, if kind == "mock-f" { audio.as_slice() } else { b"discard" }).unwrap();
                        let q = crate::media::AudioQuality {
                            bit_depth: if kind == "mock-f" {24} else {16},
                            sample_rate: if kind == "mock-f" {96000} else {44100},
                            padded: false, upsampled: false,
                        };
                        Ok((Got {path, from:kind.into(),url:String::new()}, q))
                }),
                fallback: Box::new(move |dir| {
                    assert!(fallback);
                    let path = dir.join("Artist - Title.mp3");
                    std::fs::write(&path, &lossy).unwrap();
                    Ok(Got {path, from:"lossy".into(),url:String::new()})
                }),
                finalize: Box::new(move |path| {
                    assert!(path.parent().unwrap().file_name().unwrap().to_string_lossy().starts_with(".vgd-hires-"));
                    *saved.lock().unwrap() = path.to_owned();
                    std::fs::write(path.with_extension("lrc"), b"timestamp").unwrap();
                    match counter.fetch_add(1, SeqCst) {
                        0 if mode == "desktop" => Err(DlError::Cancelled("cancel".into())),
                        0 if mode == "cli" => fail("connection reset"),
                        _ => Ok(()),
                    }
                }),
            }));
            if mode == "desktop" {
                assert!(matches!(dl.run(url), Err(DlError::Cancelled(_))));
                let staged = attempted.lock().unwrap().clone();
                assert!(!staged.exists() && !staged.with_extension("lrc").exists());
                assert!(!staged.parent().unwrap().exists());
                assert!(!staged.ancestors().nth(2).unwrap().exists());
                assert!(staged.starts_with(&out), "{staged:?} outside {out:?}");
                assert!(!staged.ancestors().nth(3).unwrap().join("Artist - Title.flac").exists());
                dl.batch = Some(q.job(id).unwrap().batch.retry_view());
            }
            let paths = dl.run(url).unwrap();
            assert_eq!(paths.len(), 1, "{mode}");
            let path = PathBuf::from(&paths[0]);
            assert_eq!(path.file_stem().unwrap(), "Artist - Title");
            assert_eq!(std::fs::read(&path).unwrap(), if fallback {&mp3} else {&flac}.as_slice());
            assert_eq!(std::fs::read(path.with_extension("lrc")).unwrap(), b"timestamp");
            let entries = std::fs::read_dir(path.parent().unwrap()).unwrap()
                .map(|e| e.unwrap().path()).collect::<Vec<_>>();
            assert_eq!(entries.iter().filter(|p| p.extension() == path.extension()).count(), 1);
            assert!(!entries.iter().any(|p| p.is_dir()), "{entries:?}");
            let expected = if mode == "cli" || mode == "desktop" { 2 } else { 1 };
            assert_eq!(attempts.load(SeqCst), expected + 1, "{mode}");
            assert_eq!(finalized.load(SeqCst), expected);
            assert!(calls.load(SeqCst) >= 6);
            if mode == "desktop" {
                assert_eq!(dl.run(url).unwrap(), paths);
                assert_eq!(attempts.load(SeqCst), expected + 1);
                dl.opts.force_redownload = true;
                let id = q.add(url.into(), dl.opts.clone(), None, None);
                dl.batch = Some(q.job(id).unwrap().batch.clone());
                let copy = dl.run(url).unwrap();
                assert_eq!(Path::new(&copy[0]).file_stem().unwrap(), "Artist - Title (2)");
                assert_eq!(std::fs::read(&path).unwrap(), flac);
            }
        }
    }

    #[test]
    fn publication_process_exit_before_journal() {
        const CHILD: &str = "VGD_TEST_PUBLICATION_CHILD_PID";
        let mut t = track();
        t.key = "deezer:123".into();
        let name = "Synthetic.flac";
        if let Ok(pid) = std::env::var(CHILD) {
            let pid = pid.parse::<u32>().unwrap();
            let root = std::env::temp_dir().join(format!("vgd-music-archive-crash-{pid}"));
            let out = root.join("album");
            let owner = Publication::acquire(&root, &out, &t, None, "high", || Ok(())).unwrap();
            let stage = create_hires_stage_dir(&out, "batch").unwrap();
            let src = stage.join(name);
            std::fs::write(&src, b"synthetic").unwrap();
            publish_once(&src, &out, Some(&owner)).unwrap();
            std::fs::remove_dir(stage).unwrap();
            std::process::exit(86);
        }
        let root = TestDir::new("crash");
        let out = root.0.join("album");
        std::fs::create_dir(&out).unwrap();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "downloader::music_dl::tests::publication_process_exit_before_journal"])
            .env(CHILD, std::process::id().to_string()).status().unwrap();
        assert_eq!(status.code(), Some(86));
        let owner = Publication::acquire(&root.0, &out, &t, None, "high", || Ok(())).unwrap();
        assert_eq!(owner.resume().unwrap(), Some(out.join(name)));
        use crate::queue::batch::{Batch, Journal, ScopeLock, Status};
        let db = crate::db::Db::open_in(&root.0).unwrap();
        let view = Batch::default();
        let lease = ScopeLock::acquire_in(&root.0, "restart", || Ok(())).unwrap();
        let j = Journal::begin(&db, view.clone(), lease, "restart", &[t], false).unwrap();
        let restored = owner.resume().unwrap().unwrap();
        j.record(0, Status::Verified, "verified", Some(&restored));
        assert!(j.reuse(0));
        assert_eq!(view.rows()[0].status, Status::Verified);
        assert_eq!(std::fs::read_dir(out).unwrap().count(), 1);
    }

    #[test]
    fn publication_six_workers_restart_and_real_conflicts() {
        let root = TestDir::new("six-workers");
        let profile = root.0.join("profile");
        let output = root.0.join("album");
        std::fs::create_dir(&output).unwrap();
        let mut t = track();
        t.key = "deezer:123".into();
        let name = "Artist - Title.flac";
        let count = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|scope| {
            let jobs: Vec<_> = (0..6).map(|_| scope.spawn(|| {
                let owner = Publication::acquire(&profile, &output, &t, None, "high", || Ok(())).unwrap();
                if let Some(p) = owner.resume().unwrap() { return p; }
                count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let stage = create_hires_stage_dir(&output, "batch").unwrap();
                let src = stage.join(name);
                std::fs::write(&src, b"synthetic A").unwrap();
                let path = publish_once(&src, &output, Some(&owner)).unwrap();
                std::fs::remove_dir(stage).unwrap();
                path
            })).collect();
            for job in jobs { assert_eq!(job.join().unwrap(), output.join(name)); }
        });
        assert_eq!(count.load(std::sync::atomic::Ordering::Relaxed), 1);
        assert_eq!(std::fs::read_dir(&output).unwrap().count(), 1);
        // No journal record yet. Only the durable receipt can identify this file.
        let owner = Publication::acquire(&profile, &output, &t, None, "high", || Ok(())).unwrap();
        assert_eq!(owner.resume().unwrap(), Some(output.join(name)));
        assert!(Publication::acquire(&profile, &output, &t, None, "high",
            || Err(DlError::Cancelled(String::new()))).is_err());
        drop(owner);
        for (album, expected) in [("Other", "Artist - Title (2).flac"), ("Third", "Artist - Title (3).flac")] {
            t.album = album.into();
            let owner = Publication::acquire(&profile, &output, &t, None, "high", || Ok(())).unwrap();
            assert!(owner.resume().unwrap().is_none());
            let stage = create_hires_stage_dir(&output, "batch").unwrap();
            let src = stage.join(name);
            std::fs::write(&src, album).unwrap();
            assert_eq!(publish_once(&src, &output, Some(&owner)).unwrap(), output.join(expected));
            std::fs::remove_dir(stage).unwrap();
        }
        assert_eq!(std::fs::read(output.join(name)).unwrap(), b"synthetic A");
    }

    #[test]
    fn publication_weak_identity_retries_modified_and_lyrics() {
        let root = TestDir::new("weak-retry");
        let profile = root.0.join("state");
        let dir = root.0.join("existing");
        std::fs::create_dir(&dir).unwrap();
        let name = "Artist - Title.flac";
        let old = dir.join(name);
        std::fs::write(&old, b"foreign").unwrap();
        std::fs::write(old.with_extension("lrc"), b"user").unwrap();
        let publish = |bytes: &[u8]| {
            let owner = Publication::acquire(&profile, &dir, &track(), None, "best", || Ok(())).unwrap();
            if let Some(path) = owner.resume().unwrap() { return path; }
            let stage = create_hires_stage_dir(&dir, "batch").unwrap();
            let src = stage.join(name);
            std::fs::write(&src, bytes).unwrap();
            std::fs::write(src.with_extension("lrc"), b"synthetic lyrics").unwrap();
            let path = publish_once(&src, &dir, Some(&owner)).unwrap();
            std::fs::remove_dir(stage).unwrap();
            path
        };
        let second = dir.join("Artist - Title (2).flac");
        for _ in 0..6 { assert_eq!(publish(b"v1"), second); }
        std::fs::write(&second, b"edited").unwrap();
        let owner = Publication::acquire(&profile, &dir, &track(), None, "best", || Ok(())).unwrap();
        assert!(owner.resume().is_err());
        assert_eq!(std::fs::read(&second).unwrap(), b"edited");
        assert_eq!(std::fs::read(&old).unwrap(), b"foreign");
        assert_eq!(std::fs::read(old.with_extension("lrc")).unwrap(), b"user");
    }

    #[test]
    fn publication_tournament_cancel_and_cleanup() {
        let root = TestDir::new("cancel-fallback");
        let t = track();
        let ledger = TrackLedger::open_in(&root.0, &t);
        let mut dl = dl_for_test(Settings::default());
        for _ in 0..6 {
            let result = dl.rank_hires_sources(&t, &root.0, vec!["telegram", "soulseek"], &ledger,
                |_, source, _| if source == "telegram" { fail("fixture rejected") }
                    else { Err(DlError::Cancelled("fixture".into())) });
            assert!(matches!(result, Err(DlError::Cancelled(_))));
            assert_eq!(std::fs::read_dir(&root.0).unwrap().count(), 0);
        }
        let stage = create_hires_stage_dir(&root.0, "test").unwrap();
        let mut guard = TmpFiles::default();
        guard.track_dir(&stage);
        std::fs::write(stage.join("unrelated"), b"keep").unwrap();
        drop(guard);
        assert_eq!(std::fs::read(stage.join("unrelated")).unwrap(), b"keep");
    }

    #[test]
    fn batch_publication_preserves_same_name() {
        let dir = TestDir::new("batch-publish");
        let stage = create_hires_stage_dir(&dir.0, "test").unwrap();
        let name = "artist - title.flac";
        let src = stage.join(name);
        let old = dir.0.join(name);
        std::fs::write(&old, b"first").unwrap();
        std::fs::write(&src, b"second").unwrap();
        let published = publish_batch_file(&src, &dir.0).unwrap();
        assert_ne!(published, old);
        assert_eq!(std::fs::read(old).unwrap(), b"first");
        assert_eq!(std::fs::read(published).unwrap(), b"second");
    }

    #[test]
    fn archived_track_with_audio_is_present() {
        let dir = TestDir::new("present");
        let archive = dir.0.join(ARCHIVE);
        std::fs::write(&archive, "test:1\nother:2\n").unwrap();
        std::fs::write(dir.0.join("01 - Artist - Title.flac"), b"audio").unwrap();
        let db = crate::db::Db::open_in(&dir.0.join("_db")).unwrap();
        let scope = crate::db::dir_key(&dir.0).unwrap();
        crate::db::music_archive_migrate_legacy(&db, &scope, &archive).unwrap();

        let keys = vec!["test:1".into(), "other:2".into()];
        let snapshot = crate::db::music_archive_keys(&db, &scope, &keys).unwrap();
        let have = existing_tracks(&dir.0);
        reconcile_archive(&db, &snapshot, &[track()], &have).unwrap();

        assert!(have.contains_key(&track_key("Artist", "Title")));
        assert_eq!(crate::db::music_archive_keys(&db, &scope, &keys).unwrap().len(), 2);
        assert_eq!(
            std::fs::read_to_string(archive).unwrap(),
            "test:1\nother:2\n"
        );
    }

    #[test]
    fn archived_track_without_audio_is_not_present_and_is_pruned() {
        let dir = TestDir::new("deleted");
        let archive = dir.0.join(ARCHIVE);
        std::fs::write(&archive, "test:1\nother:2\n").unwrap();
        let db = crate::db::Db::open_in(&dir.0.join("_db")).unwrap();
        let scope = crate::db::dir_key(&dir.0).unwrap();
        crate::db::music_archive_migrate_legacy(&db, &scope, &archive).unwrap();

        let keys = vec!["test:1".into(), "other:2".into()];
        let snapshot = crate::db::music_archive_keys(&db, &scope, &keys).unwrap();
        let have = existing_tracks(&dir.0);
        reconcile_archive(&db, &snapshot, &[track()], &have).unwrap();

        assert!(!have.contains_key(&track_key("Artist", "Title")));
        assert_eq!(
            crate::db::music_archive_keys(&db, &scope, &keys).unwrap().iter().map(|(key, _)| key.as_str()).collect::<Vec<_>>(),
            ["other:2"]
        );
        assert_eq!(std::fs::read_to_string(archive).unwrap(), "test:1\nother:2\n");
    }

    #[test]
    fn music_archive_sqlite_imports_root_and_playlist_once() {
        let t = TestDir::new("two_scope");
        let root = t.0.join("music");
        let dir = root.join("playlist");
        std::fs::create_dir_all(&dir).unwrap();
        let root_legacy = root.join(ARCHIVE);
        let dir_legacy = dir.join(ARCHIVE);
        std::fs::write(&root_legacy, " root:1 \n\nshared:2\n").unwrap();
        std::fs::write(&dir_legacy, "playlist:1\n shared:2 \n").unwrap();
        let db_path = t.0.join("_db");
        let db = crate::db::Db::open_in(&db_path).unwrap();
        let root_key = crate::db::dir_key(&root).unwrap();
        let dir_key = crate::db::dir_key(&dir).unwrap();
        crate::db::music_archive_migrate_legacy(&db, &root_key, &root_legacy).unwrap();
        crate::db::music_archive_migrate_legacy(&db, &dir_key, &dir_legacy).unwrap();
        let root_rows = crate::db::music_archive_keys(
            &db,
            &root_key,
            &["root:1".into(), "shared:2".into()],
        )
        .unwrap();
        let removed = root_rows.iter().find(|(key, _)| key == "root:1").unwrap().1;
        crate::db::music_archive_remove(&db, &[removed]).unwrap();
        drop(db);
        let db = crate::db::Db::open_in(&db_path).unwrap();
        crate::db::music_archive_migrate_legacy(&db, &root_key, &root_legacy).unwrap();
        crate::db::music_archive_migrate_legacy(&db, &dir_key, &dir_legacy).unwrap();
        let read = |scope: &[u8]| {
            let mut keys = crate::db::music_archive_keys(
                &db,
                scope,
                &["root:1".into(), "shared:2".into(), "playlist:1".into()],
            )
                .unwrap()
                .into_iter().map(|(key, _)| key).collect::<Vec<_>>();
            keys.sort();
            keys
        };
        assert_eq!(read(&root_key), ["shared:2"]);
        assert_eq!(read(&dir_key), ["playlist:1", "shared:2"]);
        assert_eq!(std::fs::read_to_string(root_legacy).unwrap(), " root:1 \n\nshared:2\n");
        assert_eq!(std::fs::read_to_string(dir_legacy).unwrap(), "playlist:1\n shared:2 \n");
    }

    #[test]
    fn music_archive_sqlite_stays_a_journal_not_a_download_decision() {
        let dir = TestDir::new("journal");
        let db = crate::db::Db::open_in(&dir.0.join("_db")).unwrap();
        let scope = crate::db::dir_key(&dir.0).unwrap();
        let t = track();
        crate::db::music_archive_insert(&db, &scope, &[t.key.clone()]).unwrap();
        let audio = dir.0.join("01 - Artist - Title.mp3");
        std::fs::write(&audio, b"audio").unwrap();
        let have = existing_tracks(&dir.0);
        assert!(already_have(have.get(&track_key("Artist", "Title")), None, false, false));
        assert!(!already_have(have.get(&track_key("Artist", "Title")), None, false, true));
        std::fs::remove_file(audio).unwrap();
        std::fs::write(dir.0.join("01 - Artist - Title.mp3.part"), b"partial").unwrap();
        std::fs::write(dir.0.join("01 - Artist - Title.mp3"), b"").unwrap();
        let have = existing_tracks(&dir.0);
        assert!(!already_have(have.get(&track_key("Artist", "Title")), None, false, false));
        assert!(already_have(Some(&vec![PathBuf::from("valid.opus")]), Some("flac"), true, false));
        let snapshot = crate::db::music_archive_keys(&db, &scope, &[t.key.clone()]).unwrap();
        crate::db::music_archive_insert(&db, &scope, &[t.key.clone()]).unwrap();
        reconcile_archive(&db, &snapshot, &[t.clone()], &have).unwrap();
        let live = crate::db::music_archive_keys(&db, &scope, &[t.key.clone()]).unwrap();
        assert_eq!(live.len(), 1);
        assert_ne!(live[0].1, snapshot[0].1);
        std::fs::write(&dir.0.join("01 - Artist - Title.flac"), b"audio").unwrap();
        let have = existing_tracks(&dir.0);
        assert!(already_have(have.get(&track_key("Artist", "Title")), Some("flac"), false, false));
    }

    #[test]
    fn mixed_extensions_are_found_and_copied_without_renaming_container() {
        let dir = TestDir::new("mixed");
        for ext in ["flac", "m4a", "mp3", "opus"] {
            let src_dir = dir.0.join(format!("source-{ext}"));
            let dst_dir = dir.0.join(format!("playlist-{ext}"));
            std::fs::create_dir_all(&src_dir).unwrap();
            let src = src_dir.join(format!("01 - Artist - Title.{ext}"));
            std::fs::write(&src, b"audio").unwrap();
            let found = existing_tracks(&src_dir);
            assert_eq!(
                found
                    .get(&track_key("Artist", "Title"))
                    .and_then(|v| v.first()),
                Some(&src)
            );
            std::fs::create_dir_all(&dst_dir).unwrap();
            let owner = Publication::acquire(&dir.0, &dst_dir, &track(), Some("01"), "copy", || Ok(())).unwrap();
            let copied = copy_track(&src, &dst_dir, &track(), Some("01"), &owner, &pair_hash(&src).unwrap(),
                &super::super::CancelHandle::default(), &mut |_| Ok(())).unwrap();
            assert_eq!(copied.extension().and_then(|e| e.to_str()), Some(ext));
            assert_eq!(
                copied.file_name().and_then(|n| n.to_str()),
                Some(format!("01 - Artist - Title.{ext}").as_str())
            );
        }
    }

    #[test]
    fn sidecar_partial_and_empty_audio_do_not_count_as_downloaded() {
        let dir = TestDir::new("incomplete");
        let archive = dir.0.join(ARCHIVE);
        std::fs::write(&archive, "test:1\n").unwrap();
        std::fs::write(dir.0.join("01 - Artist - Title.mp3.part"), b"partial").unwrap();
        std::fs::write(dir.0.join("01 - Artist - Title.lrc"), b"[00:00.00] lyrics").unwrap();
        std::fs::write(dir.0.join("01 - Artist - Title.mp3"), b"").unwrap();

        let db = crate::db::Db::open_in(&dir.0.join("_db")).unwrap();
        let scope = crate::db::dir_key(&dir.0).unwrap();
        crate::db::music_archive_migrate_legacy(&db, &scope, &archive).unwrap();
        let snapshot = crate::db::music_archive_keys(&db, &scope, &["test:1".into()]).unwrap();
        let have = existing_tracks(&dir.0);
        reconcile_archive(&db, &snapshot, &[track()], &have).unwrap();

        assert!(have.is_empty());
        assert!(crate::db::music_archive_keys(&db, &scope, &["test:1".into()]).unwrap().is_empty());
        assert_eq!(std::fs::read_to_string(archive).unwrap(), "test:1\n");
    }

    /// Смена формата: на диске `.opus`, просят `.flac` — «уже есть» не считается,
    /// трек качается в новом формате; подписочный прогон старое не перекачивает.
    #[test]
    fn opus_on_disk_does_not_cover_flac_request() {
        let dir = TestDir::new("fmt");
        std::fs::write(dir.0.join("01 - Artist - Title.opus"), b"audio").unwrap();
        let files = existing_tracks(&dir.0)
            .get(&track_key("Artist", "Title"))
            .cloned()
            .unwrap_or_default();
        // Ручная задача с целевым форматом: opus — не совпадение, качаем flac.
        assert!(!already_have(Some(&files), Some("flac"), false, false));
        // Тот же формат — «уже есть».
        assert!(already_have(Some(&files), Some("opus"), false, false));
        // «Как есть»/«best» — любой формат совпадает.
        assert!(already_have(Some(&files), None, false, false));
        // Подписка: формат не смотрим, старое не перекачиваем.
        assert!(already_have(Some(&files), Some("flac"), true, false));
        // «Скачивать заново»: даже совпадение по формату перекачивается.
        assert!(!already_have(Some(&files), Some("opus"), false, true));
    }

    /// Оба файла в папке (opus со старой задачи, flac с новой): формат-фильтр
    /// находит нужный — повтор не перекачивает трек заново.
    #[test]
    fn both_formats_are_seen_and_the_right_one_skips() {
        let dir = TestDir::new("both");
        std::fs::write(dir.0.join("01 - Artist - Title.opus"), b"a").unwrap();
        std::fs::write(dir.0.join("02 - Artist - Title.flac"), b"a").unwrap();
        let have = existing_tracks(&dir.0);
        let files = have.get(&track_key("Artist", "Title")).unwrap();
        assert_eq!(files.len(), 2);
        assert!(already_have(Some(files), Some("flac"), false, false));
        assert!(already_have(Some(files), Some("opus"), false, false));
        // Копия из другой папки — только файл нужного формата.
        let src = files
            .iter()
            .find(|p| ext_matches_format(p, Some("flac")))
            .unwrap();
        assert_eq!(src.extension().and_then(|e| e.to_str()), Some("flac"));
    }

    /// RAII-guard турнира Hi-Res: tracked-файлы удаляются при уходе guard'а,
    /// released (победитель) — остаются.
    #[test]
    fn tmp_files_guard_cleans_tracked_paths_on_drop() {
        let dir = TestDir::new("tmpguard");
        let loser = dir.0.join("01 - Artist - Title.flac");
        let winner = dir.0.join("02 - Artist - Title.flac");
        std::fs::write(&loser, b"a").unwrap();
        std::fs::write(&winner, b"a").unwrap();
        std::fs::write(loser.with_extension("lrc"), b"[00:00.00] l").unwrap();
        {
            let mut tmps = TmpFiles::default();
            tmps.track(&loser);
            tmps.track(&winner);
            tmps.release(&winner);
        } // guard уходит: проигравший кандидат и его .lrc убраны
        assert!(!loser.exists());
        assert!(!loser.with_extension("lrc").exists());
        assert!(winner.exists());
    }

    #[test]
    fn hires_staging_promotion_keeps_selected_candidate_and_lyrics() {
        let root = std::env::temp_dir().join(format!(
            "vgd-hires-stage-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        let a = root.join("source-a");
        let b = root.join("source-b");
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        let selected = a.join("song.flac");
        let rejected = b.join("song.flac");
        std::fs::write(root.join("song.flac"), b"previous file").unwrap();
        std::fs::write(&selected, b"selected winner").unwrap();
        std::fs::write(selected.with_extension("lrc"), b"winner lyrics").unwrap();
        std::fs::write(&rejected, b"later candidate").unwrap();
        let (final_path, warning) = promote_hires_winner(&selected, &root).unwrap();
        assert!(warning.is_none());
        assert_eq!(std::fs::read(root.join("song.flac")).unwrap(), b"previous file");
        assert_eq!(std::fs::read(&final_path).unwrap(), b"selected winner");
        assert_eq!(std::fs::read(final_path.with_extension("lrc")).unwrap(), b"winner lyrics");
        assert_eq!(std::fs::read(rejected).unwrap(), b"later candidate");
        let no_lrc_source = a.join("without-lyrics.flac");
        std::fs::write(&no_lrc_source, b"audio").unwrap();
        let existing_lrc = root.join("without-lyrics.lrc");
        std::fs::write(&existing_lrc, b"user lyrics").unwrap();
        let (_, warning) = promote_hires_winner(&no_lrc_source, &root).unwrap();
        assert!(warning.is_none());
        assert_eq!(std::fs::read(existing_lrc).unwrap(), b"user lyrics");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn hires_unreadable_audio_verdict_preserves_error_cause() {
        assert_eq!(
            classify_tournament_audio(Err("ffmpeg couldn't read the audio".into())),
            TournamentAudioVerdict::Unreadable("ffmpeg couldn't read the audio".into())
        );
        assert_eq!(
            classify_tournament_audio(Ok(false)),
            TournamentAudioVerdict::Fake
        );
    }

    /// Зачистка сиротских `.tmp`/`.part` не трогает свежие файлы (могла идти
    /// параллельная загрузка) и не задевает аудиофайлы.
    #[test]
    fn sweep_keeps_fresh_files_and_audio() {
        let dir = TestDir::new("sweep");
        std::fs::write(dir.0.join("01 - Artist - Title.flac.tmp"), b"partial").unwrap();
        std::fs::write(dir.0.join("01 - Artist - Title.mp3.part"), b"partial").unwrap();
        std::fs::write(dir.0.join("01 - Artist - Title.flac"), b"audio").unwrap();
        let stage = create_hires_stage_dir(&dir.0, "job").unwrap();
        let mut cleanup = TmpFiles::default();
        cleanup.track_dir(&stage);
        drop(cleanup);
        assert!(!stage.exists());
        assert!(dir.0.join("01 - Artist - Title.flac.tmp").exists());
        assert!(dir.0.join("01 - Artist - Title.mp3.part").exists());
        assert!(dir.0.join("01 - Artist - Title.flac").exists());
    }

    /// Дописывание пустых тегов идёт через `tag_ffmpeg_args` с num=0: аргументы
    /// пишут только title/artist (стрим-копия), номер трека не появляется —
    /// индекс плейлиста не должен становиться track=.
    #[test]
    fn flac_base_tags_read_and_ensure_args_skip_track_number() {
        let dir = TestDir::new("tags");
        let path = dir.0.join("01 - Artist - Title.flac");
        std::fs::write(&path, b"not a flac").unwrap();
        assert!(flac_base_tags(&path)
            .get("title")
            .map_or(true, |v| v.is_empty()));
        let args = tag_ffmpeg_args(
            &path,
            &path.with_extension("vgdtag.flac"),
            None,
            &track(),
            0,
        );
        assert!(!args.iter().any(|a| a.starts_with("track=")));
        assert!(args.contains(&"title=Title".to_string()));
        assert!(args.contains(&"artist=Artist".to_string()));
        assert!(args.contains(&"-c:a".to_string()) && args.contains(&"copy".to_string()));
        // звук не перекодируется
    }

    #[test]
    fn tag_args_copy_audio_and_embed_metadata_and_number() {
        let t = Track {
            artist: "Artist".into(),
            title: "Title".into(),
            album: "Album".into(),
            track_number: Some(5),
            ..Default::default()
        };
        let args = tag_ffmpeg_args(
            Path::new("a.flac"),
            Path::new("b.flac"),
            Some(Path::new("cover.jpg")),
            &t,
            5,
        );
        let joined = args.join(" ");
        assert!(joined.contains("-c:a copy")); // звук не перекодируется
        assert!(joined.contains("-map 0:a"));
        assert!(joined.contains("-i cover.jpg"));
        assert!(joined.contains("-map 1:v"));
        assert!(joined.contains("-c:v mjpeg"));
        assert!(joined.contains("artist=Artist"));
        assert!(joined.contains("title=Title"));
        assert!(joined.contains("album=Album"));
        assert!(joined.contains("track=5")); // номер трека
        assert_eq!(args.last().map(String::as_str), Some("b.flac")); // вывод во временный
    }

    #[test]
    fn tag_args_without_cover_and_zero_number() {
        let t = Track {
            artist: "Artist".into(),
            title: "Title".into(),
            ..Default::default()
        };
        let args = tag_ffmpeg_args(Path::new("a.mp3"), Path::new("b.mp3"), None, &t, 0);
        let joined = args.join(" ");
        assert!(!joined.contains("-map 1")); // без обложки — только аудиопоток
        assert!(!joined.contains("mjpeg"));
        assert!(!joined.contains("album=")); // пустой альбом не вписывается
        assert!(!joined.contains("track=")); // num == 0 — номера нет
    }

    #[test]
    fn tag_direct_file_writes_lrc_beside_the_track() {
        let dir = TestDir::new("lrc-name");
        let path = dir.0.join("01 - Artist - Title.flac");
        std::fs::write(&path, b"audio").unwrap();
        // имя .lrc — рядом с треком, расширение меняется, имя файла остаётся
        assert_eq!(
            path.with_extension("lrc"),
            dir.0.join("01 - Artist - Title.lrc")
        );
    }

    /// Мусор из поиска Яндекса («2») не должен пройти проверку до скачивания файла:
    /// у Video Days — Sometimes ни общих слов названия, ни окна ±4 с.
    #[test]
    fn yandex_junk_title_rejected_before_download() {
        let want = Track {
            artist: "Video Days".into(),
            title: "Sometimes".into(),
            duration: Some(214.0),
            ..Default::default()
        };
        assert!(!yandex_candidate_ok(&want, "2", "", Some(210.0)));
        assert!(!yandex_candidate_ok(&want, "2", "Someone", Some(214.0)));
        // Настоящий кандидат проходит — в том числе с пометкой в скобках и ±4 с.
        assert!(yandex_candidate_ok(
            &want,
            "Sometimes",
            "Video Days",
            Some(214.0)
        ));
        assert!(yandex_candidate_ok(
            &want,
            "Sometimes (Remastered)",
            "Video Days",
            Some(216.0)
        ));
        assert!(yandex_candidate_ok(
            &want,
            "Sometimes",
            "Video Days",
            Some(217.0)
        ));
        assert!(yandex_candidate_ok(&want, "Sometimes", "Video Days", None));
        // Окно ±4 с строже общего (5% + 8 с): 5 с разницы Яндекса не считаются совпадением.
        assert!(!yandex_candidate_ok(
            &want,
            "Sometimes",
            "Video Days",
            Some(219.0)
        ));
        // Мусорный кандидат с большим разрывом длительности — тоже нет.
        assert!(!yandex_candidate_ok(
            &want,
            "Sometimes",
            "Video Days",
            Some(300.0)
        ));
    }

    /// Пустое название у нужного трека — `music::matches` пропускает всё подряд,
    /// а кандидат-огрызок («2») всё равно мусор.
    #[test]
    fn yandex_candidate_degenerate_title_rejected() {
        let no_title = Track {
            artist: "Video Days".into(),
            title: String::new(),
            ..Default::default()
        };
        assert!(!yandex_candidate_ok(&no_title, "2", "", None));
        assert!(!yandex_candidate_ok(&no_title, "—", "", None));
        // Осмысленный кандидат при пустом названии не отсеивается по словам.
        assert!(yandex_candidate_ok(
            &no_title,
            "Sometimes",
            "Video Days",
            None
        ));
    }

    /// «Как есть» берёт нативный поток Яндекса как есть (FLAC или mp3/aac, если lossless
    /// у трека нет), строгий «flac» — только lossless.
    #[test]
    fn yandex_codec_policy_keeps_as_is_native_stream() {
        for codec in ["flac", "flac-mp4", "mp3", "aac", "aac-mp4", "he-aac-mp4"] {
            assert!(yandex_codec_ok("best", codec), "как есть: {codec}");
            assert!(yandex_codec_ok("mp3", codec), "mp3-режим: {codec}");
        }
        assert!(yandex_codec_ok("flac", "flac"));
        assert!(yandex_codec_ok("flac", "flac-mp4"));
        assert!(!yandex_codec_ok("flac", "mp3"));
        assert!(!yandex_codec_ok("flac", "aac-mp4"));
        assert!(!yandex_codec_ok("flac", "he-aac"));
        assert!(crate::yandex_acc::is_flac_codec("flac-mp4"));
        assert!(crate::yandex_acc::is_flac_codec("FLAC"));
        assert!(!crate::yandex_acc::is_flac_codec("aac-mp4"));
        assert!(!crate::yandex_acc::is_flac_codec(""));
    }

    #[test]
    fn flac_in_mp4_detected_by_codec_or_probe() {
        assert!(is_flac_in_mp4("mp4", "flac-mp4", None));
        assert!(is_flac_in_mp4("m4a", "", Some("flac")));
        assert!(is_flac_in_mp4("m4a", "FLAC-MP4", Some("flac")));
        assert!(!is_flac_in_mp4("m4a", "aac-mp4", Some("aac")));
        assert!(!is_flac_in_mp4("m4a", "", Some("aac")));
        assert!(!is_flac_in_mp4("flac", "flac", Some("flac")));
        assert!(!is_flac_in_mp4("mp3", "flac-mp4", None));
    }

    /// Реальная пересборка (если ffmpeg есть в комплекте): flac в mp4 → .flac с заголовком
    /// `fLaC`, звук на месте; обычный m4a/aac не трогается.
    #[test]
    fn flac_mp4_remux_produces_flac_header() {
        let ffmpeg = crate::appinfo::tool("ffmpeg");
        if !ffmpeg.is_file() {
            return; // в среде нет ffmpeg — контейнерная логика проверена выше
        }
        let dir = TestDir::new("flacmp4");
        let cover = dir.0.join("cover.jpg");
        let cover_gen = crate::appinfo::command(&ffmpeg)
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-nostdin",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "color=c=red:s=32x32:d=1",
                "-frames:v",
                "1",
            ])
            .arg(&cover)
            .output()
            .unwrap();
        let has_cover = cover_gen.status.success();
        let gen = |path: &Path, codec: &str, with_cover: bool| {
            let mut cmd = crate::appinfo::command(&ffmpeg);
            cmd.args([
                    "-hide_banner",
                    "-loglevel",
                    "error",
                    "-nostdin",
                    "-y",
                    "-f",
                    "lavfi",
                    "-i",
                    "sine=frequency=440:duration=1",
                ]);
            if with_cover {
                cmd.args(["-i", cover.to_str().unwrap(), "-map", "0:a", "-map", "1:v"]);
            }
            cmd.args(["-c:a", codec]);
            if with_cover {
                cmd.args([
                    "-c:v",
                    "mjpeg",
                    "-disposition:v:0",
                    "attached_pic",
                ]);
            }
            let out = cmd.arg(path).output().unwrap();
            out.status.success()
        };
        let mp4 = dir.0.join("track.mp4");
        if !gen(&mp4, "flac", has_cover) {
            return; // сборка flac-in-mp4 не поддержана этой сборкой ffmpeg
        }
        assert!(is_flac_in_mp4("mp4", "", Some("flac")));
        let target = mp4.with_extension("flac");
        std::fs::write(&target, b"existing").unwrap();
        assert!(flac_mp4_remux_file(&ffmpeg, &mp4, &Default::default()).is_err());
        assert_eq!(std::fs::read(&target).unwrap(), b"existing");
        std::fs::remove_file(target).unwrap();
        let cancel = crate::downloader::CancelHandle::default();
        cancel.cancel();
        assert!(flac_mp4_remux_file(&ffmpeg, &mp4, &cancel).is_err());
        assert!(mp4.is_file());
        let flac = flac_mp4_remux_file(&ffmpeg, &mp4, &Default::default()).unwrap();
        assert_eq!(flac.extension().and_then(|e| e.to_str()), Some("flac"));
        let head = std::fs::read(&flac).unwrap();
        assert_eq!(&head[..4], b"fLaC");
        if has_cover {
            let probe = crate::appinfo::command(&ffmpeg)
                .args(["-hide_banner", "-nostdin", "-i"])
                .arg(&flac)
                .output()
                .unwrap();
            assert!(
                String::from_utf8_lossy(&probe.stderr)
                    .to_ascii_lowercase()
                    .contains("(attached pic)"),
                "FLAC remux should preserve its attached-picture stream"
            );
        }
        assert!(!mp4.exists(), "исходный mp4 убран после пересборки");
        // Обычный m4a с AAC — не трогается.
        let m4a = dir.0.join("song.m4a");
        if gen(&m4a, "aac", false) {
            let before = std::fs::read(&m4a).unwrap();
            assert_eq!(
                flac_mp4_remux_file(&ffmpeg, &m4a, &Default::default()).unwrap(),
                m4a,
                "aac не пересобирается в flac"
            );
            assert_eq!(std::fs::read(&m4a).unwrap(), before);
        }
    }

    /// Ключи исходных сервисов для ленивого нативного эталона (шаг 3 каскада):
    /// ВК — `vk:`/`vkname:` с owner_audio, Яндекс — `yandex:{id}` или страница.
    #[test]
    fn native_reference_key_parsing() {
        assert_eq!(
            vk_audio_id_from_key("vk:-2001949618_118949618").as_deref(),
            Some("-2001949618_118949618")
        );
        assert_eq!(
            vk_audio_id_from_key("vkname:371745461_456289486").as_deref(),
            Some("371745461_456289486")
        );
        assert_eq!(vk_audio_id_from_key("spotify:abc"), None);
        assert_eq!(vk_audio_id_from_key("vk:без_цифр"), None);
        assert_eq!(vk_audio_id_from_key("vk:"), None);

        let by_key = Track {
            key: "yandex:1234567".into(),
            ..Default::default()
        };
        assert_eq!(yandex_track_id(&by_key).as_deref(), Some("1234567"));
        let by_page = Track {
            source: Some("https://music.yandex.ru/album/99/track/7654321?from=search".into()),
            ..Default::default()
        };
        assert_eq!(yandex_track_id(&by_page).as_deref(), Some("7654321"));
        let spotify = Track {
            key: "spotify:abc".into(),
            ..Default::default()
        };
        assert_eq!(yandex_track_id(&spotify), None);

        // Прямой поток от расширения (CDN) — не страница сервиса.
        assert!(is_direct_stream_url(
            "https://sun9-10.userapi.com/c1/audio/index.m3u8?x=1"
        ));
        assert!(is_direct_stream_url(
            "https://audio-endpoint.sndcdn.com/abc/stream.mp3"
        ));
        assert!(!is_direct_stream_url("https://soundcloud.com/artist/track"));
        assert!(!is_direct_stream_url("https://vk.com/audio-2001_123"));
        assert!(!is_direct_stream_url(""));
    }
}
