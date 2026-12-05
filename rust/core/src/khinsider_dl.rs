//! KHInsider (downloads.khinsider.com): осты и саундтреки игр в FLAC и MP3, без входа.
//! Подключён к каскаду музыки как источник `khinsider` (см. downloader/music_dl.rs).
//!
//! Как это работает:
//! 1. Страница альбома (`/game-soundtracks/album/<альбом>`) — таблица `songlist`:
//!    название, обложка (`albumImage`), доступные форматы из заголовка и строки треков
//!    со ссылками на страницы треков и длительностями.
//! 2. Страница трека (`/game-soundtracks/album/<альбом>/<трек>`) — прямые ссылки на файлы
//!    (`.mp3` и, если альбом lossless, `.flac`), путь всегда `/soundtracks/…` или `/ost/…`.
//!    ZIP («Download all») не нужен — качаем по трекам.
//! 3. Поиск для каскада: `/search?search=…` — таблицы `albumList` (альбомы, в которых
//!    встречается совпадение); внутри альбома трек сверяется названием и длительностью.
//!
//! Ссылки проверяются: файлы — только http(s) с публичного хоста и путём `/soundtracks/`
//! или `/ost/`, обложки — только с хостов `vgmsite.com` / `vgmtreasurechest.com`.

use std::path::Path;

/// Домен KHInsider: страницы альбомов и треков живут только здесь.
pub const HOST: &str = "downloads.khinsider.com";
const BASE: &str = "https://downloads.khinsider.com";
/// Заголовок как у браузера: пустой KHInsider встречает 403.
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0 Safari/537.36";

/// Запрос с браузерным User-Agent, общим лимитом и повторами при сбоях.
fn req(url: &str) -> crate::http::Request {
    crate::http::get(url).ua(UA).timeout(40).retries(2)
}

/// HTML страницы (альбома, трека или поиска).
/// Cloudflare вместо страницы — явная ошибка с подсказкой про расширение VGD,
/// а не «страница не похожа на альбом».
pub fn fetch(url: &str) -> Result<String, String> {
    let r = req(url).send()?;
    let body = r.text();
    if let Some(reason) = cloudflare_block(r.status, &body) {
        return Err(reason.to_string());
    }
    Ok(body)
}

/// Признаки защиты Cloudflare: код 403/503, страница «Just a moment…», заголовок
/// `cf-mitigated` (его ставит сам Cloudflare). Браузер пользователя эту проверку
/// уже прошёл — оттуда список забирает расширение VGD.
pub fn cloudflare_block(status: u16, body: &str) -> Option<&'static str> {
    let lower = body.to_ascii_lowercase();
    let blocked = matches!(status, 403 | 503)
        || lower.contains("just a moment")
        || lower.contains("cf-mitigated")
        || lower.contains("cf-chl");
    blocked.then_some("Cloudflare блокирует прямой запрос — используйте расширение VGD в браузере")
}

// ---------- ссылки ----------

/// Ссылка на альбом или страницу трека: `Some((альбом, трек или None))`.
/// Сегменты остаются закодированными — из них собираются адреса страниц.
pub fn album_ref(url: &str) -> Option<(String, Option<String>)> {
    if let Some(rest) = url.split("://").nth(1) {
        let host = rest.split('/').next().unwrap_or("").to_ascii_lowercase();
        let host = host.split(':').next().unwrap_or("");
        if !host.ends_with(HOST) {
            return None;
        }
    } else {
        return None;
    }
    album_path(url)
}

/// Сегменты пути `…/album/<альбом>[/<трек>]` (для полных и относительных ссылок).
fn album_path(url: &str) -> Option<(String, Option<String>)> {
    let path = url
        .split("://")
        .nth(1)
        .and_then(|r| r.split_once('/').map(|(_, p)| p))
        .unwrap_or(url);
    let path = path.split(['?', '#']).next().unwrap_or(path);
    let segs: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    let i = segs.iter().position(|s| s.eq_ignore_ascii_case("album"))?;
    let album = *segs.get(i + 1)?;
    if album.is_empty() || album.contains("..") {
        return None;
    }
    let track = segs
        .get(i + 2)
        .filter(|t| !t.is_empty() && !t.contains(".."))
        .map(|t| t.to_string());
    Some((album.to_string(), track))
}

/// Адрес страницы альбома.
pub fn album_url(album: &str) -> String {
    format!("{BASE}/game-soundtracks/album/{album}")
}

