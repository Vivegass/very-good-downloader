# AGENTS.md — Very Good Downloader (VGD)

Single source of truth for **Parent Architects** (default: `GPT-6.2 Sol` high) and **Scoped Workers**:
- **Primary Workers (ChatGPT Plus):** `GPT-6 Luna` (`high`) for code/tests; `GPT-6.1 Terra` (`medium`) for visual UI.
- **Zero-Cost Fallback Workers (OpenCode Free tier — check active `/models` first to save Plus quota):**
  1. `SubQ Savant 1.4 Free` (top free pick, 4M context, no data training) — general Rust/Kotlin & large files.
  2. `Seaglass Alpha Free` (1M context, strong algorithmic accuracy) — isolated logic & tests.
  3. `Flint 1.1 Free` (262K MoE) — lightweight `i18n`/boilerplate edits only.
  4. `Muse Ember 1.1 Free` (1M multimodal, promo ends Dec 16) — use ONLY if current VPN region passes Meta geo-check; strictly enforce the 3-retry Stop Condition to prevent loops.
Keep context lean: read ONLY files required for the active task.


## 1. Architecture & Workspace Boundaries
Cross-platform video downloader & 16-source Lossless/Hi-Res music station (Windows + Android, shared Rust core).
- `rust/core` (`vgd-core`): Platform-independent core. **STRICT:** zero Windows, WebView, or GUI dependencies. Modules: `downloader/` (`mod.rs`, `music_dl.rs`), `music.rs`, `query.rs`, `media.rs`, `fingerprint.rs`, `accounts.rs`, `settings.rs`, `pool_breaker.rs`, `i18n.rs`, `bench.rs`, `p2p/` (`soulseek.rs`, `trackers.rs`, `torrent.rs`, `stream.rs`, `cue.rs`), `*_dl.rs`, `*_gw.rs`.
- `rust/desktop` (`vgd`): Windows `egui` (`bin/vgd-gui.rs`, `settings_ui.rs`, `ui_kit.rs`, `music_guide.rs`, `update_ui.rs`, `appearance.rs`), CLI (`bin/vgd.rs`), local/LAN IPC (`:38517`, `ipc.rs`, `lan.rs`), `tao/wry` WebView2 agents (`vk_web.rs`, `khinsider_web.rs`), `spotify_app.rs`.
  - **Desktop Theme Engine v2:** `appearance.rs` manages import/export; packages live in `%APPDATA%\VeryGoodDownloader\themes\<id>\theme.json` + `assets/` and are selected as `pack:<id>` (standalone JSON = `file:<id>`); covers 9-slice frames, custom font precedence, `perched` top-edge mascots and `home_corner_sprite`; new fields stay `#[serde(default)]`-compatible and tests use the `theme_v2_` prefix. Details: `ARCHITECTURE.md` → «Desktop Theme Engine v2».
- `rust/android` (`vgd-android`): Thin UniFFI bridge (`src/lib.rs`) mirroring `vgd-core` public enums/structs for Kotlin (`libvgd.so`).
- `android/app`: Kotlin + Jetpack Compose Material 3 (Android 8+, `targetSdk 35`). Key files: `Vgd.kt`, `I18n.kt`, `Lan.kt`, `Updater.kt`, `DownloadService.kt`, `SubsWorker.kt`, `VkAgent.kt`, `KhinsiderAgent.kt`, `ShareActivity.kt`, `ScanActivity.kt`, `ui/*`.
- `extension/`: MV3 browser extension (independent version `1.13.0`, `_locales/{en,ru}/`, `common.js`, `background.js`, site scripts).
- `spicetify/`: `spicetify/vgd.js` (embedded into `vgd-gui.exe` via `include_str!` with byte-exact sync check), root `manifest.json`.

