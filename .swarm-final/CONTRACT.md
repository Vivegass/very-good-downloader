# VGD final swarm contract (feat/f1 → feat/f2 → feat/f3)

Репозиторий: `D:\WORK\Very Good Downloader\YouTubeDownloader`, ветка `main`, версия `1.18.0` (в `rust/Cargo.toml` НЕ менять).
Оркестратор мержит ветки в порядке **f1 → f2 → f3**; при конфликтах — по этому документу.

Жёсткие ограничения для всех:
- `custom_source_priority` не ломать (строгий список пользователя — истина, автоподъём P2P только в обычном режиме).
- `rust/Cargo.toml` (workspace) и `rust/core/Cargo.toml` `version` не менять.
- Весь новый Desktop UI — только через `indexed_row` + `ui_kit::SettingCard::divider`, бейджи `ui_kit::StatusBadge`, без наложений (см. `docs/DESIGN_SYSTEM.md` §6.3).
- Стиль кода: комментарии и подписи строчными (lowercase), форматирование `cargo fmt`.

---

## A. `rust/core/src/accounts.rs` (трогают f1 и f3)

### A.1. f1 — NetEase активен по умолчанию
GD Studio работает бесплатно, поэтому:

```rust
/// NetEase (GD Studio) работает бесплатно из коробки: MUSIC_U и свои шлюзы
/// остались только резервом/override, активность от них больше не зависит.
pub fn netease_ready(s: &Settings) -> bool { true }
```

- `netease_ready_with` **удалить вместе с её тестами** (аккуратнее: функция была только для тестов).
- Тест `netease_needs_cookie_gateways_or_explicit_choice` заменить на проверку, что `netease` активен на дефолтных настройках и `active(&s, "netease")` == true.
- Комментарий над `SOURCES`: строку про `netease` заменить на:
  `/// netease — GD Studio Music API (бесплатный шлюз, lossless только настоящий FLAC), MUSIC_U и VGD_NETEASE_GATEWAYS — резерв/override;`
- Комментарий над `active` («NetEase без VIP-cookie…») заменить: NetEase активен всегда, живой шлюз сам решает.
- В `music_dl.rs` **f1 удаляет только** блок-заглушку (зона f2, но это исключение, оговорено контрактом):
  строки `if kind == "netease" && !crate::accounts::netease_ready(&self.s) { … skipped "нет MUSIC_U или шлюзов NetEase" … }` (блок ~1006–1015, включая комментарий «Без MUSIC_U/шлюзов…») — целиком удалить.
- Больше в `music_dl.rs` f1 ничего не трогает. `netease_music_u` в UI и настройках остаётся как есть.

### A.2. f3 — KHInsider возвращается в авто-каскад, активен только при `state == ready`
- В `active(s, kind)` добавить ветку:
  `"khinsider" => crate::khinsider_dl::state_ready(),`
- В `source_order` удалить строку `order.retain(|k| *k != "khinsider");` и комментарий над ней
  («KHInsider в авто-каскаде всегда упирается в Cloudflare 403…») — заменить на:
  `// KHInsider участвует в авто-каскаде только когда проверка Cloudflare пройдена (khinsider_state == ready).`
- Комментарий над `SOURCES`: строку про `khinsider` заменить на:
  `/// khinsider — осты игр с KHInsider (FLAC в lossless, MP3 в lossy), активен после проверки Cloudflare;`
- Тест `strict_custom_order_is_not_extended_with_new_sources`: в обычном режиме khinsider теперь
  присутствует в порядке (после ia, перед netease); строгий список по-прежнему уважает khinsider.
- Чтение состояния — только `crate::khinsider_dl::state_ready()` (см. C). В `accounts.rs` новых публичных функций не добавлять.

Конфликт комментариев над `SOURCES` (f1 и f3 правят соседние строки) — резолвит оркестратор по этим формулировкам.

---

## B. `rust/core/src/downloader/music_dl.rs` (владелец f2; f3 вписывается поверх)

### B.1. Новый пост-обработчик (f2)
```rust
/// Пост-обработка файла прямого источника (Internet Archive, KHInsider, WAV→FLAC):
/// теги через ffmpeg со стрим-копированием аудио (`-c:a copy`), обложка, `.lrc`.
/// Никогда не роняет скачивание: любая ошибка — только строка в журнал.
fn tag_direct_file(&mut self, path: &Path, want: &Track, num: usize, from: &str)
```
Правила:
- ffmpeg: `-map 0:a -map 1 -c:a copy` (аудио НЕ перекодируется), обложка отдельным входом `-i cover.jpg`,
  временный файл рядом + rename поверх исходного; `num > 0` → тег track_number.
