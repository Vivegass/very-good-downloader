# Changelog

Версии `1.18` и `1.19` отдельными релизами не публиковались: всё, что для них готовилось,
вошло в юбилейный **`2.0.0`**. Полный релиз-ноут для GitHub Releases (и окна «что нового»)
лежит в [docs/RELEASE_2.0.0.md](docs/RELEASE_2.0.0.md).

Versions `1.18` and `1.19` were never shipped as separate releases: everything prepared for them
landed in the anniversary **`2.0.0`**. The full release note for GitHub Releases (and the in-app
"what's new" window) lives in [docs/RELEASE_2.0.0.md](docs/RELEASE_2.0.0.md).

## [2.4.4] - 2026-12-28

- [RU / EN](docs/RELEASE_2.4.4.md) - Safer same-job retries, durable Telegram wait/review states, queue status corrections and source-audit fixes. Automated tests passed; live accounts/providers and installed application behavior were not covered by this source verification.

## [2.4.3] - 2026-12-27

- [RU / EN](docs/RELEASE_2.4.3.md) - Collection history, per-item outcomes, partial results and safe retry on Windows; browser extension 1.14.0 adds a request-status popup and permission-confirmed visible media-link inspector (copy only).

## [2.4.1] - 2026-12-25

- [RU / EN](docs/RELEASE_2.4.1.md) — Middle-click autoscroll on Windows, Spotify track list handling with mix splitting enabled, and localized service tooltips.

## [2.4.0] - 2026-12-23

