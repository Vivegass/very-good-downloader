//! Звук (zvuk.com) по своему токену: каталог и прямой FLAC-поток без DRM через
//! реальные API сайта с заголовком `X-Auth-Token`. Подключён к каскаду музыки как
//! источник `zvuk` (см. `downloader/music_dl.rs`); активен только при непустом
//! токене из Settings (`zvuk_token`).
//!
//! Реальные точки (проверены по открытым клиентам zvuk-music и zvuk-dl-rs):
//! 1. `https://zvuk.com/api/tiny/...` — REST сайта:
//!    * `/track/stream?id=<id>&quality=flac` → `{"result":{"stream": "…"}}` — прямой
//!      CDN-адрес без DRM-расшифровки (качество mid/high/flac);
//!    * `/releases?ids=<id>` → метаданные релиза и `track_ids`;
//!    * `/lyrics?track_id=<id>` → текст песни;
//!    * `/profile` → профиль и анонимный токен (без входа).
//! 2. `https://zvuk.com/api/v1/graphql` — GraphQL каталога: `quickSearch`,
//!    `search`, `getTracks`, `playlistTracks`, `getPlaylists`.
//!
//! Ссылки `zvuk.com/track|release|album|playlist/<id>` разворачиваются через API
//! (трек/релиз/плейлист), а если API промолчал — по HTML-странице браузера
//! (встроенный JSON и schema.org).
//!
//! Поиск замены: точное совпадение по ISRC, если каталог его отдал, затем
//! «исполнитель + название» с допуском длительности ±2 с; ремиксы и спед-апы
//! отсекаются словами-вариантами. Поток скачивается общим `http.rs` и до `Ok`
//! проверяется магия `fLaC`; FLAC в MP4-обёртке (бывает у «Звука») распаковывается
//! штатным ffmpeg, а MP3-подмена и страницы ошибок не принимаются.

use serde_json::Value;
use std::path::Path;

use crate::http;
use crate::net::is_network_error;
use crate::settings::Settings;
use crate::i18n::tr;
use crate::tr_format;

/// REST сайта «Звука».
pub const TINY: &str = "https://zvuk.com/api/tiny";
/// GraphQL каталога.
pub const GQL: &str = "https://zvuk.com/api/v1/graphql";
/// Ссылки в приложении/браузере.
pub const SITE: &str = "https://zvuk.com";
/// Допуск по длительности, секунды (каталог свой и знает длительность точно).
pub const DUR_TOLERANCE: f64 = 2.0;
/// Таймауты: соединение 5 с, чтение ответа 25 с, поток — 10 мин.
const CONNECT_SECS: u64 = 5;
const READ_SECS: u64 = 25;
const STREAM_SECS: u64 = 600;
/// magic-заголовок FLAC.
const FLAC_MAGIC: &[u8; 4] = b"fLaC";
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/146.0.0.0 Safari/537.36";

/// Токен из настроек: непустой trimmed — источник активен.
pub fn token_of(s: &Settings) -> Option<&str> {
    let t = s.zvuk_token.trim();
    (!t.is_empty()).then_some(t)
}

// ---------- ссылки ----------

/// Какая сущность в ссылке «Звука» и её id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Track,
    Release,
    Playlist,
}

/// `https://zvuk.com/track/1234567` → (Track, "1234567"); id — только цифры.
pub fn parse_url_id(url: &str) -> Option<(Kind, String)> {
    let path = url
        .split("://")
        .nth(1)
        .unwrap_or(url)
        .split(['?', '#'])
        .next()
        .unwrap_or("");
    let segs: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    let pos = segs.iter().position(|s| match *s {
        "track" => true,
        "release" | "album" => true,
        "playlist" => true,
        _ => false,
    })?;
    let kind = match segs[pos] {
        "track" => Kind::Track,
        "playlist" => Kind::Playlist,
        _ => Kind::Release,
    };
    let id = segs.get(pos + 1)?.to_string();
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some((kind, id))
}

// ---------- HTTP к реальному API ----------

fn auth_header(token: &str) -> (&'static str, String) {
    ("X-Auth-Token", token.to_string())
}

fn base_headers(req: http::Request, token: &str) -> http::Request {
    let (name, value) = auth_header(token);
    req.ua(UA)
        .header(name, &value)
        .header("Accept", "application/json, text/plain, */*")
        .header("Referer", "https://zvuk.com/")
        .header("Origin", "https://zvuk.com")
        .timeout(READ_SECS)
        .connect_timeout(CONNECT_SECS)
}

/// GET JSON у REST сайта: `path` уже с query (`track/stream?id=…`).
fn tiny_get(token: &str, path: &str) -> Result<Value, String> {
    let url = format!("{TINY}/{path}");
    let r = base_headers(http::get(&url), token).send()?;
    if !(200..300).contains(&r.status) {
        return Err(tr_format!("«Звук» ответил кодом {}", "«Zvuk» returned {}", r.status));
    }
    let text = r.text();
    if text.trim_start().starts_with('<') {
        return Err(tr("«Звук» отдал html вместо json (проверьте токен)", "«Zvuk» returned HTML instead of JSON (check your token)").into());
    }
    serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| tr_format!("не json: {e}", "not json: {e}"))
}

