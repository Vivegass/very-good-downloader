//! Internet Archive (archive.org): оригинальные FLAC-раздачи (album_recordings и другие
//! коллекции), без входа. Подключён к каскаду музыки как источник `ia` (см.
//! downloader/music_dl.rs). Отдаёт только настоящий FLAC — в lossy-форматах пропускается.
//!
//! Как это работает:
//! 1. `advancedsearch.php` — JSON-выдача: `mediatype:(audio) AND format:(FLAC)`, сортировка
//!    по популярности (`downloads desc`); у каждого элемента — identifier, title, creator.
//! 2. `metadata/<identifier>` — JSON раздачи: заголовок, автор и список файлов с форматом,
//!    размером, длительностью (`length`) и `source: "original"` у оригиналов.
//! 3. Файл сверяется с искомым треком жёстко: название (тег title или очищенное имя
//!    файла — название альбома не выдаёт себя за трек), исполнитель (обязателен) и
//!    длительность (±7 с); раздачи шеллака-78, аудиокниг, старого радио и подкастов
//!    отсеиваются целиком. Оригиналы (`source == "original"`) предпочтительнее
//!    производных. Скачивание — `download/<identifier>/<файл>`, затем проверка магии `fLaC`.
//!
//! Адреса только archive.org: страницы раздач — `/details/<id>`, файлы — `/download/<id>/…`.

use serde_json::Value;
use std::path::Path;
use std::time::{Duration, Instant};
use crate::i18n::tr;
use crate::tr_format;

/// Домен Internet Archive.
pub const HOST: &str = "archive.org";
const API: &str = "https://archive.org";
/// Заголовок как у браузера.
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0 Safari/537.36";

// ---------- ссылки ----------

/// Identifier раздачи из ссылки: `https://archive.org/details/<id>` (или `/download/<id>`).
/// Identifier без путей и `..` — в его адресе нечего вырезать.
pub fn item_id(url: &str) -> Option<String> {
    let rest = url.split("://").nth(1)?;
    let (host, path) = rest.split_once('/')?;
    let host = host.to_ascii_lowercase();
    let host = host.split(':').next().unwrap_or("");
    if host != HOST && !host.ends_with(&format!(".{HOST}")) {
        return None;
    }
    let path = path.split(['?', '#']).next()?;
    // Идентификатор — только первый сегмент раздела; путь с «..» не пропускается.
    if path.split('/').any(|s| s.contains("..")) {
        return None;
    }
    let mut segs = path.split('/');
    let kind = segs.next()?;
    if !matches!(kind, "details" | "download") {
        return None;
    }
    let id = crate::music::percent_decode_str(segs.next()?)
        .trim()
        .to_string();
    if id.is_empty() || id.contains('/') || id.contains("..") {
        return None;
    }
    Some(id)
}

/// Адрес страницы раздачи.
pub fn details_url(id: &str) -> String {
    format!("{API}/details/{id}")
}

/// Прямой адрес файла: каждый сегмент пути кодируется отдельно (слэши остаются разделителями).
pub fn download_url(id: &str, name: &str) -> String {
    let enc = name
        .split('/')
        .filter(|s| !s.is_empty())
        .map(qenc)
        .collect::<Vec<_>>()
        .join("/");
    format!("{API}/download/{id}/{enc}")
}

/// Кодирование сегмента пути (пробелы и юникод — байтами, `/` не встречается внутри сегмента).
fn qenc(s: &str) -> String {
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

/// Обложка раздачи: стандартная услуга archive.org, работает для любой раздачи.
pub fn cover_url(id: &str) -> String {
    format!("{API}/services/img/{id}")
}

// ---------- выдача поиска ----------

/// Результат поиска: identifier, название, автор и просмотры (популярность).
#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub id: String,
    pub title: String,
    pub creator: String,
    pub downloads: u64,
}

/// Поиск FLAC-раздач: `mediatype:(audio) AND format:(FLAC)`, популярные первыми.
pub fn search_items(q: &str, rows: usize) -> Result<Vec<Candidate>, String> {
    let q = q.trim();
    if q.is_empty() {
        return Ok(Vec::new());
    }
    let url = format!(
        "{API}/advancedsearch.php?q={}&fl%5B%5D=identifier&fl%5B%5D=title&fl%5B%5D=creator&fl%5B%5D=downloads&rows={}&sort%5B%5D=downloads+desc&output=json",
        qenc(q),
        rows.clamp(1, 50)
    );
    let v = crate::http::get(&url)
        .ua(UA)
        .timeout(40)
        .retries(2)
        .json()?;
    Ok(parse_search(&v))
}

/// Документы выдачи advancedsearch: только с identifier.
pub fn parse_search(v: &Value) -> Vec<Candidate> {
    v["response"]["docs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|d| {
            let id = crate::music::s(d, "identifier");
            if id.is_empty() {
                return None;
            }
            Some(Candidate {
                id,
                title: crate::music::s(d, "title"),
                creator: text_of(&d["creator"]),
                downloads: d["downloads"].as_u64().unwrap_or(0),
            })
        })
        .collect()
}

