//! Bandcamp (bandcamp.com): треки и альбомы. Бесплатные ($0) и купленные релизы отдают
//! настоящий FLAC прямо со страницы скачивания; у остальных звук ищут обычные источники.
//! Подключён к резолверу ссылок (music.rs) и к прямому пути треков (downloader/music_dl.rs).
//!
//! Как это работает:
//! 1. Страница трека или альбома — атрибут `data-tralbum` (HTML-экранированный JSON):
//!    исполнитель, название, `trackinfo[]` (название, длительность, относительная ссылка
//!    страницы трека) и `art_id` (обложка на `f4.bcbits.com`). Резерв — блок
//!    `application/ld+json` (исполнитель, название, альбом трека) и меты og:*.
//! 2. Страница скачивания (`freeDownloadPage` для $0 или ссылка redownload у купленных,
//!    `https://bandcamp.com/download?…`) — атрибут `data-blob` с тем же экранированием:
//!    `digital_items[0].downloads` — форматы с ссылками на файлы; FLAC, иначе первый
//!    lossless-формат (ALAC/WAV/AIFF). Трек — одиночный файл, альбом — ZIP.
//! 3. Вход — кука `identity` (файл `accounts/bandcamp.txt`), она же открывает скачивание
//!    купленных релизов; бесплатным ($0) она не нужна.

use serde_json::Value;
use std::path::Path;

use crate::music::{MusicList, Track};
use crate::settings::Settings;

/// Домен Bandcamp: страницы треков, альбомов и скачивания.
pub const HOST: &str = "bandcamp.com";
/// Хост обложек Bandcamp.
const COVER_HOST: &str = "f4.bcbits.com";
/// Заголовок как у браузера.
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0 Safari/537.36";

// ---------- ссылки ----------

/// Обложка релиза по art_id из tralbum (большой квадрат `_10`).
pub fn art_cover(art_id: u64) -> String {
    format!("https://{COVER_HOST}/img/a{art_id}_10.jpg")
}

/// Относительная ссылка трека → абсолютная (`/track/x` → `https://{host}/track/x`).
/// Хост берётся из страницы релиза (у tralbum он уже есть в поле `url`);
/// без хоста ссылка не дополняется (пустая строка — резерв страницы релиза).
pub fn absolute_url(base: &str, link: &str) -> String {
    let link = link.trim();
    if link.is_empty() {
        return String::new();
    }
    if link.starts_with("http://") || link.starts_with("https://") {
        return link.to_string();
    }
    let host = base
        .split("://")
        .nth(1)
        .and_then(|r| r.split(['/', '?', '#']).next())
        .unwrap_or("");
    if host.is_empty() {
        return String::new();
    }
    match link.strip_prefix('/') {
        Some(path) => format!("https://{host}/{path}"),
        _ => format!("https://{host}/{link}"),
    }
}

// ---------- HTML: маленькие помощники ----------

/// Значение атрибута `имя="значение"` (значение читается до первой кавычки:
/// внутри атрибута HTML-экранирование, сырых кавычек нет).
fn attr<'a>(html: &'a str, name: &str) -> Option<&'a str> {
    let intro = format!("{name}=\"");
    let i = html.find(&intro)? + intro.len();
    let rest = &html[i..];
    Some(&rest[..rest.find('"')?])
}

/// Разэкранирование HTML-атрибута (`&quot;` → `"`, `&amp;` — последним, чтобы не
/// разэкранировать то, что пользователь написал сам).
pub fn attr_unescape(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// JSON из HTML-экранированного атрибута (`data-tralbum`, `data-blob`).
fn json_attr(html: &str, name: &str) -> Option<Value> {
    serde_json::from_str(&attr_unescape(attr(html, name)?)).ok()
}

/// Первый блок `<script type="application/ld+json">` (резерв для названий).
fn ld_json(html: &str) -> Option<Value> {
    let mut rest = html;
    while let Some(i) = rest.find("application/ld+json") {
        let after = &rest[i..];
        let a = after.find('>')? + 1;
        let b = after[a..].find("</script>")? + a;
        if let Ok(v) = serde_json::from_str::<Value>(after[a..b].trim()) {
            if !v.is_null() {
                return Some(v);
            }
        }
        rest = &after[b..];
    }
    None
}

/// content мета-тега (`og:image`, `og:title`…).
fn meta_content(html: &str, prop: &str) -> Option<String> {
    let i = html.find(&format!("property=\"{prop}\""))?;
    let tag_start = html[..i].rfind('<')?;
    let tag = &html[tag_start..tag_start + html[tag_start..].find('>')?];
    let c = tag.find("content=\"")? + 9;
    Some(attr_unescape(&tag[c..c + tag[c..].find('"')?]))
}

/// «1:23» и «1:02:03» → секунды (в trackinfo длительность бывает и строкой).
pub fn parse_mmss(s: &str) -> Option<f64> {
    let s = s.trim();
    if !s
        .chars()
        .all(|c| c.is_ascii_digit() || c == ':' || c == '.')
        || !s.contains(':')
    {
        return None;
    }
    let mut total = 0.0;
    for p in s.split(':') {
        let n: f64 = p.parse().ok()?;
        total = total * 60.0 + n;
    }
    Some(total)
}

// ---------- tralbum: страница трека или альбома ----------

/// Трек внутри релиза: название, длительность (сек) и абсолютная ссылка на его страницу.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TralbumTrack {
    pub title: String,
    pub duration: Option<f64>,
    /// страница трека — она же прямой источник звука (yt-dlp) и ссылка для скачивания
    pub url: String,
}

