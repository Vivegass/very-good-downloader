# Very Good Downloader — архитектура

Корень ниже — `YouTubeDownloader/`. Версия общая: `rust/Cargo.toml [workspace.package]` (сейчас `1.15.0`). Ядро Rust общее для Windows/Android; загрузку выполняют внешние `yt-dlp` + `ffmpeg` (`deno` на Windows, QuickJS на Android), а не сам Rust.

## 1. Репозиторий и Cargo workspace

- `rust/Cargo.toml` — workspace `core`, `desktop`, `android`, `uniffi-bindgen`; default-members только `core` + `desktop`; release: LTO, `opt-level="s"`, `panic="abort"`; профиль `android`: `panic="unwind"`.
- `rust/core/` — crate `vgd-core` / `vgd_core`: платформонезависимые загрузка, очередь, музыка, API, настройки, темы, обновления; feature `p2p` добавляет Soulseek/BitTorrent только desktop.
- `rust/desktop/` — crate `vgd`: Windows GUI `vgd-gui` (egui/eframe/glow), CLI `vgd`, loopback IPC, трей, WebView2, Spicetify, установка обновлений; включает `vgd-core/p2p`; реэкспортирует core как `vgd::*`.
- `rust/android/` — crate `vgd-android`, `cdylib` `libvgd.so`: UniFFI-фасад над core, без P2P и Windows API.
- `rust/uniffi-bindgen/` — тонкий бинарник генератора Kotlin (`uniffi::uniffi_bindgen_main()`).
- `extension/` — Manifest V3 для Chrome/Edge/Яндекс/Firefox: content scripts кнопок/сборщиков, service worker связи с desktop.
- `spicetify/` — расширение `vgd.js` для нативного Spotify; встраивается в exe через `include_str!`.
- `android/` — APK: Kotlin + Jetpack Compose/Material 3, foreground service, WebView-агенты, WorkManager; Rust собирается Gradle через cargo-ndk.
- `rust/installer/` — Inno Setup `VeryGoodDownloader.iss`; `rust/bin/` — инструменты для разработки; `rust/assets/` — встроенная инструкция по темам; `rust/tools/` — mock обновлений/сборка theme guide; `release/` — готовые ассеты; `docs/` — скриншоты.

## 2. Карта модулей

### `rust/core/src`

