# Very Good Downloader — архитектура

Корень ниже — `YouTubeDownloader/`. Версия общая: `rust/Cargo.toml [workspace.package]` (сейчас `2.2.0`). Ядро Rust общее для Windows/Android; загрузку выполняют внешние `yt-dlp` + `ffmpeg` (`deno` на Windows, QuickJS на Android), а не сам Rust. Дизайн-система desktop-интерфейса описана в `docs/DESIGN_SYSTEM.md`; визуальная карта этого документа — `ARCHITECTUREmap.svg` (markmap).

## 1. Репозиторий и Cargo workspace

- `rust/Cargo.toml` — workspace `core`, `desktop`, `android`, `uniffi-bindgen`; default-members только `core` + `desktop`; release: LTO, `opt-level="s"`, `panic="abort"`; профиль `android`: `panic="unwind"`.
- `rust/core/` — crate `vgd-core` / `vgd_core`: платформонезависимые загрузка, очередь, музыка, API, настройки, темы, обновления; feature `p2p` добавляет Soulseek/BitTorrent и подключается в desktop и Android (минимальная сборка ядра остаётся без неё).
- `rust/desktop/` — crate `vgd`: Windows GUI `vgd-gui` (egui/eframe/glow), CLI `vgd`, loopback IPC, трей, WebView2, Spicetify, установка обновлений; включает `vgd-core/p2p`; реэкспортирует core как `vgd::*`.
- `rust/android/` — crate `vgd-android`, `cdylib` `libvgd.so`: UniFFI-фасад над core с feature `p2p`, без Windows API.
- `rust/uniffi-bindgen/` — тонкий бинарник генератора Kotlin (`uniffi::uniffi_bindgen_main()`).
- `extension/` — Manifest V3 для Chrome/Edge/Яндекс/Firefox: content scripts кнопок/сборщиков, service worker связи с desktop.
- `spicetify/` — расширение `vgd.js` для нативного Spotify; встраивается в exe через `include_str!`.
- `android/` — APK: Kotlin + Jetpack Compose/Material 3, foreground service, WebView-агенты, WorkManager; Rust собирается Gradle через cargo-ndk.
- `rust/installer/` — Inno Setup `VeryGoodDownloader.iss`; `rust/bin/` — инструменты для разработки; `rust/assets/` — встроенная инструкция по темам; `rust/tools/` — mock обновлений, сборка theme guide и `generate_app_icons.py` (детерминированные `app.ico`/`app.png` с флагом `--check`); `release/` — готовые ассеты; `docs/` — скриншоты и `DESIGN_SYSTEM.md`.

## 2. Карта модулей

### `rust/core/src`