/// GraphQL-запрос каталога: POST JSON `{query, variables, operationName}`.
fn gql(token: &str, operation: &str, query: &str, variables: Value) -> Result<Value, String> {
    let body = serde_json::json!({
        "query": query,
        "variables": variables,
        "operationName": operation,
    });
    let r = base_headers(http::post(GQL), token)
        .header("Content-Type", "application/json")
        .json_body(&body)
        .send()?;
    if !(200..300).contains(&r.status) {
        return Err(tr_format!("каталог «Звука» ответил кодом {}", "«Zvuk» catalog returned {}", r.status));
    }
    let text = r.text();
    if text.trim_start().starts_with('<') {
        return Err(tr("«Звук» отдал html вместо json (проверьте токен)", "«Zvuk» returned HTML instead of JSON (check your token)").into());
    }
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|e| tr_format!("не json: {e}", "not json: {e}"))?;
    if let Some(errors) = v.get("errors").and_then(Value::as_array) {
        if !errors.is_empty() {
            let first = errors[0]
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or(tr("неизвестная ошибка", "unknown error"));
            return Err(tr_format!("каталог «Звука»: {first}", "«Zvuk» catalog: {first}"));
        }
    }
    Ok(v)
}

// ---------- каталог ----------

/// Трек каталога: id, исполнители, название, длительность (секунды), ISRC.
#[derive(Clone, Debug)]
pub struct TrackInfo {
    pub id: String,
    pub title: String,
    pub artist: String,
    /// секунды
    pub duration: Option<f64>,
    pub isrc: Option<String>,
}

/// Тело ответа: обёртки `data` спускаются внутрь (REST сайта встречает и
/// верхний объект, и `{status:…, data:…}`).
fn body(v: &Value) -> &Value {
    let mut v = v;
    for _ in 0..3 {
        match v.get("data") {
            Some(d) if d.is_object() => v = d,
            _ => break,
        }
    }
    v
}

/// Длительность API приходит в секундах (GraphQL) или миллисекундах (старые поля).
fn ms_to_sec(v: f64) -> f64 {
    if v > 10_000.0 {
        v / 1000.0
    } else {
        v
    }
}

/// Трек из объекта каталога (терпимо к `artists`/`artist` строкой или списком).
pub fn track_info(t: &Value) -> Option<TrackInfo> {
    let s_of = |keys: &[&str]| -> Option<String> {
        for k in keys {
            let Some(n) = t.get(*k) else { continue };
            if let Some(s) = n.as_str() {
                if !s.trim().is_empty() {
                    return Some(s.trim().to_string());
                }
            } else if let Some(i) = n.as_i64() {
                return Some(i.to_string());
            }
        }
        None
    };
    let id = s_of(&["id"])?;
    let title = s_of(&["title", "name"])?;
    if id.is_empty() || title.is_empty() {
        return None;
    }
    let artist = match t.get("artists").and_then(Value::as_array) {
        Some(a) => a
            .iter()
            .filter_map(|x| {
                x.get("title")
                    .or_else(|| x.get("name"))
                    .and_then(Value::as_str)
            })
            .collect::<Vec<_>>()
            .join(", "),
        None => t
            .get("artist")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
    };
    let duration = t
        .get("duration")
        .and_then(Value::as_f64)
        .map(ms_to_sec)
        .or_else(|| {
            t.get("duration")
                .and_then(Value::as_str)
                .and_then(crate::music::iso_duration)
        });
    let isrc = t
        .get("isrc")
        .and_then(Value::as_str)
        .filter(|x| !x.trim().is_empty())
        .map(String::from);
    Some(TrackInfo {
        id,
        title,
        artist,
        duration,
        isrc,
    })
}

/// Треки из JSON-ответа любого диалекта: сначала реальные места GraphQL
/// (`getTracks`, `playlistTracks`, `search.tracks.items`, `quickSearch.content`),
/// затем общие массивы `tracks`/`items`/`results` (HTML-страница, REST).
fn track_list(v: &Value) -> Vec<TrackInfo> {
    let mut out = Vec::new();
    let push = |t: &Value, out: &mut Vec<TrackInfo>| {
        if let Some(info) = track_info(t) {
            if !out.iter().any(|x: &TrackInfo| x.id == info.id) {
                out.push(info);
            }
        }
    };
    let data = v.get("data").unwrap_or(v);
    if let Some(a) = data.get("getTracks").and_then(Value::as_array) {
        for e in a {
            push(e, &mut out);
        }
        return out;
    }
    if let Some(a) = data.get("playlistTracks").and_then(Value::as_array) {
        for e in a {
            push(e, &mut out);
        }
        return out;
    }
    if let Some(a) = data
        .get("search")
        .and_then(|s| s.get("tracks"))
        .and_then(|t| t.get("items"))
        .and_then(Value::as_array)
    {
        for e in a {
            push(e, &mut out);
        }
        return out;
    }
    if let Some(a) = data
        .get("quickSearch")
        .and_then(|q| q.get("content"))
        .and_then(Value::as_array)
    {
        for e in a {
            // content смешивает треки, артистов и релизы: трек узнаётся по длительности/артистам.
            if e.get("duration").is_some() || e.get("artists").is_some() {
                push(e, &mut out);
            }
        }
        return out;
    }
    let v = body(v);
    if v.get("tracks").is_none() && v.get("items").is_none() {
        push(v, &mut out);
    }
    for key in ["tracks", "items", "results", "data"] {
        if let Some(a) = v.get(key).and_then(Value::as_array) {
            for e in a {
                if let Some(t) = e.get("track").filter(|t| t.is_object()) {
                    push(t, &mut out);
                } else {
                    push(e, &mut out);
                }
            }
            if !out.is_empty() {
                return out;
            }
        }
    }
    out
}

