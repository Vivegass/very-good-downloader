//! Консольная версия: vgd <ссылка> [<ссылка> ...] [параметры].
//! Без параметров берутся настройки из окна программы.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Arc, Mutex};

use vgd::appinfo::{APP_NAME, APP_VERSION};
use vgd::downloader::{plan_existing, update_ytdlp, DlError, Downloader, Progress};
use vgd::settings::{Settings, BROWSERS, EDIT_FORMATS};
use vgd::sort::apply_plan;
use vgd::i18n::tr;
use vgd::tr_format;

fn help(s: &Settings) -> String {
    format!(
        "{APP_NAME} {APP_VERSION}: скачивание с YouTube.

Использование: vgd [параметры] <ссылка> [<ссылка> ...]

Ссылки: YouTube и другие сайты (через yt-dlp), либо magnet-ссылка BitTorrent
        (magnet:?xt=… — скачаются FLAC-файлы раздачи в папку «Музыка»).

  -o, --out <папка>        папка (сейчас: {out})
  -e, --edit <формат>      копия для монтажа: none / h264 / prores (сейчас: {edit})
      --edit-only          сохранить сразу в формате -e, без оригинала MKV
      --preset <название>  пресет настроек из окна программы (остальные ключи — поверх него)
  -r, --max-height <N>     макс. разрешение по меньшей стороне: 1080, 720… (0 — без ограничения)
  -f, --max-fps <N>        макс. fps (0 — без ограничения); если формата нет — пересчёт ffmpeg
  -c, --cookies <браузер>  куки для 18+/закрытых: {browsers}, none или путь к cookies.txt
      --sub-langs <языки>  языки субтитров, например ru,en
      --no-playlist        из ссылки с плейлистом брать только само видео
      --no-subs            не качать субтитры
      --no-thumb           не сохранять обложку
      --no-sort            не раскладывать по папкам Тема/Канал
      --sort-existing      разложить по папкам уже скачанные файлы в папке -o и выйти
  -y, --yes                не спрашивать подтверждения
  -U, --update             обновить yt-dlp
      --limit <N>          из плейлиста брать только первые N треков/видео
      --section <с-до>     только фрагмент, например 1:30-2:45 (или 90-165)
      --audio              только звук
      --split-tracks       микс/альбом одним видео → отдельные треки по главам или таймкодам
      --sponsorblock       вырезать спонсорские вставки
      --chapters           разбить видео по главам на отдельные файлы

  vgd bench <ссылка>       глубокий бенчмарк источников: каждый трек через каждый источник
                            --out <папка>          папка артефактов (по умолчанию ./bench_out)
                            --limit <N>            только первые N треков (например 100)
                            --sources <a,b,…>      источники из {sources} (по умолчанию все активные)
                            --format <flac|as-is>  режим запроса (по умолчанию flac)
                            --keep-files           не удалять скачанные аудиофайлы после замеров
                            --resume               дописывать bench_raw.jsonl, пропуская готовое (по умолчанию вкл)
                            --no-resume            начать бенчмарк заново
  vgd yandex               войти в Яндекс Музыку (кодом) — звук прямо с Яндекса и поиск там
  vgd spotify              поставить кнопки «скачать» в приложение Spotify (Spicetify; совместимо со SpotX)
  vgd sync                 проверить подписки (из окна программы) и скачать новые видео —
                           удобно для Планировщика заданий Windows
  vgd retag <файл|папка> [--dry-run] [--force]
                           дописать недостающие обложку, альбом, год и номер
                           трека без перекодирования звука (flac/mp3/m4a/opus)
      --dry-run            только показать, что было бы обновлено
      --force              перезаписать и уже существующие теги/обложку
      --music-format <ф>   музыка: best (как есть) / mp3 / m4a / flac
      --source-priority <список>  строгий порядок через запятую: vk,yandex,ytmusic,soundcloud,audius,youtube,soulseek,trackers
      --no-custom-source-priority  использовать обычный автоматический порядок источников
      --no-substitutes     не искать замену трекам, недоступным на самом сервисе (VK, SoundCloud…)
      --no-verify          не сверять найденную замену по звуку с отрывком оригинала (Deezer)
      --watch [папка]      показывать прогресс фоновой загрузки (по download_log.txt)
  -h, --help               эта справка
",
        out = s.out_dir,
        edit = s.edit,
        browsers = BROWSERS[1..BROWSERS.len() - 1].join(", "),
        sources = vgd::accounts::SOURCES
            .iter()
            .map(|(k, _)| *k)
            .collect::<Vec<_>>()
            .join(",")
    )
}

