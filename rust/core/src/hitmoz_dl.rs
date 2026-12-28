//! Hitmoz (hitmoz.org и зеркала): каталог музыки с прямыми MP3 — работает без входа
//! и только в lossy-проходах (нативных FLAC там нет). Поиск по `/search?q=…`,
//! разбор страницы вручную (без regex), файл качается с проверкой магии MP3:
//! сайт умеет отдавать HTML-заглушку или короткое превью вместо целого трека.

use std::collections::HashSet;
use std::path::Path;
use crate::i18n::tr;

/// Браузерный User-Agent: сайт отдаёт полный поиск только «настоящему» браузеру.
const BROWSER_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/146.0.0.0 Safari/537.36";

/// Зеркала каталога в порядке пробования; env `VGD_HITMOZ_DOMAINS` перекрывает список.
pub const MIRRORS: &[&str] = &[
    "https://hitmoz.org",
    "https://hitmox.net",
    "https://hitmotop.com",
    "https://hitmos.fm",
];

/// Базы зеркал для поиска: env-override без хвостового «/» или [`MIRRORS`].
pub fn mirror_bases() -> Vec<String> {
    bases_from_env(std::env::var("VGD_HITMOZ_DOMAINS").ok())
}

/// [`mirror_bases`] с явным значением env — тесты не гоняют переменные процесса.
fn bases_from_env(env: Option<String>) -> Vec<String> {
    match env {
        Some(raw) => {
            let parsed: Vec<String> = raw
                .split([',', ';', ' ', '\t', '\n', '\r'])
                .map(|s| s.trim().trim_end_matches('/').to_string())
                .filter(|s| !s.is_empty())
                .collect();
            if parsed.is_empty() {
                default_bases()
            } else {
                parsed
            }
        }
        None => default_bases(),
    }
}

fn default_bases() -> Vec<String> {
    MIRRORS.iter().map(|s| s.to_string()).collect()
}

/// Найденный трек: прямая ссылка на MP3 и, если удалось, страница трека/зеркала.
#[derive(Clone, Debug, PartialEq)]
pub struct HitmozHit {
    pub title: String,
    pub artist: String,
    pub duration: Option<f64>,
    /// прямая ссылка на .mp3
    pub url: String,
    /// страница трека на зеркале (для «откуда скачано»), если была в href
    pub page_url: String,
}

impl HitmozHit {
    fn empty() -> Self {
        HitmozHit {
            title: String::new(),
            artist: String::new(),
            duration: None,
            url: String::new(),
            page_url: String::new(),
        }
    }
}

