# .swarm-polish/CONTRACT.md — контракт роя «полировка 6 багов» (VGD 1.18.0)

Рой: 3 воркера в изолированных worktrees (`../vgd-polish-swarm/`), слияние в `main`
в порядке **p1 → p2 → p3**. Контракт обязательный: он фиксирует имена, строки UI,
сигнатуры и зоны файлов, чтобы ветки слились без конфликтов и с первого раза.

## 0. Жёсткие правила для всех воркеров

1. Версию в `rust/Cargo.toml` **не менять** (1.18.0). Не трогать `[workspace.package]` и профили.
2. UI строго по `docs/DESIGN_SYSTEM.md` и `rust/desktop/src/bin/gui/ui_kit.rs`:
   - никаких тофу `□` (глифов, которых нет в шрифте): обычные ASCII-знаки (`?`) в тексте,
     значки только из набора `I_*` (Segoe MDL2) через `ui_kit::Button::icon(..)`;
   - никаких `with_layout`/`allocate_ui_with_layout` без явной высоты строки внутри
     вертикальных страниц: шапки — фиксированной высоты (24..28 px);
   - подсказки строк — через `ui_kit::HelpTip` (hover/клик-поповер), не вечный абзац под строкой.
3. Стиль кода и сообщений коммитов — как у соседних коммитов репозитория
   (`fix(gui): …`, `feat(core): …`, текст описания на русском). По одному (или несколько
   логичных) коммитов на воркера, ветка от `main`.
4. Не трогать чужие зоны (раздел 1). Общие файлы — только по сниппетам раздела 3,
   текст сниппетов воспроизводить **посимвольно** (иначе merge-конфликт).
5. Перед завершением: `cargo check -p vgd --bin vgd-gui` и `cargo test -p vgd` (в `rust/`)
   зелёные. У воркеров 2 и 3 — плюс их юнит-тесты из разделов 4–5.

## 1. Зоны файлов

| Воркер | Владеет (может менять) |
|---|---|
| W1 `fix/p1-ui` | `rust/desktop/src/bin/vgd-gui.rs`, `bin/gui/{settings_ui,ui_kit,music_guide}.rs`, `rust/desktop/src/spotify_app.rs`; в `rust/core/src/settings.rs` — ТОЛЬКО сниппеты раздела 3 |
| W2 `fix/p2-feat-filter` | `rust/core/src/music.rs`, `catalog.rs`, `downloader.rs` (аксессор), `downloader/music_dl.rs`, `bandcamp_dl.rs`, `spicetify/vgd.js`, `extension/spotify.js`; в `rust/core/src/settings.rs` — ТОЛЬКО сниппеты раздела 3 |
| W3 `fix/p3-khi-cf` | `rust/core/src/khinsider_dl.rs`, `khinsider_agent.js`, `rust/desktop/src/khinsider_web.rs`; в `downloader/music_dl.rs` — ТОЛЬКО функции `high_order`/`hires_order`/порядок каскада и их тесты |

Совместно редактируемый файл у W2/W3 — `downloader/music_dl.rs`, но участки не
пересекаются (W2: reference-лог `build_reference_frames`, guard `.bandcamp_tmp`,
включение `allow_variants`; W3: `high_order`/`hires_order` внизу файла). Merge-конфликта не будет.

## 2. Общая спецификация: `allow_variants` («фиты, ремиксы и каверы»)

Поле добавляют **оба** воркера (W1 для UI-свитча, W2 для логики) одинаковыми сниппетами.

### 2.1 `rust/core/src/settings.rs`, struct `Settings` — после поля `guide_dismissed`:

```rust
    /// «фиты, ремиксы и каверы»: разрешать версии with/feat/remix/mix/cover,
    /// которых не было в запросе (по умолчанию строго отсекаются).
    #[serde(default)]
    pub allow_variants: bool,
```

### 2.2 `rust/core/src/settings.rs`, struct `JobOpts` — после поля `verify_audio`:

```rust
    /// «фиты, ремиксы и каверы» на эту задачу (`None` — значение из настроек)
    #[serde(default)]
    pub allow_variants: Option<bool>,
```

### 2.3 `rust/core/src/downloader.rs` — рядом с `verify_audio_on()` (W2):

```rust
    /// «фиты, ремиксы и каверы» разрешены: `opts.allow_variants` → `s.allow_variants`.
    fn allow_variants_on(&self) -> bool {
        self.opts.allow_variants.unwrap_or(self.s.allow_variants)
    }
```

### 2.4 Логика ядра (W2):

- `music.rs`: модульный переключатель `variants` (`AtomicBool`, по умолчанию `false`
  = строгий режим): `pub fn set_variants_allowed(bool)` / `pub fn variants_allowed() -> bool`.
