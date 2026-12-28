//! ffmpeg: сведения о файле (без ffprobe — экономит 100 МБ в установщике) и запуск с прогрессом.

use serde_json::Value;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::appinfo::{command, tool};

/// Run a child with concurrently drained, bounded output and an absolute deadline.
pub(crate) fn command_output(
    command: &mut Command,
    timeout: Duration,
    cancel: Option<&AtomicBool>,
) -> io::Result<Output> {
    const MAX_CAPTURE: usize = 64 * 1024 * 1024;
    let remaining = crate::downloader::music_step_remaining().unwrap_or(timeout);
    let deadline = Instant::now() + timeout.min(remaining);
    let cancelled = || {
        cancel.is_some_and(|c| c.load(Ordering::Acquire))
            || crate::downloader::music_step_cancelled()
    };
    if cancelled() {
        return Err(io::Error::new(io::ErrorKind::Interrupted, "child process cancelled"));
    }
    if Instant::now() >= deadline {
        return Err(io::Error::new(io::ErrorKind::TimedOut, "child process timed out"));
    }
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn()?;
    let stdout = child.stdout.take().expect("piped stdout");
    let stderr = child.stderr.take().expect("piped stderr");
    let drain = |mut pipe: Box<dyn Read + Send>| {
        std::thread::spawn(move || {
            let mut captured = Vec::new();
            let mut buf = [0u8; 16 * 1024];
            loop {
                match pipe.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        let keep = n.min(MAX_CAPTURE.saturating_sub(captured.len()));
                        captured.extend_from_slice(&buf[..keep]);
                    }
                }
            }
            captured
        })
    };
    let out_reader = drain(Box::new(stdout));
    let err_reader = drain(Box::new(stderr));
    let status = loop {
        if cancelled() {
            break Err(io::Error::new(io::ErrorKind::Interrupted, "child process cancelled"));
        }
        if Instant::now() >= deadline {
            break Err(io::Error::new(io::ErrorKind::TimedOut, "child process timed out"));
        }
        match child.try_wait() {
            Ok(Some(status)) if out_reader.is_finished() && err_reader.is_finished() => break Ok(status),
            Ok(_) => {}
            Err(error) => break Err(error),
        }
        std::thread::sleep(
            Duration::from_millis(10).min(deadline.saturating_duration_since(Instant::now())),
        );
    };
    if status.is_err() {
        // A descendant can inherit the pipes, so joining them on timeout would defeat the deadline.
        crate::downloader::kill_tree(child.id());
        let _ = child.kill();
        let _ = child.wait();
    }
    let status = status?;
    let stdout = out_reader
        .join()
        .map_err(|_| io::Error::other("stdout reader panicked"))?;
    let stderr = err_reader
        .join()
        .map_err(|_| io::Error::other("stderr reader panicked"))?;
    Ok(Output {
        status,
        stdout,
        stderr,
    })
}

/// ffmpeg arguments for stream-copy tagging. Existing attached pictures are kept
/// when no replacement cover was supplied; playlist positions are never used as tags.
pub(crate) fn tag_ffmpeg_args(
    src: &Path,
    tmp: &Path,
    cover: Option<&Path>,
    t: &crate::music::Track,
) -> Vec<String> {
    let mut args: Vec<String> = ["-hide_banner", "-loglevel", "error", "-nostdin", "-y", "-i"]
        .map(String::from)
        .to_vec();
    args.push(src.to_string_lossy().into_owned());
    if let Some(cover) = cover {
        args.extend(["-i".into(), cover.to_string_lossy().into_owned()]);
    }
    args.extend(["-map".into(), "0:a".into()]);
    if cover.is_some() {
        args.extend([
            "-map".into(),
            "1:v:0".into(),
            "-c:v".into(),
            "mjpeg".into(),
            "-vf".into(),
            r"scale=min(iw\,1000):min(ih\,1000):force_original_aspect_ratio=decrease".into(),
            "-disposition:v:0".into(),
            "attached_pic".into(),
        ]);
    } else {
        args.extend(["-map".into(), "0:v:disp:attached_pic?".into(), "-c:v".into(), "copy".into()]);
    }
    args.extend(["-c:a".into(), "copy".into()]);
    if matches!(
        tmp.extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .as_deref(),
        Some("aif" | "aiff")
    ) {
        // The AIFF muxer silently drops most metadata unless ID3v2 writing is on.
        args.extend(["-write_id3v2".into(), "1".into()]);
    }
    for (key, value) in [
        ("artist", t.artist.trim().to_string()),
        ("title", t.title.trim().to_string()),
        ("album", t.album.trim().to_string()),
        (
            "date",
            t.year
                .filter(|y| *y > 0)
                .map(|y| y.to_string())
                .unwrap_or_default(),
        ),
        ("ISRC", t.isrc.as_deref().unwrap_or("").trim().to_string()),
        (
            "track",
            t.track_number
                .filter(|n| *n > 0)
                .map(|n| n.to_string())
                .unwrap_or_default(),
        ),
    ] {
        if !value.is_empty() {
            args.extend(["-metadata".into(), format!("{key}={value}")]);
        }
    }
    args.push(tmp.to_string_lossy().into_owned());
    args
}

#[derive(Debug, Default, Clone)]
pub struct MediaInfo {
    pub duration: f64,
    pub fps: f64,
    pub hdr: bool,
    pub has_audio: bool,
    pub has_video: bool,
    /// Кодек первой аудиодорожки по выводу ffmpeg (`opus`, `aac`, `flac`, `pcm_s16le`…).
    pub audio_codec: String,
    /// id видео, записанный программой в тег «комментарий» (`[id] ссылка`) — вместо `[id]` в имени файла
    pub video_id: Option<String>,
}

/// Кодек без потерь, а не просто расширение файла: m4a может содержать как AAC, так и ALAC.
pub fn is_lossless_codec(codec: &str) -> bool {
    let codec = codec.trim().to_ascii_lowercase();
    matches!(
        codec.as_str(),
        "flac"
            | "alac"
            | "ape"
            | "wv"
            | "wavpack"
            | "tta"
            | "tak"
            | "mlp"
            | "truehd"
            | "wmalossless"
            | "pcm"
            | "wav"
            | "aiff"
    ) || codec.starts_with("pcm_")
        || codec.starts_with("dsd_")
}

pub fn is_lossless_extension(ext: &str) -> bool {
    matches!(
        ext.trim_start_matches('.').to_ascii_lowercase().as_str(),
        "flac" | "ape" | "wv" | "wav" | "aif" | "aiff" | "tta" | "tak"
    )
}

/// Containers whose ffmpeg muxer can take our stream-copy metadata (and, where
/// the muxer allows it, an attached cover). Native Telegram containers missing
/// here (`.ape` has no muxer in the shipped ffmpeg) keep the downloaded file as is.
pub(crate) fn supports_tag_finalize(ext: &str) -> bool {
    matches!(
        ext.trim_start_matches('.').to_ascii_lowercase().as_str(),
        "flac" | "mp3" | "m4a" | "ogg" | "opus" | "wav" | "wv" | "aif" | "aiff"
    )
}

/// Решение по сведениям yt-dlp до скачивания. Если кодек неизвестен, безопаснее сохранить
/// исходный поток без `--audio-format flac`, чем случайно сделать lossy → FLAC.
pub fn info_has_lossless_audio(info: &Value) -> bool {
    let codec = info.get("acodec").and_then(Value::as_str).unwrap_or("");
    if !codec.is_empty() && codec != "none" {
        return is_lossless_codec(codec);
    }
    info.get("audio_ext")
        .and_then(Value::as_str)
        .or_else(|| info.get("ext").and_then(Value::as_str))
        .is_some_and(is_lossless_extension)
}

/// Значение тега «комментарий», по которому программа узнаёт своё видео.
pub fn id_comment(id: &str, url: &str) -> String {
    format!("[{id}] {url}").trim().to_string()
}

fn id_in_comment(value: &str) -> Option<String> {
    let id = value.trim().strip_prefix('[')?.split_once(']')?.0;
    (!id.is_empty() && !id.contains(char::is_whitespace)).then(|| id.to_string())
}

