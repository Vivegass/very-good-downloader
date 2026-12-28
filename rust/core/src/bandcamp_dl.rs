//! Bandcamp (bandcamp.com): треки и альбомы. Бесплатные ($0) и купленные релизы отдают
//! настоящий FLAC прямо со страницы скачивания; у остальных звук ищут обычные источники.
//! Подключён к резолверу ссылок (music.rs), к прямому пути треков (downloader/music_dl.rs)
//! и — быстрым поиском `/search` без ретраев — к авто-каскаду замены (`bandcamp` в SOURCES):
//! платный некуюпленный релиз отсекается по странице кандидата за секунды, превью не качается.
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
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use crate::music::{MusicList, Track};
use crate::settings::{MusicPreset, Settings};
use crate::i18n::tr;

/// Потолок одного поискового HTTP-запроса Bandcamp в каскаде, секунды: без ретраев,
/// чтобы платный релиз отваливался за 2–4 с, а не висел на повторах.
pub const SEARCH_TIMEOUT_SECS: u64 = 6;
/// Причина мгновенного пропуска в каскаде: релиз платный, не куплен и не $0.
/// Записывается в `CascadeAttempt` как есть (статус `skipped`).
pub fn paid_skip_reason() -> &'static str {
    tr(
        "релиз платный (не куплен и не $0)",
        "paid release (neither purchased nor $0)",
    )
}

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
    /// открытое превью `file["mp3-128"]` из data-tralbum: 100% родной эталон для
    /// `fingerprint` без единого лишнего запроса, когда платный релиз пойдёт
    /// искаться во FLAC по каскаду (Soulseek/IA/трекеры)
    pub preview_url: Option<String>,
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
    /// `current.minimum_price` из data-tralbum: 0.0 — релиз за пожертвование ($0).
    pub minimum_price: Option<f64>,
    pub tracks: Vec<TralbumTrack>,
}

impl Tralbum {
    /// FLAC доступен: есть страница скачивания (у $0 или купленного релиза).
    pub fn downloadable(&self) -> bool {
        self.download_page.is_some()
    }

    /// Релиз $0 или куплен на текущем аккаунте: страница бесплатного скачивания,
    /// ссылка `redownload` купленного релиза либо `minimum_price == 0.0`
    /// с разрешённой загрузкой. По этим признакам каскад решает за секунды,
    /// не качая превью платного релиза.
    pub fn free_or_purchased(&self) -> bool {
        self.free_download_page.is_some()
            || (self.purchased && self.download_page.is_some())
            || (self.minimum_price == Some(0.0) && self.download_page.is_some())
    }

    /// Скачивание разрешено в заданном контексте аккаунта: есть страница
    /// скачивания и либо релиз $0/куплен сам по себе, либо аккаунт активен и
    /// релиз подтверждён покупкой (`is_purchased`/redownload/коллекция).
    /// Одна кука входа без подтверждения покупки права на скачивание не даёт.
    pub fn downloadable_for(&self, account_active: bool) -> bool {
        self.downloadable()
            && (self.free_or_purchased() || (account_active && self.purchased))
    }
}

/// Цена из JSON (`current.minimum_price`): число или строка; пусто — `None`.
fn price_of(v: &Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_str().and_then(|s| s.trim().parse::<f64>().ok()))
        .filter(|p| p.is_finite() && *p >= 0.0)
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

/// Открытое превью трека из trackinfo: `file["mp3-128"]` (поток Bandcamp —
/// родной эталон, лежит рядом с остальными полями, запросов не стоит).
pub(crate) fn preview_of(tr: &Value) -> Option<String> {
    tr.get("file")?
        .get("mp3-128")
        .and_then(Value::as_str)
        .filter(|u| u.starts_with("http"))
        .map(String::from)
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
    // Куплен: флаг страницы или настоящая ссылка redownload в её адресе.
    // Слово «redownload» в тексте и общая download-ссылка покупкой не считаются.
    let purchased = v["is_purchased"].as_bool() == Some(true) || redownload_link(html);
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
                preview_url: preview_of(tr),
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
        minimum_price: price_of(&v["current"]["minimum_price"])
            .or_else(|| price_of(&v["minimum_price"])),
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

/// Настоящая ссылка redownload в HTML: `from=redownload` именно в адресе ссылки,
/// а не словом в тексте страницы (общая download-ссылка покупку не подтверждает).
fn redownload_link(html: &str) -> bool {
    let mut rest = html;
    while let Some(p) = rest.find("bandcamp.com/download?") {
        let at = &rest[p..];
        let end = at.find('"').unwrap_or(at.len());
        if at[..end].contains("from=redownload") {
            return true;
        }
        rest = &at[end..];
    }
    false
}

// ---------- HTTP ----------

/// Запрос с браузерным User-Agent и повторами при сбоях.
fn req(url: &str) -> crate::http::Request {
    crate::http::get(url).ua(UA).timeout(40).retries(2)
}

/// Быстрый запрос каскада: таймаут не дольше `SEARCH_TIMEOUT_SECS`, 0 ретраев —
/// мёртвый/медленный Bandcamp не должен задерживать остальные источники.
fn req_fast(url: &str, timeout_secs: u64) -> crate::http::Request {
    crate::http::get(url)
        .ua(UA)
        .timeout(timeout_secs.clamp(1, SEARCH_TIMEOUT_SECS))
        .retries(0)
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

/// Запрос с куками входа Bandcamp, только когда вход включён (`use_cookies`,
/// галочка `bc_acc`): выключенный переключатель не подмешивает identity.
/// Вход есть, а кук прочитать не удалось — предупреждение в журнал.
fn with_cookies_flag(
    r: crate::http::Request,
    use_cookies: bool,
    log: &dyn Fn(String),
) -> crate::http::Request {
    if !use_cookies {
        return r;
    }
    match crate::accounts::cookies_file("bandcamp").and_then(|f| cookie_header(&f)) {
        Some(c) => r.header("Cookie", &c),
        None => {
            if crate::accounts::logged_in("bandcamp") {
                log(tr("Bandcamp: в файле аккаунта нет кук — запрашиваю без входа.", "Bandcamp: no cookies in the account file — requesting without signing in.").into());
            }
            r
        }
    }
}

/// Тело ответа готового запроса; 404 — релиза нет.
fn fetch_req(r: crate::http::Request) -> Result<String, String> {
    let resp = r.send()?;
    if resp.status == 404 {
        return Err(tr("Bandcamp: страница не найдена (релиз удалён или ссылка неверная)", "Bandcamp: page not found (release removed or link is invalid)").into());
    }
    Ok(resp.text())
}

/// HTML страницы Bandcamp; `use_cookies` — вход Bandcamp включён (`bc_acc`).
pub(crate) fn fetch(
    url: &str,
    use_cookies: bool,
    log: &dyn Fn(String),
) -> Result<String, String> {
    fetch_req(with_cookies_flag(req(url), use_cookies, log))
}

/// Быстрый HTML каскада: таймаут/ретраи из `req_fast`, куки — по `use_cookies`.
pub(crate) fn fetch_fast(
    url: &str,
    use_cookies: bool,
    timeout_secs: u64,
    log: &dyn Fn(String),
) -> Result<String, String> {
    fetch_req(with_cookies_flag(
        req_fast(url, timeout_secs),
        use_cookies,
        log,
    ))
}

// ---------- поиск в каскаде (/search) ----------

/// Карточка выдачи `/search`: ссылка на трек или альбом, название, исполнитель
/// и длительность, если карточка её показала.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SearchCandidate {
    pub url: String,
    pub title: String,
    pub artist: String,
    pub duration: Option<f64>,
}

/// Поисковый URL Bandcamp: `https://bandcamp.com/search?q=…&item_type=t`
/// (query — исполнитель и название одной строкой, закодирован).
pub fn search_url(query: &str) -> String {
    format!(
        "https://{HOST}/search?q={}&item_type=t",
        crate::query::encode_query_component(query.trim())
    )
}

/// Быстрый поиск кандидатов в каскаде: один запрос без ретраев и с таймаутом
/// не дольше `SEARCH_TIMEOUT_SECS`; куки — только по `use_cookies` (`bc_acc`).
pub fn search_candidates(
    query: &str,
    use_cookies: bool,
    timeout_secs: u64,
    log: &dyn Fn(String),
) -> Result<Vec<SearchCandidate>, String> {
    let html = fetch_fast(&search_url(query), use_cookies, timeout_secs, log)?;
    Ok(parse_search_results(&html))
}

/// Текст без тегов и HTML-сущностей (для заголовка и автора карточки выдачи).
fn strip_tags(s: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    attr_unescape(&out)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Все `(href, текст ссылки)` фрагмента — в порядке следования.
fn hrefs_in(html: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = html;
    while let Some(i) = rest.find("href=") {
        let after = &rest[i + 5..];
        let Some(q) = after.chars().next().filter(|c| *c == '"' || *c == '\'') else {
            rest = after;
            continue;
        };
        let Some(endq) = after[1..].find(q) else {
            break;
        };
        let url = attr_unescape(&after[1..=endq]);
        let tail = &after[endq + 2..];
        let text = match tail.find('>') {
            Some(gt) => {
                let t = &tail[gt + 1..];
                let stop = t.find("</a>").unwrap_or_else(|| t.len().min(200));
                strip_tags(&t[..stop])
            }
            None => String::new(),
        };
        out.push((url, text));
        rest = tail;
    }
    out
}

/// Длительность «м:сс» из карточки выдачи (блок времени), если там есть.
fn duration_in(chunk: &str) -> Option<f64> {
    let chars: Vec<char> = chunk.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_ascii_digit() {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == ':') {
                i += 1;
            }
            let token: String = chars[start..i].iter().collect();
            let token = token.trim_matches(':');
            if token.contains(':') {
                if let Some(d) = parse_mmss(token).filter(|d| *d > 0.0) {
                    return Some(d);
                }
            }
            continue;
        }
        i += 1;
    }
    None
}

