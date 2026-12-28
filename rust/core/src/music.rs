//! Музыка: список треков из Spotify, Яндекс Музыки, SoundCloud, YouTube Music и VK.
//!
//! Сервисы делятся на два вида:
//! * звук можно взять прямо с сервиса (SoundCloud, YouTube Music, VK — ссылку на поток
//!   расширение получает на странице вошедшего пользователя) — у трека есть `source`;
//! * сервис отдаёт только список (Spotify, Яндекс Музыка) — звук ищется на YouTube Music,
//!   затем на SoundCloud и YouTube (см. `downloader.rs`). Так же ищется замена треку,
//!   который на своём сервисе заблокирован или удалён.
//!
//! Ограничение «100 треков» снимается постраничной загрузкой: Яндекс отдаёт список страницами,
//! Spotify — через официальный Web API с ключом приложения пользователя (без ключа доступна
//! только встраиваемая страница плеера, а она показывает первые 100 треков).

use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::db::Db;
use crate::settings::Settings;
use crate::i18n::tr;
use crate::tr_format;

#[derive(Clone, Debug, Default)]
pub struct Track {
    pub artist: String,
    pub title: String,
    pub album: String,
    /// секунды
    pub duration: Option<f64>,
    pub year: Option<u32>,
    pub track_number: Option<u32>,
    pub isrc: Option<String>,
    /// 30-секундный отрывок (mp3) от самого сервиса — эталон для проверки по звуку.
    /// Скачивание трека Spotify этим не является: сервис сам отдаёт короткий preview.
    pub preview_url: Option<String>,
    pub cover: Option<String>,
    /// прямая ссылка на звук (SoundCloud, YouTube Music, поток VK от расширения)
    pub source: Option<String>,
    /// ключ в архиве скачанного, например «spotify:5XuU9htN358NTMCcqRvfDV»
    pub key: String,
}