/// Значение-строка или массив строк → «a, b, c».
pub fn text_of(v: &Value) -> String {
    match v {
        Value::String(s) => s.trim().to_string(),
        Value::Array(a) => a
            .iter()
            .filter_map(|x| x.as_str().map(|s| s.trim().to_string()))
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(", "),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

/// Значение-строка или массив строк → список строк (коллекции и темы раздачи).
fn strings_of(v: &Value) -> Vec<String> {
    let mut out: Vec<String> = match v {
        Value::String(s) => vec![s.trim().to_string()],
        Value::Array(a) => a
            .iter()
            .filter_map(|x| x.as_str().map(|s| s.trim().to_string()))
            .collect(),
        _ => Vec::new(),
    };
    out.retain(|s| !s.is_empty());
    out
}

/// Запрос для поиска «исполнитель + название» в FLAC-раздачах.
/// Автор и название в кавычках — точная фраза, не слова по отдельности.
/// Хвостовые пометки года/издания (`- 2017`, `(Remastered)`) отбрасываются:
/// они есть у релиза, но не в названии трека.
pub fn build_query(artist: &str, title: &str) -> String {
    let clean = |s: &str| crate::query::strip_edition_suffix(&s.replace('"', " "));
    let artist = clean(artist);
    let title = clean(title);
    let mut parts = Vec::new();
    if !artist.is_empty() {
        parts.push(format!("creator:(\"{artist}\")"));
    }
    if !title.is_empty() {
        parts.push(format!("title:(\"{title}\")"));
    }
    if parts.is_empty() {
        return String::new();
    }
    format!(
        "({}) AND mediatype:(audio) AND format:(FLAC)",
        parts.join(" OR ")
    )
}

/// Точный запрос только по названию трека: у популярных артистов совпадение
/// тонет под их сборниками в выдаче `(creator OR title)`, поэтому поиск
/// начинается с фразы по названию.
pub fn build_title_query(title: &str) -> String {
    let title = crate::query::strip_edition_suffix(&title.replace('"', " "));
    if title.is_empty() {
        return String::new();
    }
    format!("title:(\"{title}\") AND mediatype:(audio) AND format:(FLAC)")
}

/// Латинские алиасы (ромадзи/английское написание) для нелатинского запроса:
/// («残酷な天使のテーゼ» → «A Cruel Angel's Thesis»). MusicBrainz, а если он
/// недоступен или не дал латинских имён — iTunes Search API. Пусто, если запрос
/// уже латинский или оба сервиса не ответили.
pub fn alias_variants(artist: &str, title: &str) -> Vec<String> {
    let text = format!("{} {}", artist.trim(), title.trim())
        .trim()
        .to_string();
    if text.is_empty() || !crate::query::has_native_script(&text) {
        return Vec::new();
    }
    let deadline = Instant::now() + Duration::from_secs(8);
    let mut out: Vec<String> = Vec::new();
    for variant in crate::query::latin_variants(artist, title, deadline) {
        let variant = crate::query::clean_outgoing_query(&variant);
        if variant.is_empty()
            || crate::query::has_native_script(&variant)
            || !variant.chars().any(|c| c.is_alphabetic())
        {
            continue;
        }
        if !out.contains(&variant) {
            out.push(variant);
        }
        if out.len() >= 3 {
            break;
        }
    }
    out
}

// ---------- метаданные раздачи ----------

/// Файл раздачи.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct IaFile {
    /// путь внутри раздачи, например «disc1/01. Song.flac»
    pub name: String,
    /// название трека (у некоторых раздач совпадает с именем файла)
    pub title: String,
    /// формат по метаданным («Flac», «24bit Flac», «VBR MP3», …)
    pub format: String,
    pub size: u64,
    /// секунды (в метаданных — «1424.6» или «23:44.6»)
    pub length: Option<f64>,
    /// номер трека в раздаче
    pub track: Option<u32>,
    /// «original» — оригинал, «derivative» — производная копия
    pub source: String,
    /// исполнитель файла (теги creator/artist — у части раздач они на уровне файла)
    pub creator: String,
    /// у производных файлов — имя исходника («01 Track.wav»), как его отдаёт archive.org.
    /// Разбирается вручную в `parse_item` (пусто, если archive.org его не отдал).
    pub original: Option<String>,
}

/// Раздача: заголовок, автор и файлы.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct IaItem {
    pub id: String,
    pub title: String,
    pub creator: String,
    /// коллекции и темы раздачи (collection/subject): «78rpm», «georgeblood»,
    /// «librivox», «oldtimeradio», «podcasts» — мусор для музыкального поиска.
    pub collections: Vec<String>,
    pub files: Vec<IaFile>,
}

impl IaItem {
    /// FLAC-файлы раздачи (формат и имя файла — оба .flac).
    pub fn flac_files(&self) -> Vec<&IaFile> {
        self.files
            .iter()
            .filter(|f| {
                f.format.to_ascii_lowercase().contains("flac")
                    && f.name.to_ascii_lowercase().ends_with(".flac")
            })
            .collect()
    }
}

/// Расширение файла в нижнем регистре, без точки.
fn file_ext(f: &IaFile) -> String {
    f.name.rsplit('.').next().unwrap_or("").to_ascii_lowercase()
}

/// Исходники, из которых производный FLAC считается честным lossless.
const LOSSLESS_SOURCE_EXTS: &[&str] = &["wav", "aif", "aiff", "wv", "ape", "flac"];

/// Честный ли это lossless-файл. Оригинальный FLAC — да. Производный FLAC —
/// только если его `original` указывает на оригинальный lossless-файл раздачи
/// (.wav/.aif/.aiff/.wv/.ape/.flac): производная копия от MP3 — тот же lossy,
/// просто переупакованный. Сравнение имени — без учёта регистра и ведущего `/`.
pub fn is_trusted_lossless_file(file: &IaFile, all_files: &[IaFile]) -> bool {
    if !file.name.to_ascii_lowercase().ends_with(".flac") {
        return false;
    }
    match file.source.as_str() {
        "original" => true,
        "derivative" => {
            let Some(original) = file.original.as_deref() else {
                return false;
            };
            let original = original.trim_start_matches('/').to_ascii_lowercase();
            if original.is_empty() {
                return false;
            }
            all_files.iter().any(|f| {
                f.name.trim_start_matches('/').to_ascii_lowercase() == original
                    && f.source == "original"
                    && LOSSLESS_SOURCE_EXTS.contains(&file_ext(f).as_str())
            })
        }
        _ => false,
    }
}

/// Метаданные раздачи: `https://archive.org/metadata/<id>`. Пустой ответ — раздачи нет.
pub fn fetch_item(id: &str) -> Result<IaItem, String> {
    let v = crate::http::get(&format!("{API}/metadata/{id}"))
        .ua(UA)
        .timeout(40)
        .retries(2)
        .json()?;
    parse_item(id, &v)
}

/// Разобрать ответ metadata (чистая функция — для offline-тестов).
pub fn parse_item(id: &str, v: &Value) -> Result<IaItem, String> {
    let meta = &v["metadata"];
    let title = crate::music::s(meta, "title");
    if title.is_empty() {
        return Err(tr("раздача Internet Archive недоступна или её нет", "Internet Archive item unavailable or not found").into());
    }
    let files: Vec<IaFile> = v["files"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| {
            let name = crate::music::s(f, "name");
            if name.is_empty() || name.contains("..") {
                return None;
            }
            // Исполнитель файла: тег creator, если его нет — тег artist.
            let creator = {
                let c = text_of(&f["creator"]);
                if c.is_empty() {
                    text_of(&f["artist"])
                } else {
                    c
                }
            };
            Some(IaFile {
                title: crate::music::s(f, "title"),
                format: crate::music::s(f, "format"),
                size: f["size"]
                    .as_u64()
                    .unwrap_or_else(|| crate::music::s(f, "size").trim().parse().unwrap_or(0)),
                length: parse_length(&f["length"]),
                track: crate::music::s(f, "track").trim().parse().ok(),
                source: crate::music::s(f, "source"),
                creator,
                original: f["original"]
                    .as_str()
                    .map(|o| o.trim().trim_start_matches('/').to_string())
                    .filter(|o| !o.is_empty()),
                name,
            })
        })
        .collect();
    let mut collections = strings_of(&meta["collection"]);
    collections.extend(strings_of(&meta["subject"]));
    collections.sort();
    collections.dedup();
    Ok(IaItem {
        id: id.to_string(),
        title,
        creator: text_of(&meta["creator"]),
        collections,
        files,
    })
}

