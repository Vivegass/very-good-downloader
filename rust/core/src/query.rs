//! Нормализация поисковых запросов и расширение через MusicBrainz и iTunes.
//!
//! Общий код для трекеров (`p2p/trackers.rs`) и Internet Archive (`ia_dl.rs`):
//! полноширинные символы → ASCII, очистка хвостовых пометок года/издания,
//! определение нативного скрипта (CJK/кириллица) и получение ромадзи/английских
//! алиасов из MusicBrainz, а когда он недоступен (часто рвёт TLS-соединение) —
//! из iTunes Search API.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::Value;

/// «Короткий таймаут» MusicBrainz: один запрос.
const MB_TIMEOUT: Duration = Duration::from_secs(5);
/// MusicBrainz просит не чаще ~1 запроса в секунду на клиента.
const MB_INTERVAL: Duration = Duration::from_millis(1100);
/// Сколько вариантов запроса собираем из MusicBrainz.
const MB_VARIANTS: usize = 6;
/// «Короткий таймаут» iTunes Search API: один запрос.
const ITUNES_TIMEOUT: Duration = Duration::from_secs(5);

// ===== Нормализация запросов (CJK / кириллица / полноширинные символы) =====

/// Свернуть полноширинные символы (японские вводы дают `ＦＬＡＣ`, `　`).
fn fold_char(c: char) -> char {
    match c {
        '\u{3000}' => ' ', // идеографический пробел
        '\u{FF01}'..='\u{FF5E}' => {
            // полноширинный ASCII → обычный ASCII
            char::from_u32(c as u32 - 0xFEE0).unwrap_or(c)
        }
        other => other,
    }
}

/// Слова-метки издания в хвосте названия: ремастеры, делюксы, переиздания.
const EDITION_MARKS: &[&str] = &[
    "remaster",
    "remastered",
    "remasterizado",
    "remasterisation",
    "edition",
    "deluxe",
    "reissue",
    "re-issue",
    "anniversary",
    "expanded",
    "bonus",
    "explicit",
    "clean",
    "version",
    "special",
    "limited",
    "collector",
    "digitally",
    "restored",
    "mono",
    "stereo",
    "single",
    "maxi",
    "vinyl",
    "digital",
];

/// Похоже ли содержимое скобок/хвоста на год или пометку издания.
fn looks_like_edition(text: &str) -> bool {
    let low = text.to_lowercase();
    let has_year = low
        .split(|c: char| !c.is_ascii_digit())
        .any(|w| w.len() == 4 && (1900..=2099).contains(&w.parse::<u32>().unwrap_or(0)));
    has_year || EDITION_MARKS.iter().any(|m| low.contains(m))
}

/// Убрать один хвостовой блок `(Remastered)`, `[2017]`, `{Deluxe Edition}`.
fn strip_trailing_bracket(text: &str) -> Option<String> {
    let t = text.trim_end();
    let close = t.chars().last()?;
    let open = match close {
        ')' => '(',
        ']' => '[',
        '}' => '{',
        _ => return None,
    };
    let start = t.rfind(open)?;
    let inner = &t[start + open.len_utf8()..t.len() - close.len_utf8()];
    if !looks_like_edition(inner) {
        return None;
    }
    let kept = t[..start].trim_end();
    (!kept.is_empty()).then(|| kept.to_string())
}

/// Убрать один хвостовой блок после дефиса: `- 2017`, `– Remastered`, `— Deluxe Edition`.
fn strip_trailing_dash(text: &str) -> Option<String> {
    let t = text.trim_end();
    let mut best: Option<(usize, usize)> = None;
    for sep in [" - ", " – ", " — ", " − "] {
        if let Some(i) = t.rfind(sep) {
            if best.is_none_or(|(j, _)| i > j) {
                best = Some((i, sep.len()));
            }
        }
    }
    let (i, len) = best?;
    if !looks_like_edition(&t[i + len..]) {
        return None;
    }
    let kept = t[..i].trim_end();
    (!kept.is_empty()).then(|| kept.to_string())
}