impl Track {
    pub fn display(&self) -> String {
        match (self.artist.is_empty(), self.title.is_empty()) {
            (false, false) => format!("{} — {}", self.artist, self.title),
            (true, false) => self.title.clone(),
            _ => self.source.clone().unwrap_or_else(|| self.key.clone()),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct MusicList {
    pub name: String,
    pub service: String,
    pub tracks: Vec<Track>,
    /// предупреждение для журнала (например, «показаны первые 100 треков»)
    pub note: Option<String>,
    /// один трек, а не плейлист/альбом
    pub single: bool,
    /// дискография: каждый альбом в своей папке (album трека), номера — по альбому
    pub by_album: bool,
}

/// Строка без ссылки — поиск трека по названию: «исполнитель — название», «название исполнитель» или просто
/// название. Ссылки без `https://` (`youtu.be/…`, `www.site.ru`, `site.com`) поиском не считаются.
pub fn is_search(line: &str) -> bool {
    let t = line.trim();
    if t.is_empty()
        || t.len() > 200
        || t.contains('\n')
        || t.starts_with("vgdlist:")
        || t.contains("://")
    {
        return false;
    }
    let first = t
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let domain_like = |w: &str| {
        let host = w.split('/').next().unwrap_or("");
        host.contains('.')
            && host
                .rsplit('.')
                .next()
                .is_some_and(|tld| tld.len() >= 2 && tld.chars().all(|c| c.is_ascii_alphabetic()))
            && host.split('.').all(|p| !p.is_empty())
    };
    let link = first.starts_with("www.")
        || (domain_like(&first) && (first.contains('/') || !t.contains(' ')));
    !link && t.chars().any(char::is_alphanumeric)
}

/// Ссылка на музыкальный сервис или поиск трека по названию (идёт в музыкальную загрузку, а не в видео).
pub fn is_music_url(url: &str) -> bool {
    let u = url.to_ascii_lowercase();
    is_search(url)
        || u.starts_with("vgdlist:")
        || u.contains("open.spotify.com/")
        || u.contains("spotify.link/")
        || (u.contains("soundcloud.com/") && soundcloud_url_is_content(url))
        || u.contains("music.youtube.com/")
        || u.contains("music.yandex.")
        || u.contains("music.apple.com/")
        || u.contains("deezer.com/")
        || u.contains("tidal.com/")
        || u.contains("splice.com/")
        || other_service(&u).is_some()
        // KHInsider: страницы альбомов и треков; Internet Archive: страницы раздач;
        // Bandcamp: страницы треков и альбомов и страница скачивания ($0/купленное).
        || (u.contains("downloads.khinsider.com/") && u.contains("/album/"))
        || (u.contains("archive.org/") && u.contains("/details/"))
        || ((u.contains("vk.com/") || u.contains("vk.ru/"))
            && (u.contains("/music") || u.contains("/audio")))
        || (u.contains("bandcamp.com/")
            && (u.contains("/track/") || u.contains("/album/") || u.contains("/download")))
}

/// Небольшая музыка (трек, альбом или список до 20 треков) — её можно качать параллельно
/// с длинной загрузкой, не дожидаясь очереди.
pub fn is_small_music(url: &str) -> bool {
    is_small_music_at(url, None, unix_seconds())
}

fn is_small_music_at(url: &str, db: Option<&Db>, now_seconds: i64) -> bool {
    if url.starts_with("vgdlist:") {
        return read_list_url_at(url, db, now_seconds).is_ok_and(|l| l.tracks.len() <= 20);
    }
    if !is_music_url(url) {
        return false;
    }
    let u = url.to_ascii_lowercase();
    let path = u
        .split("://")
        .nth(1)
        .unwrap_or(&u)
        .split(['?', '#'])
        .next()
        .unwrap_or("");
    let segs: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    if u.contains("soundcloud.com/") {
        // soundcloud.com/автор/трек — один трек; /sets/, /likes, /tracks и сам автор — нет.
        return segs.len() == 3
            && ![
                "sets",
                "likes",
                "tracks",
                "reposts",
                "albums",
                "popular-tracks",
            ]
            .contains(&segs[2]);
    }
    if u.contains("music.youtube.com/") {
        return u.contains("watch?v=") && !u.contains("list=");
    }
    if u.contains("vk.com/") || u.contains("vk.ru/") {
        // vk.com/audio-123_456 — один трек; плейлисты и «моя музыка» — нет.
        return segs.last().is_some_and(|s| {
            s.starts_with("audio") && !s.starts_with("audio_playlist") && s.contains('_')
        });
    }
    if u.contains("bandcamp.com/") {
        // /track/ и /album/ — трек или альбом; /download и прочее — нет.
        return segs.iter().any(|s| matches!(*s, "track" | "album"));
    }
    // Spotify, Яндекс, Apple, Deezer: трек или альбом.
    segs.iter()
        .any(|s| matches!(*s, "track" | "album" | "song"))
        || u.contains("?i=")
}

/// SoundCloud-ссылка с реальным контентом (трек `…/<user>/<track>`, сет
/// `…/<user>/sets/<slug>`, профиль артиста `…/<artist>`)? Витринные разделы —
/// stream/feed/you/charts/search/discover/settings/messages/notifications/upload/
/// pro/pages и голый корень — не контент: из очереди их отсекаем, даже если
/// ссылка попала туда случайно (например, кнопкой на витрине).
pub fn soundcloud_url_is_content(url: &str) -> bool {
    let u = url.trim();
    if !u.to_ascii_lowercase().contains("soundcloud.com") {
        return false;
    }
    // Путь после хоста: «https://soundcloud.com/artist/track?in=…» → «artist/track».
    let after = match u.find("soundcloud.com/") {
        Some(i) => &u[i + "soundcloud.com/".len()..],
        None => return false, // голый корень https://soundcloud.com
    };
    let first = after
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .split('/')
        .filter(|p| !p.is_empty())
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    !first.is_empty()
        && !matches!(
            first.as_str(),
            "discover"
                | "stream"
                | "feed"
                | "you"
                | "charts"
                | "search"
                | "settings"
                | "messages"
                | "notifications"
                | "upload"
                | "pro"
                | "pages"
        )
}

/// Список треков по ссылке. SoundCloud и YouTube Music разворачивает yt-dlp (в `downloader.rs`),
/// поэтому для них здесь `None`.
pub fn resolve(url: &str, s: &Settings, log: &dyn Fn(String)) -> Option<Result<MusicList, String>> {
    let u = url.to_ascii_lowercase();
    if is_search(url) {
        return Some(Ok(search_track(url, log)));
    }
    if url.starts_with("vgdlist:") {
        return Some(read_list_url(url).map(|mut l| {
            spotify_list_backfill(&mut l.tracks);
            l
        }));
    }
    if u.contains("spotify") {
        return Some(spotify(url, s, log));
    }
    if u.contains("deezer.com/") {
        return Some(deezer(url, log));
    }
    if u.contains("music.apple.com/") {
        if u.contains("/artist/") {
            // Исполнитель Apple Music — вся дискография из каталога Deezer.
            return Some(apple(url).and_then(|l| deezer_discography(&artist_of(&l), log)));
        }
        return Some(apple(url));
    }
    if u.contains("music.yandex.") {
        return Some(yandex(url));
    }
    if u.contains("tidal.com/") {
        return Some(tidal(url, log));
    }
    if u.contains("zvuk.com") {
        return Some(zvuk(url, s, log));
    }
    if u.contains("splice.com/") {
        return Some(Err(splice(url)));
    }
    // KHInsider: страница альбома — весь альбом (треки, длительности, обложка),
    // страница трека — один трек с прямой ссылкой на файл.
    if u.contains("downloads.khinsider.com/") {
        return Some(khinsider(url));
    }
    // Internet Archive: страница раздачи — все FLAC-файлы раздачи.
    if u.contains("archive.org/") && u.contains("/details/") {
        return Some(ia(url));
    }
    // Bandcamp: страница трека или альбома — сведения из data-tralbum (bandcamp_dl.rs),
    // страница скачивания — список берём со страницы релиза, на которую она ссылается.
    if u.contains("bandcamp.com/")
        && (u.contains("/track/") || u.contains("/album/") || u.contains("/download"))
    {
        return Some(crate::bandcamp_dl::resolve_list(url, s, log));
    }
    if let Some(service) = other_service(&u) {
        return Some(other_music(service));
    }
    if u.contains("vk.com/") || u.contains("vk.ru/") {
        return Some(vk_link(url, log));
    }
    None
}

/// Ссылка VK на трек: со входом — сам трек (audio.getById в «невидимом браузере»); без входа — название
/// со страницы и поиск в других местах. Плейлисты VK — расширением браузера (ПК).
fn vk_link(url: &str, log: &dyn Fn(String)) -> Result<MusicList, String> {
    let how = if cfg!(target_os = "android") {
        tr("Войдите в VK: «Настройки → Аккаунты → войти в VK».", "sign in to VK: «settings → accounts → vk sign-in».")
    } else {
        "Войдите в VK («Настройки → Музыка → войти в VK») или откройте плейлист в браузере, где вы вошли в VK, \
         и нажмите кнопку «скачать плейлист» расширения Very Good Downloader."
    };
    let Some(id) = crate::vk::audio_id(url) else {
        return Err(format!(
            "VK отдаёт плейлисты только после входа в аккаунт. {how}"
        ));
    };
    let single = |t: Track| MusicList {
        name: t.display(),
        service: "VK".into(),
        tracks: vec![t],
        note: None,
        by_album: false,
        single: true,
    };
    if crate::vk::logged_in() {
        match crate::vk::by_id(&id) {
            Ok(hits) if !hits.is_empty() => {
                let h = &hits[0];
                return Ok(single(Track {
                    artist: h.artist.clone(),
                    title: h.title.clone(),
                    duration: h.duration,
                    cover: h.cover.clone(),
                    source: Some(h.url.clone()),
                    key: format!("vk:{id}"),
                    ..Default::default()
                }));
            }
            Ok(_) => log("VK не отдал этот трек (удалён или закрыт) — ищу по названию.".into()),
            Err(e) => log(format!("VK: {e} — ищу по названию.")),
        }
    }
    // Без входа: название со страницы (если VK его показывает), дальше — поиск на других сайтах.
    if let Some((artist, title)) = vk_page_title(url) {
        log(format!(
            "VK без входа: нашёл название «{artist} — {title}», ищу на других сайтах."
        ));
        return Ok(single(Track {
            artist,
            title,
            key: format!("vkname:{id}"),
            ..Default::default()
        }));
    }
    Err(format!(
        "VK не показывает трек без входа в аккаунт, а название по ссылке узнать не удалось. {how}"
    ))
}

/// Трек по названию. Сначала каталог Deezer (открытый API, без входа): точные исполнитель, название, альбом,
/// длительность и обложка — по ним загрузчик находит звук на YouTube Music, SoundCloud и других и сверяет его.
/// Deezer не нашёл или недоступен — трек из самой строки («исполнитель — название» или просто название).
fn search_track(q: &str, log: &dyn Fn(String)) -> MusicList {
    let q = q.trim();
    // Первый результат — нужная песня, но часто из сборника; из её записей (то же название и исполнитель)
    // берём самую популярную (`rank`) — обычно это оригинальный альбом.
    let hit = get_json(
        &format!("https://api.deezer.com/search?q={}&limit=15", qenc(q)),
        &[],
    )
    .ok()
    .and_then(|v| {
        let data = v["data"].as_array()?.clone();
        let top = data.first()?;
        // Название из запроса («Artist - Title» → «Title»): если слова запроса есть
        // в названии кандидата, это нужная запись, а не перепевка с тем же словом.
        let hint = q
            .rsplit_once(" - ")
            .map(|(_, t)| t.trim())
            .filter(|t| !t.is_empty())
            .unwrap_or(q);
        let best = data
            .iter()
            .min_by_key(|d| {
                (
                    // Метки бывают и в названии, и в альбоме/имени артиста
                    // («YORUSHIKA Music Box Collection», «Relaxing Time Music»).
                    variant_penalty(
                        &format!(
                            "{} {} {}",
                            s(d, "title"),
                            s(&d["album"], "title"),
                            s(&d["artist"], "name")
                        ),
                        q,
                    ),
                    // Слова названия запроса не найдены в названии кандидата.
                    u8::from(!title_words_hit(&s(d, "title"), hint)),
                    std::cmp::Reverse(d["rank"].as_i64().unwrap_or(0)),
                )
            })
            .unwrap_or(top);
        deezer_track(best, None, None)
    });
    let t = match hit {
        Some(t) => {
            log(format!(
                "Поиск «{q}»: нашёл «{}»{}.",
                t.display(),
                if t.album.is_empty() {
                    String::new()
                } else {
                    format!(", альбом «{}»", t.album)
                }
            ));
            t
        }
        None => {
            log(format!(
                "Поиск «{q}»: в каталоге Deezer не нашёл — ищу звук прямо по этим словам."
            ));
            let (artist, title) = q
                .split_once(" — ")
                .or_else(|| q.split_once(" – "))
                .or_else(|| q.split_once(" - "))
                .map(|(a, b)| (a.trim().to_string(), b.trim().to_string()))
                .unwrap_or_else(|| (String::new(), q.to_string()));
            Track {
                artist,
                title,
                key: format!("search:{}", q.to_lowercase()),
                ..Default::default()
            }
        }
    };
    MusicList {
        name: t.display(),
        service: "Поиск".into(),
        tracks: vec![t],
        note: None,
        by_album: false,
        single: true,
    }
}

/// («исполнитель», «название») из og:title / <title> страницы трека VK, если она открыта без входа.
fn vk_page_title(url: &str) -> Option<(String, String)> {
    let html = fetch(url).ok()?;
    let raw = meta_content(&html, "og:title").or_else(|| {
        let a = html.find("<title>")? + 7;
        Some(html[a..a + html[a..].find("</title>")?].to_string())
    })?;
    page_title_track(&raw)
}

fn page_title_track(raw: &str) -> Option<(String, String)> {
    let t = html_unescape(raw);
    let t = t
        .trim()
        .trim_end_matches("| ВКонтакте")
        .trim_end_matches("| VK")
        .trim();
    if t.is_empty() || t.contains("ВКонтакте") || t == "VK" {
        return None;
    }
    let (a, b) = t.split_once(" — ").or_else(|| t.split_once(" - "))?;
    Some((a.trim().to_string(), b.trim().to_string()))
}

fn meta_content(html: &str, prop: &str) -> Option<String> {
    let i = html.find(&format!("property=\"{prop}\""))?;
    let tag_start = html[..i].rfind('<')?;
    let tag = &html[tag_start..tag_start + html[tag_start..].find('>')?];
    let c = tag.find("content=\"")? + 9;
    Some(tag[c..c + tag[c..].find('"')?].to_string())
}

pub(crate) fn html_unescape(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&#8212;", "—")
}

// ---------- HTTP (crate::http; раньше curl.exe) ----------

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0 Safari/537.36";

/// Запрос с теми же настройками, что были у curl: 40 с, 3 повтора, браузерный User-Agent.
fn req(url: &str) -> crate::http::Request {
    crate::http::get(url).ua(UA).timeout(40).retries(3)
}

fn fetch(url: &str) -> Result<String, String> {
    req(url).text()
}

pub(crate) fn get_json(url: &str, headers: &[String]) -> Result<Value, String> {
    let mut r = req(url);
    for h in headers {
        r = r.header_line(h);
    }
    let text = r.text()?;
    serde_json::from_str(&text).map_err(|_| tr_format!("непонятный ответ от {}", "unexpected response from {}", host(url)))
}

fn host(url: &str) -> &str {
    crate::http::host(url)
}

pub(crate) fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or("").to_string()
}

// ---------- Spotify ----------

/// (тип, id) из ссылки вида open.spotify.com/intl-ru/playlist/ID?si=…
fn spotify_ref(url: &str) -> Option<(String, String)> {
    let path = url.split("open.spotify.com/").nth(1)?;
    let parts: Vec<&str> = path
        .split(['?', '#'])
        .next()?
        .split('/')
        .filter(|p| !p.is_empty())
        .collect();
    let parts: Vec<&str> = parts
        .into_iter()
        .filter(|p| !p.starts_with("intl-") && *p != "embed")
        .collect();
    let kind = parts.first()?.to_string();
    let id = parts.get(1)?.to_string();
    matches!(kind.as_str(), "playlist" | "album" | "track" | "artist").then_some((kind, id))
}

fn spotify(url: &str, st: &Settings, log: &dyn Fn(String)) -> Result<MusicList, String> {
    let mut url = url.to_string();
    if url.contains("spotify.link/") {
        // короткая ссылка из приложения → полная
        if let Ok(u) = req(&url).retries(0).final_url() {
            url = u;
        }
    }
    let (kind, id) = spotify_ref(&url).ok_or(tr("не понял ссылку Spotify", "couldn't read Spotify link"))?;
    if kind == "artist" {
        // Исполнитель — вся дискография: имя со страницы плеера, альбомы из каталога Deezer.
        let l = spotify_embed(&kind, &id)?;
        let name = if l.name.is_empty() {
            artist_of(&l)
        } else {
            l.name.clone()
        };
        return deezer_discography(&name, log);
    }
    if kind == "playlist" {
        return spotify_playlist(&id, log);
    }
    // Ключ — только альбомы и треки: с февраля 2026 Spotify Web API в Development Mode не отдаёт содержимое
    // чужих плейлистов (GET /playlists/{id}/items — только свои), top-tracks исполнителя удалён.
    if !st.spotify_id.trim().is_empty() && !st.spotify_secret.trim().is_empty() {
        match spotify_api(&kind, &id, st) {
            Ok(l) => return Ok(l),
            Err(e) => {
                log(tr_format!("Внимание: ключ Spotify не сработал: {e}", "caution: Spotify key failed: {e}"));
                let mut l = spotify_embed(&kind, &id)?;
                l.note = Some(tr_format!("Ключ Spotify не сработал ({e}). {}", "Spotify key failed ({e}). {}",
                    if l.tracks.len() >= 100 {
                        tr("Без него видны только первые 100 треков.", "without it only the first 100 tracks are visible.")
                    } else {
                        tr("Список взят без ключа.", "tracklist fetched without a key.")
                    }
                ));
                return Ok(l);
            }
        }
    }
    spotify_embed(&kind, &id)
}

/// Страница плейлиста Spotify, которую открывает программа (на Android — скрытый WebView): прокручивает список
/// и отдаёт все треки JSON-ом `{name, total, tracks: [{id, title, artist, album, duration, cover}]}`.
/// На ПК весь плейлист передаёт расширение браузера.
/// Код для страницы плейлиста (прокрутка и сбор треков) — для «невидимого браузера» программы.
pub const SPOTIFY_AGENT_JS: &str = include_str!("spotify_agent.js");

pub trait SpotifyPage: Send + Sync {
    fn playlist(&self, id: &str) -> Result<String, String>;
}

static SPOTIFY_PAGE: std::sync::RwLock<Option<std::sync::Arc<dyn SpotifyPage>>> =
    std::sync::RwLock::new(None);

pub fn set_spotify_page(p: std::sync::Arc<dyn SpotifyPage>) {
    *SPOTIFY_PAGE.write().unwrap_or_else(|e| e.into_inner()) = Some(p);
}

fn spotify_page() -> Option<std::sync::Arc<dyn SpotifyPage>> {
    SPOTIFY_PAGE
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

/// Как получить весь плейлист, если программе видны только первые 100 треков.
fn spotify_full_hint() -> &'static str {
    if cfg!(target_os = "android") {
        tr("Spotify отдал программе только первые 100 треков, а собрать весь список со страницы не вышло — скачаю первые 100.", "Spotify only gave the app the first 100 tracks, and the full list couldn't be read from the page — downloading the first 100.")
    } else {
        "Spotify отдаёт программе только первые 100 треков. Чтобы скачать плейлист целиком, откройте его в браузере \
         и нажмите кнопку расширения «скачать плейлист»."
    }
}

/// Плейлист: встраиваемый плеер (до 100 треков); если треков ровно 100 и есть страница-агент — весь список с неё.
fn spotify_playlist(id: &str, log: &dyn Fn(String)) -> Result<MusicList, String> {
    let embed = spotify_embed("playlist", id);
    let cut = embed.as_ref().map_or(true, |l| l.tracks.len() >= 100);
    if cut {
        if let Some(page) = spotify_page() {
            log("Spotify: собираю весь плейлист со страницы open.spotify.com…".into());
            match page.playlist(id).and_then(|j| tracks_from_page(&j)) {
                Ok(l) if !l.tracks.is_empty() => {
                    log(format!(
                        "Spotify: со страницы — {} трек(ов).",
                        l.tracks.len()
                    ));
                    return Ok(l);
                }
                Ok(_) => log("Внимание: Spotify: на странице плейлиста нет треков.".into()),
                Err(e) => log(format!("Внимание: Spotify: страница плейлиста: {e}")),
            }
        }
    }
    let mut l = embed?;
    if l.tracks.len() >= 100 {
        l.note = Some(spotify_full_hint().into());
    }
    Ok(l)
}

/// Ответ страницы-агента → список треков.
fn tracks_from_page(json: &str) -> Result<MusicList, String> {
    let v: Value =
        serde_json::from_str(json).map_err(|_| "непонятный ответ страницы".to_string())?;
    if let Some(e) = v["error"].as_str() {
        return Err(e.to_string());
    }
    let tracks: Vec<Track> = v["tracks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|t| {
            let title = s(t, "title").trim().to_string();
            (!title.is_empty()).then(|| Track {
                key: format!("spotify:{}", s(t, "id")),
                artist: s(t, "artist").trim().to_string(),
                title,
                album: s(t, "album"),
                duration: t["duration"].as_f64(),
                cover: t["cover"].as_str().and_then(|c| normalize_cover(c)),
                ..Default::default()
            })
        })
        .collect();
    let total = v["total"].as_u64().unwrap_or(0) as usize;
    let note = (total > tracks.len()).then(|| {
        format!(
            "Со страницы Spotify собрано {} из {total} треков.",
            tracks.len()
        )
    });
    Ok(MusicList {
        name: s(&v, "name").if_empty("Spotify"),
        service: "Spotify".into(),
        tracks,
        note,
        by_album: false,
        single: false,
    })
}

/// Трек из данных встраиваемого плеера (без ключей): точные исполнитель, название, длительность,
/// обложка и 30-секундный отрывок (`audioPreview` — mp3 с p.scdn.co) той записи, что в Spotify.
/// Чистая функция — чтобы проверять по фикстуре `__NEXT_DATA__` без сети.
fn spotify_entity_track(e: &Value, id: &str) -> Option<Track> {
    let title = s(e, "name");
    if e.is_null() || title.is_empty() {
        return None;
    }
    Some(Track {
        artist: e["artists"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|x| s(x, "name"))
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default(),
        title,
        album: s(&e["albumOfTrack"], "name")
            .if_empty(&s(e, "albumOfTrack"))
            .if_empty(&s(&e["album"], "name")),
        duration: e["duration"].as_f64().map(|ms| ms / 1000.0),
        year: spotify_year(e),
        track_number: e["trackNumber"].as_u64().map(|n| n as u32),
        preview_url: e["audioPreview"]["url"]
            .as_str()
            .filter(|u| u.starts_with("http"))
            .map(String::from),
        cover: spotify_cover(e),
        key: format!("spotify:{id}"),
        ..Default::default()
    })
}

/// Retag-only query cleanup. Do not feed this into normal download matching:
/// existing track identity and title remain authoritative for ordinary flows.
pub(crate) fn retag_query(t: &Track) -> Track {
    let mut q = t.clone();
    q.artist = t
        .artist
        .split(|c| c == ',' || c == '&')
        .next()
        .unwrap_or("")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let lower_artist = q.artist.to_ascii_lowercase();
    let feat = [" feat.", " ft."]
        .iter()
        .filter_map(|needle| lower_artist.find(needle))
        .min();
    if let Some(i) = feat {
        q.artist.truncate(i);
    }
    q.artist = q.artist.trim().to_string();
    let mut title = t.title.trim().trim_end_matches('.').trim_end().to_string();
    loop {
        let lower = title.to_ascii_lowercase();
        let suffixes = [
            "remastered",
            "remaster",
            "deluxe edition",
            "expanded edition",
            "anniversary edition",
            "official audio",
        ];
        let recognized = |value: &str| {
            let value = value.trim().trim_end_matches('.').trim();
            let lower = value.to_ascii_lowercase();
            lower.ends_with(" edition")
                || suffixes.iter().any(|suffix| {
                    lower == *suffix
                        || lower.strip_prefix(suffix).is_some_and(|tail| {
                            tail.trim()
                                .trim_start_matches([' ', '-', ':'])
                                .chars()
                                .all(|c| c.is_ascii_digit())
                        })
                })
        };
        let mut cut = None;
        for (open, close) in [('(', ')'), ('[', ']')] {
            if lower.ends_with(close) {
                if let Some(start) = lower.rfind(open) {
                    if recognized(&title[start + 1..title.len() - 1]) {
                        cut = Some(start);
                    }
                }
            }
        }
        if let Some((head, tail)) = title.rsplit_once(" - ") {
            if recognized(tail) {
                cut = Some(head.len());
            }
        }
        if let Some(end) = cut {
            title.truncate(end);
            title = title.trim_end_matches([' ', '.', '-', '—', '–']).to_string();
        } else {
            break;
        }
    }
    q.title = title;
    q
}

/// Apply retag lookup results while preserving the original track identity.
/// Retry with simplified artist/title only after a primary miss.
pub(crate) fn retag_enrich_with(
    t: &mut Track,
    mut lookup: impl FnMut(&Track) -> (Option<Track>, bool),
) {
    let merge = |target: &mut Track, found: Option<Track>, cover_accepted: bool| {
        let before = (
            target.album.clone(),
            target.year,
            target.track_number,
            target.isrc.clone(),
        );
        if let Some(found) = found {
            if target.album.trim().is_empty() && !found.album.trim().is_empty() {
                target.album = found.album;
            }
            if target.year.is_none() {
                target.year = found.year;
            }
            if target.track_number.is_none() {
                target.track_number = found.track_number;
            }
            if target.isrc.is_none() {
                target.isrc = found.isrc;
            }
            if cover_accepted && target.cover.is_none() {
                target.cover = found.cover;
            }
        }
        before
            != (
                target.album.clone(),
                target.year,
                target.track_number,
                target.isrc.clone(),
            )
            || cover_accepted
    };
    let primary = t.clone();
    let (fresh, cover) = lookup(&primary);
    if merge(t, fresh, cover) {
        return;
    }
    let fallback = retag_query(&primary);
    if !fallback.artist.trim().is_empty()
        && !fallback.title.trim().is_empty()
        && (fallback.artist != primary.artist || fallback.title != primary.title)
    {
        let (fresh, cover) = lookup(&fallback);
        merge(t, fresh, cover);
    }
}

pub(crate) fn retag_enrich(
    t: &mut Track,
    mut accept_cover: impl FnMut(&str) -> bool,
) {
    retag_enrich_with(t, |query| {
        let mut fresh = query.clone();
        let cover_accepted = std::cell::Cell::new(false);
        enrich_metadata(&mut fresh, &AtomicBool::new(false), |url| {
            let accepted = accept_cover(url);
            cover_accepted.set(accepted || cover_accepted.get());
            accepted
        });
        (Some(fresh), cover_accepted.get())
    });
}

fn spotify_cover(e: &Value) -> Option<String> {
    let sources = e["visualIdentity"]["image"]
        .as_array()
        .or_else(|| e["coverArt"]["sources"].as_array())?;
    sources
        .iter()
        .max_by_key(|image| {
            image["maxWidth"]
                .as_u64()
                .or_else(|| image["width"].as_u64())
                .unwrap_or(0)
                .max(
                    image["maxHeight"]
                        .as_u64()
                        .or_else(|| image["height"].as_u64())
                        .unwrap_or(0),
                )
        })
        .and_then(|image| normalize_cover(&s(image, "url")))
}

/// Fill missing catalog metadata and try cover candidates in catalog order. The
/// callback is the caller's image validator/downloader; a cover is accepted only
/// when it returns true. Network stages are deliberately short and never retried.
pub fn enrich_metadata(
    t: &mut Track,
    cancel: &AtomicBool,
    mut accept_cover: impl FnMut(&str) -> bool,
) {
    let mut seen = std::collections::HashSet::new();
    let mut chosen_cover = None;
    let cover_accepted = std::cell::Cell::new(false);
    let mut consider_cover = |url: Option<String>| {
        if cover_accepted.get() {
            return;
        }
        let Some(url) = url.and_then(|u| normalize_cover(&u)) else { return };
        if seen.insert(url.clone()) && accept_cover(&url) {
            chosen_cover = Some(url);
            cover_accepted.set(true);
        }
    };
    // Test the already-known source first. A failed low-resolution primary stays
    // as a tagging fallback; a new successful candidate replaces it.
    consider_cover(t.cover.clone());
    if !metadata_enrichment_needed(t, cover_accepted.get()) && !cancel.load(Ordering::Relaxed) {
        return;
    }

    let spotify_id = spotify_track_id(t).map(str::to_string);
    if !cancel.load(Ordering::Relaxed) {
        if let Some(id) = spotify_id.as_deref() {
            if let Some(html) = metadata_text(&format!("https://open.spotify.com/embed/track/{id}")) {
                if let Some(entity) = spotify_entity_from_html(&html) {
                    if let Some(fresh) = spotify_entity_track(&entity, id) {
                        backfill_track(t, &fresh);
                        if t.year.is_none() {
                            t.year = spotify_year(&entity);
                        }
                        consider_cover(spotify_cover(&entity));
                    }
                }
            }
            if !cover_accepted.get() && !cancel.load(Ordering::Relaxed) {
                if let Some(v) = metadata_json(&format!(
                    "https://open.spotify.com/oembed?url=https://open.spotify.com/track/{id}"
                )) {
                    consider_cover(v["thumbnail_url"].as_str().map(String::from));
                }
            }
        }
    }

    if metadata_enrichment_needed(t, cover_accepted.get()) && !cancel.load(Ordering::Relaxed) {
        if let Some(v) = metadata_json(&format!(
            "https://api.deezer.com/search?q={}&limit=5",
            qenc(&format!("{} {}", t.artist, t.title))
        )) {
            let hit = v["data"].as_array().into_iter().flatten().find(|d| {
                let title = s(d, "title");
                let artist = s(&d["artist"], "name");
                metadata_candidate_match(t, &title, &artist, d["duration"].as_f64())
                    && (t.album.is_empty()
                        || s(&d["album"], "title").is_empty()
                        || normalize(&s(&d["album"], "title")) == normalize(&t.album))
            });
            if let Some(hit) = hit {
                let id = hit["id"].as_i64();
                consider_cover(
                    hit["album"]["cover_xl"]
                        .as_str()
                        .or_else(|| hit["album"]["cover_big"].as_str())
                        .map(String::from),
                );
                metadata_fill_from_deezer(t, hit);
                if metadata_enrichment_needed(t, cover_accepted.get())
                    && !cancel.load(Ordering::Relaxed)
                {
                    if let Some(id) = id {
                        if let Some(detail) =
                            metadata_json(&format!("https://api.deezer.com/track/{id}"))
                        {
                            if t.isrc.is_none() {
                                t.isrc = nonempty(&detail["isrc"]);
                            }
                            if t.preview_url.is_none() {
                                t.preview_url = nonempty(&detail["preview"]);
                            }
                            if t.album.is_empty() {
                                t.album = s(&detail["album"], "title");
                            }
                            if t.year.is_none() {
                                t.year = deezer_year(&detail)
                                    .or_else(|| deezer_year(&detail["album"]));
                            }
                            if t.track_number.is_none() {
                                t.track_number =
                                    detail["track_position"].as_u64().map(|n| n as u32);
                            }
                            consider_cover(
                                detail["album"]["cover_xl"]
                                    .as_str()
                                    .or_else(|| detail["album"]["cover_big"].as_str())
                                    .map(String::from),
                            );
                        }
                    }
                }
            }
        }
    }

    if metadata_enrichment_needed(t, cover_accepted.get()) && !cancel.load(Ordering::Relaxed) {
        let storefront = if t.title.chars().any(|c| matches!(c, '\u{3040}'..='\u{30ff}')) {
            "&country=JP"
        } else {
            ""
        };
        if let Some(v) = metadata_json(&format!(
            "https://itunes.apple.com/search?term={}&entity=song&limit=10{storefront}",
            qenc(&format!("{} {}", t.artist, t.title)),
        )) {
            if let Some(hit) = v["results"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|r| itunes_metadata_match(t, r))
            {
                if t.album.is_empty() {
                    t.album = s(hit, "collectionName");
                }
                if t.year.is_none() {
                    t.year = hit["releaseDate"].as_str().and_then(parse_year);
                }
                if t.track_number.is_none() {
                    t.track_number = hit["trackNumber"].as_u64().map(|n| n as u32);
                }
                if t.preview_url.is_none() {
                    t.preview_url = nonempty(&hit["previewUrl"]);
                }
                consider_cover(apple_art(&s(hit, "artworkUrl100")));
                // iTunes results don't include ISRC; catalog detail remains the
                // better source for that field.
            }
        }
    }

    if (t.album.is_empty() || t.year.is_none() || !cover_accepted.get()) && !cancel.load(Ordering::Relaxed) {
        musicbrainz_cover(t, !cover_accepted.get(), &mut consider_cover);
    }
    if let Some(cover) = chosen_cover {
        t.cover = Some(cover);
    }
}

fn metadata_complete(t: &Track) -> bool {
    !t.album.trim().is_empty()
        && t.year.is_some()
        && t.track_number.is_some()
        && own_preview_url(t).is_some()
}

fn metadata_enrichment_needed(t: &Track, accepted_cover: bool) -> bool {
    !metadata_complete(t) || !accepted_cover
}

fn metadata_candidate_match(t: &Track, title: &str, artist: &str, duration: Option<f64>) -> bool {
    if !matches(t, title, artist, duration) {
        return false;
    }
    if t.artist.trim().is_empty() {
        return true;
    }
    let want = normalize(t.artist.split(',').next().unwrap_or(""));
    let got = normalize(artist.split(',').next().unwrap_or(""));
    !want.is_empty()
        && (want == got
            || want.strip_prefix("the ") == Some(got.as_str())
            || got.strip_prefix("the ") == Some(want.as_str()))
}

fn itunes_metadata_match(t: &Track, hit: &Value) -> bool {
    let album = normalize(&s(hit, "collectionName"));
    let wanted_album = normalize(&t.album);
    if !wanted_album.is_empty() && !album.is_empty() && album != wanted_album {
        return false;
    }
    let title = s(hit, "trackName");
    let duration = hit["trackTimeMillis"].as_f64().map(|ms| ms / 1000.0);
    if metadata_candidate_match(t, &title, &s(hit, "artistName"), duration) {
        return true;
    }
    // Storefronts can transliterate the artist and append the vocal credit. Require
    // the same known release, title and duration before using that catalog entry.
    t.title.chars().any(is_cjk)
        && !wanted_album.is_empty()
        && album == wanted_album
        && normalize(&title) == normalize(&t.title)
        && duration.zip(t.duration).is_some_and(|(a, b)| (a - b).abs() <= 5.0)
        && hit["releaseDate"].as_str().and_then(parse_year).zip(t.year)
            .is_none_or(|(a, b)| a == b)
}

fn metadata_text(url: &str) -> Option<String> {
    let response = crate::http::get(url)
        .ua(UA)
        .connect_timeout(3)
        .timeout(4)
        .send()
        .ok()?;
    (200..300).contains(&response.status).then(|| response.text())
}

fn metadata_json(url: &str) -> Option<Value> {
    serde_json::from_str(&metadata_text(url)?).ok()
}

fn spotify_entity_from_html(html: &str) -> Option<Value> {
    let start = html.find("<script id=\"__NEXT_DATA__\"")?;
    let body_start = html[start..].find('>')? + start + 1;
    let end = html[body_start..].find("</script>")? + body_start;
    let d: Value = serde_json::from_str(&html[body_start..end]).ok()?;
    let entity = &d["props"]["pageProps"]["state"]["data"]["entity"];
    (!entity.is_null()).then(|| entity.clone())
}

fn spotify_year(e: &Value) -> Option<u32> {
    e["releaseDate"]["isoString"]
        .as_str()
        .or_else(|| e["releaseDate"].as_str())
        .and_then(parse_year)
}

fn parse_year(s: &str) -> Option<u32> {
    s.get(..4)?.parse().ok()
}

fn nonempty(v: &Value) -> Option<String> {
    v.as_str().filter(|s| !s.is_empty()).map(String::from)
}

fn deezer_year(v: &Value) -> Option<u32> {
    v["release_date"].as_str().and_then(parse_year)
}

fn metadata_fill_from_deezer(t: &mut Track, d: &Value) {
    if t.album.is_empty() {
        t.album = s(&d["album"], "title");
    }
    if t.isrc.is_none() {
        t.isrc = nonempty(&d["isrc"]);
    }
    if t.preview_url.is_none() {
        t.preview_url = nonempty(&d["preview"]);
    }
    if t.year.is_none() {
        t.year = deezer_year(d).or_else(|| deezer_year(&d["album"]));
    }
    if t.track_number.is_none() {
        t.track_number = d["track_position"].as_u64().map(|n| n as u32);
    }
}

fn musicbrainz_cover(t: &mut Track, need_cover: bool, consider_cover: &mut impl FnMut(Option<String>)) {
    let query = format!("recording:\"{}\" AND artist:\"{}\"", t.title, t.artist);
    let url = format!(
        "https://musicbrainz.org/ws/2/recording/?query={}&fmt=json&limit=5",
        qenc(&query)
    );
    let Some(v) = metadata_json(&url) else { return };
    let Some(recording) = v["recordings"].as_array().into_iter().flatten().find(|r| {
        metadata_candidate_match(
            t,
            &s(r, "title"),
            r["artist-credit"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|a| s(&a["artist"], "name"))
                .collect::<Vec<_>>()
                .join(", ")
                .as_str(),
            r["length"].as_f64().map(|ms| ms / 1000.0),
        )
    }) else {
        return;
    };
    if t.isrc.is_none() {
        t.isrc = recording["isrcs"]
            .as_array()
            .and_then(|a| a.first())
            .and_then(Value::as_str)
            .map(String::from);
    }
    if t.year.is_none() {
        t.year = recording["first-release-date"]
            .as_str()
            .and_then(parse_year);
    }
    let matched_release = recording["releases"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|r| {
            t.album.trim().is_empty() || normalize(&s(r, "title")) == normalize(&t.album)
        });
    let Some(release) = matched_release else {
        return;
    };
    if t.album.is_empty() {
        t.album = s(release, "title");
    }
    let Some(id) = release["id"].as_str().filter(|_| need_cover) else {
        return;
    };
    if let Some(cover) = metadata_json(&format!(
        "https://coverartarchive.org/release/{id}"
    ))
    .and_then(|v| {
        let front = v["images"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|image| image["front"].as_bool() == Some(true))?;
        front["thumbnails"]["1200"].as_str().or_else(|| front["image"].as_str()).map(String::from)
    }) {
        consider_cover(Some(cover));
    }
}

/// Один трек по id из встраиваемого плеера: для допрашивания треков списка без исполнителя.
fn spotify_embed_track(id: &str) -> Option<Track> {
    spotify_embed("track", id).ok()?.tracks.into_iter().next()
}

/// Встраиваемый плеер: без ключей, но не больше 100 треков.
fn spotify_embed(kind: &str, id: &str) -> Result<MusicList, String> {
    let r = req(&format!("https://open.spotify.com/embed/{kind}/{id}"))
        .header("Accept-Language", "en-US,en;q=0.9")
        .send()?;
    let html = String::from_utf8_lossy(&r.body).into_owned();
    let Some(start) = html.find("<script id=\"__NEXT_DATA__\"") else {
        // Бывает с некоторых адресов (VPN): вместо плеера — другая страница. Код и размер — для разбора по журналу.
        let page = html.find("<title>").and_then(|a| {
            html[a + 7..]
                .find("</title>")
                .map(|b| html[a + 7..a + 7 + b].trim().to_string())
        });
        let why = tr_format!("Spotify не отдал страницу плеера (HTTP {}, {} байт{})", "Spotify didn't return the player page (HTTP {}, {} bytes{})",
            r.status,
            r.body.len(),
            page.filter(|t| !t.is_empty())
                .map(|t| format!(", «{}»", t.chars().take(60).collect::<String>()))
                .unwrap_or_default()
        );
        // Трек: название — из oEmbed Spotify, дальше обычный поиск по сайтам.
        if kind == "track" {
            if let Some(t) = spotify_oembed_title(id) {
                return Ok(MusicList {
                    name: t.clone(),
                    service: "Spotify".into(),
                    tracks: vec![Track {
                        title: t,
                        key: format!("spotify:{id}"),
                        ..Default::default()
                    }],
                    note: Some(tr_format!("{why}; ищу по названию трека.", "{why}; searching by track title.")),
                    by_album: false,
                    single: true,
                });
            }
        }
        return Err(why);
    };
    let body_start = html[start..]
        .find('>')
        .map(|i| start + i + 1)
        .ok_or(tr("Spotify: нет данных", "Spotify: no data"))?;
    let end = html[body_start..]
        .find("</script>")
        .map(|i| body_start + i)
        .ok_or(tr("Spotify: нет данных", "Spotify: no data"))?;
    let d: Value =
        serde_json::from_str(&html[body_start..end]).map_err(|_| tr("Spotify: непонятные данные", "Spotify: unexpected data"))?;
    let e = &d["props"]["pageProps"]["state"]["data"]["entity"];
    if e.is_null() {
        return Err(tr("Spotify: плейлист не найден или закрыт", "Spotify: playlist not found or private").into());
    }
    let name = s(e, "name").to_string();
    let entity_cover = spotify_cover(e);
    let mut tracks = Vec::new();
    if kind == "track" {
        tracks.extend(spotify_entity_track(e, id));
    } else if let Some(list) = e["trackList"].as_array() {
        for t in list {
            let tid = s(t, "uri").rsplit(':').next().unwrap_or("").to_string();
            tracks.push(Track {
                artist: s(t, "subtitle").replace('\u{a0}', " "),
                title: s(t, "title"),
                album: if kind == "album" {
                    name.clone()
                } else {
                    String::new()
                },
                duration: t["duration"].as_f64().map(|ms| ms / 1000.0),
                preview_url: t["audioPreview"]["url"]
                    .as_str()
                    .filter(|u| u.starts_with("http"))
                    .map(String::from),
                cover: if kind == "album" {
                    entity_cover.clone()
                } else {
                    None
                },
                key: format!("spotify:{tid}"),
                ..Default::default()
            });
        }
    }
    Ok(MusicList {
        name,
        service: "Spotify".into(),
        tracks,
        note: None,
        by_album: false,
        single: kind == "track",
    })
}

/// Название трека из oEmbed (официальный ответ для вставки плеера; исполнителя там нет).
fn spotify_oembed_title(id: &str) -> Option<String> {
    let v = get_json(
        &format!("https://open.spotify.com/oembed?url=https://open.spotify.com/track/{id}"),
        &[],
    )
    .ok()?;
    Some(s(&v, "title")).filter(|t| !t.is_empty())
}

fn spotify_token(st: &Settings) -> Result<String, String> {
    spotify_app_token(&st.spotify_id, &st.spotify_secret, 40, 3)
}

pub(crate) fn spotify_app_token(id: &str, secret: &str, timeout: u64, retries: u32) -> Result<String, String> {
    let text = crate::http::post("https://accounts.spotify.com/api/token")
        .ua(UA)
        .timeout(timeout)
        .connect_timeout(timeout.min(4))
        .retries(retries)
        .basic_auth(id.trim(), secret.trim())
        .form(&[("grant_type", "client_credentials")])
        .text()?;
    let v: Value = serde_json::from_str(&text).map_err(|_| tr("непонятный ответ", "unexpected response"))?;
    v["access_token"].as_str().map(String::from).ok_or_else(|| {
        tr_format!("ключ не подошёл ({})", "key rejected ({})",
            s(&v, "error_description").if_empty(&s(&v, "error"))
        )
    })
}

trait IfEmpty {
    fn if_empty(self, o: &str) -> String;
}
impl IfEmpty for String {
    fn if_empty(self, o: &str) -> String {
        if self.is_empty() {
            o.to_string()
        } else {
            self
        }
    }
}

pub(crate) fn spotify_track(
    t: &Value,
    album_name: Option<&str>,
    album_cover: Option<&String>,
) -> Option<Track> {
    let id = t["id"].as_str()?;
    let cover = t["album"]["images"]
        .as_array()
        .and_then(|a| a.first())
        .map(|i| s(i, "url"))
        .or_else(|| album_cover.cloned());
    Some(Track {
        artist: t["artists"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|x| s(x, "name"))
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default(),
        title: s(t, "name"),
        album: album_name
            .map(String::from)
            .unwrap_or_else(|| s(&t["album"], "name")),
        duration: t["duration_ms"].as_f64().map(|ms| ms / 1000.0),
        year: t["album"]["release_date"].as_str().and_then(parse_year),
        track_number: t["track_number"].as_u64().map(|n| n as u32),
        isrc: t["external_ids"]["isrc"].as_str().map(String::from),
        // 30-секундный отрывок: Spotify отдаёт его там, где он у записи есть.
        preview_url: t["preview_url"]
            .as_str()
            .filter(|u| u.starts_with("http"))
            .map(String::from),
        cover,
        source: None,
        key: format!("spotify:{id}"),
    })
}

/// Официальный Web API (ключ приложения пользователя): список целиком, страницами по 100.
fn spotify_album_page(prefix: &str, page: &str, seen: &mut std::collections::HashSet<String>) -> bool {
    page.starts_with(prefix) && seen.len() < 1000 && seen.insert(page.to_owned())
}

#[test]
fn spotify_album_page_is_scoped_and_bounded() {
    let mut seen = std::collections::HashSet::new();
    let prefix = "https://api.spotify.com/v1/albums/a/tracks?";
    let page = format!("{prefix}offset=50");
    assert!(spotify_album_page(prefix, &page, &mut seen));
    assert!(!spotify_album_page(prefix, &page, &mut seen));
    assert!(!spotify_album_page(prefix, "https://fixture.example/", &mut seen));
}

fn spotify_api(kind: &str, id: &str, st: &Settings) -> Result<MusicList, String> {
    let token = spotify_token(st)?;
    let h = vec![format!("Authorization: Bearer {token}")];
    let api = "https://api.spotify.com/v1";
    let mut tracks = Vec::new();
    let (name, single) = match kind {
        "track" => {
            let t = get_json(&format!("{api}/tracks/{id}"), &h)?;
            tracks.extend(spotify_track(&t, None, None));
            (s(&t, "name"), true)
        }
        "album" => {
            let a = get_json(&format!("{api}/albums/{id}"), &h)?;
            let name = s(&a, "name");
            let cover = a["images"]
                .as_array()
                .and_then(|x| x.first())
                .map(|i| s(i, "url"));
            let prefix = format!("{api}/albums/{id}/tracks?");
            let mut seen = std::collections::HashSet::new();
            let mut next = Some(format!("{prefix}limit=50"));
            while let Some(u) = next {
                if !spotify_album_page(&prefix, &u, &mut seen) {
                    return Err(tr("неверная страница альбома Spotify", "invalid Spotify album page").into());
                }
                let page = get_json(&u, &h)?;
                for t in page["items"].as_array().into_iter().flatten() {
                    tracks.extend(spotify_track(t, Some(&name), cover.as_ref()));
                }
                next = page["next"].as_str().map(String::from);
            }
            (name, false)
        }
        // Плейлисты и исполнители через API больше не берём (февраль 2026): плейлист — плеер и страница,
        // исполнитель — дискография из Deezer.
        _ => return Err(tr("плейлисты и исполнители Spotify через ключ недоступны", "Spotify playlists and artists aren't available with this key").into()),
    };
    Ok(MusicList {
        name,
        service: "Spotify".into(),
        tracks,
        note: None,
        by_album: false,
        single,
    })
}

// ---------- Apple Music (iTunes Lookup API и данные страницы плейлиста; звука не отдаёт) ----------

fn apple_art(url: &str) -> Option<String> {
    if url.is_empty() {
        return None;
    }
    // «…/100x100bb.jpg» или шаблон «…/{w}x{h}{c}.{f}» → 600×600
    let base = match url.rfind('/') {
        Some(i) => &url[..i],
        None => url,
    };
    Some(format!("{base}/600x600bb.jpg"))
}

fn apple_lookup_track(t: &Value) -> Option<Track> {
    if s(t, "wrapperType") != "track" {
        return None;
    }
    let id = t["trackId"].as_i64()?;
    Some(Track {
        artist: s(t, "artistName"),
        title: s(t, "trackName"),
        album: s(t, "collectionName"),
        duration: t["trackTimeMillis"].as_f64().map(|ms| ms / 1000.0),
        year: t["releaseDate"].as_str().and_then(parse_year),
        track_number: t["trackNumber"].as_u64().map(|n| n as u32),
        isrc: None,
        // Apple/iTunes сами отдают 30-секундный отрывок каждой записи.
        preview_url: t["previewUrl"]
            .as_str()
            .filter(|u| u.starts_with("http"))
            .map(String::from),
        cover: apple_art(&s(t, "artworkUrl100")),
        source: None,
        key: format!("apple:{id}"),
    })
}

fn apple(url: &str) -> Result<MusicList, String> {
    let rest = url
        .split("music.apple.com/")
        .nth(1)
        .ok_or(tr("не понял ссылку Apple Music", "couldn't read Apple Music link"))?;
    let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
    let p: Vec<&str> = path.split(['/', '#']).filter(|x| !x.is_empty()).collect();
    // /us/album/название/123 · /us/song/название/123 · /us/playlist/название/pl.xxx · /us/artist/название/123
    let (cc, kind) = match p.as_slice() {
        [cc, kind, ..] if cc.len() == 2 => (cc.to_string(), kind.to_string()),
        [kind, ..] => ("us".to_string(), kind.to_string()),
        _ => return Err(tr("не понял ссылку Apple Music", "couldn't read Apple Music link").into()),
    };
    let id = p.last().copied().unwrap_or("").to_string();
    let song_in_album = query
        .split('&')
        .find_map(|kv| kv.strip_prefix("i="))
        .map(String::from);
    let lookup = |q: &str| {
        get_json(
            &format!("https://itunes.apple.com/lookup?{q}&country={cc}"),
            &[],
        )
    };
    let arr = |v: &Value| v["results"].as_array().cloned().unwrap_or_default();
    match kind.as_str() {
        "song" | "album" if kind == "song" || song_in_album.is_some() => {
            let tid = song_in_album.unwrap_or(id);
            let v = lookup(&format!("id={tid}"))?;
            let tracks: Vec<Track> = arr(&v).iter().filter_map(apple_lookup_track).collect();
            let name = tracks.first().map(|t| t.display()).unwrap_or_default();
            Ok(MusicList {
                name,
                service: "Apple Music".into(),
                tracks,
                note: None,
                by_album: false,
                single: true,
            })
        }
        "album" => {
            let v = lookup(&format!("id={id}&entity=song&limit=200"))?;
            let r = arr(&v);
            let name = r
                .iter()
                .find(|x| s(x, "wrapperType") == "collection")
                .map(|x| s(x, "collectionName"))
                .unwrap_or_default();
            let tracks = r.iter().filter_map(apple_lookup_track).collect();
            Ok(MusicList {
                name,
                service: "Apple Music".into(),
                tracks,
                note: None,
                by_album: false,
                single: false,
            })
        }
        "artist" => {
            let v = lookup(&format!("id={id}&entity=song&limit=200"))?;
            let r = arr(&v);
            let name = r
                .iter()
                .find(|x| s(x, "wrapperType") == "artist")
                .map(|x| s(x, "artistName"))
                .unwrap_or_default();
            let tracks = r.iter().filter_map(apple_lookup_track).collect();
            Ok(MusicList {
                name,
                service: "Apple Music".into(),
                tracks,
                note: None,
                by_album: false,
                single: false,
            })
        }
        "playlist" => apple_playlist(url),
        _ => Err(tr("Apple Music: поддерживаются трек, альбом, плейлист и исполнитель", "Apple Music: track, album, playlist and artist links are supported").into()),
    }
}

/// Плейлист: список лежит в данных страницы (`serialized-server-data`).
fn apple_playlist(url: &str) -> Result<MusicList, String> {
    let html = fetch(url)?;
    let start = html
        .find("id=\"serialized-server-data\"")
        .ok_or(tr("Apple Music не отдал страницу плейлиста", "Apple Music didn't return the playlist page"))?;
    let body = html[start..]
        .find('>')
        .map(|i| start + i + 1)
        .ok_or(tr("Apple Music: нет данных", "Apple Music: no data"))?;
    let end = html[body..]
        .find("</script>")
        .map(|i| body + i)
        .ok_or(tr("Apple Music: нет данных", "Apple Music: no data"))?;
    let d: Value =
        serde_json::from_str(&html[body..end]).map_err(|_| tr("Apple Music: непонятные данные", "Apple Music: unexpected data"))?;
    let sections = d["data"][0]["data"]["sections"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let mut name = String::new();
    let mut tracks = Vec::new();
    for sec in &sections {
        let items = sec["items"].as_array().cloned().unwrap_or_default();
        if s(sec, "itemKind") == "containerDetailHeaderLockup" {
            if let Some(h) = items.first() {
                name = s(h, "title");
            }
        }
        if s(sec, "itemKind") != "trackLockup" {
            continue;
        }
        for it in &items {
            let id = s(&it["contentDescriptor"]["identifiers"], "storeAdamID");
            let artist = s(it, "artistName");
            let artist = if artist.is_empty() {
                it["subtitleLinks"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .map(|x| s(x, "title"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    })
                    .unwrap_or_default()
            } else {
                artist
            };
            tracks.push(Track {
                artist,
                title: s(it, "title"),
                album: it["tertiaryLinks"]
                    .as_array()
                    .and_then(|a| a.first())
                    .map(|x| s(x, "title"))
                    .unwrap_or_default(),
                duration: it["duration"].as_f64().map(|ms| ms / 1000.0),
                year: None,
                track_number: None,
                isrc: None,
                preview_url: None,
                cover: apple_art(&s(&it["artwork"]["dictionary"], "url")),
                source: None,
                key: format!("apple:{}", if id.is_empty() { s(it, "title") } else { id }),
            });
        }
    }
    let note = (tracks.len() >= 100).then(|| {
        "Apple Music отдаёт программе только начало большого плейлиста. Чтобы скачать его целиком, откройте плейлист \
         в браузере и нажмите кнопку расширения ↓."
            .to_string()
    });
    Ok(MusicList {
        name: if name.is_empty() {
            "Apple Music".into()
        } else {
            name
        },
        service: "Apple Music".into(),
        tracks,
        note,
        by_album: false,
        single: false,
    })
}

// ---------- Яндекс Музыка (открытый API: только списки, без звука) ----------

const YANDEX_API: &str = "https://api.music.yandex.net";

#[derive(Clone, Copy)]
pub(crate) enum YandexCollection<'a> {
    Track(&'a str),
    Album(&'a str),
    UserPlaylist(&'a str, &'a str),
    Playlist(&'a str),
}

impl YandexCollection<'_> {
    pub(crate) fn endpoint(self) -> String {
        match self {
            Self::Track(id) => format!("{YANDEX_API}/tracks/{id}"),
            Self::Album(id) => format!("{YANDEX_API}/albums/{id}/with-tracks"),
            Self::UserPlaylist(user, kind) => {
                format!("{YANDEX_API}/users/{user}/playlists/{kind}?rich-tracks=true")
            }
            Self::Playlist(id) => format!("{YANDEX_API}/playlist/{id}?rich-tracks=true"),
        }
    }

    pub(crate) fn rows(self, result: &Value) -> Option<Vec<&Value>> {
        match self {
            Self::Track(_) => Some(result.as_array()?.iter().collect()),
            Self::Album(_) => Some(
                result["volumes"].as_array()?.iter()
                    .flat_map(|volume| volume.as_array().into_iter().flatten())
                    .collect(),
            ),
            Self::UserPlaylist(..) | Self::Playlist(_) => Some(
                result["tracks"].as_array()?.iter()
                    .map(|row| row.get("track").unwrap_or(row))
                    .collect(),
            ),
        }
    }
}

pub(crate) fn yandex_artists(t: &Value) -> Vec<String> {
    t["artists"].as_array().into_iter().flatten()
        .filter_map(|artist| artist["name"].as_str())
        .filter(|name| !name.trim().is_empty())
        .map(str::to_owned)
        .collect()
}

pub(crate) fn yandex_track(t: &Value) -> Option<Track> {
    let id = t["id"]
        .as_str()
        .map(String::from)
        .or_else(|| t["id"].as_i64().map(|i| i.to_string()))?;
    let mut title = s(t, "title");
    let version = s(t, "version");
    if !version.is_empty() {
        title = format!("{title} ({version})");
    }
    let cover = t["coverUri"]
        .as_str()
        .filter(|c| !c.is_empty())
        .map(|c| format!("https://{}", c.replace("%%", "600x600")));
    Some(Track {
        artist: yandex_artists(t).join(", "),
        title,
        album: t["albums"]
            .as_array()
            .and_then(|a| a.first())
            .map(|a| s(a, "title"))
            .unwrap_or_default(),
        duration: t["durationMs"].as_f64().map(|ms| ms / 1000.0),
        year: None,
        track_number: None,
        isrc: None,
        preview_url: None,
        cover,
        source: None,
        key: format!("yandex:{id}"),
    })
}

fn yandex(url: &str) -> Result<MusicList, String> {
    let api = YANDEX_API;
    let path = url
        .split("music.yandex.")
        .nth(1)
        .and_then(|r| r.split_once('/'))
        .map(|(_, p)| p)
        .unwrap_or("");
    let path = path.split(['?', '#']).next().unwrap_or("");
    let p: Vec<&str> = path.split('/').filter(|x| !x.is_empty()).collect();
    // С входом в Яндекс — от аккаунта: без него API иногда отвечает «Unavailable For Legal Reasons» (VPN, страна).
    let none: Vec<String> = crate::yandex_acc::token()
        .map(|t| vec![format!("Authorization: OAuth {t}")])
        .unwrap_or_default();
    let arr = |v: &Value| -> Vec<Value> { v.as_array().cloned().unwrap_or_default() };
    let target = match p.as_slice() {
        ["album", _, "track", tid, ..] | ["track", tid, ..] => YandexCollection::Track(tid),
        ["album", aid, ..] => YandexCollection::Album(aid),
        ["artist", aid, ..] => {
            let info = get_json(&format!("{api}/artists/{aid}/brief-info"), &none)?;
            let name = s(&info["result"]["artist"], "name");
            let mut tracks = Vec::new();
            let mut page = 0;
            loop {
                let v = get_json(
                    &format!("{api}/artists/{aid}/tracks?page={page}&page-size=100"),
                    &none,
                )?;
                let got = arr(&v["result"]["tracks"]);
                if got.is_empty() {
                    break;
                }
                tracks.extend(got.iter().filter_map(yandex_track));
                let total = v["result"]["pager"]["total"].as_u64().unwrap_or(0) as usize;
                page += 1;
                if tracks.len() >= total || page > 100 {
                    break;
                }
            }
            return Ok(MusicList {
                name,
                service: "Яндекс Музыка".into(),
                tracks,
                note: None,
                by_album: false,
                single: false,
            });
        }
        ["users", user, "playlists", kind, ..] => YandexCollection::UserPlaylist(user, kind),
        ["playlists" | "playlist", uuid, ..] => YandexCollection::Playlist(uuid),
        _ => {
            return Err(tr(
                "не понял ссылку Яндекс Музыки (нужен трек, альбом, артист или плейлист)",
                "unrecognized Yandex Music link (expected a track, album, artist or playlist)",
            ).into());
        }
    };
    let value = get_json(&target.endpoint(), &none)?;
    let result = &value["result"];
    let rows = target.rows(result).ok_or_else(|| tr(
        "Яндекс Музыка: подборка не найдена или закрыта",
        "Yandex Music: the collection was not found or is private",
    ).to_owned())?;
    let tracks: Vec<_> = rows.into_iter().filter_map(yandex_track).collect();
    let single = matches!(target, YandexCollection::Track(_));
    Ok(MusicList {
        name: if single { tracks.first().map(Track::display).unwrap_or_default() } else { s(result, "title") },
        service: "Яндекс Музыка".into(),
        tracks,
        note: None,
        by_album: false,
        single,
    })
}

// ---------- список из расширения браузера (VK) ----------

// ---------- дополнение треков Spotify из списка расширения ----------

/// Сколько треков за один проход допрашиваем у встраиваемого плеера: страница плеера большая,
/// на каждый трек плейлиста её тянуть нельзя.
const SPOTIFY_BACKFILL_LIMIT: usize = 15;

/// Заполнить пустые поля трека из сведений встраиваемого плеера (ничего не перетирать).
/// Чистая функция — для теста без сети.
fn backfill_track(t: &mut Track, fresh: &Track) {
    if t.artist.is_empty() {
        t.artist = fresh.artist.clone();
    }
    if t.title.is_empty() {
        t.title = fresh.title.clone();
    }
    if t.album.is_empty() {
        t.album = fresh.album.clone();
    }
    if t.duration.is_none() {
        t.duration = fresh.duration;
    }
    if t.year.is_none() {
        t.year = fresh.year;
    }
    if t.track_number.is_none() {
        t.track_number = fresh.track_number;
    }
    if t.preview_url.is_none() {
        t.preview_url = fresh.preview_url.clone();
    }
    if t.cover.is_none() {
        t.cover = fresh.cover.clone();
    }
    if t.isrc.is_none() {
        t.isrc = fresh.isrc.clone();
    }
}

/// У трека Spotify из списка расширения может не быть исполнителя (страница альбома или исполнителя
/// не показывает его в строке) — тогда звук ищется по одному названию и попадает не в ту песню.
/// Дополняем у встраиваемого плеера (без ключей): точные исполнитель, длительность и 30-секундный
/// отрывок. Ошибка сети ничего не ломает: трек остаётся как был.
fn spotify_list_backfill(tracks: &mut [Track]) {
    let need: Vec<usize> = tracks
        .iter()
        .enumerate()
        .filter(|(_, t)| {
            t.key.starts_with("spotify:")
                && t.key.len() > "spotify:".len()
                && (t.artist.is_empty() || t.duration.is_none())
        })
        .map(|(i, _)| i)
        .take(SPOTIFY_BACKFILL_LIMIT)
        .collect();
    for (n, i) in need.iter().enumerate() {
        let id = tracks[*i].key["spotify:".len()..].to_string();
        if let Some(fresh) = spotify_embed_track(&id) {
            backfill_track(&mut tracks[*i], &fresh);
        }
        if n + 1 < need.len() {
            std::thread::sleep(std::time::Duration::from_millis(150)); // не долбим open.spotify.com
        }
    }
}

/// Сохранить список треков, присланный расширением, и вернуть ссылку `vgdlist:` для очереди.
/// `diag` — что расширение смогло узнать на странице (для разбора, если звук не нашёлся).
pub fn save_list(
    name: &str,
    service: &str,
    tracks: &Value,
    diag: Option<&Value>,
) -> Option<String> {
    save_list_in(
        Db::global().ok()?,
        name,
        service,
        tracks,
        diag,
        unix_seconds(),
    )
}

/// Общая сериализация `save_list` и SQLite-вставка; `now_seconds` и хранилище
/// подставляются тестами, чтобы не трогать живые данные.
fn save_list_in(
    db: &Db,
    name: &str,
    service: &str,
    tracks: &Value,
    diag: Option<&Value>,
    now_seconds: i64,
) -> Option<String> {
    let body = json!({ "name": name, "service": service, "tracks": tracks, "diag": diag });
    let id = db.save_track_list(&body.to_string(), now_seconds).ok()?;
    Some(format!("vgdlist:db:{id}"))
}

fn unix_seconds() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Источник `vgdlist:`-ссылки: запись в базе (`db:<id>`) или прежний JSON-файл.
enum ListSource<'a> {
    Db(&'a str),
    File(&'a Path),
}

fn list_source(url: &str) -> Option<ListSource<'_>> {
    let rest = url.strip_prefix("vgdlist:")?;
    let Some(id) = rest.strip_prefix("db:") else {
        return Some(ListSource::File(Path::new(rest)));
    };
    // Legacy lists are always `*.json`: a `db:`-prefixed relative/POSIX path
    // must keep working as a file. A valid new ID never falls back to disk.
    if valid_list_id(id) || !rest.to_ascii_lowercase().ends_with(".json") {
        return Some(ListSource::Db(id));
    }
    Some(ListSource::File(Path::new(rest)))
}

fn valid_list_id(id: &str) -> bool {
    id.len() == 32
        && id
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Прочитать список по `vgdlist:`-ссылке. `db`/`now_seconds` позволяют тестам
/// подставить хранилище и часы; в рабочем коде используется `Db::global()`.
fn read_list_url_at(url: &str, db: Option<&Db>, now_seconds: i64) -> Result<MusicList, String> {
    match list_source(url) {
        Some(ListSource::Db(id)) => {
            if !valid_list_id(id) {
                return Err(tr("список треков повреждён", "track list is corrupted").into());
            }
            let loaded = match db {
                Some(db) => db.load_track_list(id, now_seconds),
                None => Db::global().and_then(|db| db.load_track_list(id, now_seconds)),
            };
            let payload = loaded
                .map_err(|_| {
                    tr("список треков недоступен", "track list is unavailable").to_string()
                })?
                .ok_or_else(|| tr("список треков не найден", "track list not found").to_string())?;
            parse_list(&payload)
        }
        Some(ListSource::File(path)) => read_list(path),
        None => Err(tr("список треков повреждён", "track list is corrupted").into()),
    }
}

fn read_list_url(url: &str) -> Result<MusicList, String> {
    read_list_url_at(url, None, unix_seconds())
}

fn read_list(path: &Path) -> Result<MusicList, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    parse_list(&text)
}

fn parse_list(text: &str) -> Result<MusicList, String> {
    let v: Value = serde_json::from_str(text)
        .map_err(|_| tr("список треков повреждён", "track list is corrupted"))?;
    let service = s(&v, "service").if_empty("VK");
    let prefix = service.to_lowercase();
    let tracks: Vec<Track> = v["tracks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|t| {
            let artist = s(t, "artist").trim().to_string();
            let title = s(t, "title").trim().to_string();
            if title.is_empty() {
                return None;
            }
            let id = s(t, "id").if_empty(&format!("{artist} - {title}").to_lowercase());
            Some(Track {
                key: format!("{prefix}:{id}"),
                artist,
                title,
                album: s(t, "album"),
                duration: t["duration"].as_f64(),
                year: t["year"].as_u64().map(|n| n as u32),
                track_number: t["track_number"]
                    .as_u64()
                    .or_else(|| t["trackNumber"].as_u64())
                    .map(|n| n as u32),
                isrc: t["isrc"].as_str().filter(|x| !x.is_empty()).map(String::from),
                preview_url: t["preview_url"]
                    .as_str()
                    .or_else(|| t["preview"].as_str())
                    .filter(|u| u.starts_with("http"))
                    .map(String::from),
                // обложка — и ссылка, и «spotify:image:<hex>» от Spicetify (нормализуем)
                cover: t["cover"].as_str().and_then(|c| normalize_cover(c)),
                // ссылка на звук (HLS), которую расширение получило на странице VK
                source: t["url"]
                    .as_str()
                    .filter(|u| u.starts_with("http"))
                    .map(String::from),
            })
        })
        .collect();
    let single = tracks.len() == 1;
    Ok(MusicList {
        name: s(&v, "name").if_empty("VK"),
        service,
        tracks,
        note: None,
        by_album: false,
        single,
    })
}

// ---------- дополнительные источники для поиска ----------

pub(crate) fn qenc(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// ISRC трека по названию через открытый API Deezer: по ISRC YouTube Music находит
/// ровно ту запись (ту же версию, тот же мастер), а не кавер или ремикс.
pub fn deezer_isrc(t: &Track) -> Option<String> {
    let artist = t.artist.split(',').next().unwrap_or("").trim();
    let queries = [
        format!("artist:\"{artist}\" track:\"{}\"", t.title),
        format!("{artist} {}", t.title),
    ];
    for q in queries {
        let v = get_json(
            &format!("https://api.deezer.com/search?q={}&limit=5", qenc(&q)),
            &[],
        )
        .ok()?;
        for d in v["data"].as_array().into_iter().flatten() {
            let id = d["id"].as_i64()?;
            let dur = d["duration"].as_f64();
            let title = s(d, "title");
            let art = s(&d["artist"], "name");
            if !matches(t, &title, &art, dur) {
                continue;
            }
            // В поиске ISRC нет — берём из карточки трека.
            let full = get_json(&format!("https://api.deezer.com/track/{id}"), &[]).ok()?;
            if let Some(isrc) = full["isrc"].as_str().filter(|x| !x.is_empty()) {
                return Some(isrc.to_string());
            }
        }
    }
    None
}

/// ISRC трека Deezer по его id.
/// 30-секундный отрывок трека с Deezer (mp3) — образец для проверки по звуку.
/// По ISRC, по id трека Deezer или поиском по исполнителю и названию.
pub fn deezer_preview(t: &Track) -> Option<String> {
    let pick = |v: &Value| {
        v["preview"]
            .as_str()
            .filter(|x| !x.is_empty())
            .map(String::from)
    };
    if let Some(isrc) = &t.isrc {
        if let Some(p) = get_json(&format!("https://api.deezer.com/track/isrc:{isrc}"), &[])
            .ok()
            .as_ref()
            .and_then(pick)
        {
            return Some(p);
        }
    }
    if let Some(id) = t.key.strip_prefix("deezer:") {
        if let Some(p) = get_json(&format!("https://api.deezer.com/track/{id}"), &[])
            .ok()
            .as_ref()
            .and_then(pick)
        {
            return Some(p);
        }
    }
    let artist = t.artist.split(',').next().unwrap_or("").trim();
    if artist.is_empty() || t.title.is_empty() {
        return None;
    }
    let q = format!("artist:\"{artist}\" track:\"{}\"", t.title);
    let v = get_json(
        &format!("https://api.deezer.com/search?q={}&limit=5", qenc(&q)),
        &[],
    )
    .ok()?;
    v["data"]
        .as_array()?
        .iter()
        .find(|d| {
            matches(
                t,
                &s(d, "title"),
                &s(&d["artist"], "name"),
                d["duration"].as_f64(),
            )
        })
        .and_then(pick)
}

/// Подходит ли запись iTunes: исполнитель, название, длительность (то же правило, что и везде) и preview.
pub(crate) fn itunes_pick<'a>(v: &'a Value, want: &Track) -> Option<&'a Value> {
    v["results"].as_array()?.iter().find(|r| {
        let preview = r["previewUrl"].as_str();
        s(r, "wrapperType") == "track"
            && preview.is_some_and(|u| u.starts_with("http"))
            && matches(
                want,
                &s(r, "trackName"),
                &s(r, "artistName"),
                r["trackTimeMillis"].as_f64().map(|ms| ms / 1000.0),
            )
    })
}

/// 30-секундный отрывок трека с Apple Music (iTunes Search API, без ключа): по ISRC или поиском
/// «исполнитель — название» с проверкой по длительности. Резерв, когда у Deezer его нет.
pub fn itunes_preview(t: &Track) -> Option<String> {
    let artist = t.artist.split(',').next().unwrap_or("").trim();
    if artist.is_empty() || t.title.is_empty() {
        return None;
    }
    // ISRC точнее (если iTunes вообще находит запись по нему); иначе — слова и длительность.
    let mut queries: Vec<String> = Vec::new();
    if let Some(isrc) = t.isrc.as_deref().map(str::trim).filter(|x| !x.is_empty()) {
        queries.push(isrc.to_string());
    }
    queries.push(format!("{artist} {}", t.title));
    for q in queries {
        let Ok(v) = get_json(
            &format!(
                "https://itunes.apple.com/search?term={}&entity=song&limit=25",
                qenc(&q)
            ),
            &[],
        ) else {
            continue;
        };
        if let Some(r) = itunes_pick(&v, t) {
            return r["previewUrl"].as_str().map(String::from);
        }
    }
    None
}

/// Отрывок самого сервиса, записанный у трека при резолве (`Track.preview_url`):
/// Spotify `audioPreview`, Bandcamp `file["mp3-128"]`, SoundCloud preview из
/// расширения, Apple/Deezer preview карточки трека. Это 100% оригинал той записи,
/// что пользователь видит на сервисе (тот же мастер, та же версия) — и ни одного
/// лишнего запроса сети, чтобы его получить.
pub fn own_preview_url(t: &Track) -> Option<String> {
    t.preview_url.clone().filter(|u| u.starts_with("http"))
}

/// 22-символьный base62-идентификатор трека Spotify у `Track` — надёжный носитель
/// это `key` («spotify:<id>»: vgdlist от Spicetify сохраняет `id` из списка именно
/// в ключ, `read_list`) и на всякий случай `source` (страница open.spotify.com/track/…).
/// Ключи-заглушки («spotify:<исполнитель — название>» из старых списков без id)
/// и id не-треков не считаются: длина и алфавит должны совпадать с Spotify.
pub fn spotify_track_id(t: &Track) -> Option<&str> {
    let is_id = |s: &str| s.len() == 22 && s.bytes().all(|b| b.is_ascii_alphanumeric());
    if let Some(id) = t.key.strip_prefix("spotify:") {
        if is_id(id) {
            return Some(id);
        }
    }
    let src = t.source.as_deref()?;
    let pos = src.find("open.spotify.com/track/")?;
    let rest = &src[pos + "open.spotify.com/track/".len()..];
    let id = rest.split(['?', '#', '/']).next().unwrap_or("");
    is_id(id).then_some(id)
}

/// Обложка в виде обычной ссылки: `spotify:image:<hex>` от Spicetify превращается
/// в `https://i.scdn.co/image/<hex>`, а мелкие размеры (300px `ab67616d00001e02`,
/// 64px `ab67616d00004851`) заменяются на 640px (`ab67616d0000b273`) — и для
/// spotify:image, и для уже готовых ссылок i.scdn.co. Не ссылка — None.
pub fn normalize_cover(c: &str) -> Option<String> {
    let c = c.trim();
    let url = if let Some(hex) = c.strip_prefix("spotify:image:") {
        format!("https://i.scdn.co/image/{}", hex.trim())
    } else if c.starts_with("http") {
        c.to_string()
    } else {
        return None;
    };
    let url = url
        .replace("ab67616d00001e02", "ab67616d0000b273")
        .replace("ab67616d00004851", "ab67616d0000b273");
    (!url.is_empty()).then_some(url)
}

/// Ленивый эталон Spotify: у трека из списка (vgdlist плейлиста — GraphQL отдаёт
/// превью пачкой только для своих объектов, поэтому прилетает пусто) нет
/// `preview_url`, но есть 22-символьный Spotify id — быстрый запрос встраиваемого
/// плеера `open.spotify.com/embed/track/<id>` (таймаут 4 с, без повторов) за
/// родным `audioPreview.url` из `__NEXT_DATA__` — он есть на embed-странице всегда.
/// Ставится до каталогов Deezer/iTunes: родной отрывок — 100% та запись.
/// Свой превью уже есть / id нет / сеть молчит — None, каскад идёт дальше.
pub fn spotify_preview_lazy(t: &Track) -> Option<String> {
    if own_preview_url(t).is_some() {
        return None;
    }
    let id = spotify_track_id(t)?;
    let html = crate::http::get(&format!("https://open.spotify.com/embed/track/{id}"))
        .ua(UA)
        .timeout(4)
        .retries(0)
        .text()
        .ok()?;
    spotify_preview_from_html(&html)
}

/// `audioPreview.url` из `__NEXT_DATA__` HTML-страницы Spotify: данные у страницы
/// трека лежат глубже, чем у встраиваемого плеера (`props.pageProps…`), поэтому
/// ищем объект `audioPreview` обходом JSON, не полагаясь на точный путь.
/// Чистая функция — проверяется по фикстуре без сети.
fn spotify_preview_from_html(html: &str) -> Option<String> {
    let start = html.find("<script id=\"__NEXT_DATA__\"")?;
    let body_start = html[start..].find('>')? + start + 1;
    let end = html[body_start..].find("</script>")? + body_start;
    let d: Value = serde_json::from_str(&html[body_start..end]).ok()?;
    fn walk(v: &Value, out: &mut Option<String>) {
        if out.is_some() {
            return;
        }
        match v {
            Value::Object(m) => {
                if let Some(u) = m
                    .get("audioPreview")
                    .and_then(|p| p.get("url"))
                    .and_then(Value::as_str)
                    .filter(|u| u.starts_with("http"))
                {
                    *out = Some(u.to_string());
                    return;
                }
                for (_, x) in m {
                    walk(x, out);
                    if out.is_some() {
                        return;
                    }
                }
            }
            Value::Array(a) => {
                for x in a {
                    walk(x, out);
                    if out.is_some() {
                        return;
                    }
                }
            }
            _ => {}
        }
    }
    let mut found = None;
    walk(&d, &mut found);
    found
}

/// Публичные каталоги для эталона: сначала Deezer, затем iTunes Search API
/// (оба без авторизации; у Deezer/iTunes отрывок ищется по ISRC или
/// «исполнитель — название» с проверкой по длительности).
pub fn catalog_preview_url(t: &Track) -> Option<String> {
    deezer_preview(t).or_else(|| itunes_preview(t))
}

/// Эталон для проверки по звуку (шаги 1–2 каскада; шаг 3 — ленивый нативный
/// поток — добавляет `fingerprint::resolve_reference_frames` в downloader):
/// сначала отрывок самого сервиса (`preview_url` любого сервиса — Spotify,
/// Bandcamp, SoundCloud, Apple, Deezer), затем каталоги Deezer → iTunes.
pub fn preview_url_for(t: &Track) -> Option<String> {
    own_preview_url(t).or_else(|| catalog_preview_url(t))
}

/// Скачать файл по ссылке.
pub fn download_to(url: &str, path: &Path) -> Result<(), String> {
    let status = req(url).download_checked(path, |part| {
        if part.metadata().map(|m| m.len()).unwrap_or(0) < 1000 {
            return Err(tr("файл не скачался", "file download failed").into());
        }
        Ok(())
    })?;
    if status != 200 {
        return Err(tr("файл не скачался", "file download failed").into());
    }
    Ok(())
}

pub fn deezer_track_isrc(id: &str) -> Option<String> {
    let v = get_json(&format!("https://api.deezer.com/track/{id}"), &[]).ok()?;
    v["isrc"]
        .as_str()
        .filter(|x| !x.is_empty())
        .map(String::from)
}

/// Audius — открытая площадка музыкантов (много электроники, ремиксов и треков, которых нет
/// на YouTube/SoundCloud). Отдаёт полный mp3 без входа. (ссылка на звук, название, автор, длительность)
pub fn audius_search(q: &str) -> Result<Vec<(String, String, String, Option<f64>)>, String> {
    let v = get_json(
        &format!(
            "https://api.audius.co/v1/tracks/search?query={}&app_name=very-good-downloader",
            qenc(q)
        ),
        &[],
    )?;
    Ok(v["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|t| t["is_streamable"].as_bool().unwrap_or(true))
        .take(4)
        .filter_map(|t| {
            let id = t["id"].as_str()?;
            Some((
                format!(
                    "https://api.audius.co/v1/tracks/{id}/stream?app_name=very-good-downloader"
                ),
                s(t, "title"),
                s(&t["user"], "name"),
                t["duration"].as_f64(),
            ))
        })
        .collect())
}

/// Текст песни с LRCLIB (открытая база, без ключа): (синхронный .lrc, обычный текст).
pub fn lrclib(t: &Track) -> Option<(Option<String>, Option<String>)> {
    let artist = t.artist.split(',').next().unwrap_or("").trim();
    if artist.is_empty() || t.title.is_empty() {
        return None;
    }
    let mut url = format!(
        "https://lrclib.net/api/get?artist_name={}&track_name={}",
        qenc(artist),
        qenc(&t.title)
    );
    if !t.album.is_empty() {
        url += &format!("&album_name={}", qenc(&t.album));
    }
    if let Some(d) = t.duration {
        url += &format!("&duration={}", d.round() as i64);
    }
    let pick = |v: &Value| -> Option<(Option<String>, Option<String>)> {
        if v["instrumental"].as_bool() == Some(true) {
            return None;
        }
        let synced = v["syncedLyrics"]
            .as_str()
            .filter(|x| !x.trim().is_empty())
            .map(String::from);
        let plain = v["plainLyrics"]
            .as_str()
            .filter(|x| !x.trim().is_empty())
            .map(String::from);
        (synced.is_some() || plain.is_some()).then_some((synced, plain))
    };
    if let Ok(v) = get_json(&url, &[]) {
        if let Some(r) = pick(&v) {
            return Some(r);
        }
    }
    // Точного совпадения нет — поиск, с проверкой длительности.
    let q = format!(
        "https://lrclib.net/api/search?track_name={}&artist_name={}",
        qenc(&t.title),
        qenc(artist)
    );
    let v = get_json(&q, &[]).ok()?;
    v.as_array()?.iter().find_map(|x| {
        let ok = match (t.duration, x["duration"].as_f64()) {
            (Some(a), Some(b)) => (a - b).abs() <= 3.0,
            _ => true,
        };
        if ok {
            pick(x)
        } else {
            None
        }
    })
}

fn artist_of(l: &MusicList) -> String {
    let a = l
        .tracks
        .first()
        .map(|t| t.artist.split(',').next().unwrap_or("").trim().to_string())
        .unwrap_or_default();
    if a.is_empty() {
        l.name.clone()
    } else {
        a
    }
}

/// Ссылки Deezer: альбом, плейлист, трек, исполнитель (дискография) и «поиск исполнителя» от расширения.
fn deezer(url: &str, log: &dyn Fn(String)) -> Result<MusicList, String> {
    let path = url.split("deezer.com/").nth(1).unwrap_or("");
    let (path, frag) = path.split_once('#').unwrap_or((path, ""));
    let p: Vec<&str> = path.split(['/', '?']).filter(|x| !x.is_empty()).collect();
    let find = |kind: &str| {
        p.iter()
            .position(|x| *x == kind)
            .and_then(|i| p.get(i + 1))
            .map(|x| x.to_string())
    };
    // Окно дискографии: выбранные релизы (#vgd-pick=1,2,3) или популярные треки (#vgd-top).
    if let Some(id) = find("artist").and_then(|x| x.parse::<i64>().ok()) {
        if let Some(ids) = frag.split('&').find_map(|f| f.strip_prefix("vgd-pick=")) {
            let only: std::collections::HashSet<i64> = ids
                .split(',')
                .filter_map(|x| x.trim().parse().ok())
                .collect();
            return deezer_discography_sel(id, Some(&only), log);
        }
        if frag.contains("vgd-top") {
            return deezer_top(id);
        }
    }
    if frag.contains("vgd-discography") || p.contains(&"search") {
        let name = p.last().map(|x| percent_decode_str(x)).unwrap_or_default();
        return deezer_discography(&name, log);
    }
    if let Some(id) = find("artist") {
        return deezer_discography_id(id.parse().map_err(|_| tr("не понял ссылку Deezer", "couldn't read Deezer link"))?, log);
    }
    let api = "https://api.deezer.com";
    if let Some(id) = find("album") {
        let a = get_json(&format!("{api}/album/{id}"), &[])?;
        let tracks = deezer_album_tracks(&a);
        return Ok(MusicList {
            name: s(&a, "title"),
            service: "Deezer".into(),
            tracks,
            note: None,
            by_album: false,
            single: false,
        });
    }
    if let Some(id) = find("playlist") {
        let pl = get_json(&format!("{api}/playlist/{id}"), &[])?;
        let mut tracks = Vec::new();
        let mut next = Some(format!("{api}/playlist/{id}/tracks?limit=100"));
        while let Some(u) = next {
            let page = get_json(&u, &[])?;
            tracks.extend(
                page["data"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|t| deezer_track(t, None, None)),
            );
            next = page["next"].as_str().map(String::from);
        }
        return Ok(MusicList {
            name: s(&pl, "title"),
            service: "Deezer".into(),
            tracks,
            note: None,
            by_album: false,
            single: false,
        });
    }
    if let Some(id) = find("track") {
        let t = get_json(&format!("{api}/track/{id}"), &[])?;
        let tracks: Vec<Track> = deezer_track(&t, None, None).into_iter().collect();
        let name = tracks.first().map(|t| t.display()).unwrap_or_default();
        return Ok(MusicList {
            name,
            service: "Deezer".into(),
            tracks,
            note: None,
            by_album: false,
            single: true,
        });
    }
    Err(tr("не понял ссылку Deezer", "couldn't read Deezer link").into())
}

pub(crate) fn percent_decode_str(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) =
                u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("zz"), 16)
            {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(if b[i] == b'+' { b' ' } else { b[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn deezer_track(t: &Value, album: Option<&str>, cover: Option<&String>) -> Option<Track> {
    let id = t["id"].as_i64()?;
    if t["readable"].as_bool() == Some(false) && t["title"].is_null() {
        return None;
    }
    let mut title = s(t, "title");
    let ver = s(t, "title_version");
    if !ver.is_empty() && !title.contains(&ver) {
        title = format!("{title} {ver}");
    }
    Some(Track {
        artist: s(&t["artist"], "name"),
        title,
        album: album
            .map(String::from)
            .unwrap_or_else(|| s(&t["album"], "title")),
        duration: t["duration"].as_f64(),
        year: t["release_date"]
            .as_str()
            .or_else(|| t["album"]["release_date"].as_str())
            .and_then(parse_year),
        track_number: t["track_position"].as_u64().map(|n| n as u32),
        isrc: t["isrc"]
            .as_str()
            .filter(|x| !x.is_empty())
            .map(String::from),
        // В выдаче поиска и в карточке трека Deezer preview уже есть — бесплатно.
        preview_url: t["preview"]
            .as_str()
            .filter(|u| u.starts_with("http"))
            .map(String::from),
        cover: cover
            .cloned()
            .or_else(|| t["album"]["cover_xl"].as_str().map(String::from)),
        source: None,
        key: format!("deezer:{id}"),
    })
}

fn deezer_album_tracks(a: &Value) -> Vec<Track> {
    let album = s(a, "title");
    let cover = a["cover_xl"].as_str().map(String::from);
    a["tracks"]["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|t| deezer_track(t, Some(&album), cover.as_ref()))
        .collect()
}

/// Дискография по имени исполнителя (каталог Deezer — полный, с ISRC и обложками).
pub fn deezer_discography(name: &str, log: &dyn Fn(String)) -> Result<MusicList, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(tr("не понял, какой исполнитель", "artist unclear, check your input").into());
    }
    deezer_discography_id(deezer_artist_id(name)?, log)
}

/// Исполнитель в каталоге Deezer по имени: точное совпадение (из самых популярных), иначе — первый в выдаче.
pub fn deezer_artist_id(name: &str) -> Result<i64, String> {
    let v = get_json(
        &format!(
            "https://api.deezer.com/search/artist?q={}&limit=10",
            qenc(name.trim())
        ),
        &[],
    )?;
    let want = normalize(name);
    let list = v["data"].as_array().cloned().unwrap_or_default();
    let pick = list
        .iter()
        .find(|a| normalize(&s(a, "name")) == want)
        .or(list.first())
        .ok_or(tr("исполнитель не найден в каталоге", "artist not found in the catalog"))?;
    pick["id"]
        .as_i64()
        .filter(|i| *i > 0)
        .ok_or_else(|| tr("исполнитель не найден в каталоге", "artist not found in the catalog").into())
}

/// Ссылка на исполнителя (Deezer, Spotify, Apple Music) → он же в каталоге Deezer: для окна дискографии.
/// None — это не ссылка на исполнителя (или сервис, где дискография берётся иначе).
pub fn artist_link(url: &str) -> Option<Result<i64, String>> {
    let u = url.to_lowercase();
    if u.contains("deezer.com/") && u.contains("/artist/") && !u.contains('#') {
        let id = u
            .split("/artist/")
            .nth(1)?
            .split(['/', '?'])
            .next()?
            .parse::<i64>()
            .ok()?;
        return Some(Ok(id));
    }
    if u.contains("open.spotify.com/") && u.contains("/artist/") {
        let (kind, id) = spotify_ref(url)?;
        if kind != "artist" {
            return None;
        }
        return Some(spotify_embed(&kind, &id).and_then(|l| {
            deezer_artist_id(&if l.name.is_empty() {
                artist_of(&l)
            } else {
                l.name.clone()
            })
        }));
    }
    if u.contains("music.apple.com/") && u.contains("/artist/") {
        return Some(apple(url).and_then(|l| deezer_artist_id(&artist_of(&l))));
    }
    None
}

/// Популярные треки исполнителя (Deezer, до 50).
fn deezer_top(id: i64) -> Result<MusicList, String> {
    let api = "https://api.deezer.com";
    let artist = get_json(&format!("{api}/artist/{id}"), &[])?;
    let v = get_json(&format!("{api}/artist/{id}/top?limit=50"), &[])?;
    let tracks: Vec<Track> = v["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|t| deezer_track(t, None, None))
        .collect();
    Ok(MusicList {
        name: tr_format!("{} — популярное", "{} — top tracks", s(&artist, "name")),
        service: "Deezer".into(),
        tracks,
        note: None,
        by_album: false,
        single: false,
    })
}

fn deezer_discography_id(id: i64, log: &dyn Fn(String)) -> Result<MusicList, String> {
    deezer_discography_sel(id, None, log)
}

/// Дискография; `only` — только эти релизы (выбор в окне дискографии).
fn deezer_discography_sel(
    id: i64,
    only: Option<&std::collections::HashSet<i64>>,
    log: &dyn Fn(String),
) -> Result<MusicList, String> {
    let api = "https://api.deezer.com";
    let artist = get_json(&format!("{api}/artist/{id}"), &[])?;
    let name = s(&artist, "name");
    let mut albums = Vec::new();
    let mut next = Some(format!("{api}/artist/{id}/albums?limit=100"));
    while let Some(u) = next {
        let page = get_json(&u, &[])?;
        albums.extend(page["data"].as_array().cloned().unwrap_or_default());
        next = page["next"].as_str().map(String::from);
    }
    // Одинаковые альбомы (обычная и «чистая» версии) — один раз; сначала альбомы, потом EP и синглы, по дате.
    // Выбранные в окне — ровно они.
    match only {
        Some(ids) => albums.retain(|a| a["id"].as_i64().is_some_and(|i| ids.contains(&i))),
        None => {
            let mut seen = std::collections::HashSet::new();
            albums.retain(|a| seen.insert(normalize(&s(a, "title"))));
        }
    }
    let rank = |a: &Value| match s(a, "record_type").as_str() {
        "album" => 0,
        "ep" => 1,
        "compile" => 3,
        _ => 2,
    };
    albums.sort_by(|a, b| {
        rank(a)
            .cmp(&rank(b))
            .then(s(a, "release_date").cmp(&s(b, "release_date")))
    });
    log(tr_format!("Дискография «{name}»: альбомов и синглов — {}", "discography «{name}»: albums and singles — {}",
        albums.len()
    ));
    let mut tracks = Vec::new();
    let mut have = std::collections::HashSet::new();
    for a in &albums {
        let Ok(full) = get_json(&format!("{api}/album/{}", a["id"]), &[]) else {
            continue;
        };
        let year = s(&full, "release_date").chars().take(4).collect::<String>();
        let folder = if year.is_empty() {
            s(&full, "title")
        } else {
            format!("{year} - {}", s(&full, "title"))
        };
        for mut t in deezer_album_tracks(&full) {
            // Трек уже есть в другом альбоме (сингл → альбом) — второй раз не качаем.
            if !have.insert(format!("{}|{}", normalize(&t.artist), normalize(&t.title))) {
                continue;
            }
            t.album = folder.clone();
            tracks.push(t);
        }
        std::thread::sleep(std::time::Duration::from_millis(120)); // Deezer: не больше 50 запросов за 5 с
    }
    Ok(MusicList {
        name,
        service: tr("Дискография", "discography").into(),
        tracks,
        note: None,
        by_album: true,
        single: false,
    })
}

/// Название для очереди вместо «vgdlist:C:\…»: «плейлист · VK · 25 треков».
pub fn list_title(url: &str) -> Option<String> {
    list_title_at(url, None, unix_seconds())
}

fn list_title_at(url: &str, db: Option<&Db>, now_seconds: i64) -> Option<String> {
    let l = read_list_url_at(url, db, now_seconds).ok()?;
    Some(if l.single {
        l.tracks.first()?.display()
    } else {
        tr_format!("{} · {} · треков: {}", "{} · {} · tracks: {}", l.name, l.service, l.tracks.len())
    })
}

// ---------- сравнение найденного трека с нужным ----------

/// Нижний регистр, без скобок «(Official Video)», «[Lyrics]», «feat.» и знаков.
pub fn normalize(s: &str) -> String {
    let mut out = String::new();
    let mut depth = 0;
    for c in s.to_lowercase().replace('ё', "е").chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = (depth - 1).max(0),
            _ if depth > 0 => {}
            c if c.is_alphanumeric() => out.push(c),
            _ => out.push(' '),
        }
    }
    let words: Vec<&str> = out
        .split_whitespace()
        .take_while(|w| !matches!(*w, "feat" | "ft" | "featuring"))
        .collect();
    words.join(" ")
}

/// Метки «это не оригинал, а перепевка/обработка» в названии кандидата.
const COVER_MARKS: &[&str] = &[
    "music box",
    "lullaby",
    "karaoke",
    "relaxing",
    "8-bit",
    "8 bit",
    "cover",
];

// ---------- «фиты, ремиксы и каверы»: строгий режим по умолчанию ----------

/// Разрешены ли непрошеные варианты (гости with/feat, ремиксы, каверы, которых
/// не было в запросе): пока выключено, `matches` отсекает их строго. Ставится
/// загрузчиком на каждый трек из настройки «фиты, ремиксы и каверы».
static VARIANTS_ALLOWED: AtomicBool = AtomicBool::new(false);

/// Включить/выключить разрешение вариантов (`allow_variants_on()` задачи).
pub fn set_variants_allowed(on: bool) {
    VARIANTS_ALLOWED.store(on, Ordering::Relaxed);
}

/// Разрешены ли варианты (гости/ремиксы/каверы, которых не было в запросе).
pub fn variants_allowed() -> bool {
    VARIANTS_ALLOWED.load(Ordering::Relaxed)
}

/// Маркеры гостевого участия в названии: «(with JENNIE)», «(feat. …)», «ft …»,
/// «featuring …». Гость — текст ПОСЛЕ маркера (до закрывающей скобки или конца
/// строки); маркер без хвоста гостем не считается.
const GUEST_MARKERS: &[&str] = &["with", "feat", "ft", "featuring"];

/// Хвост после гостевого маркера в названии кандидата: текст до закрывающей
/// скобки или конца строки («Dracula (with JENNIE)» → «jennie»). Слово «with»
/// само по себе («Stuck with U») — не гость: хвост пуст или его нет → `None`.
fn guest_part(cand_title: &str) -> Option<String> {
    let low = cand_title.to_lowercase();
    for marker in GUEST_MARKERS {
        let mut from = 0;
        while let Some(rel) = low[from..].find(marker) {
            let (start, end) = (from + rel, from + rel + marker.len());
            let prev_alnum = low[..start]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_alphanumeric());
            let next_alnum = low[end..]
                .chars()
                .next()
                .is_some_and(|c| c.is_alphanumeric());
            from = end.max(start + 1);
            if prev_alnum || next_alnum {
                continue; // не отдельное слово («Daft», «withdraw»)
            }
            let rest = &low[end..];
            let tail = rest[..rest.find([')', ']']).unwrap_or(rest.len())]
                .trim_start_matches(['.', ',', ':', ';', ' '])
                .trim()
                .to_string();
            if tail.split_whitespace().next().is_none() {
                return None; // маркер без хвоста — гостя не назвали
            }
            return Some(tail);
        }
    }
    None
}

/// Слова гостя встречаются в запросе (исполнитель или название)? Сырые слова
/// запроса (скобки в нём не выбрасываются) плюс нормализованные — чтобы запрос
/// «Dracula (with JENNIE)» сам разрешал гостя.
fn guest_words_in_query(guest: &str, want: &Track) -> bool {
    let words = normalize(guest);
    let guest: Vec<&str> = words.split_whitespace().collect();
    if guest.is_empty() {
        return true; // хвост из одних знаков — гостем не считать
    }
    let q = format!("{} {}", want.title, want.artist);
    let raw: Vec<String> = q
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect();
    let norm: Vec<String> = normalize(&q)
        .split_whitespace()
        .map(str::to_string)
        .collect();
    guest
        .iter()
        .any(|g| raw.iter().any(|w| w == g) || norm.iter().any(|w| w == g))
}

/// В названии кандидата есть признак «варианта»: гость (with/feat/ft/featuring)
/// или ремикс/микс/кавер. Для них при включённой настройке порог сверки по звуку
/// мягче (припев у фита совпадает с сольным оригиналом частично).
pub fn is_variant_title(cand_title: &str) -> bool {
    if guest_part(cand_title).is_some() {
        return true;
    }
    let raw = cand_title.to_lowercase();
    ["remix", "mix", "cover"]
        .iter()
        .any(|bad| raw.split(|c: char| !c.is_alphanumeric()).any(|w| w == *bad))
}

/// Штраф за кавер-вариант: по 1 за каждую метку в названии кандидата, которой не было
/// в запросе пользователя. Меньше — лучше; 0 у оригинала. Гостевые маркеры
/// (with/feat/ft/featuring) тоже уводят вариант вниз выдачи.
pub(crate) fn variant_penalty(cand: &str, want: &str) -> usize {
    let c = cand.to_lowercase();
    let w = want.to_lowercase();
    fn words(s: &str) -> Vec<&str> {
        s.split(|ch: char| !ch.is_alphanumeric())
            .filter(|t| !t.is_empty())
            .collect()
    }
    let cw = words(&c);
    let ww = words(&w);
    COVER_MARKS
        .iter()
        .filter(|m| c.contains(**m) && !w.contains(**m))
        .count()
        + GUEST_MARKERS
            .iter()
            .filter(|m| cw.contains(*m) && !ww.contains(*m))
            .count()
}

// ---------- регион трека (кириллица / CJK / глобальный) ----------

/// Регион трека по его тексту: от него зависит порядок источников в каскаде
/// (например, для кириллицы — локальные каталоги раньше глобальных).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackRegion {
    /// кириллица преобладает в тексте трека
    Cyrillic,
    /// CJK (японский/китайский/корейский) преобладает в тексте трека
    Cjk,
    /// ничья, латиница или пусто — «глобальный» порядок источников
    Global,
}

/// Буква кириллицы (U+0400..=04FF: русская и родственные азбуки).
fn is_cyrillic(c: char) -> bool {
    ('\u{0400}'..='\u{04FF}').contains(&c)
}

/// Буква CJK: хирагана (3040..=309F), катакана (30A0..=30FF), китайские иероглифы
/// (3400..=4DBF, 4E00..=9FFF), хангыль (AC00..=D7A3, 1100..=11FF, 3130..=318F).
fn is_cjk(c: char) -> bool {
    matches!(
        c,
        '\u{3040}'..='\u{309F}'
            | '\u{30A0}'..='\u{30FF}'
            | '\u{3400}'..='\u{4DBF}'
            | '\u{4E00}'..='\u{9FFF}'
            | '\u{AC00}'..='\u{D7A3}'
            | '\u{1100}'..='\u{11FF}'
            | '\u{3130}'..='\u{318F}'
    )
}

/// Регион трека по числу букв в исполнителе и названии: побеждает алфавит со
/// СТРОГО большим числом букв; при ничьей (в том числе кириллица против CJK) и
/// при нуле — `Global`: без явного перевеса двигать порядок источников нет
/// оснований (латинское название у японского артиста — так же глобальный каскад).
pub fn detect_track_region(artist: &str, title: &str) -> TrackRegion {
    let cyr = artist
        .chars()
        .chain(title.chars())
        .filter(|c| is_cyrillic(*c))
        .count();
    let cjk = artist
        .chars()
        .chain(title.chars())
        .filter(|c| is_cjk(*c))
        .count();
    if cyr > cjk {
        TrackRegion::Cyrillic
    } else if cjk > cyr {
        TrackRegion::Cjk
    } else {
        TrackRegion::Global
    }
}

// ---------- «оригинал без цензуры» ----------

/// Искать открытую (uncensored) версию трека: очищенные и «радио»-версии
/// отсекаются по названию, на Soulseek открытые поднимаются в выдаче,
/// поздние релизы YouTube/SoundCloud без пометки — пропускаются. Ставится
/// загрузчиком на каждый трек из настройки «оригинал без цензуры».
static UNCENSORED_PREFERRED: AtomicBool = AtomicBool::new(false);

/// Включить/выключить поиск открытой версии (`prefer_uncensored_on()` задачи).
pub fn set_uncensored_preferred(on: bool) {
    UNCENSORED_PREFERRED.store(on, Ordering::Relaxed);
}

/// Ищется ли открытая (uncensored) версия трека.
pub fn uncensored_preferred() -> bool {
    UNCENSORED_PREFERRED.load(Ordering::Relaxed)
}

/// Метки «очищенной» версии в названии кандидата: «(Clean Version)»,
/// «(censored)», «(Radio Edit)», «(Safe Version)». Маркеры открытой версии
/// (`uncensored`, «без цензуры») сюда НЕ входят — они не отсеиваются.
const CENSORED_MARKS: &[&str] = &["clean", "censored", "radio edit", "safe version"];

/// Похоже ли название кандидата на очищенную версию: метка есть в названии
/// кандидата и её не было в запросе пользователя. «uncensored» содержит
/// «censored» как подстроку — хорошие пометки выкидываются из строки до
/// проверки, чтобы открытая версия не была сче́на очищенной.
fn censored_marked(cand_title: &str, want: &Track) -> bool {
    // «Song (uncensored)» → «song ()» — метка «censored» исчезает вместе с ней.
    let low = cand_title
        .to_lowercase()
        .replace("uncensored", "")
        .replace("no censor", "");
    let want_low = format!("{} {}", want.title, want.artist).to_lowercase();
    CENSORED_MARKS
        .iter()
        .any(|m| low.contains(m) && !want_low.contains(m))
}

/// Название (и дата загрузки) — это открытая версия, которую можно качать при
/// включённой настройке «оригинал без цензуры»? `None` (даты нет) и релизы до
/// 2026-05-01 проходят всегда; у более поздних название должно само говорить,
/// что версия открытая (uncensored / без цензуры) — с той даты платформы
/// отдают очищенные версии по умолчанию, открытые попадают в выдачу реже.
pub fn uncensored_upload_ok(title: &str, upload_date: Option<&str>) -> bool {
    let Some(d) = upload_date.map(str::trim).filter(|d| !d.is_empty()) else {
        return true;
    };
    if d < "20260501" {
        return true;
    }
    let low = title.to_lowercase();
    low.contains("uncensored") || low.contains("без цензуры")
}

/// Название кандидата содержит хотя бы 2/3 слов названия из запроса
/// (та же мягкость, что у `matches`): «花に亡霊» против «Hana ni bourei» — нет.
fn title_words_hit(cand_title: &str, hint: &str) -> bool {
    let norm = normalize(hint);
    let words: Vec<&str> = norm.split_whitespace().collect();
    if words.is_empty() {
        return true;
    }
    let hay = normalize(cand_title);
    let hit = words
        .iter()
        .filter(|w| hay.split_whitespace().any(|h| h == **w))
        .count();
    hit * 3 >= words.len() * 2
}

/// Подходит ли найденное: длительность (если известна) и слова названия.
/// Режимы («фиты, ремиксы и каверы», «оригинал без цензуры») берутся из
/// настроек задачи.
pub fn matches(
    want: &Track,
    cand_title: &str,
    cand_artist: &str,
    cand_duration: Option<f64>,
) -> bool {
    matches_ex(
        variants_allowed(),
        uncensored_preferred(),
        want,
        cand_title,
        cand_artist,
        cand_duration,
    )
}

/// То же с явным режимом вариантов: глобальный переключатель один на процесс,
/// поэтому тесты сверяют оба режима здесь, не трогая его (иначе гонка).
#[cfg(test)]
pub(crate) fn matches_with(
    variants: bool,
    want: &Track,
    cand_title: &str,
    cand_artist: &str,
    cand_duration: Option<f64>,
) -> bool {
    matches_ex(
        variants,
        false,
        want,
        cand_title,
        cand_artist,
        cand_duration,
    )
}

/// Полная проверка с явными режимами вариантов и «без цензуры». При включённом
/// поиске открытой версии очищенные и «радио»-версии (метка в названии
/// кандидата, которой не было в запросе) отсекаются по названию, до скачивания;
/// кандидаты с пометками `explicit`/`uncensored` НЕ отклоняются.
pub(crate) fn matches_ex(
    variants: bool,
    uncensored: bool,
    want: &Track,
    cand_title: &str,
    cand_artist: &str,
    cand_duration: Option<f64>,
) -> bool {
    if uncensored && censored_marked(cand_title, want) {
        return false;
    }
    if let (Some(a), Some(b)) = (want.duration, cand_duration) {
        if (a - b).abs() > (a * 0.05).max(8.0) {
            return false;
        }
    }
    // A guest credit in the artist tag must not trim the following title.
    let hay = format!("{} {}", normalize(cand_artist), normalize(cand_title));
    let title = normalize(&want.title);
    let words: Vec<&str> = title.split_whitespace().collect();
    if words.is_empty() {
        return true;
    }
    let hit = words
        .iter()
        .filter(|w| hay.split_whitespace().any(|h| h == **w))
        .count();
    // Каверы, концертные и ускоренные версии — только если их просили.
    let want_all = normalize(&format!("{} {}", want.title, want.artist));
    let strict = !variants;
    for bad in [
        "cover",
        "live",
        "karaoke",
        "sped",
        "slowed",
        "nightcore",
        "reverb",
        "8d",
        "instrumental",
        "remix",
        // Одиночный «mix» — тоже вариант, а не оригинал: «(Ambivalence Mix)»,
        // «(Club Mix)», «(Extended Mix)». Проверяется по границам слов: «Phoenix»
        // и «Remix» слово «mix» не содержат. Если пользователь сам просил «mix»
        // в названии — кандидат не отклоняется.
        "mix",
    ] {
        // «фиты, ремиксы и каверы» включены: гостевые версии, ремиксы и каверы
        // разрешены (порог их сверки по звуку мягче), остальной мусор — мимо.
        if !strict && matches!(bad, "cover" | "remix" | "mix") {
            continue;
        }
        let raw = cand_title.to_lowercase();
        let in_cand = raw.split(|c: char| !c.is_alphanumeric()).any(|w| w == bad);
        let in_want = format!("{} {}", want.title, want.artist)
            .to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .any(|w| w == bad);
        let _ = &want_all;
        if in_cand && !in_want {
            return false;
        }
    }
    // Строгий режим: непрошеные гости — не оригинал. «Dracula (with JENNIE)»
    // стоит в выдаче Deezer выше сольного «Dracula» Tame Impala, а припев у фита
    // частично совпадает — отсекаем по названию, до скачивания и сверки.
    if strict {
        if let Some(guest) = guest_part(cand_title) {
            if !guest_words_in_query(&guest, want) {
                return false;
            }
        }
    }
    hit * 3 >= words.len() * 2
}

/// Папка для музыки: своя `music_out_dir`, если задана, иначе <папка загрузок>\Музыка.
pub fn music_root(s: &Settings) -> PathBuf {
    let own = s.music_out_dir.trim();
    if !own.is_empty() {
        return PathBuf::from(own);
    }
    PathBuf::from(&s.out_dir).join("Музыка")
}

// ---------- Tidal, МТС Музыка, Splice и другие сервисы ----------

/// Сервисы, для которых пока нужны «исполнитель — название» или список от расширения,
/// а звук ищем на YouTube Music, SoundCloud и других. Страницы у них открываются только в браузере.
const OTHER_MUSIC: &[(&str, &str)] = &[
    ("music.amazon.", "Amazon Music"),
    ("amazon.com/music", "Amazon Music"),
    ("qobuz.com", "Qobuz"),
    ("zvuk.com", "Звук"),
    ("beatport.com", "Beatport"),
    ("shazam.com", "Shazam"),
    ("pandora.com", "Pandora"),
    ("napster.com", "Napster"),
    ("anghami.com", "Anghami"),
    ("boomplay.com", "Boomplay"),
    ("music.mts.ru", "МТС Музыка"),
];

fn other_service(u: &str) -> Option<&'static str> {
    OTHER_MUSIC
        .iter()
        .find(|(h, _)| u.contains(h))
        .map(|(_, name)| *name)
}

/// Сегменты пути ссылки в нижнем регистре: tidal.com/browse/track/123 → ["browse", "track", "123"].
fn path_segs(url: &str) -> Vec<String> {
    let u = url.split("://").nth(1).unwrap_or(url);
    let path = u.split(['?', '#']).next().unwrap_or("");
    path.split('/')
        .skip(1)
        .filter(|s| !s.is_empty())
        .map(|s| percent_decode_str(s))
        .collect()
}

/// Первый блок schema.org (`<script type="application/ld+json">`) нужного типа.
fn json_ld(html: &str, typ: &str) -> Option<Value> {
    let mut rest = html;
    while let Some(i) = rest.find("application/ld+json") {
        rest = &rest[i..];
        let a = rest.find('>')? + 1;
        let b = rest[a..].find("</script>")? + a;
        if let Ok(v) = serde_json::from_str::<Value>(rest[a..b].trim()) {
            if v["@type"].as_str() == Some(typ) {
                return Some(v);
            }
        }
        rest = &rest[b..];
    }
    None
}

/// «PT3M22S» → 202 с.
pub(crate) fn iso_duration(d: &str) -> Option<f64> {
    let t = d.strip_prefix("PT")?;
    let (mut total, mut num) = (0.0, String::new());
    for c in t.chars() {
        match c {
            '0'..='9' | '.' => num.push(c),
            'H' | 'M' | 'S' => {
                let n: f64 = num.parse().ok()?;
                total += n * match c {
                    'H' => 3600.0,
                    'M' => 60.0,
                    _ => 1.0,
                };
                num.clear();
            }
            _ => return None,
        }
    }
    Some(total)
}

/// Tidal: страница трека отдаёт исполнителя, название, альбом, длительность и ISRC (по нему YouTube Music
/// находит ту же запись); альбом — по названию из каталога Deezer. Список треков плейлиста Tidal без входа не показывает.
fn tidal(url: &str, log: &dyn Fn(String)) -> Result<MusicList, String> {
    let segs = path_segs(url);
    let kind_at = segs
        .iter()
        .position(|s| {
            matches!(
                s.to_ascii_lowercase().as_str(),
                "track" | "album" | "playlist" | "mix" | "video"
            )
        })
        .ok_or(tr(
            "Tidal: не понял ссылку — нужна ссылка на трек или альбом",
            "Tidal: couldn't parse the link — expected a track or album link",
        ))?;
    let kind = segs[kind_at].to_ascii_lowercase();
    // tidal.com/album/midnights/255207222 — id последним; tidal.com/browse/track/123/u — первым числом после вида
    let id = segs[kind_at + 1..]
        .iter()
        .find(|s| {
            s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
                && s.chars().any(|c| c.is_ascii_digit())
        })
        .cloned()
        .ok_or(tr(
            "Tidal: в ссылке нет номера трека или альбома",
            "Tidal: the link has no track or album id",
        ))?;
    match kind.as_str() {
        "track" => {
            let page = fetch(&format!("https://tidal.com/browse/track/{id}"))?;
            let ld = json_ld(&page, "MusicRecording").ok_or(tr(
                "Tidal не отдал сведения о треке (удалён или недоступен в регионе)",
                "Tidal returned no track info (removed or unavailable in your region)",
            ))?;
            let artist = ld["byArtist"].as_array().into_iter().flatten().map(|a| s(a, "name")).filter(|n| !n.is_empty()).collect::<Vec<_>>().join(", ");
            let t = Track {
                artist,
                title: s(&ld, "name"),
                album: s(&ld["inAlbum"], "name"),
                duration: ld["duration"].as_str().and_then(iso_duration),
                year: ld["datePublished"].as_str().and_then(parse_year),
                track_number: ld["position"].as_u64().map(|n| n as u32),
                isrc: ld["isrcCode"].as_str().filter(|x| !x.is_empty()).map(String::from),
                preview_url: None,
                cover: ld["image"].as_str().map(String::from),
                source: None,
                key: format!("tidal:{id}"),
            };
            if t.title.is_empty() {
                return Err(tr("Tidal не отдал название трека", "Tidal returned no track title").into());
            }
            Ok(MusicList { name: t.display(), service: "Tidal".into(), tracks: vec![t], note: None, by_album: false, single: true })
        }
        "album" => {
            let page = fetch(&format!("https://tidal.com/browse/album/{id}"))?;
            let ld = json_ld(&page, "MusicAlbum").ok_or(tr(
                "Tidal не отдал сведения об альбоме",
                "Tidal returned no album info",
            ))?;
            let name = s(&ld, "name");
            let artist = ld["byArtist"].as_array().and_then(|a| a.first()).map(|a| s(a, "name")).unwrap_or_default();
            log(tr_format!(
                "Tidal: альбом «{}» ({}) — список треков беру из каталога Deezer.",
                "Tidal: album «{}» ({}) — taking the track list from the Deezer catalog.",
                name,
                artist
            ));
            let q = format!("{artist} {name}");
            let found = get_json(&format!("https://api.deezer.com/search/album?q={}&limit=10", qenc(&q)), &[])?;
            let list = found["data"].as_array().cloned().unwrap_or_default();
            let pick = list.iter().find(|a| normalize(&s(a, "title")) == normalize(&name)).or(list.first())
                .ok_or(tr_format!(
                    "альбома «{}» нет в каталоге Deezer — вставьте названия треков, по одному на строку",
                    "album «{}» isn't in the Deezer catalog — paste track titles, one per line",
                    name
                ))?;
            let a = get_json(&format!("https://api.deezer.com/album/{}", pick["id"].as_i64().unwrap_or(0)), &[])?;
            let mut tracks = deezer_album_tracks(&a);
            if tracks.is_empty() {
                return Err(tr_format!(
                    "Deezer не отдал треки альбома «{}»",
                    "Deezer returned no tracks for album «{}»",
                    name
                ));
            }
            if let Some(c) = ld["image"].as_str() {
                tracks.iter_mut().filter(|t| t.cover.is_none()).for_each(|t| t.cover = Some(c.to_string()));
            }
            Ok(MusicList { name, service: "Tidal".into(), tracks, note: None, by_album: false, single: false })
        }
        _ => Err("Tidal показывает треки плейлиста только после входа в аккаунт. Вставьте вместо ссылки названия треков \
                  («исполнитель — название», по одному на строку) — программа найдёт их сама."
            .into()),
    }
}

// ---------- KHInsider и Internet Archive ----------

/// KHInsider: страница альбома — весь альбом (треки, длительности, обложка);
/// страница трека — один трек, звук качается напрямую с его страницы (music_dl.rs).
fn khinsider(url: &str) -> Result<MusicList, String> {
    let Some((album, track)) = crate::khinsider_dl::album_ref(url) else {
        return Err(
            "не понял ссылку KHInsider — нужна ссылка на альбом или трек \
                    (downloads.khinsider.com/game-soundtracks/album/…)"
                .into(),
        );
    };
    match track {
        None => {
            let html = crate::khinsider_dl::fetch(&crate::khinsider_dl::album_url(&album))?;
            khinsider_album_list(&album, &html)
        }
        Some(slug) => {
            let html =
                crate::khinsider_dl::fetch(&crate::khinsider_dl::track_page_url(&album, &slug))?;
            khinsider_track_list(&album, &slug, &html)
        }
    }
}

/// Весь альбом KHInsider из HTML страницы (чистая функция — для offline-тестов).
fn khinsider_album_list(album: &str, html: &str) -> Result<MusicList, String> {
    let a = crate::khinsider_dl::parse_album(html)?;
    if a.tracks.is_empty() {
        return Err("на странице альбома KHInsider нет треков".into());
    }
    let cover = a.cover.clone();
    let tracks = a
        .tracks
        .into_iter()
        .map(|t| Track {
            // У альбомов KHInsider нет автора в таблице — игра/композитор указаны на странице.
            artist: String::new(),
            title: t.title,
            album: a.title.clone(),
            duration: t.duration,
            cover: cover.clone(),
            source: None,
            key: format!("khinsider:{album}:{}", t.slug),
            ..Default::default()
        })
        .collect();
    Ok(MusicList {
        name: a.title,
        service: "KHInsider".into(),
        tracks,
        note: None,
        by_album: false,
        single: false,
    })
}

/// Один трек KHInsider из HTML его страницы (чистая функция — для offline-тестов).
fn khinsider_track_list(album: &str, slug: &str, html: &str) -> Result<MusicList, String> {
    let page = crate::khinsider_dl::parse_track_page(html)?;
    let title = page
        .song
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| crate::khinsider_dl::percent_decode(slug));
    let t = Track {
        artist: String::new(),
        title,
        album: page.album.unwrap_or_default(),
        duration: None,
        cover: None,
        source: None,
        key: format!("khinsider:{album}:{slug}"),
        ..Default::default()
    };
    Ok(MusicList {
        name: t.display(),
        service: "KHInsider".into(),
        tracks: vec![t],
        note: None,
        by_album: false,
        single: true,
    })
}