- Обложка: `want.cover` или, для KHInsider, обложка альбома (см. B.3); нет обложки — только теги.
- `.lrc` (если `self.s.lyrics`): `music::lrclib(t)`, иначе `crate::netease_gw::lyrics_lrc` — так же, как в `music_download`; пишется `path.with_extension("lrc")`.
- Вызывать после успешного скачивания/перекодирования, ДО возврата `Got` (проверка `anti_fake_ok` у вызывающих остаётся после).
- Имя файла не менять (`.music_archive.txt` и переиспользование треков ломать нельзя).

### B.2. Точки вызова (f2; f3 сохраняет эти строки при своей правке khinsider-пути)
Точные сигнатуры после f2 (параметр `num` добавлен):
```rust
fn music_khinsider_track(&mut self, want: &Track, num: usize, dir: &Path, name: Option<&str>) -> R<Got>
fn music_khinsider_key(&mut self, key: &str, want: &Track, num: usize, dir: &Path, name: Option<&str>) -> R<Got>
fn music_khinsider_page(&mut self, page_url: &str, want: &Track, num: usize, dir: &Path, name: Option<&str>) -> R<Got>
fn music_ia_track(&mut self, want: &Track, num: usize, dir: &Path, name: Option<&str>) -> R<Got>
fn music_ia_key(&mut self, key: &str, want: &Track, num: usize, dir: &Path, name: Option<&str>) -> R<Got>
fn music_ia_search(&mut self, q: &str, aliases: &[String], want: &Track, num: usize, dir: &Path, stem: &str, state: &mut IaSearchState) -> R<Option<Got>>
```
Вызовы `self.tag_direct_file(...)`:
- `music_ia_search`: после `let path = self.wav_to_flac(&dst)?;` — `self.tag_direct_file(&path, want, num, "Internet Archive");`
- `music_bandcamp_key`: после `let path = self.wav_to_flac(&raw)?;` — `self.tag_direct_file(&path, want, num, "Bandcamp");`
- `music_ia_key`: после скачивания — `self.tag_direct_file(&dst, want, num, "Internet Archive");`
- `music_khinsider_page`: после `crate::khinsider_dl::download(...)` — `self.tag_direct_file(&dst, want, num, "KHInsider");`
- Вызывающие (`music_track`, блок `khinsider:`/`ia:` ключей) передают `num` дальше.

### B.3. Обложка KHInsider
`music_khinsider_track` уже разбирает `Album.cover` (vgmsite.com) — f2 кладёт её в обложку
(скачать во временный файл, передать в `tag_direct_file`; простейший путь — передавать через поле
`want.cover.clone()` на локальной копии `Track`, не мутируя внешние данные).

### B.4. KHInsider-путь (f3 интеграцию делает БЕЗ правок `music_dl.rs`)
Воркер 3 **не трогает `music_dl.rs` совсем**: агентская маршрутизация целиком внутри
`khinsider_dl.rs` — все страницы KHInsider (`fetch`, `search_albums`) прозрачно идут через
агента, когда он зарегистрирован и `state == ready` (см. C.1/C.3), иначе — обычный HTTP.
Вызовы из `music_dl.rs` (`crate::khinsider_dl::fetch/search_albums/…`) сохраняют сигнатуры.
Причина отказа («проверка Cloudflare…») попадает в `CascadeAttempt` штатно — через
`self.cascade(kind, "failed", first_line(&m))`, который уже есть у вызывающих.

### B.5. Юнит-тесты f2
Хотя бы один тест в `music_dl.rs::tests` на чистую часть нового кода (без сети и ffmpeg —
например, сборка аргументов ffmpeg из `Track`/`num`, имя `.lrc`, поведение `num == 0`).
Прогон: `cargo test -p vgd-core --features p2p`.

---

## C. KHInsider: ядро `rust/core/src/khinsider_dl.rs` (f3)

### C.1. Агент JS
`pub const KHINSIDER_AGENT_JS: &str = include_str!("khinsider_agent.js");` (файл `rust/core/src/khinsider_agent.js`).
Общий для WebView2 и Android. Протокол страницы (как у `vk_agent.js` — мост `window.ipc.postMessage`):
- на старте: если `document.title`/DOM содержат Cloudflare-челлендж («Just a moment», «cf-chl») —
  `post({type:"state", state:"expired"})`; иначе `post({type:"state", state:"ready"})`.