/// Сведения о релизе со страницы Bandcamp.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tralbum {
    pub artist: String,
    /// название релиза: у трека — его название, у альбома — название альбома
    pub title: String,
    /// название альбома у отдельного трека (из JSON-LD, `inAlbum`)
    pub album: Option<String>,
    /// обложка: `art_id` → f4.bcbits.com, иначе `og:image`
    pub cover: Option<String>,
    /// это страница альбома (item_type = album)
    pub album_page: bool,
    /// страница бесплатного скачивания ($0): у платных релизов её нет
    pub free_download_page: Option<String>,
    /// страница скачивания: freeDownloadPage или ссылка redownload купленного релиза
    pub download_page: Option<String>,
    /// релиз куплен (is_purchased или ссылка redownload)
    pub purchased: bool,
    pub tracks: Vec<TralbumTrack>,
}

impl Tralbum {
    /// FLAC доступен: есть страница скачивания (у $0 или купленного релиза).
    pub fn downloadable(&self) -> bool {
        self.download_page.is_some()
    }
}

/// Разобрать страницу релиза Bandcamp (трека или альбома) без сети.
/// Основные данные — в атрибуте `data-tralbum`; если его нет — минимум для названий
/// из `application/ld+json` и мет og:*.
pub fn parse_tralbum(html: &str) -> Option<Tralbum> {
    let ld = ld_json(html);
    let mut t = match json_attr(html, "data-tralbum") {
        Some(v) => tralbum_from_json(&v, html),
        None => Tralbum::default(),
    };
    // Фоллбэк и дополнение: JSON-LD даёт автора, название и альбом отдельного трека.
    if let Some(ld) = &ld {
        let name = ld["name"].as_str().unwrap_or("").to_string();
        let artist = artist_of(ld);
        if t.title.is_empty() {
            t.title = name;
        }
        if t.artist.is_empty() {
            t.artist = artist;
        }
        if !t.album_page {
            // У трека альбом — из inAlbum (в data-tralbum его нет).
            t.album = t
                .album
                .filter(|a| !a.is_empty())
                .or_else(|| ld["inAlbum"]["name"].as_str().map(String::from))
                .filter(|a| !a.is_empty());
        }
        if t.cover.is_none() {
            t.cover = art_of(ld).map(String::from);
        }
    }
    // Совсем без данных — по og:title «Название, by Исполнитель».
    if t.title.is_empty() && t.artist.is_empty() {
        if let Some(raw) = meta_content(html, "og:title") {
            let raw = attr_unescape(&raw);
            if let Some((title, artist)) = raw.split_once(", by ") {
                t.title = title.trim().to_string();
                t.artist = artist.trim().to_string();
            }
        }
    }
    if t.cover.is_none() {
        t.cover = meta_content(html, "og:image").filter(|c| c.starts_with("http"));
    }
    // Обложка og:image маленькая (_5) — art_id даёт большую (_10), её и предпочитаем.
    let ok = !t.title.is_empty() || !t.artist.is_empty() || !t.tracks.is_empty();
    ok.then_some(t)
}