/// Internet Archive: страница раздачи — FLAC-файлы раздачи, каждый как трек.
fn ia(url: &str) -> Result<MusicList, String> {
    let id = crate::ia_dl::item_id(url).ok_or(
        "не понял ссылку Internet Archive — нужна страница раздачи (archive.org/details/…)",
    )?;
    let item = crate::ia_dl::fetch_item(&id)?;
    crate::ia_dl::item_list(&item)
}

/// Amazon Music, Qobuz, Звук, Beatport и другие: до появления собственного способа
/// получения метаданных предлагаем вставить название или передать список расширением.
fn other_music(service: &str) -> Result<MusicList, String> {
    Err(format!(
        "{service}: по ссылке программа пока не может узнать название трека. Вставьте вместо ссылки «исполнитель — название» \
         (можно несколько, по одной в строке) или передайте список через расширение браузера — программа найдёт трек сама."
    ))
}

/// Звук: трек, релиз или плейлист по ссылке. Каталог и звук — по своему токену
/// (`zvuk_token`): без токена списки через API недоступны, программа предлагает
/// вставить названия или взять список расширением (как раньше).
fn zvuk(url: &str, s: &Settings, log: &dyn Fn(String)) -> Result<MusicList, String> {
    let Some((kind, id)) = crate::zvuk_dl::parse_url_id(url) else {
        return Err("Звук: не понял ссылку — нужна ссылка на трек, релиз или плейлист".into());
    };
    let Some(token) = crate::zvuk_dl::token_of(s).map(str::to_string) else {
        return Err(
            "Звук: каталог и звук отдаёт свой токен («Настройки → Аккаунты → Звук»). Пока его нет — вставьте вместо ссылки \
             «исполнитель — название» (можно несколько, по одной в строке) или передайте список через расширение браузера."
                .into(),
        );
    };
    crate::zvuk_dl::list(&token, kind, &id, log)
}