| Файл | Ответственность |
|---|---|
| `lib.rs` | Публичные модули core; `p2p` за `#[cfg(feature = "p2p")]`. |
| `appinfo.rs` | `APP_VERSION`, `data_dir()`, `Paths/Tool`, `init()` для Android, поиск `yt-dlp/ffmpeg/deno` в `%APPDATA%/.../bin` → `bin` рядом с exe/предками → PATH; `command()` задаёт env, UTF-8, скрытие окон/группу процессов. |
| `settings.rs` | `Settings`, `Preset`, `Subscription`, `JobOpts`; `settings.json`; `for_job`: общие настройки → пресет → `JobOpts.over`; варианты fragment/audio/split не пишутся в видеоархив. |
| `queue.rs` | `Queue`, `Job`, `State`, `Event`, `Outcome`, `TicketState`; две worker-нити: основная и `side` для `music::is_small_music`; pause = отмена процесса + возврат карточки, resume использует archive/`.part`; `Runner` — нить-насос для Android. |
| `downloader.rs` | Центральный `Downloader::run`; маршрутизация magnet→P2P, music→`run_music`, остальное→video; `CancelHandle` убивает дерево/группу процессов; повторы сети/proxy/403; `update_ytdlp()`. |
| `downloader.rs` video path | `yt-dlp --flat-playlist -j`/`list()` → `yt-dlp -j` на видео → `Sorter` добавляет `sort_topic/sort_channel` → `yt-dlp --load-info-json` → субтитры/fps/edit ffmpeg → archive только после обработки. |
| `downloader/music_dl.rs` | `MusicList`→папки/архив/параллелизм (`fork`, до 4 треков) → прямой `Track.source` или каскад источников `accounts::source_order` → `music_download` (yt-dlp/ffmpeg, теги, обложка, LRC, m3u8); копирование уже имеющихся треков; P2P-адаптер. |
| `downloader/mix.rs` | Видео→треки: главы yt-dlp → таймкоды описания → закреплённый комментарий; одна загрузка звука, нарезка ffmpeg, теги/cover/m3u8. |
| `music.rs` | `Track`, `MusicList`, распознавание music/search/`vgdlist:`; резолверы Spotify/Apple/Yandex/Deezer/Tidal/VK/Splice; `save_list/read_list`, Deezer ISRC/preview/дискография, Audius, LRCLIB, сопоставление кандидатов. |
| `catalog.rs` | Открытый Deezer API: параллельный поиск артистов/альбомов/треков и релизы артиста; результат превращает в Deezer URL (`#vgd-pick`, `#vgd-top`) для `music::resolve`. |
| `fingerprint.rs` | Проверка замены по звуку: ffmpeg mono 11025 Гц → FFT 2048/hop 512 → 24 log-полосы 200–4000 Гц → корреляция 30-сек Deezer preview по всем сдвигам; порог `SAME_MIN=0.5`. |
| `accounts.rs` | Netscape cookies YouTube/SoundCloud в `accounts/*.txt`, фильтрация доменов; `SOURCES` и `source_order`: активные аккаунты вверх, lossless поднимает Soulseek/trackers, строгий `custom_source_priority`. |
| `vk.rs` + `vk_agent.js` | Абстракция `VkBackend`/`VkHit` и общий JS для WebView: `audio.search`, `audio.getById`, расшифровка `audio_api_unavailable`; реализацию ставит desktop или Android. |
| `yandex_acc.rs` | OAuth Device Flow, токен, поиск и `get-file-info` с HMAC-SHA256; только `transports=raw`, `encraw` не расшифровывается. |
| `spotify_agent.js` | Общий JS для Android WebView: постраничное извлечение полного Spotify-плейлиста. |
| `p2p/mod.rs` | Только feature `p2p`: `AudioSourceProvider`, `HybridEngine`, `SourceLocator`, общий Tokio runtime (`block_on`), CancellationToken; поиск Soulseek и magnet/file torrent; кэш `data_dir/p2p`. |
| `p2p/soulseek.rs` | `soulseek-client`: одно подключение на процесс, FLAC-поиск/ранжирование пиров, очередь, watchdog скорости, докачка/prefix cache. |
| `p2p/trackers.rs` | apibay/PirateBay Music → info_hash→magnet; ошибки индексатора считаются пустым результатом; `pick_track_file` выбирает FLAC по artist/title. |
| `p2p/torrent.rs` | `librqbit 9.1`: magnet metadata → выбор файлов → download/stream; upload отключён, listener loopback. |
| `p2p/stream.rs` | Hyper loopback HTTP/1.1 GET/HEAD/один Range; backend resumable prefix (Soulseek) или AsyncRead+Seek (torrent), без загрузки FLAC целиком в RAM. |
| `http.rs` | Общий `ureq`+rustls клиент: redirects/gzip/proxy/timeouts/retries 408/429/5xx, binary/text/form; ошибки сети имеют префикс `сеть:`. |
| `net.rs` | Системный/env proxy, `online()`, классификация network/proxy ошибок; downloader ждёт восстановления связи. |
| `media.rs` | `ffmpeg -i` вместо ffprobe: fps/duration/comment video id; форматирование bytes/ETA. |
| `sort.rs` | `topics.json`, определение категории/сайта, safe names, слияние похожих ников, `.ytdl_index.json`; plan/apply раскладки существующих файлов. |
| `theme.rs` | `Theme`, `Layout`, `Rgb`, встроенные темы, sanitize/load/save JSON с комментариями, custom `themes/*.json`, пример темы; M3-схема сериализуется для Android. |
| `theme/m3.rs` | Seed→Material 3 tonal palettes через CIELAB LCh/L* (не полный HCT/CAM16), light/dark roles и success/warning. |
| `update.rs` | GitHub Releases общий для ОС: semver/beta, выбор platform asset, digest или `.sha256`, Range-докачка/verify; `Prefs` в `update.json`; `VGD_UPDATE_URL` для mock. |