/// Разобрать страницу поиска: якоря с `href` на `.mp3` (до `?`/`#`).
///
/// Название/исполнитель — из `data-title`/`data-artist`/`download`, иначе текст якоря,
/// иначе атрибут `title=`, иначе имя файла (basename без расширения, `%20` → пробел).
/// Длительность — первое `MM:SS`/`H:MM:SS` в радиусе ~400 символов после якоря
/// (внутри родительского блока, до следующего якоря). Относительные ссылки
/// резолвятся от `base`; повторные URL отбрасываются.
pub fn parse_hits(html: &str, base: &str) -> Vec<HitmozHit> {
    let mut out: Vec<HitmozHit> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut i = 0;
    while let Some(rel) = html[i..].find("href=\"") {
        let href_start = i + rel + "href=\"".len();
        let Some(href_len) = html[href_start..].find('"') else {
            break;
        };
        let href_close = href_start + href_len;
        let href = &html[href_start..href_close];
        // До ? и #: ищем только прямые файлы, не страницы с параметрами.
        let path = href.split(['?', '#']).next().unwrap_or("");
        if path.to_ascii_lowercase().ends_with(".mp3") {
            let tag_start = anchor_start_before(html, href_start);
            // '>' после закрывающей кавычки href — конец открывающего тега якоря.
            let tag_close = html[href_close..]
                .find('>')
                .map(|p| href_close + p)
                .unwrap_or_else(|| (tag_start + 600).min(html.len() - 1));
            let attrs = tag_attrs(&html[tag_start..=tag_close]);
            let mut hit = HitmozHit::empty();
            hit.url = resolve(base, path);
            hit.page_url = if href.contains('#') || href.contains('?') {
                resolve(base, href.trim())
            } else {
                hit.url.clone()
            };
            // Приоритет названия: data-title → download → текст якоря → title= → имя файла.
            let data_title = attr_of(&attrs, "data-title");
            let download = attr_of(&attrs, "download");
            let title_attr = attr_of(&attrs, "title");
            let inner = anchor_inner_text(html, tag_close);
            let title = data_title
                .filter(|s| !s.trim().is_empty())
                .or_else(|| download.filter(|s| !s.trim().is_empty()))
                .or_else(|| (!inner.trim().is_empty()).then_some(inner))
                .or_else(|| title_attr.filter(|s| !s.trim().is_empty()))
                .unwrap_or_else(|| title_from_file(path));
            hit.title = decode_entities(title.trim());
            hit.artist = decode_entities(attr_of(&attrs, "data-artist").unwrap_or_default().trim());
            // Длительность: окно после якоря до следующего якоря (~400 символов).
            let anchor_end = anchor_close_after(html, tag_close);
            hit.duration = duration_after(html, anchor_end, 400);
            if !hit.url.is_empty() && seen.insert(hit.url.clone()) {
                out.push(hit);
            }
        }
        i = href_close;
    }
    out
}

/// Начало открывающего тега `<a …>` перед позицией `pos` (последний `<a` перед ней).
fn anchor_start_before(html: &str, pos: usize) -> usize {
    let mut i = pos;
    while i > 0 {
        let Some(idx) = html[..i].rfind('<') else {
            return 0;
        };
        let rest = &html[idx + 1..];
        let name_len = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .count();
        if name_len == 1 && rest.starts_with('a') {
            return idx;
        }
        i = idx;
    }
    0
}

/// Индекс закрывающего тега `</a>` после открывающего (для окна длительности).
fn anchor_close_after(html: &str, tag_close: usize) -> usize {
    let win_end = html.floor_char_boundary(tag_close + 2000);
    let win = &html[tag_close..win_end];
    let lower = win.to_ascii_lowercase();
    match lower.find("</a") {
        Some(p) => tag_close + p + "</a>".len(),
        // Якорь не закрыт — окно от конца открывающего тега.
        None => tag_close,
    }
}

/// Текст внутри якоря (между открывающим и `</a>`), без тегов.
fn anchor_inner_text(html: &str, tag_close: usize) -> String {
    let win_end = html.floor_char_boundary(tag_close + 2000);
    let win = &html[tag_close..win_end];
    let lower = win.to_ascii_lowercase();
    let inner = match lower.find("</a") {
        Some(p) => &win[..p],
        None => win,
    };
    strip_tags(inner)
}

fn attr_of(attrs: &[(String, String)], name: &str) -> Option<String> {
    attrs
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.clone())
}