/// Splice: сэмплы продаются по подписке и скачиваются только в приложении Splice. Программа показывает,
/// что это за сэмпл (название, пак, темп, тональность), и не ищет его копии на других сайтах.
fn splice(url: &str) -> String {
    let segs = path_segs(url);
    let pack = segs
        .iter()
        .position(|s| s == "packs")
        .and_then(|i| segs.get(i + 2))
        .map(|p| slug_words(p));
    let sample = segs
        .iter()
        .position(|s| s == "sample" || s == "samples")
        .and_then(|i| segs.get(i + 2).or(segs.get(i + 1)))
        .filter(|s| !s.chars().all(|c| c.is_ascii_hexdigit() || c == '-'))
        .map(|s| {
            s.trim_end_matches(".wav")
                .trim_end_matches(".mp3")
                .to_string()
        });
    let page_title = fetch(url)
        .ok()
        .and_then(|h| meta_content(&h, "og:title"))
        .map(|t| html_unescape(&t))
        .filter(|t| !t.starts_with("Royalty-Free") && !t.is_empty())
        .map(|t| t.trim_end_matches("| Splice").trim().to_string());
    let name = page_title.or(sample.clone());
    let mut parts = Vec::new();
    if let Some(n) = &name {
        parts.push(format!("сэмпл «{n}»"));
    }
    if let Some(p) = pack {
        parts.push(format!("пак «{p}»"));
    }
    let src = name.unwrap_or_default();
    if let Some(bpm) = src.split(['_', '-', ' ']).find_map(|w| {
        let w = w.to_ascii_lowercase();
        let n = w.trim_end_matches("bpm");
        (n.len() >= 2 && n.len() <= 3 && n.chars().all(|c| c.is_ascii_digit()))
            .then(|| n.parse::<u32>().ok())
            .flatten()
            .filter(|n| (60..=200).contains(n))
    }) {
        parts.push(format!("{bpm} BPM"));
    }
    if let Some(k) = src.split(['_', '-', ' ']).find(|w| splice_key(w)) {
        parts.push(format!("тональность {k}"));
    }
    let what = if parts.is_empty() {
        "это ссылка на Splice".to_string()
    } else {
        format!("Splice: {}", parts.join(", "))
    };
    format!(
        "{what}. Сэмплы Splice продаются по подписке и скачиваются только в приложении Splice — откройте ссылку там. \
         Искать копии платных сэмплов на других сайтах программа не будет."
    )
}