### `rust/desktop/src`

| Файл | Ответственность |
|---|---|
| `lib.rs` | Реэкспорт core как `vgd::*` + desktop-only модули. |
| `bin/vgd-gui.rs` | Монолит окна `App` (4k+ строк): egui страницы Download/Settings/Subs/Log, `Queue`, канал `Event`, трей, clipboard, subscriptions, каталог/дискография, tickets IPC; main обрабатывает служебные режимы и single instance до создания GUI. |
| `bin/gui/appearance.rs` | Редактор/импорт/экспорт тем и палитра/формы egui. |
| `bin/gui/update_ui.rs` | UI проверки/скачивания/установки обновлений, changelog, уведомления. |
| `bin/vgd.rs` | CLI: разбор `lexopt`, прямой `Downloader` без Queue, `sync`, `spotify`, `yandex`, `--watch`, `--sort-existing`. |
| `ipc.rs` | TCP `127.0.0.1:38517`, `/add /status /ping /show /hello /cookies`; `X-VGD: 1` + Origin allowlist/CORS Spotify; `vgd://`; mutex `Local\VeryGoodDownloader.SingleInstance`; forwarding второго процесса. |
| `vk_web.rs` | tao+wry WebView2: `--vk-login` видимый, `--vk-agent` скрытый; JSON-lines stdin/stdout с `rid`; общий profile `webview2`, состояние `vk_state.json`; установка `WebView2Agent` в core. |
| `spotify_app.rs` | Установка/обновление Spicetify и `spicetify/vgd.js`, config/backup/apply, диагностика Store Spotify, repair после обновления и HKCU Run `--spotify-repair`. |
| `appinfo.rs` | Обнаружение браузеров/Firefox XPI, установка extension, Windows toast/open/reveal, автозапуск HKCU `--background`. |
| `updater.rs` | Windows install flow: installed Setup helper или portable overlay, ожидание выхода/relaunch, `pending.json`/logs и результат после старта. |
| `watch.rs` | Консольный прогресс фоновой загрузки по `download_log.txt`. |
| `opener.rs` | Выбор главного файла/папки для Open/Reveal готовой карточки. |
| `theme/guide.rs`, `guide_files.rs` | Встроенные HTML+PNG инструкции, версионированное извлечение в папку тем. |
| `build.rs` | Windows icon/version resources через winresource. |

### Browser / Spotify JS

| Файл | Ответственность |
|---|---|
| `extension/manifest.json` | MV3 routes content scripts по сервисам; service worker `background.js`; `vk-main.js` в `world: MAIN`. |
| `extension/common.js` | Глобальный `VGD`: кнопки/toast, `sendUrl/sendTracks`, polling ticket через worker, повторное сканирование SPA раз в секунду. |
| `extension/background.js` | URL cleaning, `/add`, fallback через `launch.html`, очередь pending list в `storage.session`, `/status`, cookies sync `/cookies`, action/context menu/downloads/hello. |
| `extension/launch.js`, `launch.html` | Открытие `vgd://add`, ожидание `/ping`, повторная отправка отложенного списка, автозакрытие вкладки. |
| `extension/login.js` | По `#vgd-login` или периодически просит worker синхронизировать YouTube/SoundCloud cookies с desktop. |
| `extension/vk.js` | Изолированный content script: кнопки VK, общение с MAIN script, сбор полного плейлиста/дискографии и отправка tracks/url. |
| `extension/vk-main.js` | MAIN world: React fiber→audio metadata, VK API пачками, старый `al_audio.php`, decode HLS URLs/AES streams, экспорт в `data-vgd-audio`. |
| `extension/spotify.js` | DOM/virtual scroll полного списка Spotify, track/player/artist/discography кнопки, hook нативной Download. |
| `extension/lists.js` | Универсальный DOM/virtual-scroll сборщик Deezer/Tidal/Qobuz/Звук/Beatport/Amazon по длительностям и track links. |
| `extension/youtube.js` | Кнопки YouTube/YouTube Music/Shorts/playlist/channel и нормализованные URL. |
| `extension/yandex.js`, `apple.js`, `soundcloud.js`, `tiktok.js` | Сайт-специфичные селекторы кнопок и URL для соответствующих сервисов. |
| `spicetify/vgd.js` | Spotify ContextMenu/header/playbar; GraphQL `fetchPlaylistContents`→Platform API→Cosmos Web API, Liked/Album; `/add`, fallback `vgd://`, `/status`; guard `window.__vgdLoaded`. |