/// Разбирает вывод `ffmpeg -i файл` (он пишет сведения в stderr и завершается с ошибкой — это нормально).
pub fn probe(path: &Path) -> MediaInfo {
    let out = command_output(
        &mut command(tool("ffmpeg"))
            .args(["-hide_banner", "-nostdin", "-i"])
            .arg(path),
        Duration::from_secs(15),
        None,
    );
    let text = out
        .map(|o| String::from_utf8_lossy(&o.stderr).into_owned())
        .unwrap_or_default();
    parse_probe(&text)
}

pub fn parse_probe(text: &str) -> MediaInfo {
    let mut m = MediaInfo::default();
    for line in text.lines() {
        let l = line.trim();
        if let Some(rest) = l.strip_prefix("Duration:") {
            let d = rest.trim().split(',').next().unwrap_or("");
            m.duration = parse_hms(d).unwrap_or(0.0);
        } else if l.starts_with("Stream #") && l.contains(": Video:") {
            if m.has_video {
                continue; // берём первый видеопоток (обложки в MKV идут позже)
            }
            m.has_video = true;
            m.hdr = l.contains("smpte2084") || l.contains("arib-std-b67");
            // «…, 2560x1080 [SAR 1:1 DAR 64:27], 47.95 fps, 48 tbr, …»
            for part in l.split(',') {
                if let Some(v) = part.trim().strip_suffix(" fps") {
                    m.fps = parse_num(v).unwrap_or(0.0);
                }
            }
        } else if l.starts_with("Stream #") && l.contains(": Audio:") {
            if !m.has_audio {
                m.audio_codec = l
                    .split_once(": Audio:")
                    .map(|(_, rest)| {
                        rest.trim()
                            .split([',', ' ', '('])
                            .next()
                            .unwrap_or("")
                            .to_ascii_lowercase()
                    })
                    .unwrap_or_default();
            }
            m.has_audio = true;
        } else if m.video_id.is_none() {
            // «    COMMENT         : [jNQXAC9IVRw] https://…» (в MKV ключ заглавными, в MP4 — строчными)
            if let Some((k, v)) = l.split_once(':') {
                if k.trim().eq_ignore_ascii_case("comment") {
                    m.video_id = id_in_comment(v);
                }
            }
        }
    }
    m
}

fn parse_num(v: &str) -> Option<f64> {
    let v = v.trim();
    if let Some(k) = v.strip_suffix('k') {
        return k.parse::<f64>().ok().map(|x| x * 1000.0);
    }
    v.parse().ok()
}

/// «00:01:02.50» → 62.5
pub fn parse_hms(s: &str) -> Option<f64> {
    let mut total = 0.0;
    for part in s.trim().split(':') {
        total = total * 60.0 + part.parse::<f64>().ok()?;
    }
    Some(total)
}

// ---------- retag: теги и обложка существующего файла (только `ffmpeg -i`) ----------

/// Теги, обложка и звук существующего файла из вывода `ffmpeg -i`.
#[derive(Debug, Default, Clone)]
pub struct TagInfo {
    pub artist: String,
    pub title: String,
    pub album: String,
    /// DATE или YEAR как есть: «2024» или «2024-05-01».
    pub date: String,
    /// TRACK как есть: «3» или «3/12».
    pub track: String,
    pub isrc: String,
    /// Есть встроенный поток изображения с disposition `attached_pic`.
    pub has_cover: bool,
    pub has_audio: bool,
    pub audio_codec: String,
    pub duration: f64,
}

impl TagInfo {
    pub fn year(&self) -> Option<u32> {
        self.date.trim().get(..4)?.parse().ok()
    }

    pub fn track_number(&self) -> Option<u32> {
        self.track.split('/').next()?.trim().parse().ok()
    }

    /// Обложка и альбом уже есть — без `--force` файл не трогаем.
    pub fn is_complete(&self) -> bool {
        self.has_cover && !self.album.trim().is_empty()
    }

    pub fn needs_retag(&self, force: bool) -> bool {
        force || !self.is_complete()
    }
}

/// Сведения о тегах файла через `ffmpeg -i` (ffprobe в поставку не входит).
pub fn probe_tags(path: &Path) -> TagInfo {
    let out = command_output(
        &mut command(tool("ffmpeg"))
            .args(["-hide_banner", "-nostdin", "-i"])
            .arg(path),
        Duration::from_secs(15),
        None,
    );
    let text = out
        .map(|o| String::from_utf8_lossy(&o.stderr).into_owned())
        .unwrap_or_default();
    parse_tag_info(&text)
}

/// Разбирает stderr `ffmpeg -i`: глобальные теги до первого потока и признак
/// встроенной обложки. Теги потоков (например, название обложки) не берутся.
pub fn parse_tag_info(text: &str) -> TagInfo {
    let mut t = TagInfo::default();
    let mut in_stream = false;
    for line in text.lines() {
        let l = line.trim();
        if let Some(rest) = l.strip_prefix("Duration:") {
            let d = rest.trim().split(',').next().unwrap_or("");
            t.duration = parse_hms(d).unwrap_or(0.0);
            continue;
        }
        if l.starts_with("Stream #") {
            in_stream = true;
            if l.contains(": Audio:") {
                t.has_audio = true;
                if t.audio_codec.is_empty() {
                    t.audio_codec = l
                        .split_once(": Audio:")
                        .map(|(_, rest)| {
                            rest.trim()
                                .split([',', ' ', '('])
                                .next()
                                .unwrap_or("")
                                .to_ascii_lowercase()
                        })
                        .unwrap_or_default();
                }
            }
            // «Stream #0:1: Video: mjpeg … (attached pic)» или «(attached_pic)».
            if l.contains(": Video:") && (l.contains("attached pic") || l.contains("attached_pic"))
            {
                t.has_cover = true;
            }
            continue;
        }
        if in_stream {
            continue;
        }
        let Some((key, value)) = l.split_once(':') else { continue };
        let key = key.trim().to_ascii_lowercase();
        let value = value.trim();
        if value.is_empty() {
            continue;
        }
        match key.as_str() {
            "artist" => t.artist = value.to_string(),
            "title" => t.title = value.to_string(),
            "album" => t.album = value.to_string(),
            "date" | "year" => {
                if t.date.is_empty() {
                    t.date = value.to_string();
                }
            }
            "track" | "tracknumber" => {
                if t.track.is_empty() {
                    t.track = value.to_string();
                }
            }
            "isrc" => {
                if t.isrc.is_empty() {
                    t.isrc = value.to_string();
                }
            }
            _ => {}
        }
    }
    t
}

/// Fallback из имени файла: необязательный номер трека («248 - » или «01. »),
/// затем первое « - » делит исполнителя и название. Лишние дефисы остаются
/// в названии: «Artist - Title - Remix» → Artist / «Title - Remix».
pub fn parse_filename_meta(name: &str) -> (Option<u32>, String, String) {
    let name = name.trim();
    let name = match name.rsplit_once('.') {
        Some((stem, ext))
            if matches!(
                ext.to_ascii_lowercase().as_str(),
                "flac" | "mp3" | "m4a" | "opus" | "ogg" | "wav" | "aiff" | "aif" | "ape" | "wv"
            ) =>
        {
            stem
        }
        _ => name,
    };
    let mut rest = name.trim();
    let mut num = None;
    let digits = rest.chars().take_while(|c| c.is_ascii_digit()).count();
    if (1..=4).contains(&digits) {
        let after = &rest[digits..];
        if let Some(tail) = after.strip_prefix(" - ").or_else(|| after.strip_prefix(". ")) {
            num = rest[..digits].parse().ok();
            rest = tail.trim();
        }
    }
    match rest.split_once(" - ") {
        Some((artist, title)) => (num, artist.trim().to_string(), title.trim().to_string()),
        None => (num, String::new(), rest.trim().to_string()),
    }
}