/// Очистить хвостовые пометки года/издания: `Song - 2017 (Remastered)` → `Song`.
/// Внутренние пометки не трогаются, пустое название не получается.
pub fn strip_edition_suffix(value: &str) -> String {
    let mut s = value.trim().to_string();
    loop {
        let next = strip_trailing_bracket(&s).or_else(|| strip_trailing_dash(&s));
        match next {
            Some(n) if n != s => s = n,
            _ => break,
        }
    }
    s
}

/// Запрос для отправки индексаторам: полноширинные → ASCII, пробелы свёрнуты,
/// хвостовые пометки года/издания убраны. Регистр и прочая пунктуация
/// сохраняются — поиск трекеров по словам не меняется.
pub fn clean_outgoing_query(value: &str) -> String {
    let folded: String = value.chars().map(fold_char).collect();
    let collapsed = folded.split_whitespace().collect::<Vec<_>>().join(" ");
    strip_edition_suffix(&collapsed)
}

/// Ключ сравнения запросов/вариантов: полноширинные → ASCII, нижний регистр,
/// пунктуация → пробел, пробелы свёрнуты, хвостовые пометки издания убраны.
/// CJK и кириллица сохраняются.
pub fn normalize_query(value: &str) -> String {
    let folded: String = value.chars().map(fold_char).collect();
    let cleaned = strip_edition_suffix(&folded);
    let mut out = String::with_capacity(cleaned.len());
    for c in cleaned.chars() {
        if c.is_whitespace() {
            out.push(' ');
        } else if c.is_alphanumeric() {
            out.extend(c.to_lowercase());
        } else {
            out.push(' ');
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Японский текст: кана и CJK-иероглифы.
pub fn has_cjk(value: &str) -> bool {
    value.chars().any(|c| {
        matches!(
            c,
            '\u{3040}'..='\u{30FF}' // хирагана + катакана
                | '\u{31F0}'..='\u{31FF}' // катаканские расширения
                | '\u{3400}'..='\u{4DBF}' // CJK, расширение A
                | '\u{4E00}'..='\u{9FFF}' // CJK, базовый блок
                | '\u{F900}'..='\u{FAFF}' // CJK-совместимые иероглифы
                | '\u{FF66}'..='\u{FF9F}' // полуширинная катакана
        )
    })
}

/// Кириллица.
pub fn has_cyrillic(value: &str) -> bool {
    value.chars().any(|c| matches!(c, '\u{0400}'..='\u{04FF}'))
}

/// «Нативный скрипт» — японский или русский: триггер расширения запроса.
pub fn has_native_script(value: &str) -> bool {
    has_cjk(value) || has_cyrillic(value)
}

// ===== MusicBrainz: алиасы нативного скрипта для расширения запроса =====

/// Время последнего запроса к MusicBrainz — лимит ~1 rps.
static MB_LAST_REQUEST: Mutex<Option<Instant>> = Mutex::new(None);

/// Таймаут одного запроса: собственный потолок, но не дольше общего бюджета.
fn request_timeout(deadline: Instant, cap: Duration) -> Option<Duration> {
    let now = Instant::now();
    (deadline > now)
        .then(|| (deadline - now).min(cap))
        .filter(|left| *left >= Duration::from_millis(300))
}

/// Поддержать лимит MusicBrainz (иначе ответ — 503, и расширение пропадает).
fn mb_rate_limit() {
    let Ok(mut last) = MB_LAST_REQUEST.lock() else {
        return; // отравленный лок — лимит не критичен
    };
    if let Some(at) = *last {
        let elapsed = at.elapsed();
        if elapsed < MB_INTERVAL {
            std::thread::sleep(MB_INTERVAL - elapsed);
        }
    }
    *last = Some(Instant::now());
}

/// Запрос к MusicBrainz (ws/2, JSON). Любой сбой — `None`, поиск продолжается.
fn mb_get(path_and_query: &str, deadline: Instant) -> Option<Value> {
    let Some(timeout) = request_timeout(deadline, MB_TIMEOUT) else {
        return None;
    };
    mb_rate_limit();
    let url = format!("https://musicbrainz.org/ws/2/{path_and_query}");
    let response = crate::http::get(&url)
        .ua(concat!(
            "vgd-core/",
            env!("CARGO_PKG_VERSION"),
            " (FLAC P2P search)"
        ))
        .connect_timeout(3)
        .timeout(timeout.as_secs().max(1))
        .send()
        .ok()?;
    if response.status != 200 {
        return None;
    }
    serde_json::from_slice(&response.body).ok()
}

/// Текстовые варианты запроса из MusicBrainz: MB ищет по алиасам и отдаёт
/// канонические имена в нативном скрипте — «Aoi Eir» → «藍井エイル» и обратно.
pub fn musicbrainz_variants(query: &str, deadline: Instant) -> Vec<String> {
    build_variants(query, mb_names(query, deadline))
}

/// Имена из MusicBrainz без отбора вариантов: записи («артист + название»),
/// артисты и их алиасы (Romaji ↔ Kanji/Cyrillic). Отбор — в [`build_variants`]
/// и [`latin_variants`].
fn mb_names(query: &str, deadline: Instant) -> Vec<String> {
    let encoded = encode_query_component(query);
    let mut names = Vec::new();

    // Записи: «артист + название» в нативном скрипте + сами названия.
    if let Some(found) = mb_get(
        &format!("recording?query={encoded}&fmt=json&limit=5"),
        deadline,
    ) {
        names.extend(mb_names_from_json(&found));
    }

    // Артист: алиасы (Romaji ↔ Kanji/Cyrillic) из детального lookup.
    if let Some(found) = mb_get(
        &format!("artist?query={encoded}&fmt=json&limit=2"),
        deadline,
    ) {
        if let Some(id) = found["artists"][0]["id"].as_str() {
            if let Some(details) = mb_get(&format!("artist/{id}?inc=aliases&fmt=json"), deadline) {
                names.extend(mb_names_from_json(&details));
            }
        }
    }
    names
}

/// Латинские/английские алиасы нативного (CJK/кириллица) запроса:
/// MusicBrainz, а если он недоступен или не дал латинских имён — iTunes Search API
/// (`https://itunes.apple.com/search`, без ключа). musicbrainz.org часто рвёт
/// TLS-соединение, а iTunes остаётся доступным: из его `trackName` берётся
/// латинское название трека, отличающееся от исходного CJK/кириллического.
pub fn latin_variants(artist: &str, title: &str, deadline: Instant) -> Vec<String> {
    let combined = format!("{} {}", artist.trim(), title.trim())
        .trim()
        .to_string();
    let mut out: Vec<String> = Vec::new();
    if !combined.is_empty() {
        for name in mb_names(&combined, deadline) {
            if let Some(alias) = latin_alias(&name, title) {
                if !out.contains(&alias) {
                    out.push(alias);
                }
            }
        }
    }
    // «Вернул пустоту» для латинских алиасов — то же, что недоступен: пробуем iTunes.
    if out.is_empty() {
        out = itunes_track_names(artist, title, deadline);
    }
    out
}

/// Название из ответа сервиса, годное в латинский алиас: написано латиницей
/// (без CJK/кириллицы), не пустое и отличается от исходного названия.
pub(crate) fn latin_alias(alias: &str, original: &str) -> Option<String> {
    let alias = clean_itunes_title(alias);
    if alias.is_empty() || has_native_script(&alias) || !alias.chars().any(|c| c.is_alphabetic()) {
        return None;
    }
    (normalize_query(&alias) != normalize_query(original)).then_some(alias)
}

/// Название трека без хвостовых пометок: скобки целиком («(feat. X)», «(OP)»,
/// «(2009 Remaster)») и хвостовые пометки издания после дефиса отбрасываются.
fn clean_itunes_title(value: &str) -> String {
    let mut s = clean_outgoing_query(value);
    loop {
        let t = s.trim_end();
        let open = match t.chars().last() {
            Some(')') => '(',
            Some(']') => '[',
            Some('}') => '{',
            _ => break,
        };
        let Some(start) = t.rfind(open) else {
            break; // скобка без пары — не хвостовая пометка
        };
        s = t[..start].trim_end().to_string();
    }
    clean_outgoing_query(&s)
}

/// Латинские названия трека из iTunes Search API: сначала по запросу
/// «артист + название» (трек самого артиста), если там латиницы нет — по одному
/// названию (ромадзи с чужих релизов, но то же название песни; чужие записи
/// отсеет жёсткая проверка файла по исполнителю и длительности).
fn itunes_track_names(artist: &str, title: &str, deadline: Instant) -> Vec<String> {
    let title = title.trim();
    if title.is_empty() {
        return Vec::new();
    }
    let artist = artist.split(',').next().unwrap_or("").trim();
    let mut terms = Vec::new();
    if !artist.is_empty() {
        terms.push(format!("{artist} {title}"));
    }
    terms.push(title.to_string());
    let mut out: Vec<String> = Vec::new();
    for term in terms {
        let Some(found) = itunes_search(&term, deadline) else {
            continue;
        };
        for result in found["results"].as_array().into_iter().flatten() {
            let name = result["trackName"].as_str().unwrap_or("").trim();
            if let Some(alias) = latin_alias(name, title) {
                if !out.contains(&alias) {
                    out.push(alias);
                }
            }
        }
        if !out.is_empty() {
            break; // трек самого артиста нашёлся — чужие ромадзи не нужны
        }
    }
    out
}

/// Запрос к iTunes Search API (JSON, без ключа). Любой сбой — `None`.
fn itunes_search(term: &str, deadline: Instant) -> Option<Value> {
    let Some(timeout) = request_timeout(deadline, ITUNES_TIMEOUT) else {
        return None;
    };
    let url = format!(
        "https://itunes.apple.com/search?term={}&country=us&entity=song&limit=5",
        encode_query_component(term)
    );
    let response = crate::http::get(&url)
        .ua(concat!(
            "vgd-core/",
            env!("CARGO_PKG_VERSION"),
            " (FLAC alias search)"
        ))
        .connect_timeout(3)
        .timeout(timeout.as_secs().max(1))
        .send()
        .ok()?;
    if response.status != 200 {
        return None;
    }
    serde_json::from_slice(&response.body).ok()
}

/// Имена из ответов MusicBrainz (fmt=json): поиск записей, поиск артистов и
/// lookup артиста с `inc=aliases` — три формы, поля совпадают по смыслу.
pub fn mb_names_from_json(value: &Value) -> Vec<String> {
    let mut names = Vec::new();
    if let Some(recordings) = value["recordings"].as_array() {
        for recording in recordings {
            let title = recording["title"].as_str().unwrap_or_default().trim();
            let artist = recording["artist-credit"]
                .as_array()
                .and_then(|credit| credit.first())
                .map(|credit| {
                    credit["artist"]["name"]
                        .as_str()
                        .or(credit["name"].as_str())
                        .unwrap_or_default()
                        .trim()
                        .to_string()
                });
            if let Some(artist) = artist.filter(|a| !a.is_empty()) {
                if !title.is_empty() {
                    names.push(format!("{artist} {title}"));
                }
                names.push(artist);
            }
            if !title.is_empty() {
                names.push(title.to_string());
            }
        }
    }
    if let Some(artists) = value["artists"].as_array() {
        for artist in artists {
            if let Some(name) = artist["name"].as_str() {
                names.push(name.trim().to_string());
            }
        }
    }
    if let Some(name) = value["name"].as_str() {
        // lookup артиста: каноническое имя
        names.push(name.trim().to_string());
    }
    if let Some(aliases) = value["aliases"].as_array() {
        for alias in aliases {
            if let Some(name) = alias["name"].as_str() {
                names.push(name.trim().to_string());
            }
        }
    }
    names
}

/// Отобрать варианты запроса: без повтора оригинала, без дубликатов,
/// нативный скрипт впереди (для Nyaa/трекеров он и нужен).
pub fn build_variants(original: &str, names: Vec<String>) -> Vec<String> {
    let original_key = normalize_query(original);
    let mut variants: Vec<String> = Vec::new();
    for name in names {
        let name = clean_outgoing_query(&name);
        if name.is_empty() || normalize_query(&name) == original_key {
            continue;
        }
        if !variants.contains(&name) {
            variants.push(name);
        }
    }
    variants.sort_by_key(|variant| std::cmp::Reverse(variant_score(variant)));
    variants.truncate(MB_VARIANTS);
    variants
}

/// Нативный скрипт ценнее, «артист + название» ценнее одиночного имени.
fn variant_score(variant: &str) -> usize {
    usize::from(has_native_script(variant)) * 2 + usize::from(variant.contains(' '))
}

/// URL-кодирование компонента запроса (пробел → `%20`, кириллица → UTF-8 %).
pub(crate) fn encode_query_component(value: &str) -> String {
    let mut out = String::new();
    for byte in value.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*byte as char)
            }
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suffix_cleanup_drops_year_and_edition() {
        assert_eq!(strip_edition_suffix("Song - 2017"), "Song");
        assert_eq!(strip_edition_suffix("Song (Remastered)"), "Song");
        assert_eq!(strip_edition_suffix("Song [2017 Remaster]"), "Song");
        assert_eq!(strip_edition_suffix("Song - 2017 (Deluxe Edition)"), "Song");
        assert_eq!(strip_edition_suffix("Song (Live)"), "Song (Live)");
        assert_eq!(
            strip_edition_suffix("Daft Punk - Discovery"),
            "Daft Punk - Discovery"
        );
        assert_eq!(strip_edition_suffix("2017"), "2017");
    }

    #[test]
    fn outgoing_query_keeps_meaning() {
        assert_eq!(clean_outgoing_query("  a   b  "), "a b");
        assert_eq!(
            clean_outgoing_query("Daft Punk - Discovery"),
            "Daft Punk - Discovery"
        );
        assert_eq!(
            clean_outgoing_query("残酷な天使のテーゼ - 2017"),
            "残酷な天使のテーゼ"
        );
        assert_eq!(
            clean_outgoing_query("Cruel Angel's Thesis (Remastered)"),
            "Cruel Angel's Thesis"
        );
    }

    #[test]
    fn itunes_title_drops_brackets_and_versions() {
        assert_eq!(
            clean_itunes_title("A Cruel Angel's Thesis (Director's Edit Version)"),
            "A Cruel Angel's Thesis"
        );
        assert_eq!(
            clean_itunes_title("Zankoku Na Tenshi No Te-Ze (OP)"),
            "Zankoku Na Tenshi No Te-Ze"
        );
        assert_eq!(clean_itunes_title("Lemon [2018 Remaster]"), "Lemon");
        assert_eq!(clean_itunes_title("Song (Live)"), "Song");
        // Непарная скобка — не хвостовая пометка, содержимое сохраняется.
        assert_eq!(clean_itunes_title("Smile :)"), "Smile :)");
        // Пусто после снятия всех скобок — алиас не годится.
        assert_eq!(clean_itunes_title("(Live)"), "");
    }

    #[test]
    fn latin_alias_requires_latin_and_difference() {
        assert_eq!(
            latin_alias("A Cruel Angel's Thesis", "残酷な天使のテーゼ").as_deref(),
            Some("A Cruel Angel's Thesis")
        );
        // Ромадзи тоже годится…
        assert_eq!(
            latin_alias("Zankoku Na Tenshi No Te-Ze", "残酷な天使のテーゼ").as_deref(),
            Some("Zankoku Na Tenshi No Te-Ze")
        );
        // …а кана/CJK и повтор исходного названия — нет.
        assert_eq!(
            latin_alias("残酷な天使のテーゼ", "残酷な天使のテーゼ"),
            None
        );
        assert_eq!(
            latin_alias("残酷な天使のテーゼ 2009", "残酷な天使のテーゼ"),
            None
        );
        // Для кириллицы: латиница отличается — берём, кириллица — нет.
        assert_eq!(
            latin_alias("Viktor Tsoi", "Кино").as_deref(),
            Some("Viktor Tsoi")
        );
        assert_eq!(latin_alias("Кровь", "Кино"), None);
    }
}