/// Ссылка ведёт на трек или альбом Bandcamp (абсолютная или относительная).
fn is_release_url(u: &str) -> bool {
    let u = u.trim();
    (u.contains("/track/") || u.contains("/album/"))
        && (u.starts_with('/') || u.contains("bandcamp.com"))
}

/// Ссылка карточки → чистая абсолютная (без фрагмента).
fn clean_release_url(u: &str) -> String {
    let abs = absolute_url(&format!("https://{HOST}"), u.trim());
    abs.split('#').next().unwrap_or(&abs).to_string()
}

/// Человекочитаемое название из последнего сегмента ссылки (резерв заголовка).
fn slug_title(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    path.trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("")
        .replace(['-', '_'], " ")
}

/// Исполнитель по поддомену ссылки (`artist.bandcamp.com` → «artist»).
fn host_artist(url: &str) -> String {
    let host = url
        .split("://")
        .nth(1)
        .and_then(|r| r.split(['/', '?', '#']).next())
        .unwrap_or("");
    host.strip_suffix(".bandcamp.com")
        .unwrap_or("")
        .replace('-', " ")
}

/// Исполнитель карточки: ссылка автора в блоке `subhead` или после «by»;
/// нет такой — поддомен ссылки релиза.
fn artist_in_chunk(chunk: &str, url: &str) -> String {
    let first_text = |s: &str| {
        hrefs_in(s)
            .into_iter()
            .find(|(_, t)| !t.is_empty())
            .map(|(_, t)| t)
    };
    for marker in ["subhead", "byartist"] {
        if let Some(i) = chunk.find(marker) {
            if let Some(a) = first_text(&chunk[i..]).filter(|a| !a.is_empty()) {
                return a;
            }
        }
    }
    for marker in ["by <a", "by<a"] {
        if let Some(i) = chunk.find(marker) {
            if let Some(a) = first_text(&chunk[i..]).filter(|a| !a.is_empty()) {
                return a;
            }
        }
    }
    host_artist(url)
}

/// Один кандидат из карточки выдачи (фрагмент вокруг `.searchresult`).
fn candidate_from_chunk(chunk: &str) -> Option<SearchCandidate> {
    let links: Vec<(String, String)> = hrefs_in(chunk)
        .into_iter()
        .filter(|(u, _)| is_release_url(u))
        .collect();
    let (url, title) = links
        .iter()
        .find(|(_, t)| !t.is_empty())
        .cloned()
        .or_else(|| links.into_iter().next())?;
    let url = clean_release_url(&url);
    let title = if title.is_empty() {
        slug_title(&url)
    } else {
        title
    };
    Some(SearchCandidate {
        artist: artist_in_chunk(chunk, &url),
        title,
        duration: duration_in(chunk),
        url,
    })
}

/// Разобрать выдачу `/search?q=…&item_type=t`: карточки `.searchresult` со
/// ссылками на `/track/` или `/album/`, без дублей по ссылке (обложка и заголовок
/// карточки ведут на один адрес). Нет разметки карточек — общий проход по всем
/// ссылкам страницы.
pub fn parse_search_results(html: &str) -> Vec<SearchCandidate> {
    let mut out: Vec<SearchCandidate> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let add = |cand: SearchCandidate,
               out: &mut Vec<SearchCandidate>,
               seen: &mut std::collections::HashSet<String>| {
        if !cand.url.is_empty() && seen.insert(cand.url.trim_end_matches('/').to_string()) {
            out.push(cand);
        }
    };
    if html.contains("searchresult") {
        let mut rest = html;
        while let Some(pos) = rest.find("searchresult") {
            let from = pos + "searchresult".len();
            let next = rest[from..]
                .find("searchresult")
                .map(|i| from + i)
                .unwrap_or(rest.len());
            let end = next.min(pos.saturating_add(8000)).max(from);
            if let Some(cand) = candidate_from_chunk(&rest[pos..end]) {
                add(cand, &mut out, &mut seen);
            }
            if end <= pos {
                break;
            }
            rest = &rest[end..];
        }
    }
    if out.is_empty() {
        for (u, title) in hrefs_in(html) {
            if !is_release_url(&u) {
                continue;
            }
            let url = clean_release_url(&u);
            let title = if title.is_empty() {
                slug_title(&url)
            } else {
                title
            };
            add(
                SearchCandidate {
                    artist: host_artist(&url),
                    title,
                    duration: None,
                    url,
                },
                &mut out,
                &mut seen,
            );
        }
    }
    out
}

/// Длительность совпала в пределах `±4` с (обе известны); неизвестная — не судим.
pub fn duration_ok(want: Option<f64>, cand: Option<f64>) -> bool {
    match (want, cand) {
        (Some(a), Some(b)) => a > 0.0 && b > 0.0 && (a - b).abs() <= 4.0,
        _ => true,
    }
}

/// Лучшие кандидаты выдачи под нужный трек: фильтр `music::matches`, без дублей,
/// максимум ТОП-2 — дальше каскад проверяет страницы именно этих (платные
/// отсекаются мгновенно, см. `PAID_SKIP_REASON`).
pub fn pick_search_candidates(want: &Track, cands: &[SearchCandidate]) -> Vec<SearchCandidate> {
    let mut seen = std::collections::HashSet::new();
    cands
        .iter()
        .filter(|c| {
            !c.url.is_empty()
                && seen.insert(c.url.trim_end_matches('/').to_string())
                && crate::music::matches(want, &c.title, &c.artist, c.duration)
        })
        .take(2)
        .cloned()
        .collect()
}

