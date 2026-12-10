//! Сравнение двух записей по звуку: тот ли это трек (а не кавер, ремикс или «sped up»).
//!
//! Звук → моно 11 025 Гц → кадры по 2048 отсчётов с шагом 512 → громкость (лог) в 24 полосах 200–4000 Гц.
//! Короткий отрывок (30 с с Deezer) двигается вдоль найденного трека, в каждом месте считается
//! корреляция спектрограмм (у каждой полосы вычтено среднее). Та же запись — 0,8–1,
//! другая песня — около 0–0,3; ускоренная («sped up») и кавер расходятся во времени и тоже дают мало.
//!
//! Эталон выбирает каскад `resolve_reference_frames` (вызывающий — `music_dl`):
//! 1) `Track.preview_url` — отрывок самого сервиса (Spotify `p.scdn.co/mp3-preview`,
//!    Bandcamp `mp3-128`, SoundCloud preview из расширения; мгновенно, без запросов);
//! 2) каталоги Deezer → iTunes (публичные превью по ISRC/поиску, без авторизации);
//! 3) лениво — 30-секундное окно нативного потока исходного сервиса (ВК/Яндекс/
//!    SoundCloud): резолвер шага 3 вызывается только если шаги 1–2 не дали эталона.
//! Рассчитанный эталон кэшируется в `ReferenceCache` на время обработки одного
//! `Track`, поэтому при проверке нескольких кандидатов нативный поток запрашивается
//! ровно один раз; любая ошибка шага 3 — просто `None` (эталона нет), не сбой.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::appinfo::{command, tool};

const RATE: u32 = 11_025;
const FRAME: usize = 2048;
const HOP: usize = 512;
const BANDS: usize = 24;

/// Сходство, начиная с которого считаем, что запись та же.
pub const SAME_MIN: f32 = 0.5;

/// Порог «тот же трек» для вариантов (гость или ремикс/микс/кавер, когда они
/// разрешены настройкой «фиты, ремиксы и каверы»): `SAME_MIN − 0.05`, но не
/// ниже 0.5 — припев у фита совпадает с сольным оригиналом частично.
pub fn variant_same_min() -> f32 {
    (SAME_MIN - 0.05).max(0.5)
}

/// Эталонный отпечаток: спектрограмма короткого окна оригинала.
pub type ReferenceFrames = Vec<[f32; BANDS]>;

/// Минимум кадров эталона, с которым есть смысл сравнивать (как в `best_match`).
pub const MIN_REFERENCE_FRAMES: usize = 100;
/// Сдвиг окна нативного потока: первые секунды часто тишина/интро — берём с 10-й.
pub const REF_SEEK_SECS: u32 = 10;
/// Длина окна нативного потока для эталона, секунды (~300–500 КБ трафика).
pub const REF_WINDOW_SECS: u32 = 30;
/// Сетевой таймаут чтения ffmpeg на удалённом потоке, микросекунды (8 с).
pub const REF_RW_TIMEOUT: &str = "8000000";

/// Звук файла (или ссылки) моно 11 025 Гц, не длиннее `max_secs`.
pub fn decode(src: &Path, max_secs: u32) -> Option<Vec<f32>> {
    decode_cancellable(src, max_secs, None)
}

fn decode_cancellable(src: &Path, max_secs: u32, cancel: Option<&AtomicBool>) -> Option<Vec<f32>> {
    let out = crate::media::command_output(
        &mut command(tool("ffmpeg"))
            .args(["-v", "error", "-nostdin", "-i"])
            .arg(src)
            .args([
                "-t",
                &max_secs.to_string(),
                "-vn",
                "-ac",
                "1",
                "-ar",
                &RATE.to_string(),
                "-f",
                "s16le",
                "-",
            ]),
        Duration::from_secs(600),
        cancel,
    )
    .ok()?;
    if !out.status.success() || out.stdout.len() < FRAME * 4 {
        return None;
    }
    Some(
        out.stdout
            .chunks_exact(2)
            .map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0)
            .collect(),
    )
}