/// Название списка (плейлиста/релиза), если API его отдало.
fn list_name(v: &Value, fallback: &str) -> String {
    let v = body(v);
    for key in ["title", "name"] {
        if let Some(t) = v.get(key).and_then(Value::as_str) {
            if !t.trim().is_empty() {
                return t.trim().to_string();
            }
        }
    }
    // getPlaylists: {getPlaylists:[{title}]}
    if let Some(t) = v
        .get("getPlaylists")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .and_then(|p| p.get("title"))
        .and_then(Value::as_str)
    {
        if !t.trim().is_empty() {
            return t.trim().to_string();
        }
    }
    fallback.to_string()
}

// GraphQL-запросы: короткие выборки реальных полей схемы (id/title/duration/
// artists{title}/release{title}/hasFlac). Полные запросы открытых клиентов
// длиннее, но выбирают те же поля.
const Q_GET_TRACKS: &str = "query getTracks($ids: [ID!]!) { getTracks(ids: $ids) { id title duration hasFlac artists { title } release { title } } }";
const Q_PLAYLIST_TRACKS: &str = "query getPlaylistTracks($id: ID!, $limit: Int, $offset: Int) { playlistTracks(id: $id, limit: $limit, offset: $offset) { id title duration artists { title } release { title } } }";
const Q_PLAYLIST_NAME: &str =
    "query getPlaylists($ids: [ID!]!) { getPlaylists(ids: $ids) { id title } }";
const Q_QUICK_SEARCH: &str = "query quickSearch($query: String, $limit: Int) { quickSearch(query: $query, limit: $limit) { content { ... on Track { id title duration artists { title } release { title } } } } }";
const Q_SEARCH: &str = "query search($query: String, $limit: Int) { search(query: $query) { tracks(limit: $limit) { items { id title duration artists { title } release { title } } } } }";

/// Треки сущности по id: трек/релиз/плейлист через реальный API, при отказе — страница браузера.
pub fn list(
    token: &str,
    kind: Kind,
    id: &str,
    log: &dyn Fn(String),
) -> Result<crate::music::MusicList, String> {
    match api_list(token, kind, id) {
        Ok(Some(l)) => return Ok(l),
        Ok(None) => log(tr("Звук: API не отдал треки — беру названия со страницы.", "Zvuk: API returned no tracks — reading titles from the page.").into()),
        Err(e) => log(tr_format!("Звук: {e} — беру названия со страницы.", "Zvuk: {e} — reading titles from the page.")),
    }
    // Запасной путь: HTML-страница, которую показывает браузер.
    let page = match kind {
        Kind::Track => format!("{SITE}/track/{id}"),
        Kind::Release => format!("{SITE}/release/{id}"),
        Kind::Playlist => format!("{SITE}/playlist/{id}"),
    };
    let html = http::get(&page)
        .ua(UA)
        .timeout(READ_SECS)
        .connect_timeout(CONNECT_SECS)
        .send()
        .map_err(|e| tr_format!("Звук: страница тоже недоступна: {e}", "Zvuk: page is unavailable too: {e}"))?
        .text();
    let tracks = browser_page_tracks(&html);
    if tracks.is_empty() {
        return Err(tr_format!("Звук: в API и на странице треков нет (id {id}) — вставьте названия треков списком", "Zvuk: no tracks from the API or page (id {id}) — paste a list of track names"
        ));
    }
    let name = browser_page_title(&html).unwrap_or_else(|| tr("Звук", "Zvuk").into());
    Ok(music_list(kind, &name, tracks))
}

/// API-путь разворачивания ссылки. `Ok(None)` — API ответил, но треков нет (страница попробует ещё).
fn api_list(token: &str, kind: Kind, id: &str) -> Result<Option<crate::music::MusicList>, String> {
    match kind {
        Kind::Track => {
            let v = gql(
                token,
                "getTracks",
                Q_GET_TRACKS,
                serde_json::json!({ "ids": [id] }),
            )?;
            let tracks = track_list(&v);
            Ok((!tracks.is_empty()).then(|| music_list(kind, tr("Звук", "Zvuk"), tracks)))
        }
        Kind::Release => {
            let v = tiny_get(token, &format!("releases?ids={id}"))?;
            let ids = release_track_ids(&v);
            if ids.is_empty() {
                return Ok(None);
            }
            let name = release_title(&v).unwrap_or_else(|| tr("Звук", "Zvuk").into());
            let v = gql(
                token,
                "getTracks",
                Q_GET_TRACKS,
                serde_json::json!({ "ids": ids }),
            )?;
            let tracks = track_list(&v);
            Ok((!tracks.is_empty()).then(|| music_list(kind, &name, tracks)))
        }
        Kind::Playlist => {
            let name = gql(
                token,
                "getPlaylists",
                Q_PLAYLIST_NAME,
                serde_json::json!({ "ids": [id] }),
            )
            .map(|v| list_name(&v, tr("Звук", "Zvuk")))
            .unwrap_or_else(|_| tr("Звук", "Zvuk").into());
            let mut all = Vec::new();
            for page in 0..50 {
                let v = gql(
                    token,
                    "getPlaylistTracks",
                    Q_PLAYLIST_TRACKS,
                    serde_json::json!({ "id": id, "limit": 30, "offset": page * 30 }),
                )?;
                let got = track_list(&v);
                let n = got.len();
                for t in got {
                    if !all.iter().any(|x: &TrackInfo| x.id == t.id) {
                        all.push(t);
                    }
                }
                if n < 30 {
                    break;
                }
            }
            Ok((!all.is_empty()).then(|| music_list(kind, &name, all)))
        }
    }
}

