//! ffmpeg: сведения о файле (без ffprobe — экономит 100 МБ в установщике) и запуск с прогрессом.

use serde_json::Value;
use std::path::Path;

use crate::appinfo::{command, tool};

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
    let out = command(tool("ffmpeg"))
        .args(["-hide_banner", "-nostdin", "-i"])
        .arg(path)
        .output();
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
    let true24 = q.bit_depth >= 24;
    let hires_rate = q.sample_rate >= 88_200;
    match (true24, hires_rate && !q.upsampled) {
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
        crate::i18n::tr("padded 24-bit (реально 16 бит)", "padded 24-bit (actually 16-bit)").to_string()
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
    let out = command(tool("ffmpeg"))
        .args([
            "-v",
            "error",
            "-nostdin",
            "-ss",
            &format!("{start:.3}"),
            "-i",
        ])
        .arg(path)
        .args(["-t", "10", "-vn", "-f", "s32le", "-"])
        .output()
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
    let out = command(tool("ffmpeg"))
        .args([
            "-v",
            "error",
            "-nostdin",
            "-ss",
            &format!("{start:.3}"),
            "-i",
        ])
        .arg(path)
        .args(["-t", "10", "-vn", "-ac", "1", "-f", "f32le", "-"])
        .output()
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
    if rate == 0 || dur < 1.0 {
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
    for start in starts {
        if let Some(x) = decode_window(ffmpeg_path, audio_path, start, win) {
            if x.len() >= AF_FRAME * 2 {
                windows.push(x);
            }
        }
    }
    if windows.is_empty() {
        return Err(crate::i18n::tr(
            "ffmpeg не прочитал звук файла",
            "ffmpeg couldn't read the audio",
        )
        .into());
    }
    let refs: Vec<&[f32]> = windows.iter().map(Vec::as_slice).collect();
    Ok(spectral_verdict(rate, &refs) != AfVerdict::Fake)
}

/// Частота дискретизации аудио (Гц; 0 — не удалось) и длительность (с) по выводу `ffmpeg -i`.
fn ffmpeg_audio_info(ffmpeg: &Path, audio: &Path) -> (u32, f64) {
    let text = crate::appinfo::command(ffmpeg)
        .args(["-hide_banner", "-nostdin", "-i"])
        .arg(audio)
        .output()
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
    let out = crate::appinfo::command(ffmpeg)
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
        ])
        .output()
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
        // Апсэмпл 24/96 — только ранг 3 (частота настоящая не была).
        assert_eq!(hires_rank(&q(24, 96_000, false, true)), 3);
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
        assert_eq!(hires_quality_text(&real), "честный 24-bit / 96 кГц");
        assert_eq!(
            hires_quality_text(&fake),
            "padded 24-bit (реально 16 бит) / 48 кГц"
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