| Файл | Ответственность |
|---|---|
| `lib.rs` | Публичные модули core; `p2p` за `#[cfg(feature = "p2p")]`. |
| `appinfo.rs` | `APP_VERSION`, `data_dir()`, `Paths/Tool`, `init()` для Android, поиск `yt-dlp/ffmpeg/deno` в `%APPDATA%/.../bin` → `bin` рядом с exe/предками → PATH; `command()` задаёт env, UTF-8, скрытие окон/группу процессов. |
| `settings.rs` | `Settings`, `Preset`, `Subscription`, `JobOpts`; `settings.json`; `for_job`: общие настройки → пресет → `JobOpts.over`. `MainMode` хранит режим экрана, `MusicPreset` задаёт каскад качества, типизированные поля `JobOpts` переопределяют музыкальные параметры для отдельной задачи. `custom_source_priority` и `music_order` входят в `PRESET_KEYS`; `p2p_enabled` сохранено для совместимости JSON и не влияет на поведение. Загрузка настроек публикует политику прокси в `net` и передаёт туда `p2p_socks`; встроенный список доменов включает `spotifycdn.com`. |
| `queue.rs` | `Queue`, `Job`, `State`, `Event`, `Outcome`, `TicketState`; две worker-нити: основная и `side` для `music::is_small_music`; pause = отмена процесса + возврат карточки, resume использует archive/`.part`; `Runner` — нить-насос для Android. Карточка владеет P2P-кэшем своим URL: после успеха/окончательной отмены — `p2p::cleanup_owner_async`, при паузе индекс не меняется. |
| `downloader.rs` | Центральный `Downloader::run`; маршрутизация magnet→P2P, music→`run_music`, остальное→video; `CancelHandle` убивает дерево/группу процессов и закрывает активные HTTP-агенты; `MusicStep` делит абсолютный дедлайн и отмену между HTTP, ffmpeg и WebView-агентами одной попытки источника, ожидание вывода yt-dlp ограничено idle-таймаутом; повторы сети/proxy/403; `update_ytdlp()`. |
| `downloader.rs` video path | `yt-dlp --flat-playlist -j`/`list()` → сверка архива → `yt-dlp -j` на видео → `Sorter` добавляет `sort_topic/sort_channel` → `yt-dlp --load-info-json` → субтитры/fps/edit ffmpeg → запись в архив после обработки; фрагменты, отдельный звук и нарезка не дописываются в видеоархив. |
| `downloader/music_dl.rs` | `MusicList` → раскладка папок и сверка архива с файлами → до 4 треков параллельно (`fork`) → прямой источник, каскад по пресету или турнир Hi-Res → проверка и сохранение (yt-dlp/ffmpeg, теги, обложка, LRC, m3u8). P2P-источники минуют цикл кандидатов yt-dlp; lossy сохраняется в исходном кодеке и расширении. Hi-Res турнир качает кандидатов в отдельную временную папку `.vgd-hires-*`, продвигает победителя вместе с `.lrc` и удаляет проигравших; мёртвый хост шлюза исключается на весь трек; подписи источников берутся из `i18n::music_source_label/location`. |
| `downloader/mix.rs` | Видео→треки: главы yt-dlp → таймкоды описания → закреплённый комментарий; одна загрузка звука, нарезка ffmpeg (lossy — стрим-копированием без пережатия, правильное расширение), теги/cover/m3u8. |
| `music.rs` | `Track`, `MusicList`, распознавание music/search/`vgdlist:`; резолверы Spotify/Apple/Yandex/Deezer/Tidal/VK/Splice; Odesli/song.link удалён — Amazon Music/Qobuz/Звук/Beatport работают вводом «исполнитель — название» или списком из расширения; `save_list/read_list`, Deezer ISRC/preview/дискография, Audius, LRCLIB, сопоставление кандидатов. `enrich_metadata` дозаполняет альбом/год/номер/ISRC и обложку из Spotify embed/oEmbed, Deezer, iTunes и MusicBrainz; `retag_query`/`retag_enrich` повторяют поиск с упрощённым именем только после промаха и не переименовывают файл. |
| `catalog.rs` | Открытый Deezer API: параллельный поиск артистов/альбомов/треков и релизы артиста; результат превращает в Deezer URL (`#vgd-pick`, `#vgd-top`) для `music::resolve`. |
| `deezer_dl.rs` | Источник `deezer`: личный `deezer_arl` или пользовательские фиды `VGD_DEEZER_FEEDS` для участия в автоматическом каскаде; пул `ArlPool` с кэшем `deezer_arls.json`. `Query::{Id,Isrc,Search}` → `media.deezer.com`, FLAC или MP3_320, потоковая расшифровка и проверка сигнатуры. |
| `lossless_gw.rs` | Источник `hires` без входа: `GatewayPool` инстантов Tidal/Qobuz (env `VGD_LOSSLESS_GATEWAYS` — строгий override; иначе встроенный список + автообновление из фидов `FEED_URLS` раз в сутки, кулдауны с удвоением), оба поколения диалекта (Monochrome `search/?s=`/`search/?i=`/`trackManifests/` с обёрткой `data` и прежний hifi-api), ISRC-разрешение → поиск, фильтр совпадения (название ≥80 %, длительность ±4 с), ступень 24-бит→16-бит, AAC/MP3 отклоняются на трёх уровнях, проверка `fLaC`/`ftyp`+`alac`. `try_each_track` запоминает мёртвые хосты на весь трек: алиасы того же хоста не опрашиваются повторно, а 403/429 сохраняют глобальный кулдаун. |
| `ia_dl.rs`, `netease_gw.rs`, `zvuk_dl.rs` | Прямые источники: Internet Archive выбирает lossless-файлы, включая WAV как запасной вариант; NetEase использует собственные шлюзы Meting/NCMA или официальный API с `MUSIC_U`; «Звук» использует токен. |
| `bandcamp_dl.rs`, `hitmoz_dl.rs` | Bandcamp — прямое скачивание бесплатных и купленных релизов, cookies для аккаунта; Hitmoz — поиск и прямое скачивание MP3 без входа. |
| `khinsider_dl.rs` + `khinsider_agent.js` | Каталог игровых саундтреков, `KhinsiderBackend` для платформенных WebView и `khinsider_state.json`; автоматический каскад включает источник после прохождения проверки в WebView. |
| `fingerprint.rs` | Проверка замены по звуку: ffmpeg mono 11025 Гц → FFT 2048/hop 512 → 24 логарифмические полосы 200–4000 Гц → корреляция с эталоном по сдвигам (`SAME_MIN=0.5`). `ReferenceCache` хранит эталон на время обработки трека. Декодирование отменяемое; превью скачивается общим HTTP-клиентом с учётом политики прокси и лимитом размера. |
| `accounts.rs` | Netscape cookies YouTube/SoundCloud/Bandcamp в `accounts/*.txt`, фильтрация доменов; `SOURCES` — реестр 17 источников; `readiness_summary` — данные для гида на ПК и Android. `source_order` поддерживает обычный порядок с поднятием активных аккаунтов и lossless P2P и строгий `music_order` без автодобавления и перестановок. |
| `vk.rs` + `vk_agent.js` | Абстракция `VkBackend`/`VkHit` и общий JS для WebView: `audio.search`, `audio.getById`, расшифровка `audio_api_unavailable`; реализацию ставит desktop или Android. |
| `yandex_acc.rs` | OAuth Device Flow (`device_start`/`device_poll`), хранение токена, поиск и `get-file-info` с HMAC-SHA256; только `transports=raw`, включая FLAC в MP4 (`flac-mp4`). |
| `spotify_agent.js` | Общий JS для Android WebView: постраничное извлечение полного Spotify-плейлиста. |
| `p2p/mod.rs` | Только feature `p2p` (сборки ПК и Android): `AudioSourceProvider`, `HybridEngine`, `SourceLocator`, общий Tokio runtime (`block_on`), CancellationToken; поиск Soulseek и magnet/file torrent; кэш `data_dir/p2p`. |
| `p2p/cache.rs` | Владение кэшем по URL карточек (`cache-index.json`, несколько владельцев на запись): физические данные удаляются, когда исчезает последний владелец; пауза не меняет индекс; `release_orphans` на Android убирает записи вне сохранённого `android_queue.json`. |
| `p2p/soulseek.rs` | `soulseek-client`: общий клиент, FLAC-поиск и ранжирование, запуск запасных кандидатов при задержке, очередь, watchdog скорости, докачка/prefix cache. Соединение и запись ограничены явными таймаутами и keepalive. |
| `p2p/trackers.rs`, `query.rs` | Поиск с общим бюджетом: Torznab (Prowlarr/Jackett) → Nyaa Audio-Lossless → apibay/PirateBay Music → опциональный Bitsearch. Отсев lossy-раздач по названию, варианты запросов из MusicBrainz, `magnet` или прямая ссылка на `.torrent`. Ошибка индексатора считается пустым результатом. |
| `p2p/torrent.rs`, `p2p/cue.rs` | `librqbit 9.1`: метаданные magnet/`.torrent` → выбор файлов → download/stream. Если трек лежит в образе альбома, движок читает CUE, выбирает образ и передаёт поток с границами нужного трека в ffmpeg. Upload отключён, listener loopback; на Android DHT хранится в памяти. |
| `p2p/stream.rs` | Hyper loopback HTTP/1.1 GET/HEAD/один Range; backend resumable prefix (Soulseek) или AsyncRead+Seek (torrent), без загрузки FLAC целиком в RAM; тот же сервер отдаёт раздачу трекера Android для сохранения через мобильный `libffmpeg` со стрим-копированием и проверкой сигнатуры FLAC. Range-чтение файла/потока прерывается отменой и idle-таймаутом I/O. |
| `http.rs` | Общий `ureq`+rustls клиент: redirects/gzip/proxy/timeouts/retries 408/429/5xx, binary/text/form; использует политику `net` для запросов без явно заданного прокси. Чтение ответа прерывается отменой музыкального шага и его дедлайном; агент регистрируется в `CancelHandle`, чтобы пауза/отмена закрывала зависшие соединения. |
| `net.rs`, `pool_breaker.rs` | Обнаружение env/системного прокси, доменная маршрутизация, проверка связи и классификация ошибок. `request_proxy` выбирает явно настроенный прокси сервисов (`set_configured_proxy`, куда попадает `p2p_socks`), затем env/системный, а для публичных ресурсов Spotify в режиме «авто по доменам» коротко пробует локальный SOCKS5. Circuit breakers временно исключают проблемный пул или YouTube-источник из музыкального каскада. |
| `media.rs` | `ffmpeg -i` вместо ffprobe: fps, длительность, video ID в комментарии и аудиокодек. Спектральная проверка Anti-Fake FLAC, оценка эффективной разрядности и апсэмплинга для Hi-Res. `TagInfo`/`probe_tags`/`retag_file`/`retag_batch` дозаполняют теги и обложку существующих файлов без перекодирования (`-map 0:a -c:a copy`, безопасный временный файл, dry-run/force); `command_output` выполняет дочерний процесс с абсолютным дедлайном, отменой и ограниченным захватом вывода. |
| `i18n.rs` | `UiLang::{System,Ru,En}`, определение текущего языка, парные строки `tr`/`tr_format!` для Rust; `trf` подставляет именованные аргументы, `music_source_label`/`music_source_location` дают единые подписи источников в статусах и каскаде. |
| `sort.rs` | `topics.json`, определение категории/сайта, safe names, слияние похожих ников, `.ytdl_index.json`; plan/apply раскладки существующих файлов. |
| `theme.rs` | `Theme`, `Layout`, `Rgb`, `desktop_v2`, встроенные темы, sanitize/load/save JSON с комментариями, `ThemeSource` как `file:<stem>` / `pack:<id>` (пакет — `themes/<id>/theme.json` + `assets/`), проверка имён и путей, пример темы; M3-схема сериализуется для Android. |
| `theme/m3.rs` | Seed→Material 3 tonal palettes через CIELAB LCh/L* (не полный HCT/CAM16), light/dark roles и success/warning. |
| `update.rs` | GitHub Releases общий для ОС: semver/beta, выбор platform asset, digest или `.sha256`, Range-докачка/verify; `Prefs` в `update.json`; `VGD_UPDATE_URL` для mock. |