/// Переписать теги/обложку без перекодирования звука (`-c:a copy`): ffmpeg пишет
/// временный файл рядом, затем он заменяет исходный. Временный файл удаляется при
/// любой ошибке; при отказе muxer'а встроить обложку теги пишутся без неё.
pub fn retag_file(
    src: &Path,
    cover: Option<&Path>,
    t: &crate::music::Track,
    timeout: Duration,
) -> Result<(), String> {
    if !src.is_file() {
        return Err(crate::tr_format!(
            "файл не найден: {}",
            "file not found: {}",
            src.display()
        ));
    }
    static NEXT_TMP: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let ext = src
        .extension()
        .map(|e| e.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tmp = src.with_extension(format!(
        "vgdtag-{}-{}.{}",
        std::process::id(),
        NEXT_TMP.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        ext
    ));
    let run = |cover: Option<&Path>| -> Result<(), String> {
        let args = tag_ffmpeg_args(src, &tmp, cover, t);
        let mut cmd = command(tool("ffmpeg"));
        cmd.args(args);
        let out = command_output(&mut cmd, timeout, None)
            .map_err(|e| crate::tr_format!("ffmpeg: {e}", "ffmpeg: {e}"))?;
        let size = std::fs::metadata(&tmp).map(|m| m.len()).unwrap_or(0);
        if out.status.success() && size > 0 {
            if let Err(e) = std::fs::rename(&tmp, src) {
                let _ = std::fs::remove_file(&tmp);
                return Err(crate::tr_format!(
                    "не заменить файл: {e}",
                    "couldn't replace the file: {e}"
                ));
            }
            return Ok(());
        }
        let _ = std::fs::remove_file(&tmp);
        let err = String::from_utf8_lossy(&out.stderr)
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("")
            .trim()
            .to_string();
        Err(if err.is_empty() {
            crate::i18n::tr("ffmpeg ничего не записал", "ffmpeg wrote nothing").to_string()
        } else {
            err
        })
    };
    match run(cover) {
        Ok(()) => Ok(()),
        Err(first) if cover.is_some() => {
            let _ = std::fs::remove_file(&tmp);
            run(None).map_err(|second| format!("{first}; {second}"))
        }
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

struct RetagTemp(Option<PathBuf>);

impl Drop for RetagTemp {
    fn drop(&mut self) {
        if let Some(path) = self.0.take() {
            let _ = std::fs::remove_file(path);
        }
    }
}

fn retag_is_audio(path: &Path) -> bool {
    path.extension().is_some_and(|extension| {
        matches!(
            extension.to_string_lossy().to_ascii_lowercase().as_str(),
            "flac" | "mp3" | "m4a" | "opus"
        )
    })
}

fn retag_collect(path: &Path, out: &mut Vec<PathBuf>) {
    if path.is_file() {
        if retag_is_audio(path) {
            out.push(path.to_path_buf());
        }
    } else if let Ok(entries) = std::fs::read_dir(path) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                retag_collect(&p, out);
            } else if retag_is_audio(&p) {
                out.push(p);
            }
        }
    }
}

fn retag_plan(t: &crate::music::Track, info: &TagInfo, cover: bool) -> String {
    let mut fields = Vec::new();
    if !t.artist.trim().is_empty() && t.artist != info.artist {
        fields.push(format!("artist={}", t.artist));
    }
    if !t.title.trim().is_empty() && t.title != info.title {
        fields.push(format!("title={}", t.title));
    }
    if !t.album.trim().is_empty() && t.album != info.album {
        fields.push(format!("album={}", t.album));
    }
    if t.year.is_some() && t.year != info.year() {
        fields.push(format!("date={}", t.year.unwrap_or_default()));
    }
    if t.track_number.is_some() && t.track_number != info.track_number() {
        fields.push(format!("track={}", t.track_number.unwrap_or_default()));
    }
    if t.isrc
        .as_deref()
        .is_some_and(|v| !v.is_empty() && v != info.isrc)
    {
        fields.push(format!(
            "isrc={}",
            t.isrc.as_deref().unwrap_or_default()
        ));
    }
    if cover {
        fields.push("cover".into());
    }
    if fields.is_empty() {
        String::new()
    } else {
        format!(": {}", fields.join(", "))
    }
}

/// Retag supported audio files recursively. Logging and dry-run behavior are
/// shared by CLI and GUI callers; this function never returns an exit status.
pub fn retag_batch(root: &Path, dry_run: bool, force: bool, mut log: impl FnMut(String)) {
    let mut files = Vec::new();
    retag_collect(root, &mut files);
    files.sort();
    if files.is_empty() {
        log(
            crate::i18n::tr(
                "vgd retag: аудиофайлов (flac/mp3/m4a/opus) не найдено",
                "vgd retag: no audio files (flac/mp3/m4a/opus) found",
            )
            .into(),
        );
        return;
    }
    let total = files.len();
    log(format!(
        "{} {total}",
        crate::i18n::tr("▶ retag: файлов", "▶ retag: files")
    ));
    static NEXT_COVER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let (mut updated, mut skipped, mut missed) = (0usize, 0usize, 0usize);
    for (i, file) in files.iter().enumerate() {
        let pos = format!("[{}/{}]", i + 1, total);
        let name = file
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let info = probe_tags(file);
        if !info.has_audio {
            log(format!(
                "{pos} miss {name} ({})",
                crate::i18n::tr(
                    "не аудио или ffmpeg не прочитал",
                    "not audio or ffmpeg couldn't read it"
                )
            ));
            missed += 1;
            continue;
        }
        if !info.needs_retag(force) {
            log(format!("{pos} skip {name}"));
            skipped += 1;
            continue;
        }
        let (num, file_artist, file_title) = parse_filename_meta(&name);
        let mut track = crate::music::Track {
            artist: if info.artist.trim().is_empty() {
                file_artist
            } else {
                info.artist.clone()
            },
            title: if info.title.trim().is_empty() {
                file_title
            } else {
                info.title.clone()
            },
            album: info.album.clone(),
            year: info.year(),
            track_number: info.track_number().or(num),
            isrc: (!info.isrc.trim().is_empty()).then(|| info.isrc.clone()),
            duration: (info.duration > 0.0).then_some(info.duration),
            ..Default::default()
        };
        let original = track.clone();
        if force {
            track.album.clear();
            track.year = None;
            track.track_number = None;
            track.isrc = None;
        }
        let mut cover = RetagTemp(None);
        let mut cover_found = false;
        if !track.artist.trim().is_empty() && !track.title.trim().is_empty() {
            crate::music::retag_enrich(&mut track, |url| {
                let Ok(response) = crate::http::get(url)
                    .connect_timeout(2)
                    .timeout(4)
                    .send()
                else {
                    return false;
                };
                let bytes = &response.body;
                if !(200..300).contains(&response.status)
                    || bytes.is_empty()
                    || bytes.len() > 12 * 1024 * 1024
                {
                    return false;
                }
                let ext = if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
                    "jpg"
                } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
                    "png"
                } else if bytes.len() >= 12
                    && &bytes[..4] == b"RIFF"
                    && &bytes[8..12] == b"WEBP"
                {
                    "webp"
                } else {
                    return false;
                };
                if dry_run {
                    cover_found = true;
                    return true;
                }
                let path = std::env::temp_dir().join(format!(
                    "vgd-retag-{}-{}.{}",
                    std::process::id(),
                    NEXT_COVER.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
                    ext
                ));
                if std::fs::write(&path, bytes).is_err() {
                    let _ = std::fs::remove_file(&path);
                    return false;
                }
                cover.0 = Some(path);
                true
            });
        }
        if force {
            if track.album.trim().is_empty() {
                track.album = original.album.clone();
            }
            if track.year.is_none() {
                track.year = original.year;
            }
            if track.track_number.is_none() {
                track.track_number = original.track_number;
            }
            if track.isrc.is_none() {
                track.isrc = original.isrc.clone();
            }
        }
        let has_cover = cover_found || cover.0.as_ref().is_some_and(|p| p.is_file());
        let changed = force
            || has_cover
            || track.album != info.album
            || track.year != info.year()
            || track.track_number != info.track_number()
            || track.isrc.as_deref().unwrap_or("") != info.isrc
            || track.artist != info.artist
            || track.title != info.title;
        if !changed {
            log(format!(
                "{pos} miss {name} ({})",
                crate::i18n::tr("новых данных нет", "nothing new found")
            ));
            missed += 1;
            continue;
        }
        let plan = retag_plan(&track, &info, has_cover);
        if dry_run {
            log(format!("{pos} updated {name}{plan} (dry-run)"));
            updated += 1;
            continue;
        }
        let mut write = track.clone();
        if !force {
            if write.artist == info.artist { write.artist.clear(); }
            if write.title == info.title { write.title.clear(); }
            if write.album == info.album { write.album.clear(); }
            if write.year == info.year() { write.year = None; }
            if write.track_number == info.track_number() { write.track_number = None; }
            if write.isrc.as_deref().unwrap_or("") == info.isrc { write.isrc = None; }
        }
        match retag_file(file, cover.0.as_deref(), &write, Duration::from_secs(120)) {
            Ok(()) => {
                log(format!("{pos} updated {name}{plan}"));
                updated += 1;
            }
            Err(e) => {
                log(format!("{pos} miss {name}: {e}"));
                missed += 1;
            }
        }
    }
    log(String::new());
    log(format!(
        "{}: {} {}, {} {}, {} {}",
        crate::i18n::tr("Итого", "total"),
        crate::i18n::tr("обновлено", "updated"),
        updated,
        crate::i18n::tr("пропущено", "skipped"),
        skipped,
        crate::i18n::tr("без данных", "missed"),
        missed
    ));
}

