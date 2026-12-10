# Very Good Downloader 2.1.0

> **⬇ Скачать 2.1.0 (Windows и Android):** [Setup](https://github.com/Vivegass/very-good-downloader/releases/download/v2.1.0/VeryGoodDownloader-Setup-2.1.0.exe) · [Portable ZIP](https://github.com/Vivegass/very-good-downloader/releases/download/v2.1.0/VeryGoodDownloader-2.1.0-portable.zip) · [Android APK](https://github.com/Vivegass/very-good-downloader/releases/download/v2.1.0/VeryGoodDownloader-android-2.1.0-arm64.apk)

> **⬇ Download 2.1.0 (Windows & Android):** [Setup](https://github.com/Vivegass/very-good-downloader/releases/download/v2.1.0/VeryGoodDownloader-Setup-2.1.0.exe) · [Portable ZIP](https://github.com/Vivegass/very-good-downloader/releases/download/v2.1.0/VeryGoodDownloader-2.1.0-portable.zip) · [Android APK](https://github.com/Vivegass/very-good-downloader/releases/download/v2.1.0/VeryGoodDownloader-android-2.1.0-arm64.apk)

---

## Русский

### Новое

- **История источников (Source Ledger).** Загрузчик запоминает по каждому треку и источнику подтверждённые результаты: где записи нет в каталоге, где спектральная проверка выявила фейковый lossless и какое качество уже подтверждено. Повторные запросы и лишние загрузки в турнире Hi-Res сокращаются. После 503 или таймаута источник проверяется снова, а «скачивать заново» сбрасывает историю выбранного трека.
- **Покупки Bandcamp.** При включённом входе коллекция аккаунта учитывается автоматически. Для купленного трека (в том числе в составе купленного альбома) Bandcamp проверяется первым в автоматических lossless-режимах. Платный некупленный релиз пропускается до запроса потока, а после покупки доступен без сброса истории. Ручной порядок источников сохраняется.
- **`vgd retag`.** Новая команда дописывает недостающие теги, альбом и обложку без перекодирования звука: `vgd retag <файл|папка> [--dry-run] [--force]`.
- **Обогащение метаданных.** Метаданные треков (год, номер трека, ISRC, обложка) подтягиваются из Spotify, Deezer, iTunes и MusicBrainz; расширение Spotify передаёт эти поля сразу со страницы.

### Улучшено

- **Lossless-шлюзы.** Повреждённый шлюз исключается только для своего хоста и в пределах своего трека, а общий кулдаун больше не блокирует альтернативные хосты. Ответы 403/429 обрабатываются как раньше.
- **Сеть и прокси.** Поддержан системный прокси и явно настроенный SOCKS-прокси; локальный прокси для Spotify ограничен публичными адресами.
- **Совместимость.** Настройки и списки треков читаются из старого формата без потери данных.

## English

### New

- **Source history (Source Ledger).** For each track and source, the downloader remembers confirmed results: catalog misses, fake-lossless spectrum findings, and verified quality ranks. This cuts repeat searches and redundant Hi-Res downloads. A 503 or timeout allows another attempt, and re-downloading clears the selected track's history.
- **Bandcamp purchases.** With sign-in enabled, your collection is taken into account automatically. Automatic lossless modes try Bandcamp first for tracks you own, including tracks on purchased albums. Paid releases you do not own are skipped before a stream is requested, and become eligible after purchase without clearing history. Custom source order is preserved.
- **`vgd retag`.** A new command fills in missing tags, album and cover art without re-encoding audio: `vgd retag <file|dir> [--dry-run] [--force]`.
- **Metadata enrichment.** Track metadata (year, track number, ISRC, cover) is filled from Spotify, Deezer, iTunes and MusicBrainz; the Spotify extension sends these fields straight from the page.

### Improved

- **Lossless gateways.** A dead gateway host is excluded only for itself and within the current track, and a global cooldown no longer blocks alternate hosts. 403/429 responses behave as before.
- **Network and proxies.** System proxy and an explicitly configured SOCKS proxy are supported; the local Spotify proxy is limited to public endpoints.
- **Compatibility.** Settings and track lists from the old format load without data loss.