/// `track_ids` из ответа tiny/releases: объект {id: {track_ids}} или массив.
fn release_track_ids(v: &Value) -> Vec<String> {
    let releases = v.get("result").and_then(|r| r.get("releases")).unwrap_or(v);
    let mut out = Vec::new();
    let mut push = |r: &Value| {
        if let Some(a) = r.get("track_ids").and_then(Value::as_array) {
            for id in a {
                let id = match id {
                    Value::Number(n) => n.to_string(),
                    Value::String(s) => s.clone(),
                    _ => continue,
                };
                if !out.contains(&id) {
                    out.push(id);
                }
            }
        }
    };
    match releases {
        Value::Object(map) => map.values().for_each(&mut push),
        Value::Array(a) => a.iter().for_each(&mut push),
        _ => {}
    }
    out
}

/// Название релиза из tiny/releases.
fn release_title(v: &Value) -> Option<String> {
    let releases = v.get("result").and_then(|r| r.get("releases"))?;
    let first = match releases {
        Value::Object(map) => map.values().next(),
        Value::Array(a) => a.first(),
        _ => None,
    }?;
    first
        .get("title")
        .and_then(Value::as_str)
        .filter(|t| !t.trim().is_empty())
        .map(|t| t.trim().to_string())
}

/// MusicList с правильными ключами трека `zvuk:{id}`.
fn music_list(kind: Kind, name: &str, tracks: Vec<TrackInfo>) -> crate::music::MusicList {
    crate::music::MusicList {
        name: name.to_string(),
        service: tr("Звук", "Zvuk").into(),
        tracks: tracks
            .into_iter()
            .map(|t| crate::music::Track {
                artist: t.artist,
                title: t.title,
                duration: t.duration,
                isrc: t.isrc,
                key: format!("zvuk:{}", t.id),
                ..Default::default()
            })
            .collect(),
        note: None,
        by_album: false,
        single: kind == Kind::Track,
    }
}

/// Треки, встроенные в HTML-страницу: ищем script с JSON и сканируем на объекты
/// треков (терпимо к `__INITIAL_STATE__`, `__NEXT_DATA__` и простым массивам).
pub fn browser_page_tracks(html: &str) -> Vec<TrackInfo> {
    let mut out = Vec::new();
    for chunk in json_chunks(html) {
        let v = match serde_json::from_str::<Value>(chunk) {
            Ok(v) => v,
            Err(_) => continue,
        };
        for t in track_list(&v) {
            if !out.iter().any(|x: &TrackInfo| x.id == t.id) {
                out.push(t);
            }
        }
        if !out.is_empty() {
            break;
        }
    }
    out
}

/// Заголовок страницы (og:title), без хвоста «| Звук» / « — Звук».
pub fn browser_page_title(html: &str) -> Option<String> {
    let marker = "og:title";
    let at = html.find(marker)?;
    let rest = &html[at..];
    let content_at = rest.find("content=")? + "content=".len();
    let quote = rest.as_bytes().get(content_at).copied()?;
    if quote != b'"' && quote != b'\'' {
        return None;
    }
    let rest = &rest[content_at + 1..];
    let end = rest.find(quote as char)?;
    let title = crate::music::html_unescape(&rest[..end]);
    let title = title.trim().to_string();
    // Хвост сайта: «Плейлист — Звук», «Трек | Звук», «… – Zvuk».
    let title = [
        " — Звук",
        " | Звук",
        " – Звук",
        " — Zvuk",
        " | Zvuk",
        " — zvuk.com",
        " | zvuk.com",
    ]
    .iter()
    .find_map(|suffix| title.strip_suffix(suffix))
    .unwrap_or(&title)
    .trim()
    .to_string();
    (!title.is_empty()).then_some(title)
}

/// JSON-фрагменты внутри HTML: тела `<script type="application/json">` и
/// присваиваний `window.__X__ = {…}` (сбалансированные скобки).
fn json_chunks(html: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = html;
    while let Some(i) = rest.find("application/json") {
        rest = &rest[i..];
        let (a, b) = match (rest.find('>'), rest.find("</script>")) {
            (Some(a), Some(b_rel)) if a < b_rel => (a + 1, b_rel + a),
            _ => return out,
        };
        out.push(rest[a..b].trim());
        rest = &rest[b..];
    }
    for marker in ["__INITIAL_STATE__", "__NEXT_DATA__"] {
        let Some(i) = html.find(marker) else { continue };
        let after = &html[i + marker.len()..];
        let Some(a) = after.find('{') else { continue };
        if let Some(span) = balanced(&after[a..]) {
            out.push(span);
            break;
        }
    }
    out
}

/// Сбалансированный JSON-объект с начала строки (учёт кавычек и эскейпов).
fn balanced(s: &str) -> Option<&str> {
    let bytes = s.as_bytes();
    let mut depth = 0usize;
    let mut in_str = false;
    let mut esc = false;
    for (i, b) in bytes.iter().enumerate() {
        if in_str {
            match (b, esc) {
                (_, true) => esc = false,
                (b'\\', false) => esc = true,
                (b'"', false) => in_str = false,
                _ => {}
            }
        } else {
            match b {
                b'{' => depth += 1,
                b'}' => {
                    depth = depth.checked_sub(1)?;
                    if depth == 0 {
                        return Some(&s[..=i]);
                    }
                }
                _ => {}
            }
        }
    }
    None
}

// ---------- поиск замены ----------

