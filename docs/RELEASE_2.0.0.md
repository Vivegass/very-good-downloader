# Very Good Downloader 2.0.0

> **Русский** · [English](#english)
>
> Один релиз для Windows и Android. Тег `v2.0.0`.
> Версии `1.18` и `1.19` отдельными релизами не выходили — всё, что для них готовилось, входит сюда.

---

## Русский

Юбилейный релиз. Very Good Downloader перестал быть «качалкой с YouTube» и стал станцией: **видео** до 4K/AV1 и **музыка** из 16 источников с проверкой честности звука — на едином Rust-ядре для Windows и Android. Без подписок, без рекламы, без регистрации.

### Главное

- **Новый главный экран `Видео | Музыка`** и три объективных пресета качества — `Средний`, `Высокий`, `Hi-Res` (плюс `Свой`, если включён собственный порядок источников). Пресеты откалиброваны не на вкусе, а на прогоне 100 реальных треков по всем источникам.
- **Турнир `Hi-Res` 24-bit**: программа опрашивает все lossless-сети, у каждого кандидата проверяет младшие биты PCM и ВЧ-спектр выше 23 кГц, ранжирует `24/192 > 24/96 > 16/44.1` и оставляет лучший реальный мастер.
- **16 музыкальных источников** вместо 10: добавились Internet Archive, KHInsider, NetEase, Звук, Bandcamp и Hitmoz. Плюс нативный Torznab (Prowlarr/Jackett) в интерфейсе и виртуальная нарезка цельных образов `CUE + FLAC/WV/APE` по P2P без выкачивания всего диска.
- **Лаборатория честности звука**: спектральный анти-фейк FLAC/WAV и универсальный кэшируемый акустический отпечаток с каскадом эталонов.
- **Мост ПК ↔ Android по QR** (`vgd://pair`): зашифрованный перенос всех аккаунтов, кук и настроек за один скан.
- **Полная локализация `Русский / English`** с мгновенным переключением на лету — ПК, Android, расширение браузера, Spicetify.

### Новый главный экран и пресеты

Переключатель `Видео | Музыка` стоит рядом с полем ввода. Ссылка на музыкальный сервис или запрос с пробелом сами переключают режим — обратно программа не возвращает, пока вы не выберете вручную.

| Пресет | Что делает | Скорость |
|---|---|---|
| **Средний** | нативный lossy без перекодирования (MP3/AAC/Opus), без ожидания P2P | ~4–8 с на трек |
| **Высокий** (по умолчанию) | честный FLAC: сначала «спринтеры» (Яндекс, Звук, Deezer, NetEase, Bandcamp), затем «тяжеловесы» (Soulseek, Internet Archive, KHInsider, трекеры, Hi-Res шлюз) | ~7–12 с на трек |
| **Hi-Res** | турнир реальной разрядности 24-bit, строго без lossy | дольше, но это окупается |
| **Свой** | ваш порядок источников из «настройки → музыка и источники» | как настроите |

Пресет зажимает несовместимые опции: `Hi-Res` не даст выбрать MP3 и включит «пропускать, если честного FLAC нет», `Средний` — наоборот. Карточки параметров музыки — формат файла, `.lrc`, «микс → отдельные треки», «скачивать заново», «если нет FLAC», «проверка звука и спектра», «фиты, ремиксы и каверы», «оригинал без цензуры», структура папки — действуют только на ссылки, добавленные сейчас, и не трогают общие настройки.

### Турнир `Hi-Res` 24-bit

Пресет `Hi-Res` — не «попросить 24 бита у первого попавшегося шлюза», а честное соревнование:

1. Порядок опроса строится по вероятности настоящего Hi-Res: Hi-Res шлюз → Звук → NetEase → Bandcamp → Deezer → Яндекс (только FLAC-кандидаты) → Soulseek (широкое окно, до 20 кандидатов) → Internet Archive → KHInsider → трекеры (включая CUE-образы).
2. Каждый скачанный кандидат проходит анти-фейк спектра, сверку по звуку и измерение разрядности.
3. **Детектор фейкового 24-bit**: середина трека декодируется в `s32le` по всем каналам без микширования. Если младшие 16 бит всех сэмплов нулевые — это не 24 бита, а 16-битный PCM с padding'ом, и файл получает ранг 16-битного.
4. **Проверка ВЧ-спектра**: 8192-точечный FFT с окном Ханна; энергия выше 23 кГц сравнивается с полосой 16–20 кГц. Если разница ниже −55 дБ — это апсэмпл, а не мастер.
5. Ранги: `4` — честные 24 бита при ≥ 88,2 кГц (не апсэмпл), `3` — 24 бита при 44,1/48 кГц, `2` — 16 бит при ≥ 88,2 кГц, `1` — 16 бит при 44,1/48 кГц. Как только найден кандидат ранга 4, турнир останавливается; источники, которые не могут дать лучше, отсекаются заранее.
6. Временные файлы всех проигравших удаляются автоматически — при успехе, ошибке, отмене и даже панике потока.

На бенчмарке из 100 треков источники отдали разное качество в **53 случаях** — именно там турнир окупается. Реальный Hi-Res 24-bit нашёлся у Soulseek (1,7 %) и Internet Archive (3,3 % от попыток).

### Каскад из 16 источников

| Источник | Что даёт | Как подключается |
|---|---|---|
| VK | mp3 320, поиск от аккаунта | вход в программе или расширение |
| Яндекс Музыка | FLAC со входом | OAuth device-code прямо в программе |
| YouTube Music | AAC 256 с Premium | вход |
| SoundCloud | нативный поток, Go+ | вход / куки |
| Audius | mp3 320 без входа | из коробки |
| YouTube | запасной вариант | из коробки |
| Soulseek | FLAC, P2P | логин и пароль |
| Трекеры | FLAC, magnet | из коробки; Torznab — по настройке |
| Deezer | FLAC / MP3 320 | пул публичных ARL или свой токен |
| Hi-Res (Tidal/Qobuz) | только настоящий lossless | шлюзы сообщества, автообновление |
| **KHInsider** | FLAC саундтреков | анти-Cloudflare агент, встроен в программу |
| **Internet Archive** | оригинальные FLAC-раздачи | из коробки |
| **NetEase** | бесплатный FLAC-шлюз | из коробки |
| **Звук** | прямой FLAC | токен аккаунта |
| **Bandcamp** | $0 и купленные FLAC | из коробки; платное без покупки отсекается за секунды |
| **Hitmoz** | мгновенный MP3 | из коробки, четыре зеркала |

Что нового по существу:

- **Internet Archive** — только проверенные lossless-оригиналы и их деривативы, длительность ±7 с, мусорные коллекции (78rpm, librivox, подкасты) отсеяны, при слабой выдаче запрос расширяется латинскими алиасами MusicBrainz.
- **KHInsider** — Cloudflare проходится скрытым WebView-агентом: на ПК это отдельный процесс `--khinsider-agent`, на Android — встроенный WebView. Состояние проверки кешируется, перед каждым живым запросом программа ждёт 1,2–2,0 с, альбомы и выдача кешируются.
- **NetEase** — основной бэкенд GD Studio Music API: поток принимается только при `br ≥ 740` и сигнатуре `fLaC`, таймаут 8 с без повторов. Свой `MUSIC_U` и список шлюзов — резерв.
- **Звук** — прямой DRM-free FLAC по токену, поиск по ISRC, затем по «артист + название» с допуском ±2 с.
- **Bandcamp** — кука `identity` синхронизируется расширением; бесплатные релизы отдают FLAC без входа, платные без покупки не скачиваются вообще (без загрузки превью).
- **Hitmoz** — мгновенный MP3 без входа: поиск 5 с, четыре зеркала, жёсткое окно ±4 с, файлы короче 45 с при треке длиннее минуты отбраковываются как превью.
- **Torznab (Prowlarr / Jackett)** — теперь в интерфейсе: адрес и API-ключ (несколько эндпоинтов через запятую или перевод строки), кнопка «проверить» с caps-проверкой, переменные `VGD_TORZNAB_URL` / `VGD_TORZNAB_KEY` как полный override. Опциональный DHT-фоллбэк через BitSearch.
- **Нарезка `CUE + FLAC/WV/APE` на лету** — программа скачивает из раздачи только сам CUE (до 4 МБ), находит нужный трек по названию, исполнителю и длительности (±3 с) и стримит **только нужный фрагмент образа** через P2P Range-сервер. Диск целиком не выкачивается. Кодировки CUE: UTF-8, Windows-1251, Shift-JIS.
- **Авто-упаковка `WAV → FLAC`** — если скачан WAV, а вы просили FLAC, программа пакует его без изменения разрядности и частоты.

### Лаборатория честности звука

**Анти-фейк спектра.** Каждый lossless-файл проверяется на «кирпичную стену» — срез верхних частот, типичный для апскейла из MP3/AAC: 2–3 окна по 4 секунды из середины трека, FFT 8192, поиск ступеньки в диапазоне 14,5–20,5 кГц. Фейк удаляется, и поиск продолжается на следующем источнике. Тихие акустические записи фейком не признаются; если проверка не смогла выполниться, файл остаётся.

**Акустический отпечаток.** Моно 11 025 Гц → FFT 2048 с шагом 512 → 24 логарифмические полосы 200–4000 Гц → корреляция спектрограмм по всем сдвигам. Эталон (30 с) строится один раз на трек и кешируется, включая отрицательный результат; порог совпадения 50 % (45 % для разрешённых вариантов). Сверка стоит около 0,7 с на трек.

Каскад эталонов: превью самого сервиса (Spotify Embed, Bandcamp, SoundCloud из расширения) → ленивый Spotify по id → Deezer → iTunes → ленивый нативный поток ВК / Яндекса / SoundCloud. Нет эталона — файл не бракуется.

**Строгий фильтр вариантов.** По умолчанию непрошеные фиты (`with`, `feat`, `ft`, `featuring` — только как отдельные слова), ремиксы и каверы отбрасываются до скачивания, как и цензурные версии. Тумблер «фиты, ремиксы и каверы» разрешает их, если вам так нужно.

### Умная маршрутизация и реалии сети

- **Языковой буст каскада.** Для кириллических треков Bandcamp и KHInsider уходят в конец, а в lossy-цепочке Hitmoz встаёт перед ВК и Яндексом; для CJK первым идёт NetEase, а KHInsider — сразу после Soulseek; латиница идёт по базовому порядку. Собственный порядок источников буст не трогает — он остаётся истиной в последней инстанции.
- **Режим «Оригинал без цензуры».** Для русскоязычных релизов: версии с пометками `clean`, `censored`, `radio edit` отсеиваются, а заливки после 2026-05-01 без пометки `uncensored` / «без цензуры» пропускаются. В P2P Soulseek поднимает такие раздачи выше, а для кириллицы Soulseek и трекеры встают над Яндексом и Звуком.
- **Селективный прокси по доменам.** Три режима: «авто по доменам» (по умолчанию), «весь трафик», «напрямую». В автоматическом режиме через прокси идут только YouTube, SoundCloud, Spotify, Deezer, archive.org, KHInsider и Bandcamp; Яндекс, ВК, Звук, зеркала Hitmoz и шлюз NetEase — всегда напрямую, даже если попали в ваш список. Пиры Soulseek и BitTorrent ходят через отдельный SOCKS5.
- **YouTube `mweb`-профиль** (`player_client=mweb,default`) и опциональный `po_token`.
- **Circuit Breakers.** Пулы шлюзов (Deezer, Hi-Res, NetEase) закрываются на 20 минут после двух подряд сбоев; YouTube замораживается на 15 минут при анти-бот ответе или двух медленных поисках дольше 15 с — и каскад сразу идёт дальше, не тратя время. Свежие куки YouTube сбрасывают заморозку.

### Мост ПК ↔ Android по QR

На ПК: «настройки → аккаунты и доступ → мост с телефоном» — включаете приём, получаете QR. На телефоне достаточно навести **обычную системную камеру**: ссылка `vgd://pair?d=…` откроет приложение и всё сделает сама. Встроенный сканер тоже есть.

- Одноразовый код живёт **120 секунд** и сгорает после первого использования; неверный код не сжигает действующий.
- Дальше — `AES-256-GCM`: ключ `SHA-256(токен)`, случайный 12-байтный nonce, AAD `vgd-lan-sync-v1`. Токен — 32 байта системной случайности.
- Переносятся **16 настроек** (ARL Deezer, токены Звука и NetEase, Soulseek, Torznab, SOCKS5, порядок источников, флаги аккаунтов) и **5 файлов** (куки YouTube, SoundCloud, Bandcamp, токен Яндекса, состояние VK). Ключи `lan_*` и секреты Spotify в бандл не попадают — это гарантируется тестом.
- Порт `38517`, на Windows программа сама добавляет правило брандмауэра; с чужих адресов любой запрос требует `Authorization: Bearer`.
- В меню «Поделиться» Android появляется кнопка **«Отправить на ПК»** — ссылка уходит в очередь компьютера. Если ПК недоступен, файл скачается локально.

### Умный архив и перекачка

- Архив больше не «память о намерениях», а журнал: перед стартом программа сверяет его с диском и вычёркивает записи, файлов которых больше нет. Удалили файл — он скачается заново сам.
- Сменили формат или разрешение — скачается в новом, без ложного «уже скачано».
- Тумблер **«Скачивать заново»** (в параметрах и видео, и музыки) игнорирует историю и перезаписывает файлы. На подписки не действует — там по-прежнему качается только новое.
- Незавершённые `.part`, пустые файлы и осиротевшие `.tmp` старше часа не считаются скачанным.

### Android 15+ и трафик

- Фоновая служба переехала на тип `specialUse` (API 34+) с подтипом `long_running_user_initiated_media_and_p2p_transfers` — снят 6-часовой лимит `dataSync` для долгих P2P-загрузок. Когда система всё же прерывает службу по таймауту, очередь не встаёт: `WorkManager`-эстафета (`download-recovery`, expedited, уникальная задача) поднимает её снова.
- **Защита лимитного трафика.** Обновления не качаются по мобильному интернету и точке доступа: приложение предлагает «Дождаться Wi-Fi» или «Скачать сейчас». Подписки проверяются только по Wi-Fi и только при заряженной батарее.

### Локализация

Русский и английский — на всех платформах, переключение мгновенное, без перезапуска:

- **ПК** — переключатель `системный / русский / english`; строки текущего кадра рисуются уже на новом языке.
- **Android** — то же в настройках; на Android 13+ дополнительно меняются локаль приложения через `LocaleManager`. Служба загрузок не останавливается.
- **Расширение браузера** и **Spicetify** — берут язык у программы (`GET /status` отдаёт `lang`) и следуют за ним.

Словарь — 2 355 строк, разложенных в `docs/I18N_RU_INVENTORY.md` и `docs/I18N_DICTIONARY_EN.md`.

### Ещё

- **Интерактивная шпаргалка по источникам**: плашка «источники: готовы X из Y основных», кнопка `? гид` и модальное окно с живыми статусами и кнопками входа. На Android — `MusicGuideSheet`.
- **Яндекс Музыка** — вход по коду устройства прямо из программы (ПК и Android), без браузерных костылей.
- **Bandcamp** — строка аккаунта в настройках, вход в окне программы, синхронизация кук расширением.
- **Установка расширения** — программа сама открывает `chrome://extensions` (в том числе у Chrome, прописанного только в реестре) и находит Brave.
- **Spotify** — исполнитель берётся из шапки альбома/страницы исполнителя, плашки-рубрики карточек больше не попадают в имя трека, витрины SoundCloud отсеиваются.
- **Обложки `spotify:image`** приводятся к HTTPS 640px, ленивый `preview_url` по id Spotify работает до Deezer и iTunes.

### Совместимость и проверка

- Старые `settings.json` читаются без миграции: новые источники дописываются в конец `music_order`, устаревший `p2p_enabled` игнорируется.
- Схема релизов не менялась: тег `v2.0.0`, ассеты `VeryGoodDownloader-Setup-2.0.0.exe`, `VeryGoodDownloader-2.0.0-portable.zip`, `VeryGoodDownloader-android-2.0.0-arm64.apk` и `.sha256` к каждому.
- Расширение браузера живёт своей версией (`1.13.0`) — программа никогда не сверяет его версию со своей.
- `cargo test --workspace` — 0 падений (ядро 360 тестов, ПК 29 + 1, Android-обёртка 8); `cargo check --release` — чисто.

### Известные ограничения

- `proxy_hosts` и `yt_po_token` настраиваются только через `settings.json` — в интерфейсе их нет.
- Экономия мобильного трафика защищает обновления APK и подписки; обычные загрузки по мобильной сети идут как есть.
- Турнир `Hi-Res` выигрывает только там, где источники реально отдают разное качество; на 47 треках из 100 бенчмарка разницы не было.

---

<a id="english"></a>

## English

The anniversary release. Very Good Downloader stops being "a YouTube downloader" and becomes a station: **video** up to 4K/AV1 and **music** from 16 sources with real audio-honesty checks — all on a single Rust core shared by Windows and Android. No subscriptions, no ads, no sign-up.

### Highlights

- **New `Video | Music` home screen** and three objective quality presets — `Medium`, `High`, `Hi-Res` (plus `Custom` when your own source order is on). The presets are calibrated not by taste but by a 100-track run across every source.
- **`Hi-Res` 24-bit tournament**: the app polls every lossless network, checks each candidate's low PCM bits and the spectrum above 23 kHz, ranks `24/192 > 24/96 > 16/44.1` and keeps the best real master.
- **16 music sources** instead of 10: Internet Archive, KHInsider, NetEase, Zvuk, Bandcamp and Hitmoz are new. Plus native Torznab (Prowlarr/Jackett) in the UI and virtual slicing of `CUE + FLAC/WV/APE` images over P2P without pulling the whole disc.
- **Audio honesty lab**: spectral anti-fake for FLAC/WAV and a universal cached acoustic fingerprint with a reference cascade.
- **PC ↔ Android QR bridge** (`vgd://pair`): encrypted transfer of all accounts, cookies and settings in one scan.
- **Full `Русский / English` localization** with instant live switching — desktop, Android, browser extension, Spicetify.

### New home screen and presets

The `Video | Music` switch sits next to the input field. A music-service link or a query with a space flips the mode automatically — the app never flips it back on its own.

| Preset | What it does | Speed |
|---|---|---|
| **Medium** | native lossy, no re-encoding (MP3/AAC/Opus), no waiting for P2P | ~4–8 s per track |
| **High** (default) | genuine FLAC: "sprinters" first (Yandex, Zvuk, Deezer, NetEase, Bandcamp), then "heavyweights" (Soulseek, Internet Archive, KHInsider, trackers, Hi-Res gateway) | ~7–12 s per track |
| **Hi-Res** | a real 24-bit tournament, strictly no lossy | slower, and worth it |
| **Custom** | your own source order from "settings → music and sources" | as configured |

A preset clamps incompatible options: `Hi-Res` won't let you pick MP3 and turns on "skip if no genuine FLAC", `Medium` does the opposite. The music option cards — file format, `.lrc`, "mix → separate tracks", "download again", "if no FLAC", "audio and spectrum check", "features, remixes and covers", "uncensored original", folder layout — apply only to links added right now and never touch your global settings.

### The `Hi-Res` 24-bit tournament

`Hi-Res` is not "ask the first gateway for 24 bits" — it's an actual competition:

1. The polling order is built from the probability of real Hi-Res: Hi-Res gateway → Zvuk → NetEase → Bandcamp → Deezer → Yandex (FLAC candidates only) → Soulseek (wide window, up to 20 candidates) → Internet Archive → KHInsider → trackers (including CUE images).
2. Every downloaded candidate goes through the spectral anti-fake check, the audio fingerprint and a real bit-depth measurement.
3. **Fake 24-bit detector**: the middle of the track is decoded to `s32le` across all channels with no downmix. If the low 16 bits of every sample are zero, this isn't 24-bit — it's padded 16-bit PCM, and the file is ranked as 16-bit.
4. **HF spectrum check**: an 8192-point Hann FFT compares energy above 23 kHz with the 16–20 kHz band. Below −55 dB means it's an upsample, not a master.
5. Ranks: `4` — genuine 24-bit at ≥ 88.2 kHz (not upsampled), `3` — 24-bit at 44.1/48 kHz, `2` — 16-bit at ≥ 88.2 kHz, `1` — 16-bit at 44.1/48 kHz. As soon as a rank-4 candidate is verified the tournament stops; sources that can't beat the current best are pruned early.
6. Temporary files of every loser are removed automatically — on success, error, cancellation and even a panicking thread.

In the 100-track benchmark, sources delivered different quality in **53 cases** — exactly where the tournament pays off. Genuine Hi-Res 24-bit came from Soulseek (1.7 %) and Internet Archive (3.3 % of attempts).

### A 16-source cascade

| Source | What you get | How it connects |
|---|---|---|
| VK | mp3 320, account-side search | in-app login or the extension |
| Yandex Music | FLAC when signed in | OAuth device code right in the app |
| YouTube Music | AAC 256 with Premium | sign in |
| SoundCloud | native stream, Go+ | sign in / cookies |
| Audius | mp3 320, no login | out of the box |
| YouTube | fallback | out of the box |
| Soulseek | FLAC, P2P | username and password |
| Trackers | FLAC, magnets | out of the box; Torznab via settings |
| Deezer | FLAC / MP3 320 | public ARL pool or your own token |
| Hi-Res (Tidal/Qobuz) | genuine lossless only | community gateways, self-updating |
| **KHInsider** | soundtrack FLAC | built-in anti-Cloudflare agent |
| **Internet Archive** | original FLAC uploads | out of the box |
| **NetEase** | free FLAC gateway | out of the box |
| **Zvuk** | direct FLAC | account token |
| **Bandcamp** | $0 and purchased FLAC | out of the box; paid-but-not-owned is skipped in seconds |
| **Hitmoz** | instant MP3 | out of the box, four mirrors |

What's actually new:

- **Internet Archive** — only verified lossless originals and their derivatives, duration ±7 s, junk collections (78rpm, librivox, podcasts) filtered out, and the query widens with MusicBrainz Latin aliases when results are thin.
- **KHInsider** — Cloudflare is handled by a hidden WebView agent: a separate `--khinsider-agent` process on desktop, a built-in WebView on Android. The verification state is cached, every live request waits 1.2–2.0 s, and album pages and search results are cached.
- **NetEase** — GD Studio Music API as the primary backend: a stream is accepted only at `br ≥ 740` with an `fLaC` signature, 8 s timeout with no retries. Your own `MUSIC_U` and gateway list stay as a reserve.
- **Zvuk** — direct DRM-free FLAC with a token; search by ISRC, then by "artist + title" within ±2 s.
- **Bandcamp** — the `identity` cookie is synced by the extension; free releases hand out FLAC with no login, and paid releases you don't own are never downloaded (not even a preview).
- **Hitmoz** — instant MP3 with no login: 5 s search, four mirrors, a hard ±4 s window, and files shorter than 45 s for a track over a minute are rejected as previews.
- **Torznab (Prowlarr / Jackett)** — now in the UI: URL and API key (multiple endpoints, comma or newline separated), a "check" button that runs a caps probe, and `VGD_TORZNAB_URL` / `VGD_TORZNAB_KEY` as a full override. Optional DHT fallback through BitSearch.
- **On-the-fly `CUE + FLAC/WV/APE` slicing** — the app fetches only the CUE itself (up to 4 MB), finds the requested track by title, performer and duration (±3 s), and streams **only that section of the image** through the P2P Range server. The whole disc is never downloaded. CUE encodings: UTF-8, Windows-1251, Shift-JIS.
- **Automatic `WAV → FLAC` packing** — if a WAV arrives and you asked for FLAC, the app packs it without touching bit depth or sample rate.

### Audio honesty lab

**Spectral anti-fake.** Every lossless file is checked for the "brickwall" — the top-frequency cut typical of MP3/AAC upscales: 2–3 windows of 4 seconds from the middle of the track, FFT 8192, and a step scan across 14.5–20.5 kHz. A fake is deleted and the search continues on the next source. Quiet acoustic recordings are never called fake, and if the check can't run the file is kept.

**Acoustic fingerprint.** Mono 11 025 Hz → FFT 2048 with hop 512 → 24 log bands 200–4000 Hz → spectrogram correlation across all offsets. The 30-second reference is built once per track and cached, negative results included; the match threshold is 50 % (45 % for allowed variants). Verification costs about 0.7 s per track.

Reference cascade: the service's own preview (Spotify Embed, Bandcamp, SoundCloud via the extension) → lazy Spotify by id → Deezer → iTunes → a lazy native VK / Yandex / SoundCloud stream. No reference means no rejection.

**Strict variant filter.** By default, unrequested features (`with`, `feat`, `ft`, `featuring` — as standalone words only), remixes and covers are rejected before downloading, as are censored versions. The "features, remixes and covers" toggle allows them when you want that.

### Smart routing and network realities

- **Language boost of the cascade.** For Cyrillic tracks Bandcamp and KHInsider move to the tail, and in the lossy chain Hitmoz goes ahead of VK and Yandex; for CJK, NetEase comes first and KHInsider right after Soulseek; Latin script keeps the base order. Your own source order is never touched by the boost — it stays the last word.
- **"Uncensored original" mode.** For Russian-language releases: versions marked `clean`, `censored` or `radio edit` are rejected, and uploads after 2026-05-01 without an `uncensored` / "без цензуры" mark are skipped. On Soulseek such uploads are ranked higher, and for Cyrillic tracks Soulseek and trackers move above Yandex and Zvuk.
- **Per-domain selective proxy.** Three modes: "auto by domain" (default), "all traffic", "direct". In auto mode only YouTube, SoundCloud, Spotify, Deezer, archive.org, KHInsider and Bandcamp go through the proxy; Yandex, VK, Zvuk, the Hitmoz mirrors and the NetEase gateway always go direct, even if you listed them. Soulseek and BitTorrent peers use a separate SOCKS5.
- **YouTube `mweb` profile** (`player_client=mweb,default`) with an optional `po_token`.
- **Circuit breakers.** Gateway pools (Deezer, Hi-Res, NetEase) close for 20 minutes after two consecutive failures; YouTube freezes for 15 minutes on an anti-bot response or two searches slower than 15 s — and the cascade moves on immediately instead of wasting time. Fresh YouTube cookies reset the freeze.

### PC ↔ Android QR bridge

On the PC: "settings → accounts and access → phone bridge" — turn receiving on and you get a QR. On the phone, just point the **stock system camera** at it: the `vgd://pair?d=…` link opens the app and everything happens automatically. There's a built-in scanner too.

- The one-time code lives **120 seconds** and burns on first use; a wrong code doesn't burn a live one.
- Then it's **AES-256-GCM**: key `SHA-256(token)`, a random 12-byte nonce, AAD `vgd-lan-sync-v1`. The token is 32 bytes of OS randomness.
- **16 settings** travel (Deezer ARL, Zvuk and NetEase tokens, Soulseek, Torznab, SOCKS5, source order, account flags) plus **5 files** (YouTube, SoundCloud and Bandcamp cookies, the Yandex token, VK state). `lan_*` keys and Spotify secrets never enter the bundle — enforced by a test.
- Port `38517`; on Windows the app adds the firewall rule itself, and any request from a non-loopback address requires `Authorization: Bearer`.
- The Android share menu gains a **"To PC"** button — the link goes straight into the computer's queue. If the PC is unreachable, the file downloads locally instead.

### Smart archive and re-downloading

- The archive is a journal, not a memory of intentions: before starting, the app reconciles it with the disk and drops entries whose files are gone. Delete a file and it downloads again on its own.
- Changed the format or the resolution and it re-downloads in the new one — no false "already downloaded".
- The **"Download again"** toggle (in both video and music options) ignores history and overwrites files. It doesn't apply to subscriptions — those still fetch only what's new.
- Unfinished `.part` files, empty files and orphaned `.tmp` files older than an hour don't count as downloaded.

### Android 15+ and data usage

- The background service moved to the `specialUse` type (API 34+) with the subtype `long_running_user_initiated_media_and_p2p_transfers`, lifting the 6-hour `dataSync` cap for long P2P transfers. When the system does cut the service off on timeout, the queue doesn't stall: a `WorkManager` relay (`download-recovery`, expedited, unique work) brings it back.
- **Metered-network protection.** Updates don't download over mobile data or a hotspot: the app offers "Wait for Wi-Fi" or "Download now". Subscriptions are checked on Wi-Fi only and only when the battery isn't low.

### Localization

Russian and English on every platform, switchable instantly with no restart:

- **Desktop** — a `system / русский / english` switch; the rest of the current frame is already drawn in the new language.
- **Android** — the same switch in settings; on Android 13+ the app locale also changes via `LocaleManager`. The download service keeps running.
- **Browser extension** and **Spicetify** — they read the language from the app (`GET /status` returns `lang`) and follow it.

The dictionary is 2,355 strings, laid out in `docs/I18N_RU_INVENTORY.md` and `docs/I18N_DICTIONARY_EN.md`.

### Also

- **Interactive source cheat-sheet**: a banner "sources: X of Y core ones ready", a `? guide` button and a modal with live statuses and sign-in buttons. On Android it's `MusicGuideSheet`.
- **Yandex Music** — device-code sign-in right inside the app (desktop and Android), no browser workarounds.
- **Bandcamp** — an account row in settings, in-app login, cookie sync via the extension.
- **Extension install** — the app opens `chrome://extensions` itself (including for Chrome registered only in the registry) and finds Brave.
- **Spotify** — the artist now comes from the album/artist header, card rubric badges no longer leak into the track artist, and SoundCloud showcase links are filtered out.
- **`spotify:image` covers** are converted to HTTPS 640px, and the lazy `preview_url` by Spotify id works before Deezer and iTunes.

### Compatibility and verification

- Old `settings.json` files load with no migration: new sources are appended to `music_order`, and the deprecated `p2p_enabled` is ignored.
- The release scheme is unchanged: tag `v2.0.0`, assets `VeryGoodDownloader-Setup-2.0.0.exe`, `VeryGoodDownloader-2.0.0-portable.zip`, `VeryGoodDownloader-android-2.0.0-arm64.apk` with a `.sha256` next to each.
- The browser extension keeps its own version line (`1.13.0`) — the app never compares it against its own.
- `cargo test --workspace` — 0 failures (core 360 tests, desktop 29 + 1, Android wrapper 8); `cargo check --release` — clean.

### Known limitations

- `proxy_hosts` and `yt_po_token` are configured through `settings.json` only — there's no UI for them.
- Mobile-data saving protects APK updates and subscriptions; ordinary downloads over mobile data proceed as usual.
- The `Hi-Res` tournament only pays off where sources really deliver different quality; in the benchmark, 47 of 100 tracks showed no difference.