/// Исполнитель из JSON-LD: `byArtist` бывает объектом и списком.
fn artist_of(ld: &Value) -> String {
    ld["byArtist"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|a| ld_str(a, "name"))
        .chain(std::iter::once(ld_str(&ld["byArtist"], "name")))
        .filter(|n| !n.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}

/// Строка JSON без пустых значений.
fn ld_str(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or("").to_string()
}

/// Обложка из JSON-LD (additionalProperty → art_id).
fn art_of(ld: &Value) -> Option<String> {
    ld["additionalProperty"]
        .as_array()?
        .iter()
        .find(|p| ld_str(p, "name") == "art_id")
        .and_then(|p| p["value"].as_u64())
        .map(art_cover)
}

/// Tralbum из JSON атрибута data-tralbum; `html` нужен для резервов (og:image, redownload).
fn tralbum_from_json(v: &Value, html: &str) -> Tralbum {
    let artist = ld_str(v, "artist");
    let title = ld_str(&v["current"], "title");
    let item_type = ld_str(v, "item_type");
    let album_page = item_type == "album" || item_type == "a" || {
        // item_type бывает пуст — альбом виден по нескольким трекам.
        v["trackinfo"].as_array().is_some_and(|a| a.len() > 1)
    };
    let free_download_page = ld_str(v, "freeDownloadPage");
    let free_download_page = (!free_download_page.is_empty()).then_some(free_download_page);
    let purchased = v["is_purchased"].as_bool() == Some(true) || html.contains("from=redownload");
    // Ссылка redownload (купленное) — резерв, когда freeDownloadPage нет.
    let download_page = free_download_page.clone().or_else(|| download_link(html));
    let base = ld_str(v, "url");
    let tracks = v["trackinfo"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|tr| {
            let title = ld_str(tr, "title");
            let link = ld_str(tr, "title_link");
            if title.is_empty() && link.is_empty() {
                return None;
            }
            // Длительность — число секунд; иногда строка «1:23».
            let duration = tr["duration"].as_f64().or_else(|| {
                tr["duration"]
                    .as_str()
                    .and_then(|d| d.parse::<f64>().ok().filter(|x| *x > 0.0))
                    .or_else(|| tr["duration"].as_str().and_then(parse_mmss))
            });
            Some(TralbumTrack {
                title,
                duration,
                url: absolute_url(&base, &link),
            })
        })
        .collect();
    Tralbum {
        artist,
        title,
        album: None,
        cover: v["art_id"].as_u64().map(art_cover),
        album_page,
        free_download_page,
        download_page,
        purchased,
        tracks,
    }
}

/// Первая ссылка на страницу скачивания в HTML (у купленных релизов — redownload).
fn download_link(html: &str) -> Option<String> {
    let mut rest = html;
    while let Some(p) = rest.find("bandcamp.com/download?") {
        let at = &rest[p..];
        let end = at.find('"')?;
        let link = attr_unescape(&at[..end]);
        if link.starts_with("bandcamp.com/download?") {
            return Some(format!("https://{link}"));
        }
        rest = &at[end..];
    }
    None
}

// ---------- HTTP ----------

/// Запрос с браузерным User-Agent и повторами при сбоях.
fn req(url: &str) -> crate::http::Request {
    crate::http::get(url).ua(UA).timeout(40).retries(2)
}

/// Заголовок Cookie из Netscape-файла аккаунта: `name=value; …`. Комментарии (`#`)
/// пропускаются, кроме строк `#HttpOnly_` — это настоящие куки.
pub fn cookie_header(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let mut out = Vec::new();
    for l in text.lines() {
        let line = l.trim_start_matches("#HttpOnly_");
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() >= 7 && !f[5].is_empty() && !f[6].is_empty() {
            out.push(format!("{}={}", f[5], f[6]));
        }
    }
    (!out.is_empty()).then(|| out.join("; "))
}

/// Запрос с куками входа Bandcamp, если пользователь вошёл (кука identity и прочие);
/// вход есть, а кук прочитать не удалось — предупреждение в журнал.
fn with_cookies(r: crate::http::Request, log: &dyn Fn(String)) -> crate::http::Request {
    match crate::accounts::cookies_file("bandcamp").and_then(|f| cookie_header(&f)) {
        Some(c) => r.header("Cookie", &c),
        None => {
            if crate::accounts::logged_in("bandcamp") {
                log("Bandcamp: в файле аккаунта нет кук — запрашиваю без входа.".into());
            }
            r
        }
    }
}

/// HTML страницы Bandcamp; со входом — куки аккаунта.
fn fetch(url: &str, log: &dyn Fn(String)) -> Result<String, String> {
    let resp = with_cookies(req(url), log).send()?;
    if resp.status == 404 {
        return Err("Bandcamp: страница не найдена (релиз удалён или ссылка неверная)".into());
    }
    Ok(resp.text())
}

// ---------- резолвер списков (music.rs) ----------

/// Список треков по ссылке Bandcamp (трек, альбом или страница скачивания).
/// Страница скачивания сама треков не содержит — список берём со страницы релиза
/// (`page_url` внутри data-blob).
pub fn resolve_list(url: &str, _s: &Settings, log: &dyn Fn(String)) -> Result<MusicList, String> {
    let u = url.to_ascii_lowercase();
    let page = if u.contains("bandcamp.com/download") {
        let html = fetch(url, log)?;
        let v = json_attr(&html, "data-blob")
            .ok_or("Bandcamp: страница скачивания не отдала данных (ссылка устарела)")?;
        let item = v["digital_items"]
            .as_array()
            .and_then(|a| a.first())
            .ok_or("Bandcamp: на странице скачивания нет релиза")?;
        let target = item["page_url"]
            .as_str()
            .filter(|p| p.starts_with("http"))
            .ok_or("Bandcamp: на странице скачивания нет ссылки на релиз")?
            .to_string();
        log(format!(
            "Bandcamp: список треков беру со страницы релиза {target}"
        ));
        target
    } else {
        url.to_string()
    };
    let t = fetch_tralbum(&page, log)?;
    list_from(&page, &t)
}

/// Загрузить страницу релиза и разобрать tralbum.
pub fn fetch_tralbum(url: &str, log: &dyn Fn(String)) -> Result<Tralbum, String> {
    let html = fetch(url, log)?;
    parse_tralbum(&html).ok_or_else(|| {
        "Bandcamp: страница не похожа на трек или альбом (удалён, закрыт или не тот адрес)".into()
    })
}

/// MusicList из разобранного tralbum: альбом — все треки, трек — один.
fn list_from(page: &str, t: &Tralbum) -> Result<MusicList, String> {
    if t.tracks.is_empty() {
        return Err(format!(
            "Bandcamp: на странице «{}» нет треков (релиз удалён или закрыт)",
            if t.title.is_empty() { page } else { &t.title }
        ));
    }
    // Альбом (или треков несколько): каждый трек — по своей странице, с общим альбомом и обложкой.
    if t.album_page || t.tracks.len() > 1 {
        let tracks = t
            .tracks
            .iter()
            .map(|tt| Track {
                artist: t.artist.clone(),
                title: tt.title.clone(),
                album: t.title.clone(),
                duration: tt.duration,
                cover: t.cover.clone(),
                source: Some(if tt.url.is_empty() {
                    page.to_string()
                } else {
                    tt.url.clone()
                }),
                key: format!(
                    "bandcamp:{}",
                    if tt.url.is_empty() { page } else { &tt.url }
                ),
                ..Default::default()
            })
            .collect();
        let name = if t.artist.is_empty() {
            t.title.clone()
        } else {
            format!("{} — {}", t.artist, t.title)
        };
        let note = if t.free_download_page.is_none() && !crate::accounts::logged_in("bandcamp") {
            Some("Bandcamp отдаёт FLAC только бесплатным ($0) релизам и после входа; у этого альбома звук будет искаться в обычных источниках.".into())
        } else {
            None
        };
        return Ok(MusicList {
            name,
            service: "Bandcamp".into(),
            tracks,
            note,
            by_album: false,
            single: false,
        });
    }
    // Один трек.
    let tt = &t.tracks[0];
    let track_url = if tt.url.is_empty() {
        page.to_string()
    } else {
        tt.url.clone()
    };
    let track = Track {
        artist: t.artist.clone(),
        title: if tt.title.is_empty() {
            t.title.clone()
        } else {
            tt.title.clone()
        },
        album: t.album.clone().unwrap_or_default(),
        duration: tt.duration,
        cover: t.cover.clone(),
        source: Some(track_url.clone()),
        key: format!("bandcamp:{track_url}"),
        ..Default::default()
    };
    let note = if t.downloadable() {
        None
    } else if !crate::accounts::logged_in("bandcamp") {
        Some("Bandcamp отдаёт FLAC только бесплатным ($0) релизам и после входа; звук будет искаться в обычных источниках.".into())
    } else {
        None
    };
    Ok(MusicList {
        name: track.display(),
        service: "Bandcamp".into(),
        tracks: vec![track],
        note,
        by_album: false,
        single: true,
    })
}

// ---------- прямое скачивание ----------

/// Ссылка на файл из страницы скачивания (атрибут data-blob): FLAC, а если FLAC
/// недоступен — первый lossless-формат (ALAC → WAV → AIFF).
pub fn parse_download_url(html: &str) -> Option<String> {
    let v = json_attr(html, "data-blob")?;
    let item = v["digital_items"].as_array()?.first()?;
    for key in ["flac", "alac", "wav", "aiff-lossless"] {
        let Some(u) = item["downloads"][key]["url"].as_str() else {
            continue;
        };
        if u.starts_with("https://") && u.contains("/download/") {
            return Some(u.to_string());
        }
    }
    None
}

/// Расширение файла по формату в ссылке скачивания (`enc=alac` → m4a и т. п.).
fn ext_of(url: &str) -> &'static str {
    let u = url.to_ascii_lowercase();
    if u.contains("enc=alac") {
        "m4a"
    } else if u.contains("enc=wav") {
        "wav"
    } else if u.contains("enc=aiff") {
        "aiff"
    } else {
        "flac"
    }
}