/// Аргументы ffmpeg для чтения окна удалённого потока: `-rw_timeout 8000000`
/// (8 с) перед входом, быстрый `-ss <seek>` перед `-i` (если seek > 0) и
/// `-t <secs>` на выходе — читается только окно, а не весь файл. Чистая функция.
pub fn remote_window_args(url: &str, seek_secs: u32, max_secs: u32) -> Vec<String> {
    let mut args = vec![
        "-v".to_string(),
        "error".to_string(),
        "-nostdin".to_string(),
        "-rw_timeout".to_string(),
        REF_RW_TIMEOUT.to_string(),
    ];
    if seek_secs > 0 {
        args.push("-ss".to_string());
        args.push(seek_secs.to_string());
    }
    args.push("-i".to_string());
    args.push(url.to_string());
    args.extend(
        [
            "-t",
            &max_secs.to_string(),
            "-vn",
            "-ac",
            "1",
            "-ar",
            &RATE.to_string(),
            "-f",
            "s16le",
            "-",
        ]
        .iter()
        .map(|s| s.to_string()),
    );
    args
}

/// Звук удалённого потока (`.mp3`/`.m3u8`): моно 11 025 Гц, только окно
/// `[seek_secs, seek_secs + max_secs)` — весь файл не скачивается.
/// Любой сбой (сеть, кодек, таймаут `-rw_timeout`) — `None`.
pub fn decode_remote_window(url: &str, seek_secs: u32, max_secs: u32) -> Option<Vec<f32>> {
    decode_remote_window_cancellable(url, seek_secs, max_secs, None)
}

fn decode_remote_window_cancellable(
    url: &str,
    seek_secs: u32,
    max_secs: u32,
    cancel: Option<&AtomicBool>,
) -> Option<Vec<f32>> {
    if url.trim().is_empty() {
        return None;
    }
    let out = crate::media::command_output(
        &mut command(tool("ffmpeg")).args(remote_window_args(url, seek_secs, max_secs)),
        Duration::from_secs(45),
        cancel,
    )
    .ok()?;
    if !out.status.success() || out.stdout.len() < FRAME * 4 {
        return None;
    }
    Some(
        out.stdout
            .chunks_exact(2)
            .map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0)
            .collect(),
    )
}

/// Кадры эталона из удалённого потока; короче `MIN_REFERENCE_FRAMES` — не эталон.
pub fn frames_of_remote(url: &str, seek_secs: u32, max_secs: u32) -> Option<ReferenceFrames> {
    let frames = fingerprint(&decode_remote_window(url, seek_secs, max_secs)?);
    (frames.len() >= MIN_REFERENCE_FRAMES).then_some(frames)
}

/// Кадры короткого превью (Spotify/Deezer/iTunes/Bandcamp/SoundCloud): с самого
/// начала отрывка, до 60 с (как раньше `compare` читал образец файлом).
pub fn frames_of_preview_url(url: &str) -> Option<ReferenceFrames> {
    frames_of_preview_url_cancellable(url, &AtomicBool::new(false))
}

/// Cancellable preview decode. Fetch through the app HTTP client so proxy policy
/// (notably for Spotify's p.scdn.co previews) is respected; the body is capped.
pub(crate) fn frames_of_preview_url_cancellable(
    url: &str,
    cancel: &AtomicBool,
) -> Option<ReferenceFrames> {
    const MAX_PREVIEW_BYTES: u64 = 16 * 1024 * 1024;
    if cancel.load(Ordering::SeqCst) || crate::downloader::music_step_cancelled() {
        return None;
    }
    let response = crate::http::get(url)
        .timeout(10)
        .send_limited(MAX_PREVIEW_BYTES)
        .ok()?;
    if !(200..300).contains(&response.status)
        || response.body.is_empty()
        || cancel.load(Ordering::SeqCst)
        || crate::downloader::music_step_cancelled()
    {
        return None;
    }
    static NEXT_PREVIEW: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let path = std::env::temp_dir().join(format!(
        "vgd-preview-{}-{}.mp3",
        std::process::id(),
        NEXT_PREVIEW.fetch_add(1, Ordering::Relaxed)
    ));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .ok()?;
    let write = std::io::Write::write_all(&mut file, &response.body);
    drop(file);
    if write.is_err() {
        let _ = std::fs::remove_file(&path);
        return None;
    }
    let frames = decode_cancellable(&path, 60, Some(cancel))
        .map(|samples| fingerprint(&samples))
        .filter(|f| f.len() >= MIN_REFERENCE_FRAMES);
    let _ = std::fs::remove_file(path);
    frames
}

