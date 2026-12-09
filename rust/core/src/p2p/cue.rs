//! Разбор CUE-листов для P2P: альбом одним «образом» (FLAC/WV/APE) + cue
//! вместо пофайловых FLAC. Ничего лишнего: только то, что нужно, чтобы
//! выбрать трек по названию/длительности и вырезать его секцию.
//!
//! Кодировки: UTF-8 (с BOM и без), Windows-1251 и Shift-JIS — `encoding_rs`
//! уже в дереве зависимостей через librqbit, новых крейтов не появляется.

use std::path::Path;

use super::{P2pError, TorrentFile};
use crate::i18n::tr;

/// Фреймов в секунду у INDEX `MM:SS:FF`.
const FRAMES_PER_SEC: f64 = 75.0;
/// CUE-лист не бывает большим: качать гигантский «cue» нельзя.
pub const MAX_CUE_BYTES: u64 = 4 * 1024 * 1024;
/// Образ альбома (FLAC/WV/APE) меньше этого размера не бывает: отсекает
/// пофайловые FLAC, обложки и логи при выборе образа.
pub const MIN_IMAGE_BYTES: u64 = 16 * 1024 * 1024;

/// Один трек CUE-листа.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CueTrack {
    /// Имя файла-образа из `FILE … WAVE`, к которому относится трек.
    pub file: String,
    pub number: u32,
    pub title: Option<String>,
    pub performer: Option<String>,
    /// INDEX 01, секунды. INDEX 00 — pregap, началом трека он не является.
    pub start_sec: f64,
    /// INDEX 01 следующего трека того же файла (включая его pregap —
    /// так принято у одиночного образа). Последний трек файла — `None`.
    pub end_sec: Option<f64>,
}

impl CueTrack {
    /// Длительность аудио трека; у последнего трека файла неизвестна.
    pub fn duration_sec(&self) -> Option<f64> {
        self.end_sec.map(|end| (end - self.start_sec).max(0.0))
    }
}

/// Разобранный CUE-лист: треки в порядке следования.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CueSheet {
    pub tracks: Vec<CueTrack>,
}

impl CueSheet {
    /// Трек запроса: название обязательно (совпадение в обе стороны),
    /// исполнитель лишь уточняет выбор; длительность ±3 с, когда обе
    /// стороны её дают. Без обязательного названия «тот же исполнитель»
    /// выбирал бы произвольный трек альбома.
    pub fn match_track(
        &self,
        artist: &str,
        title: &str,
        duration: Option<f64>,
    ) -> Option<&CueTrack> {
        let qt = text_key(title);
        let qa = text_key(artist);
        let mut best: Option<(i32, usize)> = None;
        for (i, track) in self.tracks.iter().enumerate() {
            let tt = text_key(track.title.as_deref().unwrap_or(""));
            let tp = text_key(track.performer.as_deref().unwrap_or(""));
            let title_ok =
                !qt.is_empty() && !tt.is_empty() && (tt.contains(&qt) || qt.contains(&tt));
            if !title_ok {
                continue;
            }
            let artist_ok = !qa.is_empty()
                && (!tp.is_empty() && (tp.contains(&qa) || qa.contains(&tp))
                    || !tt.is_empty() && (tt.contains(&qa) || qa.contains(&tt)));
            // Длительность ±3 с отсеивает совпадения по названию из другого
            // релиза (remaster, live, sped up).
            let dur_ok = match (duration, track.duration_sec()) {
                (Some(want), Some(got)) => (want - got).abs() <= 3.0,
                _ => true,
            };
            if !dur_ok {
                continue;
            }
            let mut score = i32::from(title_ok) * 2 + i32::from(artist_ok);
            if duration.is_some() && track.duration_sec().is_some() {
                score += 1;
            }
            if best.is_none_or(|(bs, _)| score > bs) {
                best = Some((score, i));
            }
        }
        best.map(|(_, i)| &self.tracks[i])
    }
}