pub fn fmt_bytes(n: f64) -> String {
    if n <= 0.0 {
        return String::new();
    }
    let mut n = n;
    for unit in [
        crate::i18n::tr("Б", "B"),
        crate::i18n::tr("КБ", "KB"),
        crate::i18n::tr("МБ", "MB"),
        crate::i18n::tr("ГБ", "GB"),
    ] {
        if n < 1024.0 {
            return format!("{n:.1} {unit}");
        }
        n /= 1024.0;
    }
    format!("{n:.1} {}", crate::i18n::tr("ТБ", "TB"))
}

pub fn fmt_eta(s: f64) -> String {
    if !s.is_finite() || s < 0.0 {
        return String::new();
    }
    let s = s as u64;
    let (h, m, sec) = (s / 3600, s % 3600 / 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{sec:02}")
    } else {
        format!("{m}:{sec:02}")
    }
}

// ---------- реальная разрядность и апсэмпл (турнир Hi-Res, bench.rs) ----------

/// Эффективная разрядность по сэмплам `s32le` (как отдаёт ffmpeg `-f s32le`:
/// 16-bit — левым сдвигом <<16, 24-bit — <<8, 32-bit — как есть).
///
/// Логика: значимые биты ищем снизу. Если все сэмплы кратны 2^16 (младшие 16 бит
/// нули) — реально 16 бит независимо от заявленных 24/32. Если заявлено 32, а
/// младшие 8 бит нули, но бит 8..16 живёт — реальная 24. Тишина (все нули) —
/// неопределённость: возвращаем заявленную без флага padding.
pub fn effective_bit_depth(samples: &[i32], declared: u32) -> (u32, bool) {
    if declared <= 16 || samples.iter().all(|s| *s == 0) {
        return (declared, false);
    }
    let any_low16 = samples.iter().any(|s| s & 0xFFFF != 0);
    if !any_low16 {
        return (16, true);
    }
    if declared >= 32 {
        let any_low8 = samples.iter().any(|s| s & 0xFF != 0);
        if !any_low8 {
            return (24, true);
        }
    }
    (declared, false)
}

/// Есть ли реальная энергия выше 23 кГц (иначе полка ресемплера из 44,1 кГц).
/// `samples` — моно в нативной частоте файла. Порог: верх тише полосы 16–20 кГц
/// больше чем на 55 дБ — считаем апсэмплом (настоящий Hi-Res мастер шум верхов имеет).
pub fn is_upsampled_hires(samples: &[f32], sample_rate: u32) -> bool {
    if sample_rate < 88_200 || samples.len() < 8192 {
        return false;
    }
    let nyq = sample_rate as f64 / 2.0;
    let n = 8192usize;
    let half = n / 2;
    let hann: Vec<f32> = (0..n)
        .map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / (n - 1) as f32).cos())
        .collect();
    let mut psd = vec![0f64; half + 1];
    let mut frames = 0usize;
    let mut pos = 0usize;
    while pos + n <= samples.len() && frames < 64 {
        let mut re: Vec<f32> = samples[pos..pos + n]
            .iter()
            .zip(&hann)
            .map(|(s, w)| s * w)
            .collect();
        let mut im = vec![0f32; n];
        crate::fingerprint::fft(&mut re, &mut im);
        for (k, v) in psd.iter_mut().enumerate() {
            *v += (re[k] * re[k] + im[k] * im[k]) as f64;
        }
        frames += 1;
        pos += half;
    }
    if frames == 0 {
        return false;
    }
    let bin = |f: f64| ((f / nyq) * half as f64).round() as usize;
    let band = |lo: f64, hi: f64| -> f64 {
        let (a, b) = (bin(lo).min(half), bin(hi).min(half));
        if b <= a {
            0.0
        } else {
            psd[a..b].iter().sum::<f64>() / (b - a) as f64
        }
    };
    let reference = band(16_000.0, 20_000.0);
    let highs = band(23_000.0, nyq - 500.0);
    if reference <= 0.0 {
        return false;
    }
    let db = 10.0 * (highs.max(1e-300) / reference).log10();
    db < -55.0
}

/// Реальное качество аудиофайла для турнира Hi-Res: разрядность после отсева
/// пустого padding'а, частота, флаги фейкового «24-bit» и апсэмпла.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AudioQuality {
    /// Эффективная разрядность (`effective_bit_depth`): padded 24-bit разжалован до 16.
    pub bit_depth: u32,
    /// Частота дискретизации, Гц (0 — не удалось прочитать).
    pub sample_rate: u32,
    /// Заявленный 24/32-bit оказался пустым padding'ом.
    pub padded: bool,
    /// Частота выше 88,2 кГц, но энергии >23 кГц нет — апсэмпл.
    pub upsampled: bool,
}

/// Ранг качества в турнире Hi-Res (чем больше — тем лучше):
/// 4 — честный 24-bit при >= 88,2 кГц (не апсэмпл); 3 — честный 24-bit при 44,1/48 кГц;
/// 2 — честный 16-bit при >= 88,2 кГц; 1 — честный 16-bit при 44,1/48 кГц
/// (включая разжалованный padded-«24-bit»).
pub fn hires_rank(q: &AudioQuality) -> u8 {
    if q.upsampled {
        return 0;
    }
    let true24 = q.bit_depth >= 24;
    let hires_rate = q.sample_rate >= 88_200;
    match (true24, hires_rate) {
        (true, true) => 4,
        (true, false) => 3,
        (false, true) => 2,
        (false, false) => 1,
    }
}

/// Короткое описание качества для журнала турнира: «честный 24-bit / 96 кГц»,
/// «padded 24-bit (реально 16 бит) / 44.1 кГц», «апсэмпл 16-bit / 96 кГц».
pub fn hires_quality_text(q: &AudioQuality) -> String {
    let khz = if q.sample_rate % 1000 == 0 {
        format!("{}", q.sample_rate / 1000)
    } else {
        format!("{:.1}", q.sample_rate as f64 / 1000.0)
    };
    let bits = if q.padded {
        crate::i18n::tr(
            "padded 24-bit (реально 16 бит)",
            "padded 24-bit (actually 16-bit)",
        )
        .to_string()
    } else if q.upsampled {
        crate::tr_format!("апсэмпл {}-bit", "upsampled {}-bit", q.bit_depth)
    } else {
        crate::tr_format!("честный {}-bit", "genuine {}-bit", q.bit_depth)
    };
    format!("{bits} / {khz} {}", crate::i18n::tr("кГц", "kHz"))
}