/// Длительность файла: «1424.6» — секунды, «23:44.6» или «1:02:03» — время, иначе None.
fn parse_length(v: &Value) -> Option<f64> {
    let s = match v {
        Value::Number(n) => return n.as_f64(),
        Value::String(s) => s.trim(),
        _ => return None,
    };
    if s.contains(':') {
        let mut total = 0.0;
        for p in s.split(':') {
            let n: f64 = p.parse().ok()?;
            total = total * 60.0 + n;
        }
        Some(total)
    } else {
        s.parse().ok()
    }
}

/// Название трека из файла: последний сегмент пути без расширения и ведущего номера.
pub fn file_title(f: &IaFile) -> String {
    let stem = f.name.rsplit('/').next().unwrap_or(&f.name);
    let stem = crate::music::percent_decode_str(stem);
    let stem = stem.strip_suffix(".flac").unwrap_or(&stem);
    let stem = stem.strip_suffix(".wav").unwrap_or(stem);
    let stem = stem.strip_suffix(".mp3").unwrap_or(stem);
    strip_track_number(stem.trim())
}

/// Ведущий номер («01. Song» → «Song», «99 Luftballons» остаётся целиком).
fn strip_track_number(title: &str) -> String {
    let t = title.trim();
    let Some(i) = t.find(|c: char| !c.is_ascii_digit()) else {
        return t.to_string();
    };
    if i == 0 || i > 4 {
        return t.to_string();
    }
    // После номера — пробелы и разделитель «-» или «.»: «01. Song», «01 - Song», «01-Song».
    let sep = t[i..].trim_start_matches(' ');
    let Some(rest) = sep.strip_prefix(['-', '.', '\u{2013}']) else {
        return t.to_string();
    };
    let rest = rest.trim();
    if rest.is_empty() {
        t.to_string()
    } else {
        rest.to_string()
    }
}

// ---------- мусорные раздачи ----------

/// Мусор для музыкального поиска: шеллак-78 и оцифровки George Blood, аудиокниги
/// LibriVox, старое радио и подкасты. Сверяются по «плоским» строкам (без знаков
/// и пробелов: «Old Time Radio» → «oldtimeradio»).
const JUNK_TOPICS: &[&str] = &["78rpm", "georgeblood", "librivox", "oldtimeradio", "podcasts"];

/// Только буквы и цифры в нижнем регистре: метки сверяются без знаков и пробелов.
fn flat_text(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

/// Раздача-мусор для музыкального поиска → название мусорной метки. Шеллак-78 — по
/// идентификатору (`78_…`) и по темам/коллекциям; аудиокниги, старое радио и подкасты
/// — по темам/коллекциям. Исключение: искомый исполнитель сам явно назван в метке или
/// идентификаторе — значит ищут именно его запись (артист шеллака, выпуск LibriVox).
pub fn junk_reason(item: &IaItem, want: &crate::music::Track) -> Option<String> {
    let artist = flat_text(&want.artist);
    let id = item.id.to_ascii_lowercase();
    let id_flat = flat_text(&id);
    let topics = flat_text(&item.collections.join(" "));
    // «Ищут именно его»: исполнитель назван в метках или в идентификаторе раздачи.
    let named = |text: &str| !artist.is_empty() && text.contains(&artist);
    let keep = named(&topics) || named(&id_flat);
    if let Some(t) = JUNK_TOPICS.iter().find(|t| topics.contains(*t)) {
        if !keep {
            return Some((*t).to_string());
        }
    }
    // `78_…` — шеллак (Great 78 Project). `lp_…` отсеивается теми же темами/коллекциями:
    // обычные LP-ризы album_recordings с чистыми коллекциями — легитимный источник.
    if id.starts_with("78_") && !keep {
        return Some("78rpm".into());
    }
    None
}

/// Шеллак-78 уже по идентификатору выдачи (коллекции запрашиваются только вместе с
/// метаданными): такой кандидат пропускается ещё до запроса метаданных.
pub fn junk_identifier(id: &str, want: &crate::music::Track) -> bool {
    if !id.to_ascii_lowercase().starts_with("78_") {
        return false;
    }
    let artist = flat_text(&want.artist);
    artist.is_empty() || !flat_text(id).contains(&artist)
}

// ---------- жёсткая сверка файла ----------

/// Кандидаты названия из имени файла: у «Исполнитель - Альбом - 07 Трек» остаётся
/// «Трек» — название альбома и чужой исполнитель не матчятся вместо трека. Хвост
/// берётся с номером и без (номер мог быть частью названия: «Nena - 99 Luftballons»);
/// если номером хвост не выглядит («Nirvana - Smells Like Teen Spirit»), годен и весь
/// стем — « - » там внутри названия.
pub fn stem_titles(f: &IaFile) -> Vec<String> {
    let full = file_title(f);
    let Some(pos) = full.rfind(" - ") else {
        return vec![full];
    };
    let last = full[pos + 3..].trim();
    let stripped = strip_segment_number(last);
    let mut out = vec![stripped.clone()];
    if stripped != last {
        out.push(last.to_string());
    } else {
        out.push(full);
    }
    out
}

/// Очищенное название из имени файла: первый (без номера) кандидат [`stem_titles`].
pub fn clean_stem(f: &IaFile) -> String {
    stem_titles(f).remove(0)
}

/// Ведущий номер сегмента после « - »: «06 Tetris Theme A» → «Tetris Theme A».
/// В отличие от [`strip_track_number`] разделитель после номера не обязателен —
/// дефис уже съело « - », по которому резался префикс.
fn strip_segment_number(seg: &str) -> String {
    let t = seg.trim();
    let Some(i) = t.find(|c: char| !c.is_ascii_digit()) else {
        return t.to_string();
    };
    if i == 0 || i > 4 {
        return t.to_string();
    }
    let rest = t[i..].trim_start_matches([' ', '-', '.']).trim();
    if rest.is_empty() {
        t.to_string()
    } else {
        rest.to_string()
    }
}

/// Префикс имени файла до первого « - » — часто там исполнитель («Artist - 01 Song.flac»);
/// без разделителя — само имя файла (у части раздач автор есть только в нём).
fn stem_prefix(f: &IaFile) -> String {
    let stem = file_title(f);
    stem.split(" - ").next().unwrap_or("").trim().to_string()
}

/// Жёсткая сверка одного файла с искомым треком: строгое название (тег title или
/// очищенное имя файла), обязательный исполнитель и длительность ±7 с.
fn file_hit(
    item: &IaItem,
    f: &IaFile,
    want: &crate::music::Track,
    artist_aliases: &[String],
) -> bool {
    // Длительность: обе известны — разрыв не больше ±7 с. В метаданных раздачи её
    // нет — файл сверится по реальной длительности после скачивания (downloader).
    if let Some(d) = want.duration.filter(|d| *d > 0.0) {
        if let Some(l) = f.length {
            if (l - d).abs() > 7.0 {
                return false;
            }
        }
    }
    // Название: тег title (кроме случая, когда тег — название самой раздачи:
    // иначе имя альбома матчится вместо трека) и кандидаты из имени файла.
    let mut titles: Vec<String> = Vec::new();
    if !f.title.trim().is_empty()
        && crate::music::normalize(&f.title) != crate::music::normalize(&item.title)
    {
        titles.push(f.title.trim().to_string());
    }
    for t in stem_titles(f) {
        if !t.trim().is_empty() && !titles.iter().any(|x| x == &t) {
            titles.push(t);
        }
    }
    if !titles
        .iter()
        .any(|t| crate::lossless_gw::title_matches(&want.title, t))
    {
        return false;
    }
    // Исполнитель: creator и название раздачи, creator/artist файла, префикс имени
    // файла. Совсем чужой исполнитель не проходит; у кириллицы и CJK — латинские
    // алиасы из MusicBrainz.
    let mut sources = vec![item.creator.as_str(), f.creator.as_str(), item.title.as_str()];
    let prefix = stem_prefix(f);
    if !prefix.is_empty() {
        sources.push(prefix.as_str());
    }
    let hay = sources.join(" ");
    let artist_ok = |a: &str| !a.trim().is_empty() && crate::lossless_gw::artist_matches(a, &hay);
    want.artist.trim().is_empty()
        || artist_ok(&want.artist)
        || artist_aliases.iter().any(|a| artist_ok(a))
}

/// Латинские алиасы исполнителя (ромадзи/английское написание из MusicBrainz):
/// авторы раздач archive.org обычно латиницей, кириллические/CJK-запросы без них
/// исполнителя не сверят. Пусто, если запрос уже латинский или MusicBrainz молчит.
pub fn artist_alias_variants(artist: &str) -> Vec<String> {
    let artist = artist.trim();
    if artist.is_empty() || !crate::query::has_native_script(artist) {
        return Vec::new();
    }
    let deadline = Instant::now() + Duration::from_secs(8);
    crate::query::musicbrainz_variants(artist, deadline)
        .into_iter()
        .filter(|v| !v.trim().is_empty() && !crate::query::has_native_script(v))
        .take(3)
        .collect()
}

/// Жёсткая проверка файла: название, автор и длительность раздачи против искомого трека.
///
/// Раздачи-мусор (шеллак-78, аудиокниги, старое радио, подкасты) не рассматриваются
/// вовсе ([`junk_reason`]). Приоритет 1 — честный FLAC (`source == "original"` или
/// доверенный `derivative` от lossless-оригинала, см. [`is_trusted_lossless_file`]):
/// производный FLAC мог быть пережат из lossy, поэтому производные без
/// подтверждённого lossless-исходника не берутся. Приоритет 2 (резерв) —
/// оригинальный WAV (`source == "original"`), когда подходящего FLAC в раздаче нет:
/// его потом программа перекодирует в FLAC.
pub fn find_file<'a>(item: &'a IaItem, want: &crate::music::Track) -> Option<&'a IaFile> {
    find_file_precise(item, want, &[], &[])
}