/// Разобрать CUE: `FILE`, `TRACK n AUDIO`, `TITLE`, `PERFORMER`,
/// `INDEX 00/01 MM:SS:FF`. Неизвестные строки (`REM`, `FLAGS`, `ISRC`…)
/// и не-аудио дорожки пропускаются.
pub fn parse(bytes: &[u8]) -> Result<CueSheet, P2pError> {
    let text = decode_text(bytes);
    let mut file: Option<String> = None;
    #[derive(Default)]
    struct Raw {
        file: String,
        number: u32,
        title: Option<String>,
        performer: Option<String>,
        index00: Option<f64>,
        index01: Option<f64>,
    }
    let mut raw: Vec<Raw> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        let Some(space) = line.find(char::is_whitespace) else {
            continue;
        };
        let keyword = line[..space].to_ascii_uppercase();
        let rest = line[space..].trim();
        match keyword.as_str() {
            "FILE" => file = Some(file_arg(rest)),
            "TRACK" => {
                let mut tokens = rest.split_whitespace();
                let number = tokens.next().and_then(|n| n.parse::<u32>().ok());
                let kind = tokens.next().unwrap_or("").to_ascii_uppercase();
                if number.is_some() && kind == "AUDIO" {
                    raw.push(Raw {
                        file: file.clone().unwrap_or_default(),
                        number: number.unwrap_or(0),
                        ..Raw::default()
                    });
                }
            }
            "TITLE" => {
                if let Some(last) = raw.last_mut() {
                    last.title = Some(quoted_or_rest(rest));
                }
            }
            "PERFORMER" => {
                if let Some(last) = raw.last_mut() {
                    last.performer = Some(quoted_or_rest(rest));
                }
            }
            "INDEX" => {
                let mut tokens = rest.split_whitespace();
                let num = tokens.next().unwrap_or("");
                let time = tokens.next().and_then(parse_index_msf);
                if let Some(last) = raw.last_mut() {
                    match num {
                        "00" => last.index00 = time,
                        "01" => last.index01 = time,
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    // Сборка: start — только по INDEX 01 (pregap INDEX 00 не начало трека);
    // конец — INDEX 01 следующего трека того же файла, последний — `None`.
    let mut tracks = Vec::with_capacity(raw.len());
    for (i, t) in raw.iter().enumerate() {
        let Some(start) = t.index01 else { continue };
        let end = raw
            .get(i + 1)
            .filter(|next| next.file == t.file)
            .and_then(|next| next.index01);
        tracks.push(CueTrack {
            file: t.file.clone(),
            number: t.number,
            title: t.title.clone(),
            performer: t.performer.clone(),
            start_sec: start,
            end_sec: end,
        });
    }
    if tracks.is_empty() {
        return Err(P2pError::NotFound(
            tr("в CUE-листе нет треков с INDEX 01", "CUE sheet has no tracks with INDEX 01").into(),
        ));
    }
    Ok(CueSheet { tracks })
}

/// Кодировка листа: UTF-8 (BOM или валидный) → Shift-JIS (без ошибок и с
/// широкой каной) → Windows-1251. Кириллица 1251 широкой каной не даёт
/// никогда, поэтому признак надёжен в обе стороны.
fn decode_text(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix([0xEF, 0xBB, 0xBF].as_slice()) {
        if let Ok(text) = std::str::from_utf8(rest) {
            return text.to_string();
        }
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        return text.to_string();
    }
    let (sjis, _, errors) = encoding_rs::SHIFT_JIS.decode(bytes);
    let kana = sjis
        .chars()
        .filter(|c| matches!(c, '\u{3040}'..='\u{30FF}'))
        .count();
    if kana >= 2 || (kana >= 1 && !errors) {
        return sjis.into_owned();
    }
    // Windows-1251 однобайтовая — декодируется всегда, это запасной вариант.
    let (cp1251, _, _) = encoding_rs::WINDOWS_1251.decode(bytes);
    cp1251.into_owned()
}

/// `INDEX MM:SS:FF` → секунды. MM может превышать 59, SS < 60, FF < 75.
fn parse_index_msf(value: &str) -> Option<f64> {
    let mut parts = value.trim().split(':');
    let mm: f64 = parts.next()?.trim().parse().ok()?;
    let ss: f64 = parts.next()?.trim().parse().ok()?;
    let ff: f64 = parts.next().unwrap_or("0").trim().parse().ok()?;
    if ss < 0.0 || ss >= 60.0 || ff < 0.0 || ff >= FRAMES_PER_SEC {
        return None;
    }
    Some(mm * 60.0 + ss + ff / FRAMES_PER_SEC)
}

/// `FILE "Artist - Album.flac" WAVE` → `Artist - Album.flac`.
/// Без кавычек имя берётся до последнего слова (тип файла WAVE/MP3).
fn file_arg(rest: &str) -> String {
    if let Some(quoted) = quoted(rest) {
        return quoted;
    }
    let tokens: Vec<&str> = rest.split_whitespace().collect();
    if tokens.len() > 1 {
        tokens[..tokens.len() - 1].join(" ")
    } else {
        tokens.into_iter().next().unwrap_or_default().to_string()
    }
}

/// `TITLE "Дорога сна"` → `Дорога сна`; без кавычек — строка целиком.
fn quoted_or_rest(rest: &str) -> String {
    quoted(rest).unwrap_or_else(|| rest.trim().to_string())
}

fn quoted(rest: &str) -> Option<String> {
    let inner = rest.strip_prefix('"')?;
    let end = inner.find('"')?;
    Some(inner[..end].to_string())
}

/// Ключ сравнения названий: нижний регистр, только буквы и цифры.
fn text_key(value: &str) -> String {
    value
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Маленькие .cue-файлы раздачи (в порядке метаданных librqbit).
pub fn cue_candidates(files: &[TorrentFile]) -> Vec<usize> {
    files
        .iter()
        .filter(|f| {
            f.path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("cue"))
                && f.size > 0
                && f.size <= MAX_CUE_BYTES
        })
        .map(|f| f.index)
        .collect()
}

/// Файл-образ для распарсенного CUE: имя из `FILE` против имён файлов
/// раздачи; иначе единственный большой lossless-файл рядом с листом;
/// иначе единственный большой lossless-файл всей раздачи.
pub fn image_for_cue(files: &[TorrentFile], cue_index: usize, matched: &CueTrack) -> Option<usize> {
    let wanted = stem_key(&matched.file);
    if !wanted.is_empty() {
        for file in files {
            if lossless_image(file) && stem_key(&file.path.to_string_lossy()) == wanted {
                return Some(file.index);
            }
        }
    }
    let cue = files.iter().find(|f| f.index == cue_index)?;
    let dir = cue.path.parent();
    let nearby: Vec<&TorrentFile> = files
        .iter()
        .filter(|f| lossless_image(f) && f.path.parent() == dir)
        .collect();
    if nearby.len() == 1 {
        return Some(nearby[0].index);
    }
    let anywhere: Vec<&TorrentFile> = files.iter().filter(|f| lossless_image(f)).collect();
    if anywhere.len() == 1 {
        return Some(anywhere[0].index);
    }
    None
}

/// Большой lossless-образ: FLAC/WavPack/Monkey's Audio.
fn lossless_image(file: &TorrentFile) -> bool {
    file.size >= MIN_IMAGE_BYTES
        && file
            .path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "flac" | "wv" | "ape"))
}

/// `D:\Album\Artist - Album.flac` → `artistalbum`: имя без пути и
/// расширения, в нижнем регистре, только буквы и цифры — так сверяются
/// `FILE "Artist - Album.wav"` из CUE и `Artist - Album.flac` раздачи.
fn stem_key(value: &str) -> String {
    let name = value.rsplit(['\\', '/']).next().unwrap_or(value);
    let stem = Path::new(name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(name);
    text_key(stem)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn parse_str(text: &str) -> CueSheet {
        parse(text.as_bytes()).expect("лист разбирается")
    }

    fn parse_encoded(text: &str, encoding: &'static encoding_rs::Encoding) -> CueSheet {
        let (bytes, _, _) = encoding.encode(text);
        parse(&bytes).expect("лист разбирается")
    }

    const CYRILLIC_CUE: &str = "TITLE \"Дорога сна\"\n\
         PERFORMER \"Мельница\"\n\
         FILE \"Мельница - Дорога сна.flac\" WAVE\n\
         TRACK 01 AUDIO\n\
         TITLE \"Дорога сна\"\n\
         PERFORMER \"Мельница\"\n\
         INDEX 00 00:00:00\n\
         INDEX 01 00:32:00\n\
         TRACK 02 AUDIO\n\
         TITLE \"Ведьма\"\n\
         INDEX 00 04:52:74\n\
         INDEX 01 04:55:20\n\
         TRACK 03 AUDIO\n\
         TITLE \"Она\"\n\
         INDEX 01 09:20:45\n";

    #[test]
    fn parses_utf8_bom_cyrillic() {
        let mut text = String::from('\u{FEFF}');
        text.push_str(CYRILLIC_CUE);
        let sheet = parse_str(&text);
        assert_eq!(sheet.tracks.len(), 3);
        let t1 = &sheet.tracks[0];
        assert_eq!(t1.file, "Мельница - Дорога сна.flac");
        assert_eq!(t1.number, 1);
        assert_eq!(t1.title.as_deref(), Some("Дорога сна"));
        assert_eq!(t1.performer.as_deref(), Some("Мельница"));
        // INDEX 00 (0 с) — не начало трека; начало по INDEX 01.
        assert!((t1.start_sec - 32.0).abs() < 1e-9);
        // Конец — INDEX 01 следующего трека: 4:55 + 20/75.
        let t2_end = 4.0 * 60.0 + 55.0 + 20.0 / 75.0;
        assert!((t1.end_sec.unwrap() - t2_end).abs() < 1e-9);
        // INDEX 00 второго трека (4:52.99) внутрь секции не попадает началом.
        assert!((sheet.tracks[1].start_sec - t2_end).abs() < 1e-9);
        assert!((sheet.tracks[1].duration_sec().unwrap() - (560.6 - t2_end)).abs() < 1e-9);
        // Последний трек файла — конец неизвестен.
        let t3 = &sheet.tracks[2];
        assert!((t3.start_sec - 560.6).abs() < 1e-9);
        assert_eq!(t3.end_sec, None);
        assert!(t3.duration_sec().is_none());
    }

    #[test]
    fn parses_windows_1251_cyrillic() {
        let sheet = parse_encoded(CYRILLIC_CUE, encoding_rs::WINDOWS_1251);
        assert_eq!(sheet.tracks.len(), 3);
        assert_eq!(sheet.tracks[0].title.as_deref(), Some("Дорога сна"));
        assert_eq!(sheet.tracks[0].performer.as_deref(), Some("Мельница"));
        assert_eq!(sheet.tracks[0].file, "Мельница - Дорога сна.flac");
        assert!((sheet.tracks[0].start_sec - 32.0).abs() < 1e-9);
        // Кириллица не может быть спутана с Shift-JIS: каны в декоде нет.
        assert!(sheet.tracks.iter().all(|t| t
            .title
            .as_deref()
            .is_some_and(|s| s.chars().any(|c| matches!(c, '\u{0400}'..='\u{04FF}')))));
    }

    const JAPANESE_CUE: &str = "PERFORMER \"藍井エイル\"\n\
         FILE \"Aoi Eir - BLAU.flac\" WAVE\n\
         TRACK 01 AUDIO\n\
         TITLE \"ひかり\"\n\
         PERFORMER \"藍井エイル\"\n\
         INDEX 01 00:00:00\n\
         TRACK 02 AUDIO\n\
         TITLE \"MEMORIA\"\n\
         INDEX 01 04:10:00\n";

    #[test]
    fn parses_shift_jis_japanese() {
        let sheet = parse_encoded(JAPANESE_CUE, encoding_rs::SHIFT_JIS);
        assert_eq!(sheet.tracks.len(), 2);
        assert_eq!(sheet.tracks[0].title.as_deref(), Some("ひかり"));
        assert_eq!(sheet.tracks[0].performer.as_deref(), Some("藍井エイル"));
        assert!((sheet.tracks[0].start_sec).abs() < 1e-9);
        assert!((sheet.tracks[0].end_sec.unwrap() - 250.0).abs() < 1e-9);
        assert_eq!(sheet.tracks[1].end_sec, None);
    }

    #[test]
    fn parses_multi_file_cue() {
        let sheet = parse_str(
            "FILE \"CD1.flac\" WAVE\n\
             TRACK 01 AUDIO\n\
             TITLE \"A\"\n\
             INDEX 01 00:00:00\n\
             TRACK 02 AUDIO\n\
             TITLE \"B\"\n\
             INDEX 01 03:00:00\n\
             FILE \"CD2.flac\" WAVE\n\
             TRACK 03 AUDIO\n\
             TITLE \"C\"\n\
             INDEX 00 02:00:00\n\
             INDEX 01 02:35:00\n",
        );
        // Внутри одного файла конец — INDEX 01 следующего трека.
        assert_eq!(sheet.tracks[0].file, "CD1.flac");
        assert!((sheet.tracks[0].end_sec.unwrap() - 180.0).abs() < 1e-9);
        // Последний трек файла: конец неизвестен, следующий трек в другом файле.
        assert_eq!(sheet.tracks[1].end_sec, None);
        assert_eq!(sheet.tracks[1].file, "CD1.flac");
        // Новый файл: pregap INDEX 00 (2:00) не начало трека.
        assert_eq!(sheet.tracks[2].file, "CD2.flac");
        assert!((sheet.tracks[2].start_sec - 155.0).abs() < 1e-9);
        assert_eq!(sheet.tracks[2].end_sec, None);
    }

    #[test]
    fn matches_track_by_title_and_duration() {
        let sheet = parse_str(
            "FILE \"Album.flac\" WAVE\n\
             TRACK 01 AUDIO\n\
             TITLE \"One More Time\"\n\
             PERFORMER \"Daft Punk\"\n\
             INDEX 01 00:00:00\n\
             TRACK 02 AUDIO\n\
             TITLE \"Aerodynamic\"\n\
             INDEX 01 05:20:00\n\
             TRACK 03 AUDIO\n\
             TITLE \"Digital Love\"\n\
             INDEX 01 10:10:74\n",
        );
        let hit = sheet
            .match_track("Daft Punk", "Aerodynamic", Some(291.0))
            .expect("трек найден");
        assert_eq!(hit.number, 2);
        // ±3 с: 287.0 не подходит — трек 2 длиннее (290.99 с).
        assert!(sheet
            .match_track("Daft Punk", "Aerodynamic", Some(287.0))
            .is_none());
        // Совпадение по исполнителю выручает, если TITLE пишется иначе.
        let hit = sheet
            .match_track("Daft Punk", "Digital", Some(609.99))
            .expect("найден");
        assert_eq!(hit.number, 3);
        // Тот же исполнитель и та же длительность (~291 с у трека 2), но
        // другое название — это другой трек: произвольный не выбирается.
        assert!(sheet
            .match_track("Daft Punk", "Совсем другое название", Some(291.0))
            .is_none());
        // Ни название, ни исполнитель не совпали — трека нет.
        assert!(sheet
            .match_track("Elsewhere", "Нет такого трека", None)
            .is_none());
    }

    #[test]
    fn rejects_garbage_and_empty_sheets() {
        assert!(parse(b"").is_err());
        assert!(parse(b"REM comment\nFILE test.wav WAVE\n").is_err());
        assert!(parse(b"\xFF\xFE invalid bytes \xDE\xAD").is_err());
        // Не-аудио дорожки пропускаются, лист не ломается.
        let sheet = parse_str(
            "FILE \"data.bin\" BINARY\nTRACK 01 MODE1/2352\nINDEX 01 00:00:00\n\
             FILE \"Album.flac\" WAVE\nTRACK 02 AUDIO\nTITLE \"A\"\nINDEX 01 00:10:00\n",
        );
        assert_eq!(sheet.tracks.len(), 1);
        assert_eq!(sheet.tracks[0].number, 2);
    }

    fn torrent_file(index: usize, path: &str, size: u64) -> TorrentFile {
        TorrentFile {
            index,
            path: PathBuf::from(path),
            size,
            absolute_path: PathBuf::from(path),
        }
    }

    #[test]
    fn finds_cue_candidates() {
        let files = vec![
            torrent_file(0, "cover.jpg", 200_000),
            torrent_file(1, "Artist - Album.cue", 2_000),
            torrent_file(2, "huge.cue", 10_000_000),
            torrent_file(3, "Artist - Album.flac", 300_000_000),
        ];
        assert_eq!(cue_candidates(&files), vec![1]);
    }

    #[test]
    fn associates_image_by_cue_file_name() {
        let files = vec![
            torrent_file(0, "Artist - Album.cue", 2_000),
            torrent_file(1, "01 - Song.flac", 30_000_000),
            torrent_file(2, "Artist - Album.flac", 300_000_000),
        ];
        let sheet = parse_str(
            "FILE \"Artist - Album.wav\" WAVE\nTRACK 01 AUDIO\nTITLE \"X\"\nINDEX 01 00:00:00\n",
        );
        let image = image_for_cue(&files, 0, &sheet.tracks[0]).expect("образ найден");
        assert_eq!(
            image, 2,
            "имя FILE совпадает с образом, а не с пофайловым FLAC"
        );
    }

    #[test]
    fn associates_image_by_same_directory_fallback() {
        let files = vec![
            torrent_file(0, "Album/Artist - Album.cue", 2_000),
            torrent_file(1, "Album/wv/unrelated.flac", 30_000_000),
            torrent_file(2, "Album/Artist - Album.wv", 280_000_000),
        ];
        let sheet = parse_str(
            "FILE \"не то имя.flac\" WAVE\nTRACK 01 AUDIO\nTITLE \"X\"\nINDEX 01 00:00:00\n",
        );
        let image = image_for_cue(&files, 0, &sheet.tracks[0]).expect("образ рядом с листом");
        assert_eq!(image, 2);
    }

    #[test]
    fn associates_image_by_single_lossless_anywhere() {
        let files = vec![
            torrent_file(0, "cue/Artist - Album.cue", 2_000),
            torrent_file(1, "root/Artist - Album.ape", 280_000_000),
        ];
        let sheet = parse_str(
            "FILE \"что-то иное.wav\" WAVE\nTRACK 01 AUDIO\nTITLE \"X\"\nINDEX 01 00:00:00\n",
        );
        assert_eq!(image_for_cue(&files, 0, &sheet.tracks[0]), Some(1));
        // Два разнородных образа без подсказки — выбор невозможен.
        let files = vec![
            torrent_file(0, "a.cue", 2_000),
            torrent_file(1, "a.flac", 280_000_000),
            torrent_file(2, "b.ape", 290_000_000),
        ];
        assert_eq!(image_for_cue(&files, 0, &sheet.tracks[0]), None);
        // Мелких lossless-файлов (< 16 МиБ) образ не заменяет.
        let files = vec![
            torrent_file(0, "a.cue", 2_000),
            torrent_file(1, "a.flac", 5_000_000),
        ];
        assert_eq!(image_for_cue(&files, 0, &sheet.tracks[0]), None);
    }
}
