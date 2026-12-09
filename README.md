<h1 align="center">Very Good Downloader</h1>

<p align="center">
  <b>English</b> | <a href="README.ru.md">Русский</a>
</p>

<p align="center">
  A video downloader and a 16-source lossless / Hi-Res music station for <b>Windows</b> and <b>Android</b>,<br>
  built on one shared Rust core. No subscriptions, no ads, no sign-up.<br>
  Paste a link — or just type a title — and get the best real copy that exists: tags, cover art, lyrics and all.
</p>

<p align="center">
  <a href="https://github.com/Vivegass/very-good-downloader/releases/latest"><b>⬇ Download the latest release</b></a>
  &nbsp;·&nbsp;
  <a href="docs/RELEASE_2.0.0.md">What's new in 2.0.0</a>
</p>

<p align="center">
  <img src="docs/screenshots/enpc4.png" width="420" alt="Very Good Downloader on Windows — video mode">
  <img src="docs/screenshots/encpc5.png" width="420" alt="Very Good Downloader on Windows — music mode, Hi-Res preset">
</p>
<p align="center">
  <img src="docs/screenshots/Screenshot_20261209-080200.png" width="190" alt="Android app — video mode">
  <img src="docs/screenshots/Screenshot_20261209-080048.png" width="190" alt="Android app — music mode, Hi-Res preset">
  <img src="docs/screenshots/Screenshot_20261209-080139.png" width="190" alt="Android app — custom music source order">
</p>

## What it is

Very Good Downloader does two jobs and does both seriously:

- **Video** — YouTube, Shorts, playlists, whole channels, plus everything [yt-dlp](https://github.com/yt-dlp/yt-dlp) supports (TikTok, VK Video, Rutube, Pinterest…). Up to 4K/60 fps, original streams without re-encoding, or a ready-to-edit copy for After Effects and Premiere.
- **Music** — a cascade of **16 sources** that hunts down the same recording wherever it actually lives, verifies it by sound, and refuses to hand you a fake. Three honest quality presets, a real 24-bit Hi-Res tournament, P2P (Soulseek, trackers, Torznab), and on-the-fly slicing of CUE images.
- **One app, two platforms** — the same Rust core drives the Windows window (egui) and the Android app (Kotlin + Jetpack Compose via UniFFI). Same release, same behaviour, same settings.

## Download

| Platform | File on the [releases page](https://github.com/Vivegass/very-good-downloader/releases/latest) |
|---|---|
| Windows 10 / 11 | `VeryGoodDownloader-Setup-<version>.exe` (installer) or `…-portable.zip` (no install) |
| Android 8+ | `VeryGoodDownloader-android-<version>-arm64.apk` |
| Firefox | `extension-firefox.xpi` — one "Add" button |
| Chrome, Edge, Yandex Browser, Brave | the extension ships inside the app folder — see [Install](#install) |

yt-dlp, ffmpeg and everything else are bundled. No admin rights needed. The app updates itself from GitHub and verifies every download by SHA-256.

## Video

- **YouTube** — videos, Shorts, playlists and channels in full. Maximum quality or a cap: 4K, 1440p, 1080p, 720p, plus an fps limit.
- **Anywhere else** — TikTok, VK Video, Rutube, Pinterest and the other thousand sites yt-dlp knows.
- **Original, untouched** (MKV: VP9 / AV1 / Opus exactly as YouTube serves it).
- **Editing copy** — H.264 MP4 or ProRes 422 HQ, constant frame rate, HDR → SDR. Opens in After Effects and Premiere. Can be saved directly in this format, no intermediate MKV.
- **Subtitles** `.srt` (ru and en by default) and a `.jpg` thumbnail next to the video.
- **Category / Channel folders** — the category comes from the title, tags and playlist (Edits, Tutorials, Motion & VFX, Games, Music, Movies; the keywords are yours to edit). Similar nicknames of the same author land in one folder. "Sort a folder" tidies what you already have and shows the plan first.
- **Clip** "from … to …", **audio only**, **SponsorBlock**, **split by chapters**.
- **A mix or album as one video → separate tracks** — by chapters, timestamps in the description, or the pinned comment.
- **Subscriptions** to channels and playlists: only new items are fetched, optionally "not older than N days" or "audio only". `vgd sync` is there for Windows Task Scheduler.
- **Queue** with pause and resume from the same spot, reordering, and small music jobs running in parallel with a long download.

## Music

Paste a link from Spotify, Apple Music, Yandex Music, VK, YouTube Music, SoundCloud, Deezer, Tidal — or simply start typing. The app shows artists, albums and tracks with cover art; Ctrl+Enter grabs the best match, and several `artist — title` lines become a whole list.

### Three presets, calibrated on real data

| Preset | What you get | Speed |
|---|---|---|
| **Medium** | native lossy with no re-encoding (MP3 / AAC / Opus), no waiting for P2P | ~4–8 s per track |
| **High** (default) | genuine FLAC: fast "sprinter" sources first, then the heavyweights | ~7–12 s per track |
| **Hi-Res** | a tournament for real 24-bit masters, strictly no lossy | slower — and worth it |
| **Custom** | your own source order from Settings → Music and sources | as you configure it |

The presets aren't a matter of taste: they were calibrated on a 100-track benchmark run across every source, measuring hit rate, genuine-lossless rate, real 24-bit rate, fake rate and p50 latency.

### The Hi-Res 24-bit tournament

With `Hi-Res` the app polls every lossless network and *measures* each candidate:

- **Fake 24-bit detector** — the middle of the track is decoded to `s32le` across all channels. If the low 16 bits of every sample are zero, it's padded 16-bit PCM, not 24-bit.
- **HF spectrum check** — an 8192-point FFT compares energy above 23 kHz with the 16–20 kHz band; below −55 dB it's an upsample, not a master.
- **Ranking** — `24/192 > 24/96 > 16/44.1`. The first verified genuine 24-bit master at ≥ 88.2 kHz ends the tournament, and sources that can't beat the current best are skipped up front.
- Losers' temporary files are always cleaned up — on success, error, cancellation, even a panic.

### 16 sources

VK · Yandex Music · YouTube Music · SoundCloud · Audius · YouTube · Soulseek · Trackers · Deezer · Hi-Res gateway (Tidal/Qobuz) · **KHInsider** · **Internet Archive** · **NetEase** · **Zvuk** · **Bandcamp** · **Hitmoz**

- **Soulseek and trackers over P2P** — magnet links work too, straight from the queue.
- **Torznab (Prowlarr / Jackett)** is configured right in the UI: URL, API key, several endpoints, a "check" button, and an optional DHT fallback.
- **CUE + FLAC/WV/APE images are sliced on the fly** — the app fetches only the tiny CUE, then streams just the section you asked for over a P2P Range server. The whole disc never touches your disk.
- **Bandcamp** gives you $0 releases and everything you've purchased, in real FLAC. **Zvuk** delivers direct DRM-free FLAC with your token. **NetEase** is a free FLAC gateway out of the box. **Hitmoz** is instant MP3 out of the box. **Internet Archive** contributes verified lossless originals. **KHInsider** gets past Cloudflare with a built-in hidden-WebView agent.
- **WAV → FLAC** packing is automatic when you asked for FLAC and a source handed you a WAV.

### Audio honesty lab

- **Spectral anti-fake** — every lossless file is scanned for the "brickwall" cutoff typical of MP3/AAC upscales. A fake is deleted and the search moves to the next source. Quiet acoustic recordings are never mistaken for fakes.
- **Acoustic fingerprint** — a 30-second reference is built once per track and cached, then compared against every candidate (FFT correlation, about 0.7 s per track). References come from Spotify Embed / Bandcamp / SoundCloud, then Deezer, then iTunes, then a lazy native VK / Yandex stream. No reference means no rejection.
- **Strict variant filter** — unrequested `with` / `feat` versions, remixes and covers are rejected before downloading. One toggle allows them when you want them.
- **"Uncensored original"** — for Russian-language releases, censored and radio-edit versions are filtered out, and unverified recent uploads are skipped; P2P results marked explicit get ranked higher.

### Smart routing for the real network

- **Language boost** — Cyrillic, CJK and global scripts each get their own sensible cascade order (NetEase first for CJK, Hitmoz ahead of VK/Yandex for Cyrillic lossy). Your own source order is never overridden.
- **Per-domain proxy** — YouTube, SoundCloud, Spotify, Deezer, archive.org, KHInsider and Bandcamp can go through a proxy while Yandex, VK, Zvuk, Hitmoz and NetEase always go direct, and P2P peers use their own SOCKS5.
- **YouTube `mweb` profile**, an optional `po_token`, and circuit breakers that freeze a misbehaving pool for 15–20 minutes instead of wasting your time.

### Everything around the file

- Tags, square cover art, lyrics (LRCLIB, in the tag and as a timed `.lrc`), `.m3u8` playlist, and a `_откуда скачано.txt` note with the source and link.
- Folder layouts: `playlist`, `artist / album`, or everything in one folder.
- **Smart archive** — the archive is reconciled with the disk: delete a file and it comes back on the next run; change format or resolution and it's re-downloaded in the new one. A "Download again" toggle overrides history entirely.
- **Interactive cheat-sheet** — a banner tells you how many core sources are ready, and `? guide` opens a live panel with statuses and sign-in buttons.

## PC ↔ Android in one scan

Settings → Accounts and access → **Phone bridge**. Turn it on, and the PC shows a QR code.

Point the **stock system camera** at it (or use the built-in scanner) and the app pairs, then transfers everything encrypted:

- a one-time code that lives 120 seconds and burns on first use;
- **AES-256-GCM** with a `SHA-256`-derived key, a random 12-byte nonce and authenticated associated data;
- 16 settings (Deezer ARL, Zvuk and NetEase tokens, Soulseek credentials, Torznab, SOCKS5, source order, account flags) and 5 account files (YouTube, SoundCloud and Bandcamp cookies, the Yandex token, VK state).

Your `lan_*` keys and Spotify secrets never leave the PC. Afterwards the Android share menu gains a **"To PC"** button that drops a link straight into the computer's queue — and falls back to a local download if the PC is off.

## Browser extension and Spotify

A `↓` button appears right on the page: the video, track or playlist goes straight to the app, and if the app is closed the extension launches it.

- **YouTube, TikTok, VK, Spotify, SoundCloud, Yandex Music, Apple Music** — a button next to "Like" / "Share", on every track in a list, and in the player.
- **Spotify and VK** — playlists of any length are collected from the page.
- **Deezer, Tidal, Qobuz, Zvuk, Beatport, Amazon Music** — a "↓ list to VGD" button in the bottom-left corner sends the whole playlist or favourites.
- **Any other site** — the extension icon, or "Download with Very Good Downloader" in the right-click menu.
- **Inside the Spotify desktop app** — Settings → "Spotify app" → "install to Spotify" adds "Download with Very Good Downloader" to the context menu, next to Play in the playlist header, and in the player. It works through [Spicetify](https://spicetify.app) (SpotX compatible), which the app installs for you and repairs after Spotify updates. Spotify from the Microsoft Store isn't supported.

## On Android

- **"Share" → "VGD: download"** from YouTube, Spotify, VK or any browser — from any app.
- A quick-settings tile "download from clipboard" and app-icon shortcuts.
- Downloads run in the background even when the app is closed, with a notification when they're done. On Android 15+ the service uses the `specialUse` foreground type with a WorkManager relay, so long P2P transfers aren't cut off by the 6-hour `dataSync` cap.
- **Subscriptions** check themselves on a schedule, on Wi-Fi only.
- Updates never download over metered mobile data — the app offers "Wait for Wi-Fi" or "Download now".
- Looks like your phone: Material You, One UI, HyperOS, HarmonyOS and iOS styles, colours from the wallpaper, and themes from the PC.
- Files land in `Download/Very Good Downloader` and show up in the gallery and music players immediately.

## Install

**Windows.** Download `VeryGoodDownloader-Setup-<version>.exe` (or `portable.zip`) from the [releases page](https://github.com/Vivegass/very-good-downloader/releases/latest). The installer isn't signed, so SmartScreen may warn: "More info" → "Run anyway".

**Extension.** The installer offers it at the end; later it's Settings → "install to browser".
- **Firefox** — one "Add" button.
- **Chrome, Edge, Yandex Browser, Brave** — the app opens the extensions page and the `extension` folder. Turn on "Developer mode" and drag the folder onto the page. After an app update, press ↻ on the extension.

**Android.** Download `VeryGoodDownloader-android-<version>-arm64.apk`, open it and allow installation from this source. After that the app updates itself.

## Quick start: maximum quality in one minute

1. Open **Settings → Accounts and access** and sign in where you have a subscription — Yandex Music and VK first. The app uses your accounts before anything else.
2. On the home screen switch to **Music** and pick the **Hi-Res** preset. Leave "Audio and spectrum check" on.
3. Press `? guide` on the home screen. It shows which sources are ready and what to connect next (Soulseek, Torznab, Bandcamp, Zvuk).
4. Paste a link — or type `artist — title` — and watch the log: every source that declines says why, and the tournament prints the real bit depth and sample rate of what it kept.

For video: pick the height cap (or "maximum"), choose "original" if you want the untouched stream, or "editing copy" if it's going into a timeline.

## Frequently asked questions

**YouTube stopped downloading.** YouTube regularly breaks older yt-dlp builds. Press "update yt-dlp" in Settings (desktop: "access and updates"; Android: "yt-dlp").

**A video is 18+ or private.** Desktop: Settings → "cookies for 18+ and private" (Firefox or a `cookies.txt` file works best), or sign in to YouTube on the Accounts tab. Android: Accounts → YouTube.

**A track came from the wrong place.** The log and `_откуда скачано.txt` say exactly where each file came from. To prefer your own service, sign in and move it up in Accounts → where to get audio.

**Where are the settings?** Windows — `%APPDATA%\VeryGoodDownloader\settings.json`. Android — inside the app.

**Is the extension version tied to the app version?** No. The extension has its own version line and the app never validates it; it just reports whether an extension is connected.

## Building from source

The core is Rust and shared by both platforms. The Windows window is egui; the Android app is Kotlin + Jetpack Compose over a UniFFI bridge. Downloading is done by yt-dlp and ffmpeg.

### Windows

```powershell
powershell -ExecutionPolicy Bypass -File rust\build.ps1
```

This builds `cargo build --release`, assembles `rust\dist\VeryGoodDownloader\`, downloads the latest yt-dlp, ffmpeg and deno, and — if Inno Setup 6 is installed — produces `release\VeryGoodDownloader-Setup-<version>.exe`, the portable zip, `.sha256` sidecars and a `РЕЛИЗ-<version>.txt` checklist. If `android\keystore.properties` exists, the release APK is built into the same release.

For development, put `yt-dlp.exe`, `ffmpeg.exe` and `deno.exe` into `rust\bin\`.

### Rust checks

```powershell
cd rust
cargo test --workspace
cargo check --release
```

### Android

Requires JDK 17–21, Android SDK platform 36 with build-tools 36.0.0, NDK 28.2.13676358, Rust with the `aarch64-linux-android` target and `cargo-ndk`.

```powershell
rustup target add aarch64-linux-android x86_64-linux-android
cargo install cargo-ndk

cd android
$env:JAVA_HOME = "C:\Program Files\Java\jdk-21.0.11"
$env:GRADLE_USER_HOME = "D:\Android\.gradle"
.\gradlew.bat assembleDebug
```

Gradle builds the Rust library (`cargo ndk … --profile android -p vgd-android`) and generates the Kotlin wrapper itself. The APK lands in `app\build\outputs\apk\debug\app-debug.apk`.

- Emulator on the PC: `.\gradlew.bat assembleDebug -Pvgd.abis=arm64-v8a,x86_64`
- Checks: `.\gradlew.bat lintDebug testDebugUnitTest`
- Release: `.\gradlew.bat assembleRelease` with your own signing key in `android\keystore.properties` (never committed)

## Documentation

- [docs/RELEASE_2.0.0.md](docs/RELEASE_2.0.0.md) — the full 2.0.0 release note (RU + EN)
- [CHANGELOG.md](CHANGELOG.md) — version history
- [ARCHITECTURE.md](ARCHITECTURE.md) — modules, data flows, entry points
- [rust/README.md](rust/README.md) — internals, update scheme, theme system
- [android/README.md](android/README.md) — Android build and structure
- [docs/DESIGN_SYSTEM.md](docs/DESIGN_SYSTEM.md) — desktop design system
- [docs/screenshots/README.md](docs/screenshots/README.md) — which screenshots the READMEs expect