/// Найти трек в каталоге «Звука»: точное совпадение по ISRC (если каталог его
/// отдал), затем «исполнитель + название» с допуском длительности ±2 с.
/// `Ok(None)` — в каталоге такого нет (звук ищется дальше по каскаду).
pub fn find(
    token: &str,
    artist: &str,
    title: &str,
    duration: Option<f64>,
    isrc: Option<&str>,
    log: &dyn Fn(String),
) -> Result<Option<TrackInfo>, String> {
    let query = format!("{} {}", artist.trim(), title.trim())
        .trim()
        .to_string();
    if query.is_empty() {
        return Ok(None);
    }
    // Быстрый поиск сайта (тот же, что в строке поиска) отдаёт треки сразу.
    let quick = gql(
        token,
        "quickSearch",
        Q_QUICK_SEARCH,
        serde_json::json!({ "query": query, "limit": 20 }),
    );
    let mut cands = match quick {
        Ok(v) => track_list(&v),
        Err(e) => {
            log(tr_format!("Звук: быстрый поиск не удался — {e}", "Zvuk: quick search failed — {e}"));
            Vec::new()
        }
    };
    if cands.is_empty() {
        // Полный поиск каталога: у него бывают записи, которых нет в подсказках.
        match gql(
            token,
            "search",
            Q_SEARCH,
            serde_json::json!({ "query": query, "limit": 20 }),
        ) {
            Ok(v) => cands = track_list(&v),
            Err(e) => log(tr_format!("Звук: поиск каталога не удался — {e}", "Zvuk: catalog search failed — {e}")),
        }
    }
    Ok(pick_candidates(cands, artist, title, duration, isrc))
}

/// Первый подходящий кандидат из выдачи.
fn pick_candidates(
    cands: Vec<TrackInfo>,
    artist: &str,
    title: &str,
    duration: Option<f64>,
    isrc: Option<&str>,
) -> Option<TrackInfo> {
    // ISRC уникален: точное совпадение (без дефисов, любой регистр) — наш трек.
    let norm_isrc = |s: &str| s.trim().to_ascii_uppercase().replace(['-', ' '], "");
    if let Some(want) = isrc.map(norm_isrc).filter(|s| !s.is_empty()) {
        if let Some(hit) = cands
            .iter()
            .find(|t| t.isrc.as_deref().map(norm_isrc).as_deref() == Some(want.as_str()))
        {
            return Some(hit.clone());
        }
    }
    cands
        .into_iter()
        .find(|t| text_matches(artist, title, duration, t))
}

/// Совпадение исполнителя и названия, длительность — не дальше ±2 с (если известна);
/// у кандидата не должно быть отметки варианта записи (ремикс, спед-ап), которой нет в запросе.
fn text_matches(artist: &str, title: &str, duration: Option<f64>, t: &TrackInfo) -> bool {
    if let (Some(a), Some(b)) = (duration, t.duration) {
        if (a - b).abs() > DUR_TOLERANCE {
            return false;
        }
    }
    if has_variant(title, &t.title) {
        return false;
    }
    crate::lossless_gw::candidate_matches(
        &crate::lossless_gw::TrackQuery {
            artist,
            title,
            duration: None, // длительность уже проверена выше своим допуском
            isrc: None,
        },
        &t.title,
        &t.artist,
        None,
    )
}

/// Слова-отметки варианта записи: «Флаг нам (sped up)» — не «Флаг нам» даже с той же длительностью.
const VARIANT_WORDS: &[&str] = &[
    "remix",
    "remixes",
    "mix",
    "live",
    "bootleg",
    "cover",
    "karaoke",
    "instrumental",
    "rework",
    "flip",
    "sped",
    "slowed",
    "nightcore",
    "8d",
    "reverb",
];

/// У кандидата отмечен вариант записи, которого нет в запросе?
fn has_variant(want: &str, cand: &str) -> bool {
    let words = |s: &str| -> Vec<String> {
        s.to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .map(str::to_string)
            .collect()
    };
    let w = words(want);
    words(cand)
        .iter()
        .any(|t| VARIANT_WORDS.contains(&t.as_str()) && !w.iter().any(|x| x == t))
}

// ---------- поток и скачивание ----------

/// Ссылки на поток трека: сначала FLAC, затем обычный запрос (качество аккаунта).
/// `Ok(None)`-случая нет: пустой список — ошибка с причиной.
pub fn stream_urls(token: &str, id: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut err = String::new();
    for path in [
        format!("track/stream?id={id}&quality=flac"),
        format!("track/stream?id={id}"),
    ] {
        match tiny_get(token, &path) {
            Ok(v) => {
                if let Some(u) = stream_url_of(&v) {
                    if !out.contains(&u) {
                        out.push(u);
                    }
                }
            }
            Err(e) => err = e,
        }
        if !out.is_empty() {
            break; // FLAC-вариант ответил — обычный уже не нужен
        }
    }
    if out.is_empty() {
        return Err(tr_format!("Звук: ссылку на поток не получили ({err})", "Zvuk: couldn't get the stream URL ({err})"));
    }
    Ok(out)
}

/// Ссылка из ответа tiny/track/stream: `{"result":{"stream":…}}` (обёртки data/result спускаются).
fn stream_url_of(v: &Value) -> Option<String> {
    let mut v = v;
    for _ in 0..3 {
        match v.get("result").or_else(|| v.get("data")) {
            Some(d) if d.is_object() => v = d,
            _ => break,
        }
    }
    for key in ["stream", "url"] {
        if let Some(u) = v.get(key).and_then(Value::as_str) {
            if u.starts_with("http") {
                return Some(u.to_string());
            }
        }
    }
    None
}

