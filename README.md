# Very Good Downloader

**English** | [Русский](README.ru.md)

[Connect an AI client via local MCP on Windows](docs/MCP.md#english)

A Lossless / Hi-Res music and video downloader for **Windows** and **Android** powered by a shared Rust core. No subscriptions, ads, or sign-ups.

Paste a link or type a title — the app finds the best available copy, verifies its actual quality, and saves it with full tags, cover art, and lyrics.

[**⬇ Download Latest Release**](https://github.com/Vivegass/very-good-downloader/releases) · [What's new in 2.4.0](docs/RELEASE_2.4.0.md#english)

### Local MCP server for Windows

Ask your assistant to find a video, compare available formats or queue an album. VGD provides 14 tools over stdio. Open **Settings → Accounts**, search for **mcp**, enable local MCP and search, then copy the client configuration. Grant downloads separately when ready. [Setup for Codex, JSON clients and MCPB](docs/MCP.md#english)
---

### Screenshots

<details open>
<summary><b>Windows (swipe sideways on mobile)</b></summary>
<br>

| Video | Music (Hi-Res) |
| :---: | :---: |
| <img src="docs/screenshots/enpc4.png" width="420" alt="Windows — Video"> | <img src="docs/screenshots/encpc5.png" width="420" alt="Windows — Music"> |

</details>

<details>
<summary><b>Android (click to expand — swipe sideways)</b></summary>
<br>

| Video | Music | Source Priority |
| :---: | :---: | :---: |
| <img src="docs/screenshots/Screenshot_20261209-080200.png" width="220" alt="Android — Video"> | <img src="docs/screenshots/Screenshot_20261209-080048.png" width="220" alt="Android — Music"> | <img src="docs/screenshots/Screenshot_20261209-080139.png" width="220" alt="Android — Sources"> |

</details>

---

## Key Features

- **Video** — YouTube (videos, Shorts, playlists, channels) and any site supported by `yt-dlp`. Up to 4K/60 fps without re-encoding, or edit-ready formats for Premiere Pro and After Effects.
- **Music** — cascading search across 17 sources (streaming services, P2P, trackers), automatic spectral checks against fake FLACs, and genuine 24-bit master verification.
- **Two platforms, one core** — identical logic and settings on Windows (`egui`) and Android (`Jetpack Compose` + `UniFFI`).

---

## Video

- **Original quality** — direct stream download without re-encoding (MKV: VP9 / AV1 / Opus).
- **Edit-ready** — H.264 MP4 or ProRes 422 HQ with constant FPS and HDR-to-SDR tone mapping.
- **Trimming & cleanup** — cut segments by timestamps, split by chapters (mix → individual tracks), SponsorBlock, subtitles, and thumbnails.
- **Auto-sorting & subscriptions** — organize by folders and channels, schedule automatic downloads for new uploads, and manage a pausable queue.

---

## Music

Supports links from Spotify, Apple Music, Yandex Music, VK, YouTube Music, SoundCloud, Deezer, and Tidal, as well as plain text search.

### Quality Presets
- **Medium** — native lossy (MP3 / AAC / Opus) with no transcoding and no P2P wait (~4–8 sec per track).
- **High (default)** — genuine FLAC: checks fast sources first, then falls back to P2P (~7–12 sec).
- **Hi-Res** — hunts for true 24-bit masters (24/192 > 24/96 > 16/44.1); lossy is excluded.
- **Custom** — manual source priority order in settings.

### Quality & Match Verification
- **Anti-fake FLAC** — spectral analysis catches MP3/AAC upconverts and immediately moves to the next source.
- **24-bit verification** — filters out zero-padded 24-bit files (16-bit disguised as 24-bit) and checks frequencies above 23 kHz via FFT.
- **Acoustic fingerprinting** — compares the downloaded track against a short reference (~0.7 sec) to reject wrong remixes or covers.
- **Version filter** — filters out unwanted features, radio edits, and censored versions (can be toggled off).

### 17 Sources & P2P
The cascade covers VK, Yandex Music, YouTube Music, SoundCloud, Deezer, a Hi-Res gateway (Tidal/Qobuz), Bandcamp, Zvuk, NetEase, Soulseek, trackers (including Torznab / Prowlarr / Jackett), and 6 more sources.

NetEase audio takes part in lossless searches when you set your own `MUSIC_U` cookie or a Meting/NCMA gateway pool via `VGD_NETEASE_GATEWAYS`. Restart the app after changing the gateway variable. Setup does not guarantee that a given track is available in FLAC. Direct metadata search and fallback synced lyrics remain available without configuring NetEase audio.

- **On-the-fly CUE splitting** — when downloading from P2P, only the requested track is pulled from an album image instead of the entire release.
- **Smart networking** — separate proxy routing for blocked services, direct connections for local ones, plus SOCKS5 support for P2P.
- **Metadata & archive** — cover art, tags, synced lyrics (`.lrc`), `.m3u8` playlists, and disk verification: if you delete a file locally, it automatically re-downloads on the next run.

---

## PC ↔ Android Sync (Phone Bridge)

Enable **Phone Bridge** in desktop settings and scan the QR code from VGD settings on your phone. If you open a pairing link through another app, confirm the import and scan the QR on your PC again to verify it.
- Update both devices and scan a fresh QR code to replace a legacy HTTP pairing. For manual pairing, use **copy code** on the PC and paste the full link alongside an address shown on that PC.
- The phone tries the advertised addresses in order over HTTPS and checks the PC certificate fingerprint from the QR before sending the one-time code. Pairing again revokes the previous phone. The sync bundle additionally uses AES-256-GCM.
- **Send to PC** accepts HTTP and HTTPS links. If the PC does not confirm the addition, check its queue before choosing a local download. Magnet links and text searches stay on the phone.

---

## Browser Extension & Spicetify

Adds a native download button directly to YouTube, Spotify, VK, TikTok, SoundCloud, Yandex Music, and other platforms. For desktop Spotify, one-click Spicetify integration is built in.

Playlist submissions stay in extension storage until the desktop confirms the same request ID. Update the desktop app before the extension. The desktop remembers the last 4,096 receipts during the current session.

### File recovery

Conversions prepare a temporary file before replacing the source. If a separate target already exists, the conversion reports a conflict and leaves the source in place. Settings are written via a temporary file; `settings.bak` holds the previous valid version. If neither copy is readable, preserve both files and restore a valid `settings.json` before saving again.

---

## Installation & Building

- **Windows:** download the `.exe` installer or `portable.zip` from the Releases page (`yt-dlp` and `ffmpeg` are bundled).
- **Android:** install the `.apk` (Android 8+). Supports background downloads, a Quick Settings tile for clipboard downloads, and Material You / One UI / HyperOS / iOS themes.
- **Build from source:** full instructions for Windows (`rust\build.ps1`), Rust (`cargo test --workspace`), and Android (`gradlew.bat assembleDebug`) are in [ARCHITECTURE.md](ARCHITECTURE.md) and [android/README.md](android/README.md).

---

## Themes (Windows)

**Theme Engine v2** supports optional packs: `theme-deltarune-friend.zip` (Dark World [FRIEND]) and `theme-deltarune-castle-funk.zip` (Castle Funk).

To install, extract the archive and keep the neighboring `assets/` folder, then choose the pack's `theme.json` in the app via **settings → appearance & updates → appearance → custom themes → import…**. The ZIP itself is not accepted directly.