- `window.__vgdKhiFetch(rid, url)` — асинхронный fetch страницы в контексте сайта
  (`fetch(url, {credentials:"include"})`):
  ответ 403/503 или «Just a moment» в тексте → `post({rid, error:"cloudflare_expired", reason})`;
  иначе `post({rid, status, text})` — status это HTTP-код, text это HTML страницы.
  (Разбор альбомов/треков и выбор файла делает Rust — один парсер, протестирован.)
- Ссылки файлов по-прежнему проверяет Rust (`safe_file_url`: хост khinsider/vgm*, путь `/soundtracks/` или `/ost/`);
  скачивание файла — обычный HTTP `download()` (CDN-хост файл не за челленджем).

### C.2. Трейт и регистрация (по образцу `vk.rs`)
```rust
/// «Невидимый браузер» с khinsider.com: отдаёт HTML страниц khinsider с куками пользователя.
pub trait KhinsiderBackend: Send + Sync {
    /// HTML страницы (fetch в контексте сайта). Err("cloudflare_expired: …") — проверка истекла.
    fn direct_fetch(&self, url: &str) -> Result<String, String>;
}
static BACKEND: RwLock<Option<Arc<dyn KhinsiderBackend>>> …
pub fn set_backend(b: Arc<dyn KhinsiderBackend>);
fn backend() -> Option<Arc<dyn KhinsiderBackend>>;
```

### C.3. Файл состояния и маршрутизация страниц
```rust
pub const STATE_READY: &str = "ready";
pub const STATE_EXPIRED: &str = "expired";
pub const STATE_NONE: &str = "none";
pub fn state_file() -> PathBuf            // appinfo::data_dir().join("khinsider_state.json")
pub fn read_state() -> String             // "none" по умолчанию / нет файла
pub fn write_state(state: &str)           // атомарная запись JSON {"state":"…","checked":<unix>}
pub fn state_ready() -> bool              // read_state() == STATE_READY
```
- Кто пишет `ready`: окно входа (desktop `--khinsider-login` при чистом DOM) и Android `LoginActivity`
  MODE_KHINSIDER (через UniFFI `khinsider_set_state("ready")`).
- Кто пишет `expired`: ядро при `Err` агента/HTTP содержащей `cloudflare_expired`, когда был `ready`.
- `read_state()` дёшев (маленький файл); кэш не обязателен.
- Маршрутизация страниц: единый приватный помощник `page_html(url) -> Result<String, String>`:
  1) если бэкенд зарегистрирован И `state_ready()` → `direct_fetch(url)` через агента
     (браузерные куки пользователя; Err содержащий `cloudflare_expired` → `write_state(STATE_EXPIRED)` и
     вернуть ошибку с понятным текстом «проверка Cloudflare устарела — пройдите её заново в настройках»);
  2) иначе обычный `req(url).send()` как сейчас; Cloudflare-блок при `state_ready()` → `write_state(STATE_EXPIRED)`.
  `fetch()` и `search_albums()` идут через `page_html()`. Внешние сигнатуры не меняются.

### C.4. Десктоп-мост `rust/desktop/src/khinsider_web.rs` (по образцу `vk_web.rs`)
- `fn webview_dir() -> PathBuf { data_dir().join("webview2") }` — общий профиль с VK.
- `pub fn state() -> String` — обёртка над `vgd_core::khinsider_dl::read_state()` (для UI).
- `pub fn open_login()` — запуск `gui_exe().arg("--khinsider-login")`.
- `pub struct WebView2Khinsider; impl vgd_core::khinsider_dl::KhinsiderBackend for WebView2Khinsider` —
  ленивый скрытый процесс `--khinsider-agent`, JSON-lines stdin/stdout с `rid`, таймаут ответа 30 с,
  повторный старт при смерти процесса, кэш последней неудачи (как в `vk_web.rs::call`).
- `pub fn install()` — `vgd_core::khinsider_dl::set_backend(Arc::new(WebView2Khinsider));`
  (вызов рядом с `vgd::vk_web::install()` в `vgd-gui.rs`).
- `pub fn run_window(login: bool)` (tao + wry, `WebContext::new(Some(webview_dir()))`):
  - `login`: видимое окно `https://khinsider.com/`, `AGENT_JS` инициализационным скриптом; IPC
    `{type:"state", state}` → запись файла состояния; `state == "ready"` → выход (ControlFlow::Exit).
  - `!login` (агент): скрытое окно `https://downloads.khinsider.com/`; stdin-строки
    `{rid, url}` → `window.__vgdKhiFetch(rid, url_json)` через proxy-событие;
    все сообщения страницы (state и ответы rid) дублируются в stdout по строке JSON.