/// Что лежит в начале скачанного файла.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sniff {
    /// Настоящий FLAC (`fLaC`).
    Flac,
    /// MP4-контейнер (`ftyp` в 4..8): «Звук» упаковывает туда FLAC, сохраняя расширение .flac.
    Mp4,
    /// Всё прочее: MP3, html-страница шлюза, мусор.
    Other,
}

/// Первые байты файла: FLAC, MP4-обёртка или мусор.
pub fn sniff(path: &Path) -> Sniff {
    let mut head = [0u8; 12];
    let n = std::fs::File::open(path)
        .and_then(|mut f| std::io::Read::read(&mut f, &mut head))
        .unwrap_or(0);
    sniff_head(&head[..n])
}

/// Классификация по первым байтам (чистая функция для тестов).
pub fn sniff_head(head: &[u8]) -> Sniff {
    if head.starts_with(FLAC_MAGIC) {
        return Sniff::Flac;
    }
    if head.len() >= 8 && &head[4..8] == b"ftyp" {
        return Sniff::Mp4;
    }
    Sniff::Other
}

/// Первые байты скачанного: настоящий FLAC, а не страница ошибки/MP3.
pub fn file_is_flac(head: &[u8]) -> bool {
    head.starts_with(FLAC_MAGIC)
}

/// Проверка готового файла: строгая магия `fLaC` (MP4-обёртку не распаковывает).
pub fn validate_file(path: &Path) -> Result<(), String> {
    match sniff(path) {
        Sniff::Flac => Ok(()),
        Sniff::Mp4 => Err(tr("FLAC лежит в MP4-обёртке — нужна распаковка ffmpeg", "FLAC in an MP4 container — extract it with ffmpeg").into()),
        Sniff::Other => {
            let _ = std::fs::remove_file(path);
            Err(tr("это не FLAC (магии fLaC нет) — «Звук» отдал lossy или страницу ошибки", "not FLAC (missing fLaC signature) — «Zvuk» returned lossy audio or an error page").into())
        }
    }
}

/// Подготовить скачанный поток: настоящий FLAC оставить, FLAC в MP4-обёртке
/// распаковать штатным ffmpeg, мусор удалить с ошибкой.
pub fn prepare_downloaded(path: &Path) -> Result<(), String> {
    match sniff(path) {
        Sniff::Flac => Ok(()),
        Sniff::Mp4 => {
            extract_flac_from_mp4(path)?;
            validate_file(path)
        }
        Sniff::Other => {
            let _ = std::fs::remove_file(path);
            Err(tr("это не FLAC (магии fLaC нет) — «Звук» отдал lossy или страницу ошибки", "not FLAC (missing fLaC signature) — «Zvuk» returned lossy audio or an error page").into())
        }
    }
}

/// FLAC внутри MP4: `ffmpeg -i src -vn -c:a copy -f flac tmp` и tmp поверх src.
fn extract_flac_from_mp4(path: &Path) -> Result<(), String> {
    let tmp = path.with_extension("flac.tmp");
    let status = crate::appinfo::command(crate::appinfo::tool("ffmpeg"))
        .args(["-v", "error", "-y", "-i"])
        .arg(path)
        .args(["-vn", "-c:a", "copy", "-f", "flac"])
        .arg(&tmp)
        .status()
        .map_err(|e| tr_format!("не запустился ffmpeg: {e}", "couldn't start ffmpeg: {e}"))?;
    if !status.success() {
        let _ = std::fs::remove_file(&tmp);
        let _ = std::fs::remove_file(path);
        return Err(tr("ffmpeg не смог распаковать FLAC из MP4-обёртки", "ffmpeg couldn't extract FLAC from the MP4 container").into());
    }
    std::fs::copy(&tmp, path).map_err(|e| tr_format!("не заменить файл: {e}", "couldn't replace file: {e}"))?;
    let _ = std::fs::remove_file(&tmp);
    Ok(())
}

/// Скачать FLAC трека «Звука» в `dst` (путь должен кончаться `.flac`).
/// `Ok(true)` — файл готов и проверен; `Ok(false)` — FLAC недоступен
/// (нет подписки/прав или каталог отдал lossy); `Err` — сеть/токен.
pub fn download_track(
    token: &str,
    track_id: &str,
    dst: &Path,
    log: &dyn Fn(String),
) -> Result<bool, String> {
    let urls = stream_urls(token, track_id)?;
    for u in urls.iter().take(2) {
        log(tr_format!("Звук: качаю поток трека {track_id}…", "Zvuk: downloading track stream {track_id}…"));
        let result = (|| -> Result<(), String> {
            let code = http::get(u)
                .ua(UA)
                .timeout(STREAM_SECS)
                .connect_timeout(CONNECT_SECS)
                .download(dst)?;
            if !(200..300).contains(&code) {
                return Err(tr_format!("поток ответил кодом {code}", "stream request returned {code}"));
            }
            prepare_downloaded(dst)
        })();
        match result {
            Ok(()) => return Ok(true),
            Err(e) => {
                if is_network_error(&e) {
                    return Err(tr_format!("сеть: {e}", "network: {e}"));
                }
                let _ = std::fs::remove_file(dst);
                continue;
            }
        }
    }
    let _ = std::fs::remove_file(dst);
    Ok(false)
}

/// Сводка трека для поиска и скачивания замены.
pub struct Query<'a> {
    pub artist: &'a str,
    pub title: &'a str,
    pub duration: Option<f64>,
    pub isrc: Option<&'a str>,
}