### `rust/desktop/src`

| Файл | Ответственность |
|---|---|
| `lib.rs` | Реэкспорт core как `vgd::*` + desktop-only модули (`web_agent`). |
| `web_agent.rs` | Общие для WebView-агентов (VK, KHInsider) ожидания с дедлайном и отменой музыкального шага: захват мьютекса, приём ответа и неблокирующая запись stdin через отдельную нить. |
| `bin/vgd-gui.rs` | Каркас окна `App`: палитра `Pal`, метрики `Lay`, страницы Download/Settings/Subs/Log, `Queue` и `Event`, трей, clipboard, подписки, каталог/дискография, tickets IPC. Главный экран «Видео / Музыка» выбирает режим по вводу и передаёт параметры карточки через `JobOpts`; main обрабатывает служебные режимы и single instance до создания GUI. Кнопка «дозаполнить обложки и теги» запускает выбор папки и `media::retag_batch` в фоновой нити, строки идут в журнал, `Event::RetagDone` снимает блокировку; поиск по настройкам индексирует дополнительные ключевые слова. |
| `bin/gui/appearance.rs` | Редактор/импорт/экспорт тем (одиночный JSON и пакеты), копирование/переименование/удаление своих тем, песочница палитры/форм egui; импорт из настроек копирует тему в папку тем и сразу применяет её. |
| `bin/gui/ui_kit.rs` | Библиотека компонентов Cobalt × Material 3: токены отступов/высот, `NavPillItem`, `PageHeader`, `SearchBar`, `CompactInput`, логотип `paint_app_logo`; цвета/метрики только из `Pal`/`Lay`, о состоянии приложения не знает. Нормативные правила — `docs/DESIGN_SYSTEM.md`. |
| `bin/gui/settings_ui.rs`, `bin/gui/music_guide.rs` | Пять вкладок настроек со сквозным поиском (у строк есть дополнительные ключевые слова), drag&drop порядка источников, настройка и проверка Torznab, диалог кода Яндекса, строка дозаполнения обложек/тегов в папке музыки. Музыкальный гид использует статусы `accounts::readiness_summary` и ведёт к настройкам источника. |
| `bin/gui/update_ui.rs` | UI проверки/скачивания/установки обновлений, changelog, уведомления. |
| `bin/vgd.rs` | CLI: разбор `lexopt`, прямой `Downloader` без Queue, `sync`, `spotify`, `yandex`, `retag <файл\|папка> [--dry-run] [--force]`, `--watch`, `--sort-existing`. |
| `ipc.rs`, `lan.rs` | TCP `127.0.0.1:38517` по умолчанию, `/add /status /ping /show /hello /cookies`; `X-VGD: 1` + Origin allowlist/CORS Spotify; `vgd://`, single-instance mutex и forwarding второго процесса. LAN-мост открывает тот же порт для телефона, добавляет сопряжение и выдачу зашифрованного пакета настроек. |
| `vk_web.rs` | tao+wry WebView2: `--vk-login` видимый, `--vk-agent` скрытый; JSON-lines stdin/stdout с `rid`; общий profile `webview2`, состояние `vk_state.json`; установка `WebView2Agent` в core. Ожидания ответа и мьютекса идут через `web_agent` с дедлайном шага. |
| `khinsider_web.rs` | Реализация `KhinsiderBackend` через WebView2: видимое окно `--khinsider-login` для проверки и скрытый `--khinsider-agent` для каталога. `web_agent` ограничивает запуск, ожидание и запись запросов дедлайном шага. |
| `spotify_app.rs` | Установка/обновление Spicetify и `spicetify/vgd.js`, config/backup/apply, диагностика Store Spotify, repair после обновления и HKCU Run `--spotify-repair`. |
| `appinfo.rs` | Обнаружение браузеров/Firefox XPI, установка extension и открытие страницы расширений Chromium, Windows toast/open/reveal, автозапуск HKCU `--background`. |
| `updater.rs` | Windows install flow: installed Setup helper или portable overlay, ожидание выхода/relaunch, `pending.json`/logs и результат после старта. |
| `watch.rs` | Консольный прогресс фоновой загрузки по `download_log.txt`. |
| `opener.rs` | Выбор главного файла/папки для Open/Reveal готовой карточки. |
| `theme/guide.rs`, `guide_files.rs` | Встроенные HTML+PNG инструкции по темам (включая пакеты и 9-slice), версионированное извлечение в папку тем. |
| `build.rs` | Windows icon/version resources через winresource. |