- В `vgd-gui.rs` в `main()` рядом с `--vk-login`/`--vk-agent` добавить
  `--khinsider-login` / `--khinsider-agent` → `vgd::khinsider_web::run_window(login)`.

### C.5. UniFFI `rust/android/src/lib.rs`
```rust
#[uniffi::export(with_foreign)]
pub trait KhinsiderSearcher: Send + Sync {
    /// HTML страницы khinsider с куками пользователя; Err("cloudflare_expired: …") — истекла.
    fn direct_fetch(&self, url: String) -> Result<String, VgdError>;
}

struct KhinsiderBridge(Arc<dyn KhinsiderSearcher>);
impl vgd_core::khinsider_dl::KhinsiderBackend for KhinsiderBridge { … }

#[uniffi::export] pub fn set_khinsider_searcher(s: Arc<dyn KhinsiderSearcher>);
#[uniffi::export] pub fn khinsider_agent_js() -> String;      // KHINSIDER_AGENT_JS
#[uniffi::export] pub fn khinsider_state() -> String;          // read_state()
#[uniffi::export] pub fn khinsider_set_state(state: String);   // write_state()
```

### C.6. Android `KhinsiderAgent.kt` (по образцу `VkAgent.kt`)
- `object KhinsiderAgent : io.github.vivegass.vgd.core.KhinsiderSearcher`;
  скрытый WebView `https://downloads.khinsider.com/`, `DESKTOP_UA` (та же строка, что в VkAgent),
  `Bridge` с `@JavascriptInterface post(s)`, мост `window.ipc = {postMessage: s => VgdBridge.post(s)}` + `khinsiderAgentJs()`.
- `{type:"state"}` от страницы: при `expired` — ядро узнает из state-файла; агент перезапускается
  (`reset()` + lazy-заново) после следующего входа.
- `directFetch(url)`: lazy-инициализация WebView (главная нить), `rid`, CountDownLatch,
  вызов `window.__vgdKhiFetch(rid, url)`, ответ `{rid, status, text}` → text,
  `{rid, error}` → `VgdException.Failed("$error: $reason")`.
- Регистрация в `Vgd.kt`: `io.github.vivegass.vgd.core.setKhinsiderSearcher(KhinsiderAgent)` после `setVkSearcher`.

### C.7. Android `LoginActivity.kt`
- Константы: `const val KHINSIDER = "khinsider"`, `const val MODE_KHINSIDER = "khinsider"`.
- Заголовок «Проверка KHInsider», старт `https://khinsider.com/`, UA — десктопный (как у VkAgent,
  Cloudflare строг к мобильному WebView).
- В `checkSession`/`onPageFinished`: чистый DOM (нет «Just a moment»/cf-челленджа) →
  `CookieManager.getInstance().flush()`, `io.github.vivegass.vgd.core.khinsiderSetState("ready")`
  (в try/catch — ядро может быть не готово), `done(KHINSIDER)` (закрытие).
- Cloudflare-челлендж на экране — ничего не делать (пользователь решает капчу сам).

### C.8. Android `ui/Settings.kt` (вкладка «Аккаунты»)
- В `SettingsEnv`: `val khiState: String = "none"`.
- В `SettingsHandler`: `fun khinsider() {}`.
- В группе «Аккаунты» между NetEase и Звуком:
  `nav("KHInsider", value = when(khiState){ "ready" -> "Активен"; "expired" -> "Нужно обновить"; else -> "Не пройдена" }, subtitle = "Осты игр: FLAC/MP3 с khinsider.com — после проверки Cloudflare в окне входа", icon = Icons.Rounded.MusicNote, tint = Tint.PURPLE) { h.khinsider() }`
- Провайдер handler'а (в `App.kt` — место, где VK-строка вызывает `h.vkLogin`) — `h.khinsider()` →
  `startActivity(LoginActivity.intent(ctx, LoginActivity.KHINSIDER, LoginActivity.MODE_KHINSIDER))`;
  `env.khiState` заполняется там же, где `vkLogged` (`io.github.vivegass.vgd.core.khinsiderState()`).
- Экран состояний (`env`-сборка) правит ТОЛЬКО воркер 3; строки других воркеров не трогать.