/// Адрес страницы трека: слаг закодирован так же, как в ссылке альбома.
pub fn track_page_url(album: &str, slug: &str) -> String {
    format!("{}/{slug}", album_url(album))
}

/// Прямая ссылка на файл KHInsider: только http(s), публичный хост (не локальный
/// и не приватный, без логина в адресе) и путь `/soundtracks/…` или `/ost/…`.
pub fn safe_file_url(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    if !matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https") {
        return None;
    }
    let (host, path) = rest.split_once('/')?;
    let host = host.to_ascii_lowercase();
    if host.is_empty() || host.contains('@') {
        return None;
    }
    if host == "localhost" || local_or_private_host(host.split(':').next().unwrap_or("")) {
        return None;
    }
    let lower = path.to_ascii_lowercase();
    if !(lower.starts_with("soundtracks/") || lower.starts_with("ost/")) {
        return None;
    }
    Some(format!(
        "{}://{}/{}",
        scheme.to_ascii_lowercase(),
        host,
        path
    ))
}

/// Хост — петлевой, приватный или локальный диапазон: туда файлы KHInsider не отдаются.
fn local_or_private_host(host: &str) -> bool {
    if host.ends_with(".local") || host == "localhost" {
        return true;
    }
    // IPv4-литерал: приватные и зарезервированные сети
    let octets: Vec<&str> = host.split('.').collect();
    if octets.len() == 4 && octets.iter().all(|o| o.chars().all(|c| c.is_ascii_digit())) {
        let o: Vec<u8> = octets.iter().filter_map(|o| o.parse().ok()).collect();
        if o.len() == 4 {
            return o[0] == 0
                || o[0] == 10
                || o[0] == 127
                || (o[0] == 169 && o[1] == 254)
                || (o[0] == 172 && (16..=31).contains(&o[1]))
                || (o[0] == 192 && o[1] == 168);
        }
    }
    false
}

// ---------- HTML: маленькие помощники вместо тяжёлого парсера ----------

/// Все `<a href="…">текст</a>` по порядку: (ссылка, текст без тегов).
fn anchors(html: &str) -> Vec<(&str, String)> {
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(rel) = html[i..].find("<a ") {
        let start = i + rel;
        let Some(gt) = html[start..].find('>') else {
            break;
        };
        let tag = &html[start..start + gt];
        let body_start = start + gt + 1;
        let len = html[body_start..].find("</a>").unwrap_or(0);
        let body = &html[body_start..body_start + len];
        if let Some(href) = tag_attr(tag, "href") {
            out.push((href, html_unescape(&strip_tags(body))));
        }
        i = body_start + len + 4; // "</a>"
    }
    out
}

/// Значение атрибута `имя="значение"` из тега.
fn tag_attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut i = 0;
    while let Some(p) = tag[i..].find(name) {
        let at = i + p + name.len();
        let tail = &tag[at..];
        if let Some(v) = tail.strip_prefix("=\"") {
            return Some(&v[..v.find('"')?]);
        }
        i = at;
    }
    None
}

/// Текст без тегов.
fn strip_tags(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(a) = rest.find('<') {
        match rest[a..].find('>') {
            Some(b) => {
                out.push_str(&rest[..a]);
                rest = &rest[a + b + 1..];
            }
            None => break,
        }
    }
    out.push_str(rest);
    out.trim().to_string()
}

/// Основные HTML-подстановки KHInsider.
fn html_unescape(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
}