/// Название формата для журнала.
fn format_name(ext: &str) -> &'static str {
    match ext {
        "m4a" => "ALAC",
        "wav" => "WAV",
        "aiff" => "AIFF",
        _ => "FLAC",
    }
}

/// Счётчик для имён временных файлов (наносы времени).
fn stamp() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

/// Скачать FLAC релиза Bandcamp: страница скачивания → data-blob → ссылка на файл
/// (FLAC, иначе первый lossless-формат). Одиночный файл возвращается сразу,
/// ZIP альбома распаковывается во временную папку (`.bandcamp_tmp` рядом с `dir`).
/// Из нескольких файлов архива берётся тот, что совпадает с `pick_title`
/// (название трека), иначе первый. Путь возвращается во временной папке —
/// загрузчик музыки переносит файл в место назначения.
pub fn download_flac(
    t: &Tralbum,
    dir: &Path,
    pick_title: Option<&str>,
    log: &dyn Fn(String),
) -> Result<std::path::PathBuf, String> {
    let Some(page) = &t.download_page else {
        return Err("Bandcamp: у релиза нет страницы скачивания (не $0 и не куплен)".into());
    };
    let html = fetch(page, log)?;
    let file_url = parse_download_url(&html)
        .ok_or("Bandcamp: на странице скачивания нет lossless-формата (только mp3)")?;
    let ext = ext_of(&file_url);
    let zip = file_url.contains("/download/album");
    let tmp = dir.join(".bandcamp_tmp");
    std::fs::create_dir_all(&tmp).map_err(|e| format!("Bandcamp: не создать папку: {e}"))?;
    let dst = tmp.join(format!("bandcamp-{}.{}", stamp(), ext));
    log(format!(
        "Bandcamp: качаю {} с {}{}",
        format_name(ext),
        crate::http::host(&file_url),
        if zip { " (ZIP альбома)" } else { "" }
    ));
    let status = with_cookies(
        crate::http::get(&file_url).ua(UA).timeout(1800).retries(2),
        log,
    )
    .download(&dst)?;
    if status != 200 {
        let _ = std::fs::remove_file(&dst);
        return Err(format!("Bandcamp: файл отдал код {status}"));
    }
    if zip {
        let got = unzip_flacs(&dst, &tmp, pick_title)?;
        let _ = std::fs::remove_file(&dst);
        Ok(got)
    } else {
        check_magic(&dst, ext)?;
        Ok(dst)
    }
}