### Android

- `rust/android/src/lib.rs` — UniFFI records/enums/callbacks; `init(ToolPaths)`, settings JSON, `Core`+`QueueListener`, persistence `android_queue.json`, subscriptions, updates, sorting/topics, Yandex, catalog/accounts/yt-dlp/diagnose, `VkSearcher`, `SpotifyPlaylistPage`, themes M3, URL classifiers.
- `android/app/.../Vgd.kt` — singleton: youtubedl-android init → `ToolPaths` (`filesDir/vgd`, libpython/libffmpeg/libqjs) → Rust `init`; регистрирует WebView backends; `Core`→`StateFlow`; MediaScanner/notifications; автообновление yt-dlp старше 45 дней.
- `DownloadService.kt` — foreground `dataSync`, WakeLock/WifiLock/progress; Android 15 timeout→pause all; `Notifications.kt` — каналы/уведомления.
- `ShareActivity.kt`, `ClipActivity.kt`, `ClipTileService.kt`, `Shortcuts.kt` — системные входы Share/Open/text/clipboard/shortcuts в ту же `Core` очередь.
- `VkAgent.kt`, `SpotifyAgent.kt`, `LoginActivity.kt` — скрытые WebView с общими core JS; видимый login/cookies export.
- `SubsWorker.kt`, `Updater.kt` — WorkManager каждые 6 ч (subscriptions Wi-Fi; updates), APK PackageInstaller.
- `ui/App.kt`, `Catalog.kt`, `Settings.kt`, `Subs.kt` — экраны Compose; `Kit.kt`, `Images.kt` — controls/previews; `Theme.kt` — Material You/OEM styles + desktop M3 scheme; `Files.kt` — FileProvider/open.
- `android/app/build.gradle.kts` — version из workspace; `cargoNdk`→`app/build/rustJniLibs`, `uniffiBindgen`→`app/build/generated/uniffi`; default ABI arm64, optional x86_64; JVM tests собирают host libvgd/JNA.

## 3. Потоки данных и связи

### Внешняя ссылка → очередь

1. Content script/Spicetify → `POST 127.0.0.1:38517/add` с `X-VGD: 1`: либо `{url|urls}`, либо `{name,service,tracks,diag}`.
2. `ipc.rs` сохраняет tracks через `music::save_list` в `data_dir/lists/*.json`, заменяет payload на `vgdlist:<path>`, создаёт ticket и шлёт `Incoming::Add` в channel; `vgd-gui::App` делает `Queue.add/start`.
3. Если desktop закрыт: browser `launch.html`/Spicetify открывает `vgd://add?url=...`; длинный tracks payload ждёт в `chrome.storage.session` и отправляется после `/ping`.
4. Повторный exe видит named mutex и `ipc::forward` передаёт URLs или `/show` первой копии. Порт поднимается до egui, поэтому ранние запросы не теряются.
5. `GET /status?t=N` агрегирует связанные `Queue.jobs` через `ticket_state`: queued/running/done/error; хранятся последние 300 tickets.

### Очередь → внешние процессы