/// Трек релиза-кандидата под нужный: одиночный трек — он сам; в альбоме — по
/// `music::matches` (исполнитель релиза), затем по точному названию.
pub fn matching_track<'a>(t: &'a Tralbum, want: &Track) -> Option<&'a TralbumTrack> {
    if t.tracks.len() <= 1 {
        return t.tracks.first();
    }
    t.tracks
        .iter()
        .find(|tr| crate::music::matches(want, &tr.title, &t.artist, tr.duration))
        .or_else(|| {
            t.tracks.iter().find(|tr| {
                !tr.title.is_empty()
                    && crate::music::normalize(&tr.title) == crate::music::normalize(&want.title)
            })
        })
}

// ---------- коллекция купленного ----------

/// Потолок одной страницы коллекции и предел числа страниц: даже кривой
/// `more_available` не затянет загрузку в бесконечность.
const COLLECTION_PAGE: usize = 100;
const COLLECTION_MAX_PAGES: usize = 40;
/// Таймаут одного запроса коллекции, секунды (0 ретраев — бюджет задачи).
const COLLECTION_TIMEOUT_SECS: u64 = 8;
/// Общий бюджет загрузки коллекции, секунды: даже многостраничная коллекция
/// не занимает поток дольше этого.
const COLLECTION_BUDGET_SECS: u64 = 20;
/// Авторизованные точки Bandcamp: страница аккаунта (id фаната) и API коллекции.
const FAN_PAGE: &str = "https://bandcamp.com/";
const COLLECTION_URL: &str = "https://bandcamp.com/api/fancollection/1/collection_items";

/// Что именно куплено на аккаунте: отдельный трек или альбом целиком.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum OwnedKind {
    #[default]
    Track,
    Album,
}

/// Позиция коллекции Bandcamp: подтверждение покупки на текущем аккаунте.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct OwnedItem {
    pub(crate) url: String,
    pub(crate) title: String,
    pub(crate) artist: String,
    pub(crate) album: Option<String>,
    pub(crate) kind: OwnedKind,
}

impl OwnedItem {
    /// Позиция из JSON коллекции; `extra` — весь ответ страницы (контекст альбома).
    fn parse(v: &Value, extra: &Value) -> Option<Self> {
        let url = v["item_url"].as_str()?.trim().to_string();
        if url.is_empty() {
            return None;
        }
        let kind = match v["item_type"].as_str() {
            Some("album") | Some("a") => OwnedKind::Album,
            _ => OwnedKind::Track,
        };
        let nonempty = |s: &str| (!s.trim().is_empty()).then(|| s.trim().to_string());
        let title = v["item_title"].as_str().and_then(nonempty).unwrap_or_default();
        let artist = v["band_name"].as_str().and_then(nonempty).unwrap_or_default();
        let album = v["album_title"]
            .as_str()
            .and_then(nonempty)
            .or_else(|| extra["album_title"].as_str().and_then(nonempty));
        Some(Self {
            url,
            title,
            artist,
            album,
            kind,
        })
    }
}

/// Ключ сравнения ссылок: без хвостового слэша, в нижнем регистре.
fn url_key(u: &str) -> String {
    u.trim().trim_end_matches('/').to_ascii_lowercase()
}

/// Значение куки `identity` из заголовка Cookie (`имя=значение; …`) — ключ аккаунта.
fn identity_of(cookie: &str) -> Option<&str> {
    cookie.split(';').find_map(|pair| {
        let (name, value) = pair.trim().split_once('=')?;
        (name == "identity" && !value.is_empty()).then_some(value)
    })
}

/// Кэш коллекции по аккаунтам (ключ — identity): параллельные треки одной задачи
/// делят готовый индекс, разные аккаунты не смешиваются.
#[derive(Default)]
struct CollectionCache {
    accounts: Mutex<HashMap<String, Arc<Vec<OwnedItem>>>>,
}

impl CollectionCache {
    /// Индекс коллекции аккаунта. Без `enabled` или куки с identity запросов
    /// ноль. Первый вызов грузит страницы, параллельные ждут его и получают
    /// тот же `Arc`; неудачная/неполная загрузка не запоминается как пустая.
    fn index<F>(
        &self,
        enabled: bool,
        cookie: Option<&str>,
        cancelled: impl Fn() -> bool,
        mut fetch: F,
    ) -> Arc<Vec<OwnedItem>>
    where
        F: FnMut(&str, &str, Option<&Value>, u64) -> Result<String, ()>,
    {
        if !enabled {
            return Arc::new(Vec::new());
        }
        let Some(cookie) = cookie.filter(|c| !c.trim().is_empty()) else {
            return Arc::new(Vec::new());
        };
        let Some(identity) = identity_of(cookie) else {
            return Arc::new(Vec::new());
        };
        let mut accounts = self.accounts.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(items) = accounts.get(identity) {
            return items.clone();
        }
        let (items, complete) = load_collection_pages(cookie, &cancelled, &mut fetch);
        let items = Arc::new(items);
        if complete {
            accounts.insert(identity.to_string(), items.clone());
        }
        items
    }
}

/// Общий на процесс индекс: переиспользуется всеми треками задачи.
fn shared_collection() -> &'static CollectionCache {
    static SHARED: OnceLock<CollectionCache> = OnceLock::new();
    SHARED.get_or_init(CollectionCache::default)
}

/// Коллекция активного аккаунта через общий индекс. `cookie` — заголовок Cookie
/// из файла аккаунта, `cancelled` — отмена задачи; без них запросов ноль.
pub(crate) fn load_collection(
    active: bool,
    cookie: Option<&str>,
    cancelled: impl Fn() -> bool,
) -> Arc<Vec<OwnedItem>> {
    shared_collection().index(active, cookie, cancelled, |url, header, body, timeout| {
        let req = match body {
            Some(body) => crate::http::post(url).json_body(body),
            None => crate::http::get(url),
        };
        req.ua(UA)
            .header("Cookie", header)
            .timeout(timeout)
            .retries(0)
            .send()
            .map(|r| r.text())
            .map_err(|_| ())
    })
}

/// Страницы коллекции: id фаната со страницы аккаунта, затем POST collection_items
/// с курсором. Дедуп по ссылке, защита от зацикливания курсора и лимит страниц.
/// `(позиции, полная загрузка)`; любой сбой — «неизвестно» (пусто, не полная).
fn load_collection_pages<F>(
    cookie: &str,
    cancelled: &impl Fn() -> bool,
    fetch: &mut F,
) -> (Vec<OwnedItem>, bool)
where
    F: FnMut(&str, &str, Option<&Value>, u64) -> Result<String, ()>,
{
    if cancelled() {
        return (Vec::new(), false);
    }
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(COLLECTION_BUDGET_SECS);
    let Ok(fan_html) = fetch(FAN_PAGE, cookie, None, COLLECTION_TIMEOUT_SECS) else {
        return (Vec::new(), false);
    };
    let Some(fan_id) = fan_id_of(&fan_html) else {
        return (Vec::new(), false);
    };
    let mut items = Vec::new();
    let mut seen = HashSet::new();
    let mut tokens = HashSet::new();
    let mut token = String::new();
    for _ in 0..COLLECTION_MAX_PAGES {
        if cancelled() {
            return (Vec::new(), false);
        }
        let Some(timeout) = collection_timeout_left(deadline) else {
            return (Vec::new(), false);
        };
        let body = serde_json::json!({
            "fan_id": fan_id,
            "older_than_token": token,
            "count": COLLECTION_PAGE,
        });
        let Ok(text) = fetch(COLLECTION_URL, cookie, Some(&body), timeout) else {
            return (Vec::new(), false);
        };
        let Ok(page) = serde_json::from_str::<Value>(&text) else {
            return (Vec::new(), false);
        };
        let Some(rows) = page["items"].as_array() else {
            return (Vec::new(), false);
        };
        for row in rows {
            let Some(item) = OwnedItem::parse(row, &page) else {
                continue;
            };
            let key = url_key(&item.url);
            if !key.is_empty() && seen.insert(key) {
                items.push(item);
            }
        }
        if page["more_available"].as_bool() != Some(true) {
            return (items, true);
        }
        let next = page["last_token"].as_str().unwrap_or("").trim().to_string();
        // Пустой или уже виденный курсор: дальше те же страницы по кругу.
        if next.is_empty() || !tokens.insert(next.clone()) {
            return (items, true);
        }
        token = next;
    }
    (items, true)
}