### Desktop Theme Engine v2

- **Источник темы.** `ThemeSource` выбирается ключом `file:<stem>` для одиночного `themes/<stem>.json` или `pack:<id>` для пакета `themes/<id>/theme.json` с ресурсами в `themes/<id>/assets/`; папка тем — `%APPDATA%\VeryGoodDownloader\themes\`. Имя пакета проверяется `safe_name`, а пути ресурсов не могут выходить за папку пакета (включая junction).
- **9-slice.** `frame_9slice` у поверхностей карточек/контейнеров и строк: PNG из `assets/`, `insets` TRBL и `scale`; без пути или отступов рамка отбрасывается, а размеры текстуры проверяются до отрисовки.
- **Приоритет шрифтов.** `font_regular`/`font_bold` из `assets/` вставляются в начало семей Proportional и Monospace (выше встроенного моноширинного); при отсутствии `font_bold` используется `font_regular`, затем системный полужирный. `font_scale` ограничен 0.8–1.4.
- **Маскоты.** `mascot_anchor: perched_top_left` (`MascotAnchor::PerchedTopLeft`) сажает маскота шапки на верхнюю кромку измеренной рамки; строки настроек резервируют место через `show_perched`.
- **`home_corner_sprite`.** Спрайт главного экрана: `path` из `assets/`, `anchor` `bottom_left|bottom_right`, `scale`; вне главного экрана не рисуется.
- **Совместимость.** Все поля `desktop_v2` опциональны с `#[serde(default)]`: старые `settings.json` и темы читаются без миграции, а без `desktop_v2` остаётся рендерер v1.
- **Проверка.** Тесты схемы/загрузки пакетов, рендерера, экранов и гида используют общий префикс `theme_v2_` (фильтр `cargo test ... theme_v2_`).

### Browser / Spotify JS