/// Проценты и плюс в сегменте ссылки → текст («01.%20Jdun.mp3» → «01. Jdun.mp3»).
pub fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() => {
                if let Ok(v) =
                    u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("zz"), 16)
                {
                    out.push(v);
                    i += 3;
                    continue;
                }
                out.push(b'%');
            }
            b'+' => out.push(b' '),
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Кодирование сегмента ссылки (как у `curl --data-urlencode`, плюс вместо пробела).
pub fn urlencode(s: &str) -> String {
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

/// «2:54» и «1:02:03» → секунды.
pub fn parse_mmss(s: &str) -> Option<f64> {
    let s = s.trim();
    if !s.chars().all(|c| c.is_ascii_digit() || c == ':') || !s.contains(':') {
        return None;
    }
    let mut total = 0.0;
    for p in s.split(':') {
        let n: f64 = p.parse().ok()?;
        total = total * 60.0 + n;
    }
    Some(total)
}

/// Ведущий номер трека («001 - Let's Begin!» → «Let's Begin!»): номер уже в имени файла.
/// Без разделителя номер не трогается («99 Luftballons» остаётся целиком).
fn strip_track_number(title: &str) -> String {
    let t = title.trim();
    let Some(i) = t.find(|c: char| !c.is_ascii_digit()) else {
        return t.to_string();
    };
    if i == 0 || i > 4 {
        return t.to_string();
    }
    // После номера — пробелы и разделитель «-» или «.»: «001 - X», «01. X», «01-X».
    let sep = t[i..].trim_start_matches(' ');
    if !sep.starts_with(['-', '.', '\u{2013}']) {
        return t.to_string();
    }
    let rest = sep[1..].trim();
    if rest.is_empty() {
        t.to_string()
    } else {
        rest.to_string()
    }
}

// ---------- страница альбома ----------

/// Строка трека в таблице альбома: название, слаг (для адреса страницы) и длительность.
#[derive(Clone, Debug, PartialEq)]
pub struct AlbumTrack {
    pub title: String,
    pub slug: String,
    pub duration: Option<f64>,
}

/// Альбом KHInsider из страницы: название, обложка, форматы и треки.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Album {
    pub title: String,
    pub cover: Option<String>,
    /// форматы из заголовка таблицы («mp3», «flac», …)
    pub formats: Vec<String>,
    pub tracks: Vec<AlbumTrack>,
}

impl Album {
    /// Есть ли в альбоме FLAC (настоящий lossless; `.mp3` — только lossy).
    pub fn has_flac(&self) -> bool {
        self.formats.iter().any(|f| f == "flac")
    }
}

/// Разобрать страницу альбома. Ошибка — если альбома нет («No such album») или страница не альбом.
pub fn parse_album(html: &str) -> Result<Album, String> {
    if html.contains("No such album") {
        return Err("альбома нет на KHInsider (удалён или ссылка неверная)".into());
    }
    let title = first_tag_text(html, "<h2>", "</h2>").unwrap_or_default();
    if title.is_empty() || !html.contains("songlist") {
        return Err("страница KHInsider не похожа на альбом".into());
    }
    let cover = album_cover(html);
    let table = html
        .split_once("id=\"songlist\"")
        .map(|(_, r)| r)
        .unwrap_or(html);
    let table = table
        .split_once("</table>")
        .map(|(l, _)| l)
        .unwrap_or(table);
    let formats = table_formats(table);
    let mut tracks = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut rest = table;
    while let Some(a) = rest.find("<tr") {
        let row = &rest[a..];
        let len = row.find("</tr>").unwrap_or(0);
        let (row, tail) = row.split_at(len.min(row.len()));
        rest = &rest[rest.len() - tail.len()..];
        if len == 0 {
            break;
        }
        if row.contains("<th") {
            continue;
        }
        // Первая ссылка на страницу трека — название; отдельная ссылка «М:СС» — длительность.
        let mut title = None;
        let mut slug = None;
        let mut duration = None;
        for (href, text) in anchors(row) {
            if duration.is_none() {
                if let Some(d) = parse_mmss(&text) {
                    duration = Some(d);
                    continue;
                }
            }
            if title.is_none() {
                if let Some((_, Some(t))) = album_path(href).map(|(a, t)| (a, t)) {
                    if !text.is_empty() {
                        title = Some(strip_track_number(&text));
                        slug = Some(t);
                    }
                }
            }
        }
        if let (Some(title), Some(slug)) = (title, slug) {
            if seen.insert(slug.clone()) {
                tracks.push(AlbumTrack {
                    title,
                    slug,
                    duration,
                });
            }
        }
    }
    Ok(Album {
        title,
        cover,
        formats,
        tracks,
    })
}

/// Обложка альбома: первая ссылка внутри блока `albumImage` (полный размер, не превью).
fn album_cover(html: &str) -> Option<String> {
    let i = html.find("albumImage")?;
    let end = html[i..]
        .find("</div>")
        .map(|p| i + p)
        .unwrap_or(html.len());
    let block = &html[i..end];
    anchors(block)
        .into_iter()
        .find(|(href, _)| safe_cover_url(href).is_some())
        .and_then(|(href, _)| safe_cover_url(href))
}