/// Найти по `Query` и скачать FLAC; `id` — прямой id трека (замена не нужна).
pub fn download(
    token: &str,
    q: &Query,
    id: Option<&str>,
    dst: &Path,
    log: &dyn Fn(String),
) -> Result<bool, String> {
    let id = match id {
        Some(id) if !id.trim().is_empty() => id.trim().to_string(),
        _ => {
            let Some(found) = find(token, q.artist, q.title, q.duration, q.isrc, log)? else {
                log(tr("Звук: в каталоге похожего трека нет.", "Zvuk: no match in the catalog.").into());
                return Ok(false);
            };
            log(tr_format!("Звук: нашёл «{} — {}» (id {}).", "Zvuk: found «{} — {}» (id {}).",
                found.artist, found.title, found.id
            ));
            found.id
        }
    };
    download_track(token, &id, dst, log)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // ---------- ссылки ----------

    #[test]
    fn parse_urls() {
        assert_eq!(
            parse_url_id("https://zvuk.com/track/1234567"),
            Some((Kind::Track, "1234567".into()))
        );
        assert_eq!(
            parse_url_id("https://zvuk.com/release/99?utm=x"),
            Some((Kind::Release, "99".into()))
        );
        assert_eq!(
            parse_url_id("https://zvuk.com/playlist/57719/"),
            Some((Kind::Playlist, "57719".into()))
        );
        assert_eq!(
            parse_url_id("https://zvuk.com/album/42"),
            Some((Kind::Release, "42".into()))
        );
        assert_eq!(parse_url_id("https://zvuk.com/profile"), None);
        assert_eq!(parse_url_id("https://zvuk.com/track/abc"), None);
        assert_eq!(parse_url_id("https://zvuk.com/track/"), None);
    }

    // ---------- каталог: реальные формы GraphQL ----------

    #[test]
    fn track_info_real_shapes() {
        let t = json!({"id":12632261,"title":"Song","artists":[{"title":"Artist"}],"duration":215});
        let i = track_info(&t).unwrap();
        assert_eq!(i.id, "12632261");
        assert_eq!(i.artist, "Artist");
        assert_eq!(i.duration, Some(215.0));
        // artist строкой, name вместо title, duration миллисекундами
        let t = json!({"id":7,"name":"Song","artist":"Artist","duration":215000});
        let i = track_info(&t).unwrap();
        assert_eq!(i.title, "Song");
        assert_eq!(i.duration, Some(215.0));
        assert!(track_info(&json!({"title":"Song"})).is_none());
        assert!(track_info(&json!({"id":1})).is_none());
    }

    #[test]
    fn graphql_track_lists() {
        // getTracks (реальная схема: getTracks { id title duration artists { title } })
        let v = json!({"data":{"getTracks":[
            {"id":"1","title":"Флаг нам","duration":226,"artists":[{"title":"Полюса"}]},
            {"id":"2","title":"Другая","duration":190,"artists":[{"title":"Полюса"}]}
        ]}});
        let l = track_list(&v);
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].artist, "Полюса");
        // playlistTracks
        let v = json!({"data":{"playlistTracks":[
            {"id":"3","title":"A","duration":100,"artists":[{"title":"X"}]}
        ]}});
        assert_eq!(track_list(&v)[0].title, "A");
        // search.tracks.items
        let v = json!({"data":{"search":{"tracks":{"items":[
            {"id":"4","title":"B","duration":110,"artists":[{"title":"Y"}]}
        ]}}}});
        assert_eq!(track_list(&v)[0].id, "4");
        // quickSearch.content: треки вперемешку с артистами/релизами
        let v = json!({"data":{"quickSearch":{"content":[
            {"id":"5","title":"C","duration":120,"artists":[{"title":"Z"}]},
            {"id":"10","title":"Артист"}
        ]}}});
        let l = track_list(&v);
        assert_eq!(l.len(), 1, "без duration/artists это не трек: {l:?}");
        assert_eq!(l[0].title, "C");
    }

    #[test]
    fn release_metadata_shapes() {
        // tiny/releases: result.releases как объект {id: {...}}
        let v = json!({"result":{"releases":{"99":{"title":"Релиз","track_ids":[1,2]}}}});
        assert_eq!(release_track_ids(&v), ["1", "2"]);
        assert_eq!(release_title(&v).as_deref(), Some("Релиз"));
        // и как массив
        let v = json!({"result":{"releases":[{"title":"X","track_ids":["7"]}]}});
        assert_eq!(release_track_ids(&v), ["7"]);
        assert_eq!(release_title(&v).as_deref(), Some("X"));
        assert!(release_track_ids(&json!({})).is_empty());
    }

    #[test]
    fn browser_page_fallback_parses_embedded_json() {
        let html = r#"<html><head><meta property="og:title" content="Плейлист — Звук"/></head><body>
            <script id="__NEXT_DATA__" type="application/json">{"data":{"tracks":[
                {"id":11,"title":"Флаг нам","artists":[{"title":"Полюса"}],"duration":226},
                {"id":12,"title":"Другая","artists":[{"title":"Полюса"}],"duration":190}
            ]}}</script>
            </body></html>"#;
        let tracks = browser_page_tracks(html);
        assert_eq!(tracks.len(), 2);
        assert_eq!(tracks[0].title, "Флаг нам");
        assert_eq!(browser_page_title(html).as_deref(), Some("Плейлист"));
        assert!(browser_page_tracks("<html>Just a moment...</html>").is_empty());
        assert!(browser_page_tracks("").is_empty());
    }

    // ---------- поиск замены ----------

    fn cand(id: &str, title: &str, artist: &str, d: f64) -> TrackInfo {
        TrackInfo {
            id: id.into(),
            title: title.into(),
            artist: artist.into(),
            duration: Some(d),
            isrc: None,
        }
    }

    #[test]
    fn pick_filters_and_duration_tolerance() {
        let cands = vec![
            cand("1", "Флаг нам", "Полюса", 226.0),
            cand("2", "Флаг нам (sped up)", "Полюса", 190.0),
            cand("3", "Другая", "Полюса", 226.0),
        ];
        // ±2 с: 227.0 и 225.0 проходят, 229.0 — уже нет
        assert_eq!(
            pick_candidates(cands.clone(), "Полюса", "Флаг нам", Some(227.0), None)
                .unwrap()
                .id,
            "1"
        );
        assert_eq!(
            pick_candidates(cands.clone(), "Полюса", "Флаг нам", Some(225.0), None)
                .unwrap()
                .id,
            "1"
        );
        assert!(pick_candidates(cands.clone(), "Полюса", "Флаг нам", Some(229.0), None).is_none());
        // sped up отсекается даже при совпавшей длительности
        assert!(pick_candidates(
            vec![cand("2", "Флаг нам (sped up)", "Полюса", 226.0)],
            "Полюса",
            "Флаг нам",
            Some(226.0),
            None
        )
        .is_none());
        // ISRC точнее текстового совпадения
        let mut by_isrc = cand("4", "Совсем другое", "Кто-то", 200.0);
        by_isrc.isrc = Some("RUUM72000001".into());
        assert_eq!(
            pick_candidates(
                vec![by_isrc],
                "Полюса",
                "Флаг нам",
                None,
                Some("RU-UM7-20-00001")
            )
            .unwrap()
            .id,
            "4"
        );
        // ISRC не совпал, текст не совпал — ничего
        let x = cand("5", "Чужое", "Кто-то", 200.0);
        assert!(
            pick_candidates(vec![x], "Полюса", "Флаг нам", Some(200.0), Some("JPX001")).is_none()
        );
    }

    // ---------- файл: строгий fLaC и MP4-обёртка ----------

    #[test]
    fn sniff_classifies_flac_mp4_and_junk() {
        assert_eq!(sniff_head(b"fLaC\x00\x00\x00\x22"), Sniff::Flac);
        assert_eq!(
            sniff_head(b"\x00\x00\x00\x20ftypM4A \x00\x00\x00\x00"),
            Sniff::Mp4
        );
        assert_eq!(sniff_head(b"ID3\x03"), Sniff::Other);
        assert_eq!(sniff_head(b"<!DOCTYPE html><html>"), Sniff::Other);
        assert_eq!(sniff_head(b"fLa"), Sniff::Other);
        assert_eq!(sniff_head(b""), Sniff::Other);
        assert!(file_is_flac(b"fLaC\x00"));
        assert!(!file_is_flac(b"ID3\x03"));
    }

    #[test]
    fn validate_file_works_on_temp() {
        let dir = std::env::temp_dir().join(format!("vgd-zvuk-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ok = dir.join("ok.flac");
        std::fs::write(&ok, b"fLaC\x00\x00\x00\x22audio").unwrap();
        assert!(validate_file(&ok).is_ok());
        assert!(ok.exists(), "валидный файл не удаляется");
        let bad = dir.join("bad.flac");
        std::fs::write(&bad, b"ID3\x03mp3").unwrap();
        assert!(validate_file(&bad).is_err());
        assert!(!bad.exists(), "мусор убирается");
        // MP4-обёртка: не мусор (данные там настоящие), но и не готовый FLAC.
        let mp4 = dir.join("mp4.flac");
        std::fs::write(&mp4, b"\x00\x00\x00\x20ftypM4A \x00\x00\x00\x00").unwrap();
        assert!(validate_file(&mp4).is_err());
        assert!(mp4.exists(), "MP4-обёртку не удаляем до распаковки");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---------- поток: формы ответа ----------

    #[test]
    fn stream_url_shapes() {
        // tiny/track/stream: result.stream
        assert_eq!(
            stream_url_of(&json!({"result":{"stream":"https://cdn.zvuk.com/a.flac","expire":123}}))
                .as_deref(),
            Some("https://cdn.zvuk.com/a.flac")
        );
        // обёртки data/result и поле url
        assert_eq!(
            stream_url_of(&json!({"status":"success","data":{"url":"https://cdn.zvuk.com/b.mp3"}}))
                .as_deref(),
            Some("https://cdn.zvuk.com/b.mp3")
        );
        assert!(stream_url_of(&json!({"url":null})).is_none());
        assert!(stream_url_of(&json!({"expires":1})).is_none());
        assert!(stream_url_of(&json!({"url":"not-http"})).is_none());
    }

    #[test]
    fn token_required_is_trimmed() {
        let mut s = Settings::default();
        assert!(token_of(&s).is_none());
        s.zvuk_token = "  ".into();
        assert!(token_of(&s).is_none());
        s.zvuk_token = " tok ".into();
        assert_eq!(token_of(&s), Some("tok"));
    }

    #[test]
    fn query_struct_is_creatable() {
        let q = Query {
            artist: "Полюса",
            title: "Флаг нам",
            duration: Some(226.0),
            isrc: None,
        };
        assert_eq!(q.title, "Флаг нам");
    }
}