/// Как [`find_file`], но если название не совпало, пробует латинские алиасы
/// (ромадзи/английское написание из MusicBrainz/iTunes) как название искомого трека.
pub fn find_file_with_aliases<'a>(
    item: &'a IaItem,
    want: &crate::music::Track,
    aliases: &[String],
) -> Option<&'a IaFile> {
    find_file_precise(item, want, aliases, &[])
}

/// Полная жёсткая проверка: латинские алиасы названия (`title_aliases`) и латинские
/// алиасы исполнителя (`artist_aliases`) добавляются к сверке.
pub fn find_file_precise<'a>(
    item: &'a IaItem,
    want: &crate::music::Track,
    title_aliases: &[String],
    artist_aliases: &[String],
) -> Option<&'a IaFile> {
    if junk_reason(item, want).is_some() {
        return None;
    }
    let hit = |title: &str| -> Option<&'a IaFile> {
        let mut alt = want.clone();
        alt.title = title.trim().to_string();
        // Приоритет 1: честный FLAC.
        if let Some(f) = item
            .flac_files()
            .into_iter()
            .find(|f| {
                is_trusted_lossless_file(f, &item.files) && file_hit(item, f, &alt, artist_aliases)
            })
        {
            return Some(f);
        }
        // Приоритет 2: оригинальный WAV — резерв, если честного FLAC в раздаче нет.
        item.files.iter().find(|f| {
            f.source == "original"
                && f.name.to_ascii_lowercase().ends_with(".wav")
                && file_hit(item, f, &alt, artist_aliases)
        })
    };
    for title in std::iter::once(want.title.as_str()).chain(title_aliases.iter().map(String::as_str))
    {
        if title.trim().is_empty() {
            continue;
        }
        if let Some(f) = hit(title) {
            return Some(f);
        }
    }
    None
}

/// Раздача → список треков для `music::resolve`: FLAC-файлы раздачи, каждый как трек.
/// Обложка — стандартная услуга archive.org; имя файла остаётся в ключе (для прямого скачивания).
pub fn item_list(item: &IaItem) -> Result<crate::music::MusicList, String> {
    let files = item.flac_files();
    if files.is_empty() {
        return Err(tr("в раздаче Internet Archive нет FLAC-файлов", "no FLAC files in Internet Archive item").into());
    }
    let cover = cover_url(&item.id);
    let tracks = files
        .iter()
        .map(|f| crate::music::Track {
            artist: item.creator.clone(),
            title: {
                let t = f.title.trim();
                if t.is_empty() {
                    file_title(f)
                } else {
                    t.to_string()
                }
            },
            album: item.title.clone(),
            duration: f.length,
            cover: Some(cover.clone()),
            source: None,
            key: format!("ia:{}:{}", item.id, f.name),
            ..Default::default()
        })
        .collect();
    Ok(crate::music::MusicList {
        name: item.title.clone(),
        service: "Internet Archive".into(),
        tracks,
        note: None,
        by_album: false,
        single: files.len() == 1,
    })
}

// ---------- скачивание ----------
/// Скачать FLAC/WAV-файл раздачи и проверить магию формата (по расширению адресата:
/// у .wav это «RIFF», у остальных — «fLaC»).
pub fn download(url: &str, dst: &Path) -> Result<(), String> {
    let expect_wav = dst.to_string_lossy().to_ascii_lowercase().ends_with(".wav");
    let status = crate::http::get(url)
        .ua(UA)
        .timeout(1800)
        .retries(2)
        .download_checked(dst, |part| check_magic(part, expect_wav))?;
    if status != 200 {
        return Err(tr_format!("Internet Archive: файл отдал код {status}", "Internet Archive: file request returned {status}"));
    }
    Ok(())
}