/// Обложки KHInsider живут на своих хостах; чужие ссылки не открываем.
fn safe_cover_url(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    if !matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https") {
        return None;
    }
    let host = rest.split('/').next().unwrap_or("").to_ascii_lowercase();
    let host = host.split(':').next().unwrap_or("");
    let ok = host.ends_with("vgmsite.com") || host.ends_with("vgmtreasurechest.com");
    ok.then(|| {
        format!(
            "https://{host}/{}",
            rest.split_once('/').map(|(_, p)| p).unwrap_or("")
        )
    })
    .map(|u| u.trim_end_matches('/').to_string())
}

/// Доступные форматы альбома из заголовка таблицы (`<th>`): MP3, FLAC и т. п.
fn table_formats(table: &str) -> Vec<String> {
    const NOT_FORMAT: &[&str] = &["", "#", "track", "song name", "download", "size"];
    let head = table.split_once("<tr").map(|(_, r)| r).unwrap_or(table);
    let head = head.split_once("</tr>").map(|(l, _)| l).unwrap_or(head);
    let mut out = Vec::new();
    let mut rest = head;
    while let Some(a) = rest.find("<th") {
        let after = &rest[a..];
        let Some(b) = after.find("</th>") else {
            break;
        };
        let body = &after[..b];
        rest = &after[b + 5..];
        let text = html_unescape(&strip_tags(body)).trim().to_ascii_lowercase();
        if !NOT_FORMAT.contains(&text.as_str()) && !out.contains(&text) {
            out.push(text);
        }
    }
    out
}

/// Текст первого тега `от…до`.
fn first_tag_text(html: &str, from: &str, to: &str) -> Option<String> {
    let i = html.find(from)? + from.len();
    let rest = &html[i..];
    let j = rest.find(to)?;
    Some(html_unescape(&strip_tags(&rest[..j])))
}

// ---------- страница трека ----------

/// Страница трека: названия и прямые ссылки на файлы (ссылка, расширение).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TrackPage {
    pub album: Option<String>,
    pub song: Option<String>,
    pub files: Vec<(String, String)>,
}

/// Разобрать страницу трека: прямые ссылки с путём `/soundtracks/…` или `/ost/…`.
pub fn parse_track_page(html: &str) -> Result<TrackPage, String> {
    if html.contains("No such song") || html.contains("Page not found") {
        return Err("трека нет на KHInsider".into());
    }
    let album = labeled_text(html, "Album name:");
    let song = labeled_text(html, "Song name:");
    let files: Vec<(String, String)> = anchors(html)
        .into_iter()
        .filter_map(|(href, _)| {
            let url = safe_file_url(href)?;
            let last = url.rsplit('/').next().unwrap_or("");
            let last = percent_decode(last);
            let ext = last.rsplit('.').next()?.to_ascii_lowercase();
            (ext == "mp3" || ext == "flac" || ext == "wav" || ext == "ogg" || ext == "opus")
                .then_some((url, ext))
        })
        .collect();
    if files.is_empty() {
        return Err("на странице трека нет прямых ссылок на файлы".into());
    }
    Ok(TrackPage { album, song, files })
}