- `music::matches` в строгом режиме дополнительно отклоняет кандидатов с гостевым
  участием: маркеры `with`, `feat`, `ft`, `featuring` в названии кандидата (в скобках
  или как отдельные слова), если имя гостя не входит в `want.artist`/`want.title`.
  Текущий список отклонений (`remix`, `mix`, `cover`, `live`, `slowed`, `sped`,
  `nightcore`, `reverb`, `8d`, `instrumental`, `karaoke`) сохраняется.
- При `set_variants_allowed(true)` гостевые/ремикс-кандидаты разрешаются, и порог
  сверки по звуку (`fingerprint::SAME_MIN`) для них ослабляется (например −0.05,
  не ниже разумного минимума).
- Включение: у Downloader-а на границе начала разбора трека каскадом
  (`allow_variants_on()` → `music::set_variants_allowed(..)`).
- `catalog.rs` (поиск GUI): `variant_penalty` дополняется гостевыми маркерами,
  чтобы `(with JENNIE)` и ремиксы уходили вниз выдачи.
- Точка, ради которой всё затевалось: `music::catalog_preview_url` (Deezer/iTunes
  эталон) при поиске сольного `Tame Impala — Dracula` НЕ должен выбрать
  `Dracula (with JENNIE)` — строгий `matches` это закрывает.
- Регрессионный тест: `Dracula` vs `Dracula (with JENNIE)` и
  `Dracula (with JENNIE) (Boys Noize Disko Version)` — строгий режим отклоняет оба,
  разрешённый (`set_variants_allowed(true)`) — допускает. Тест возвращает переключатель
  в исходное состояние (`false`).

### 2.5 UI-свитч (W1, карточка 2 «параметров» в режиме музыки, `vgd-gui.rs`):

После строки `проверка звука и спектра` (с разделителем `divider(ui)` между ними):

```rust
            divider(ui);
            row(
                ui,
                "фиты, ремиксы и каверы",
                "если выключено — строго пропускает чужие фиты (with/feat), ремиксы, slowed и каверы, которых не было в запросе.",
                |ui| {
                    toggle(ui, &mut draft.allow_variants);
                },
            );
```

Проводка: `MusicDraft.allow_variants: bool` (+ `from_settings`, `differs_from`),
в `job_opts_for_mode`: `o.allow_variants = Some(self.music_draft.allow_variants);`
(в музыке, вместе с остальными `Some(..)`).

## 3. Задания W1 (`fix/p1-ui`) — UI-полировка

1. **Дыра ~450 px на вкладке «Аккаунты и доступ» (`settings_ui.rs`, `ui_settings_accounts`)**:
   сейчас после `section(..)` стоит `ui.with_layout(Layout::right_to_left(..), …)` —
   egui отдаёт такому ребёнку ВСЮ оставшуюся высоту ⇒ пустая чёрная дыра, карточка ВК
   уезжает за край. Исправление: заголовок `вход в сервисы` и кнопка шпаргалки —
   в ОДНОЙ горизонтальной строке фиксированной высоты (24..28 px, `allocate_ui_with_layout`
   с явными размером), карточка аккаунтов начинается сразу под ней (обычный `Spacing`).
   Реализация: новый помощник `section_action(ui, tab, title, add)` в `settings_ui.rs`
   (внутри — тот же `set_group(tab, title)`, что и у `section`), использованный только
   для этой секции; строку `accounts_button` из неё убрать, старый `with_layout`-блок удалить.
2. **Тофу `□`**: в `music_guide.rs` у `accounts_button` и `guide_chip` убрать
   `.icon('?')` (глиф `?` рисуется в шрифте значков Segoe MDL2, где его нет → квадратик).
   Текст кнопки: `? какие аккаунты нужны`, чипа: `? гид` — `?` в обычном тексте шрифта.
   Кнопку в шапке секции (`section_action`) рисует `accounts_button`.
3. **Плейсхолдеры Omnibox (`vgd-gui.rs`, ~строки 2047–2051)**: сократить до
   - музыка: `вставь ссылку, плейлист или название трека`
   - видео: `вставь ссылку на видео или плейлист`
4. **Карточка 2 «параметров»**: строка `проверка звука и спектра` — убрать постоянно
   раскрытый абзац: `row()` рисует подсказку кликом-абзацем; заменить механизм на
   `ui_kit::HelpTip` (hover/поповер, как в дизайн-системе) для ВСЕХ строк карточек
   «параметров», чтобы пояснение больше не «вываливалось» в тело карточки.
   И добавить свитч из раздела 2.5.