## 2. Core Invariants (Non-Negotiable)
1. **Preserve Working Functionality:** Do NOT alter, refactor, or delete working logic outside the explicitly assigned task scope.
2. **Zero Unapproved Dependencies:** Do NOT add new crates (`Cargo.toml`), Gradle packages, or npm dependencies unless explicitly approved in the Contract (must preserve `rustls`/Android NDK compatibility).
3. **Single Version Source:** App version lives ONLY in `rust/Cargo.toml` (`[workspace.package] version = "2.2.0"`). `rust/build.ps1` and `android/app/build.gradle.kts` compute `versionCode` automatically. Never bump version unless explicitly instructed.
4. **UniFFI Bridge Sync (`vgd-core` -> `vgd-android`):** Any change to public `vgd-core` structs, enums, or signatures exposed to Android (`Settings`, `CascadeAttempt`, presets, callbacks) MUST update `rust/android/src/lib.rs` and pass Android compilation checks.
5. **Settings Backwards Compatibility (`settings.rs`):**
   - Every new field MUST have `#[serde(default)]`.
   - Preset switches (`PRESET_KEYS`) and LAN sync MUST NOT clobber secrets, `torznab_api_key`, device `language`, or LAN pairing tokens.
   - `music_order` migrations append new `accounts::SOURCES` to the end without resetting `custom_source_priority`.
6. **Platform UI Rules (Desktop vs Android):**
   - **Desktop (`docs/DESIGN_SYSTEM.md`, `ui_kit.rs`):** Style Cobalt × Material 3. **All desktop UI typography is strictly `lowercase`** in both Russian and English (`video | music`, `high | medium | hi-res`). Settings rows MUST use `divider` + `indexed_row` (registering bilingual RU/EN search keywords) + `HelpTip` for `(?)`. Never use unbounded-height `Layout::right_to_left` with `available_size()`. Avoid unsupported font glyphs (tofu `□`). Layout must compress cleanly down to `560 px` width without overlap; main omnibox preserves axis and `Heights::hero` (`Y = 96 px`). Log view is a single read-only `TextEdit::multiline` with stable `Id` and custom layouter (no selection reset on scroll).
   - **Android (`android/app/src/main/java/.../ui/`):** Uses native Jetpack Compose Material You (`Theme.kt` / `Kit.kt` untouched unless explicitly assigned) with **standard sentence case** — NEVER apply desktop `lowercase` rules to Android UI.
7. **100% Localization (`i18n`):**
   - Zero hardcoded user-facing strings. Use `i18n::tr(ru, en)` / `tr_format!` (Rust), `I18n.kt` + `values` / `values-ru` (Android), `VGD.t(ru, en)` / `_locales` (JS), keeping `docs/I18N_DICTIONARY_EN.json` consistent.
8. **Unit Test Isolation:**
   - Tests MUST NEVER read or mutate live `%APPDATA%\VeryGoodDownloader`. Always use `*_in(temp_dir)` or injectable loaders.
9. **Network & Cancellation Discipline:**
   - All network clients, streams, WebView callbacks, and child processes (`ffmpeg` / `yt-dlp`) must enforce explicit connect/read/total timeouts, TCP keep-alive, and cancellation tokens so VPN/TUN/SOCKS5 restarts never deadlock queues.
10. **DRM & License Hygiene:**
    - Never bypass Widevine/PlayPlay/FairPlay or pull audio streams directly from Spotify/Apple/Amazon servers (metadata/passport resolution only). Write clean-room Rust/Kotlin only.

## 3. Build & Verification Environment
*(Paths below are primary Windows workstation defaults — verify path existence first and fall back to active environment variables on laptop/CI).*
- **Rust checks:**
  - Core: `cargo test --manifest-path rust/Cargo.toml -p vgd-core`
  - Desktop: `cargo check --manifest-path rust/Cargo.toml -p vgd`
  - Android bridge (fast check): `cargo check --manifest-path rust/Cargo.toml -p vgd-android`
  - Android NDK (default `ANDROID_NDK_HOME=D:\Android\Sdk\ndk\28.2.13676358`): `cargo ndk -t arm64-v8a check --manifest-path rust/Cargo.toml -p vgd-core -p vgd-android`