fn check_magic(dst: &Path, expect_wav: bool) -> Result<(), String> {
    let magic: &[u8; 4] = if expect_wav { b"RIFF" } else { b"fLaC" };
    let mut head = [0u8; 4];
    let n = std::fs::File::open(dst)
        .and_then(|mut f| std::io::Read::read(&mut f, &mut head))
        .unwrap_or(0);
    if n >= 4 && &head[..4] == magic {
        Ok(())
    } else {
        Err(tr_format!("Internet Archive: файл не похож на {}", "Internet Archive: file doesn't look like {}",
            if expect_wav { "WAV" } else { "FLAC" }
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn track_number_utf8() {
        for title in ["01 – Песня", "01-Песня", "01. Песня", "Песня"] {
            assert_eq!(strip_track_number(title), "Песня");
        }
        assert_eq!(strip_track_number("01 –"), "01 –");
    }

    /// Реальный образец ответа metadata (фрагмент lp_journey-thru-an-electric-tube_mike-mainieri):
    /// оригиналы 24bit Flac с длиной в секундах и производные MP3.
    const ITEM_JSON: &str = r#"{
  "metadata": {
    "identifier": "lp_journey-thru-an-electric-tube_mike-mainieri",
    "title": "Journey Thru An Electric Tube",
    "creator": ["Mike Mainieri"],
    "mediatype": "audio",
    "collection": ["album_recordings", "audio_music"],
    "subject": ["Jazz", "Rock"],
    "date": "1968"
  },
  "files": [
    {
      "name": "lp_journey-thru-an-electric-tube_mike-mainieri_reviews.xml",
      "format": "Metadata",
      "size": "1234"
    },
    {
      "name": "disc1/lp_journey-thru-an-electric-tube_mike-mainieri_disc1side1.flac",
      "source": "original",
      "format": "24bit Flac",
      "size": "419831807",
      "length": "1424.6",
      "track": "01",
      "comment": "Processed by SoX"
    },
    {
      "name": "disc1/lp_journey-thru-an-electric-tube_mike-mainieri_disc1side2.flac",
      "source": "original",
      "format": "24bit Flac",
      "size": "416458214",
      "length": "1390.4",
      "track": "02"
    },
    {
      "name": "01 Its All Becoming Clear Now.mp3",
      "source": "derivative",
      "format": "VBR MP3",
      "size": "8123456",
      "length": "234.0",
      "title": "It's All Becoming Clear Now"
    },
    {
      "name": "03. Connecticut Air.flac",
      "source": "original",
      "format": "Flac",
      "size": "21500000",
      "length": "4:11",
      "title": "Connecticut Air",
      "track": "03"
    },
    {
      "name": "03 Connecticut Air (derivative).flac",
      "source": "derivative",
      "format": "Flac",
      "size": "21000000",
      "length": "4:11",
      "title": "Connecticut Air"
    }
  ],
  "item_image": "/0/items/lp_journey-thru-an-electric-tube_mike-mainieri"
}"#;

    fn item() -> IaItem {
        parse_item(
            "lp_journey-thru-an-electric-tube_mike-mainieri",
            &serde_json::from_str(ITEM_JSON).unwrap(),
        )
        .unwrap()
    }

    fn want(title: &str, dur: Option<f64>) -> crate::music::Track {
        crate::music::Track {
            artist: "Mike Mainieri".into(),
            title: title.into(),
            duration: dur,
            ..Default::default()
        }
    }

    fn want_by(artist: &str, title: &str, dur: Option<f64>) -> crate::music::Track {
        crate::music::Track {
            artist: artist.into(),
            title: title.into(),
            duration: dur,
            ..Default::default()
        }
    }

    #[test]
    fn metadata_parses_item_and_files() {
        let it = item();
        assert_eq!(it.id, "lp_journey-thru-an-electric-tube_mike-mainieri");
        assert_eq!(it.title, "Journey Thru An Electric Tube");
        assert_eq!(it.creator, "Mike Mainieri");
        // Коллекции и темы раздачи — для отсева шеллака/аудиокниг/радио/подкастов
        // (порядок отсортированный, повторы склеены).
        assert_eq!(
            it.collections,
            ["Jazz", "Rock", "album_recordings", "audio_music"]
        );
        let flacs = it.flac_files();
        assert_eq!(flacs.len(), 4);
        assert_eq!(flacs[0].source, "original");
        assert_eq!(flacs[0].length, Some(1424.6));
        assert_eq!(flacs[0].track, Some(1));
        assert_eq!(flacs[0].size, 419831807);
        // MP3-производная в FLAC-список не попадает
        assert!(it.files.iter().any(|f| f.format == "VBR MP3"));
    }

    #[test]
    fn metadata_without_title_is_an_error() {
        let v = json!({"files": [], "metadata": {"mediatype": "audio"}});
        assert!(parse_item("x", &v).is_err());
        let v = json!({});
        assert!(parse_item("x", &v).is_err());
    }

    #[test]
    fn length_parses_seconds_and_time() {
        assert_eq!(parse_length(&json!("1424.6")), Some(1424.6));
        assert_eq!(parse_length(&json!("23:44.6")), Some(1424.6));
        assert_eq!(parse_length(&json!("1:02:03")), Some(3723.0));
        assert_eq!(parse_length(&json!(1424.6)), Some(1424.6));
        assert_eq!(parse_length(&json!("abc")), None);
        assert_eq!(parse_length(&Value::Null), None);
    }

    #[test]
    fn file_titles_drop_numbers_and_subdirs() {
        let it = item();
        let flacs = it.flac_files();
        assert_eq!(
            file_title(flacs[0]),
            "lp_journey-thru-an-electric-tube_mike-mainieri_disc1side1"
        );
        // Номер в начале имени файла отбрасывается: «03 Connecticut Air.flac» → «Connecticut Air».
        assert_eq!(file_title(flacs[2]), "Connecticut Air");
        // Название из метаданных файла остаётся как есть (MP3-производная — для сравнения).
        let mp3 = it.files.iter().find(|f| f.format == "VBR MP3").unwrap();
        assert_eq!(mp3.title, "It's All Becoming Clear Now");
    }

    #[test]
    fn hard_match_requires_title_creator_and_length() {
        let it = item();
        // Сторона винила не совпадает с отдельным треком по названию…
        assert_eq!(find_file(&it, &want("Connecticut Air", Some(200.0))), None);
        // …а трек с титулом из метаданных находится вместе с длительностью (4:11 = 251 с).
        assert_eq!(
            find_file(&it, &want("Connecticut Air", Some(251.0))).map(|f| f.name.as_str()),
            Some("03. Connecticut Air.flac")
        );
        // Длительность тоже сверяется: ±8 с, дальше — мимо.
        assert_eq!(find_file(&it, &want("Connecticut Air", Some(400.0))), None);
        // Название «It's All…» есть только у производной MP3 — FLAC-файла с ним нет.
        assert_eq!(
            find_file(&it, &want("It's All Becoming Clear Now", None)),
            None
        );
    }

    #[test]
    fn prefer_original_over_derivative() {
        let it = item();
        // Оба FLAC совпадают — берётся оригинал (source: original), не производная копия.
        let f = find_file(&it, &want("Connecticut Air", Some(251.0))).unwrap();
        assert_eq!(f.source, "original");
        assert_eq!(f.name, "03. Connecticut Air.flac");
        let derivative_only = IaItem {
            files: it
                .files
                .iter()
                .filter(|f| f.source == "derivative" && f.format.contains("Flac"))
                .cloned()
                .collect(),
            ..it.clone()
        };
        // Производный FLAC без подтверждённого lossless-исходника не берётся.
        assert!(find_file(&derivative_only, &want("Connecticut Air", Some(251.0))).is_none());
    }

    /// Раздача с оригинальным WAV и производными FLAC от него и от MP3:
    /// честный производный FLAC принимается, переупакованный из MP3 — нет.
    #[test]
    fn derivative_flac_is_trusted_only_from_lossless_original() {
        let it = IaItem {
            id: "exp_wav".into(),
            title: "WAV Release".into(),
            creator: "Artist".into(),
            collections: Vec::new(),
            files: vec![
                IaFile {
                    name: "01 Track.wav".into(),
                    title: "Track".into(),
                    format: "Wave".into(),
                    size: 40_000_000,
                    length: Some(200.0),
                    track: Some(1),
                    source: "original".into(),
                    creator: String::new(),
                    original: None,
                },
                IaFile {
                    name: "01 Track.flac".into(),
                    title: "Track".into(),
                    format: "Flac".into(),
                    size: 20_000_000,
                    length: Some(200.0),
                    track: Some(1),
                    source: "derivative".into(),
                    creator: String::new(),
                    original: Some("01 Track.wav".into()),
                },
                IaFile {
                    name: "02 Fake.flac".into(),
                    title: "Fake".into(),
                    format: "Flac".into(),
                    size: 20_000_000,
                    length: Some(200.0),
                    track: Some(2),
                    source: "derivative".into(),
                    creator: String::new(),
                    original: Some("02 Fake.mp3".into()),
                },
                IaFile {
                    name: "02 Fake.mp3".into(),
                    title: "Fake".into(),
                    format: "VBR MP3".into(),
                    size: 5_000_000,
                    length: Some(200.0),
                    track: Some(2),
                    source: "original".into(),
                    creator: String::new(),
                    original: None,
                },
                // Производный FLAC от lossy, у которого исходник не найден или не указан.
                IaFile {
                    name: "03 Lost.flac".into(),
                    title: "Lost".into(),
                    format: "Flac".into(),
                    size: 20_000_000,
                    length: Some(200.0),
                    track: Some(3),
                    source: "derivative".into(),
                    creator: String::new(),
                    original: None,
                },
            ],
        };
        // Производный от оригинального WAV — честный; от MP3 и без исходника — нет.
        assert!(is_trusted_lossless_file(&it.files[1], &it.files));
        assert!(!is_trusted_lossless_file(&it.files[2], &it.files));
        assert!(!is_trusted_lossless_file(&it.files[4], &it.files));
        // Сравнение имени исходника без учёта регистра и ведущего «/».
        let mut slash = it.files[1].clone();
        slash.original = Some("/01 TRACK.WAV".into());
        assert!(is_trusted_lossless_file(&slash, &it.files));
        // Трек находится в честном производном FLAC, а не в WAV и не в фейке.
        assert_eq!(
            find_file(&it, &want_by("Artist", "Track", Some(200.0)))
                .map(|f| f.name.as_str()),
            Some("01 Track.flac")
        );
        // Названия других производных не соврут: «Fake» и «Lost» не матчатся из-за lossy-исходника.
        assert_eq!(find_file(&it, &want_by("Artist", "Fake", Some(200.0))), None);
        assert_eq!(find_file(&it, &want_by("Artist", "Lost", Some(200.0))), None);
    }

    /// Если подходящего FLAC в раздаче нет — резерв: оригинальный WAV.
    #[test]
    fn original_wav_is_fallback_when_no_flac() {
        let it = IaItem {
            id: "exp_wav_only".into(),
            title: "WAV Only Release".into(),
            creator: "Artist".into(),
            collections: Vec::new(),
            files: vec![
                IaFile {
                    name: "01. Song.wav".into(),
                    title: "Song".into(),
                    format: "Wave".into(),
                    size: 40_000_000,
                    length: Some(200.0),
                    track: Some(1),
                    source: "original".into(),
                    creator: String::new(),
                    original: None,
                },
                // Производный MP3 не должен выиграть у WAV.
                IaFile {
                    name: "01. Song.mp3".into(),
                    title: "Song".into(),
                    format: "VBR MP3".into(),
                    size: 5_000_000,
                    length: Some(200.0),
                    track: Some(1),
                    source: "derivative".into(),
                    creator: String::new(),
                    original: Some("01. Song.wav".into()),
                },
            ],
        };
        let f = find_file(&it, &want_by("Artist", "Song", Some(200.0))).unwrap();
        assert_eq!(f.name, "01. Song.wav");
        assert_eq!(f.source, "original");
        // Название из имени файла без расширения: «01. Song.wav» → «Song».
        assert_eq!(file_title(f), "Song");
        // Производный WAV (не оригинал) резервом не считается.
        let mut derivative_wav = it.clone();
        derivative_wav.files[0].source = "derivative".into();
        assert!(find_file(&derivative_wav, &want_by("Artist", "Song", Some(200.0))).is_none());
    }

    #[test]
    fn search_response_parses_docs() {
        let v = json!({
            "response": {
                "numFound": 2,
                "docs": [
                    {"identifier": "exp005", "title": "Jeremy Bible - The Journey Of Enoch", "creator": "Jeremy Bible", "downloads": 34533},
                    {"identifier": "lp_journey-thru-an-electric-tube_mike-mainieri", "title": "Journey Thru An Electric Tube", "creator": ["Mike Mainieri"], "downloads": 15016},
                    {"title": "без identifier — не берётся"}
                ]
            }
        });
        let docs = parse_search(&v);
        assert_eq!(docs.len(), 2);
        assert_eq!(docs[0].id, "exp005");
        assert_eq!(docs[0].downloads, 34533);
        assert_eq!(docs[1].creator, "Mike Mainieri");
    }

    #[test]
    fn query_escapes_quotes_and_requires_audio_flac() {
        assert_eq!(
            build_query("Mike \"Mainieri\"", "Journey Thru"),
            "(creator:(\"Mike  Mainieri\") OR title:(\"Journey Thru\")) AND mediatype:(audio) AND format:(FLAC)"
        );
        assert_eq!(
            build_query("", "Only Title"),
            "(title:(\"Only Title\")) AND mediatype:(audio) AND format:(FLAC)"
        );
        assert_eq!(build_query("  ", "   "), "");
    }

    #[test]
    fn query_drops_year_and_edition_suffix() {
        assert_eq!(
            build_query("Artist", "Song - 2017"),
            "(creator:(\"Artist\") OR title:(\"Song\")) AND mediatype:(audio) AND format:(FLAC)"
        );
        assert_eq!(
            build_query("", "残酷な天使のテーゼ (Remastered)"),
            "(title:(\"残酷な天使のテーゼ\")) AND mediatype:(audio) AND format:(FLAC)"
        );
    }

    #[test]
    fn title_query_is_precise() {
        assert_eq!(
            build_title_query("残酷な天使のテーゼ"),
            "title:(\"残酷な天使のテーゼ\") AND mediatype:(audio) AND format:(FLAC)"
        );
        assert_eq!(
            build_title_query("Cruel Angel's Thesis - 2017"),
            "title:(\"Cruel Angel's Thesis\") AND mediatype:(audio) AND format:(FLAC)"
        );
        assert_eq!(build_title_query("   "), "");
    }

    #[test]
    fn alias_titles_match_cross_script_items() {
        let it = item();
        let want = crate::music::Track {
            artist: "Mike Mainieri".into(),
            title: "残酷な天使のテーゼ".into(),
            duration: Some(251.0),
            ..Default::default()
        };
        // Основное название не совпадает, алиас (ромадзи) — да.
        assert_eq!(find_file(&it, &want), None);
        assert_eq!(
            find_file_with_aliases(&it, &want, &["Connecticut Air".into()])
                .map(|f| f.name.as_str()),
            Some("03. Connecticut Air.flac")
        );
    }

    // ---------- журнальные случаи (бой 2026-12: 5 чужих треков из IA) ----------

    /// «Vacations — Telephones» против шеллака «78_cohen-telephones-the-garage_george-l-thompson…»:
    /// название и длительность совпадают, но шеллак-78 не годится для музыки вовсе.
    #[test]
    fn combat_shellac_78_is_rejected() {
        let it = IaItem {
            id: "78_cohen-telephones-the-garage_george-l-thompson-1919".into(),
            title: "Cohen Telephones, The Garage (1919 monologue)".into(),
            creator: "George L. Thompson".into(),
            collections: vec!["78rpm".into(), "georgeblood".into()],
            files: vec![IaFile {
                name: "78_cohen-telephones-the-garage_george-l-thompson-1919.flac".into(),
                title: "Telephones, The Garage".into(),
                format: "Flac".into(),
                size: 10_000_000,
                length: Some(181.0),
                track: None,
                source: "original".into(),
                creator: "George L. Thompson".into(),
                original: None,
            }],
        };
        let w = crate::music::Track {
            artist: "Vacations".into(),
            title: "Telephones".into(),
            duration: Some(181.0),
            ..Default::default()
        };
        // Мусорная метка и идентификатор: раздача отсеивается целиком…
        assert_eq!(junk_reason(&it, &w).as_deref(), Some("78rpm"));
        // …и ещё до запроса метаданных по идентификатору выдачи.
        assert!(junk_identifier(&it.id, &w));
        assert_eq!(find_file(&it, &w), None);
        // Исключение: искомый исполнитель сам явно назван в идентификаторе.
        let own = crate::music::Track {
            artist: "George L. Thompson".into(),
            title: "Telephones".into(),
            duration: Some(181.0),
            ..Default::default()
        };
        assert_eq!(junk_reason(&it, &own), None);
        assert_eq!(find_file(&it, &own).map(|f| f.name.as_str()), Some(it.files[0].name.as_str()));
        // Аудиокниги/радио/подкасты — та же отсевка по темам и коллекциям.
        let audiobook = IaItem {
            id: "hounds_of_the_baskervilles".into(),
            title: "The Hound of the Baskervilles".into(),
            creator: "Arthur Conan Doyle".into(),
            collections: vec!["librivoxaudio".into()],
            files: Vec::new(),
        };
        assert_eq!(junk_reason(&audiobook, &w).as_deref(), Some("librivox"));
    }

    /// «Nikita Kryukov — Choose?» против альбома «Choose Your Character!»
    /// (The 8-Bit Big Band): слово названия есть и в названии альбома, и в имени
    /// файла — но это не трек «Choose?», и исполнитель чужой.
    #[test]
    fn combat_album_title_is_not_the_track() {
        let it = IaItem {
            id: "lp_choose-your-character_the-8-bit-big-band".into(),
            title: "Choose Your Character!".into(),
            creator: "The 8-Bit Big Band".into(),
            collections: vec!["album_recordings".into()],
            files: vec![IaFile {
                name: "The 8-Bit Big Band - Choose Your Character! - 06 Tetris Theme A.flac"
                    .into(),
                // У части раздач тег title — название альбома, не трека.
                title: "Choose Your Character!".into(),
                format: "Flac".into(),
                size: 20_000_000,
                length: Some(200.0),
                track: Some(6),
                source: "original".into(),
                creator: String::new(),
                original: None,
            }],
        };
        let w = crate::music::Track {
            artist: "Nikita Kryukov".into(),
            title: "Choose?".into(),
            duration: Some(200.0),
            ..Default::default()
        };
        assert_eq!(junk_reason(&it, &w), None);
        // Тег title совпадает с названием раздачи — не считается названием трека;
        // в очищенном имени файла «Tetris Theme A» слова «Choose» нет.
        assert_eq!(find_file(&it, &w), None);
        assert_eq!(
            clean_stem(&it.files[0]),
            "Tetris Theme A",
            "префикс «Исполнитель - Альбом - NN» отбрасывается"
        );
        // А трек самого альбома по настоящему названию находится.
        let own = crate::music::Track {
            artist: "The 8-Bit Big Band".into(),
            title: "Tetris Theme A".into(),
            duration: Some(200.0),
            ..Default::default()
        };
        assert_eq!(find_file(&it, &own).map(|f| f.track), Some(Some(6)));
    }

    /// «Tame Impala — Dracula» против «Theme From Legend Of Dracula (Castlevania OST)»:
    /// название и длительность совпадают, но исполнитель совершенно чужой.
    #[test]
    fn combat_foreign_artist_is_rejected() {
        let it = IaItem {
            id: "theme-from-legend-of-dracula-castlevania-ost".into(),
            title: "Theme From Legend Of Dracula (Castlevania OST)".into(),
            creator: "Castlevania".into(),
            collections: Vec::new(),
            files: vec![IaFile {
                name: "05 Theme From Legend Of Dracula.flac".into(),
                title: "Theme From Legend Of Dracula".into(),
                format: "Flac".into(),
                size: 30_000_000,
                length: Some(233.0),
                track: Some(5),
                source: "original".into(),
                creator: String::new(),
                original: None,
            }],
        };
        let w = crate::music::Track {
            artist: "Tame Impala".into(),
            title: "Dracula".into(),
            duration: Some(233.0),
            ..Default::default()
        };
        assert_eq!(junk_reason(&it, &w), None);
        // Ни creator раздачи, ни тег исполнителя файла, ни название, ни префикс имени
        // файла не содержат «Tame Impala» — файл не берётся.
        assert_eq!(find_file(&it, &w), None);
        // Свой файл того же раздачи-вида берётся.
        let own = crate::music::Track {
            artist: "Castlevania".into(),
            title: "Dracula".into(),
            duration: Some(233.0),
            ..Default::default()
        };
        assert_eq!(find_file(&it, &own).map(|f| f.track), Some(Some(5)));
        // Длительность строже, чем была (±7 с, было ±8 с): 241-я секунда уже мимо.
        assert_eq!(
            find_file(
                &it,
                &crate::music::Track {
                    duration: Some(241.0),
                    ..own.clone()
                }
            ),
            None
        );
    }

    /// «Holy Fawn — Yawning» против «Yawning Mondo Qube - 07 Silhouette A» без
    /// исполнителя в запросе: префикс «Исполнитель - NN» из имени файла не выдаёт
    /// себя за совпавшее слово названия.
    #[test]
    fn combat_stem_prefix_does_not_match_the_title() {
        let it = IaItem {
            id: "mondo-qube_yawning-mondo-qube".into(),
            title: "Yawning Mondo Qube".into(),
            creator: String::new(),
            collections: Vec::new(),
            files: vec![IaFile {
                name: "Yawning Mondo Qube - 07 Silhouette A.flac".into(),
                title: "Silhouette A".into(),
                format: "Flac".into(),
                size: 25_000_000,
                length: Some(214.0),
                track: Some(7),
                source: "original".into(),
                creator: String::new(),
                original: None,
            }],
        };
        let w = crate::music::Track {
            title: "Yawning".into(),
            duration: Some(214.0),
            ..Default::default()
        };
        // Исполнителя в запросе нет — по нему не судим; но и «Yawning» в очищенном
        // названии трека («Silhouette A») нет.
        assert_eq!(find_file(&it, &w), None);
        // Настоящий трек находится.
        let own = crate::music::Track {
            title: "Silhouette A".into(),
            duration: Some(214.0),
            ..Default::default()
        };
        assert_eq!(find_file(&it, &own).map(|f| f.track), Some(Some(7)));
    }

    /// «Увула — Сёрф (Live)» против чужого «Louie Louie»: ни названия, ни исполнителя
    /// в кандидате нет — даже кириллический запрос без алиасов ничего не примет.
    #[test]
    fn combat_unrelated_title_and_artist_is_rejected() {
        let it = IaItem {
            id: "louie-louie_the-kingsmen".into(),
            title: "Louie Louie".into(),
            creator: "The Kingsmen".into(),
            collections: Vec::new(),
            files: vec![IaFile {
                name: "Louie Louie.flac".into(),
                title: "Louie Louie".into(),
                format: "Flac".into(),
                size: 15_000_000,
                length: Some(162.0),
                track: None,
                source: "original".into(),
                creator: String::new(),
                original: None,
            }],
        };
        let w = crate::music::Track {
            artist: "Увула".into(),
            title: "Сёрф - Live".into(),
            duration: Some(162.0),
            ..Default::default()
        };
        assert_eq!(find_file(&it, &w), None);
        // Латинский алиас названия не спасёт: слово названия в кандидате отсутствует.
        assert_eq!(
            find_file_with_aliases(&it, &w, &["Surf".into()]),
            None
        );
    }

    #[test]
    fn item_list_turns_flac_files_into_tracks() {
        let it = item();
        let list = item_list(&it).unwrap();
        assert_eq!(list.service, "Internet Archive");
        assert_eq!(list.name, "Journey Thru An Electric Tube");
        assert_eq!(list.tracks.len(), 4);
        assert!(!list.single);
        let t = &list.tracks[0];
        assert_eq!(t.artist, "Mike Mainieri");
        assert_eq!(t.album, "Journey Thru An Electric Tube");
        assert_eq!(t.duration, Some(1424.6));
        assert_eq!(
            t.key,
            "ia:lp_journey-thru-an-electric-tube_mike-mainieri:disc1/lp_journey-thru-an-electric-tube_mike-mainieri_disc1side1.flac"
        );
        assert_eq!(
            t.cover.as_deref(),
            Some("https://archive.org/services/img/lp_journey-thru-an-electric-tube_mike-mainieri")
        );
        // Раздача без FLAC не превращается в список.
        let no_flac = IaItem {
            id: "x".into(),
            title: "Only MP3".into(),
            creator: "Someone".into(),
            collections: Vec::new(),
            files: vec![IaFile {
                name: "a.mp3".into(),
                title: String::new(),
                format: "VBR MP3".into(),
                size: 1,
                length: None,
                track: None,
                source: "derivative".into(),
                creator: String::new(),
                original: None,
            }],
        };
        assert!(item_list(&no_flac).is_err());
    }

    #[test]
    fn item_ids_and_urls_are_checked() {
        assert_eq!(
            item_id("https://archive.org/details/lp_journey-thru-an-electric-tube_mike-mainieri"),
            Some("lp_journey-thru-an-electric-tube_mike-mainieri".into())
        );
        assert_eq!(
            item_id("https://archive.org/details/exp005?noscript=x#y"),
            Some("exp005".into())
        );
        // Чужой домен, другие разделы и пути с «..» не пропускаются.
        assert_eq!(item_id("https://evil.example.org/details/exp005"), None);
        assert_eq!(item_id("https://archive.org/account/settings"), None);
        assert_eq!(item_id("https://archive.org/details/a/b/../c"), None);
        assert_eq!(item_id("https://archive.org/details/"), None);
        assert_eq!(
            download_url("exp005", "disc1/01 Its All Becoming Clear Now.flac"),
            "https://archive.org/download/exp005/disc1/01%20Its%20All%20Becoming%20Clear%20Now.flac"
        );
        assert_eq!(
            download_url("exp005", "а-б.flac"),
            "https://archive.org/download/exp005/%D0%B0-%D0%B1.flac"
        );
        assert_eq!(
            cover_url("exp005"),
            "https://archive.org/services/img/exp005"
        );
        assert_eq!(details_url("exp005"), "https://archive.org/details/exp005");
    }
}