/// Сколько секунд осталось от бюджета коллекции (1..=`COLLECTION_TIMEOUT_SECS`).
fn collection_timeout_left(deadline: std::time::Instant) -> Option<u64> {
    let left = deadline
        .saturating_duration_since(std::time::Instant::now())
        .as_secs();
    (left > 0).then(|| left.clamp(1, COLLECTION_TIMEOUT_SECS))
}

/// id фаната из страницы аккаунта: `<script data-fan="{…}">` (JSON в HTML-атрибуте).
fn fan_id_of(html: &str) -> Option<u64> {
    let raw = attr(html, "data-fan")?;
    let v: Value = serde_json::from_str(&attr_unescape(raw)).ok()?;
    v["id"].as_u64().or_else(|| v["fan_id"].as_u64())
}

/// Маршрут Bandcamp на один трек: кука входа, индекс коллекции, уже подтверждённый
/// купленный релиз и отсечённые платные страницы.
#[derive(Default)]
pub(crate) struct BandcampRoute {
    cookie: Option<String>,
    owned: Arc<Vec<OwnedItem>>,
    loaded: bool,
    /// Подтверждённый коллекцией релиз под текущий трек: (страница, разбор).
    prepared: Option<(String, Tralbum)>,
    /// Платные некуюпленные страницы: поздний yt-dlp-фоллбэк их не повторяет.
    rejected: HashSet<String>,
}

impl BandcampRoute {
    pub(crate) fn new(cookie: Option<String>, owned: Arc<Vec<OwnedItem>>) -> Self {
        Self {
            cookie,
            owned,
            loaded: false,
            prepared: None,
            rejected: HashSet::new(),
        }
    }

    pub(crate) fn cookie(&self) -> Option<&str> {
        self.cookie.as_deref()
    }

    pub(crate) fn owned_loaded(&self) -> bool {
        self.loaded
    }

    pub(crate) fn set_owned(&mut self, owned: Arc<Vec<OwnedItem>>) {
        self.owned = owned;
        self.loaded = true;
    }

    /// Подтверждённый коллекцией релиз под текущий трек (страница и разбор).
    pub(crate) fn prepared_release(&self) -> Option<(String, Tralbum)> {
        self.prepared.clone()
    }

    /// Разбор страницы кандидата до любых действий со звуком: платный некуюпленный
    /// релиз сразу отсекается (и помечается, чтобы фоллбэк его не повторял).
    /// `stream_of` вытаскивает превью/поток из trackinfo и вызывается только после
    /// проверки прав.
    pub(crate) fn parse_candidate(
        &mut self,
        page: &str,
        html: &str,
        stream_of: impl Fn(&Value) -> Option<String>,
    ) -> Result<Tralbum, String> {
        let mut t = parse_tralbum(html).ok_or_else(|| {
            "Bandcamp: страница не похожа на трек или альбом (удалён, закрыт или не тот адрес)"
                .to_string()
        })?;
        let owned = self.owns(page, &t);
        let paid = t.minimum_price.is_some_and(|p| p > 0.0);
        let free = t.free_download_page.is_some() || t.minimum_price == Some(0.0);
        if paid && !free && !owned && !t.purchased {
            self.rejected.insert(url_key(page));
            return Err(paid_skip_reason().to_string());
        }
        if owned {
            // Коллекция аккаунта подтверждает покупку этой страницы.
            t.purchased = true;
        }
        if let Some(v) = json_attr(html, "data-tralbum") {
            for (i, track) in t.tracks.iter_mut().enumerate() {
                if track.preview_url.is_none() {
                    track.preview_url = v["trackinfo"].get(i).and_then(&stream_of);
                }
            }
        }
        Ok(t)
    }

    /// Куплен ли релиз страницы: сама страница в коллекции, её альбом или её трек.
    fn owns(&self, page: &str, t: &Tralbum) -> bool {
        let key = url_key(page);
        let artist = crate::music::normalize(&t.artist);
        let title = crate::music::normalize(&t.title);
        let album = crate::music::normalize(t.album.as_deref().unwrap_or(""));
        self.owned.iter().any(|item| {
            if url_key(&item.url) == key {
                return true;
            }
            // Дальше покупку подтверждает альбом/трек коллекции: без исполнителя
            // одного названия мало.
            if artist.is_empty() || crate::music::normalize(&item.artist) != artist {
                return false;
            }
            match item.kind {
                OwnedKind::Album => {
                    let it = crate::music::normalize(&item.title);
                    (t.album_page && !title.is_empty() && it == title)
                        || (!album.is_empty() && it == album)
                }
                OwnedKind::Track => {
                    t.tracks
                        .iter()
                        .any(|tr| !tr.url.is_empty() && url_key(&tr.url) == url_key(&item.url))
                        || (!title.is_empty() && crate::music::normalize(&item.title) == title)
                }
            }
        })
    }

    /// Поднять уже включённый bandcamp на 0 в lossless-порядке High/HiRes, если
    /// трек (или его альбом) подтверждён коллекцией. Строгий пользовательский
    /// порядок и lossy-проход не трогаются; остальные источники сохраняют порядок.
    pub(crate) fn promote(
        &mut self,
        order: &mut Vec<&'static str>,
        preset: MusicPreset,
        strict: bool,
        lossless: bool,
        want: &Track,
        mut fetch: impl FnMut(&str, u64) -> Result<Tralbum, String>,
    ) {
        self.prepared = None;
        if strict || !lossless || !matches!(preset, MusicPreset::High | MusicPreset::HiRes) {
            return;
        }
        if !order.iter().any(|k| *k == "bandcamp") {
            return;
        }
        let Some(item) = self.owned_for(want).cloned() else {
            return;
        };
        let Ok(t) = fetch(&item.url, COLLECTION_TIMEOUT_SECS) else {
            return;
        };
        let title = crate::music::normalize(&want.title);
        let member = crate::bandcamp_dl::matching_track(&t, want).is_some_and(|m| {
            t.tracks.len() > 1 || title.is_empty() || crate::music::normalize(&m.title) == title
        });
        if !member {
            return;
        }
        if let Some(pos) = order.iter().position(|k| *k == "bandcamp") {
            let item = order.remove(pos);
            order.insert(0, item);
        }
        self.prepared = Some((item.url, t));
    }