- Workers не меняют UI напрямую: `Downloader` callbacks → `queue::Event` → channel → Windows `App.handle` или Android `Runner` listener → StateFlow/Compose/notification.
- `Downloader.run`: magnet/torrent→P2P; music/search/vgdlist→`music_dl`; остальное→video yt-dlp. `Settings::for_job` применяется при взятии Job worker'ом.
- Video: flat listing + archive filter → metadata JSON → enriched info JSON + temp file → download → `finish_video` (fps/subtitles/edit/rename id) → archive/source log.
- Music: metadata-only сервисы дают `Track` без source; VK/YTM/SoundCloud могут дать source; `accounts::source_order` выбирает VK/Yandex/YTM/SoundCloud/Audius/YouTube/Soulseek/trackers. Candidate filters: ISRC/duration/title; optional Deezer fingerprint; затем единый tagging/output path.
- Отмена: `CancelHandle` хранит PIDs активных yt-dlp/ffmpeg; Windows `taskkill /T /F`, Unix `kill` process group. P2P получает CancellationToken через watcher.
- Windows выходы: `Музыка/<playlist|artist>/NN - Artist - Title.ext`, m3u8/lrc/source log; Android затем MediaScanner.

### Аккаунты и WebView

- YouTube/SoundCloud: `login.js`→worker→`GET /cookies?service` (только если `wanted`)→`POST /cookies`→Netscape `accounts/<key>.txt`→`--cookies` yt-dlp. Origin Spotify для cookies запрещён.
- VK Windows: core `vk::search/by_id`→`WebView2Agent`→долгоживущий exe `--vk-agent`→WebView2 `vk.com/audio` + `vk_agent.js`; запрос `{rid,q,count}`/`{rid,ids}` stdin, ответ `{rid,items|error}` stdout; login использует тот же WebView2 data dir.
- VK Android: Kotlin `VkAgent` реализует UniFFI `VkSearcher`, выполняет тот же JS в скрытом WebView.
- Spotify Android: `SpotifyAgent` реализует `SpotifyPlaylistPage` с `spotify_agent.js`; desktop full list обычно собирает extension/Spicetify.
- Yandex: OAuth device code в обеих ОС; только raw direct file URL, далее обычный music pipeline.

### Конфиги и данные

`D = %APPDATA%\VeryGoodDownloader` на Windows; Android `D = filesDir/vgd` через `appinfo::init`.

- `D/settings.json` — общие Settings/Preset/Subscription, выбор темы/источников/аккаунтов; неизвестные JSON fields допустимы, defaults через serde.
- `D/topics.json` — категории/ключевые слова сортировки; `D/themes/*.json` — custom themes + guide; выбранная custom theme перечитывается GUI.
- `D/lists/*.json` — browser/Spicetify track lists и diag; ссылки `vgdlist:` валидны только локально.
- `D/accounts/youtube.txt`, `soundcloud.txt` — Netscape cookies; `D/yandex_token.json`; `D/webview2/` + `D/vk_state.json` — VK session/state.
- `D/update.json` — auto/beta/last_check/skip/known; `D/update/` — assets, portable unpack, `pending.json`, update/setup logs.
- `D/bin/yt-dlp.exe` — приоритетный обновлённый yt-dlp; `D/p2p/{soulseek,torrent}` — P2P caches; `D/extension/` — копия browser extension при установке из GUI.
- `D/android_queue.json` — только Android: сохранённая очередь; после восстановления Jobs ставятся на pause.
- В `Settings.out_dir`: `.ytdl_archive.txt` (video IDs), `.ytdl_index.json` (channel aliases/index), `download_log.txt` (watch), `_откуда скачано.txt`; `Музыка/.../.music_archive.txt` отдельно в каждой папке плейлиста/артиста + legacy root archive.
- Windows registry HKCU: `Software\Classes\vgd` protocol; `...\Run\VeryGoodDownloader` (`--background`) и `VeryGoodDownloader-Spotify` (`--spotify-repair`); Spicetify: `%LOCALAPPDATA%\spicetify`, `%APPDATA%\spicetify`.

## 4. Точки входа, флаги, сборка

### Бинарники