- **Android Gradle (`android/`):**
  - **STRICT:** Gradle `8.14.7` fails on Java 25. Use JDK 21 (workstation defaults: `C:\jdk21` or `C:\Program Files\Java\jdk-21.0.11`), `GRADLE_USER_HOME=D:\Android\.gradle` (if `D:\` exists), and strip stray double quotes from `PATH` entries before running `gradlew.bat` (run `gradlew.bat --stop` if daemon cached a broken `PATH`).
  - Release OTA compatibility requires unified `keystore.properties` signing.
- **Runtime gotchas:** Close tray `vgd-gui.exe` before launching a new desktop build (single-instance mutex). Never `git push` or publish releases without explicit user confirmation.

## 4. Orchestration & Worker Protocol (Sky Discipline)
Follow **Contract -> Scoped Execution -> Receipt** to minimize token usage and prevent context bloat:

- **Test-First Acceptance (Sky TDD Rule):** Parent MUST specify a targeted unit test filter in `Acceptance Check` (e.g., `cargo test --manifest-path rust/Cargo.toml -p vgd-core <specific_test_name>`) — either an existing test or exact assertions the worker must add and pass. Parent NEVER runs routine intermediate compile loops on behalf of workers.
- **Crate-Separated Parallelism Rule:** Parallel workers in the shared working tree MUST target distinct crates (e.g. one worker in `rust/core`, another in `rust/desktop` or `rust/android`). Never run parallel workers modifying the same crate without separate `git worktree` isolation.
- **Explicit Worker Model & Approval:** Always specify an explicit `model` when spawning a worker (never leave `general` on default parent inheritance). Prefer Free-tier workers for routine/isolated tasks, and use Plus workers (`GPT-6 Luna` / `GPT-6.1 Terra`) when complex reasoning or UI polish is needed — always confirm with the user before dispatching a new contract.
- **Parallel Workspace Isolation (No Cargo Collisions):** NEVER spawn multiple parallel workers editing the SAME crate (`vgd-core`) inside a single shared working tree — concurrent partial edits will break each other's `cargo test` runs! Either:
  1. Isolate parallel workers in separate `git worktree` directories (set shared `CARGO_TARGET_DIR` or clean up worktree `target/` after merge), OR
  2. Group/serialize workers touching the same crate so each worker compiles and passes its `Acceptance Check` cleanly on its own before returning the receipt.
- **Crate-Separated Parallelism Rule:** In the shared working tree, parallel workers MUST target distinct crates — e.g. one worker in `rust/core` (`vgd-core`) and another in `rust/desktop` (`vgd`) or `rust/android` (`vgd-android`). Never run parallel workers that modify the same crate without separate `git worktree` isolation.
- **Atomic Worker Budget:** Keep each worker contract focused on **1 mechanism, ≤ 3 write-scope files, and ≤ 3 new tests** so workers finish cleanly in a single pass without hitting step/output limits.

### Parent Architect Role
- Locate exact root causes and design types/signatures before spawning workers.
- If public `vgd-core` types change, include `rust/android/src/lib.rs` in scope and Android check in `Acceptance Check`.
- Pass a bounded **Contract** per worker:
  1. `Task`: Exact behavioral change required.
  2. `Inputs (Read-Only)`: Explicit file paths & symbols (keep worker input budget **< 192 KB**; never dump chat history).
  3. `Allowed Changes (Write-Scope)`: Strict whitelist of files the worker may create or edit.
  4. `Acceptance Check`: Exact test/check command(s) that must exit `0`.
- **Git & Worktrees:** Parent owns git history. Before spawning `git worktree` workers, ensure clean working state; delete worktree `target/` dirs immediately after merge to avoid 30+ GB disk bloat.

### Scoped Worker Role
- **Stay in Scope:** Read ONLY `Inputs` (plus directly referenced local types needed to compile). Do NOT scan unrelated crates.
- **Write & Git Guard:** Modify ONLY files in `Allowed Changes`. **FORBIDDEN for workers:** `git commit`, `git push`, `git reset`, `git checkout --`, or editing out-of-scope files.
- **Stop Condition (Max 3 Retries):** Run the `Acceptance Check`. If it fails, attempt at most **3 targeted fixes**. NEVER delete, weaken, or skip existing tests/assertions to force a pass. If still failing after 3 attempts, stop immediately and report `Status: FAIL` with the exact error.
- **Terminal Receipt Only:** Do NOT paste raw build logs or full file contents back to Parent. Return a compact 5-line receipt:
  - `Status`: `PASS` | `FAIL`
  - `Changed Files`: `git diff --stat` summary
  - `Summary`: 1–3 bullets of exact logic changed
  - `Check Run`: exact command + exit code / test count
  - `Notes/Blockers`: empty unless blocked or failed after 3 attempts