/// Кадры окна нативного полного потока (`REF_SEEK_SECS` + `REF_WINDOW_SECS`):
/// быстрый seek не у всех потоков выходит — тогда повторяем без сдвига.
pub fn frames_of_native_window(url: &str) -> Option<ReferenceFrames> {
    frames_of_remote(url, REF_SEEK_SECS, REF_WINDOW_SECS)
        .or_else(|| frames_of_remote(url, 0, REF_WINDOW_SECS))
}

/// Cancellable native-stream reference extraction. Each ffmpeg attempt has an
/// absolute deadline; cancellation suppresses the fallback attempt.
pub fn frames_of_native_window_cancellable(
    url: &str,
    cancel: &AtomicBool,
) -> Option<ReferenceFrames> {
    let first = decode_remote_window_cancellable(url, REF_SEEK_SECS, REF_WINDOW_SECS, Some(cancel))
        .map(|samples| fingerprint(&samples))
        .filter(|f| f.len() >= MIN_REFERENCE_FRAMES);
    if first.is_some() || cancel.load(Ordering::SeqCst) || crate::downloader::music_step_cancelled()
    {
        return first;
    }
    decode_remote_window_cancellable(url, 0, REF_WINDOW_SECS, Some(cancel))
        .map(|samples| fingerprint(&samples))
        .filter(|f| f.len() >= MIN_REFERENCE_FRAMES)
}

/// Каскад эталона в строгом порядке: превью самого сервиса → публичные каталоги
/// (Deezer/iTunes) → ленивый нативный поток исходного сервиса. `Option::or_else`
/// ленив: замыкание следующего шага вызывается, только если предыдущий дал `None`
/// (в т.ч. не распаковался в кадры), — нативный резолвер не дёргается, когда
/// сработали превью или каталоги.
pub fn resolve_reference_frames<FPreview, FCatalog, FNative>(
    preview: FPreview,
    catalog: FCatalog,
    native: FNative,
) -> Option<ReferenceFrames>
where
    FPreview: FnOnce() -> Option<ReferenceFrames>,
    FCatalog: FnOnce() -> Option<ReferenceFrames>,
    FNative: FnOnce() -> Option<ReferenceFrames>,
{
    preview().or_else(catalog).or_else(native)
}

/// Кэш эталона на время обработки одного трека: строится один раз (все три шага
/// каскада — внутри замыкания `build`), дальше только переиспользуется при
/// проверке 2–3 кандидатов каскада. `disabled` — сверка выключена настройкой:
/// `build` не вызывается никогда.
#[derive(Clone, Debug, Default)]
pub struct ReferenceCache {
    frames: Option<Option<ReferenceFrames>>,
    /// ярлык источника эталона («эталон Deezer») — для журнала сверки
    source: Option<&'static str>,
}

impl ReferenceCache {
    pub fn new() -> Self {
        Self {
            frames: None,
            source: None,
        }
    }

    /// Эталона нет и строить его не нужно (`music_verify` выключен).
    pub fn disabled() -> Self {
        Self {
            frames: Some(None),
            source: None,
        }
    }

    pub fn is_resolved(&self) -> bool {
        self.frames.is_some()
    }

    pub fn set(&mut self, frames: Option<ReferenceFrames>) {
        self.frames = Some(frames);
        self.source = None;
    }

    /// Запомнить эталон вместе с ярлыком источника («эталон Spotify» /
    /// «эталон Bandcamp» / «эталон Deezer» / «эталон iTunes» / «эталон сервиса»).
    pub fn set_with_source(&mut self, frames: Option<ReferenceFrames>, source: &'static str) {
        self.frames = Some(frames);
        self.source = Some(source);
    }