| Файл | Ответственность |
|---|---|
| `extension/manifest.json`, `extension/_locales/` | MV3 routes content scripts по сервисам; service worker `background.js`; `vk-main.js` в `world: MAIN`; локализованные строки манифеста. |
| `extension/common.js` | Глобальный `VGD`: кнопки/toast, `sendUrl/sendTracks`, polling ticket через worker, повторное сканирование SPA раз в секунду. |
| `extension/background.js` | URL cleaning, `/add`, fallback через `launch.html`, очередь pending list в `storage.session`, `/status`, cookies sync `/cookies`, action/context menu/downloads/hello. |
| `extension/launch.js`, `launch.html` | Открытие `vgd://add`, ожидание `/ping`, повторная отправка отложенного списка, автозакрытие вкладки. |
| `extension/login.js` | По `#vgd-login` или периодически просит worker синхронизировать cookies YouTube/SoundCloud/Bandcamp с desktop. |
| `extension/vk.js` | Изолированный content script: кнопки VK, общение с MAIN script, сбор полного плейлиста/дискографии и отправка tracks/url. |
| `extension/vk-main.js` | MAIN world: React fiber→audio metadata, VK API пачками, старый `al_audio.php`, decode HLS URLs/AES streams, экспорт в `data-vgd-audio`. |
| `extension/spotify.js` | DOM/virtual scroll полного списка Spotify, track/player/artist/discography кнопки, hook нативной Download; блок рекомендаций отсекается, локальные файлы/клипы/регионально недоступные треки идут с метаданными для поиска по названию. |
| `extension/lists.js` | Универсальный DOM/virtual-scroll сборщик Deezer/Tidal/Qobuz/Звук/Beatport/Amazon по длительностям и track links. |
| `extension/youtube.js` | Кнопки YouTube/YouTube Music/Shorts/playlist/channel и нормализованные URL. |
| `extension/yandex.js`, `apple.js`, `soundcloud.js`, `tiktok.js` | Сайт-специфичные селекторы кнопок и URL для соответствующих сервисов. |
| `spicetify/vgd.js` | Spotify ContextMenu/header/playbar; плейлист: GraphQL `fetchPlaylistContents`→Platform API→Cosmos Web API, альбом: GraphQL→AlbumAPI→Web API (все страницы); маркеры рекомендаций отсекаются, итоговый размер по ответу API; Liked/Album; `/add`, fallback `vgd://`, `/status`; guard `window.__vgdLoaded`. |

### Android

- `rust/android/src/lib.rs` — UniFFI-фасад: `init(ToolPaths)`, settings JSON, `Core`+`QueueListener`, сохранение `android_queue.json`, подписки, обновления, сортировка, каталог, аккаунты, темы M3 и P2P. `AndroidJobOpts` преобразуется в `JobOpts`; `detect_music_input` и `sources_readiness` используются экраном, Share и гидом. Платформенные агенты подключаются через `VkSearcher`, `SpotifyPlaylistPage` и `KhinsiderSearcher`.
- `android/app/.../Vgd.kt` — singleton: youtubedl-android init → `ToolPaths` (`filesDir/vgd`, libpython/libffmpeg/libqjs) → Rust `init`; регистрирует WebView backends; `Core`→`StateFlow`; MediaScanner с явными MIME из `Files.mime` (при FLAC итог — реальные `.opus`/`.m4a`/`.mp3`), notifications; автообновление yt-dlp старше 45 дней.
- `DownloadService.kt` — foreground `dataSync` на API 26–33 и `specialUse` на API 34+, WakeLock/WifiLock и прогресс. При `onTimeout` служба планирует `DownloadRecovery.kt`: WorkManager продолжает очередь и при наличии задач заново запускает службу. `Notifications.kt` — каналы и уведомления.
- `ShareActivity.kt`, `ClipActivity.kt`, `ClipTileService.kt`, `Shortcuts.kt` — системные входы Share/Open/text/clipboard/shortcuts; музыкальный Share показывает быстрый выбор пресета и отправку на сопряжённый ПК. `Lan.kt`, `ScanActivity.kt` и `MainActivity.kt` обрабатывают QR-сопряжение и перенос настроек.
- `VkAgent.kt`, `SpotifyAgent.kt`, `LoginActivity.kt` — скрытые WebView с общими core JS; видимый login: VK с быстрым входом через VK ID (`MODE_VK_APP`, стек WebView + BackHandler, в манифесте `<queries>` на приложение VK и схемы `vkauthorize`/`vkid`/`vk`), YouTube через подтверждение Google (`accounts.google.com`), SoundCloud с чистым мобильным UA и авто-кликом «Sign in»; cookies export.
- `KhinsiderAgent.kt` — скрытый WebView для каталога; видимая проверка открывается через `LoginActivity.kt`, cookies остаются в WebView.
- `SubsWorker.kt`, `Updater.kt` — WorkManager каждые 6 ч: подписки требуют нелимитной сети и достаточного заряда, проверка обновлений — подключения к сети. При экономии трафика загрузка APK в лимитной сети требует подтверждения или откладывается; установка через PackageInstaller.
- `ui/App.kt`, `Catalog.kt`, `Settings.kt`, `Subs.kt` — экраны Compose, включая «Видео / Музыка», параметры отдельной загрузки и порядок источников; `ui/MusicGuideSheet.kt` — гид по статусам источников; `Kit.kt`/`Images.kt` — контролы и превью; `Theme.kt` — Material You/OEM и общая M3-схема; `Files.kt` — FileProvider и MIME.
- `I18n.kt` — выбор языка для Compose и передача локали в ядро через UniFFI; на API 33+ также `LocaleManager`. Ресурсы Android — `res/values/strings.xml` и `res/values-ru/strings.xml`.
- `android/app/build.gradle.kts` — version из workspace; `cargoNdk`→`app/build/rustJniLibs`, `uniffiBindgen`→`app/build/generated/uniffi`; default ABI arm64, optional x86_64; JVM tests собирают host libvgd/JNA.

## 3. Потоки данных и связи

### Внешняя ссылка → очередь