struct Args {
    urls: Vec<String>,
    out: Option<String>,
    edit: Option<String>,
    max_height: Option<u32>,
    max_fps: Option<u32>,
    cookies: Option<String>,
    sub_langs: Option<String>,
    no_playlist: bool,
    no_subs: bool,
    edit_only: bool,
    no_verify: bool,
    split_tracks: bool,
    preset: Option<String>,
    no_substitutes: bool,
    no_thumb: bool,
    no_sort: bool,
    sort_existing: bool,
    yes: bool,
    update: bool,
    watch: Option<Option<String>>,
    limit: Option<usize>,
    music_format: Option<String>,
    source_priority: Option<String>,
    no_custom_source_priority: bool,
    section: Option<String>,
    audio: bool,
    sponsorblock: bool,
    chapters: bool,
    sync: bool,
    spotify: bool,
    yandex: bool,
    retag: bool,
    dry_run: bool,
    force: bool,
    help: bool,
    bench: bool,
    bench_sources: Option<String>,
    bench_format: Option<String>,
    bench_keep_files: bool,
    bench_resume: bool,
}

fn parse() -> Result<Args, lexopt::Error> {
    use lexopt::prelude::*;
    let mut a = Args {
        urls: vec![],
        out: None,
        edit: None,
        max_height: None,
        max_fps: None,
        cookies: None,
        sub_langs: None,
        no_playlist: false,
        no_subs: false,
        edit_only: false,
        no_verify: false,
        split_tracks: false,
        preset: None,
        no_substitutes: false,
        no_thumb: false,
        no_sort: false,
        sort_existing: false,
        yes: false,
        update: false,
        watch: None,
        help: false,
        limit: None,
        music_format: None,
        source_priority: None,
        no_custom_source_priority: false,
        section: None,
        audio: false,
        sponsorblock: false,
        chapters: false,
        sync: false,
        spotify: false,
        yandex: false,
        retag: false,
        dry_run: false,
        force: false,
        bench: false,
        bench_sources: None,
        bench_format: None,
        bench_keep_files: false,
        bench_resume: true,
    };
    let mut p = lexopt::Parser::from_env();
    while let Some(arg) = p.next()? {
        match arg {
            Short('o') | Long("out") => a.out = Some(p.value()?.string()?),
            Short('e') | Long("edit") => {
                let v = p.value()?.string()?;
                if !EDIT_FORMATS.iter().any(|(k, _)| *k == v) {
                    return Err(
                        tr_format!("--edit: ожидается none, h264 или prores, а не «{v}»", "--edit: expected none, h264 or prores, not «{v}»").into(),
                    );
                }
                a.edit = Some(v);
            }
            Short('r') | Long("max-height") => a.max_height = Some(p.value()?.parse()?),
            Short('f') | Long("max-fps") => a.max_fps = Some(p.value()?.parse()?),
            Short('c') | Long("cookies") => a.cookies = Some(p.value()?.string()?),
            Long("sub-langs") => a.sub_langs = Some(p.value()?.string()?),
            Long("no-playlist") => a.no_playlist = true,
            Long("no-subs") => a.no_subs = true,
            Long("edit-only") => a.edit_only = true,
            Long("split-tracks") => a.split_tracks = true,
            Long("no-verify") => a.no_verify = true,
            Long("preset") => a.preset = Some(p.value()?.string()?),
            Long("no-substitutes") => a.no_substitutes = true,
            Long("no-thumb") => a.no_thumb = true,
            Long("no-sort") => a.no_sort = true,
            Long("sort-existing") => a.sort_existing = true,
            Short('y') | Long("yes") => a.yes = true,
            Short('U') | Long("update") => a.update = true,
            Long("watch") => a.watch = Some(p.optional_value().map(|v| v.string()).transpose()?),
            Short('h') | Long("help") => a.help = true,
            Long("limit") => a.limit = Some(p.value()?.parse()?),
            Long("section") => a.section = Some(p.value()?.string()?),
            Long("audio") => a.audio = true,
            Long("sponsorblock") => a.sponsorblock = true,
            Long("chapters") => a.chapters = true,
            Long("music-format") => a.music_format = Some(p.value()?.string()?),
            Long("sources") => a.bench_sources = Some(p.value()?.string()?),
            Long("format") => a.bench_format = Some(p.value()?.string()?),
            Long("keep-files") => a.bench_keep_files = true,
            Long("resume") => a.bench_resume = true,
            Long("no-resume") => a.bench_resume = false,
            Long("source-priority") => a.source_priority = Some(p.value()?.string()?),
            Long("no-custom-source-priority") => a.no_custom_source_priority = true,
            Long("dry-run") => a.dry_run = true,
            Long("force") => a.force = true,
            Value(v) if v == "sync" && a.urls.is_empty() => a.sync = true,
            Value(v) if v == "spotify" && a.urls.is_empty() => a.spotify = true,
            Value(v) if v == "yandex" && a.urls.is_empty() => a.yandex = true,
            Value(v) if v == "retag" && a.urls.is_empty() => a.retag = true,
            Value(v) if v == "bench" && a.urls.is_empty() => a.bench = true,
            Value(v) => {
                let v = v.string()?;
                // «--watch G:\папка» без «=»: следующий аргумент — папка, а не ссылка.
                if matches!(a.watch, Some(None)) && !v.contains("://") {
                    a.watch = Some(Some(v));
                } else {
                    a.urls.push(v);
                }
            }
            _ => return Err(arg.unexpected()),
        }
    }
    Ok(a)
}