- [RU / EN](docs/RELEASE_2.4.0.md) — Windows MCP server with 14 tools for video and music search, downloads and queue management. [Setup guide](docs/MCP.md#english)

## [2.3.3] - 2026-12-21

- [RU / EN](docs/RELEASE_2.3.3.md) — HTTPS pairing (scan the QR code again), Android sharing, queue recovery, safer file replacement, BitTorrent resume, subscription history and per-job proxy routing.

## [2.3.1] - 2026-12-13

### Русский

- **DeezLoad в Hi-Res.** Если каналы Telegram не дали подходящего файла, турнир проверяет FLAC от бота, в том числе в режиме «только бот». Проверенный 16-битный файл может победить, если нет более качественного кандидата.
- **Поиск в архивах Telegram.** Для запроса убираются хвосты ремастера и `feat.`; при сверке записи используются исходные теги. Исправлен пропуск треков, у которых гость указан в поле исполнителя.
- **Загрузка и журнал.** Параллельные поисковые запросы ограничены, очередь бота учитывает общий дедлайн, а при обрыве сокета загрузчик один раз повторяет оборванный блок. В журнале различаются канал, архив, избранное и DeezLoad, а также таймауты, обрывы и `FLOOD_WAIT`.

### English

- **DeezLoad in Hi-Res.** When Telegram channels have no suitable file, the shootout checks the bot's FLAC, including in bot-only mode. A verified 16-bit copy can win when no higher-quality candidate is available.
- **Telegram archive search.** Remaster and guest-credit suffixes are trimmed from search queries while matching still uses the original tags. Fixed missed tracks whose guest credit appears in the artist field.
- **Transfers and logs.** Concurrent searches are capped, the bot queue shares the source deadline, and an interrupted chunk is retried once on a socket disconnect. Logs identify channels, the archive, Saved Messages, and DeezLoad, and distinguish timeouts, disconnects, and `FLOOD_WAIT`.

## [2.3.0] - 2026-12-12

### Русский

- **Telegram как источник музыки на Windows и Android.** Подключите аккаунт по QR или номеру телефона, чтобы искать lossless в подборке каналов и в доступном аккаунту архиве. DeezLoad может найти FLAC, когда в каналах нет подходящего файла: VGD отправляет ссылку на трек, а при её отсутствии пробует найти запись в каталоге Deezer.
- **Настройка Telegram API.** Официальные сборки VGD содержат пару приложения. Если указать свои `api_id` и `api_hash` в настройках Telegram, VGD будет использовать их.
- **Быстрее выбирается лучший файл из Telegram.** VGD сначала читает заголовки FLAC, а затем скачивает версии, которые могут превзойти уже проверенный файл. Скачанное аудио по-прежнему проверяется на апсэмпл и завышенную разрядность.
- **Telegram и приём с телефона на Windows.** Добавлены статусы проверки облачного пароля и настройки DeezLoad. Исправлено скачивание файлов Telegram из другого дата-центра. Окно приёма с телефона больше не строит QR-код заново в каждом кадре.
- **Хранилище SQLite.** История загрузок, часть локальных кэшей и очередь Android переносятся в `vgd.db`. Данные из поддерживаемых старых файлов импортируются автоматически.

### English

- **Telegram as a music source on Windows and Android.** Sign in by QR code or phone number to search for lossless audio in curated channels and in the archive available to your account. DeezLoad can find FLAC when the channels have no match: VGD sends a track link and tries to resolve it through the Deezer catalog when none is provided.
- **Telegram API setup.** Official VGD builds include the app's API credentials. If you enter your own `api_id` and `api_hash` in Telegram settings, VGD will use those instead.
- **Faster quality selection for Telegram downloads.** VGD reads the FLAC headers first and then downloads versions that can beat the current verified file. Downloaded audio is still checked for upsampling and inflated bit depth.
- **Telegram and phone reception on Windows.** Added progress messages for cloud password verification and DeezLoad setup. Fixed Telegram file transfers from another data center. The phone reception screen no longer rebuilds the pairing QR code on every frame.
- **SQLite storage.** Download history, some local caches, and the Android queue now use `vgd.db`. Data from supported legacy files is imported automatically.

## [2.2.0] - 2026-12-11

### Русский

- **Движок тем v2 на Windows.** Тема теперь может быть пакетом: папка с `theme.json` и ресурсами в `assets/` — 9-slice рамки, свои шрифты (они приоритетнее встроенных), маскоты на верхней кромке (`perched`) и спрайт в углу главного экрана (`home_corner_sprite`). Пакет выбирается как `pack:<id>`, одиночный JSON — как `file:<id>`; старые темы и настройки читаются без миграции благодаря `#[serde(default)]`.
- **Примеры тем отдельными архивами.** Базовые установщики Windows и Android примеры не включают. Опциональные архивы: `theme-deltarune-friend.zip` — «Dark World [FRIEND]» (корневая папка `deltarune_friend`) и `theme-deltarune-castle-funk.zip` — «Castle Funk» (корневая папка `deltarune_castle_funk`).
- **Как установить.** Скачайте `theme-deltarune-friend.zip` или `theme-deltarune-castle-funk.zip` из Assets релиза v2.2.0 на GitHub, распакуйте архив и откройте `настройки` → вкладка `вид и обновления` → `оформление` → `свои темы` → `импорт…`; выберите `<id>/theme.json` (диалог принимает только JSON, рядом должна лежать папка `assets/`). Успешный импорт копирует тему в `%APPDATA%\VeryGoodDownloader\themes\` и сразу её включает. Другой способ: распакуйте папку `<id>` прямо в `%APPDATA%\VeryGoodDownloader\themes\` и выберите тему в селекторе `тема`.
- **Как сделать свою.** Скопируйте распакованную папку под новым id, измените отображаемое имя и пути в `theme.json`, замените `.ttf` и PNG в `assets`.

### English

- **Theme engine v2 on Windows.** A theme can now be a package: a folder with `theme.json` and resources under `assets/` — 9-slice frames, custom fonts (they take precedence over the built-in ones), mascots perched on the top edge (`perched`) and a home-screen corner sprite (`home_corner_sprite`). A package is selected as `pack:<id>`, a standalone JSON as `file:<id>`; existing themes and settings load without migration thanks to `#[serde(default)]`.
- **Example themes as separate archives.** The base Windows and Android installers don't include examples. Optional archives: `theme-deltarune-friend.zip` — "Dark World [FRIEND]" (root folder `deltarune_friend`) and `theme-deltarune-castle-funk.zip` — "Castle Funk" (root folder `deltarune_castle_funk`).
- **How to install.** Download `theme-deltarune-friend.zip` or `theme-deltarune-castle-funk.zip` from the v2.2.0 GitHub release Assets, extract the archive and open `settings` → `appearance & updates` tab → `appearance` → `custom themes` → `import…`; select `<id>/theme.json` (the file dialog accepts JSON only, and the `assets/` folder must sit next to it). A successful import copies the theme into `%APPDATA%\VeryGoodDownloader\themes\` and activates it immediately. Alternatively, extract the `<id>` folder directly into `%APPDATA%\VeryGoodDownloader\themes\` and pick the theme in the `theme` selector.
- **How to customize.** Copy the extracted folder under a new id, update the display name and paths in `theme.json`, and replace the `.ttf` and PNG files inside `assets`.

## [2.1.0] - 2026-12-10

### Русский

- **История источников.** Для каждого трека загрузчик запоминает, в каких каталогах его нет, где спектральная проверка выявила фейковый lossless и какое качество уже подтверждено. Это сокращает повторные запросы и загрузки в турнире Hi-Res. После HTTP 503 или таймаута источник проверяется снова; «скачивать заново» сбрасывает историю выбранного трека.
- **Покупки Bandcamp.** При включённом входе загрузчик учитывает коллекцию аккаунта. Для купленного трека, в том числе в составе альбома, Bandcamp проверяется первым в автоматических lossless-режимах. Платный некупленный релиз пропускается до запроса потока; после покупки он доступен без сброса истории. Ручной порядок источников сохраняется.

### English

- **Source history.** For each track, the downloader remembers confirmed catalog misses, fake lossless results and verified quality ranks. This avoids repeat searches and redundant Hi-Res downloads. Sources are tried again after HTTP 503 responses or timeouts; re-downloading clears the selected track’s history.
- **Bandcamp purchases.** When sign-in is enabled, automatic lossless modes try Bandcamp first for tracks in your collection, including tracks on purchased albums. Paid releases you do not own are skipped before requesting a stream. Buying the release later makes it eligible without clearing history. Custom source order is preserved.

## [2.0.0] - 2026-12-09

### Русский

#### Добавлено

- **Главный экран `Видео | Музыка`** и три объективных пресета качества музыки — `Средний`, `Высокий`, `Hi-Res` (плюс `Свой` при включённом собственном порядке источников). Пресеты откалиброваны на прогоне 100 реальных треков по всем источникам (`bench_100/`).
- **Турнир `Hi-Res` 24-bit**: опрос всех lossless-сетей, проверка младших бит PCM (`s32le`-детектор фейкового 24-bit padding) и ВЧ-спектра выше 23 кГц, ранжирование `24/192 > 24/96 > 16/44.1`, ранний выход на честных 24 битах при ≥ 88,2 кГц, автоматическая уборка временных файлов проигравших.
- **Шесть новых источников музыки** (всего 16): `Internet Archive` (только проверенные lossless-оригиналы, ±7 с, алиасы MusicBrainz), `KHInsider` (встроенный анти-Cloudflare WebView-агент, кеш состояния, паузы 1,2–2,0 с), `NetEase` (бесплатный FLAC-шлюз GD Studio, `br ≥ 740` + `fLaC`), `Звук` (прямой DRM-free FLAC по токену), `Bandcamp` ($0 и купленные FLAC, синхронизация кук), `Hitmoz` (мгновенный MP3 из коробки, четыре зеркала).
- **Нативная поддержка `Torznab` (Prowlarr / Jackett)** в интерфейсе ПК и Android: адрес, API-ключ, несколько эндпоинтов, кнопка «проверить» с caps-проверкой, override через `VGD_TORZNAB_URL` / `VGD_TORZNAB_KEY`; опциональный DHT-фоллбэк (BitSearch).
- **Виртуальная нарезка `CUE + FLAC/WV/APE`** на лету через P2P Range-стриминг: скачивается только сам CUE (до 4 МБ), дальше — нужный фрагмент образа; кодировки UTF-8 / Windows-1251 / Shift-JIS; длительность ±3 с.
- **Авто-упаковка `WAV → FLAC`** без изменения разрядности и частоты.
- **Лаборатория честности звука**: спектральный анти-фейк FLAC/WAV (2–3 окна по 4 с, FFT 8192, поиск «кирпичной стены» 14,5–20,5 кГц) и универсальный кэшируемый акустический `fingerprint` с каскадом эталонов `Spotify Embed / Bandcamp / SoundCloud → Deezer → iTunes → ленивый нативный поток ВК/Яндекс`.
- **Строгий фильтр непрошеных фитов, ремиксов и каверов** с опцией «фиты, ремиксы и каверы» (`allow_variants`).
- **Языковой буст каскада** (`Кириллица / CJK / Global`) и режим **«Оригинал без цензуры»** для русскоязычных релизов (`prefer_uncensored`).
- **Селективный прокси по доменам** (`proxy_mode`: `auto_selective` / `global` / `direct`, `proxy_hosts`): прямой P2P для пиров Soulseek и РФ-сервисов, прокси для YouTube / SoundCloud / Spotify / Deezer / archive.org / KHInsider / Bandcamp; отдельный SOCKS5 для P2P (`p2p_socks`).
- **`mweb`-профиль YouTube** и опциональный `yt_po_token`.
- **Circuit Breakers** для пулов шлюзов (20 мин после двух сбоев), YouTube (15 мин при анти-бот ответе или двух медленных поисках) и NetEase (5 мин после трёх сбоев).
- **LAN QR-мост «ПК ↔ Android» (`vgd://pair`)**: одноразовый код на 120 с, `AES-256-GCM` (ключ `SHA-256(токен)`, 12-байтный nonce, AAD `vgd-lan-sync-v1`), перенос 16 настроек и 5 файлов аккаунтов, сканирование обычной системной камерой, встроенный сканер, кнопка «Отправить на ПК» в меню «Поделиться» Android.
- **Умный архив и перекачка**: архив сверяется с диском, удалённые файлы и сменившийся формат/разрешение скачиваются заново без ложной блокировки, тумблер «Скачивать заново» (`force_redownload`).
- **Android 15+**: фоновая служба на `specialUse` с подтипом `long_running_user_initiated_media_and_p2p_transfers` и `WorkManager`-эстафетой `download-recovery` (снят 6-часовой лимит `dataSync`).
- **Защита лимитного трафика**: обновления не качаются по мобильному интернету («Дождаться Wi-Fi» / «Скачать сейчас»), подписки проверяются только по Wi-Fi (`mobile_data_saver`).
- **Полная локализация `Русский / English`** с мгновенным переключением на лету на ПК, Android, в расширении браузера и Spicetify (`language`: `system` / `ru` / `en`; словарь — 2 355 строк).
- **Интерактивная шпаргалка по источникам**: плашка «источники: готовы X из Y», кнопка `? гид`, модальное окно на ПК и `MusicGuideSheet` на Android.
- Вход в Яндекс Музыку по коду устройства прямо из программы; строка аккаунта Bandcamp; открытие `chrome://extensions` через реестр App Paths и поддержка Brave.

#### Изменено

- Порядок источников по умолчанию перестроен по данным бенчмарка: `yandex → vk → netease → soulseek → soundcloud → youtube → ytmusic → ia → trackers → audius → deezer → hires → bandcamp`.
- Пресет `Высокий` разделён на эшелоны: «спринтеры» FLAC (Яндекс, Звук, Deezer, NetEase, Bandcamp) и «тяжеловесы» (Soulseek, Internet Archive, KHInsider, трекеры, Hi-Res шлюз); трекеры подключаются к `Высокому` только при настроенном Torznab.
- Расширение браузера: версия `1.13.0` (своя линия версий, программа её не сверяет).
- Интеграции (расширение + Spicetify) живут во вкладке «вид и обновления»; шапка «вход в сервисы» — одной строкой.

#### Исправлено

- Spotify: исполнитель берётся из шапки альбома/страницы исполнителя, плашки-рубрики карточек не попадают в имя трека.
- Витрины SoundCloud (extension + ipc + music) отсеиваются; обложки `spotify:image` приводятся к HTTPS 640px; ленивый `preview_url` по id Spotify работает до Deezer и iTunes.
- P2P: цельные CUE-образы в выдаче Soulseek опускаются вниз, докачка CUE идёт по `read_exact`, MIME для WV/APE корректен.
- Android: `GuideBanner` принимает `u32` из UniFFI как `Int`.

#### Совместимость

- Старые `settings.json` читаются без миграции: новые источники дописываются в конец `music_order`, устаревший `p2p_enabled` игнорируется, `lan_*` и `language` не попадают в пресеты и LAN-бандл.
- Схема релизов прежняя: тег `v2.0.0`, ассеты `VeryGoodDownloader-Setup-2.0.0.exe`, `VeryGoodDownloader-2.0.0-portable.zip`, `VeryGoodDownloader-android-2.0.0-arm64.apk` + `.sha256` к каждому; `versionCode` Android = 20000.
- Проверка: `cargo test --workspace` — 0 падений (ядро 360, ПК 29 + 1, Android-обёртка 8, doc-тест 1); `cargo check --release` — успешно.

### English

#### Added

- **`Video | Music` home screen** and three objective music quality presets — `Medium`, `High`, `Hi-Res` (plus `Custom` when your own source order is enabled). The presets are calibrated on a 100-track run across every source (`bench_100/`).
- **`Hi-Res` 24-bit tournament**: polls every lossless network, verifies low PCM bits (`s32le` fake 24-bit padding detector) and the spectrum above 23 kHz, ranks `24/192 > 24/96 > 16/44.1`, exits early on genuine 24-bit at ≥ 88.2 kHz, and cleans up every loser's temporary files automatically.
- **Six new music sources** (16 in total): `Internet Archive` (verified lossless originals only, ±7 s, MusicBrainz aliases), `KHInsider` (built-in anti-Cloudflare WebView agent, cached state, 1.2–2.0 s pacing), `NetEase` (free GD Studio FLAC gateway, `br ≥ 740` + `fLaC`), `Zvuk` (direct DRM-free FLAC with a token), `Bandcamp` ($0 and purchased FLAC, cookie sync), `Hitmoz` (instant MP3 out of the box, four mirrors).
- **Native `Torznab` (Prowlarr / Jackett) support** in the desktop and Android UI: URL, API key, multiple endpoints, a "check" button running a caps probe, override via `VGD_TORZNAB_URL` / `VGD_TORZNAB_KEY`; optional DHT fallback (BitSearch).
- **Virtual `CUE + FLAC/WV/APE` slicing** over P2P Range streaming: only the CUE itself (up to 4 MB) is fetched, then just the needed section of the image; UTF-8 / Windows-1251 / Shift-JIS encodings; duration ±3 s.
- **Automatic `WAV → FLAC` packing** with no change to bit depth or sample rate.
- **Audio honesty lab**: spectral anti-fake for FLAC/WAV (2–3 windows of 4 s, FFT 8192, brickwall scan across 14.5–20.5 kHz) and a universal cached acoustic `fingerprint` with the reference cascade `Spotify Embed / Bandcamp / SoundCloud → Deezer → iTunes → lazy native VK/Yandex stream`.
- **Strict filter for unrequested features, remixes and covers** with the "features, remixes and covers" option (`allow_variants`).
- **Language boost of the cascade** (`Cyrillic / CJK / Global`) and **"Uncensored original"** mode for Russian-language releases (`prefer_uncensored`).
- **Per-domain selective proxy** (`proxy_mode`: `auto_selective` / `global` / `direct`, `proxy_hosts`): direct P2P for Soulseek peers and Russian services, proxy for YouTube / SoundCloud / Spotify / Deezer / archive.org / KHInsider / Bandcamp; a separate SOCKS5 for P2P (`p2p_socks`).
- **YouTube `mweb` profile** and an optional `yt_po_token`.
- **Circuit breakers** for gateway pools (20 min after two failures), YouTube (15 min on an anti-bot response or two slow searches) and NetEase (5 min after three failures).
- **LAN QR bridge PC ↔ Android (`vgd://pair`)**: a 120-second one-time code, `AES-256-GCM` (key `SHA-256(token)`, 12-byte nonce, AAD `vgd-lan-sync-v1`), transfer of 16 settings and 5 account files, scanning with the stock system camera, a built-in scanner, and a "To PC" button in the Android share menu.
- **Smart archive and re-downloading**: the archive is reconciled with the disk, deleted files and changed formats/resolutions are re-downloaded without false blocking, plus a "Download again" toggle (`force_redownload`).
- **Android 15+**: the background service moves to `specialUse` with the subtype `long_running_user_initiated_media_and_p2p_transfers` and a `WorkManager` relay `download-recovery` (the 6-hour `dataSync` cap is lifted).
- **Metered-network protection**: updates don't download over mobile data ("Wait for Wi-Fi" / "Download now"), subscriptions are checked on Wi-Fi only (`mobile_data_saver`).
- **Full `Русский / English` localization** with instant live switching on desktop, Android, the browser extension and Spicetify (`language`: `system` / `ru` / `en`; a 2,355-string dictionary).
- **Interactive source cheat-sheet**: a "sources: X of Y ready" banner, a `? guide` button, a modal on desktop and `MusicGuideSheet` on Android.
- Yandex Music device-code sign-in right in the app; a Bandcamp account row; opening `chrome://extensions` via the App Paths registry and Brave support.

#### Changed

- The default source order was rebuilt from benchmark data: `yandex → vk → netease → soulseek → soundcloud → youtube → ytmusic → ia → trackers → audius → deezer → hires → bandcamp`.
- The `High` preset is split into echelons: FLAC "sprinters" (Yandex, Zvuk, Deezer, NetEase, Bandcamp) and "heavyweights" (Soulseek, Internet Archive, KHInsider, trackers, Hi-Res gateway); trackers join `High` only when Torznab is configured.
- Browser extension version `1.13.0` (its own version line; the app never validates it).
- Integrations (extension + Spicetify) live in the "appearance and updates" tab; the "sign in to services" header is a single row.

#### Fixed

- Spotify: the artist now comes from the album/artist header, and card rubric badges no longer leak into the track artist.
- SoundCloud showcase links (extension + ipc + music) are filtered out; `spotify:image` covers are converted to HTTPS 640px; the lazy `preview_url` by Spotify id works before Deezer and iTunes.
- P2P: whole CUE images are pushed down in Soulseek results, CUE resume uses `read_exact`, and WV/APE MIME types are correct.
- Android: `GuideBanner` accepts the UniFFI `u32` as `Int`.

#### Compatibility

- Old `settings.json` files load with no migration: new sources are appended to `music_order`, the deprecated `p2p_enabled` is ignored, and `lan_*` / `language` never enter presets or the LAN bundle.
- The release scheme is unchanged: tag `v2.0.0`, assets `VeryGoodDownloader-Setup-2.0.0.exe`, `VeryGoodDownloader-2.0.0-portable.zip`, `VeryGoodDownloader-android-2.0.0-arm64.apk` with a `.sha256` next to each; Android `versionCode` = 20000.
- Verification: `cargo test --workspace` — 0 failures (core 360, desktop 29 + 1, Android wrapper 8, 1 doc-test); `cargo check --release` — clean.

## [1.18.0] - 2026-12-03

### Добавлено

- **Anti-Fake FLAC**: спектральная проверка скачанных `.flac` (три окна по 4 секунды, БПФ 8192) отсеивает апскейлы из MP3/AAC по «brickwall»-срезу верхних частот; фейковый файл удаляется, а поиск продолжается на следующем источнике. Тумблеры на ПК и Android, включено по умолчанию; тихие акустические записи не признаются фейком. Настройка `music_anti_fake_flac`.
- **Трекеры: Nyaa и Torznab.** Индексатор Nyaa (три запасных зеркала) с приоритетом lossless-раздач и отсеиванием раздач без сидов; клиент Torznab (Jackett/Prowlarr) через `VGD_TORZNAB_URL`/`VGD_TORZNAB_KEY` опрашивается первым. Слабая выдача расширяется алиасами MusicBrainz (кандзи, кириллица, ромадзи) с бережным лимитом запросов.
- **Источник `deezer` — Deezer без входа.** Пул публичных ARL-токенов сам находит, проверяет и обновляет токены (кеш на 12 часов, потерявшие права выбрасываются; фиды — rentry и Telegram-канал Firehawk, опрос не чаще раза в 10 минут, чтобы недоступный фид не тормозил каждый трек); FLAC, иначе MP3 320, расшифровка потока на лету (MD5 + Blowfish). Кандидат сперва ищется по ISRC, затем по названию. Для гарантированного FLAC — настройка `deezer_arl`: свой токен аккаунта (поле на ПК и Android, валидируется один раз и кешируется).
- **Источник `hires` — Hi-Res шлюз (Tidal/Qobuz) без входа.** Только настоящий lossless: 24-бит раньше 16-бит, кодек и сигнатура `fLaC` проверяются, AAC/MP3 отклоняются; в mp3-режиме источник пропускается. Пул инстантов с нарастающими кулдаунами и переходом на запасные; свой список — `VGD_LOSSLESS_GATEWAYS`.
- **Шлюзы обновляются сами.** Встроенный список адресов пополняется из машиночитаемых фидов сообщества (официальный JSON Monochrome, не чаще раза в сутки); поддержаны оба поколения диалекта — новое Monochrome (`search/?s=`, `search/?i=`, `trackManifests/`, обёртка `data`) и прежнее hifi-api. Список из `VGD_LOSSLESS_GATEWAYS` по-прежнему строгий override.
- Список источников звука расширен до 10: `deezer` и `hires` участвуют в обычном порядке, строгом пользовательском списке и перетаскивании наравне с остальными.

### Изменено

- Проверка спектра выполняется и для P2P-результатов (Soulseek, трекеры), и для прямых источников; ошибка ffmpeg не выбрасывает файл — проверка просто пропускается.
- **Журнал честнее:** Deezer, Hi-Res шлюз и P2P пишут причину отказа первой строкой; при lossy-формате одна строка поясняет, почему soulseek/трекеры/hi-res не участвуют (они отдают только lossless).
- **Расширение Spotify:** плашки-рубрики карточек («Клип», «Видео», «Clips») не попадают больше в исполнителя трека.
- Настройки ПК: убраны информационные карточки «deezer и hi-res шлюз» и «soulseek и трекеры» — статусы источников видны в списке приоритетов.

## [1.16.0] - 2026-11-30

### Добавлено

- Новый режим **«Свой порядок источников»** для музыки: программа строго следует составу и порядку пользовательского списка, позволяет отключать отдельные источники и менять их местами стрелками ↑/↓.
- Настройки `custom_source_priority` и `music_order` работают в пресетах и параметрах отдельных ссылок.
- CLI: `--source-priority vk,yandex,ytmusic,soundcloud,audius,youtube,soulseek,trackers` и `--no-custom-source-priority`.
- На Android magnet-ссылки принимаются через ручной ввод, «Поделиться», `ACTION_VIEW` и буфер обмена; FLAC сохраняются в выбранную папку загрузок.
- В Android-настройках доступны Soulseek, трекеры, их порядок и параметры Soulseek (логин, пароль, входящий порт).

### Изменено

- Авторизация в VK, Яндекс Музыке или YouTube Music больше не поднимает источник выше пользовательского порядка в строгом режиме.
- Прямые ссылки VK, SoundCloud и YouTube Music не обходят пользовательский список: исходный сервис проверяется только на назначенной позиции.
- Недоступные источники безопасно пропускаются без изменения порядка остальных.
- P2P-источники Soulseek и трекеры включены по умолчанию в сборках для ПК и Android; отдельный переключатель P2P удалён.
- Старое значение `p2p_enabled` сохраняется для совместимости, но больше не влияет на поведение.
- Поиск P2P по-прежнему ограничен форматами **FLAC** и **«Как есть»**.
- При выборе **FLAC** принудительное перекодирование выполняется только для lossless-источников. Opus, AAC/M4A и MP3 сохраняются в исходном формате без пережатия, включая нарезку треков со стрим-копированием и правильным расширением файла.
- Подпись настройки **FLAC** на Android уточнена: lossless сохраняется как FLAC, а lossy остаётся в оригинальном формате; упоминание недоступного на Android P2P убрано.

### Удалено

- Интеграция **Odesli / song.link** полностью удалена из ядра, desktop-интерфейса и подсказок.
- Для Amazon Music, Qobuz, Звука и похожих сервисов временно используется ввод «исполнитель — название» или список, переданный расширением браузера.

### Исправлено

- Повторяющиеся источники в пользовательском списке больше не обрабатываются дважды.
- Неизвестные ключи в `music_order` безопасно игнорируются.
- Неполный сохранённый список не включает строгий режим случайно: при первом включении используется текущий полный порядок источников.
- P2P-кэш привязан к URL активных карточек: после успеха и окончательной отмены он удаляется, при паузе сохраняется для resume, а при удалении Running-карточки очистка ждёт завершения рабочей нити. При запуске движка на Android удаляются orphan-кэши, отсутствующие в `android_queue.json`.
- На Android DHT в `librqbit` работает в памяти без persistent-каталога: устранена ошибка запуска P2P-сессии `cannot determine project directory for com.rqbit.dht`.
- Поиск FLAC на трекерах использует запрос «исполнитель + альбом» с fallback на «исполнитель + название». Выбранная раздача открывается потоково и сохраняется через локальный Hyper loopback и нативный `libffmpeg` со стрим-копированием, проверкой сигнатуры FLAC и очисткой P2P-кэша.
- Одинаковые имена FLAC из разных каталогов одной magnet-раздачи больше не перезаписывают друг друга.
- Spotify: при сборе плейлистов и альбомов больше не захватываются треки из блока рекомендаций; локальные файлы, музыкальные клипы и регионально недоступные треки сохраняются с метаданными и передаются на поиск по названию даже без Spotify ID. Общий размер списка определяется по исходному ответу API, а DOM-сбор ограничивается основным содержимым и фактическим количеством позиций.
- Музыкальные треки больше не пропускаются только из-за записи в `.music_archive.txt`: при отсутствии аудиофайла на диске запись удаляется, а трек скачивается повторно.
- Незавершённые `.part`, сопутствующие `.lrc` и аудиофайлы нулевого размера не считаются успешно скачанными треками.
- Проверка поддерживает локальный и legacy root-архивы, разные аудиоформаты и имена файлов с числовым префиксом или без него.
- При выборе **FLAC** для lossy-источника больше не создаётся фиктивный `.flac`: итоговый файл сохраняет фактические кодек и расширение.
- Теги и обложки корректно вшиваются через FFmpeg в `.opus` и `.m4a`, в том числе мобильным `libffmpeg`, без ошибок контейнера.
- На Android `MediaScanner` получает реальные пути итоговых файлов, а `FileProvider` отдаёт корректные MIME-типы: `audio/ogg` для `.opus` и `.ogg`, `audio/mp4` для `.m4a`, `audio/mpeg` для `.mp3` и `audio/flac` для `.flac`.

### Совместимость

- Старые `settings.json` загружаются без миграции и ошибок; устаревшее `odesli_key` игнорируется.
- Android-обёртка UniFFI сохраняет внешний API; схемы `settings.json` и `android_queue.json` не изменены.
- Актуальная проверка: `cargo test -p vgd-core --features p2p` — 96 успешно, 6 пропущено; `cargo test -p vgd-core` — 80 успешно, 5 пропущено; `cargo test -p vgd-android` — 4 успешно, 2 пропущено.
- `cargo ndk -t arm64-v8a check -p vgd-core -p vgd-android` и полная сборка debug APK для `arm64-v8a` и `x86_64` успешны.
- Android: `testDebugUnitTest` — 32 теста, из них 23 успешно и 9 намеренно пропущенных повторов диалога в других стилях; `lintDebug` — успешно.
- Живая проверка на desktop: при выборе FLAC получены настоящие `.opus` и `.m4a` с исходными кодеками, тегами и обложками.
- Живая проверка на эмуляторе **Pixel 6**: при выборе FLAC реально скачан `.opus`; мобильный `libffmpeg` обработал Opus и M4A с тегами и обложками, `MediaStore` проиндексировал фактический файл, а внешний плеер открыл его через `FileProvider` с MIME `audio/ogg`.
- Повторная живая проверка на **Pixel 6**: magnet прошёл запуск, паузу, resume и завершение с получением 10 FLAC; трекерный FLAC скачан через Hyper loopback и `libffmpeg`, временные P2P-данные удалены после Done. В `adb logcat` не обнаружены Rust-паники, падения `libvgd.so`, ошибки P2P-сокетов или отказы доступа к хранилищу; остаются лишь неблокирующие предупреждения SELinux о чтении системных свойств.