1. Content script/Spicetify → `POST 127.0.0.1:38517/add` с `X-VGD: 1`: либо `{url|urls}`, либо `{name,service,tracks,diag}`.
2. `ipc.rs` отсекает ссылки входа и витрины SoundCloud без контента, сохраняет `tracks` через `music::save_list` в `data_dir/lists/*.json` как `vgdlist:<path>`, создаёт ticket и шлёт `Incoming::Add` в channel; `vgd-gui::App` делает `Queue.add/start`.
3. Если desktop закрыт: browser `launch.html`/Spicetify открывает `vgd://add?url=...`; длинный tracks payload ждёт в `chrome.storage.session` и отправляется после `/ping`.
4. Повторный exe видит named mutex и `ipc::forward` передаёт URLs или `/show` первой копии. Порт поднимается до egui, поэтому ранние запросы не теряются.
5. `GET /status?t=N` агрегирует связанные `Queue.jobs` через `ticket_state`: queued/running/done/error; хранятся последние 300 tickets.

### Очередь → внешние процессы

- Workers не меняют UI напрямую: `Downloader` callbacks → `queue::Event` → channel → Windows `App.handle` или Android `Runner` listener → StateFlow/Compose/notification.
- `Downloader.run`: magnet/torrent→P2P; music/search/vgdlist→`music_dl`; остальное→video yt-dlp. `Settings::for_job` применяется при взятии Job worker'ом.
- Video: flat listing + archive filter → metadata JSON → enriched info JSON + temp file → download → `finish_video` (fps/subtitles/edit/rename id) → archive/source log.
- Архив и перекачка: новые записи видеоархива учитывают путь, режим «видео/звук» и целевое разрешение; старые записи без пути сохраняют прежнюю семантику. Музыкальный архив сверяется с подходящими файлами на диске; `.part`, пустые и сопутствующие файлы не считаются результатом. `JobOpts.force_redownload` позволяет перекачать; плановые подписки сохраняют дедупликацию по истории.
- Отмена: `CancelHandle` хранит PIDs активных yt-dlp/ffmpeg; Windows `taskkill /T /F`, Unix `kill` process group. P2P получает CancellationToken через watcher.
- Дедлайны музыки: `MusicStep` публикует в thread-local абсолютный дедлайн и отмену на время попытки источника; их читают HTTP-клиент (обрывает зависшее чтение), `media::command_output` (ffmpeg с `kill_tree`), декодирование fingerprint и desktop `web_agent` (VK/KHInsider). Ожидание вывода yt-dlp дополнительно ограничено 120 с без нового вывода; пауза закрывает активные HTTP-агенты и дерево процессов.
- P2P-кэш привязан к URL карточки: успех и окончательная отмена удаляют данные, пауза сохраняет их для resume, дубли URL делят одну запись; на Android при старте движка чистятся orphan-записи вне `android_queue.json`.
- Музыка сохраняется под `<out_dir>/Музыка` или в заданную папку, с выбранной раскладкой и расширением фактического кодека; рядом могут быть m3u8/lrc/source log. Подходящий WAV при выборе FLAC сжимается без потери качества; Android передаёт фактический MIME в MediaScanner/FileProvider.

### Музыкальный каскад

- `Track` содержит метаданные и, если резолвер нашёл исходный поток, `source`. **Средний** использует быстрый lossy-каскад; **Высокий** (по умолчанию) ищет настоящий FLAC сперва в быстрых каталогах, затем в P2P/архивах/шлюзе. Переход на lossy определяется `no_flac_action`; в «Высоком» явный MP3/Opus сразу направляет в lossy-каскад.
- **Hi-Res** сравнивает скачанные lossless-кандидаты по эффективной разрядности и частоте, проверяет пустые младшие биты и признаки апсэмпла. Поиск останавливается на настоящем 24-битном аудио от 88,2 кГц; временные файлы проигравших удаляются. Lossy возможен только как явно выбранный запасной вариант. **Свой** использует `accounts::source_order`; в строгом режиме исходный сервис проверяется на своей позиции в `music_order`.
- Автоматические пресеты определяют регион по исполнителю и названию: в lossy-каскаде для кириллицы Hitmoz идёт сразу после Яндекса при его доступности; в lossless-каскадах для CJK поднимается уже допущенный NetEase. `prefer_uncensored` отсекает очищенные версии и для кириллицы поднимает Soulseek и трекеры в lossless-каскадах; ручной порядок не переставляется.
- `accounts::netease_ready` проверяет наличие `MUSIC_U` или пригодных адресов Meting/NCMA в `VGD_NETEASE_GATEWAYS`, которую процесс читает один раз. Без настройки аудио пропускается до создания попытки. При двух настройках пул идёт первым, официальный API с `MUSIC_U` используется при промахе или отказе пула. Прямой каталог и запасной `.lrc` работают независимо: после LRCLIB NetEase напрямую ищет ID, проверяет настроенные шлюзы и может запросить текст в официальном API анонимно.
- Кандидаты проверяются по ISRC, длительности, названию и признакам нежелательных фитов/ремиксов/каверов (`allow_variants`). `verify_audio` управляет спектральной проверкой lossless и акустической сверкой. Эталон строится лениво один раз на трек: превью исходного сервиса (включая запрос по Spotify ID) → Deezer → iTunes → короткое окно исходного потока.
- Hi-Res турнир: кандидаты скачиваются в отдельную временную папку `.vgd-hires-<source>-<pid>-<n>` рядом с результатом; победитель переносится в целевую папку вместе с `.lrc` (существующий `.lrc` пользователя не перезаписывается), проигравшие удаляются. Нечитаемое аудио отличается от фейка и сохраняет причину ошибки. В шлюзе lossless мёртвый хост запоминается на весь трек, поэтому его алиасы не опрашиваются повторно.

### Библиотека: дозаполнение тегов и обложек

