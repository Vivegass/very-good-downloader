# Very Good Downloader 2.0.0

> **Русский** · [English](#english)
>
> [**⬇ Скачать v2.0.0 (Windows и Android)**](#download)

Один релиз для Windows и Android (включает все изменения, готовившиеся для 1.18 и 1.19).

---

## Русский

### Главный экран и пресеты качества
Появился переключатель режимов **Видео | Музыка** (режим музыки включается автоматически при вставке ссылки на стриминг или текстовом поиске) и 4 пресета качества:
- **Средний** — нативный lossy (MP3 / AAC / Opus) без перекодирования и ожидания P2P (~4–8 сек).
- **Высокий (по умолчанию)** — честный FLAC: сначала быстрые стриминги, затем P2P и трекеры (~7–12 сек).
- **Hi-Res** — поиск реальных 24-битных мастеров (`24/192 > 24/96 > 16/44.1`), lossy исключён.
- **Свой** — ваш ручной порядок источников из настроек.

Локальные параметры карточки (формат, `.lrc`, нарезка микса, перекачка, фильтры) применяются только к текущим ссылкам и не меняют глобальные настройки.

### Поиск настоящего Hi-Res и проверка качества
- **Отбор 24-бит:** программа проверяет кандидатов на пустые младшие биты (отсеивает 16-бит, упакованный в 24-бит) и анализирует частоты выше 23 кГц через FFT. Как только найден настоящий 24-битный мастер ≥ 88,2 кГц, поиск останавливается, а временные файлы удаляются.
- **Антифейк-FLAC:** спектральный анализ отсеивает апконверты из MP3/AAC и сразу переходит к следующему источнику.
- **Акустическая сверка:** скачанный трек сравнивается с коротким эталоном (~0,7 сек), чтобы не пропустить кавер или ремикс.
- **Фильтр версий:** по умолчанию отсекаются случайные фиты, ремиксы, каверы и цензурированные версии (можно отключить).

### 16 источников музыки и P2P
Добавлено 6 новых источников (всего 16): **Internet Archive**, **KHInsider** (встроенный обход Cloudflare), **NetEase**, **Звук**, **Bandcamp** (бесплатные и купленные релизы) и **Hitmoz** (быстрый MP3 без входа).
- **Torznab (Prowlarr / Jackett):** настройка адреса, API-ключа и проверка прямо в интерфейсе.
- **Нарезка CUE на лету:** при скачивании с P2P загружается только `.cue` и нужный фрагмент образа (`FLAC/WV/APE`), без выкачивания всего альбома.
- **Автоупаковка WAV → FLAC:** автоматическое сжатие без потери битности и частоты.

### Сеть и маршрутизация
- **Селективный прокси:** режим «авто по доменам» пускает через прокси только заблокированные площадки, а локальные (Яндекс, VK, Звук, Hitmoz, NetEase) идут напрямую. Для P2P есть отдельный SOCKS5.
- **Автообход сбоев (Circuit Breakers):** если шлюз падает или YouTube включает антибот, источник временно пропускается, чтобы не тормозить очередь.
- **Режим «Оригинал без цензуры»:** отсеивает clean/censored версии и поднимает в приоритете P2P-раздачи для русскоязычных релизов.

### Мост ПК ↔ Android (Phone Bridge)
Перенос настроек, токенов и cookies с ПК на телефон по одному QR-коду (сканируется обычной камерой):
- Одноразовый код (120 сек) и шифрование `AES-256-GCM`.
- Кнопка **«Отправить на ПК»** в меню «Поделиться» на Android — ссылка уходит сразу в очередь компьютера (или качается локально, если ПК выключен).

### Архив, Android 15+ и локализация
- **Умный архив:** сверяется с диском перед стартом — если удалить файл, он скачается заново. Добавлен тумблер «Скачивать заново».
- **Android 15+:** фоновая служба переведена на `specialUse` (снят 6-часовой лимит на долгие P2P-загрузки) с автовосстановлением очереди через `WorkManager`. Обновления и подписки защищены от расхода мобильного трафика.
- **Языки:** полная локализация **Русский / English** с переключением на лету на ПК, Android, в расширении браузера и Spicetify.
- **Прочее:** вход в Яндекс Музыку по коду устройства в программе, интерактивный гид по статусам источников, автооткрытие `chrome://extensions` при установке расширения.

---

<a id="english"></a>

## English

> [**⬇ Download v2.0.0 (Windows & Android)**](#download)

Unified release for Windows and Android (includes everything planned for 1.18 and 1.19).

### Home Screen & Quality Presets
Added a **Video | Music** mode switch (auto-switches to Music on streaming links or text queries) and 4 quality presets:
- **Medium** — native lossy (MP3 / AAC / Opus) without re-encoding or P2P wait (~4–8 s).
- **High (default)** — genuine FLAC: fast streaming sources first, then P2P and trackers (~7–12 s).
- **Hi-Res** — hunts for true 24-bit masters (`24/192 > 24/96 > 16/44.1`); lossy excluded.
- **Custom** — your manual source order from settings.

Per-link option cards (format, `.lrc`, mix splitting, re-download, filters) apply only to newly added links without changing global settings.

### True Hi-Res & Quality Verification
- **24-bit verification:** detects zero-padded 24-bit files (16-bit disguised as 24-bit) and checks frequencies above 23 kHz via FFT. Stops as soon as a genuine ≥ 88.2 kHz 24-bit master is found and cleans up temp files.
- **Anti-fake FLAC:** spectral check rejects MP3/AAC upconverts and moves to the next source.
- **Acoustic fingerprinting:** matches the downloaded track against a short reference (~0.7 s) to reject wrong remixes or covers.
- **Version filter:** skips unwanted features, remixes, covers, and censored edits by default (toggleable).

### 16 Music Sources & P2P
Added 6 new sources (16 total): **Internet Archive**, **KHInsider** (built-in Cloudflare agent), **NetEase**, **Zvuk**, **Bandcamp** (free & purchased releases), and **Hitmoz** (instant MP3, no login).
- **Torznab (Prowlarr / Jackett):** URL, API key, and connection test right in the UI.
- **On-the-fly CUE splitting:** fetches only the `.cue` and streams the exact track segment from `FLAC/WV/APE` images over P2P without downloading the whole disc.
- **Auto `WAV → FLAC` packing:** lossless compression preserving original bit depth and sample rate.

### Networking & Routing
- **Selective proxy:** auto-by-domain mode routes only blocked platforms through your proxy while keeping local services direct. Separate SOCKS5 support for P2P.
- **Circuit breakers:** temporarily skips failing gateways or anti-bot throttled YouTube requests so the queue never stalls.
- **"Uncensored original" mode:** filters out clean/censored tags and prioritizes P2P sources for Russian-language releases.

### PC ↔ Android Sync (Phone Bridge)
Transfer settings, tokens, and cookies to your phone with a single QR scan (works with the stock camera):
- One-time 120s pairing code with `AES-256-GCM` encryption.
- **"To PC"** button in Android's Share menu — sends links straight to your desktop queue (falls back to local download if PC is offline).

### Archive, Android 15+ & Localization
- **Smart archive:** reconciles with disk before starting — deleted files automatically re-download. Added a "Download again" toggle.
- **Android 15+:** moved background service to `specialUse` (lifts the 6-hour limit for long P2P transfers) with `WorkManager` queue recovery. Metered-network protection for updates and subscriptions.
- **Localization:** full **Russian / English** support with instant live switching across Desktop, Android, Browser Extension, and Spicetify.
- **Misc:** in-app Yandex Music device-code login, interactive source status guide, auto-opening `chrome://extensions` during extension setup.
<a id="download"></a>
## Download

> [**⬇ Download v2.0.0 (Windows)**](https://github.com/Vivegass/very-good-downloader/releases/download/v2.0.0/VeryGoodDownloader-Setup-2.0.0.exe)
> [**⬇ Download v2.0.0 (Android)**](https://github.com/Vivegass/very-good-downloader/releases/download/v2.0.0/VeryGoodDownloader-android-2.0.0-arm64.apk)
> [**⬇ Download v2.0.0 (Portable)**](https://github.com/Vivegass/very-good-downloader/releases/download/v2.0.0/VeryGoodDownloader-2.0.0-portable.zip)