- `vgd-gui.exe` → в dist `Very Good Downloader.exe`: основной GUI/background process.
- `vgd.exe`: `vgd [URLs...]`, `vgd sync` (subscriptions для Task Scheduler), `vgd spotify` (install Spicetify), `vgd yandex` (OAuth login).
- `libvgd.so`: единственная Rust native library APK; Kotlin вызовы через generated UniFFI/JNA.

### GUI/CLI флаги

- GUI production: `--background` (трей без показа окна), `vgd://add?url=...` (тоже background), `vgd://show`, `--vk-login`, `--vk-agent`, `--spotify-repair`.
- GUI dev/installer: `--page=settings|extension|log|subs`, `--search=...`, `--field=...`, `--disco=<Deezer artist id>`.
- CLI main: `-o/--out`, `-e/--edit none|h264|prores`, `--edit-only`, `--preset`, `-r/--max-height`, `-f/--max-fps`, `-c/--cookies`, `--sub-langs`, `--no-playlist`, `--no-subs`, `--no-thumb`, `--no-sort`, `--sort-existing`, `-y/--yes`, `-U/--update`, `--limit`, `--section`, `--audio`, `--split-tracks`, `--sponsorblock`, `--chapters`, `--music-format best|mp3|m4a|flac`, `--source-priority`, `--no-custom-source-priority`, `--no-substitutes`, `--no-verify`, `--watch [dir]`.
- Debug env: `VGD_ONLY_SOURCE=audius|ytmusic|soundcloud|youtube`; `VGD_UPDATE_URL=http(s)://.../releases`; `VGD_SKIP_ANDROID=1` для build script.

### Сборка/проверка

- Полный Windows release из корня: `powershell -ExecutionPolicy Bypass -File rust\build.ps1`.
  - `cargo build --release` → `rust/dist/VeryGoodDownloader/{Very Good Downloader.exe,vgd.exe,bin,extension}`.
  - Скачивает latest yt-dlp, ffmpeg essentials, deno; копирует extension; пытается Firefox XPI; Inno Setup если найден.
  - `release/`: Setup exe, portable zip, SHA256 sidecars, `РЕЛИЗ-<ver>.txt`; APK release добавляется при `android/keystore.properties`.
- Desktop dev: положить `yt-dlp.exe`, `ffmpeg.exe`, `deno.exe` в `rust/bin`; тесты `cd rust; cargo test --lib`.
- Android debug: `cd android; .\gradlew.bat assembleDebug`; APK `app/build/outputs/apk/debug/app-debug.apk`; эмулятор ABI: `-Pvgd.abis=arm64-v8a,x86_64`.
- Android checks: `.\gradlew.bat lintDebug testDebugUnitTest`; Rust: `cargo test -p vgd-android`, `cargo ndk -t arm64-v8a check -p vgd-core -p vgd-android`.
- Firefox packaging/signing: `rust/firefox.ps1`; update test server: `rust/tools/update-mock.ps1` (Windows), `android/tools/update-mock.py` (Android).

## Быстрые правила изменений

- Новая общая логика загрузки/настроек/API → `core`; не добавлять туда GUI/WebView2/Windows-only dependencies.
- Изменение `Settings` обычно требует проверки defaults/serde, GUI, Android settings JSON/UniFFI и preset keys; `appinfo::init` должен остаться ранней Android инициализацией.
- Новый источник музыки: resolver/Track в `music.rs`, поиск/download в `music_dl.rs`, ключ/порядок/account UI в `accounts.rs` + `Settings`, затем fingerprint/tagging остаются общими.
- Новый внешний вход на Windows должен в итоге создать `Queue.Job`; не запускать собственный downloader из content script/UI thread.
- При изменении `vk_agent.js`/`spotify_agent.js` проверять обе платформы; при изменении `/add` payload — browser, Spicetify, `vgdlist`, tickets.
- Версию менять только в `rust/Cargo.toml`: desktop и Android release/update схема зависят от общего `v<version>` и строгих asset names.