/// Ведущий номер в имени файла («01 - Название» → «Название»): номер уже в имени,
/// при сверке с названием трека он мешает.
fn strip_number(stem: &str) -> &str {
    let t = stem.trim();
    let Some(i) = t.find(|c: char| !c.is_ascii_digit()) else {
        return t;
    };
    if i == 0 || i > 4 {
        return t;
    }
    let sep = t[i..].trim_start_matches([' ', '-', '.', '_']);
    if sep.is_empty() {
        t
    } else {
        sep
    }
}

/// Распаковать .flac из ZIP-архива Bandcamp в `dir` и вернуть путь к нужному файлу:
/// по названию трека (`pick_title`, без номера и расширения), иначе первый.
/// Запись архива выходит только именем файла — пути внутри ZIP не применяются.
pub fn unzip_flacs(
    zip_path: &Path,
    dir: &Path,
    pick_title: Option<&str>,
) -> Result<std::path::PathBuf, String> {
    let f =
        std::fs::File::open(zip_path).map_err(|e| format!("Bandcamp: не открыть архив: {e}"))?;
    let mut a = zip::ZipArchive::new(f).map_err(|e| format!("Bandcamp: архив не читается: {e}"))?;
    let mut flacs: Vec<(String, usize)> = Vec::new();
    for i in 0..a.len() {
        let Ok(entry) = a.by_index(i) else {
            continue;
        };
        if entry.name().to_ascii_lowercase().ends_with(".flac") {
            flacs.push((entry.name().to_string(), i));
        }
    }
    if flacs.is_empty() {
        return Err("Bandcamp: в архиве нет FLAC-файлов".into());
    }
    let mut choice = &flacs[0];
    if let Some(want) = pick_title
        .map(crate::music::normalize)
        .filter(|w| !w.is_empty())
    {
        if let Some(found) = flacs.iter().find(|(name, _)| {
            let stem = name.rsplit('/').next().unwrap_or(name);
            // «01 - Название.flac» → «Название»: номер уже в имени файла.
            let stem = strip_number(stem.trim_end_matches(".flac"));
            crate::music::normalize(stem) == want
        }) {
            choice = found;
        }
    }
    let mut entry = a
        .by_index(choice.1)
        .map_err(|e| format!("Bandcamp: архив не читается: {e}"))?;
    let name = entry
        .enclosed_name()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .ok_or("Bandcamp: странное имя файла в архиве")?;
    let dst = dir.join(crate::sort::safe_name(&name, 150));
    let mut w = std::fs::File::create(&dst)
        .map_err(|e| format!("Bandcamp: не записать {}: {e}", dst.display()))?;
    std::io::copy(&mut entry, &mut w)
        .map_err(|e| format!("Bandcamp: не распаковать архив: {e}"))?;
    Ok(dst)
}