    /// Ярлык источника эталона, если эталон построен через `set_with_source`.
    pub fn source(&self) -> Option<&'static str> {
        self.source
    }

    pub fn frames(&self) -> Option<&ReferenceFrames> {
        self.frames.as_ref().and_then(|f| f.as_ref())
    }

    /// Эталон из кэша; ещё не построен — построить один раз через `build`.
    pub fn get_or_build(
        &mut self,
        build: impl FnOnce() -> Option<ReferenceFrames>,
    ) -> Option<&ReferenceFrames> {
        if self.frames.is_none() {
            self.frames = Some(build());
        }
        self.frames()
    }

    /// Сходство кандидата с закэшированным эталоном. Эталона нет (или он ещё
    /// не построен) — `None`: сверять нечем, скачивание это не роняет.
    pub fn compare_candidate(&self, candidate: &Path) -> Option<f32> {
        let reference = self.frames()?;
        let b = fingerprint(&decode(candidate, 1800)?);
        best_match(reference, &b)
    }
}

/// Комплексное БПФ на месте (длина — степень двойки).
pub(crate) fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = -2.0 * std::f32::consts::PI / len as f32;
        let (wr, wi) = (ang.cos(), ang.sin());
        for start in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1.0f32, 0.0f32);
            for k in 0..len / 2 {
                let (a, b) = (start + k, start + k + len / 2);
                let tr = re[b] * cr - im[b] * ci;
                let ti = re[b] * ci + im[b] * cr;
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
                let ncr = cr * wr - ci * wi;
                ci = cr * wi + ci * wr;
                cr = ncr;
            }
        }
        len <<= 1;
    }
}

/// Спектрограмма: лог-громкость полос в каждом кадре.
pub fn fingerprint(samples: &[f32]) -> Vec<[f32; BANDS]> {
    if samples.len() < FRAME {
        return Vec::new();
    }
    // Границы полос (в номерах бинов БПФ), логарифмически от 200 до 4000 Гц.
    let edges: Vec<usize> = (0..=BANDS)
        .map(|i| {
            let f = 200.0 * (20f32).powf(i as f32 / BANDS as f32);
            ((f / RATE as f32 * FRAME as f32).round() as usize).min(FRAME / 2)
        })
        .collect();
    let window: Vec<f32> = (0..FRAME)
        .map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / (FRAME - 1) as f32).cos())
        .collect();
    let (mut re, mut im) = (vec![0f32; FRAME], vec![0f32; FRAME]);
    let mut out = Vec::with_capacity(samples.len() / HOP);
    let mut pos = 0;
    while pos + FRAME <= samples.len() {
        for i in 0..FRAME {
            re[i] = samples[pos + i] * window[i];
            im[i] = 0.0;
        }
        fft(&mut re, &mut im);
        let mut e = [0f32; BANDS];
        for b in 0..BANDS {
            let s: f32 = (edges[b]..edges[b + 1].max(edges[b] + 1))
                .map(|k| re[k] * re[k] + im[k] * im[k])
                .sum();
            e[b] = (s + 1e-6).ln();
        }
        out.push(e);
        pos += HOP;
    }
    out
}

/// Лучшее сходство короткой спектрограммы с куском длинной (-1…1, 1 — одинаковые).
pub fn best_match(short: &[[f32; BANDS]], long: &[[f32; BANDS]]) -> Option<f32> {
    // Отрывок может быть чуть длиннее трека (другая версия) — сравниваем то, что влезает.
    let n = short.len().min(long.len());
    if n < 100 {
        return None;
    }
    let short = &short[..n];
    // Отрывок: у каждой полосы вычитаем среднее.
    let mut a = short.to_vec();
    for b in 0..BANDS {
        let m = a.iter().map(|f| f[b]).sum::<f32>() / n as f32;
        a.iter_mut().for_each(|f| f[b] -= m);
    }
    let na = a
        .iter()
        .flat_map(|f| f.iter())
        .map(|x| x * x)
        .sum::<f32>()
        .sqrt();
    if na <= 1e-6 {
        return None;
    }
    // Суммы и суммы квадратов по полосам — чтобы в каждом окне длинной быстро вычесть среднее.
    let mut sum = vec![[0f64; BANDS]; long.len() + 1];
    let mut sq = vec![0f64; long.len() + 1];
    for (i, f) in long.iter().enumerate() {
        let mut row = sum[i];
        let mut q = sq[i];
        for b in 0..BANDS {
            row[b] += f[b] as f64;
            q += (f[b] as f64) * (f[b] as f64);
        }
        sum[i + 1] = row;
        sq[i + 1] = q;
    }
    let mut best = f32::MIN;
    for off in 0..=long.len() - n {
        // Σ a·b: у `a` среднее по полосам уже 0, поэтому среднее `b` вычитать не нужно.
        let mut dot = 0f32;
        for (x, y) in a.iter().zip(&long[off..off + n]) {
            for b in 0..BANDS {
                dot += x[b] * y[b];
            }
        }
        // |b - среднее|² = Σb² - n·Σ(среднее²)
        let mut nb2 = sq[off + n] - sq[off];
        for b in 0..BANDS {
            let s = sum[off + n][b] - sum[off][b];
            nb2 -= s * s / n as f64;
        }
        if nb2 <= 1e-9 {
            continue;
        }
        best = best.max(dot / (na * (nb2.sqrt() as f32)));
    }
    (best > f32::MIN).then_some(best)
}