/// Декодировать 10 секунд из середины в s32le (все каналы, без микса: микс вниз
/// в моно добавит младшие биты и убьёт детектор padding).
pub fn decode_s32_middle(path: &Path, duration_s: f64) -> Option<Vec<i32>> {
    let start = ((duration_s - 10.0) / 2.0).max(0.0);
    let out = command_output(
        &mut command(tool("ffmpeg"))
            .args([
                "-v",
                "error",
                "-nostdin",
                "-ss",
                &format!("{start:.3}"),
                "-i",
            ])
            .arg(path)
            .args(["-t", "10", "-vn", "-f", "s32le", "-"]),
        Duration::from_secs(60),
        None,
    )
    .ok()?;
    if !out.status.success() || out.stdout.len() < 16 {
        return None;
    }
    Some(
        out.stdout
            .chunks_exact(4)
            .map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .collect(),
    )
}

/// Моно в нативной частоте для спектрального апсэмпл-чека.
pub fn decode_f32_middle(path: &Path, duration_s: f64) -> Option<Vec<f32>> {
    let start = ((duration_s - 10.0) / 2.0).max(0.0);
    let out = command_output(
        &mut command(tool("ffmpeg"))
            .args([
                "-v",
                "error",
                "-nostdin",
                "-ss",
                &format!("{start:.3}"),
                "-i",
            ])
            .arg(path)
            .args(["-t", "10", "-vn", "-ac", "1", "-f", "f32le", "-"]),
        Duration::from_secs(60),
        None,
    )
    .ok()?;
    if !out.status.success() || out.stdout.len() < 16 {
        return None;
    }
    Some(
        out.stdout
            .chunks_exact(4)
            .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .collect(),
    )
}

// ---------- спектральная проверка lossless («отсеивать фейковый flac») ----------

/// Длина кадра анализа: 8192 отсчёта (~0,19 с) — бин ~5–6 Гц при 44,1/48 кГц.
const AF_FRAME: usize = 8192;

/// Вердикт одного окна.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AfVerdict {
    /// В окне есть настоящие высокие частоты — файл не пережат.
    Genuine,
    /// В окне виден ступенчатый срез спектра — след mp3/aac.
    Fake,
    /// Окно слишком тёмое или короткое — судить о нём нельзя.
    Quiet,
}

/// Настоящий ли это lossless, а не пережатый из mp3/aac и пересобранный в `.flac`.
/// `Ok(false)` — фейк, `Ok(true)` — настоящий (или неопределённо тихий), `Err` — проверить
/// не удалось (нет ffmpeg, файл не читается): в этом случае файл не выбрасываем.
///
/// Берутся 2–3 окна по 4 секунды из средней части трека (начало и конец часто тихие), в каждом
/// через ffmpeg (`f32le` через pipe) считается средний спектр. У пережатых файлов энергия выше
/// ~16–19,5 кГц оборвана ступенькой, у настоящих записей верх продолжается. Тихие «тёмные»
/// записи (сольное пианино, эмбиент) не судим — у них верхов и так почти нет.
pub fn is_authentic_lossless(ffmpeg_path: &Path, audio_path: &Path) -> Result<bool, String> {
    let (rate, dur) = ffmpeg_audio_info(ffmpeg_path, audio_path);
    if rate == 0 || dur <= 0.0 {
        return Err(crate::tr_format!(
            "не удалось прочитать сведения о файле (ffmpeg: {}, существует: {})",
            "couldn't read file info (ffmpeg: {}, exists: {})",
            ffmpeg_path.display(),
            ffmpeg_path.is_file()
        ));
    }
    let win = 4.0_f64.min(dur);
    let starts: Vec<f64> = if dur < win + 2.0 {
        vec![(dur - win) / 2.0]
    } else {
        [0.25, 0.5, 0.75]
            .into_iter()
            .map(|f| (dur * f).min(dur - win))
            .collect()
    };
    let mut windows: Vec<Vec<f32>> = Vec::new();
    let mut decoded_any = false;
    for start in starts {
        if let Some(x) = decode_window(ffmpeg_path, audio_path, start, win) {
            decoded_any = true;
            if x.len() >= AF_FRAME * 2 {
                windows.push(x);
            }
        }
    }
    if !decoded_any {
        return Err(crate::i18n::tr(
            "ffmpeg не прочитал звук файла",
            "ffmpeg couldn't read the audio",
        )
        .into());
    }
    if windows.is_empty() {
        // A short readable segment is insufficient for the spectral classifier,
        // not evidence of corruption or lossy transcoding.
        return Ok(true);
    }
    let refs: Vec<&[f32]> = windows.iter().map(Vec::as_slice).collect();
    Ok(spectral_verdict(rate, &refs) != AfVerdict::Fake)
}

/// Частота дискретизации аудио (Гц; 0 — не удалось) и длительность (с) по выводу `ffmpeg -i`.
fn ffmpeg_audio_info(ffmpeg: &Path, audio: &Path) -> (u32, f64) {
    let text = command_output(
        &mut crate::appinfo::command(ffmpeg)
            .args(["-hide_banner", "-nostdin", "-i"])
            .arg(audio),
        Duration::from_secs(15),
        None,
    )
    .map(|o| String::from_utf8_lossy(&o.stderr).into_owned())
    .unwrap_or_default();
    // «…  Stream #0:1(eng): Audio: flac, 44100 Hz, stereo, s16 …» — частота своего файла,
    // без перекодирования: пересэмплер сам мог бы срезать верх.
    let rate = text
        .lines()
        .find(|l| l.contains(": Audio:"))
        .and_then(|l| {
            l.split(',').find_map(|seg| {
                let mut parts = seg.trim().split_whitespace();
                let hz = parts.next()?;
                hz.parse::<u32>()
                    .ok()
                    .filter(|_| parts.next().unwrap_or("").starts_with("Hz"))
            })
        })
        .unwrap_or(0);
    (rate, parse_probe(&text).duration)
}

/// Отрывок [start; start+secs) моно `f32le` через pipe, в исходной частоте файла.
fn decode_window(ffmpeg: &Path, audio: &Path, start: f64, secs: f64) -> Option<Vec<f32>> {
    let out = command_output(
        &mut crate::appinfo::command(ffmpeg)
            .args([
                "-v",
                "error",
                "-nostdin",
                "-ss",
                &format!("{start:.3}"),
                "-i",
            ])
            .arg(audio)
            .args([
                "-t",
                &format!("{secs:.3}"),
                "-vn",
                "-ac",
                "1",
                "-f",
                "f32le",
                "-",
            ]),
        Duration::from_secs(60),
        None,
    )
    .ok()?;
    if !out.status.success() || out.stdout.len() < 4 {
        return None;
    }
    Some(
        out.stdout
            .chunks_exact(4)
            .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .collect(),
    )
}

/// Итог по окнам. Настоящее окно решает в пользу файла (срез кодека виден в любом громком
/// месте, а не локально); фейк — когда «срез» нашёлся хотя бы в половине окон.
fn spectral_verdict(rate: u32, windows: &[&[f32]]) -> AfVerdict {
    let verdicts: Vec<AfVerdict> = windows.iter().map(|w| window_verdict(rate, w)).collect();
    if verdicts.contains(&AfVerdict::Genuine) {
        return AfVerdict::Genuine;
    }
    let fakes = verdicts.iter().filter(|v| **v == AfVerdict::Fake).count();
    if fakes * 2 >= windows.len() {
        AfVerdict::Fake
    } else {
        AfVerdict::Quiet
    }
}