fn main() -> ExitCode {
    vgd::vk_web::install();
    vgd::khinsider_web::install();
    let mut s = Settings::load();
    vgd::i18n::set(s.language);
    let a = match parse() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("vgd: {e}\nСправка: vgd --help");
            return ExitCode::from(2);
        }
    };
    if a.yandex {
        return match vgd::yandex_acc::login(&|code, url, _expires| {
            println!(
                "{}",
                vgd::i18n::trf(
                    "Откройте {url} и введите код: {code}",
                    "open {url} and enter code: {code}",
                    &[("url", url), ("code", code)],
                )
            );
            vgd::appinfo::open_url(url);
        }) {
            Ok(()) => {
                let mut s2 = s.clone();
                s2.yandex_acc = true;
                if let Err(e) = s2.save() {
                    eprintln!("settings.json: {e}");
                    return ExitCode::FAILURE;
                }
                println!(
                    "{}",
                    tr("Вход в Яндекс Музыку выполнен.", "signed in to yandex music.")
                );
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("vgd: {e}");
                ExitCode::FAILURE
            }
        };
    }
    if a.spotify {
        let mut s2 = s.clone();
        return match vgd::spotify_app::install(true, &|m| println!("{m}")) {
            Ok(()) => {
                s2.spotify_app = true;
                if let Err(e) = s2.save() {
                    eprintln!("settings.json: {e}");
                    return ExitCode::FAILURE;
                }
                if let Ok(gui) =
                    std::env::current_exe().map(|e| e.with_file_name("Very Good Downloader.exe"))
                {
                    if gui.exists() {
                        vgd::spotify_app::set_autorepair(true, &gui);
                    }
                }
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("vgd: {e}");
                ExitCode::FAILURE
            }
        };
    }
    if a.sync {
        return sync(&mut s);
    }
    if let Some(name) = &a.preset {
        match s.presets.iter().find(|p| p.name.eq_ignore_ascii_case(name)) {
            Some(p) => s = s.with_values(&p.values),
            None => {
                let names: Vec<&str> = s.presets.iter().map(|p| p.name.as_str()).collect();
                eprintln!(
                    "vgd: нет пресета «{name}». Есть: {}",
                    if names.is_empty() {
                        "—".into()
                    } else {
                        names.join(", ")
                    }
                );
                return ExitCode::from(2);
            }
        }
    }
    if a.help {
        print!("{}", help(&s));
        return ExitCode::SUCCESS;
    }
    if a.retag {
        return retag_run(&a);
    }
    if a.dry_run || a.force {
        eprintln!(
            "{}",
            tr(
                "vgd: --dry-run/--force работают только с подкомандой retag",
                "vgd: --dry-run/--force are only valid with the retag subcommand"
            )
        );
        return ExitCode::from(2);
    }
    if a.bench {
        return bench_run(&s, &a);
    }
    if a.bench_sources.is_some() || a.bench_format.is_some() || a.bench_keep_files {
        eprintln!(
            "{}",
            tr(
                "vgd: --sources/--format/--keep-files работают только с подкомандой bench",
                "vgd: --sources/--format/--keep-files are only valid with the bench subcommand"
            )
        );
        return ExitCode::from(2);
    }
    if let Some(dir) = &a.watch {
        let root = PathBuf::from(dir.clone().or(a.out.clone()).unwrap_or(s.out_dir.clone()));
        vgd::watch::watch(&root);
    }
    if a.update {
        if let Err(e) = update_ytdlp(&|m| println!("{m}")) {
            eprintln!("{}: {e}", tr("Не удалось обновить yt-dlp", "couldn't update yt-dlp"));
            return ExitCode::FAILURE;
        }
        if a.urls.is_empty() {
            return ExitCode::SUCCESS;
        }
    }
    if let Some(o) = a.out {
        s.out_dir = o;
    }
    if a.sort_existing {
        return sort_existing(&s.out_dir, a.yes, a.cookies.as_deref());
    }
    if a.urls.is_empty() {
        print!("{}", help(&s));
        return ExitCode::from(1);
    }

    if let Some(e) = a.edit {
        s.edit = e;
    }
    if let Some(f) = a.music_format {
        s.music_format = f;
    }
    if a.no_custom_source_priority {
        s.custom_source_priority = false;
    }
    if let Some(list) = a.source_priority {
        let mut order = Vec::new();
        for key in list.split(',').map(str::trim).filter(|k| !k.is_empty()) {
            if !vgd::accounts::SOURCES.iter().any(|(k, _)| *k == key) {
                eprintln!(
                    "{}",
                    vgd::i18n::trf(
                        "vgd: неизвестный источник «{key}»",
                        "vgd: unknown source «{key}»",
                        &[("key", key)],
                    )
                );
                return ExitCode::from(2);
            }
            if !order.iter().any(|k| k == key) {
                order.push(key.to_string());
            }
        }
        if order.is_empty() {
            eprintln!(
                "{}",
                tr(
                    "vgd: --source-priority: список источников пуст",
                    "vgd: --source-priority: empty source list"
                )
            );
            return ExitCode::from(2);
        }
        s.music_order = order;
        s.custom_source_priority = true;
    }
    if let Some(l) = a.sub_langs {
        s.sub_langs = l;
    }
    if let Some(h) = a.max_height {
        s.max_height = h;
    }
    if let Some(f) = a.max_fps {
        s.max_fps = f;
    }
    s.sort = s.sort && !a.no_sort;
    s.sponsorblock |= a.sponsorblock;
    s.split_chapters |= a.chapters;
    s.edit_replace |= a.edit_only;
    s.music_no_replace |= a.no_substitutes;
    s.music_verify &= !a.no_verify;
    s.playlist = s.playlist && !a.no_playlist;
    s.subs = s.subs && !a.no_subs;
    s.thumbnail = s.thumbnail && !a.no_thumb;
    if let Some(c) = a.cookies {
        if BROWSERS.contains(&c.as_str()) {
            s.cookies = c;
        } else {
            s.cookies = "file".into();
            s.cookies_file = c;
        }
    }

    let last = Arc::new(Mutex::new(String::new()));
    let show = {
        let last = last.clone();
        Arc::new(move |p: &Progress| {
            let msg: String = p.message.chars().take(60).collect();
            let item = if p.item.is_empty() {
                String::new()
            } else {
                format!("{} ", p.item)
            };
            let line = format!(
                "\r{item}{msg:<60} {:5.1}%  {:>12}  {:>8}",
                p.percent, p.speed, p.eta
            );
            let mut l = last.lock().unwrap();
            if *l != line {
                let mut out = std::io::stdout().lock();
                let _ = out.write_all(line.as_bytes());
                let _ = out.flush();
                *l = line;
            }
        })
    };
    let log = Arc::new(|m: String| {
        let mut out = std::io::stdout().lock();
        let _ = writeln!(out, "\r{}\r{m}", " ".repeat(100));
        let _ = out.flush();
    });

    // Ctrl+C: дочерние yt-dlp/ffmpeg получают его сами; мы просто выходим с кодом 130.
    let mut failed = 0;
    for url in &a.urls {
        println!("\n▶ {url}");
        let mut dl = Downloader::new(s.clone(), show.clone(), log.clone());
        dl.set_subscription_run(false);
        dl.limit = a.limit;
        if let Some(sec) = &a.section {
            let (f, t) = sec.split_once('-').unwrap_or((sec.as_str(), ""));
            dl.opts.from = f.trim().to_string();
            dl.opts.to = t.trim().to_string();
        }
        dl.opts.audio_only = a.audio;
        dl.opts.split_tracks = a.split_tracks;
        match dl.run(url) {
            Ok(files) => {
                println!();
                for f in files {
                    println!("  ✔ {f}");
                }
            }
            Err(DlError::Cancelled(m)) => {
                println!(
                    "\n{}",
                    if m.is_empty() {
                        tr("Отменено.", "canceled.").to_string()
                    } else {
                        m
                    }
                );
                return ExitCode::from(130);
            }
            Err(e @ (DlError::Deferred { .. } | DlError::ReviewRequired)) => {
                println!("\n{e}");
                return ExitCode::from(75);
            }
            Err(DlError::Failed(m)) => {
                failed += 1;
                println!("\n  ✖ {m}");
            }
        }
    }
    if failed > 0 {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// Глубокий бенчмарк источников (`vgd bench <ссылка|vgdlist> [опции]`).
/// WebView2-агенты vk_web/khinsider_web регистрируются в начале `main` — тем же
/// путём, что и основной режим скачивания, поэтому здесь повторно не нужны.
fn bench_run(s: &Settings, a: &Args) -> ExitCode {
    let Some(url) = a.urls.first() else {
        eprintln!(
            "{}",
            tr(
                "vgd bench: нужна ссылка на плейлист или vgdlist:путь",
                "vgd bench: enter a playlist link or vgdlist:path"
            )
        );
        return ExitCode::from(2);
    };
    if a.urls.len() > 1 {
        eprintln!(
            "{}",
            vgd::i18n::trf(
                "vgd bench: беру только первую ссылку — «{url}»",
                "vgd bench: using only the first link — «{url}»",
                &[("url", url)],
            )
        );
    }
    let sources = match &a.bench_sources {
        Some(csv) => match vgd::bench::parse_sources(csv) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("vgd bench: {e}");
                return ExitCode::from(2);
            }
        },
        None => Vec::new(),
    };
    let format = match &a.bench_format {
        Some(f) => match vgd::bench::BenchFormat::parse(f) {
            Ok(f) => f,
            Err(e) => {
                eprintln!("vgd bench: {e}");
                return ExitCode::from(2);
            }
        },
        None => vgd::bench::BenchFormat::Flac,
    };
    let log = |m: String| println!("{m}");
    let out_dir = PathBuf::from(a.out.clone().unwrap_or_else(|| "./bench_out".into()));
    // До разрешения плейлиста: --no-resume не должен писать поверх старого каталога.
    if let Err(e) = vgd::bench::check_bench_output(&out_dir, a.bench_resume) {
        eprintln!("vgd bench: {e}");
        return ExitCode::from(2);
    }
    let list = match vgd::music::resolve(url, s, &log) {
        Some(Ok(l)) => l,
        Some(Err(e)) => {
            eprintln!("vgd bench: {e}");
            return ExitCode::FAILURE;
        }
        None => {
            eprintln!(
                "vgd bench: ссылка не разворачивается в список треков этим путём \
                 (SoundCloud/YouTube Music плейлисты сюда не подходят) — дайте \
                 Spotify/Deezer/Apple/Яндекс или vgdlist:файл"
            );
            return ExitCode::from(2);
        }
    };
    if list.tracks.is_empty() {
        eprintln!("vgd bench: в ссылке нет треков");
        return ExitCode::FAILURE;
    }
    let opts = vgd::bench::BenchOptions {
        out_dir: out_dir.clone(),
        limit: a.limit,
        sources,
        format,
        keep_files: a.bench_keep_files,
        resume: a.bench_resume,
        label: url.clone(),
    };
    println!(
        "▶ bench: {} треков, режим {}, источники: {}",
        list.tracks.len(),
        format.label(),
        if opts.sources.is_empty() {
            "все активные".to_string()
        } else {
            opts.sources.join(",")
        }
    );
    match vgd::bench::run_bench(s, &list.tracks, &opts, &log) {
        Ok(_) => {
            println!(
                "\n✔ Готово: {}",
                out_dir.join("bench_summary.md").display()
            );
            println!("  Сырые данные: {}", out_dir.join("bench_raw.jsonl").display());
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("vgd bench: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Проверка подписок без окна (для Планировщика заданий Windows).
fn sync(s: &mut Settings) -> ExitCode {
    if s.subscriptions.is_empty() {
        println!("Подписок нет — добавьте их в окне программы, вкладка «подписки».");
        return ExitCode::SUCCESS;
    }
    let log = Arc::new(|m: String| println!("{m}"));
    let show = Arc::new(|_: &Progress| {});
    let mut failed = 0;
    let subs = s.subscriptions.clone();
    for (i, sub) in subs.iter().enumerate() {
        println!(
            "\n▶ {}",
            if sub.name.is_empty() {
                &sub.url
            } else {
                &sub.name
            }
        );
        let mut dl = Downloader::new(s.clone(), show.clone(), log.clone());
        dl.set_subscription_run(true);
        dl.opts.audio_only = sub.audio_only;
        dl.opts.max_age_days = sub.max_age_days;
        dl.opts.seed_only = !sub.seeded;
        match dl.run(&sub.url) {
            Ok(_) => {
                s.subscriptions[i].seeded = true;
                s.subscriptions[i].last_check = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
            }
            Err(e) => {
                failed += 1;
                println!("  ✖ {e}");
            }
        }
    }
    if let Err(e) = s.save() {
        eprintln!("settings.json: {e}");
        return ExitCode::FAILURE;
    }
    if failed > 0 {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// `vgd retag <файл|папка> [--dry-run] [--force]`: дописать недостающие обложку,
/// альбом, год и номер трека без перекодирования звука. `Settings::load` в `main`
/// уже включил доменную политику прокси (`ProxyMode::AutoSelective`).
fn retag_run(a: &Args) -> ExitCode {
    let Some(root) = a.urls.first() else {
        eprintln!(
            "{}",
            tr(
                "vgd retag: укажите файл или папку",
                "vgd retag: pass a file or directory"
            )
        );
        return ExitCode::from(2);
    };
    // Keep the parsed path verbatim (in particular, don't canonicalize a
    // relative path before passing it through to the shared implementation).
    vgd::media::retag_batch(Path::new(root), a.dry_run, a.force, |line| {
        println!("{line}");
    });
    ExitCode::SUCCESS
}

fn sort_existing(root: &str, yes: bool, _cookies: Option<&str>) -> ExitCode {
    let root_p = PathBuf::from(root);
    let plan = match plan_existing(&root_p, &|m| println!("{m}"), None) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    for (src, dst) in &plan {
        let rel = dst
            .parent()
            .and_then(|p| p.strip_prefix(&root_p).ok())
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        println!(
            "  {}  ->  {rel}",
            src.file_name().unwrap_or_default().to_string_lossy()
        );
    }
    if plan.is_empty() {
        println!("В корне папки нет неразложенных видео, скачанных программой.");
        return ExitCode::SUCCESS;
    }
    let go = yes || {
        print!("Переместить {} файл(ов)? [y/N] ", plan.len());
        let _ = std::io::stdout().flush();
        let mut ans = String::new();
        let _ = std::io::stdin().read_line(&mut ans);
        let a = ans.trim().to_lowercase();
        a.starts_with('y') || a.starts_with('д')
    };
    if go {
        apply_plan(&plan, &|m| println!("{m}"));
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    #[test]
    fn retag_filename_fallback_keeps_hyphens_in_title() {
        let (n, artist, title) =
            vgd::media::parse_filename_meta("248 - Kikuo - 愛して 愛して 愛して.flac");
        assert_eq!(n, Some(248));
        assert_eq!(artist, "Kikuo");
        assert_eq!(title, "愛して 愛して 愛して");

        let (n, artist, title) = vgd::media::parse_filename_meta("Artist - Title - Remix");
        assert_eq!(n, None);
        assert_eq!(artist, "Artist");
        assert_eq!(title, "Title - Remix");
    }

}