/// Сходство отрывка-образца с найденным файлом. None — не удалось прочитать звук.
pub fn compare(sample: &Path, candidate: &Path) -> Option<f32> {
    let a = fingerprint(&decode(sample, 60)?);
    let b = fingerprint(&decode(candidate, 1800)?);
    best_match(&a, &b)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// «Музыка»: смена нот каждые 0,25 с, свой набор нот у каждого `seed`.
    fn tune(seed: u64, secs: f32, speed: f32) -> Vec<f32> {
        let n = (secs * RATE as f32) as usize;
        let mut x = seed;
        let notes: Vec<f32> = (0..400)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                220.0 * 2f32.powf((x % 24) as f32 / 12.0)
            })
            .collect();
        (0..n)
            .map(|i| {
                let t = i as f32 / RATE as f32 * speed;
                let f = notes[(t / 0.25) as usize % notes.len()];
                (2.0 * std::f32::consts::PI * f * t).sin() * 0.3
                    + (2.0 * std::f32::consts::PI * f * 1.5 * t).sin() * 0.15
            })
            .collect()
    }

    #[test]
    fn same_and_different() {
        let track = tune(7, 90.0, 1.0);
        // Отрывок с 31,3 с (не по сетке кадров) с шумом — та же запись.
        let start = (31.3 * RATE as f32) as usize;
        let mut noise = 1u64;
        let clip: Vec<f32> = track[start..start + 30 * RATE as usize]
            .iter()
            .map(|s| {
                noise = noise.wrapping_mul(6364136223846793005).wrapping_add(1);
                s + ((noise >> 33) as f32 / (1u64 << 31) as f32 - 0.5) * 0.02
            })
            .collect();
        let same = best_match(&fingerprint(&clip), &fingerprint(&track)).unwrap();
        assert!(same > 0.8, "та же запись: {same}");
        let other = best_match(&fingerprint(&clip), &fingerprint(&tune(99, 90.0, 1.0))).unwrap();
        assert!(other < SAME_MIN, "другая запись: {other}");
        // «sped up» — та же музыка в 1,25 раза быстрее.
        let fast = best_match(&fingerprint(&clip), &fingerprint(&tune(7, 90.0, 1.25))).unwrap();
        assert!(fast < SAME_MIN, "ускоренная: {fast}");
    }

    fn dummy_frames(fill: f32) -> ReferenceFrames {
        vec![[fill; BANDS]; 120]
    }

    /// Порядок каскада эталона: превью сервиса → каталоги Deezer/iTunes →
    /// ленивый нативный поток. Каждый следующий шаг — только если предыдущий
    /// `None`; нативный резолвер не вызывается при сработавшем превью/каталоге.
    #[test]
    fn reference_cascade_is_lazy_and_ordered() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;

        // 1) Сработало превью самого трека — каталоги и нативный поток спят.
        let (cat, nat) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let (cat2, nat2) = (Arc::clone(&cat), Arc::clone(&nat));
        let got = resolve_reference_frames(
            || Some(dummy_frames(1.0)),
            move || {
                cat2.fetch_add(1, Ordering::SeqCst);
                Some(dummy_frames(2.0))
            },
            move || {
                nat2.fetch_add(1, Ordering::SeqCst);
                Some(dummy_frames(3.0))
            },
        )
        .unwrap();
        assert_eq!(got[0][0], 1.0);
        assert_eq!(
            cat.load(Ordering::SeqCst),
            0,
            "каталоги при превью не нужны"
        );
        assert_eq!(
            nat.load(Ordering::SeqCst),
            0,
            "нативный поток при превью не нужен"
        );

        // 2) Превью нет, каталог нашёлся — нативный поток всё ещё спит.
        let (cat, nat) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let (cat2, nat2) = (Arc::clone(&cat), Arc::clone(&nat));
        let got = resolve_reference_frames(
            || None,
            move || {
                cat2.fetch_add(1, Ordering::SeqCst);
                Some(dummy_frames(2.0))
            },
            move || {
                nat2.fetch_add(1, Ordering::SeqCst);
                Some(dummy_frames(3.0))
            },
        )
        .unwrap();
        assert_eq!(got[0][0], 2.0);
        assert_eq!(cat.load(Ordering::SeqCst), 1);
        assert_eq!(
            nat.load(Ordering::SeqCst),
            0,
            "нативный поток при каталоге не нужен"
        );

        // 3) Ни превью, ни каталогов — нативный ровно один раз.
        let nat = Arc::new(AtomicUsize::new(0));
        let nat2 = Arc::clone(&nat);
        let got = resolve_reference_frames(
            || None,
            || None,
            move || {
                nat2.fetch_add(1, Ordering::SeqCst);
                Some(dummy_frames(3.0))
            },
        )
        .unwrap();
        assert_eq!(got[0][0], 3.0);
        assert_eq!(nat.load(Ordering::SeqCst), 1);
    }

    /// Эталон строится один раз на трек: повторные кандидаты берут кэш, нативный
    /// резолвер внутри `build` не вызывается второй раз (в т.ч. при `None`).
    #[test]
    fn reference_cache_builds_once() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;

        let builds = Arc::new(AtomicUsize::new(0));
        let mut cache = ReferenceCache::new();
        for _ in 0..3 {
            let builds = Arc::clone(&builds);
            let frames = cache.get_or_build(move || {
                builds.fetch_add(1, Ordering::SeqCst);
                // Каскад без превью и каталогов доходит до нативного шага.
                resolve_reference_frames(|| None, || None, || Some(dummy_frames(3.0)))
            });
            assert_eq!(frames.map(|f| f[0][0]), Some(3.0));
        }
        assert_eq!(builds.load(Ordering::SeqCst), 1);

        // Неудачный эталон тоже кэшируется: второй кандидат не передёргивает сеть.
        let builds = Arc::new(AtomicUsize::new(0));
        let mut cache = ReferenceCache::new();
        for _ in 0..2 {
            let builds = Arc::clone(&builds);
            assert!(cache
                .get_or_build(move || {
                    builds.fetch_add(1, Ordering::SeqCst);
                    None
                })
                .is_none());
        }
        assert_eq!(builds.load(Ordering::SeqCst), 1);
        assert!(cache.is_resolved());
        assert!(cache.frames().is_none());

        // Выключенная сверка: `build` не вызывается никогда.
        let mut off = ReferenceCache::disabled();
        assert!(off
            .get_or_build(|| panic!("выключенная сверка не строится"))
            .is_none());
    }

    /// Окно нативного потока: `-rw_timeout 8000000` и `-ss 10 -t 30` строго до
    /// выхода, без seek — без `-ss`.
    #[test]
    fn remote_window_args_limit_read() {
        let args = remote_window_args(
            "https://example.invalid/a.m3u8",
            REF_SEEK_SECS,
            REF_WINDOW_SECS,
        );
        let pos = |a: &str| args.iter().position(|x| x == a).unwrap();
        assert_eq!(args[pos("-rw_timeout") + 1], REF_RW_TIMEOUT);
        assert!(
            pos("-rw_timeout") < pos("-i"),
            "таймаут — опция входа: {args:?}"
        );
        assert!(pos("-ss") < pos("-i"), "быстрый seek — до входа: {args:?}");
        assert_eq!(args[pos("-ss") + 1], "10");
        assert!(pos("-t") > pos("-i"), "-t — опция выхода: {args:?}");
        assert_eq!(args[pos("-t") + 1], "30");

        let no_seek = remote_window_args("https://example.invalid/p.mp3", 0, 60);
        assert!(!no_seek.iter().any(|a| a == "-ss"), "{no_seek:?}");
    }
}