/// Средний спектр окна (кадры 8192 с перекрытием, окно Ханна) и его проверка.
/// Пороги в дБ относительно «середины» спектра 4–14 кГц: срез кодека — падение на десятки
/// децибел в пределах сотни герц, естественное затухание записи плавное и ступенек не делает.
fn window_verdict(rate: u32, x: &[f32]) -> AfVerdict {
    let nyq = rate as f64 / 2.0;
    // Верхние полосы должны существовать, иначе сравнивать не с чем (низкие частоты файла).
    if nyq < 21_300.0 || x.len() < AF_FRAME {
        return AfVerdict::Quiet;
    }
    let n = AF_FRAME;
    let half = n / 2;
    let hann: Vec<f32> = (0..n)
        .map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / (n - 1) as f32).cos())
        .collect();
    let mut psd = vec![0f64; half + 1];
    let mut frames = 0usize;
    let mut pos = 0usize;
    while pos + n <= x.len() {
        let mut re: Vec<f32> = x[pos..pos + n]
            .iter()
            .zip(&hann)
            .map(|(s, w)| s * w)
            .collect();
        let mut im = vec![0f32; n];
        crate::fingerprint::fft(&mut re, &mut im);
        for (k, v) in psd.iter_mut().enumerate() {
            *v += (re[k] * re[k] + im[k] * im[k]) as f64;
        }
        frames += 1;
        pos += half;
    }
    if frames == 0 {
        return AfVerdict::Quiet;
    }
    let scale = 1.0 / frames as f64;
    for v in psd.iter_mut() {
        *v *= scale;
    }
    let total: f64 = psd[1..].iter().sum();
    let mid = band_mean(&psd, rate, 4_000.0, 14_000.0);
    let dark = band_mean(&psd, rate, 8_000.0, 15_000.0);
    let high = band_mean(&psd, rate, 16_500.0, 20_500.0);
    let high2 = band_mean(&psd, rate, 18_000.0, 21_000.0);
    // Средней полосы нет (тишина или сплошной бас) — судить нечего.
    if total <= 0.0 || band_sum(&psd, rate, 4_000.0, 14_000.0) < total * 1e-4 {
        return AfVerdict::Quiet;
    }
    let db = |a: f64, b: f64| 10.0 * (a.max(1e-300) / b).log10();
    // «Тёмная» запись: в полосе 8–15 кГц почти ничего нет — о верхах судить нельзя, не рискуем.
    if db(dark, mid) < -38.0 {
        return AfVerdict::Quiet;
    }
    // Ступенчатый срез: под частотой среза содержимое есть, сразу над — обрыв. На самом верху
    // (20,5 кГц — типичный срез mp3 320) падение требуем резче: у настоящих записей там
    // нередко просто полка, а не обрыв.
    let mut fc: f64 = 14_500.0;
    loop {
        let above_hi = (fc + 1_000.0).min(nyq - 100.0);
        if above_hi <= fc + 100.0 {
            break;
        }
        let below = band_mean(&psd, rate, fc - 700.0, fc - 100.0);
        let above = band_mean(&psd, rate, fc + 100.0, above_hi);
        let drop = if fc > 19_500.0 { -35.0 } else { -25.0 };
        if db(below, mid) > -35.0 && db(above, below) < drop {
            return AfVerdict::Fake;
        }
        if fc >= 20_500.0 {
            break;
        }
        fc += 1_000.0;
    }
    // Настоящая запись: верх соизмерим с серединой (тише не более чем на ~45–50 дБ).
    if db(high, mid) > -45.0 && db(high2, mid) > -50.0 {
        return AfVerdict::Genuine;
    }
    AfVerdict::Quiet
}

/// Границы полосы в номерах бинов среднего спектра (бины 0…N/2).
fn band_bins(psd_len: usize, rate: u32, lo: f64, hi: f64) -> (usize, usize) {
    let nyq = rate as f64 / 2.0;
    let last = (psd_len - 1) as f64;
    let bin = |f: f64| ((f / nyq) * last).round().clamp(0.0, last) as usize;
    let a = bin(lo);
    let b = bin(hi).clamp(a + 1, psd_len - 1);
    (a, b)
}

/// Суммарная мощность бинов полосы [lo, hi) Гц.
fn band_sum(psd: &[f64], rate: u32, lo: f64, hi: f64) -> f64 {
    let (a, b) = band_bins(psd.len(), rate, lo, hi);
    psd[a..b].iter().sum()
}