5. **Проверка актуальности аддона Spicetify (`settings_ui.rs`, секция «вид и обновления /
   интеграции`, после строки `приложение spotify`)**:
   - сравнивать содержимое `%APPDATA%\spicetify\Extensions\vgd.js` со встроенным
     `EXTENSION_JS` (`include_str!("../../../spicetify/vgd.js")`, уже есть в `spotify_app.rs`);
   - совпадает → бейдж `актуален` (StatusKind::Ok);
   - отличается → бейдж `нужно обновить` (Warn) и кнопка `обновить`: перезаписать файл
     встроенным `EXTENSION_JS` и запустить `spicetify apply` (как `install`, без переустановки
     всего: новый публичный помощник в `spotify_app.rs`, поток + `Event::Log`, `side_task`);
   - файла нет → бейдж `не установлен` (Neutral) и кнопка `установить` (то же действие).
6. Тесты/проверки: `cargo check -p vgd --bin vgd-gui`, `cargo test -p vgd`.

## 4. Задания W2 (`fix/p2-feat-filter`) — ядро

1. Строгий отсев `with/feat` — раздел 2.4 (обязательно тест `dracula`).
2. `allow_variants` — разделы 2.1–2.4.
3. `.bandcamp_tmp`: RAII-guard в `bandcamp_dl.rs` (`pub struct TmpGuard { dir }` с
   `Drop` → `remove_dir_all`, `pub fn tmp_dir(&Path) -> PathBuf`); guard берёт ВЫЗЫВАЮЩИЙ
   (`music_dl.rs`, `music_bandcamp_tralbum`) до скачивания и держит до возврата из
   попытки (успех/paid-skip/ошибка/отмена) — файл-результат сначала переносится в
   назначение, потом guard удаляет папку целиком (включая мусор прошлых запусков).
   Тест: после ошибки/скипа папка `.bandcamp_tmp` удалена.
4. Диагностика Spicetify/превью: убедиться, что `preview_url` реально доезжает
   (`spicetify/vgd.js` уже отдаёт; добор — `music.rs::spotify_list_backfill`, не сломать);
   в лог карточки добавить короткую пометку источника эталона при сверке:
   `эталон Spotify` / `эталон Deezer` / `эталон iTunes` / `эталон сервиса` — одна строка
   в `build_reference_frames`/`reference_similarity` (кэш `ReferenceCache` хранит ярлык).
5. Тесты: `cargo test -p vgd` (+ `cargo test -p vgd-core` для новых тестов ядра).

## 5. Задания W3 (`fix/p3-khi-cf`) — анти-Cloudflare

1. **Stealth WebView2 (`khinsider_web.rs`)**: `with_additional_browser_args` с
   `--disable-blink-features=AutomationControlled` и единым современным User-Agent
   (тот же для `--khinsider-login` и `--khinsider-agent`; согласовать с `khinsider_dl::UA`);
   реальный размер скрытого агента (например 1280×800, не 0×0/1×1 — Turnstile палит
   нулевые `innerWidth/innerHeight`).
2. **Авто-прохождение челленджа вместо мгновенной смерти (`khinsider_agent.js`)**:
   при 403/503/`Just a moment` НЕ отдавать сразу `cloudflare_expired`; сделать реальную
   навигацию `window.location.href = targetUrl`, подождать до 8 с (опрос каждые 500 мс):
   исчез «Just a moment» → повторить `fetch` и ответить успешно; через 8 с всё ещё висит
   интерактивный Turnstile (`cf-turnstile` / `challenge-platform`) → `cloudflare_expired`.
   Незавершённый `rid` сохранить в `sessionStorage` и доделать после перезагрузки
   документа (init-скрипт перезапускается на каждой навигации) — ответ не теряется.
3. **Кэш и джиттер (`khinsider_dl.rs`)**: in-memory `Mutex<HashMap<…>>`:
   кэш поисковых запросов (`query → Vec<(slug, название)>`) и кэш распарсенных альбомов
   (`slug → Album`); альбом из плейлиста качается ровно 1 раз, остальные треки — из кэша.
   Мягкий человеческий джиттер `1200..2000 мс` между запросами к `downloads.khinsider.com`.
4. **Каскад (`music_dl.rs`, `high_order`/`hires_order`)**: `khinsider` строго ПОСЛЕ
   быстрых универсальных каталогов (`yandex`, `netease`, `soulseek`); зафиксировать юнит-тестом.
5. Тесты: кэш альбома (повторный трек того же альбома — без нового поиска), парсинг,
   логика retry-навигации перед `expired`; `cargo test -p vgd`.

## 6. Фаза 2 (оркестратор, Kimi)

1. Ревью кода каждой ветки (особенно `settings_ui.rs`: фиксированная высота шапки,
   отсутствие дыры) → merge в `main` в порядке p1 → p2 → p3.
2. `cd rust && cargo test --workspace` и `cargo build --release -p vgd --bin vgd-gui`;
   `cargo ndk -t arm64-v8a check -p vgd-core -p vgd-android` (если окружение позволяет).
3. Обновить релизный `vgd-gui.exe`, удалить worktrees `../vgd-polish-swarm/` и `.swarm-polish/`.