    /// Купленная позиция под трек: сам трек или альбом, в который он входит.
    /// Совпадения одного названия мало — исполнитель тоже должен совпасть.
    fn owned_for(&self, want: &Track) -> Option<&OwnedItem> {
        let artist = crate::music::normalize(&want.artist);
        let title = crate::music::normalize(&want.title);
        let album = crate::music::normalize(&want.album);
        if artist.is_empty() {
            return None; // одного названия для покупки мало
        }
        self.owned.iter().find(|item| {
            if crate::music::normalize(&item.artist) != artist {
                return false;
            }
            match item.kind {
                OwnedKind::Album => {
                    !album.is_empty() && crate::music::normalize(&item.title) == album
                }
                OwnedKind::Track => {
                    (!title.is_empty() && crate::music::normalize(&item.title) == title)
                        || (!album.is_empty()
                            && item
                                .album
                                .as_deref()
                                .is_some_and(|a| crate::music::normalize(a) == album))
                }
            }
        })
    }

    /// Страница для позднего yt-dlp-фоллбэка: `None`, если релиз уже отсечён как платный.
    pub(crate) fn fallback_page(&self, page: &str) -> Option<String> {
        (!self.rejected.contains(&url_key(page))).then(|| page.to_string())
    }
}

// ---------- резолвер списков (music.rs) ----------