### C.9. Desktop `settings_ui.rs` (вкладка «аккаунты и доступ»)
После `self.ui_netease_row(ui);`:
```rust
ui_kit::SettingCard::divider(ui);
self.ui_khinsider_row(ui);
```
(перед `ui_zvuk_row`; свой divider для zvuk остаётся). Реализация:
```rust
fn ui_khinsider_row(&mut self, ui: &mut egui::Ui) {
    let state = vgd::khinsider_web::state(); // "ready" | "expired" | "none"
    let (kind, label) = match state.as_str() {
        "ready"   => (ui_kit::StatusKind::Ok,      "активен"),
        "expired" => (ui_kit::StatusKind::Warn,    "нужно обновить"),
        _         => (ui_kit::StatusKind::Neutral, "не пройден"),
    };
    indexed_row(ui, "khinsider (cloudflare)", "осты игр с khinsider.com: flac в lossless и mp3 в lossy; сайт за cloudflare — раз в пару недель подтверждайте проверку", Some(ui_kit::StatusBadge::new(kind, label)), |ui| {
        if small_button("пройти проверку").min_width(dens(156.0)).show(ui).clicked() {
            if let Err(error) = vgd::khinsider_web::open_login() { self.status = format!("khinsider: {error}"); }
        }
    });
}
```
Мелкая правка допускается, но: строго `divider` + `indexed_row`, бейдж слева, одна кнопка справа.

### C.10. Проверки f3
- `cargo check -p vgd --bin vgd-gui` (в `rust/`)
- `cargo ndk -t arm64-v8a check -p vgd-core -p vgd-android` (в `rust/`)
- Тест ядра: разбор state-файла (`read_state`/`write_state`/`state_ready`) — временная папка, без сети.

---

## D. NetEase GD Studio (`rust/core/src/netease_gw.rs`, f1)

- Удалить `https://api.injahow.cn/meting` из `BUILTIN_GATEWAYS`; встроенный пул остаётся пустым по умолчанию
  (тест `gateway_list_parsing` обновить).
- Порядок попыток в `download_lossless`:
  1. `VGD_NETEASE_GATEWAYS` (override; пул как сейчас, все диалекты Meting/NCMA сохранены);
  2. **GD Studio Music API** `https://gdstudio.xyz`:
     - поиск `GET /?types=search&source=netease&name={query}&count=5&pages=1` → массив
       `[{"url_id":…|id…,"name":…,"artist":[…|str],…}]` (поддержать `url_id` и `id`, строку и число);
       кандидат фильтруется `candidate_matches` + те же правила (совпадение названия и артиста);
     - поток `GET /?types=url&source=netease&id={id}&br=999` → `{url, br, size, …}`;
       скачанный файл — только magic `fLaC`; если ответ `br < 740` (или нет url) — повтор с `br=740`;
       если и там нет lossless (br < 740 или не fLaC) — netease-ветка не удалась;
     - фоллбэк **kuwo на том же шлюзе**: поиск `?types=search&source=kuwo&name=…&count=5&pages=1` →
       поток `?types=url&source=kuwo&id={id}&br=999` — тот же gate br ≥ 740 + `fLaC`;
  3. резерв `netease_music_u` (прямые `music.163.com/api/…` — без изменений).
- Анти-фриз: все сетевые запросы GD Studio — таймаут **8 с** (`timeout(8)`), connect 5 с,
  **`.retries(0)`** (никаких повторов http.rs). Пул из `VGD_NETEASE_GATEWAYS` сохраняет свои таймауты/кулдауны.
- `lyrics_lrc` остаётся рабочим: GD `?types=lyric&source=netease&id={id}` → шлюзы (если заданы) → MUSIC_U.
- Тесты: парсинг ответов поиска GD (`url_id`/`id`, артист-строка и массив), отбор br (<740 отклоняется,
  740/999 проходят), kuwo-фоллбэк выбирается только после неудачи netease, константы таймаутов.
- Прогон: `cargo test -p vgd-core netease`.
- `accounts.rs` — см. A.1. Логику `custom_source_priority` не менять.

---

## E. Порядок мержа и проверка оркестратора
1. `main` ← `feat/f1-netease-gd` ← `feat/f2-ia-tagger` ← `feat/f3-khi-webview`.
   Пересечения: `accounts.rs` (f1+f3 — соседние комментарии над `SOURCES`, резолв по формулировкам A.1/A.2);
   `music_dl.rs` принадлежит только f2 (f3 его не трогает).
2. UI-ревью строки khinsider (`settings_ui.rs`, `Settings.kt`) по `docs/DESIGN_SYSTEM.md`.
3. Полный прогон: `cargo test --workspace`; `cargo check -p vgd --bin vgd-gui`;
   `cargo ndk -t arm64-v8a check -p vgd-core -p vgd-android`; `gradlew.bat testDebugUnitTest assembleDebug`
   (JDK ≤ 24, например `C:\Program Files\Java\jdk-21.0.11` — Java 25 несовместима с Gradle 8.14.7).