/// Атрибуты тега: пары (имя в lowercase, значение; пустое у булевых вроде `download`).
fn tag_attrs(tag: &str) -> Vec<(String, String)> {
    let b = tag.as_bytes();
    let n = b.len();
    let mut out = Vec::new();
    let mut i = 0;
    while i < n {
        // Имя атрибута: пропустить мусор (пробелы, `=`, `<`, `/`, имя тега).
        while i < n && (b[i].is_ascii_whitespace() || b[i] == b'=' || b[i] == b'<' || b[i] == b'/') {
            i += 1;
        }
        let name_start = i;
        while i < n && !b[i].is_ascii_whitespace() && b[i] != b'=' {
            i += 1;
        }
        if i == name_start {
            i += 1;
            continue;
        }
        let name = tag[name_start..i].to_ascii_lowercase();
        while i < n && b[i].is_ascii_whitespace() {
            i += 1;
        }
        let value;
        if i < n && b[i] == b'=' {
            i += 1;
            while i < n && b[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < n && (b[i] == b'"' || b[i] == b'\'') {
                let quote = b[i];
                i += 1;
                let vs = i;
                while i < n && b[i] != quote {
                    i += 1;
                }
                value = tag[vs..i].to_string();
                i += 1; // закрывающая кавычка
            } else {
                let vs = i;
                while i < n && !b[i].is_ascii_whitespace() {
                    i += 1;
                }
                value = tag[vs..i].to_string();
            }
        } else {
            value = String::new();
        }
        out.push((name, value));
    }
    out
}

/// Текст без тегов (содержимое якоря: подпись, вложенные `<b>`, `<span>`…).
fn strip_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut inside = false;
    for c in s.chars() {
        match c {
            '<' => inside = true,
            '>' => inside = false,
            _ if !inside => out.push(c),
            _ => {}
        }
    }
    // Пробелы нормализуем: многострочные подписи не должны ломать совпадение названий.
    decode_entities(&out.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// Минимальные HTML-сущности: `&amp; &lt; &gt; &quot; &apos;/&#39; &nbsp;`.
fn decode_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut chars = s.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if c != '&' {
            out.push(c);
            continue;
        }
        let rest = &s[i..];
        let Some(sem) = rest.find(';') else {
            out.push(c);
            continue;
        };
        let ent = &rest[1..sem];
        let decoded = match ent {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" | "#39" => Some('\''),
            "nbsp" => Some(' '),
            _ => None,
        };
        match decoded {
            Some(d) => {
                out.push(d);
                // Перемотать итератор за consume-нутую сущность (в байтах — sem+1).
                let skip = rest[..sem + 1].chars().count() - 1;
                for _ in 0..skip {
                    chars.next();
                }
            }
            None => out.push(c),
        }
    }
    out
}

/// Название из имени файла: basename без расширения (в любом регистре), `%20` → пробел.
fn title_from_file(path: &str) -> String {
    let name = path.rsplit(['/']).next().unwrap_or(path);
    let stem = if name.to_ascii_lowercase().ends_with(".mp3") {
        &name[..name.len() - 4]
    } else {
        name
    };
    stem.replace("%20", " ")
}

/// Относительную ссылку — к базовому зеркалу (абсолютные и протокол-относные как есть).
fn resolve(base: &str, path: &str) -> String {
    let p = path.trim();
    if p.starts_with("http://") || p.starts_with("https://") {
        return p.to_string();
    }
    if let Some(rest) = p.strip_prefix("//") {
        return format!("https://{rest}");
    }
    let b = base.trim().trim_end_matches('/');
    if p.starts_with('/') {
        format!("{b}{p}")
    } else {
        format!("{b}/{p}")
    }
}

/// Первая длительность `H:MM:SS`/`M:SS` в окне после якоря (до следующего `<a`).
fn duration_after(html: &str, from: usize, limit: usize) -> Option<f64> {
    if from >= html.len() {
        return None;
    }
    let mut end = (from + limit).min(html.len());
    while end > from && !html.is_char_boundary(end) {
        end -= 1;
    }
    if end <= from {
        return None;
    }
    let seg = &html[from..end];
    let seg = match seg.to_ascii_lowercase().find("<a") {
        Some(p) => &seg[..p],
        None => seg,
    };
    parse_mmss(seg)
}