- GUI: «настройки → музыка → дозаполнить обложки и теги в папке» открывает выбор папки (старт — папка музыки, затем `out_dir`) и выполняет `media::retag_batch` в фоновой нити; строки прогресса идут в журнал, `Event::RetagDone` снимает блокировку. CLI: `vgd retag <файл|папка> [--dry-run] [--force]`.
- Для каждого `flac/mp3/m4a/opus` (рекурсивно, по сортировке) `probe_tags` читает теги через `ffmpeg -i`. Файл с обложкой и альбомом пропускается без `--force`. Недостающие исполнитель/название берутся из имени файла (`parse_filename_meta`), затем `music::retag_enrich` дозаполняет альбом, год, номер трека, ISRC и обложку (Spotify embed/oEmbed → Deezer → iTunes → MusicBrainz); упрощённый запрос повторяется только после промаха.
- `retag_file` пишет временный файл рядом и заменяет исходный, только если ffmpeg завершился успешно и файл непустой; звук копируется без перекодирования. Если muxer не принимает обложку, теги пишутся без неё. Временные файлы удаляются при ошибке/отмене; обложка проверяется по сигнатуре (jpg/png/webp) и размеру.

### Маршрутизация сети

- `ProxyMode` задаёт политику общего HTTP-клиента: прокси из окружения для всех хостов, только для списка `proxy_hosts` (домены и поддомены) или прямое подключение. yt-dlp использует собственные настройки прокси. У P2P есть настройка `p2p_socks`; в селективном режиме Soulseek сперва пробует прямой вход, при сбое использует SOCKS5 для сервера, а пиры и передачи остаются прямыми.
- Явно настроенный `p2p_socks` доступен и общему HTTP-клиенту через `net::set_configured_proxy`: если политика требует прокси, он выбирается первым. В режиме «авто по доменам» для публичных ресурсов Spotify (embed/oEmbed, превью `p.scdn.co`, картинки `i.scdn.co`/`spotifycdn.com`) при отсутствии env/системного прокси коротко пробуется локальный SOCKS5 `127.0.0.1:10808` — для TUN-сетей без экспортированных настроек; запросы аккаунта и API туда не направляются.
- Музыкальные вызовы yt-dlp для YouTube/YouTube Music используют `mweb,default` и опциональный `yt_po_token`. Антибот-ответ временно исключает YouTube из каскада на 15 минут; у пулов шлюзов свои интервалы.

### Аккаунты и WebView

- YouTube/SoundCloud/Bandcamp: `login.js` → worker → `GET /cookies?service` → при `wanted` `POST /cookies` → Netscape `accounts/<key>.txt` для yt-dlp или загрузчика сервиса. Origin Spotify для cookies запрещён.
- VK Windows: core `vk::search/by_id`→`WebView2Agent`→долгоживущий exe `--vk-agent`→WebView2 `vk.com/audio` + `vk_agent.js`; запрос `{rid,q,count}`/`{rid,ids}` stdin, ответ `{rid,items|error}` stdout; login использует тот же WebView2 data dir. Ожидания ответа и мьютекса ограничены дедлайном шага через `web_agent`.
- VK Android: Kotlin `VkAgent` реализует UniFFI `VkSearcher`, выполняет тот же JS в скрытом WebView.
- Spotify Android: `SpotifyAgent` реализует `SpotifyPlaylistPage` с `spotify_agent.js`; desktop full list обычно собирает extension/Spicetify.
- Yandex: desktop-диалог и Android (через UniFFI `yandexStart`/`yandexPoll`) показывают короткий код и ссылку подтверждения и опрашивают OAuth до истечения кода. Ядро сохраняет токен и получает raw URL для общего музыкального конвейера.

### Мост ПК ↔ Android

- При включении LAN-моста desktop принимает подключения телефона на порту `38517`. QR `vgd://pair?d=...` передаёт адреса ПК и одноразовый код на 120 секунд; `POST /pair` обменивает код на токен сопряжения для Bearer-авторизации.
- Android получает через `/lan/sync-bundle` пакет AES-256-GCM с разрешённым набором настроек источников, токенами и файлами аккаунтов. `/lan/add` отправляет ссылку в ту же очередь ПК, что обслуживает расширение; при недоступности ПК Share может поставить её в локальную очередь.

### Язык интерфейса

- Выбор `Settings.language` (`system` / `ru` / `en`) хранится локально. Desktop возвращает текущий `lang` в `GET /status`: worker расширения сохраняет его в `chrome.storage.local` для content scripts, Spicetify запрашивает при запуске. Без ответа приложения используется локаль браузера/Spotify или ранее сохранённое значение у content scripts.

### Конфиги и данные

`D = %APPDATA%\VeryGoodDownloader` на Windows; Android `D = filesDir/vgd` через `appinfo::init`.