/// Файл не мусор: по формату, который запрашивали (FLAC / RIFF / FORM / ftyp у ALAC).
fn check_magic(path: &Path, ext: &str) -> Result<(), String> {
    let mut head = [0u8; 12];
    let n = std::fs::File::open(path)
        .and_then(|mut f| std::io::Read::read(&mut f, &mut head))
        .unwrap_or(0);
    let ok = match ext {
        "flac" => n >= 4 && &head[..4] == b"fLaC",
        "wav" => n >= 4 && &head[..4] == b"RIFF",
        "aiff" => n >= 4 && &head[..4] == b"FORM",
        _ => n >= 8 && &head[4..8] == b"ftyp", // m4a (ALAC)
    };
    if ok {
        Ok(())
    } else {
        let _ = std::fs::remove_file(path);
        Err(format!("Bandcamp: файл не похож на {ext}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Страница трека с data-tralbum (по образцу реальной страницы Bandcamp:
    /// HTML-экранированный JSON, внутри ссылки с &amp;).
    const TRACK_HTML: &str = r#"<html><head>
<title>Jolenta Clears The Table, by Doctor Turtle</title>
<meta property="og:title" content="Jolenta Clears The Table, by Doctor Turtle">
<meta property="og:image" content="https://f4.bcbits.com/img/a3130122900_5.jpg">
<script type="application/ld+json">
{"@type":"MusicRecording","name":"Jolenta Clears The Table","duration":"P00H05M51S","byArtist":{"@type":"MusicGroup","name":"Doctor Turtle"},"inAlbum":{"@type":"MusicAlbum","name":"Free Turtle Archive: Royalty Free Guitar Music"},"additionalProperty":[{"@type":"PropertyValue","name":"art_id","value":3130122900}]}
</script>
</head><body>
<script type="text/javascript" data-tralbum="{&quot;artist&quot;:&quot;Doctor Turtle&quot;,&quot;current&quot;:{&quot;title&quot;:&quot;Jolenta Clears The Table&quot;},&quot;art_id&quot;:3130122900,&quot;item_type&quot;:&quot;track&quot;,&quot;url&quot;:&quot;https://doctorturtle.bandcamp.com/track/jolenta-clears-the-table&quot;,&quot;freeDownloadPage&quot;:&quot;https://bandcamp.com/download?fsig=x&amp;id=3171998007&amp;ts=1.0&amp;type=track&quot;,&quot;trackinfo&quot;:[{&quot;title&quot;:&quot;Jolenta Clears The Table&quot;,&quot;duration&quot;:351.655,&quot;title_link&quot;:&quot;/track/jolenta-clears-the-table&quot;,&quot;track_num&quot;:1}]}">
</script></body></html>"#;

    /// Страница альбома: несколько треков, длительности числом, строкой и отсутствием.
    const ALBUM_HTML: &str = r#"<html><head>
<meta property="og:image" content="https://f4.bcbits.com/img/a3689988290_5.jpg">
</head><body>
<script type="text/javascript" data-tralbum="{&quot;artist&quot;:&quot;Amber Route&quot;,&quot;current&quot;:{&quot;title&quot;:&quot;Ghost Tracks (Name Your Price)&quot;},&quot;art_id&quot;:3689988290,&quot;item_type&quot;:&quot;album&quot;,&quot;freeDownloadPage&quot;:&quot;https://bandcamp.com/download?fsig=y&amp;id=2031868814&amp;type=album&quot;,&quot;url&quot;:&quot;https://projektrecords.bandcamp.com/album/ghost-tracks-name-your-price&quot;,&quot;trackinfo&quot;:[{&quot;title&quot;:&quot;Fighting With the One-Eyed Lord&quot;,&quot;duration&quot;:276.294,&quot;title_link&quot;:&quot;/track/fighting-with-the-one-eyed-lord&quot;},{&quot;title&quot;:&quot;Don't Drink Lemonade Formaldehyde&quot;,&quot;duration&quot;:&quot;6:44&quot;,&quot;title_link&quot;:&quot;/track/dont-drink-lemonade-formaldehyde&quot;},{&quot;title&quot;:&quot;Before You&quot;,&quot;duration&quot;:null,&quot;title_link&quot;:&quot;/track/before-you&quot;}]}">
</script></body></html>"#;

    /// Страница без data-tralbum — только JSON-LD и меты (фоллбэк для названий).
    const FALLBACK_HTML: &str = r#"<html><head>
<meta property="og:image" content="https://f4.bcbits.com/img/a777_5.jpg">
<script type="application/ld+json">
{"@type":"MusicAlbum","name":"Fallback Album","byArtist":[{"@type":"MusicGroup","name":"Fallback Artist"}]}
</script>
</head><body><div>только прослушивание</div></body></html>"#;

    /// Страница скачивания: data-blob с форматами (FLAC есть).
    const DOWNLOAD_HTML: &str = r#"<html><body>
<script type="text/javascript" data-blob="{&quot;digital_items&quot;:[{&quot;title&quot;:&quot;X&quot;,&quot;type&quot;:&quot;track&quot;,&quot;page_url&quot;:&quot;https://a.bandcamp.com/track/x&quot;,&quot;downloads&quot;:{&quot;mp3-v0&quot;:{&quot;url&quot;:&quot;https://popplers5.bandcamp.com/download/track?enc=mp3-v0&amp;id=1&quot;},&quot;flac&quot;:{&quot;url&quot;:&quot;https://popplers5.bandcamp.com/download/track?enc=flac&amp;id=1&amp;ts=2.0&quot;},&quot;alac&quot;:{&quot;url&quot;:&quot;https://popplers5.bandcamp.com/download/track?enc=alac&amp;id=1&quot;}}}]}">
</script></body></html>"#;

    /// Страница скачивания без FLAC: берём первый lossless-формат (ALAC).
    const DOWNLOAD_NO_FLAC_HTML: &str = r#"<html><body>
<script type="text/javascript" data-blob="{&quot;digital_items&quot;:[{&quot;type&quot;:&quot;album&quot;,&quot;downloads&quot;:{&quot;mp3-320&quot;:{&quot;url&quot;:&quot;https://popplers5.bandcamp.com/download/album?enc=mp3-320&amp;id=2&quot;},&quot;wav&quot;:{&quot;url&quot;:&quot;https://popplers5.bandcamp.com/download/album?enc=wav&amp;id=2&quot;}}}]}">
</script></body></html>"#;

    #[test]
    fn tralbum_track_parses() {
        let t = parse_tralbum(TRACK_HTML).unwrap();
        assert_eq!(t.artist, "Doctor Turtle");
        assert_eq!(t.title, "Jolenta Clears The Table");
        // Альбом трека — из JSON-LD (inAlbum), обложка — большая по art_id.
        assert_eq!(
            t.album.as_deref(),
            Some("Free Turtle Archive: Royalty Free Guitar Music")
        );
        assert_eq!(
            t.cover.as_deref(),
            Some("https://f4.bcbits.com/img/a3130122900_10.jpg")
        );
        assert!(!t.album_page);
        // Страница скачивания: freeDownloadPage ($0), ссылка без HTML-сущностей.
        assert_eq!(
            t.free_download_page.as_deref(),
            Some("https://bandcamp.com/download?fsig=x&id=3171998007&ts=1.0&type=track")
        );
        assert_eq!(t.download_page, t.free_download_page);
        assert!(!t.purchased);
        assert_eq!(t.tracks.len(), 1);
        assert_eq!(t.tracks[0].title, "Jolenta Clears The Table");
        assert_eq!(t.tracks[0].duration, Some(351.655));
        // Относительная ссылка дополнена доменом страницы.
        assert_eq!(
            t.tracks[0].url,
            "https://doctorturtle.bandcamp.com/track/jolenta-clears-the-table"
        );
    }

    #[test]
    fn tralbum_album_parses_all_tracks() {
        let t = parse_tralbum(ALBUM_HTML).unwrap();
        assert_eq!(t.artist, "Amber Route");
        assert_eq!(t.title, "Ghost Tracks (Name Your Price)");
        assert!(t.album_page);
        assert_eq!(t.tracks.len(), 3);
        assert_eq!(t.tracks[0].duration, Some(276.294));
        // Строка «6:44» → 404 с; отсутствующая длительность — None.
        assert_eq!(t.tracks[1].duration, Some(404.0));
        assert_eq!(t.tracks[2].duration, None);
        assert!(t.tracks.iter().all(|tr| tr
            .url
            .starts_with("https://projektrecords.bandcamp.com/track/")));
        // Экранированный апостроф в названии разэкранирован.
        assert_eq!(t.tracks[1].title, "Don't Drink Lemonade Formaldehyde");
    }

    #[test]
    fn tralbum_fallback_without_data_tralbum() {
        let t = parse_tralbum(FALLBACK_HTML).unwrap();
        assert_eq!(t.artist, "Fallback Artist");
        assert_eq!(t.title, "Fallback Album");
        // Обложка — og:image (art_id в данных нет, большая не построить).
        assert_eq!(
            t.cover.as_deref(),
            Some("https://f4.bcbits.com/img/a777_5.jpg")
        );
        assert!(t.tracks.is_empty());
        assert!(t.download_page.is_none());
        // Совсем посторонняя страница — None.
        assert!(parse_tralbum("<html><body>пусто</body></html>").is_none());
    }

    #[test]
    fn download_page_gives_flac_url() {
        assert_eq!(
            parse_download_url(DOWNLOAD_HTML).as_deref(),
            Some("https://popplers5.bandcamp.com/download/track?enc=flac&id=1&ts=2.0")
        );
        // FLAC нет — первый lossless-формат (здесь WAV; ALAC идёт раньше WAV).
        assert_eq!(
            parse_download_url(DOWNLOAD_NO_FLAC_HTML).as_deref(),
            Some("https://popplers5.bandcamp.com/download/album?enc=wav&id=2")
        );
        // Форматов нет вообще.
        assert!(parse_download_url("<html></html>").is_none());
    }

    #[test]
    fn cookies_from_netscape_file() {
        let p = std::env::temp_dir().join(format!("vgd-bc-cookies-{}.txt", std::process::id()));
        std::fs::write(
            &p,
            "# Netscape HTTP Cookie File\n\
             .bandcamp.com\tTRUE\t/\tTRUE\t1893456000\tidentity\tabc123\n\
             #HttpOnly_.bandcamp.com\tTRUE\t/\tTRUE\t1893456000\tcsrf\td49c\n\
             # комментарий пропускается\n",
        )
        .unwrap();
        assert_eq!(
            cookie_header(&p).as_deref(),
            Some("identity=abc123; csrf=d49c")
        );
        let _ = std::fs::remove_file(&p);
        assert_eq!(cookie_header(Path::new("нет-такого-файла")), None);
    }

    #[test]
    fn mmss_and_absolute_urls() {
        assert_eq!(parse_mmss("6:44"), Some(404.0));
        assert_eq!(parse_mmss("1:02:03"), Some(3723.0));
        assert_eq!(parse_mmss("351.655"), None);
        assert_eq!(parse_mmss("привет"), None);
        // Относительные ссылки дополняются, абсолютные не меняются.
        assert_eq!(
            absolute_url("https://a.bandcamp.com/album/x", "/track/y"),
            "https://a.bandcamp.com/track/y"
        );
        assert_eq!(
            absolute_url("https://a.bandcamp.com", "https://b.bandcamp.com/track/z"),
            "https://b.bandcamp.com/track/z"
        );
        // Без хоста ссылку не дополняем (пустая строка — резерв страницы релиза).
        assert_eq!(absolute_url("", "/track/y"), "");
    }

    /// Маленький ZIP с одним .flac (и лишним .mp3) — распаковывается только FLAC.
    #[test]
    fn zip_unpacks_flac() {
        let dir = std::env::temp_dir().join(format!("vgd-bc-zip-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let zip_path = dir.join("album.zip");
        let f = std::fs::File::create(&zip_path).unwrap();
        let mut w = zip::ZipWriter::new(f);
        w.start_file(
            "01 - Jolenta Clears The Table.flac",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        std::io::Write::write_all(&mut w, b"fLaC-fake-bytes").unwrap();
        w.start_file(
            "01 - Jolenta Clears The Table.mp3",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        std::io::Write::write_all(&mut w, b"ID3-fake").unwrap();
        w.finish().unwrap();
        let out = unzip_flacs(&zip_path, &dir, None).unwrap();
        assert_eq!(
            out.file_name().unwrap(),
            "01 - Jolenta Clears The Table.flac"
        );
        assert!(out.exists());
        assert_eq!(std::fs::read(&out).unwrap(), b"fLaC-fake-bytes");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// В архиве несколько FLAC — берётся файл по названию трека (номер в имени файла
    /// и нормализация не мешают), иначе первый.
    #[test]
    fn zip_picks_track_by_title() {
        let dir = std::env::temp_dir().join(format!("vgd-bc-zip2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let zip_path = dir.join("album.zip");
        let f = std::fs::File::create(&zip_path).unwrap();
        let mut w = zip::ZipWriter::new(f);
        for name in ["01 - Jolenta Clears The Table.flac", "02 - Bonus.flac"] {
            w.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            std::io::Write::write_all(&mut w, name.as_bytes()).unwrap();
        }
        w.finish().unwrap();
        let out = unzip_flacs(&zip_path, &dir, Some("jolenta clears the table")).unwrap();
        assert!(out
            .file_name()
            .unwrap()
            .to_string_lossy()
            .contains("Jolenta"));
        // Не найдено — берётся первый FLAC.
        let first = unzip_flacs(&zip_path, &dir, Some("нет такого")).unwrap();
        assert!(first
            .file_name()
            .unwrap()
            .to_string_lossy()
            .contains("01 -"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