fn slug_words(s: &str) -> String {
    s.split(['-', '_'])
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// «Cmin», «F#maj», «Am», «Bb» — похоже на тональность из имени сэмпла.
fn splice_key(w: &str) -> bool {
    let mut c = w.chars();
    let Some(n) = c.next() else { return false };
    if !matches!(n, 'A'..='G') {
        return false;
    }
    let rest: String = c.collect();
    let rest = rest
        .strip_prefix('#')
        .or_else(|| rest.strip_prefix('b'))
        .unwrap_or(&rest)
        .to_ascii_lowercase();
    matches!(rest.as_str(), "" | "m" | "min" | "maj" | "minor" | "major")
        && w.len() <= 7
        && w.len() > 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retag_simplifies_remaster_and_multi_artist_queries() {
        let queen = Track { artist: "Queen".into(), title: "Killer Queen - Remastered 2011.".into(), ..Default::default() };
        let q = retag_query(&queen);
        assert_eq!(q.artist, "Queen");
        assert_eq!(q.title, "Killer Queen");
        let ost = Track { artist: "Various Artists, OST & Guest feat. Singer".into(), title: "Opening [Official Audio]".into(), ..Default::default() };
        let q = retag_query(&ost);
        assert_eq!(q.artist, "Various Artists");
        assert_eq!(q.title, "Opening");
    }

    #[test]
    fn retag_retries_only_after_miss_and_preserves_identity() {
        let mut t = Track {
            artist: "Queen".into(), title: "Killer Queen - Remastered 2011".into(),
            duration: Some(181.0), album: String::new(), ..Default::default()
        };
        let mut queries = Vec::new();
        retag_enrich_with(&mut t, |q| {
            queries.push((q.artist.clone(), q.title.clone()));
            if queries.len() == 1 { return (None, false); }
            (Some(Track {
                artist: "Wrong artist".into(), title: "Wrong title".into(),
                album: "Sheer Heart Attack".into(), year: Some(1974),
                duration: Some(1.0), source: Some("not copied".into()), ..Default::default()
            }), false)
        });
        assert_eq!(queries, [
            ("Queen".into(), "Killer Queen - Remastered 2011".into()),
            ("Queen".into(), "Killer Queen".into())
        ]);
        assert_eq!(t.album, "Sheer Heart Attack");
        assert_eq!(t.artist, "Queen");
        assert_eq!(t.title, "Killer Queen - Remastered 2011");
        assert_eq!(t.duration, Some(181.0));

        let mut released = Track {
            artist: "Queen".into(),
            title: "Killer Queen".into(),
            album: "A Night at the Opera".into(),
            ..Default::default()
        };
        retag_enrich_with(&mut released, |_| {
            (Some(Track {
                album: "Sheer Heart Attack".into(),
                year: Some(1974),
                ..Default::default()
            }), false)
        });
        assert_eq!(released.album, "A Night at the Opera");
        assert_eq!(released.year, Some(1974));

        let mut no_retry = Track { artist: "Artist".into(), title: "Title".into(), ..Default::default() };
        let mut count = 0;
        retag_enrich_with(&mut no_retry, |_| {
            count += 1;
            (Some(Track { album: "Album".into(), ..Default::default() }), false)
        });
        assert_eq!(count, 1);
    }

    #[test]
    fn retag_query_ascii_offsets_keep_unicode_artist_safe() {
        let input = Track {
            artist: "İstanbul feat. Guest".into(),
            title: "Song (Remastered 2020)".into(),
            ..Default::default()
        };
        let query = retag_query(&input);
        assert_eq!(query.artist, "İstanbul");
        assert_eq!(query.title, "Song");
    }

    #[test]
    fn spotify_live_entity_metadata_and_high_res_visual_identity() {
        let entity = json!({
            "name": "Song",
            "artists": [{"name": "Artist"}],
            "duration": 201000,
            "releaseDate": {"isoString": "2021-08-03"},
            "audioPreview": {"url": "https://p.scdn.co/mp3-preview/sample"},
            "visualIdentity": {"image": [
                {"url": "https://i.scdn.co/image/low", "maxWidth": 64, "maxHeight": 64},
                {"url": "https://i.scdn.co/image/mid", "maxWidth": 300, "maxHeight": 300},
                {"url": "https://i.scdn.co/image/high", "maxWidth": 640, "maxHeight": 640}
            ]}
        });
        let t = spotify_entity_track(&entity, "3ty4jnVIJ9My8ZnXFMc0Fg").unwrap();
        assert_eq!(t.year, Some(2021));
        assert_eq!(t.duration, Some(201.0));
        assert_eq!(t.preview_url.as_deref(), Some("https://p.scdn.co/mp3-preview/sample"));
        assert_eq!(t.cover.as_deref(), Some("https://i.scdn.co/image/high"));
    }

    #[test]
    fn complete_metadata_still_needs_cover_fallback_after_primary_failure() {
        let t = Track {
            album: "Album".into(),
            year: Some(2024),
            preview_url: Some("https://preview.example/audio.mp3".into()),
            isrc: Some("USABC1234567".into()),
            track_number: Some(1),
            ..Default::default()
        };
        assert!(metadata_complete(&t));
        assert!(metadata_enrichment_needed(&t, false));
        assert!(!metadata_enrichment_needed(&t, true));
    }

    #[test]
    fn itunes_localized_release_matches_without_accepting_the_single() {
        let wanted = Track {
            artist: "Kikuo".into(),
            title: "愛して 愛して 愛して".into(),
            album: "きくおミク3".into(),
            duration: Some(252.0),
            year: Some(2013),
            ..Default::default()
        };
        let mut hit = json!({
            "artistName": "きくお",
            "trackName": "愛して 愛して 愛して (Feat. 初音ミク)",
            "collectionName": "きくおミク3 (Feat. 初音ミク)",
            "trackTimeMillis": 252000,
            "releaseDate": "2013-09-11T12:00:00Z",
            "trackNumber": 2
        });
        assert!(itunes_metadata_match(&wanted, &hit));
        hit["collectionName"] = json!("愛して愛して愛して (feat. 初音ミク) - Single");
        assert!(!itunes_metadata_match(&wanted, &hit));
    }

    #[test]
    fn metadata_candidate_matching_rejects_wrong_artist_and_release() {
        let t = Track {
            artist: "The Artist".into(),
            title: "Known Song".into(),
            album: "Original Album".into(),
            duration: Some(180.0),
            ..Default::default()
        };
        assert!(metadata_candidate_match(
            &t,
            "Known Song",
            "The Artist",
            Some(181.0)
        ));
        assert!(!metadata_candidate_match(
            &t,
            "Known Song",
            "Other Artist",
            Some(180.0)
        ));
        assert!(!metadata_candidate_match(
            &t,
            "Known Song",
            "The Artist",
            Some(200.0)
        ));
    }

    #[test]
    fn spool_list_preserves_isrc_year_and_track_number_compatibly() {
        let old = json!({"name":"old","service":"Spotify","tracks":[
            {"id":"oldid","title":"Old"}
        ]});
        let new = json!({"name":"new","service":"Spotify","tracks":[
            {"id":"newid","title":"New","isrc":"USABC1234567","year":2024,"track_number":7}
        ]});
        let dir = std::env::temp_dir();
        let old_path = dir.join(format!("vgd-music-old-{}.json", std::process::id()));
        let new_path = dir.join(format!("vgd-music-new-{}.json", std::process::id()));
        std::fs::write(&old_path, old.to_string()).unwrap();
        std::fs::write(&new_path, new.to_string()).unwrap();
        let old_track = read_list(&old_path).unwrap().tracks.remove(0);
        let new_track = read_list(&new_path).unwrap().tracks.remove(0);
        let _ = std::fs::remove_file(old_path);
        let _ = std::fs::remove_file(new_path);
        assert_eq!(old_track.isrc, None);
        assert_eq!(old_track.year, None);
        assert_eq!(new_track.isrc.as_deref(), Some("USABC1234567"));
        assert_eq!(new_track.year, Some(2024));
        assert_eq!(new_track.track_number, Some(7));
    }

    #[test]
    fn vk_list_with_streams() {
        let path = std::env::temp_dir().join(format!("vgd-test-vk-{}.json", std::process::id()));
        let body = json!({ "name": "Мой плейлист", "service": "VK", "tracks": [
            { "id": "-2001_123", "artist": "A", "title": "B", "duration": 200, "url": "https://cs1.vkuseraudio.net/s/v1/ac/x/index.m3u8?siren=1", "cover": "https://sun9.userapi.com/c.jpg" },
            { "id": "-2001_124", "artist": "C", "title": "D", "url": "" }
        ]});
        std::fs::write(&path, body.to_string()).unwrap();
        let l = read_list(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(l.tracks.len(), 2);
        assert_eq!(l.tracks[0].key, "vk:-2001_123");
        assert_eq!(
            l.tracks[0].source.as_deref(),
            Some("https://cs1.vkuseraudio.net/s/v1/ac/x/index.m3u8?siren=1")
        );
        assert_eq!(
            l.tracks[0].cover.as_deref(),
            Some("https://sun9.userapi.com/c.jpg")
        );
        assert_eq!(l.tracks[1].source, None); // нет ссылки — программа ищет замену
    }

    #[test]
    fn spotify_page_tracks() {
        let l = tracks_from_page(
            r#"{"name":"All Out 80s","total":3,"tracks":[{"id":"a1","title":"Africa","artist":"TOTO","album":"Toto IV","duration":295},
               {"id":"b2","title":"Holiday","artist":"Madonna","duration":null},{"id":"c3","title":""}]}"#,
        )
        .unwrap();
        assert_eq!(l.name, "All Out 80s");
        assert_eq!(l.tracks.len(), 2);
        assert_eq!(l.tracks[0].key, "spotify:a1");
        assert_eq!(l.tracks[0].duration, Some(295.0));
        assert!(
            l.note.is_some(),
            "собрано меньше, чем в заголовке, — сказать об этом"
        );
        assert!(tracks_from_page(r#"{"error":"нет списка"}"#).is_err());
    }

    #[test]
    fn vk_page_titles() {
        assert_eq!(page_title_track("ВКонтакте | ВКонтакте"), None);
        assert_eq!(
            page_title_track("Steve Lacy &#8212; Dark Red | VK"),
            Some(("Steve Lacy".into(), "Dark Red".into()))
        );
        assert_eq!(
            meta_content(
                r#"<meta property="og:title" content="A — B" />"#,
                "og:title"
            )
            .as_deref(),
            Some("A — B")
        );
    }

    #[test]
    fn spotify_links() {
        assert_eq!(
            spotify_ref("https://open.spotify.com/playlist/5HPP8szpJyUcaYnDeEbHz3?si=4ca"),
            Some(("playlist".into(), "5HPP8szpJyUcaYnDeEbHz3".into()))
        );
        assert_eq!(
            spotify_ref("https://open.spotify.com/intl-ru/album/abc"),
            Some(("album".into(), "abc".into()))
        );
    }

    /// iTunes Search: тот же трек по названию/длительности, чужие и без preview — мимо.
    #[test]
    fn itunes_preview_pick() {
        let v: Value = serde_json::from_str(
            r#"{"results":[
                {"wrapperType":"track","trackName":"Dark Red (Instrumental)","artistName":"Steve Lacy","trackTimeMillis":172000,"previewUrl":""},
                {"wrapperType":"song","trackName":"Dark Red","artistName":"Steve Lacy","trackTimeMillis":173000},
                {"wrapperType":"track","trackName":"Dark Red","artistName":"Steve Lacy","trackTimeMillis":173000,"previewUrl":"https://audio.is.mzstatic.com/1.m4a"}]}"#,
        )
        .unwrap();
        let want = Track {
            artist: "Steve Lacy".into(),
            title: "Dark Red".into(),
            duration: Some(173.0),
            ..Default::default()
        };
        assert_eq!(
            itunes_pick(&v, &want).map(|r| r["previewUrl"].as_str()),
            Some(Some("https://audio.is.mzstatic.com/1.m4a"))
        );
        // названия совпадают, но длительность не та (90 с ≠ 173 с) — не тот трек
        let remix = Track {
            artist: "Steve Lacy".into(),
            title: "Dark Red".into(),
            duration: Some(90.0),
            ..Default::default()
        };
        assert!(itunes_pick(&v, &remix).is_none());
        // без слова названия — тоже мимо
        let other = Track {
            artist: "Steve Lacy".into(),
            title: "Some Other Song".into(),
            duration: Some(173.0),
            ..Default::default()
        };
        assert!(itunes_pick(&v, &other).is_none());
    }

    /// Отрывок, записанный у трека самим сервисом (Apple/Spotify), — честный резерв после Deezer и iTunes.
    #[test]
    fn preview_url_fills_from_sources() {
        // Deezer в поиске и карточке отдаёт preview сразу
        let d = deezer_track(
            &serde_json::json!({"id": 5, "title": "Dark Red", "preview": "https://p.deezer/5.mp3"}),
            None,
            None,
        )
        .unwrap();
        assert_eq!(d.preview_url.as_deref(), Some("https://p.deezer/5.mp3"));
        // Apple Music lookup отдаёт previewUrl
        let a: Value = serde_json::from_str(
            r#"{"wrapperType":"track","trackId":9,"trackName":"X","artistName":"Y","previewUrl":"https://p.apple/9.m4a"}"#,
        )
        .unwrap();
        let t = apple_lookup_track(&a).unwrap();
        assert_eq!(t.preview_url.as_deref(), Some("https://p.apple/9.m4a"));
    }

    #[test]
    fn music_links() {
        assert!(is_music_url("https://vk.ru/music/playlist/429566295_18"));
        assert!(is_music_url(
            "https://music.yandex.ru/artist/357420?utm_source=web"
        ));
        assert!(!is_music_url("https://vk.com/video-77521_162222515"));
        assert!(!is_music_url("https://www.youtube.com/watch?v=x"));
    }

    /// Bandcamp: трек, альбом и страница скачивания — музыка; вход, главная и
    /// обложка с bcbits — нет. Трек и альбом — «маленькая музыка», /download — нет.
    #[test]
    fn bandcamp_links() {
        assert!(is_music_url(
            "https://doctorturtle.bandcamp.com/track/jolenta-clears-the-table"
        ));
        assert!(is_music_url(
            "https://projektrecords.bandcamp.com/album/ghost-tracks-name-your-price"
        ));
        assert!(is_music_url(
            "https://bandcamp.com/download?fsig=x&id=3171998007&type=track"
        ));
        assert!(!is_music_url("https://bandcamp.com/login"));
        assert!(!is_music_url("https://bandcamp.com/"));
        assert!(!is_music_url(
            "https://f4.bcbits.com/img/a3130122900_10.jpg"
        ));
        assert!(is_small_music(
            "https://doctorturtle.bandcamp.com/track/jolenta-clears-the-table"
        ));
        assert!(is_small_music(
            "https://projektrecords.bandcamp.com/album/ghost-tracks-name-your-price"
        ));
        assert!(!is_small_music(
            "https://bandcamp.com/download?fsig=x&id=3171998007"
        ));
    }

    #[test]
    fn search_lines() {
        for q in [
            "The Weeknd — Blinding Lights",
            "Кино - Группа крови",
            "numb",
            "Mr. Brightside",
            "AC/DC Thunderstruck",
            "Земфира искала",
        ] {
            assert!(is_search(q), "{q}");
            assert!(is_music_url(q), "{q}");
        }
        for l in [
            "https://youtu.be/x",
            "youtu.be/dQw4w9WgXcQ",
            "www.youtube.com/watch?v=x",
            "vk.com/audio-1_2",
            "example.com",
            "vgdlist:C:\\a.json",
            "",
            "  ",
            "---",
        ] {
            assert!(!is_search(l), "{l}");
        }
    }

    /// Совпадение по названию: «Hana ni bourei» не выдаёт себя за «花に亡霊».
    #[test]
    fn title_words_prefer_the_asked_song() {
        assert!(title_words_hit("花に亡霊", "花に亡霊"));
        assert!(!title_words_hit("Hana ni bourei", "花に亡霊"));
        assert!(title_words_hit("Hana ni Bourei", "Hana ni Bourei"));
        assert!(title_words_hit(
            "Hana ni Bourei (Music Box)",
            "Hana ni Bourei"
        ));
        assert!(title_words_hit("что угодно", ""));
    }

    /// Кавер-метки штрафуются, только если пользователь их сам не просил.
    #[test]
    fn cover_variants_are_penalized() {
        assert_eq!(variant_penalty("Hana ni Bourei", "Hana ni Bourei"), 0);
        assert_eq!(
            variant_penalty("Hana ni Bourei (Music Box)", "Hana ni Bourei"),
            1
        );
        assert_eq!(
            variant_penalty("Relaxing Music Box Lullaby", "Hana ni Bourei"),
            3
        );
        assert_eq!(variant_penalty("8-bit Hana", "Hana ni Bourei"), 1);
        // Пользователь сам попросил karaoke/cover — это не кавер-подмена.
        assert_eq!(
            variant_penalty("Hana ni Bourei (Karaoke)", "Hana ni Bourei karaoke"),
            0
        );
        assert_eq!(variant_penalty("Hana ni Bourei Cover", "Hana cover"), 0);
    }

    #[test]
    fn matching() {
        let t = Track {
            artist: "Radiohead".into(),
            title: "Bullet Proof ... I Wish I Was".into(),
            duration: Some(208.7),
            ..Default::default()
        };
        assert!(matches(
            &t,
            "Bullet Proof ... I Wish I Was",
            "Radiohead",
            Some(209.0)
        ));
        assert!(!matches(
            &t,
            "Bullet Proof ... I Wish I Was (Live)",
            "Radiohead",
            Some(209.0)
        ));
        assert!(!matches(
            &t,
            "Bullet Proof ... I Wish I Was",
            "Radiohead",
            Some(260.0)
        ));
        assert!(!matches(&t, "Creep", "Radiohead", Some(208.0)));
        assert_eq!(normalize("Song (Official Video) feat. X"), "song");
    }

    /// Одиночный «mix» в скобках — не оригинал: «残酷な天使のテーゼ (Ambivalence Mix)»
    /// не выдаёт себя за «残酷な天使のテーゼ», если «mix» не было в запросе.
    #[test]
    fn single_mix_versions_are_rejected_unless_asked() {
        let t = Track {
            artist: "Yoko Takahashi".into(),
            title: "残酷な天使のテーゼ".into(),
            duration: Some(258.0),
            ..Default::default()
        };
        assert!(!matches(
            &t,
            "残酷な天使のテーゼ (Ambivalence Mix)",
            "Yoko Takahashi",
            Some(258.0)
        ));
        assert!(!matches(
            &t,
            "残酷な天使のテーゼ (Club Mix)",
            "Yoko Takahashi",
            Some(258.0)
        ));
        assert!(!matches(
            &t,
            "残酷な天使のテーゼ (Extended Mix)",
            "Yoko Takahashi",
            Some(258.0)
        ));
        // mix как часть слова фильтр не задевает.
        assert!(matches(
            &t,
            "残酷な天使のテーゼ",
            "Yoko Takahashi",
            Some(258.0)
        ));
        // Пользователь сам просил «mix» в названии — вариант не отклоняется.
        let want_mix = Track {
            artist: "Yoko Takahashi".into(),
            title: "残酷な天使のテーゼ (Ambivalence Mix)".into(),
            duration: Some(258.0),
            ..Default::default()
        };
        assert!(matches(
            &want_mix,
            "残酷な天使のテーゼ (Ambivalence Mix)",
            "Yoko Takahashi",
            Some(258.0)
        ));
    }

    /// Схема vgdlist (Contract): `preview_url` и `duration` — опциональные поля,
    /// старые payload-ы без них обязаны десериализоваться.
    #[test]
    fn vgdlist_with_preview_and_duration() {
        let path = std::env::temp_dir().join(format!("vgd-test-sp-{}.json", std::process::id()));
        let body = json!({ "name": "Holy Fawn", "service": "Spotify", "tracks": [
            { "id": "5XuU9htN358NTMCcqRvfDV", "title": "Yawning", "artist": "Holy Fawn",
              "album": "Dimensional Blend", "duration": 214,
              "preview_url": "https://p.scdn.co/mp3-preview/abc123", "idx": 1 }
        ]});
        std::fs::write(&path, body.to_string()).unwrap();
        let l = read_list(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(l.tracks.len(), 1);
        let t = &l.tracks[0];
        assert_eq!(t.key, "spotify:5XuU9htN358NTMCcqRvfDV");
        assert_eq!(t.artist, "Holy Fawn");
        assert_eq!(t.duration, Some(214.0));
        assert_eq!(
            t.preview_url.as_deref(),
            Some("https://p.scdn.co/mp3-preview/abc123")
        );
        // Старый payload (VK-формат, поле `preview` без `_url`) — тоже читается.
        let old = json!({ "name": "x", "service": "VK", "tracks": [
            { "id": "1", "artist": "A", "title": "B", "preview": "https://p.vk/1.mp3" }
        ]});
        std::fs::write(&path, old.to_string()).unwrap();
        let l = read_list(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(
            l.tracks[0].preview_url.as_deref(),
            Some("https://p.vk/1.mp3")
        );
    }

    /// Дополнение трека из данных встраиваемого плеера: пустые поля заполняются,
    /// непустые не перетираются (фикстура `__NEXT_DATA__` без сети).
    #[test]
    fn spotify_entity_track_fills_artist_and_preview() {
        // Фрагмент реального __NEXT_DATA__ страницы open.spotify.com/embed/track/…
        let entity: Value = serde_json::from_str(
            r#"{
            "name": "Yawning",
            "uri": "spotify:track:5XuU9htN358NTMCcqRvfDV",
            "duration": 214240,
            "audioPreview": { "url": "https://p.scdn.co/mp3-preview/deadbeef", "format": "mp3" },
            "artists": [{ "name": "Holy Fawn" }, { "name": "someone else" }],
            "coverArt": { "sources": [{ "url": "https://i.scdn.co/image/ab67616d" }] }
        }"#,
        )
        .unwrap();
        let t = spotify_entity_track(&entity, "5XuU9htN358NTMCcqRvfDV").unwrap();
        assert_eq!(t.artist, "Holy Fawn, someone else");
        assert_eq!(t.duration, Some(214.24));
        assert_eq!(
            t.preview_url.as_deref(),
            Some("https://p.scdn.co/mp3-preview/deadbeef")
        );
        // У трека из строки альбома исполнителя не было — заполняем, свои данные не трогаем.
        let mut from_list = Track {
            title: "Yawning".into(),
            album: "Dimensional Blend".into(),
            key: "spotify:5XuU9htN358NTMCcqRvfDV".into(),
            ..Default::default()
        };
        backfill_track(&mut from_list, &t);
        assert_eq!(from_list.artist, "Holy Fawn, someone else");
        assert_eq!(from_list.title, "Yawning");
        assert_eq!(from_list.album, "Dimensional Blend");
        assert_eq!(
            from_list.preview_url.as_deref(),
            Some("https://p.scdn.co/mp3-preview/deadbeef")
        );
        // Трек без названия — не трек.
        assert!(spotify_entity_track(&json!({}), "x").is_none());
    }

    /// Эталон для сверки по звуку: отрывок Spotify (p.scdn.co/mp3-preview) — первый источник,
    /// выше каталогов Deezer и iTunes (без сети: до них дело не доходит).
    #[test]
    fn spotify_preview_is_first_reference() {
        let t = Track {
            artist: "Holy Fawn".into(),
            title: "Yawning".into(),
            preview_url: Some("https://p.scdn.co/mp3-preview/deadbeef".into()),
            ..Default::default()
        };
        assert_eq!(
            preview_url_for(&t).as_deref(),
            Some("https://p.scdn.co/mp3-preview/deadbeef")
        );
    }

    /// Bandcamp `mp3-128` и SoundCloud preview — тоже `preview_url` самого сервиса:
    /// они стоят первыми, выше каталогов (иначе эталон искался бы лишними
    /// запросами в Deezer/iTunes и для редких треков не находился бы вовсе).
    /// Без сети: при сработавшем шаге 1 каталоги не вызываются.
    #[test]
    fn own_preview_is_first_reference() {
        for url in [
            "https://t4.bcbits.com/stream/abc/mp3-128/x.mp3",
            "https://sndcdn.com/preview/1.mp3",
        ] {
            let t = Track {
                artist: "Someone".into(),
                title: "Song".into(),
                preview_url: Some(url.into()),
                ..Default::default()
            };
            assert_eq!(own_preview_url(&t).as_deref(), Some(url));
            assert_eq!(preview_url_for(&t).as_deref(), Some(url));
        }
        // Не http — не эталон (пустой/битый preview_url каталогам не мешает).
        let bad = Track {
            preview_url: Some("не ссылка".into()),
            ..Default::default()
        };
        assert_eq!(own_preview_url(&bad), None);
    }

    /// SoundCloud-витрины — не контент: в очередь не попадают (даже из буфера),
    /// треки, сеты и профили артистов проходят штатно.
    #[test]
    fn soundcloud_storefront_urls_are_rejected() {
        for bad in [
            "https://soundcloud.com",
            "https://soundcloud.com/",
            "https://soundcloud.com/stream",
            "https://soundcloud.com/feed",
            "https://soundcloud.com/you/library",
            "https://soundcloud.com/you/likes",
            "https://soundcloud.com/discover",
            "https://soundcloud.com/discover/sets/featured:all-music",
            "https://soundcloud.com/search?q=x",
            "https://soundcloud.com/charts/top",
            "https://soundcloud.com/settings/account",
            "https://soundcloud.com/messages",
            "https://soundcloud.com/notifications",
            "https://soundcloud.com/upload",
            "https://soundcloud.com/pro",
            "https://soundcloud.com/pages/legal",
            "https://soundcloud.com/STREAM",
        ] {
            assert!(
                !soundcloud_url_is_content(bad),
                "витрина должна отсекаться: {bad}"
            );
            assert!(!is_music_url(bad), "витрина не музыкальная ссылка: {bad}");
        }
        for good in [
            "https://soundcloud.com/artist/track-name",
            "https://soundcloud.com/artist/track-name?in=other/track",
            "https://soundcloud.com/artist/track-name/",
            "https://soundcloud.com/artist/sets/ep",
            "https://soundcloud.com/artist",
            "https://soundcloud.com/pagesfan-artist", // ник, лишь начинающийся с «pages»
        ] {
            assert!(
                soundcloud_url_is_content(good),
                "контент должен проходить: {good}"
            );
            assert!(is_music_url(good), "контент — музыкальная ссылка: {good}");
        }
        // Не SoundCloud вообще — фильтр не отвечает (решают другие проверки).
        assert!(!soundcloud_url_is_content("https://youtube.com/watch?v=x"));
    }

    /// vgdlist от Spicetify: `id` (22-символьный base62) сохраняется в ключ и
    /// вынимается хелпером, `spotify:image:<hex>` превращается в HTTPS-обложку
    /// 640px, artist не пустой — ленивый резолв превью возможен без дополнения.
    #[test]
    fn vgdlist_spotify_id_and_cover() {
        let path = std::env::temp_dir().join(format!("vgd-test-sp2-{}.json", std::process::id()));
        let body = json!({ "name": "Плейлист", "service": "Spotify", "tracks": [
            { "id": "7k6hhLbsJ7ysAzBnw9AZFt", "title": "Song", "artist": "Artist",
              "cover": "spotify:image:ab67616d00001e02d1c12c89bf555994656c27a7" }
        ]});
        std::fs::write(&path, body.to_string()).unwrap();
        let l = read_list(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(l.tracks.len(), 1);
        let t = &l.tracks[0];
        assert_eq!(t.key, "spotify:7k6hhLbsJ7ysAzBnw9AZFt");
        assert_eq!(spotify_track_id(t), Some("7k6hhLbsJ7ysAzBnw9AZFt"));
        assert_eq!(t.artist, "Artist");
        assert_eq!(t.preview_url, None);
        assert_eq!(
            t.cover.as_deref(),
            Some("https://i.scdn.co/image/ab67616d0000b273d1c12c89bf555994656c27a7")
        );
        // Мелкий размер 64px — тоже подменяется на 640px.
        let t64 = Track {
            cover: Some("spotify:image:ab67616d00004851aaaaaaaaaaaaaaaaaaaaaa".into()),
            ..Default::default()
        };
        assert_eq!(
            normalize_cover(t64.cover.as_deref().unwrap()).as_deref(),
            Some("https://i.scdn.co/image/ab67616d0000b273aaaaaaaaaaaaaaaaaaaaaa")
        );
        // Готовая ссылка i.scdn.co 300px — подменяется, остальные ссылки — как есть.
        assert_eq!(
            normalize_cover("https://i.scdn.co/image/ab67616d00001e02x").as_deref(),
            Some("https://i.scdn.co/image/ab67616d0000b273x")
        );
        assert_eq!(
            normalize_cover("https://i.scdn.co/image/ab67616d0000ffffx").as_deref(),
            Some("https://i.scdn.co/image/ab67616d0000ffffx")
        );
        assert_eq!(normalize_cover("не ссылка"), None);
        // Ключи-заглушки и чужие ключи id не дают.
        assert_eq!(
            spotify_track_id(&Track {
                key: "spotify:artist - title".into(),
                ..Default::default()
            }),
            None
        );
        assert_eq!(
            spotify_track_id(&Track {
                key: "vk:1_2".into(),
                ..Default::default()
            }),
            None
        );
        // …а страница трека в `source` — даёт.
        let with_src = Track {
            key: "spotify:не идентификатор".into(),
            source: Some("https://open.spotify.com/track/5XuU9htN358NTMCcqRvfDV?si=abc".into()),
            ..Default::default()
        };
        assert_eq!(spotify_track_id(&with_src), Some("5XuU9htN358NTMCcqRvfDV"));
    }

    /// Парсер `__NEXT_DATA__` страницы трека Spotify: родной `audioPreview.url`
    /// вытаскивается без сети (фикстура) и без точного знания пути в pageProps.
    #[test]
    fn spotify_next_data_preview_parse() {
        let html = "<html><head><script id=\"__NEXT_DATA__\" type=\"application/json\"> \
            {\"props\":{\"pageProps\":{\"state\":{\"data\":{\"entity\": \
            {\"uri\":\"spotify:track:7k6hhLbsJ7ysAzBnw9AZFt\",\"name\":\"Song\", \
            \"audioPreview\":{\"url\":\"https://p.scdn.co/mp3-preview/xyz\",\"format\":\"mp3\"}}}}}}} \
            </script></head><body></body></html>";
        assert_eq!(
            spotify_preview_from_html(html).as_deref(),
            Some("https://p.scdn.co/mp3-preview/xyz")
        );
        // Другой путь в pageProps (структура страницы менялась) — обход находит и его.
        let flat = "<script id=\"__NEXT_DATA__\">{\"props\":{\"pageProps\":{\"track\": \
            {\"audioPreview\":{\"url\":\"https://p.scdn.co/mp3-preview/abc\"}}}}}</script>";
        assert_eq!(
            spotify_preview_from_html(flat).as_deref(),
            Some("https://p.scdn.co/mp3-preview/abc")
        );
        // Нет данных плеера — None (ленивый шаг тихо уступает каскаду).
        assert_eq!(
            spotify_preview_from_html("<html><head></head></html>"),
            None
        );
        let broken = "<script id=\"__NEXT_DATA__\">{bitое json</script>";
        assert_eq!(spotify_preview_from_html(broken), None);
        // Нет audioPreview, но preview_url у трека уже есть — ленивый шаг не вызывается.
        let own = Track {
            key: "spotify:7k6hhLbsJ7ysAzBnw9AZFt".into(),
            preview_url: Some("https://p.scdn.co/mp3-preview/own".into()),
            ..Default::default()
        };
        assert_eq!(
            own_preview_url(&own).as_deref(),
            Some("https://p.scdn.co/mp3-preview/own")
        );
    }

    /// Строгий отсев непрошеных гостей: «Dracula (with JENNIE)» стоял в выдаче
    /// Deezer выше сольного «Dracula» Tame Impala, и его припев частично совпадал
    /// по отпечатку — фит скачивался вместо оригинала. Оба режима сверяются
    /// через `matches_with`: глобальный переключатель один на процесс, тесты
    /// идут параллельно — трогать его из теста значит устраивать гонку
    /// (`single_mix_versions_are_rejected_unless_asked` читает тот же режим).
    #[test]
    fn dracula_guest_variants() {
        let want = Track {
            artist: "Tame Impala".into(),
            title: "Dracula".into(),
            duration: Some(213.0),
            ..Default::default()
        };
        let m = |title: &str, artist: &str, dur: Option<f64>| {
            matches_with(false, &want, title, artist, dur)
        };
        let m_allowed = |title: &str, artist: &str, dur: Option<f64>| {
            matches_with(true, &want, title, artist, dur)
        };
        // Строгий режим (по умолчанию): сольный оригинал проходит, фиты — нет.
        assert!(m("Dracula", "Tame Impala", Some(213.0)));
        assert!(!m("Dracula (with JENNIE)", "Tame Impala", Some(213.0)));
        assert!(!m(
            "Dracula (with JENNIE) (Boys Noize Disko Version)",
            "Tame Impala",
            Some(213.0)
        ));
        assert!(!m("Dracula (feat. JENNIE)", "Tame Impala", Some(213.0)));
        assert!(!m("Dracula featuring JENNIE", "Tame Impala", Some(213.0)));
        // Но гость, который просили сами, разрешён — и по названию, и по артисту.
        let want_title = Track {
            artist: "Tame Impala".into(),
            title: "Dracula (with JENNIE)".into(),
            duration: Some(213.0),
            ..Default::default()
        };
        assert!(matches_with(
            false,
            &want_title,
            "Dracula (with JENNIE)",
            "Tame Impala",
            Some(213.0)
        ));
        let want_artist = Track {
            artist: "Tame Impala, JENNIE".into(),
            title: "Dracula".into(),
            duration: Some(213.0),
            ..Default::default()
        };
        assert!(matches_with(
            false,
            &want_artist,
            "Dracula (with JENNIE)",
            "Tame Impala",
            Some(213.0)
        ));
        // «with» без гостя не валит совпадение: у «Stuck with U» хвост «u» есть в запросе.
        let stuck = Track {
            artist: "Ariana Grande".into(),
            title: "Stuck with U".into(),
            ..Default::default()
        };
        assert!(matches_with(
            false,
            &stuck,
            "Stuck with U",
            "Ariana Grande",
            None
        ));
        // Разрешённый режим («фиты, ремиксы и каверы»): гости и ремиксы проходят.
        assert!(m_allowed(
            "Dracula (with JENNIE)",
            "Tame Impala",
            Some(213.0)
        ));
        assert!(m_allowed(
            "Dracula (with JENNIE) (Boys Noize Disko Version)",
            "Tame Impala",
            Some(213.0)
        ));
        assert!(m_allowed(
            "Dracula (Boys Noize Remix)",
            "Tame Impala",
            Some(213.0)
        ));
        // Но мусор (slowed и т.п.) строго отсекается даже в разрешённом режиме.
        assert!(!m_allowed(
            "Dracula (Slowed + Reverb)",
            "Tame Impala",
            Some(213.0)
        ));
        // Переключатель глобальный: дефолт — строгий режим (и то и другое —
        // однострочные store/load, без побочных эффектов для параллельных тестов,
        // которые успели увидеть только собственные значения через matches_with).
        set_variants_allowed(true);
        assert!(variants_allowed());
        set_variants_allowed(false);
        assert!(!variants_allowed());
    }

    /// Признак «варианта» в названии: гость или ремикс/микс/кавер.
    #[test]
    fn variant_title_marks() {
        assert!(is_variant_title("Dracula (with JENNIE)"));
        assert!(is_variant_title("Dracula (feat. JENNIE)"));
        assert!(is_variant_title("Song (Club Mix)"));
        assert!(is_variant_title("Song Remix"));
        assert!(is_variant_title("Stuck with U")); // «with U» — хвост есть, считаем вариантом
        assert!(!is_variant_title("Dracula"));
        assert!(!is_variant_title("Daft Punk")); // «ft» внутри слова — не маркер
        assert!(is_variant_title("Stay With Me")); // «with» с хвостом «me» — форма гостя,
                                                   // но в `matches` хвост сверяется с запросом, поэтому совпадение не валится
        assert!(!is_variant_title("Song (Ambient)"));
    }

    /// Регион трека по тексту: кириллица, CJK, латиница и ничья.
    #[test]
    fn track_region_by_script() {
        use TrackRegion::{Cjk, Cyrillic, Global};
        // Русский текст — кириллица.
        assert_eq!(detect_track_region("Увула", "Сёрф"), Cyrillic);
        // Японский текст у латинского артиста — CJK.
        assert_eq!(
            detect_track_region("Yoko Takahashi", "残酷な天使のテーゼ"),
            Cjk
        );
        // Латиница — глобальный каскад.
        assert_eq!(detect_track_region("Tame Impala", "Dracula"), Global);
        // Хангыль — тоже CJK.
        assert_eq!(detect_track_region("방탄소년단", "피 땀 눈물"), Cjk);
        // Ничья (по букве каждого алфавита) и пустота — Global: побеждает
        // только СТРОГО большее число букв.
        assert_eq!(detect_track_region("Я", "神"), Global);
        assert_eq!(detect_track_region("", ""), Global);
        // Пустой артист, только название.
        assert_eq!(detect_track_region("", "Свидание"), Cyrillic);
    }

    /// «Оригинал без цензуры»: очищенные и «радио»-версии отсекаются по
    /// названию, открытые (explicit/uncensored) — проходят. Оба режима
    /// сверяются через `matches_ex`, глобальные переключатели не трогаем.
    #[test]
    fn uncensored_filters_cleans_but_keeps_explicit() {
        let want = Track {
            artist: "Tame Impala".into(),
            title: "Dracula".into(),
            duration: Some(213.0),
            ..Default::default()
        };
        let m = |uncensored: bool, title: &str| {
            matches_ex(false, uncensored, &want, title, "Tame Impala", Some(213.0))
        };
        // Без поиска открытой версии всё проходит как раньше.
        assert!(m(false, "Dracula"));
        assert!(m(false, "Dracula (Radio Edit)"));
        // С поиском открытой: очищенные версии — мимо.
        assert!(!m(true, "Dracula (Clean Version)"));
        assert!(!m(true, "Dracula (censored)"));
        assert!(!m(true, "Dracula (Radio Edit)"));
        assert!(!m(true, "Dracula (Safe Version)"));
        // Оригинал и открытые пометки — проходят.
        assert!(m(true, "Dracula"));
        assert!(m(true, "Dracula (uncensored)"));
        assert!(m(true, "Dracula (Explicit)"));
        // «uncensored» содержит «censored» — не счесть открытую очищенной.
        assert!(m(true, "Dracula — без цензуры"));
        // Метка, которую просили сами (в названии запроса), не отклоняется.
        let radio = Track {
            artist: "Tame Impala".into(),
            title: "Dracula (Radio Edit)".into(),
            duration: Some(213.0),
            ..Default::default()
        };
        assert!(matches_ex(
            false,
            true,
            &radio,
            "Dracula (Radio Edit)",
            "Tame Impala",
            Some(213.0)
        ));
        // `matches_with` — это `matches_ex` с выключенным «без цензуры».
        assert!(matches_with(false, &want, "Dracula", "Tame Impala", Some(213.0)));
        assert!(matches_with(false, &want, "Dracula (Radio Edit)", "Tame Impala", Some(213.0)));
    }

    /// Дата загрузки против «оригинал без цензуры»: до 2026-05-01 — всё можно,
    /// после — только помеченные открытые версии; без даты — можно.
    #[test]
    fn uncensored_upload_date_gate() {
        // Даты нет — не отклоняем.
        assert!(uncensored_upload_ok("Dracula", None));
        assert!(uncensored_upload_ok("Dracula", Some("")));
        // Ранние релизы — открытая версия и так была в выдаче.
        assert!(uncensored_upload_ok("Dracula", Some("20260430")));
        assert!(uncensored_upload_ok("Dracula", Some("20251231")));
        // С 2026-05-01: без пометки — пропуск, с пометкой — берём.
        assert!(!uncensored_upload_ok("Dracula", Some("20260501")));
        assert!(!uncensored_upload_ok("Dracula", Some("20270101")));
        assert!(uncensored_upload_ok("Dracula (uncensored)", Some("20260501")));
        assert!(uncensored_upload_ok("Dracula — без цензуры", Some("20260501")));
    }

    #[test]
    fn vgdlist_sqlite_round_trip_and_dispatcher() {
        let db = Db::in_memory().unwrap();
        let now = 1_700_000_000;
        let tracks = json!([
            {"id":"1","artist":"A","title":"B"},
            {"id":"2","artist":"C","title":"D"}
        ]);
        let url = save_list_in(&db, "Плейлист", "VK", &tracks, None, now).unwrap();
        let id = url.strip_prefix("vgdlist:db:").unwrap();
        assert_eq!(id.len(), 32);
        assert!(id
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')));
        let l = read_list_url_at(&url, Some(&db), now).unwrap();
        assert_eq!(l.name, "Плейлист");
        assert_eq!(l.service, "VK");
        assert_eq!(l.tracks.len(), 2);
        assert!(is_small_music_at(&url, Some(&db), now));

        // Больше 20 треков — уже не «маленькая» очередь.
        let many_tracks: Vec<Value> = (0..21)
            .map(|i| json!({"id":i.to_string(),"title":format!("T{i}")}))
            .collect();
        let many = save_list_in(&db, "Много", "VK", &json!(many_tracks), None, now).unwrap();
        assert!(!is_small_music_at(&many, Some(&db), now));

        // Название одиночного списка берётся из того же диспетчера.
        let single = json!([{"id":"9","artist":"Исполнитель","title":"Песня"}]);
        let single_url = save_list_in(&db, "x", "VK", &single, None, now).unwrap();
        assert_eq!(
            list_title_at(&single_url, Some(&db), now).as_deref(),
            Some("Исполнитель — Песня")
        );
    }

    #[test]
    fn vgdlist_sqlite_payload_metadata_and_independent_ids() {
        let db = Db::in_memory().unwrap();
        let now = 1_700_000_000;
        let tracks = json!([
            {"id":"abc","artist":"Artist","title":"Song","album":"Album","duration":214,
             "year":2024,"track_number":3,"isrc":"USABC1234567",
             "preview_url":"https://p.scdn.co/mp3-preview/x",
             "cover":"https://sun9.userapi.com/c.jpg",
             "url":"https://example.com/stream"}
        ]);
        let diag = json!({"page":"x"});
        let url1 = save_list_in(&db, "Meta", "Spotify", &tracks, Some(&diag), now).unwrap();
        let url2 = save_list_in(&db, "Meta", "Spotify", &tracks, Some(&diag), now).unwrap();
        let id1 = url1.strip_prefix("vgdlist:db:").unwrap();
        let id2 = url2.strip_prefix("vgdlist:db:").unwrap();
        assert_ne!(id1, id2);
        // Общая production-сериализация: exact JSON body, включая diag.
        let expected = json!({
            "name":"Meta","service":"Spotify","tracks":tracks,"diag":diag
        });
        for id in [id1, id2] {
            let payload = db.load_track_list(id, now).unwrap().unwrap();
            assert_eq!(serde_json::from_str::<Value>(&payload).unwrap(), expected);
        }
        let l1 = read_list_url_at(&url1, Some(&db), now).unwrap();
        let l2 = read_list_url_at(&url2, Some(&db), now).unwrap();
        assert_eq!(l1.tracks.len(), 1);
        assert_eq!(l2.tracks[0].key, "spotify:abc");
        let t = &l1.tracks[0];
        assert_eq!(t.key, "spotify:abc");
        assert_eq!(t.album, "Album");
        assert_eq!(t.duration, Some(214.0));
        assert_eq!(t.year, Some(2024));
        assert_eq!(t.track_number, Some(3));
        assert_eq!(t.isrc.as_deref(), Some("USABC1234567"));
        assert_eq!(
            t.preview_url.as_deref(),
            Some("https://p.scdn.co/mp3-preview/x")
        );
        assert_eq!(t.cover.as_deref(), Some("https://sun9.userapi.com/c.jpg"));
        assert_eq!(t.source.as_deref(), Some("https://example.com/stream"));

        // Пустой title по-прежнему отбрасывается.
        let empty = json!([{"id":"1","title":""},{"id":"2","title":"ok"}]);
        let empty_url = save_list_in(&db, "x", "VK", &empty, None, now).unwrap();
        assert_eq!(
            read_list_url_at(&empty_url, Some(&db), now)
                .unwrap()
                .tracks
                .len(),
            1
        );
    }

    #[test]
    fn vgdlist_sqlite_legacy_file_and_ttl_sweep() {
        // Прежний JSON-файл читается через URL без базы.
        let path = std::env::temp_dir().join(format!(
            "vgd-test-legacy-{}-{:?}.json",
            std::process::id(),
            std::thread::current().id()
        ));
        let body = json!({"name":"old","service":"VK","tracks":[
            {"id":"1","artist":"A","title":"B"}
        ]});
        std::fs::write(&path, body.to_string()).unwrap();
        let url = format!("vgdlist:{}", path.display());
        assert_eq!(read_list_url_at(&url, None, 0).unwrap().tracks.len(), 1);
        assert!(is_small_music_at(&url, None, 0));
        assert_eq!(list_title_at(&url, None, 0).as_deref(), Some("A — B"));
        let _ = std::fs::remove_file(&path);

        // `db:`-префикс не отбирает legacy *.json: в базу идёт только валидный 32-hex ID.
        assert!(matches!(
            list_source("vgdlist:db:old.json"),
            Some(ListSource::File(_))
        ));
        assert!(matches!(
            list_source("vgdlist:db:/tmp/old.json"),
            Some(ListSource::File(_))
        ));
        assert!(matches!(
            list_source(&format!("vgdlist:db:{}", "a".repeat(32))),
            Some(ListSource::Db(_))
        ));

        // TTL: истёкшее чистится на чтении и сохранении, кроме точной ссылки из android_queue.
        let db = Db::in_memory().unwrap();
        let now = 1_700_000_000;
        let ttl = crate::db::TRACK_LIST_TTL_SECONDS;
        let old_id = "a".repeat(32);
        let pinned_id = "b".repeat(32);
        let fresh = db.save_track_list("{\"name\":\"fresh\"}", now).unwrap();
        // Валидный, но отсутствующий ID остаётся в DB-ветке и не читает файл.
        let missing = format!("vgdlist:db:{}", "d".repeat(32));
        assert!(matches!(list_source(&missing), Some(ListSource::Db(_))));
        assert!(read_list_url_at(&missing, Some(&db), now).is_err());
        {
            let conn = db.lock().unwrap();
            conn.execute(
                "INSERT INTO track_lists(id,payload_json,created_at) VALUES(?1,?2,?3)",
                rusqlite::params![old_id, "{\"name\":\"old\"}", now - ttl - 1],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO track_lists(id,payload_json,created_at) VALUES(?1,?2,?3)",
                rusqlite::params![pinned_id, "{\"name\":\"pinned\"}", now - ttl - 1],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO android_queue(position,url,payload_json) VALUES(0,?1,'{}')",
                rusqlite::params![format!("vgdlist:db:{pinned_id}")],
            )
            .unwrap();
        }
        assert_eq!(
            db.load_track_list(&pinned_id, now).unwrap().as_deref(),
            Some("{\"name\":\"pinned\"}")
        );
        assert_eq!(db.load_track_list(&old_id, now).unwrap(), None);
        assert!(db.load_track_list(&fresh, now).unwrap().is_some());
        {
            let conn = db.lock().unwrap();
            conn.execute("DELETE FROM android_queue", []).unwrap();
        }
        assert_eq!(db.load_track_list(&pinned_id, now).unwrap(), None);

        let stale_id = "c".repeat(32);
        {
            let conn = db.lock().unwrap();
            conn.execute(
                "INSERT INTO track_lists(id,payload_json,created_at) VALUES(?1,?2,?3)",
                rusqlite::params![stale_id, "{}", now - ttl - 1],
            )
            .unwrap();
        }
        let _ = save_list_in(&db, "fresh2", "VK", &json!([]), None, now).unwrap();
        // Проверяем именно sweep при save: без повторного load.
        let stale_count: i64 = db
            .lock()
            .unwrap()
            .query_row(
                "SELECT COUNT(*) FROM track_lists WHERE id=?1",
                [&stale_id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(stale_count, 0);
    }
}

#[cfg(test)]
mod live_spotify {
    /// `cargo test -p vgd-core --lib live_spotify -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn track_page() {
        let r = super::req("https://open.spotify.com/embed/track/3EaJDYHA0KnX88JvDhL9oa").send();
        match &r {
            Ok(x) => println!("status {} len {}", x.status, x.body.len()),
            Err(e) => println!("err {e}"),
        }
        assert_eq!(
            super::spotify_oembed_title("3EaJDYHA0KnX88JvDhL9oa").as_deref(),
            Some("Dark Red")
        );
        let l = super::spotify_embed("track", "3EaJDYHA0KnX88JvDhL9oa");
        println!("{:?}", l.as_ref().map(|l| (&l.name, l.tracks.len())));
        assert!(l.is_ok());
    }
}

#[cfg(test)]
mod search_live {
    /// `cargo test -p vgd-core search_live -- --ignored --nocapture` — поиск трека по названию (нужна сеть).
    #[test]
    #[ignore]
    fn find() {
        for q in [
            "Rick Ashley - Never Gonna Give You Up",
            "Кино Группа крови",
            "daft punk get lucky",
        ] {
            let l = super::search_track(q, &|m| println!("{m}"));
            println!(
                "  → {} | альбом {} | {:?}",
                l.tracks[0].display(),
                l.tracks[0].album,
                l.tracks[0].duration
            );
        }
    }
}

#[cfg(test)]
mod sites_tests {
    use super::*;

    #[test]
    fn routes_and_parsing() {
        for u in [
            "https://tidal.com/browse/track/255207223",
            "https://listen.tidal.com/album/255207222",
            "https://music.mts.ru/track/123456",
            "https://splice.com/sounds/packs/splice/kshmr-vol-1/samples",
            "https://music.amazon.com/tracks/B00BWPRX50",
            "https://www.qobuz.com/us-en/album/x/123",
            "https://zvuk.com/track/3925452",
            "https://downloads.khinsider.com/game-soundtracks/album/alfheim-2021",
            "https://downloads.khinsider.com/game-soundtracks/album/alfheim-2021/01.%20Jdun.mp3",
            "https://archive.org/details/lp_journey-thru-an-electric-tube_mike-mainieri",
        ] {
            assert!(is_music_url(u), "{u}");
        }
        // Чужой домен и форум KHInsider — не музыка (страницы раздач archive.org
        // проверяет resolver: у не-аудио раздач он скажет, что FLAC там нет).
        assert!(!is_music_url(
            "https://downloads.khinsider.com/forums/index.php"
        ));
        assert_eq!(iso_duration("PT3M22S"), Some(202.0));
        assert_eq!(iso_duration("PT1H0M5S"), Some(3605.0));
        assert!(splice_key("Cmin") && splice_key("F#maj") && splice_key("Am") && splice_key("Bb"));
        assert!(!splice_key("Bass") && !splice_key("C") && !splice_key("Kick"));
        let m = splice("https://splice.com/sounds/sample/0123abcd/KSHMR_Lead_Loop_128_Cmin");
        assert!(
            m.contains("128 BPM") && m.contains("Cmin") && m.contains("приложении Splice"),
            "{m}"
        );
        let e = other_music("Amazon Music").unwrap_err();
        assert!(e.contains("исполнитель — название"), "{e}");
    }

    #[test]
    fn khinsider_album_from_page() {
        // Реалистичный фрагмент страницы альбома — тот же, что в тестах khinsider_dl.
        let html = r#"<div id="pageContent">
<h2>Álfheim (2021)</h2>
<table><tr><td><div class="albumImage">
<a href="https://vgmsite.com/soundtracks/alfheim-2021/folder.jpg" target="_blank"><img src="https://vgmsite.com/soundtracks/alfheim-2021/thumbs/folder.jpg"></a>
</div></td></tr></table>
<table id="songlist">
<tr id="songlist_header"><th></th><th><b>#</b></th><th><b>Song Name</b></th><th><b>MP3</b></th><th><b>FLAC</b></th><th></th><th></th></tr>
<tr><td class="clickable-row"><a href="https://downloads.khinsider.com/game-soundtracks/album/alfheim-2021/01.%20Jdun.mp3">Jdun</a></td>
<td class="clickable-row" align="right"><a href="https://downloads.khinsider.com/game-soundtracks/album/alfheim-2021/01.%20Jdun.mp3">2:54</a></td></tr>
<tr><td class="clickable-row"><a href="https://downloads.khinsider.com/game-soundtracks/album/alfheim-2021/02.%20Baka%20Weeb%20Pantsu.mp3">Baka Weeb Pantsu</a></td>
<td class="clickable-row" align="right"><a href="https://downloads.khinsider.com/game-soundtracks/album/alfheim-2021/02.%20Baka%20Weeb%20Pantsu.mp3">1:33</a></td></tr>
</table></div>"#;
        let l = khinsider_album_list("alfheim-2021", html).unwrap();
        assert_eq!(l.service, "KHInsider");
        assert_eq!(l.name, "Álfheim (2021)");
        assert!(!l.single);
        assert_eq!(l.tracks.len(), 2);
        let t = &l.tracks[0];
        assert_eq!(t.title, "Jdun");
        assert_eq!(t.album, "Álfheim (2021)");
        assert_eq!(t.duration, Some(174.0));
        assert_eq!(
            t.cover.as_deref(),
            Some("https://vgmsite.com/soundtracks/alfheim-2021/folder.jpg")
        );
        assert_eq!(t.key, "khinsider:alfheim-2021:01.%20Jdun.mp3");
        // Номера треков не дублируются в названии.
        let legacy = html
            .replace(">Jdun<", ">001 - Jdun<")
            .replace(">Baka Weeb Pantsu<", ">02. Baka Weeb Pantsu<");
        let l = khinsider_album_list("alfheim-2021", &legacy).unwrap();
        assert_eq!(l.tracks[0].title, "Jdun");
        assert_eq!(l.tracks[1].title, "Baka Weeb Pantsu");
        // Альбом без треков — ошибка, а не пустой список.
        assert!(khinsider_album_list(
            "x",
            "<div><h2>Пусто</h2><table id=\"songlist\"></table></div>"
        )
        .is_err());
    }

    #[test]
    fn khinsider_track_from_page() {
        let html = r#"<div id="pageContent">
<p align="left">
    Album name: <b>Álfheim (2021)</b><br>
    Song name: <b>Jdun</b></p>
<p><a href="https://lambda.vgmtreasurechest.com/soundtracks/alfheim-2021/uqwlqubw/01.%20Jdun.mp3"><span class="songDownloadLink">Click here to download as MP3</span></a></p>
<p><a href="https://lambda.vgmtreasurechest.com/soundtracks/alfheim-2021/uqwlqubw/01.%20Jdun.flac"><span class="songDownloadLink">Click here to download as FLAC</span></a></p>
</div>"#;
        let l = khinsider_track_list("alfheim-2021", "01.%20Jdun.mp3", html).unwrap();
        assert!(l.single);
        assert_eq!(l.tracks.len(), 1);
        let t = &l.tracks[0];
        assert_eq!(t.title, "Jdun");
        assert_eq!(t.album, "Álfheim (2021)");
        assert_eq!(t.key, "khinsider:alfheim-2021:01.%20Jdun.mp3");
        // Прямая ссылка на звук не кладётся в source — файл качает khinsider_dl.
        assert_eq!(t.source, None);
        // Без «Song name» на странице название берётся из слага.
        let no_name = html.replace("Song name: <b>Jdun</b>", "");
        let l = khinsider_track_list("alfheim-2021", "01.%20Jdun.mp3", &no_name).unwrap();
        assert_eq!(l.tracks[0].title, "01. Jdun.mp3");
    }

    /// `cargo test -p vgd-core sites_live -- --ignored --nocapture` (нужна сеть)
    #[test]
    #[ignore]
    fn sites_live() {
        let log = |m: String| println!("{m}");
        for u in [
            "https://tidal.com/browse/track/255207223",
            "https://tidal.com/album/midnights/255207222",
            "https://tidal.com/browse/playlist/36ea71a8-445e-41a4-82ab-6628c581535d",
            "https://downloads.khinsider.com/game-soundtracks/album/alfheim-2021",
            "https://downloads.khinsider.com/game-soundtracks/album/alfheim-2021/01.%20Jdun.mp3",
            "https://archive.org/details/lp_journey-thru-an-electric-tube_mike-mainieri",
        ] {
            match resolve(u, &Settings::default(), &log).unwrap() {
                Ok(l) => println!(
                    "{u}\n  → {} · {} · треков {} · первый {:?} {:?} {:?}",
                    l.name,
                    l.service,
                    l.tracks.len(),
                    l.tracks[0].display(),
                    l.tracks[0].isrc,
                    l.tracks[0].duration
                ),
                Err(e) => println!("{u}\n  ✗ {e}"),
            }
        }
        println!(
            "{}",
            splice("https://splice.com/sounds/packs/splice/kshmr-vol-1/samples")
        );
    }

}