/// Список треков по ссылке Bandcamp (трек, альбом или страница скачивания).
/// Страница скачивания сама треков не содержит — список берём со страницы релиза
/// (`page_url` внутри data-blob).
pub fn resolve_list(url: &str, _s: &Settings, log: &dyn Fn(String)) -> Result<MusicList, String> {
    let u = url.to_ascii_lowercase();
    let page = if u.contains("bandcamp.com/download") {
        let html = fetch(url, true, log)?;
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
    let html = fetch(url, true, log)?;
    parse_tralbum(&html).ok_or_else(|| {
        "Bandcamp: страница не похожа на трек или альбом (удалён, закрыт или не тот адрес)".into()
    })
}

/// Быстрая загрузка страницы кандидата каскада: не дольше 6 с и без ретраев,
/// куки входа — только если `use_cookies` (галочка `bc_acc` и вход есть).
pub fn fetch_tralbum_fast(
    url: &str,
    use_cookies: bool,
    timeout_secs: u64,
    log: &dyn Fn(String),
) -> Result<Tralbum, String> {
    let html = fetch_fast(url, use_cookies, timeout_secs, log)?;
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
                // mp3-128 из data-tralbum — эталон шага 1 для fingerprint, без сети.
                preview_url: tt.preview_url.clone(),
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
        // mp3-128 из data-tralbum — эталон шага 1 для fingerprint, без сети.
        preview_url: tt.preview_url.clone(),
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
    download_flac_inner(t, dir, pick_title, log, true, false)
}

/// Скачивание каскада: страница скачивания — быстрым запросом (≤6 с, без ретраев),
/// куки входа — только по `use_cookies` (галочка `bc_acc`).
pub fn download_flac_fast(
    t: &Tralbum,
    dir: &Path,
    pick_title: Option<&str>,
    log: &dyn Fn(String),
    use_cookies: bool,
) -> Result<std::path::PathBuf, String> {
    download_flac_inner(t, dir, pick_title, log, use_cookies, true)
}

/// Путь временной папки Bandcamp рядом с `dir`: там лежит скачанный файл и
/// распакованный из ZIP трек. Создаётся внутри `download_flac*`, убирает её
/// вызывающий — через `TmpGuard` (файл-результат сначала переносится в `dst`).
pub fn tmp_dir(dir: &Path) -> PathBuf {
    dir.join(".bandcamp_tmp")
}

/// RAII-уборка временной папки Bandcamp: пока guard жив, папка существует; как
/// только уходит (успех, ошибка, скип или отмена) — `remove_dir_all`, ошибки
/// молча игнорируются. Guard берёт ВЫЗЫВАЮЩИЙ (`music_bandcamp_tralbum`), не
/// `download_flac_inner` — там файл-результат ещё возвращается вызывающему.
pub struct TmpGuard {
    dir: PathBuf,
}

impl TmpGuard {
    /// Захватить временную папку у `dir` (существующий мусор прошлых запусков
    /// подчистится в `Drop`).
    pub fn take(dir: &Path) -> Self {
        Self { dir: tmp_dir(dir) }
    }
}

impl Drop for TmpGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn download_flac_inner(
    t: &Tralbum,
    dir: &Path,
    pick_title: Option<&str>,
    log: &dyn Fn(String),
    use_cookies: bool,
    fast: bool,
) -> Result<std::path::PathBuf, String> {
    // Транспорт подставляется: страница скачивания (быстро/обычно, с куками или нет)
    // и сам файл. Логика разбора и распаковки живёт в download_using.
    let fetch_page = |page: &str| {
        if fast {
            fetch_fast(page, use_cookies, SEARCH_TIMEOUT_SECS, log)
        } else if use_cookies {
            fetch(page, true, log)
        } else {
            fetch_req(req(page))
        }
    };
    let download = |url: &str, dst: &Path| {
        with_cookies_flag(
            crate::http::get(url).ua(UA).timeout(1800).retries(2),
            use_cookies,
            log,
        )
        .download(dst)
    };
    download_using(t, dir, pick_title, log, fetch_page, download)
}

/// Скачивание релиза через подставной транспорт: `fetch_page` отдаёт HTML страницы
/// скачивания, `download` пишет файл по ссылке и возвращает HTTP-код. Разбор
/// data-blob, выбор lossless-формата, распаковка ZIP и проверка сигнатуры файла —
/// здесь, одна реализация и для боевого пути, и для тестов.
fn download_using<F, D>(
    t: &Tralbum,
    dir: &Path,
    pick_title: Option<&str>,
    log: &dyn Fn(String),
    fetch_page: F,
    download: D,
) -> Result<std::path::PathBuf, String>
where
    F: FnOnce(&str) -> Result<String, String>,
    D: FnOnce(&str, &Path) -> Result<u16, String>,
{
    let Some(page) = &t.download_page else {
        return Err(tr(
            "Bandcamp: у релиза нет страницы скачивания (не $0 и не куплен)",
            "Bandcamp: release has no download page (neither $0 nor purchased)",
        )
        .into());
    };
    let html = fetch_page(page)?;
    let file_url = parse_download_url(&html)
        .ok_or("Bandcamp: на странице скачивания нет lossless-формата (только mp3)")?;
    let ext = ext_of(&file_url);
    let zip = file_url.contains("/download/album");
    let tmp = tmp_dir(dir);
    std::fs::create_dir_all(&tmp).map_err(|e| {
        crate::tr_format!(
            "Bandcamp: не создать папку: {}",
            "Bandcamp: couldn't create folder: {}",
            e
        )
    })?;
    let dst = tmp.join(format!("bandcamp-{}.{}", stamp(), ext));
    log(format!(
        "Bandcamp: качаю {} с {}{}",
        format_name(ext),
        crate::http::host(&file_url),
        if zip { " (ZIP альбома)" } else { "" }
    ));
    let status = download(&file_url, &dst)?;
    if status != 200 {
        let _ = std::fs::remove_file(&dst);
        return Err(crate::tr_format!(
            "Bandcamp: файл отдал код {}",
            "Bandcamp: file request returned {}",
            status
        ));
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
        std::fs::File::open(zip_path).map_err(|e| {
        crate::tr_format!(
            "Bandcamp: не открыть архив: {}",
            "Bandcamp: couldn't open archive: {}",
            e
        )
    })?;
    let mut a = zip::ZipArchive::new(f).map_err(|e| {
        crate::tr_format!(
            "Bandcamp: архив не читается: {}",
            "Bandcamp: archive can't be read: {}",
            e
        )
    })?;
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
        return Err(tr(
            "Bandcamp: в архиве нет FLAC-файлов",
            "Bandcamp: no FLAC files in the archive",
        )
        .into());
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
        .map_err(|e| {
            crate::tr_format!(
                "Bandcamp: архив не читается: {}",
                "Bandcamp: archive can't be read: {}",
                e
            )
        })?;
    let name = entry
        .enclosed_name()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .ok_or("Bandcamp: странное имя файла в архиве")?;
    let dst = dir.join(crate::sort::safe_name(&name, 150));
    let mut w = std::fs::File::create(&dst)
        .map_err(|e| {
            crate::tr_format!(
                "Bandcamp: не записать {}: {}",
                "Bandcamp: couldn't write {}: {}",
                dst.display(),
                e
            )
        })?;
    std::io::copy(&mut entry, &mut w)
        .map_err(|e| {
            crate::tr_format!(
                "Bandcamp: не распаковать архив: {}",
                "Bandcamp: couldn't extract archive: {}",
                e
            )
        })?;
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
        Err(crate::tr_format!(
            "Bandcamp: файл не похож на {}",
            "Bandcamp: file doesn't look like {}",
            ext
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn collection_item(kind: &str, slug: &str) -> Value {
        serde_json::json!({"item_type":kind, "item_title":slug, "band_name":"Artist",
            "item_url":format!("https://artist.bandcamp.com/{kind}/{slug}")})
    }

    #[test]
    fn bandcamp_owned_collection_requires_enabled_identity() {
        let cache = CollectionCache::default();
        let mut requests = Vec::new();
        for (enabled, cookie) in [(false, "identity=A"), (true, "other=A"), (true, "identity=A")] {
            cache.index(enabled, Some(cookie), || false, |url, header, body, _| {
                requests.push((url.to_owned(), header.to_owned()));
                if let Some(body) = body {
                    assert_eq!(body["fan_id"], 7);
                    Ok(r#"{"items":[],"more_available":false}"#.into())
                } else {
                    Ok(r#"<script data-fan="{&quot;id&quot;:7}"></script>"#.into())
                }
            });
            if !enabled || cookie == "other=A" {
                assert!(requests.is_empty());
            }
        }
        assert_eq!(requests.len(), 2);
        assert!(requests[1].0.ends_with("/collection_items"));
        assert!(requests.iter().all(|(_, header)| header == "identity=A"));
    }

    #[test]
    fn bandcamp_owned_collection_pages_once_per_account() {
        let cache = CollectionCache::default();
        let calls = std::sync::atomic::AtomicUsize::new(0);
        let load = |cookie: &str| cache.index(true, Some(cookie), || false, |_, header, body, _| {
            calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            assert_eq!(header, cookie);
            let Some(body) = body else {
                return Ok(r#"<script data-fan="{&quot;id&quot;:1}"></script>"#.into());
            };
            let first = collection_item("track", "first");
            let items = if body["older_than_token"] == "next" {
                vec![first, collection_item("track", "second")]
            } else { vec![first] };
            Ok(serde_json::json!({"items":items, "last_token":"next","more_available":true}).to_string())
        });
        std::thread::scope(|s| {
            let a = s.spawn(|| load("identity=A"));
            let b = load("identity=A");
            assert!(std::sync::Arc::ptr_eq(&a.join().unwrap(), &b));
            assert_eq!(b.len(), 2);
            assert!(b[1].url.ends_with("/second"));
        });
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 3);
        let b = cache.index(true, Some("identity=B"), || false, |_, header, _, _| {
            assert_eq!(header, "identity=B");
            Err(())
        });
        assert!(b.is_empty());
    }

    fn owned_route(kind: &str, slug: &str) -> BandcampRoute {
        let item = OwnedItem::parse(&collection_item(kind, slug), &Value::Null).unwrap();
        BandcampRoute::new(Some("identity=A".into()), vec![item].into())
    }

    #[test]
    fn bandcamp_owned_track_or_album_member_goes_first() {
        for preset in [MusicPreset::High, MusicPreset::HiRes] {
            for (kind, slug) in [("track","song"), ("album","record")] {
                let mut route = owned_route(kind, slug);
                let mut order = vec!["netease","ia","bandcamp"];
                let mut want = Track { artist:"Artist".into(), title:"song".into(), album:"record".into(), ..Default::default() };
                let page = format!("https://artist.bandcamp.com/{kind}/{slug}");
                let mut fetch = |url: &str, _: u64| {
                    assert_eq!(url, page);
                    Ok(Tralbum { artist:"Artist".into(), album_page:kind=="album",
                        tracks:vec![TralbumTrack { title:"song".into(), ..Default::default() }], ..Default::default() })
                };
                route.promote(&mut order, preset, false, true, &want, &mut fetch);
                assert_eq!(order, ["bandcamp","netease","ia"]);
                assert_eq!(route.prepared.as_ref().unwrap().0, page);
                let mut other = vec!["ia","bandcamp"];
                want.artist = "Other".into();
                route.promote(&mut other, preset, false, true, &want, &mut fetch);
                assert_eq!(other, ["ia","bandcamp"]);
            }
        }
    }

    #[test]
    fn bandcamp_owned_preserves_custom_lossy_and_unknown_order() {
        let want = Track { artist:"Artist".into(), title:"song".into(), ..Default::default() };
        for (preset, strict, lossless) in [(MusicPreset::Custom,false,true),(MusicPreset::High,true,true),
            (MusicPreset::Medium,false,false),(MusicPreset::HiRes,false,false)] {
            let mut order = vec!["ia","bandcamp"];
            owned_route("track","song").promote(&mut order, preset, strict, lossless, &want, |_,_| panic!());
            assert_eq!(order, ["ia","bandcamp"]);
        }
        let cache = CollectionCache::default();
        let missing = cache.index(true,Some("identity=A"),|| false, |_,_,_,_| Err(()));
        for mut route in [BandcampRoute::new(None,missing), owned_route("track","different")] {
            let mut order = vec!["ia","bandcamp"];
            route.promote(&mut order,MusicPreset::High,false,true,&want, |_,_| panic!());
            assert_eq!(order, ["ia","bandcamp"]);
            assert!(route.prepared.is_none());
            assert!(route.rejected.is_empty());
        }
    }

    #[test]
    fn bandcamp_owned_paid_skip_precedes_stream_and_download() {
        let page = "https://paidartist.bandcamp.com/track/paid-song";
        let html = PAID_HTML.replace("&quot;track_num&quot;", "&quot;file&quot;:{&quot;mp3-128&quot;:&quot;https://example.test/preview&quot;},&quot;track_num&quot;")
            + r#"<a href="https://bandcamp.com/download?id=9">Download</a> unrelated from=redownload"#;
        let mut route = BandcampRoute::new(Some("identity=A".into()), Default::default());
        let mut attempts = vec![];
        for source in ["bandcamp","next"] {
            if source == "bandcamp" {
                let err = route.parse_candidate(page,&html, |_| panic!("stream extraction"))
                    .and_then(|_| -> Result<(),String> { panic!("download-page/CDN") }).unwrap_err();
                assert_eq!(err, paid_skip_reason());
                continue;
            }
            attempts.push(source);
        }
        assert_eq!(attempts, ["next"]);
        assert!(route.fallback_page(page).map(|_| panic!("yt-dlp")).is_none());
    }

    #[test]
    fn bandcamp_owned_free_redownload_and_later_purchase_work() {
        let page = "https://artist.bandcamp.com/track/song";
        let paid = PAID_HTML.to_owned() + r#"<a href="https://bandcamp.com/download?id=42">Download</a>"#;
        let mut route = BandcampRoute::new(Some("identity=A".into()), Default::default());
        assert_eq!(route.parse_candidate(page, &paid, preview_of).unwrap_err(), paid_skip_reason());
        let dir = std::env::temp_dir().join(format!("vgd-owned-{}",stamp()));
        for (html, owned) in [(NAME_YOUR_PRICE_HTML,false),(REDOWNLOAD_HTML,false),(&paid,true)] {
            if owned { route = owned_route("track","song"); }
            let release = route.parse_candidate(page,html,preview_of).unwrap();
            let file = download_using(&release,&dir,None,&|_|{}, |url| {
                assert!(url.starts_with("https://bandcamp.com/download?"));
                Ok(DOWNLOAD_HTML.into())
            }, |_,dst| {
                std::fs::write(dst, b"fLaCfixture").unwrap();
                Ok(200)
            }).unwrap();
            assert!(file.is_file());
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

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

    /// Выдача `/search?q=…&item_type=t`: карточки `.searchresult`; у первой
    /// трека ссылка повторяется (обложка + заголовок), обложечная — без текста.
    const SEARCH_HTML: &str = r#"<html><body><ul id="search-results">
<li class="searchresult track">
<div class="art"><a href="https://doctorturtle.bandcamp.com/track/jolenta-clears-the-table"><img src="https://f4.bcbits.com/img/a3130122900_5.jpg"></a></div>
<div class="heading"><a href="https://doctorturtle.bandcamp.com/track/jolenta-clears-the-table">Jolenta Clears The Table</a></div>
<div class="subhead">by <a href="https://doctorturtle.bandcamp.com">Doctor Turtle</a></div>
<div class="time">5:51</div>
</li>
<li class="searchresult track">
<div class="heading"><a href="https://someoneelse.bandcamp.com/track/jolenta">Jolenta</a></div>
<div class="subhead">by <a href="https://someoneelse.bandcamp.com">Someone Else</a></div>
<div class="time">5:50</div>
</li>
<li class="searchresult album">
<div class="heading"><a href="https://projektrecords.bandcamp.com/album/ghost-tracks-name-your-price">Ghost Tracks (Name Your Price)</a></div>
<div class="subhead">by <a href="https://projektrecords.bandcamp.com">Amber Route</a></div>
</li>
</ul></body></html>"#;

    /// Платный трек: minimum_price > 0, freeDownloadPage нет, redownload нет.
    const PAID_HTML: &str = r#"<html><head>
<meta property="og:title" content="Paid Song, by Paid Artist">
</head><body>
<script type="text/javascript" data-tralbum="{&quot;artist&quot;:&quot;Paid Artist&quot;,&quot;current&quot;:{&quot;title&quot;:&quot;Paid Song&quot;,&quot;minimum_price&quot;:2.99},&quot;art_id&quot;:111,&quot;item_type&quot;:&quot;track&quot;,&quot;url&quot;:&quot;https://paidartist.bandcamp.com/track/paid-song&quot;,&quot;trackinfo&quot;:[{&quot;title&quot;:&quot;Paid Song&quot;,&quot;duration&quot;:214.2,&quot;title_link&quot;:&quot;/track/paid-song&quot;,&quot;track_num&quot;:1}]}">
</script><div class="buy"><a href="https://paidartist.bandcamp.com/track/paid-song">Buy</a></div></body></html>"#;

    /// Name-your-price $0: minimum_price == 0 и страница скачивания есть,
    /// freeDownloadPage при этом отсутствует.
    const NAME_YOUR_PRICE_HTML: &str = r#"<html><body>
<script type="text/javascript" data-tralbum="{&quot;artist&quot;:&quot;Free Artist&quot;,&quot;current&quot;:{&quot;title&quot;:&quot;Free Song&quot;,&quot;minimum_price&quot;:0},&quot;item_type&quot;:&quot;track&quot;,&quot;url&quot;:&quot;https://freeartist.bandcamp.com/track/free-song&quot;,&quot;trackinfo&quot;:[{&quot;title&quot;:&quot;Free Song&quot;,&quot;duration&quot;:100.0,&quot;title_link&quot;:&quot;/track/free-song&quot;}]}">
</script><a href="https://bandcamp.com/download?id=42&amp;type=track">Download</a></body></html>"#;

    /// Купленный релиз: свободная страница отсутствует, есть ссылка redownload
    /// и minimum_price > 0 — пропускать нельзя, качаем с аккаунта.
    const REDOWNLOAD_HTML: &str = r#"<html><body>
<script type="text/javascript" data-tralbum="{&quot;artist&quot;:&quot;Bought Artist&quot;,&quot;current&quot;:{&quot;title&quot;:&quot;Bought Song&quot;,&quot;minimum_price&quot;:5.0},&quot;item_type&quot;:&quot;track&quot;,&quot;url&quot;:&quot;https://boughtartist.bandcamp.com/track/bought-song&quot;,&quot;trackinfo&quot;:[{&quot;title&quot;:&quot;Bought Song&quot;,&quot;duration&quot;:180.0,&quot;title_link&quot;:&quot;/track/bought-song&quot;}]}">
</script><a href="https://bandcamp.com/download?from=redownload&amp;id=42&amp;type=track">Download again</a></body></html>"#;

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

    #[test]
    fn search_results_parse_cards() {
        let cands = parse_search_results(SEARCH_HTML);
        assert_eq!(cands.len(), 3, "{cands:?}");
        assert_eq!(
            cands[0].url,
            "https://doctorturtle.bandcamp.com/track/jolenta-clears-the-table"
        );
        assert_eq!(cands[0].title, "Jolenta Clears The Table");
        assert_eq!(cands[0].artist, "Doctor Turtle");
        assert_eq!(cands[0].duration, Some(351.0));
        assert!(cands[1].url.contains("/track/jolenta"));
        assert!(cands[2].url.contains("/album/ghost-tracks"));
        // Пустая выдача — пустой список, а не мусорные ссылки со всей страницы.
        assert!(parse_search_results("<html><body>ничего</body></html>").is_empty());
    }

    #[test]
    fn search_url_and_pick_top2() {
        let u = search_url("Doctor Turtle Jolenta Clears The Table");
        assert!(u.starts_with("https://bandcamp.com/search?q="), "{u}");
        assert!(u.contains("&item_type=t"), "{u}");
        assert!(u.contains("Doctor%20Turtle"), "{u}");

        let want = Track {
            artist: "Doctor Turtle".into(),
            title: "Jolenta Clears The Table".into(),
            duration: Some(351.655),
            ..Default::default()
        };
        let cands = parse_search_results(SEARCH_HTML);
        let picked = pick_search_candidates(&want, &cands);
        assert_eq!(picked.len(), 1, "{picked:?}");
        assert_eq!(picked[0].artist, "Doctor Turtle");
        // ТОП-2: три подходящих кандидата урезаются до двух первых.
        let many: Vec<SearchCandidate> = (0..3)
            .map(|i| SearchCandidate {
                url: format!("https://a.bandcamp.com/track/t{i}"),
                title: "Jolenta Clears The Table".into(),
                artist: "Doctor Turtle".into(),
                duration: None,
            })
            .collect();
        assert_eq!(pick_search_candidates(&want, &many).len(), 2);
    }

    /// Платный трек с открытым `file["mp3-128"]` в trackinfo: FLAC с Bandcamp не
    /// отдаётся, но превью — готовый эталон шага 1 для fingerprint в каскаде.
    const PREVIEW_HTML: &str = r#"<html><head>
<meta property="og:title" content="Paid Song, by Paid Artist">
</head><body>
<script type="text/javascript" data-tralbum="{&quot;artist&quot;:&quot;Paid Artist&quot;,&quot;current&quot;:{&quot;title&quot;:&quot;Paid Song&quot;,&quot;minimum_price&quot;:2.99},&quot;art_id&quot;:111,&quot;item_type&quot;:&quot;track&quot;,&quot;url&quot;:&quot;https://paidartist.bandcamp.com/track/paid-song&quot;,&quot;trackinfo&quot;:[{&quot;title&quot;:&quot;Paid Song&quot;,&quot;duration&quot;:214.2,&quot;title_link&quot;:&quot;/track/paid-song&quot;,&quot;file&quot;:{&quot;mp3-128&quot;:&quot;https://t4.bcbits.com/stream/abc123/mp3-128/xyz.mp3&quot;},&quot;track_num&quot;:1}]}">
</script></body></html>"#;

    /// Альбом: `mp3-128` есть только у первого трека — второй остаётся без превью.
    const ALBUM_PREVIEW_HTML: &str = r#"<html><body>
<script type="text/javascript" data-tralbum="{&quot;artist&quot;:&quot;Amber Route&quot;,&quot;current&quot;:{&quot;title&quot;:&quot;Ghost Tracks&quot;},&quot;art_id&quot;:3689988290,&quot;item_type&quot;:&quot;album&quot;,&quot;url&quot;:&quot;https://projektrecords.bandcamp.com/album/ghost-tracks&quot;,&quot;trackinfo&quot;:[{&quot;title&quot;:&quot;First&quot;,&quot;duration&quot;:100.0,&quot;title_link&quot;:&quot;/track/first&quot;,&quot;file&quot;:{&quot;mp3-128&quot;:&quot;https://t4.bcbits.com/stream/first/mp3-128/a.mp3&quot;}},{&quot;title&quot;:&quot;Second&quot;,&quot;duration&quot;:200.0,&quot;title_link&quot;:&quot;/track/second&quot;}]}">
</script></body></html>"#;

    /// `file.mp3-128` из data-tralbum попадает в `Track.preview_url` — и у одиночного
    /// платного трека, и у треков альбома по отдельности.
    #[test]
    fn mp3_128_preview_lands_in_track_preview_url() {
        let t = parse_tralbum(PREVIEW_HTML).unwrap();
        assert!(
            !t.downloadable_for(false),
            "платный релиз FLAC не отдаёт: {t:?}"
        );
        assert_eq!(
            t.tracks[0].preview_url.as_deref(),
            Some("https://t4.bcbits.com/stream/abc123/mp3-128/xyz.mp3")
        );
        let list = list_from("https://paidartist.bandcamp.com/track/paid-song", &t).unwrap();
        assert_eq!(list.tracks.len(), 1);
        assert_eq!(
            list.tracks[0].preview_url.as_deref(),
            Some("https://t4.bcbits.com/stream/abc123/mp3-128/xyz.mp3")
        );
        // Шаг 1 каскада fingerprint берёт его первым, без запросов в каталоги.
        assert_eq!(
            crate::music::own_preview_url(&list.tracks[0]).as_deref(),
            list.tracks[0].preview_url.as_deref()
        );

        let album = parse_tralbum(ALBUM_PREVIEW_HTML).unwrap();
        let list = list_from(
            "https://projektrecords.bandcamp.com/album/ghost-tracks",
            &album,
        )
        .unwrap();
        assert_eq!(list.tracks.len(), 2);
        assert_eq!(
            list.tracks[0].preview_url.as_deref(),
            Some("https://t4.bcbits.com/stream/first/mp3-128/a.mp3")
        );
        assert_eq!(list.tracks[1].preview_url, None);
    }

    /// Платный релиз без входа и даже со входом (не куплен): мгновенный skip —
    /// нет страницы скачивания, `free_or_purchased` ложен в обоих контекстах.
    #[test]
    fn paid_track_is_skipped_instantly() {
        let t = parse_tralbum(PAID_HTML).unwrap();
        assert_eq!(t.minimum_price, Some(2.99));
        assert!(t.free_download_page.is_none());
        assert!(!t.purchased);
        assert!(!t.downloadable());
        assert!(!t.free_or_purchased());
        assert!(!t.downloadable_for(false));
        assert!(!t.downloadable_for(true));
        assert_eq!(paid_skip_reason(), crate::i18n::tr("релиз платный (не куплен и не $0)", "paid release (neither purchased nor $0)"));
    }

    /// $0 во всех проявлениях: freeDownloadPage, minimum_price == 0 со ссылкой
    /// скачивания и redownload купленного релиза — FLAC разрешён без аккаунта,
    /// а купленному достаточно самой ссылки redownload со страницы.
    #[test]
    fn free_and_redownload_pass() {
        let free = parse_tralbum(TRACK_HTML).unwrap();
        assert!(free.free_or_purchased());
        assert!(free.downloadable_for(false));

        let nyp = parse_tralbum(NAME_YOUR_PRICE_HTML).unwrap();
        assert_eq!(nyp.minimum_price, Some(0.0));
        assert!(nyp.free_download_page.is_none());
        assert!(nyp.free_or_purchased(), "{nyp:?}");
        assert!(nyp.downloadable_for(false));

        let bought = parse_tralbum(REDOWNLOAD_HTML).unwrap();
        assert_eq!(bought.minimum_price, Some(5.0));
        assert!(bought.purchased);
        assert!(bought.free_or_purchased(), "{bought:?}");
        assert!(bought.downloadable_for(false));
        assert!(bought.downloadable_for(true));
    }

    #[test]
    fn duration_window_and_album_track_match() {
        assert!(duration_ok(Some(100.0), Some(104.0)));
        assert!(!duration_ok(Some(100.0), Some(104.1)));
        assert!(duration_ok(None, Some(104.0)));
        assert!(duration_ok(Some(100.0), None));

        let t = parse_tralbum(ALBUM_HTML).unwrap();
        let want = Track {
            artist: "Amber Route".into(),
            title: "Dont Drink Lemonade Formaldehyde".into(),
            duration: Some(404.0),
            ..Default::default()
        };
        let tr = matching_track(&t, &want).unwrap();
        assert_eq!(tr.duration, Some(404.0));
        assert!(duration_ok(want.duration, tr.duration));
    }

    /// RAII: guard убирает временную папку `.bandcamp_tmp` целиком, вместе с
    /// файлами и мусором прошлых запусков, — мусорные папки не остаются.
    #[test]
    fn tmp_guard_removes_bandcamp_tmp() {
        let dir = std::env::temp_dir().join(format!("vgd-test-bc-tmp-{}", std::process::id()));
        let tmp = tmp_dir(&dir);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(tmp.join("bandcamp-1.flac"), b"x").unwrap();

        {
            let _guard = TmpGuard::take(&dir);
            assert!(tmp.exists());
        }
        assert!(!tmp.exists(), "guard убрал .bandcamp_tmp");
        // Второй guard с мусором «прошлых запусков» — тоже чистит.
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(tmp.join("old.flac"), b"x").unwrap();
        drop(TmpGuard::take(&dir));
        assert!(!tmp.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Точка пути: `tmp_dir` — это ровно `.bandcamp_tmp` рядом с `dir`.
    #[test]
    fn tmp_dir_is_hidden_folder_near_dir() {
        assert_eq!(
            tmp_dir(Path::new(r"D:\Музыка")),
            Path::new(r"D:\Музыка\.bandcamp_tmp")
        );
    }
}