/// Средняя мощность бина полосы [lo, hi) Гц (PSD): справедливо для полос разной ширины.
fn band_mean(psd: &[f64], rate: u32, lo: f64, hi: f64) -> f64 {
    let (a, b) = band_bins(psd.len(), rate, lo, hi);
    psd[a..b].iter().sum::<f64>() / (b - a) as f64
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    #[test]
    fn probe_text() {
        let t = "Input #0, matroska,webm, from 'a.mkv':\n  Duration: 00:00:36.04, start: 0.000000, bitrate: 3000 kb/s\n  Stream #0:0(eng): Video: av1 (libdav1d) (Main), yuv420p10le(tv, bt2020nc/bt2020/smpte2084), 2560x1080, SAR 1:1 DAR 64:27, 47.95 fps, 48 tbr, 1k tbn (default)\n  Stream #0:1(eng): Audio: opus, 48000 Hz, stereo, fltp (default)\n";
        let m = parse_probe(t);
        assert!((m.duration - 36.04).abs() < 1e-6);
        assert!((m.fps - 47.95).abs() < 1e-6);
        assert!(m.hdr && m.has_audio && m.has_video);
        assert_eq!(m.audio_codec, "opus");
        assert_eq!(m.video_id, None);
    }

    #[test]
    fn command_output_times_out_and_reaps() {
        let mut cmd = if cfg!(windows) {
            let mut c = Command::new("cmd");
            c.args(["/C", "ping -n 8 127.0.0.1 > nul"]);
            c
        } else {
            let mut c = Command::new("sh");
            c.args(["-c", "sleep 8"]);
            c
        };
        let started = Instant::now();
        let result = command_output(&mut cmd, Duration::from_millis(100), None);
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::TimedOut);
        assert!(started.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn command_output_observes_cancellation() {
        let cancel = AtomicBool::new(true);
        let mut cmd = if cfg!(windows) {
            Command::new("cmd")
        } else {
            Command::new("sh")
        };
        let result = command_output(&mut cmd, Duration::from_secs(5), Some(&cancel));
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::Interrupted);
    }

    #[test]
    fn remux_preserves_donor_attached_picture_and_tags() {
        let ffmpeg = tool("ffmpeg");
        if !ffmpeg.is_file() {
            return;
        }
        let base = std::env::temp_dir().join(format!(
            "vgd-attached-pic-{}-{}",
            std::process::id(),
            NEXT_TEST_FILE.fetch_add(1, Ordering::Relaxed)
        ));
        let source = base.with_extension("flac");
        let tagged = base.with_extension("tagged.flac");
        let cover = base.with_extension("jpg");
        let replacement = base.with_extension("replaced.flac");
        let run = |cmd: &mut Command| {
            let out = command_output(cmd, Duration::from_secs(10), None).unwrap();
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
            out.stdout
        };
        run(command(&ffmpeg)
            .args(["-v", "error", "-f", "lavfi", "-i", "color=c=red:s=64x64", "-frames:v", "1"])
            .arg(&cover));
        run(command(&ffmpeg)
            .args(["-v", "error", "-f", "lavfi", "-i", "sine=frequency=440:duration=1", "-i"])
            .arg(&cover)
            .args(["-map", "0:a", "-map", "1:v", "-c", "copy", "-c:a", "flac", "-disposition:v", "attached_pic"])
            .arg(&source));
        let track = crate::music::Track {
            artist: "artist".into(),
            title: "title".into(),
            album: "album".into(),
            year: Some(2024),
            track_number: Some(7),
            isrc: Some("USAAA2400001".into()),
            ..Default::default()
        };
        let args = tag_ffmpeg_args(&source, &tagged, None, &track);
        let out = command_output(
            &mut command(&ffmpeg).args(args),
            Duration::from_secs(20),
            None,
        )
        .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let info = command_output(
            &mut command(&ffmpeg)
                .args(["-hide_banner", "-nostdin", "-i"])
                .arg(&tagged),
            Duration::from_secs(10),
            None,
        )
        .unwrap();
        let text = String::from_utf8_lossy(&info.stderr);
        assert!(text.contains("attached pic"), "{text}");
        assert!(text.contains("artist"), "{text}");
        assert!(text.contains("title"), "{text}");
        assert!(text.contains("2024"), "{text}");
        assert!(text.contains("USAAA2400001"), "{text}");
        assert!(text.contains("track"), "{text}");

        run(command(&ffmpeg).args(tag_ffmpeg_args(&source, &replacement, Some(&cover), &track)));
        let hash = |path: &Path, stream| {
            run(command(&ffmpeg)
                .args(["-v", "error", "-i"])
                .arg(path)
                .args(["-map", stream, "-c", "copy", "-f", "hash", "-"]))
        };
        assert_eq!(hash(&source, "0:v:0"), hash(&tagged, "0:v:0"));
        assert_eq!(hash(&source, "0:a:0"), hash(&tagged, "0:a:0"));
        assert_eq!(hash(&source, "0:a:0"), hash(&replacement, "0:a:0"));
        for path in [source, tagged, cover, replacement] {
            let _ = std::fs::remove_file(path);
        }
    }

    static NEXT_TEST_FILE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

    fn test_base(tag: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "vgd-{tag}-{}-{}",
            std::process::id(),
            NEXT_TEST_FILE.fetch_add(1, Ordering::Relaxed)
        ))
    }

    fn run_ffmpeg(args: impl IntoIterator<Item = std::ffi::OsString>) -> Output {
        let mut cmd = command(tool("ffmpeg"));
        cmd.args(args);
        let out = command_output(&mut cmd, Duration::from_secs(20), None).unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        out
    }

    #[test]
    fn filename_meta_strips_track_prefix_and_keeps_hyphens() {
        let (n, artist, title) = parse_filename_meta("248 - Kikuo - 愛して 愛して 愛して.flac");
        assert_eq!(n, Some(248));
        assert_eq!(artist, "Kikuo");
        assert_eq!(title, "愛して 愛して 愛して");

        let (n, artist, title) = parse_filename_meta("01. Artist - Title - Remix.mp3");
        assert_eq!(n, Some(1));
        assert_eq!(artist, "Artist");
        assert_eq!(title, "Title - Remix");

        let (n, artist, title) = parse_filename_meta("Artist - Title");
        assert_eq!(n, None);
        assert_eq!(artist, "Artist");
        assert_eq!(title, "Title");

        let (n, artist, title) = parse_filename_meta("Только название.flac");
        assert_eq!(n, None);
        assert_eq!(artist, "");
        assert_eq!(title, "Только название");
    }

    #[test]
    fn retag_collects_supported_extensions_in_temp_dir() {
        let root = test_base("retag-collect");
        let sub = root.join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        for name in ["a.flac", "b.mp3", "c.MP3", "d.m4a", "e.opus", "f.txt"] {
            std::fs::write(root.join(name), []).unwrap();
        }
        std::fs::write(sub.join("g.flac"), []).unwrap();
        let mut files = Vec::new();
        retag_collect(&root, &mut files);
        files.sort();
        assert_eq!(files.len(), 6);
        assert!(files.iter().any(|p| p.ends_with("g.flac")));
        assert!(!files.iter().any(|p| p.ends_with("f.txt")));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn probe_detects_attached_pic_and_album_for_skip() {
        let ffmpeg = tool("ffmpeg");
        if !ffmpeg.is_file() {
            return;
        }
        let base = test_base("retag-skip");
        let cover = base.with_extension("jpg");
        let audio = base.with_extension("flac");
        run_ffmpeg(
            [
                "-v", "error", "-f", "lavfi", "-i", "color=c=red:s=64x64", "-frames:v", "1",
            ]
            .map(std::ffi::OsString::from)
            .into_iter()
            .chain([cover.clone().into_os_string()]),
        );
        run_ffmpeg(
            [
                "-v", "error", "-f", "lavfi", "-i", "sine=frequency=440:duration=1", "-i",
            ]
            .map(std::ffi::OsString::from)
            .into_iter()
            .chain([cover.clone().into_os_string()])
            .chain(
                [
                    "-map", "0:a", "-map", "1:v", "-c:a", "flac", "-c:v", "copy",
                    "-disposition:v", "attached_pic", "-metadata", "album=Album X",
                    "-metadata", "artist=Artist", "-metadata", "title=Title",
                ]
                .map(std::ffi::OsString::from),
            )
            .chain([audio.clone().into_os_string()]),
        );
        let info = probe_tags(&audio);
        assert!(info.has_audio, "{info:?}");
        assert!(info.has_cover, "{info:?}");
        assert_eq!(info.album, "Album X");
        assert!(info.is_complete());
        // [skip]: обложка и альбом уже есть; --force всё равно обрабатывает.
        assert!(!info.needs_retag(false));
        assert!(info.needs_retag(true));
        let _ = std::fs::remove_file(&cover);
        let _ = std::fs::remove_file(&audio);
    }

    #[test]
    fn retag_adds_cover_and_album_without_reencoding_audio() {
        let ffmpeg = tool("ffmpeg");
        if !ffmpeg.is_file() {
            return;
        }
        let base = test_base("retag-write");
        let audio = base.with_extension("flac");
        let cover = base.with_extension("jpg");
        run_ffmpeg(
            [
                "-v", "error", "-f", "lavfi", "-i", "sine=frequency=440:duration=1", "-c:a",
                "flac",
            ]
            .map(std::ffi::OsString::from)
            .into_iter()
            .chain([audio.clone().into_os_string()]),
        );
        run_ffmpeg(
            [
                "-v", "error", "-f", "lavfi", "-i", "color=c=red:s=64x64", "-frames:v", "1",
            ]
            .map(std::ffi::OsString::from)
            .into_iter()
            .chain([cover.clone().into_os_string()]),
        );
        let audio_hash = |path: &Path| {
            let out = run_ffmpeg(
                ["-v", "error", "-i"]
                    .map(std::ffi::OsString::from)
                    .into_iter()
                    .chain([path.as_os_str().to_os_string()])
                    .chain(
                        ["-map", "0:a:0", "-c", "copy", "-f", "hash", "-"]
                            .map(std::ffi::OsString::from),
                    ),
            );
            String::from_utf8_lossy(&out.stdout).into_owned()
        };
        let before = audio_hash(&audio);
        let track = crate::music::Track {
            artist: "Artist".into(),
            title: "Title".into(),
            album: "Album X".into(),
            year: Some(2024),
            track_number: Some(3),
            ..Default::default()
        };
        retag_file(&audio, Some(&cover), &track, Duration::from_secs(20)).unwrap();
        assert_eq!(before, audio_hash(&audio), "звук должен копироваться как есть");
        let info = probe_tags(&audio);
        assert!(info.has_cover, "{info:?}");
        assert_eq!(info.album, "Album X");
        assert_eq!(info.year(), Some(2024));
        assert_eq!(info.track_number(), Some(3));
        let _ = std::fs::remove_file(&cover);
        let _ = std::fs::remove_file(&audio);
    }

    #[test]
    fn lossless_detection_uses_codec_before_container() {
        assert!(is_lossless_codec("flac"));
        assert!(is_lossless_codec("alac"));
        // PCM/WAV распознаётся как lossless во всех битностях: скачанный .wav
        // проходит и спектральную проверку, и перекодирование в FLAC.
        assert!(is_lossless_codec("pcm_s16le"));
        assert!(is_lossless_codec("pcm_s24le"));
        assert!(is_lossless_codec("pcm_s32le"));
        assert!(is_lossless_codec("pcm_f32le"));
        assert!(is_lossless_codec("wav"));
        assert!(is_lossless_codec("aiff"));
        assert!(is_lossless_codec("wv"));
        assert!(!is_lossless_codec("mp4a.40.2"));
        assert!(!is_lossless_codec("vorbis"));
        assert!(is_lossless_extension("wav"));
        assert!(info_has_lossless_audio(
            &serde_json::json!({"acodec": "pcm_s16le", "ext": "wav"})
        ));
        assert!(info_has_lossless_audio(
            &serde_json::json!({"acodec": "alac", "ext": "m4a"})
        ));
        assert!(!info_has_lossless_audio(
            &serde_json::json!({"acodec": "aac", "ext": "m4a"})
        ));
        assert!(info_has_lossless_audio(
            &serde_json::json!({"acodec": "none", "ext": "flac"})
        ));
        assert!(!info_has_lossless_audio(&serde_json::json!({"ext": "mp3"})));
    }

    #[test]
    fn id_from_comment() {
        let t = "Input #0, matroska,webm, from 'a.mkv':\n  Metadata:\n    title           : Me at the zoo\n    COMMENT         : [jNQXAC9IVRw] https://www.youtube.com/watch?v=jNQXAC9IVRw\n  Duration: 00:00:19.00, start: 0.000000, bitrate: 300 kb/s\n";
        assert_eq!(parse_probe(t).video_id.as_deref(), Some("jNQXAC9IVRw"));
        assert_eq!(
            parse_probe("    comment         : просто описание [не id]\n").video_id,
            None
        );
        assert_eq!(id_comment("abc", "https://x/abc"), "[abc] https://x/abc");
    }

    // ---------- антифейк: синтетические сигналы ----------

    /// Обратное БПФ через сопряжение (длина — степень двойки).
    fn ifft(re: &mut [f32], im: &mut [f32]) {
        for v in im.iter_mut() {
            *v = -*v;
        }
        crate::fingerprint::fft(re, im);
        let n = re.len() as f32;
        for (r, i) in re.iter_mut().zip(im.iter_mut()) {
            *r /= n;
            *i = -*i / n;
        }
    }

    /// Шум со спектром 1 до `cut_hz` и нулём выше — «кирпичный» срез, как после кодека.
    /// Спектр собирается сразу на всю длину, чтобы сигнал был непрерывным без щелчков.
    fn cut_noise(cut_hz: f64, windows: usize) -> Vec<f32> {
        let rate = 44_100.0;
        let len = windows * 4 * 44_100;
        let n = len.next_power_of_two();
        let mut re = vec![0f32; n];
        let mut im = vec![0f32; n];
        let kcut = ((cut_hz / rate) * n as f64).round() as usize;
        let mut rng = 0x9E37_79B9_7F4A_7C15u64;
        for k in 1..kcut.min(n / 2 - 1) {
            rng = rng
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let ph = ((rng >> 11) as f64 / (1u64 << 53) as f64) * std::f64::consts::TAU;
            re[k] = ph.cos() as f32;
            im[k] = ph.sin() as f32;
            re[n - k] = re[k];
            im[n - k] = -im[k];
        }
        ifft(&mut re, &mut im);
        re.truncate(len);
        re
    }

    /// Окна анализа по 4 с из синтетического сигнала 44100 Гц.
    fn windows_of(x: &[f32]) -> Vec<&[f32]> {
        let w = 4 * 44_100;
        (0..x.len() / w).map(|i| &x[i * w..(i + 1) * w]).collect()
    }

    #[test]
    fn anti_fake_broadband_passes() {
        // Полный спектр до самого найквиста — настоящий lossless.
        let x = cut_noise(21_800.0, 3);
        assert_eq!(
            spectral_verdict(44_100, &windows_of(&x)),
            AfVerdict::Genuine
        );
    }

    #[test]
    fn anti_fake_brickwall_cuts_fail() {
        // 16 кГц — как mp3 128, 19,5 кГц — как mp3 V0/192 или AAC.
        for cut in [16_000.0, 19_500.0] {
            let x = cut_noise(cut, 3);
            assert_eq!(
                spectral_verdict(44_100, &windows_of(&x)),
                AfVerdict::Fake,
                "срез на {cut} Гц"
            );
        }
    }

    #[test]
    fn anti_fake_quiet_ambient_is_inconclusive() {
        // Очень тихий тёмный эмбиент: в полосе 8–15 кГц почти ничего нет — не отвергаем.
        let x: Vec<f32> = cut_noise(6_000.0, 3)
            .into_iter()
            .map(|s| s * 0.02)
            .collect();
        assert_eq!(spectral_verdict(44_100, &windows_of(&x)), AfVerdict::Quiet);
    }

    // ---------- турнир Hi-Res: ранги качества ----------

    #[test]
    fn hires_rank_orders_real_quality() {
        let q = |bits: u32, rate: u32, padded: bool, upsampled: bool| AudioQuality {
            bit_depth: bits,
            sample_rate: rate,
            padded,
            upsampled,
        };
        // Ранг 4: честный 24-bit при >= 88,2 кГц, не апсэмпл.
        assert_eq!(hires_rank(&q(24, 96_000, false, false)), 4);
        assert_eq!(hires_rank(&q(24, 176_400, false, false)), 4);
        // Ранг 3: честный 24-bit при 44,1/48 кГц.
        assert_eq!(hires_rank(&q(24, 48_000, false, false)), 3);
        assert_eq!(hires_rank(&q(24, 44_100, false, false)), 3);
        // Апсэмпл любого заявленного качества не может победить настоящий 16/44.1.
        assert_eq!(hires_rank(&q(24, 96_000, false, true)), 0);
        assert_eq!(hires_rank(&q(16, 44_100, false, true)), 0);
        assert_eq!(hires_rank(&q(16, 44_100, true, true)), 0);
        assert_eq!(hires_rank(&q(24, 96_000, true, true)), 0);
        assert!(hires_rank(&q(16, 44_100, false, false))
            > hires_rank(&q(24, 96_000, false, true)));
        assert!(hires_rank(&q(16, 44_100, false, false))
            > hires_rank(&q(24, 192_000, true, true)));
        // Ранг 2: честный 16-bit при >= 88,2 кГц.
        assert_eq!(hires_rank(&q(16, 88_200, false, false)), 2);
        // Ранг 1: честный 16-bit при 44,1/48 кГц и lossy-кандидат (без разрядности).
        assert_eq!(hires_rank(&q(16, 44_100, false, false)), 1);
        assert_eq!(hires_rank(&q(0, 44_100, false, false)), 1);
    }

    /// Побеждает честный 24/96, а не padded «24-bit» с нулями в младших 8 битах:
    /// тот разжалован до честного 16-bit (ранг 1).
    #[test]
    fn true_24_96_beats_padded_24_48() {
        // NetEase-подделка: заявленные 24 бита, младшие 8 нулевые, 16 реально живут.
        let padded_samples: Vec<i32> = [1i32 << 16, 2 << 16, -3 << 16, 12345 << 16].to_vec();
        let (bits, padded) = effective_bit_depth(&padded_samples, 24);
        assert_eq!((bits, padded), (16, true), "padded 24-bit разжалован до 16");
        let fake = AudioQuality {
            bit_depth: bits,
            sample_rate: 48_000,
            padded,
            upsampled: false,
        };
        let real = AudioQuality {
            bit_depth: 24,
            sample_rate: 96_000,
            padded: false,
            upsampled: false,
        };
        assert_eq!(hires_rank(&fake), 1);
        assert_eq!(hires_rank(&real), 4);
        assert!(hires_rank(&real) > hires_rank(&fake));
        // Текст для журнала турнира.
        assert_eq!(hires_quality_text(&real), crate::i18n::tr("честный 24-bit / 96 кГц", "genuine 24-bit / 96 kHz"));
        assert_eq!(
            hires_quality_text(&fake),
            crate::i18n::tr("padded 24-bit (реально 16 бит) / 48 кГц", "padded 24-bit (actually 16-bit) / 48 kHz")
        );
    }

    #[test]
    fn effective_bit_depth_basics() {
        // Честные 16 бит отдаёт ffmpeg сдвигом <<16 — заявлено 16, разжалования нет.
        assert_eq!(effective_bit_depth(&[1 << 16, 2 << 16], 16), (16, false));
        // Тишина — неопределённость, заявили как есть.
        assert_eq!(effective_bit_depth(&[0, 0, 0], 24), (24, false));
        // 32-бит с нулевыми младшими 8 битами — реальная 24 с padding.
        let s32_as_24: Vec<i32> = [1i32 << 8, 2 << 8, -3 << 8].to_vec();
        assert_eq!(effective_bit_depth(&s32_as_24, 32), (24, true));
        // Честные 24 бита (бит 0..8 живёт) — без флага.
        let real24: Vec<i32> = [1i32 << 8 | 1, 2 << 8 | 2, -3 << 8 | 3].to_vec();
        assert_eq!(effective_bit_depth(&real24, 24), (24, false));
    }
}