/// Значение после метки в абзаце: `Song name: <b>Jdun</b>` → «Jdun».
fn labeled_text(html: &str, label: &str) -> Option<String> {
    let i = html.find(label)? + label.len();
    let end = html[i..].find("</p>").map(|p| i + p).unwrap_or(html.len());
    let rest = &html[i..end];
    let text = first_tag_text(rest, "<b>", "</b>")?;
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// Какой файл брать: в lossless — только `.flac`, в lossy — `.mp3`.
pub fn pick_file(files: &[(String, String)], lossless: bool) -> Option<(String, String)> {
    let want = if lossless { "flac" } else { "mp3" };
    files.iter().find(|(_, e)| e == want).cloned()
}

// ---------- поиск ----------

/// Поиск альбомов по названию трека или альбома: `[(слаг альбома, название)]` в порядке выдачи.
/// Если поиск сразу переадресовал на страницу альбома — это единственный точный ответ.
pub fn search_albums(q: &str) -> Result<Vec<(String, String)>, String> {
    let q = q.trim();
    if q.is_empty() {
        return Ok(Vec::new());
    }
    let r = req(&format!("{BASE}/search?search={}", urlencode(q))).send()?;
    if let Some((album, _)) = album_path(&r.url) {
        if r.url.contains("/game-soundtracks/") {
            return Ok(vec![(album, String::new())]);
        }
    }
    let html = r.text();
    if html.contains("No such album") {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut rest = html.as_str();
    while let Some(a) = rest.find("class=\"albumList\"") {
        let (table, tail) = rest[a..].split_once("</table>").unwrap_or(("", ""));
        rest = &rest[rest.len() - tail.len()..];
        let mut rows = table;
        while let Some(t) = rows.find("<tr") {
            let row = &rows[t..];
            let len = row.find("</tr>").unwrap_or(0);
            if len == 0 {
                break;
            }
            let (row, after) = row.split_at(len);
            rows = &rows[rows.len() - after.len()..];
            if row.contains("<th") {
                continue;
            }
            for (href, text) in anchors(row) {
                if text.is_empty() {
                    continue;
                }
                if let Some((album, None)) = album_path(href) {
                    if seen.insert(album.clone()) {
                        out.push((album, text));
                    }
                    break;
                }
            }
        }
        if tail.is_empty() {
            break;
        }
    }
    Ok(out)
}

// ---------- скачивание ----------

/// Скачать файл по прямой ссылке, проверив магию (fLaC у .flac, ID3/синхробайт у .mp3).
pub fn download(url: &str, ext: &str, dst: &Path) -> Result<(), String> {
    let status = crate::http::get(url)
        .ua(UA)
        .timeout(1800)
        .retries(2)
        .download(dst)?;
    if status != 200 {
        let _ = std::fs::remove_file(dst);
        return Err(format!("KHInsider: файл отдал код {status}"));
    }
    check_magic(dst, ext)
}

/// Первые байты должны быть «fLaC» (flac) или ID3/синхробайтом (mp3) — иначе файл мусор.
fn check_magic(path: &Path, ext: &str) -> Result<(), String> {
    let mut head = [0u8; 4];
    let n = std::fs::File::open(path)
        .and_then(|mut f| std::io::Read::read(&mut f, &mut head))
        .unwrap_or(0);
    let ok = match ext {
        "flac" => n >= 4 && &head[..4] == b"fLaC",
        _ => {
            (n >= 3 && &head[..3] == b"ID3")
                || (n >= 2 && head[0] == 0xFF && head[1] & 0xE0 == 0xE0)
        }
    };
    if ok {
        Ok(())
    } else {
        let _ = std::fs::remove_file(path);
        Err(format!("KHInsider: файл не похож на {ext}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Реалистичный фрагмент страницы альбома (по образцу downloads.khinsider.com,
    /// таблица `songlist` с заголовком форматов и строками треков).
    const ALBUM_HTML: &str = r#"<div id="pageContent">
<h2>Álfheim (2021)</h2>
<p align="left">
    Platforms: <a href="https://downloads.khinsider.com/game-soundtracks/pc">PC</a></b><br>
    Published by: <a href="https://downloads.khinsider.com/game-soundtracks/publisher/3A-3B">3A</a></b><br>
</p>
<table><tr><td>
    <div class="albumImage">
        <a href="https://vgmsite.com/soundtracks/alfheim-2021/folder.jpg" target="_blank">
            <img src="https://vgmsite.com/soundtracks/alfheim-2021/thumbs/folder.jpg">
        </a><br>
    </div>
</td></tr></table>
<table id="songlist">
<tr id="songlist_header">
    <th width="25px" align="center">&nbsp;</th>
    <th width="25px" align="center"><b>#</b></th>
    <th colspan="2"><b>Song Name</b></th>
    <th width="60px" align="right"><b>MP3</b></th>
    <th width="60px" align="right"><b>FLAC</b></th>
    <th width="20px">&nbsp;</th>
    <th align="center">&nbsp;</th>
</tr>
    <tr>
        <td align="center" title="play track"><div class="playTrack"><div class="arrow-play">&nbsp;</div></div></td>
        <td align="right" style="padding-right: 8px;">1.</td>
        <td class="clickable-row"><a href="https://downloads.khinsider.com/game-soundtracks/album/alfheim-2021/01.%20Jdun.mp3">Jdun</a></td>
        <td class="clickable-row" align="right"><a href="https://downloads.khinsider.com/game-soundtracks/album/alfheim-2021/01.%20Jdun.mp3" style="font-weight:normal;">2:54</a></td>
        <td class="clickable-row" align="right"><a href="https://downloads.khinsider.com/game-soundtracks/album/alfheim-2021/01.%20Jdun.mp3" style="font-weight:normal;">5.62 MB</a></td>
        <td class="clickable-row" align="right"><a href="https://downloads.khinsider.com/game-soundtracks/album/alfheim-2021/01.%20Jdun.mp3" style="font-weight:normal;">18.08 MB</a></td>
        <td class="playlistDownloadSong"><a href="https://downloads.khinsider.com/game-soundtracks/album/alfheim-2021/01.%20Jdun.mp3"><i class="material-icons">get_app</i></a></td>
        <td class="playlistAddCell"><div class="playlistAddTo" songid="3233269"><i class="material-icons">playlist_add</i></div></td>
    </tr>
    <tr>
        <td align="center" title="play track"><div class="playTrack"><div class="arrow-play">&nbsp;</div></div></td>
        <td align="right" style="padding-right: 8px;">2.</td>
        <td class="clickable-row"><a href="https://downloads.khinsider.com/game-soundtracks/album/alfheim-2021/02.%20Baka%20Weeb%20Pantsu.mp3">Baka Weeb Pantsu</a></td>
        <td class="clickable-row" align="right"><a href="https://downloads.khinsider.com/game-soundtracks/album/alfheim-2021/02.%20Baka%20Weeb%20Pantsu.mp3" style="font-weight:normal;">1:33</a></td>
        <td class="playlistDownloadSong"><a href="https://downloads.khinsider.com/game-soundtracks/album/alfheim-2021/02.%20Baka%20Weeb%20Pantsu.mp3"><i class="material-icons">get_app</i></a></td>
        <td class="playlistAddCell"><div class="playlistAddTo" songid="3233270"><i class="material-icons">playlist_add</i></div></td>
    </tr>
</table>
</div>"#;

    /// Страница трека с прямыми ссылками (как на живом сайте: MP3 и FLAC).
    const TRACK_HTML: &str = r#"<div id="pageContent">
<p align="left">Go back to the album - <b><a href="https://downloads.khinsider.com/game-soundtracks/album/alfheim-2021">Álfheim (2021)</a></b></p>
<p align="left">
    Album name: <b>Álfheim (2021)</b><br>
    Song name: <b>Jdun</b></p>
<p><a href="https://lambda.vgmtreasurechest.com/soundtracks/alfheim-2021/uqwlqubw/01.%20Jdun.mp3"><span class="songDownloadLink"><i class="material-icons">get_app</i>Click here to download as MP3</span></a></b> (5.61 MB)</p>
<p><a href="https://lambda.vgmtreasurechest.com/soundtracks/alfheim-2021/uqwlqubw/01.%20Jdun.flac"><span class="songDownloadLink"><i class="material-icons">get_app</i>Click here to download as FLAC</span></a></b> (18.08 MB)</p>
<p>(right click, Save Link As... to download the file)</p>
</div>"#;

    /// Страница поиска: две таблицы альбомов (по названию альбома и по названию трека).
    const SEARCH_HTML: &str = r#"<div id="pageContent">
<p align="left">Found 2 matching albums.</p>
<div class="albumListDiv">
<table class="albumList">
<tr>
    <th></th>
    <th><a href="?search=jdun&amp;type=album"><b>Album</b></a></th>
    <th><b>Platform</b></th>
    <th><b>Type</b></th>
    <th><b>Year</b></th>
</tr>
<tr>
    <td class="albumIcon"><a href="https://downloads.khinsider.com/game-soundtracks/album/alfheim-2021"><img src="https://jetta.vgmtreasurechest.com/soundtracks/alfheim-2021/thumbs_small/folder.jpg"></a></td>
    <td><a href="https://downloads.khinsider.com/game-soundtracks/album/alfheim-2021">Álfheim (2021)</a></td>
    <td><a href="https://downloads.khinsider.com/game-soundtracks/pc">PC</a></td>
    <td>Gamerip</td>
    <td>2021</td>
</tr>
<tr>
    <td class="albumIcon"><a href="https://downloads.khinsider.com/game-soundtracks/album/jdun-forever"><img src="https://jetta.vgmtreasurechest.com/soundtracks/jdun-forever/thumbs_small/f.jpg"></a></td>
    <td><a href="https://downloads.khinsider.com/game-soundtracks/album/jdun-forever">Jdun Forever</a></td>
    <td><a href="https://downloads.khinsider.com/game-soundtracks/arcade">Arcade</a></td>
    <td>Soundtrack</td>
    <td>1994</td>
</tr>
</table>
</div>
</div>"#;

    #[test]
    fn album_page_parses_tracks_cover_and_formats() {
        let a = parse_album(ALBUM_HTML).unwrap();
        assert_eq!(a.title, "Álfheim (2021)");
        assert_eq!(a.formats, vec!["mp3", "flac"]);
        assert!(a.has_flac());
        assert_eq!(
            a.cover.as_deref(),
            Some("https://vgmsite.com/soundtracks/alfheim-2021/folder.jpg")
        );
        assert_eq!(a.tracks.len(), 2);
        assert_eq!(a.tracks[0].title, "Jdun");
        assert_eq!(a.tracks[0].slug, "01.%20Jdun.mp3");
        assert_eq!(a.tracks[0].duration, Some(174.0));
        assert_eq!(a.tracks[1].title, "Baka Weeb Pantsu");
        assert_eq!(a.tracks[1].duration, Some(93.0));
    }

    #[test]
    fn album_page_without_flac_and_missing_album() {
        // Без FLAC в заголовке таблицы: в lossless такой альбом не годится.
        let no_flac = ALBUM_HTML.replace("<b>FLAC</b>", "<b>Size</b>");
        let a = parse_album(&no_flac).unwrap();
        assert_eq!(a.formats, vec!["mp3"]);
        assert!(!a.has_flac());
        assert_eq!(
            parse_album("<div id=\"pageContent\"><h2>Ooops!</h2><p>This album has been removed.</p><p>No such album</p></div>")
                .unwrap_err(),
            "альбома нет на KHInsider (удалён или ссылка неверная)"
        );
    }

    #[test]
    fn track_page_parses_names_and_files() {
        let p = parse_track_page(TRACK_HTML).unwrap();
        assert_eq!(p.song.as_deref(), Some("Jdun"));
        assert_eq!(p.album.as_deref(), Some("Álfheim (2021)"));
        assert_eq!(p.files.len(), 2);
        assert_eq!(
            p.files[0].0,
            "https://lambda.vgmtreasurechest.com/soundtracks/alfheim-2021/uqwlqubw/01.%20Jdun.mp3"
        );
        assert_eq!(p.files[0].1, "mp3");
        assert_eq!(
            p.files[1].0,
            "https://lambda.vgmtreasurechest.com/soundtracks/alfheim-2021/uqwlqubw/01.%20Jdun.flac"
        );
        assert_eq!(p.files[1].1, "flac");
        // В lossless берём FLAC, в lossy — MP3 (перекодировать FLAC в mp3 здесь нечего).
        assert_eq!(pick_file(&p.files, true).unwrap().1, "flac");
        assert_eq!(pick_file(&p.files, false).unwrap().1, "mp3");
    }

    #[test]
    fn search_page_lists_albums_and_deduplicates_icons() {
        let albums = search_html_albums(SEARCH_HTML);
        assert_eq!(
            albums,
            vec![
                ("alfheim-2021".to_string(), "Álfheim (2021)".to_string()),
                ("jdun-forever".to_string(), "Jdun Forever".to_string())
            ]
        );
    }

    /// Таблицы поиска из текста страницы (без сети — то же, что делает search_albums).
    fn search_html_albums(html: &str) -> Vec<(String, String)> {
        let mut out = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let mut rest = html;
        while let Some(a) = rest.find("class=\"albumList\"") {
            let (table, tail) = rest[a..].split_once("</table>").unwrap_or(("", ""));
            rest = &rest[rest.len() - tail.len()..];
            let mut rows = table;
            while let Some(t) = rows.find("<tr") {
                let row = &rows[t..];
                let len = row.find("</tr>").unwrap_or(0);
                if len == 0 {
                    break;
                }
                let (row, after) = row.split_at(len);
                rows = &rows[rows.len() - after.len()..];
                if row.contains("<th") {
                    continue;
                }
                for (href, text) in anchors(row) {
                    if text.is_empty() {
                        continue;
                    }
                    if let Some((album, None)) = album_path(href) {
                        if seen.insert(album.clone()) {
                            out.push((album, text));
                        }
                        break;
                    }
                }
            }
            if tail.is_empty() {
                break;
            }
        }
        out
    }

    #[test]
    fn album_and_track_urls() {
        assert_eq!(
            album_ref("https://downloads.khinsider.com/game-soundtracks/album/alfheim-2021"),
            Some(("alfheim-2021".into(), None))
        );
        assert_eq!(
            album_ref("https://downloads.khinsider.com/game-soundtracks/album/alfheim-2021/01.%20Jdun.mp3?src=x#y"),
            Some(("alfheim-2021".into(), Some("01.%20Jdun.mp3".into())))
        );
        // Чужой домен и не-альбом не пропускаются.
        assert_eq!(
            album_ref("https://evil.example.com/game-soundtracks/album/x"),
            None
        );
        assert_eq!(
            album_ref("https://downloads.khinsider.com/forums/index.php"),
            None
        );
        assert_eq!(
            track_page_url("alfheim-2021", "01.%20Jdun.mp3"),
            "https://downloads.khinsider.com/game-soundtracks/album/alfheim-2021/01.%20Jdun.mp3"
        );
    }

    #[test]
    fn file_urls_are_checked() {
        assert_eq!(
            safe_file_url(
                "https://lambda.vgmtreasurechest.com/soundtracks/a-2021/uq/01.%20Jdun.flac"
            ),
            Some(
                "https://lambda.vgmtreasurechest.com/soundtracks/a-2021/uq/01.%20Jdun.flac"
                    .to_string()
            )
        );
        assert_eq!(
            safe_file_url("http://66.94.121.191/ost/game/track.flac"),
            Some("http://66.94.121.191/ost/game/track.flac".to_string())
        );
        // Не http(s), локальные хосты, чужие пути и логины в адресе — отклоняются.
        assert_eq!(safe_file_url("ftp://host/soundtracks/a/track.flac"), None);
        assert_eq!(
            safe_file_url("https://127.0.0.1/soundtracks/a/track.flac"),
            None
        );
        assert_eq!(
            safe_file_url("https://10.1.2.3/soundtracks/a/track.flac"),
            None
        );
        assert_eq!(
            safe_file_url("https://192.168.1.5/soundtracks/a/track.flac"),
            None
        );
        assert_eq!(
            safe_file_url("https://localhost/soundtracks/a/track.flac"),
            None
        );
        assert_eq!(
            safe_file_url("https://user:pass@host.com/soundtracks/a/track.flac"),
            None
        );
        assert_eq!(safe_file_url("https://host.com/download/track.flac"), None);
        assert_eq!(safe_file_url("https://host.com/"), None);
    }

    #[test]
    fn cloudflare_pages_give_explicit_hint() {
        let hint = "Cloudflare блокирует прямой запрос — используйте расширение VGD в браузере";
        assert_eq!(cloudflare_block(403, "<html>Forbidden</html>"), Some(hint));
        assert_eq!(cloudflare_block(503, ""), Some(hint));
        assert_eq!(
            cloudflare_block(200, "<title>Just a moment...</title>"),
            Some(hint)
        );
        assert_eq!(
            cloudflare_block(200, "<html>... cf-mitigated: challenge ...</html>"),
            Some(hint)
        );
        assert_eq!(
            cloudflare_block(200, "<html>cf-chl-widget</html>"),
            Some(hint)
        );
        // Обычная страница альбома не считается блокировкой.
        assert_eq!(
            cloudflare_block(200, "<h2>Album</h2><table id=\"songlist\">"),
            None
        );
    }

    #[test]
    fn mmss_and_track_numbers() {
        assert_eq!(parse_mmss("2:54"), Some(174.0));
        assert_eq!(parse_mmss("1:02:03"), Some(3723.0));
        assert_eq!(parse_mmss("18.08 MB"), None);
        assert_eq!(parse_mmss("привет"), None);
        assert_eq!(strip_track_number("001 - Let's Begin!"), "Let's Begin!");
        assert_eq!(strip_track_number("01. Intro"), "Intro");
        assert_eq!(strip_track_number("99 Luftballons"), "99 Luftballons");
        assert_eq!(strip_track_number("42"), "42");
    }

    #[test]
    fn file_names_decode_and_encode() {
        assert_eq!(percent_decode("01.%20Jdun.mp3"), "01. Jdun.mp3");
        assert_eq!(percent_decode("Let%27s+Begin"), "Let's Begin");
        assert_eq!(percent_decode("01%2520Jdun"), "01%20Jdun");
        assert_eq!(urlencode("Jdun! Test"), "Jdun%21+Test");
    }
}