/// `4:45` → 285 с, `1:02:03` → 3723 с; токены вида `MM:SS` (секунды < 60).
fn parse_mmss(seg: &str) -> Option<f64> {
    for tok in seg.split(|c: char| !(c.is_ascii_digit() || c == ':')) {
        let parts: Vec<&str> = tok.split(':').collect();
        let secs = match parts.as_slice() {
            [m, s] if (1..=2).contains(&m.len()) && s.len() == 2 => {
                let (m, s) = (m.parse::<u32>().ok()?, s.parse::<u32>().ok()?);
                if s < 60 && m > 0 {
                    m * 60 + s
                } else {
                    continue;
                }
            }
            [h, m, s] if (1..=2).contains(&h.len()) && m.len() == 2 && s.len() == 2 => {
                let (h, m, s) = (
                    h.parse::<u32>().ok()?,
                    m.parse::<u32>().ok()?,
                    s.parse::<u32>().ok()?,
                );
                if m < 60 && s < 60 && h > 0 {
                    h * 3600 + m * 60 + s
                } else {
                    continue;
                }
            }
            _ => continue,
        };
        return Some(secs as f64);
    }
    None
}

/// Кодирование запроса для `/search?q=…` (RFC 3986, пробел → `%20`).
fn urlencode(s: &str) -> String {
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

/// Поиск с перебором зеркал: первый ответ с непустой выдачей побеждает,
/// ошибка зеркала не роняет остальные; все мимо — последняя ошибка.
pub fn search_with<F>(query: &str, bases: &[String], fetch: F) -> Result<Vec<HitmozHit>, String>
where
    F: Fn(&str) -> Result<String, String>,
{
    let q = format!("/search?q={}", urlencode(query));
    let mut last = String::from("зеркал Hitmoz нет");
    for base in bases {
        let url = format!("{}{}", base.trim().trim_end_matches('/'), q);
        match fetch(&url) {
            Ok(html) => {
                // Относительные ссылки резолвим от корня зеркала, а не от адреса
                // поиска (в нём `?q=…`, который не должен прилипать к файлам).
                let hits = parse_hits(&html, base);
                if !hits.is_empty() {
                    return Ok(hits);
                }
            }
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// Поиск «исполнитель название» по всем зеркалам: короткий таймаут (сайт отвечает
/// быстро или не отвечает вовсе), без ретраев — каскад не должен вязнуть.
pub fn search(artist: &str, title: &str) -> Result<Vec<HitmozHit>, String> {
    let query = format!("{artist} {title}").trim().to_string();
    let bases = mirror_bases();
    search_with(&query, &bases, |url| {
        let r = crate::http::get(url)
            .ua(BROWSER_UA)
            .timeout(5)
            .connect_timeout(5)
            .send()
            .map_err(|e| format!("hitmoz: {e}"))?;
        if !(200..300).contains(&r.status) {
            return Err(format!("hitmoz: HTTP {}", r.status));
        }
        Ok(r.text())
    })
}

/// Магия MP3: тег ID3 или синхрофрейм MPEG Layer III.
pub fn is_valid_mp3(head: &[u8]) -> bool {
    if head.starts_with(b"ID3") {
        return true;
    }
    // HTML-заглушка вместо файла.
    if head.first() == Some(&b'<') {
        return false;
    }
    match (head.first(), head.get(1)) {
        (Some(0xFF), Some(second)) => matches!(
            second,
            // MPEG1 Layer III: 0xFB (без CRC) / 0xF3; MPEG2/2.5 Layer III: 0xE3/0xE2 —
            // низкобитрейтные мобильные версии, но это всё же настоящий MP3.
            0xFB | 0xF3 | 0xF2 | 0xE3 | 0xE2
        ),
        _ => false,
    }
}

/// Скачать hit в `dst` и проверить, что это целый MP3, а не превью/HTML.
/// Битый или слишком короткий файл удаляется, наружу уходит понятная ошибка.
pub fn download_hit(hit: &HitmozHit, dst: &Path, want_dur: Option<f64>) -> Result<(), String> {
    // http::download пишет `.part` и переименовывает сам; статус проверяем здесь.
    let status = crate::http::get(&hit.url)
        .ua(BROWSER_UA)
        .timeout(60)
        .download(dst)
        .map_err(|e| format!("hitmoz: {e}"))?;
    if !(200..300).contains(&status) {
        let _ = std::fs::remove_file(dst);
        return Err(format!("hitmoz: HTTP {status}"));
    }
    let len = std::fs::metadata(dst).map(|m| m.len()).unwrap_or(0);
    if len < 10 * 1024 {
        let _ = std::fs::remove_file(dst);
        return Err(tr(
            "hitmoz: файл слишком мал — превью или ошибка сайта",
            "hitmoz: file is too small — a preview or a site error",
        )
        .into());
    }
    let head = std::fs::File::open(dst)
        .and_then(|mut f| {
            use std::io::Read;
            let mut head = [0u8; 4];
            f.read_exact(&mut head)?;
            Ok(head.to_vec())
        })
        .map_err(|e| e.to_string())?;
    if !is_valid_mp3(&head) {
        let _ = std::fs::remove_file(dst);
        return Err(tr(
            "hitmoz: отдали не MP3 (скорее всего HTML)",
            "hitmoz: response isn't MP3 (probably HTML)",
        )
        .into());
    }
    let probe = crate::bench::probe_downloaded(dst);
    // Короткие нарезки бывают только у треков длиннее минуты: у джинглов
    // «короткий файл» — норма, не повод его выбрасывать.
    if want_dur.is_some_and(|w| w > 60.0)
        && probe.actual_duration_s > 0.0
        && probe.actual_duration_s < 45.0
    {
        let _ = std::fs::remove_file(dst);
        return Err(format!(
            "hitmoz: короткое превью ({:.0} с вместо целого трека)",
            probe.actual_duration_s
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Фикстура поиска: два трека — с data-атрибутами и относительной ссылкой,
    /// с абсолютной ссылкой и названием в title=/тексте.
    #[test]
    fn parse_hits_extracts_two_tracks() {
        let html = r#"<html><body>
<div class="track">
  <a href="/mp3/kino-blood.mp3" data-artist="Кино" data-title="Группа крови" title="Скачать">Кино &mdash; Группа крови</a>
  <span class="time">4:45</span>
</div>
<div class="track">
  <a href="https://mirror.example/dir/song%20name.mp3?from=search" title="Song Name"><img src="/i.png"></a>
  <span>3:07</span>
</div>
</body></html>"#;
        let hits = parse_hits(html, "https://hitmoz.test");
        assert_eq!(hits.len(), 2);
        let first = &hits[0];
        assert_eq!(first.artist, "Кино");
        assert_eq!(first.title, "Группа крови");
        assert_eq!(first.duration, Some(285.0));
        assert_eq!(first.url, "https://hitmoz.test/mp3/kino-blood.mp3");
        assert_eq!(first.page_url, first.url);
        let second = &hits[1];
        // Абсолютная ссылка не переписывается, параметр отрезан.
        assert_eq!(second.url, "https://mirror.example/dir/song%20name.mp3");
        // Ни data-title, ни download, ни текста (только <img>) — берём title=.
        assert_eq!(second.title, "Song Name");
        assert_eq!(second.duration, Some(187.0));
    }

    #[test]
    fn parse_hits_handles_multibyte_character_at_anchor_window_end() {
        let track = r#"<a href="/track.mp3">Песня</a><span>3:07</span>"#;
        let tag_close = track.find('>').unwrap();
        let padding = " ".repeat(tag_close + 1999 - track.len());
        let html = format!("{track}{padding}р");

        let hits = parse_hits(&html, "https://hitmoz.test");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].title, "Песня");
        assert_eq!(hits[0].duration, Some(187.0));
    }

    /// Название без data-атрибутов и без title= — из текста якоря и из имени файла.
    #[test]
    fn parse_hits_title_fallbacks_and_dedup() {
        let html = r#"
<a href="/f/echoes.mp3" download>  <b>Pink Floyd</b> — Echoes </a><span>23:31</span>
<a href="plain.mp3" title="dup"></a><span>1:02</span>
<a href="plain.mp3" title="dup again"></a><span>1:03</span>
"#;
        let hits = parse_hits(html, "https://hitmoz.test/dir/");
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].title, "Pink Floyd — Echoes");
        assert_eq!(hits[0].artist, "");
        assert_eq!(hits[0].duration, Some((23 * 60 + 31) as f64));
        // Относительный путь без слэша резолвится от базы со срезанным хвостом.
        assert_eq!(hits[0].url, "https://hitmoz.test/dir/f/echoes.mp3");
        // Второй якорь с тем же href — отброшен (дедуп по url).
        assert_eq!(hits[1].title, "dup");
        // Длительность из окна после якоря: 1:02 → 62 с.
        assert_eq!(hits[1].duration, Some(62.0));
    }

    /// Поиск переключает зеркала: первое падает, второе отвечает.
    #[test]
    fn search_with_falls_over_to_next_mirror() {
        let calls = std::cell::RefCell::new(Vec::new());
        let bases = vec!["https://dead.test/".to_string(), "https://live.test".to_string()];
        let hits = search_with("кино группа крови", &bases, |url| {
            calls.borrow_mut().push(url.to_string());
            if url.starts_with("https://dead") {
                Err(tr("сеть: таймаут", "network: timed out").into())
            } else {
                Ok(
                    r#"<a href="/a/track.mp3" data-artist="Кино" data-title="Пачка сигарет"></a><span>4:00</span>"#
                        .to_string(),
                )
            }
        })
        .unwrap();
        // Запрос кодируется один раз и одинаково на оба зеркала.
        assert_eq!(calls.borrow().len(), 2);
        assert!(calls.borrow()[0].contains("/search?q=%D0%BA%D0%B8%D0%BD%D0%BE%20"));
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].title, "Пачка сигарет");
        assert_eq!(hits[0].duration, Some(240.0));
        assert_eq!(hits[0].url, "https://live.test/a/track.mp3");
    }

    /// Все зеркала мимо — наружу последняя ошибка.
    #[test]
    fn search_with_reports_last_error() {
        let bases = vec!["https://a.test".to_string(), "https://b.test".to_string()];
        let err = search_with("x", &bases, |url| {
            Err(crate::tr_format!("упало на {}", "failed at {}", url))
        })
        .unwrap_err();
        assert_eq!(err, crate::i18n::tr("упало на https://b.test/search?q=x", "failed at https://b.test/search?q=x"));
    }

    #[test]
    fn valid_mp3_magic() {
        assert!(is_valid_mp3(b"ID3\x04"));
        assert!(is_valid_mp3(&[0xFF, 0xFB, 0x90, 0x00]));
        assert!(is_valid_mp3(&[0xFF, 0xF3, 0x00, 0x00]));
        // MPEG2.5/2 Layer III (низкобитрейтные мобильные MP3).
        assert!(is_valid_mp3(&[0xFF, 0xE3, 0x00, 0x00]));
        assert!(is_valid_mp3(&[0xFF, 0xE2, 0x00, 0x00]));
        // HTML-заглушка и мусор — не MP3.
        assert!(!is_valid_mp3(b"<html"));
        assert!(!is_valid_mp3(&[0x00, 0x00, 0x00, 0x00]));
        assert!(!is_valid_mp3(&[0xFF, 0xFA, 0x00, 0x00]));
    }

    /// env-override зеркал: чистая функция от значения, без гонок по env процесса.
    #[test]
    fn bases_from_env_overrides_mirrors() {
        // Без env — константный список.
        assert_eq!(bases_from_env(None), default_bases());
        // Разделители запятая/пробел/;, хвостовой слэш срезается, пустые отброшены.
        assert_eq!(
            bases_from_env(Some(" https://a.fm/ , ; https://b.org/  https://c.net ".into())),
            vec![
                "https://a.fm".to_string(),
                "https://b.org".to_string(),
                "https://c.net".to_string()
            ]
        );
        // Пустая строка — не override: откат на MIRRORS.
        assert_eq!(bases_from_env(Some("   ".into())), default_bases());
    }
}