- `D/settings.json` — общие Settings/Preset/Subscription, выбор темы/источников/аккаунтов; неизвестные JSON fields допустимы, defaults через serde.
- `D/topics.json` — категории/ключевые слова сортировки; `D/themes/` — свои темы (`<stem>.json` или пакеты `<id>/theme.json` + `<id>/assets/`), пример/гид и извлечённая инструкция; выбранная своя тема перечитывается GUI.
- `D/lists/*.json` — browser/Spicetify track lists и diag; ссылки `vgdlist:` валидны только локально.
- `D/accounts/{youtube,soundcloud,bandcamp}.txt` — Netscape cookies; `D/yandex_token.json` — OAuth; `D/webview2/`, `D/vk_state.json`, `D/khinsider_state.json` — данные WebView и статусы агентов.
- `D/update.json` — auto/beta/last_check/skip/known; `D/update/` — assets, portable unpack, `pending.json`, update/setup logs.
- `D/bin/yt-dlp.exe` — приоритетный обновлённый yt-dlp; `D/p2p/{soulseek,torrent}` — P2P caches; `D/extension/` — копия browser extension при установке из GUI.
- `D/android_queue.json` — только Android: сохранённая очередь; после восстановления Jobs ставятся на pause.
- В `Settings.out_dir`: `.ytdl_archive.txt` (ID видео, для новых записей также путь и целевая высота), `.ytdl_index.json` (channel aliases/index), `download_log.txt` (watch), `_откуда скачано.txt`; `.music_archive.txt` отдельно в папках музыкальной раскладки с поддержкой старого архива в корне папки музыки.
- Windows registry HKCU: `Software\Classes\vgd` protocol; `...\Run\VeryGoodDownloader` (`--background`) и `VeryGoodDownloader-Spotify` (`--spotify-repair`); Spicetify: `%LOCALAPPDATA%\spicetify`, `%APPDATA%\spicetify`.

## 4. Точки входа, флаги, сборка

### Бинарники

- `vgd-gui.exe` → в dist `Very Good Downloader.exe`: основной GUI/background process.
- `vgd.exe`: `vgd [URLs...]`, `vgd sync` (subscriptions для Task Scheduler), `vgd spotify` (install Spicetify), `vgd yandex` (OAuth login).
- `libvgd.so`: единственная Rust native library APK; Kotlin вызовы через generated UniFFI/JNA.

### GUI/CLI флаги

- GUI production: `--background` (трей без показа окна), `vgd://add?url=...` (тоже background), `vgd://show`, `--vk-login`, `--vk-agent`, `--khinsider-login`, `--khinsider-agent`, `--spotify-repair`.
- GUI dev/installer: `--page=settings|extension|log|subs`, `--search=...`, `--field=...`, `--disco=<Deezer artist id>`.
- CLI main: `-o/--out`, `-e/--edit none|h264|prores`, `--edit-only`, `--preset`, `-r/--max-height`, `-f/--max-fps`, `-c/--cookies`, `--sub-langs`, `--no-playlist`, `--no-subs`, `--no-thumb`, `--no-sort`, `--sort-existing`, `-y/--yes`, `-U/--update`, `--limit`, `--section`, `--audio`, `--split-tracks`, `--sponsorblock`, `--chapters`, `--music-format best|mp3|m4a|flac`, `--source-priority`, `--no-custom-source-priority`, `--no-substitutes`, `--no-verify`, `--watch [dir]`.
- Debug env: `VGD_ONLY_SOURCE=audius|ytmusic|soundcloud|youtube`; `VGD_UPDATE_URL=http(s)://.../releases`; `VGD_SKIP_ANDROID=1` для build script.

### Сборка/проверка

- Полный Windows release из корня: `powershell -ExecutionPolicy Bypass -File rust\build.ps1`.
  - `cargo build --release` → `rust/dist/VeryGoodDownloader/{Very Good Downloader.exe,vgd.exe,bin,extension}`.
  - Скачивает latest yt-dlp, ffmpeg essentials, deno; копирует extension; пытается Firefox XPI; Inno Setup если найден.
  - `release/`: Setup exe, portable zip, SHA256 sidecars, `РЕЛИЗ-<ver>.txt`; APK release добавляется при `android/keystore.properties`.
- Desktop dev: положить `yt-dlp.exe`, `ffmpeg.exe`, `deno.exe` в `rust/bin`; тесты `cd rust; cargo test --lib`. Иконки: `python rust/tools/generate_app_icons.py` (Pillow; `--check` — сверить без записи).
- Android debug: `cd android; .\gradlew.bat assembleDebug`; APK `app/build/outputs/apk/debug/app-debug.apk`; эмулятор ABI: `-Pvgd.abis=arm64-v8a,x86_64`.
- Android checks: `.\gradlew.bat lintDebug testDebugUnitTest`; Rust: `cargo test -p vgd-android`, `cargo ndk -t arm64-v8a check -p vgd-core -p vgd-android`.
- Firefox packaging/signing: `rust/firefox.ps1`; update test server: `rust/tools/update-mock.ps1` (Windows), `android/tools/update-mock.py` (Android).

## Быстрые правила изменений

- Новая общая логика загрузки/настроек/API → `core`; не добавлять туда GUI/WebView2/Windows-only dependencies.
- Изменение `Settings` обычно требует проверки defaults/serde, GUI, Android settings JSON/UniFFI и preset keys; `appinfo::init` должен остаться ранней Android инициализацией.
- Новый источник музыки: resolver/Track в `music.rs`, поиск/download и участие в пресетах в `music_dl.rs`, ключ/порядок/статус в `accounts.rs` + `Settings` и UI обеих платформ. Fingerprint/tagging остаются общими. P2P-источник дополнительно требует feature `p2p` (движок в `p2p/`).
- Desktop-UI: новые контролы и экраны — в `ui_kit.rs`/`settings_ui.rs`; инварианты дизайна в `docs/DESIGN_SYSTEM.md`; после смены фирменного знака запускать `rust/tools/generate_app_icons.py`.
- Новый внешний вход на Windows должен в итоге создать `Queue.Job`; не запускать собственный downloader из content script/UI thread.
- При изменении `vk_agent.js`/`spotify_agent.js` проверять обе платформы; при изменении `/add` payload — browser, Spicetify, `vgdlist`, tickets.
- Версию менять только в `rust/Cargo.toml`: desktop и Android release/update схема зависят от общего `v<version>` и строгих asset names.
