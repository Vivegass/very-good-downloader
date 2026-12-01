# Дизайн-система Very Good Downloader

Этот документ описывает фактическую реализацию desktop-клиента на `eframe/egui`: Cobalt × Material 3, четыре основные страницы, пять разделов настроек, темы и компоненты `ui_kit`.

Источники истины:

- `rust/desktop/src/bin/gui/ui_kit.rs` — токены и канонические компоненты;
- `rust/desktop/src/bin/gui/settings_ui.rs` — разделы настроек, поиск, индексация и переходы;
- `rust/desktop/src/bin/gui/appearance.rs` — выбор и редактирование тем, песочница;
- `rust/desktop/src/bin/vgd-gui.rs` — каркас окна, палитра `Pal`, шрифты, Switch, страницы;
- `rust/core/src/theme.rs` — встроенные темы, цвета и `Layout`;
- `rust/core/src/settings.rs` — состав пресетов и переопределений отдельной ссылки;
- `rust/tools/generate_app_icons.py` — системные PNG/ICO той же SDF-геометрии, что и фирменный знак.

В разделах 1–5 зафиксировано текущее поведение кода. Раздел 6 дополнительно содержит нормативные правила сопровождения: они обязательны при добавлении и удалении функций, даже если отдельное правило невозможно автоматически проверить компилятором.

## 1. Философия: Cobalt × Material 3

1. **Минимализм прежде декора.** Основной сценарий страницы читается сверху вниз: заголовок, главное поле, основные действия, содержимое. Дополнительные параметры не конкурируют с главным действием.
2. **Спокойный lowercase.** Подписи интерфейса и настроек пишутся строчными. Исключение управляется темой: `layout.caps = "upper"` переводит только заголовки разделов `TextRole::SectionHeader` в верхний регистр.
3. **Один главный акцент на экран.** `ButtonVariant::Primary` применяется к главному действию, а не для выделения нескольких равнозначных кнопок. Статусы, переключатели и навигация используют палитру, но не создают второй центр внимания.
4. **Никаких вложенных «матрёшек».** Не помещать карточку в карточку ради ещё одной рамки. Иерархия создаётся заголовком раздела, отступом и divider. `SettingCard` — внешняя группа; `SettingRow` — строка внутри неё, а не новая карточка.
5. **Плоское спокойное состояние, выделение по смыслу.** Фон появляется при hover, выборе, фокусе или drag. В покое список приоритетов прозрачен, разделители тонкие, номера не имеют собственных подложек.
6. **Material 3 — геометрия и состояния, не обязательная яркость.** Navigation Pill, M3 Switch, state layer и тональные кнопки сочетаются с монохромной Cobalt-палитрой.
7. **Только работающие контролы.** Не добавлять декоративные переключатели или действия для несуществующих возможностей. Недоступное действие либо честно отключается через `.enabled(false)`, либо объясняется статусом.
8. **Тема меняет оформление, не смысл.** Цвета, метрики и форма берутся из `Pal`/`Lay`; `ui_kit` не знает об очереди, загрузчике и настройках приложения.

## 2. Каркас окна и инварианты координат

### 2.1. Навигация

Порядок страниц в `App::nav_pages()`:

1. `Page::Download` — «скачать»;
2. `Page::Settings` — «настройки»;
3. `Page::Subs` — «подписки»;
4. `Page::Log` — «журнал».

Бейдж на «скачать» равен числу заданий в `State::Queued | State::Running` и скрыт при нуле. Внутри `NavPillItem` число ограничено `min(99)`. На «настройках» доступность обновления показывается точкой, а не числом.

Для левой панели безопасная ширина вычисляется так:

```rust
pub(crate) fn min_safe_pad_x() -> f32 {
    NAV_SAFE_PAD_X * pad(1.0)
}

pub(crate) fn nav_safe_width(ui: &egui::Ui, base_nav_width: f32, labels: &[&str]) -> f32
```

Формулы:

```text
min_safe_pad_x = 12 × pad(1)
max_label      = max ширины отдельного слова каждой подписи в TextRole::Caption
nav_safe_width = max(base_nav_width, dens(88), max_label + 2 × min_safe_pad_x)
```

Подпись предварительно разбивается через `split_whitespace()`: в расчёт идёт самое длинное слово, а не вся строка. `Layout::sanitize()` ограничивает исходный `nav_width` диапазоном `60…260`, значение по умолчанию — `76`.

Геометрия `NavPillItem`:

- внешняя интерактивная строка: `ui.available_width() × dens(54)`;
- M3 Pill: `dens(56) × dens(32)`;
- центр Pill: `(item.center.x, item.top + dens(16))`;
- радиус выбранного/hover Pill: `dens(16)`, либо `0` при `Theme.radius == 0`;
- подпись: центр по X, `item.bottom - dens(9)` по Y, `TextRole::Caption`;
- выбранный пункт: заливка `surface_hi`, текст `text_hover`;
- hover невыбранного: `hover_of(sidebar)`, текст `text`;
- idle невыбранного: прозрачный фон, текст `muted`;
- маркер бейджа: `(pill.right - dens(7), pill.top + dens(5))`;
- числовой бейдж: радиус `dens(7)` при 0–9 и `dens(8)` при большем числе, моноширинный шрифт `dens(9)`;
- точка обновления: радиус `dens(3.5)`.

Слева сверху находится SDF-логотип `dens(34)`, затем `dens(14)` и пункты с интервалом `dens(4)`; версия расположена внизу. Альтернативы темы: верхняя панель высотой `dens(50)` и нижняя — `dens(54)`. Для M3-тем `nav_indicator = "pill"`, `nav_width = 80`.

### 2.2. PageHeader и единый Y главного поля

Каноническая шапка:

```rust
PageHeader::new(title).show(ui, actions)
```

Её высота — `Heights::current().header = dens(40)`. Заголовок расположен в `Layout::left_to_right(Align::Center)`, действия — во вложенном `Layout::right_to_left(Align::Center)`. После шапки сам компонент добавляет `Spacing::current().lg`.

На «скачать», «настройках», «подписках» и «журнале» перед шапкой добавляется `Spacing::xl`, после неё — ещё один явный `Spacing::lg`. Поэтому верх главного поля относительно начала центрированной колонки всегда:

```text
Y = pad(24) + dens(40) + 2 × pad(16)
```

Для базовой тёмной темы (`padding = density = radius = 1`):

```text
Y = 24 + 40 + 16 + 16 = 96 px
```

Это инвариант, а не ориентир для ручной подгонки. Нельзя вставлять сервисные строки, бейджи или баннеры между `PageHeader` и главным полем. Баннер обновления на главной расположен ниже верхней панели управления и поэтому не сдвигает Omnibox.

Высоты главных полей:

- Omnibox на «скачать»: `H_HERO = 42`, фактически `dens(42)`;
- SearchBar настроек и журнала: `H_SEARCH = 42`, фактически `dens(42)`;
- строка добавления подписки: `dens(42)`; Omnibox занимает оставшуюся ширину, кнопка «добавить» использует `ButtonSize::Hero` и ту же высоту.

На странице подписок пояснение находится под полем после `dens(10)`, следующий интервал — `dens(14)`. На «журнале» после поиска — `Spacing::sm`.

### 2.3. Центрированная колонка

```rust
fn centered(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui))
```

Фактическая формула:

```text
avail = ui.available_width()
w     = min(avail - 40, pal.lay.column)
side  = max((avail - w) / 2, 0)
```

Содержимое помещается в `horizontal_top`, слева резервируется `side`, внутри создаётся вертикальная колонка с `set_width(w)`. `layout.column` по умолчанию равен `640`, при sanitize ограничен `420…1200`. Боковые 40 px — суммарный резерв на узком окне, а не фиксированный margin по 20 у каждой страницы.

Правила прокрутки:

- «скачать», «настройки» и «подписки» имеют собственный вертикальный `ScrollArea` с `auto_shrink([false, false])` и стабильными `id_salt`: `download`, `settings`, `subs`;
- центрирование выполняется внутри ScrollArea, поэтому прокручивается содержимое, а не Navigation Rail;
- «журнал» не имеет внешней страничной прокрутки: высота его карточки ограничивается доступной высотой, а записи прокручиваются во внутреннем `ScrollArea` с `stick_to_bottom(true)`;
- новый контент не должен создавать второй конкурирующий ScrollArea вокруг всей страницы.

## 3. Токены: сетка, размеры, цвета, типографика

### 3.1. Spacing

| Токен | База, px | Фактическое значение |
|---|---:|---|
| `SPACE_XS` / `Spacing.xs` | 4 | `pad(4)` |
| `SPACE_SM` / `Spacing.sm` | 8 | `pad(8)` |
| `SPACE_MD` / `Spacing.md` | 12 | `pad(12)` |
| `SPACE_LG` / `Spacing.lg` | 16 | `pad(16)` |
| `SPACE_XL` / `Spacing.xl` | 24 | `pad(24)` |

Формулы масштабирования:

```rust
fn dens(x: f32) -> f32 {
    (x * pal().lay.density).round()
}

fn pad(x: f32) -> f32 {
    let p = pal();
    x * p.lay.padding * (1.0 + (p.radius - 1.0).max(0.0) * 0.5)
}

fn rad(r: u8) -> u8 {
    (r as f32 * pal().radius).round().clamp(0.0, 255.0) as u8
}
```

`Layout::sanitize()` ограничивает `density` диапазоном `0.7…1.6`, `padding` — `0.5…2.5`, `Theme.radius` — `0…3`. Следовательно, высоты округляются до целых точек, а горизонтальные отступы дополнительно растут при радиусе больше 1.

Для кнопок есть отдельный закон:

```text
button_radius >= 0  → round(button_radius), не более 255
buttons == "rect"   → min(rad(r), 3)
иначе               → rad(r)
```

Внутренние margin карточек:

```text
horizontal = round(pad(x)), clamp 0…120
vertical   = round(y × layout.padding × layout.density), clamp 0…120
```

Hover state layer:

```rust
hover_of(color) = color.lerp_to_gamma(pal().text, 0.08)
```

### 3.2. Heights и связанные метрики

| Токен | База, px | Фактическое значение | Назначение |
|---|---:|---|---|
| `H_HERO` / `Heights.hero` | 42 | `dens(42)` | Omnibox, главная кнопка |
| `H_SEARCH` / `Heights.search` | 42 | `dens(42)` | Поиск |
| `H_ROW` / `Heights.row` | 46 | `dens(46)` | Минимальная строка настройки |
| `H_CONTROL` / `Heights.control` | 32 | `dens(32)` | Обычная кнопка, SegmentedControl, Chip |
| `H_SMALL` / `Heights.small` | 28 | `dens(28)` | Малая кнопка, clear |
| `H_HEADER` / `Heights.header` | 40 | `dens(40)` | PageHeader |

Дополнительные константы `ui_kit`:

| Константа | Значение | Применение |
|---|---:|---|
| `SMALL_TEXT_PAD` | 10 | Горизонтальный padding малых кнопок и chips |
| `BUTTON_TEXT_PAD` | 14 | Padding обычных кнопок с каждой стороны |
| `NAV_SAFE_PAD_X` | 12 | Множитель безопасной ширины навигации |
| `NAV_PILL_MIN_WIDTH` | 88 | Минимум `nav_safe_width` |
| `HELP_TIP_MAX_WIDTH` | 320 | Максимальная ширина подсказки |

Отдельные компоненты имеют собственные метрики: строка `ReorderableList` — `dens(44)`, divider списка — `dens(1)`, пустой журнал — `dens(52)`, шапка журнала — `dens(36)`.

### 3.3. Полная палитра базовой тёмной темы

`Theme::dark()` задаёт исходные RGB. `Pal::of()` преобразует их в `Color32` почти без изменений. Исключение описано ниже отдельно.

| Роль `Theme` / `Pal` | HEX | Назначение |
|---|---|---|
| `bg` | `#000000` | Основной фон |
| `sidebar` | `#0B0B0B` | Навигация |
| `sidebar_line` | `#161616` | Край навигации |
| `surface` | `#151515` | Карточки и обычные кнопки |
| `surface_hi` | `#222222` | Hover и выбранные поверхности |
| `pill` | `#1B1B1B` | Тональные и малые кнопки |
| `border` | `#2A2A2A` | Рамки |
| `divider` | `#202020` | Разделители |
| `outline` | `#1C1C1C` | Рамка пустой очереди |
| `window` | `#101010` | Popup и окна |
| `field` | `#0D0D0D` | Поля ввода |
| `selection` | `#444444` | Выделение текста |
| `text` | `#E8E8E8` | Основной текст |
| `text_hover` | `#FFFFFF` | Текст при наведении/выборе |
| `muted` | `#8C8C8C` | Вторичный текст |
| `faint` | `#555555` | Подсказки и неактивный текст |
| `accent` | `#F2F2F2` | Главный акцент |
| `accent_hover` | `#FFFFFF` | Акцент при hover |
| `on_accent` | `#000000` | Текст/знак на акценте |
| `toggle_off` | `#3A3A3A` | Выключенный Switch |
| `knob_off` | `#9A9A9A` | Кружок выключенного Switch |
| `knob_on` | `#000000` | Кружок включённого Switch |
| `track` | `#2C2C2C` | Незаполненный трек |
| `ok` | `#74D680` | Успешный статус |
| `ok_bg` | `#101610` | Фон успешного статуса |
| `err` | `#F06E6E` | Ошибка |
| `warn` | `#E8B44C` | Предупреждение |
| `warn_bg` | `#1D180C` | Фон предупреждения |

Особые правила адаптации:

- Если у тёмной темы `text` задан ровно `#FFFFFF`, `Pal::of()` заменяет его на `#ECECEC`; остальные RGB не изменяются.
- `Theme::is_light()` вычисляет `luma(bg) = (0.299R + 0.587G + 0.114B) / 255`; светлой считается тема при `luma > 0.5`.
- Светлая тема меняет базовые `egui::Visuals` на light, гамма-кривую текста на `LIGHT_MODE_DEFAULT`, а alpha тени карточки — с 110 на 28. Для тёмной используются dark visuals, `DARK_MODE_DEFAULT` и alpha 110.
- Специальные цвета `StatusKind::Ok` и `Neutral` включаются только для эталонной тёмной темы: `!light && bg == #000000 && sidebar == #0B0B0B`. В ней Ok использует фон `#101812` и текст `#74D680`, Neutral — фон `#1C1C1C` и текст `#777777`. Для остальных тем применяются роли палитры.
- Пользовательская тема проходит `Theme::sanitize()`: радиус, шрифт, иконки и параметры `Layout` ограничиваются; незаданные JSON-поля берутся из тёмной темы. Цвета не пересчитываются автоматически, поэтому контраст — ответственность автора темы.

Отличия характерных встроенных тем:

- **neon**: `radius = 0.6`, навигация сверху, `header = "name"`, карточки `outline`, свечение `glow`, кнопки `outline`, трёхцветный фон, жирные заголовки, uppercase, `column = 700`. Glow — `accent.gamma_multiply(0.28)`, blur 16, без offset/spread.
- **paper**: `radius = 0`, `nav_width = 190`, `header = "name"`, карточки `outline`, кнопки `rect`, `density = 0.95`, `font_scale = 1.04`, жирные uppercase-заголовки, `column = 720`. Прямоугольные кнопки ограничивают радиус тремя точками.
- **material / material-light**: роли берутся из M3-схемы; `radius = 1`, шрифт Roboto, `nav_width = 80`, `nav_indicator = "pill"`, кнопки `tonal`, `button_radius = 100`, `field_radius = 4`, `switch = "m3"`, `density = 1.1`, `padding = 1.15`, `font_scale = 1.05`, жирные заголовки.

Соответствие M3 ролей полям темы:

| Поле | M3-источник |
|---|---|
| `bg`, `sidebar`, `sidebar_line` | `surface` |
| `surface` | `surface_container` |
| `surface_hi`, `field`, `toggle_off` | `surface_container_highest` |
| `pill`, `track` | `secondary_container` |
| `border` | `outline` |
| `divider`, `outline` | `outline_variant` |
| `window` | `surface_container_high` |
| `selection` | `primary_container` |
| `text`, `text_hover` | `on_surface` |
| `muted` | `on_surface_variant` |
| `faint`, `knob_off` | `outline` |
| `accent` | `primary` |
| `accent_hover` | `blend(primary, on_primary, 0.08)` |
| `on_accent`, `knob_on` | `on_primary` |
| `err` | `error` |
| `ok`, `warn` | success/warning, tone 40 для light и 80 для dark |
| `ok_bg`, `warn_bg` | success/warning, tone 90 для light и 30 для dark |

### 3.4. Типографика и растеризация

`TextRole`:

| Роль | Кегль `FontId` | Начертание |
|---|---:|---|
| `PageTitle` | 18 | `bold()` только при `layout.bold_headings = true` |
| `SectionHeader` | 12 | `bold()` при `bold_headings`, цвет `muted`; возможен uppercase |
| `Body` | 13.5 | Обычный моноширинный family, цвет `text` |
| `BodyStrong` | 13.5 | Всегда `bold()`, цвет `text` |
| `Caption` | 12 | Обычный family, `muted` или `faint` через `CaptionTone` |

Важно: `FontId::monospace()` выбирает family, но фактический первый шрифт может быть Segoe UI или Roboto, потому что `setup_fonts()` назначает выбранный файл обеим семьям — `Proportional` и `Monospace`.

Основной стек:

- `mono`: `CascadiaMono.ttf` → `consola.ttf`;
- `sans`: `segoeui.ttf` → `CascadiaMono.ttf` → `consola.ttf`;
- `roboto`: `Roboto-Regular.ttf` → `segoeui.ttf` → `CascadiaMono.ttf` → `consola.ttf`.

Полужирный вариант: Roboto Medium, Segoe UI Bold/Semibold, Cascadia Mono с variation `wght = 700`, затем `consolab.ttf`. Резервные шрифты: Yu Gothic/MS Gothic для японского, Microsoft YaHei/SimSun для китайского, Malgun Gothic для корейского, Segoe UI Symbol для символов. Иконки: Segoe MDL2 Assets либо текстовые символы с `sym_icons` со scale 1.3.

`layout.font_scale` применяется к `FontData` через `FontTweak.scale`, а не повторно к каждому `FontId`. Настройки `FontTweak`: `hinting = true`, `HintingTarget::Smooth`, `light = true`, `symmetric_rendering = false`, `preserve_linear_metrics = true`, `subpixel_binning = true`.

Отдельные `TextStyle` egui: Small 11.5, Body 13.5, Button 13.5, Heading 20, Monospace 12.5. Они не заменяют `TextRole`: канонический `ui_kit` использует собственные роли.

Рендеринг:

- `NativeOptions.multisampling = 4`;
- `tessellation_options.feathering = true`;
- `tessellation_options.round_text_to_pixels = true`;
- `visuals.text_options.font_hinting = true`;
- `visuals.text_options.subpixel_binning = true`;
- для логотипа прямоугольник дополнительно округляется до физических пикселей: `round(value × pixels_per_point) / pixels_per_point` для каждой стороны;
- SDF-текстуры загружаются с `TextureOptions::LINEAR`.

Масштаб окна `ui_scale` применяется через `egui::Context::set_zoom_factor`, с ручными значениями 80, 90, 100, 110, 125 и 150%. Автомасштаб:

```text
FIT  = 700
WIDE = 1150
base = clamp(ui_scale, 0.5, 3.0)

raw_w <= 0              → z = base
raw_w < FIT × base      → z = raw_w / FIT
raw_w > WIDE × base     → z = base × min(sqrt(raw_w / (WIDE × base)), 1.5)
иначе                   → z = base

итог = clamp(round(z × 20) / 20, 0.5, 3.0)
```

Шаг 5% предотвращает пересборку шрифтов на каждый пиксель изменения окна.

## 4. Каталог компонентов `ui_kit`

Ниже `pub(crate)` опущено в пояснениях, но сохранено в сигнатурах. Компоненты возвращают `Response`, `bool` или output-структуру; бизнес-логику вызывающий код выполняет сам.

### 4.1. PageHeader

```rust
pub(crate) struct PageHeader<'a> { /* title: &'a str */ }

impl<'a> PageHeader<'a> {
    pub(crate) fn new(title: &'a str) -> Self;
    pub(crate) fn show(
        self,
        ui: &mut egui::Ui,
        actions: impl FnOnce(&mut egui::Ui),
    ) -> egui::InnerResponse<()>;
}
```

Высота `dens(40)`, заголовок `PageTitle`, длинный текст truncate. Действия справа центрируются по вертикали. После шапки автоматически `Spacing::lg`. Состояний idle/hover/active/disabled у самой шапки нет; состояния принадлежат actions.

**Когда:** ровно один раз в начале каждой основной страницы. Не использовать как заголовок внутри карточки.

### 4.2. SearchBar и Omnibox

Отдельной Rust-структуры `Omnibox` нет: это `SearchBar` с приватным `SearchKind::Omnibox`.

```rust
pub(crate) struct SearchBar<'a> { /* id, value, hint, icon, kind */ }

pub(crate) struct SearchBarOutput {
    pub(crate) response: egui::Response,
    pub(crate) cleared: bool,
}

impl<'a> SearchBar<'a> {
    pub(crate) fn new(id: egui::Id, value: &'a mut String, hint: &'a str) -> Self;
    pub(crate) fn omnibox(id: egui::Id, value: &'a mut String, hint: &'a str) -> Self;
    pub(crate) fn icon(mut self, icon: char) -> Self;
    pub(crate) fn show(self, ui: &mut egui::Ui) -> SearchBarOutput;
}
```

Геометрия:

- внешний rect строго `available_width × box_h`, где `box_h = dens(42)`;
- Search использует singleline, Omnibox — multiline с `desired_rows(1)`;
- fill `field`, border 1 px: `muted` при фокусе, `border` без фокуса;
- радиус: `round(layout.field_radius)` при значении `>= 0`, иначе `rad(12)`;
- горизонтальный margin `round(pad(12))`, иконка 16 px в слоте `dens(20)`;
- gap `Spacing::xs`; clear занимает `Heights.small + gap`, только при непустом значении;
- `text_x = box.left + dens(20) + gap`;
- `width = max(box.right - clear_w - text_x, 40)`;
- `text_rect = Rect::from_center_size((text_x + width/2, box.center.y), (width, max(box_h, row_height)))`.

Hint рисуется вручную с `Align2::LEFT_CENTER` только при пустом значении. `TextEdit` имеет `Margin::ZERO`, `Frame::NONE`, нулевой `button_padding`, `align(LEFT_CENTER)` и `desired_width(width)`. Это удерживает текст и каретку по центру независимо от минимальной высоты TextEdit.

Состояния: idle, focus, hover clear, active редактирования. Отдельного disabled API нет — недоступность должна обрабатываться снаружи, без имитации заблокированного поля.

**Когда:** `new` — поиск и фильтрация; `omnibox` — URL или поисковый ввод, потенциально многострочный. Не заменять голым TextEdit на основных страницах.

### 4.3. CompactInput

```rust
pub(crate) struct CompactInput<'a> { /* ... */ }

impl<'a> CompactInput<'a> {
    pub(crate) fn new(id: egui::Id, value: &'a mut String, hint: &'a str) -> Self;
    pub(crate) fn width(mut self, width: f32) -> Self;
    pub(crate) fn align(mut self, align: Align2) -> Self;
    pub(crate) fn show(self, ui: &mut egui::Ui) -> egui::Response;
}
```

По умолчанию ширина `dens(150)`, высота `dens(32)`, align `LEFT_CENTER`. Рамка и фокус как у SearchBar, горизонтальный margin `pad(8)`. Hint рисуется вручную, text rect центрирован и имеет высоту `max(height, row_height)`.

**Когда:** короткое значение внутри `SettingRow`, например имя пресета. Не использовать вместо главного Omnibox.

### 4.4. SettingCard

```rust
pub(crate) struct SettingCard;

impl SettingCard {
    pub(crate) fn show(
        ui: &mut egui::Ui,
        add: impl FnOnce(&mut egui::Ui),
    ) -> egui::InnerResponse<()>;

    pub(crate) fn divider(ui: &mut egui::Ui);
    pub(crate) fn divider_with_opacity(ui: &mut egui::Ui, opacity: f32);
}
```

Радиус `rad(12)`, margin `margin(16, 12)`, ширина содержимого равна доступной. Варианты `layout.cards`:

- `fill`: `surface`;
- `outline`: `surface.gamma_multiply(0.55)` и border 1 px;
- `none`: без собственной заливки.

Тень по `layout.shadow`: обычная — offset `[0, 4]`, blur 18, spread 0, alpha 28/110 для light/dark; glow — blur 16, accent × 0.28; none — `Shadow::NONE`.

Divider занимает 1 px высоты и всю доступную ширину; `divider_with_opacity` дополнительно применяет `divider.gamma_multiply(clamp(opacity, 0, 1))`.

**Когда:** одна смысловая группа настроек. Divider ставится только между реально видимыми строками. Не создавать пустую карточку и не вкладывать другую SettingCard внутрь.

### 4.5. SettingRow

```rust
pub(crate) struct SettingRow<'a> { /* title, caption, help, badge */ }

impl<'a> SettingRow<'a> {
    pub(crate) fn new(title: &'a str) -> Self;
    pub(crate) fn caption(mut self, text: &'a str) -> Self;
    pub(crate) fn help(mut self, text: &'a str) -> Self;
    pub(crate) fn badge(mut self, badge: StatusBadge<'a>) -> Self;

    pub(crate) fn show(
        self,
        ui: &mut egui::Ui,
        control: impl FnOnce(&mut egui::Ui),
    ) -> egui::InnerResponse<()>;

    pub(crate) fn show_switch(self, ui: &mut egui::Ui, value: &mut bool) -> bool;

    pub(crate) fn show_segmented<T: PartialEq + Clone>(
        self,
        ui: &mut egui::Ui,
        value: &mut T,
        options: &[(T, String)],
    ) -> bool;
}
```

Метрики:

- начальная ширина левой колонки: `max(width × 0.5 - Spacing::lg, 80)`;
- заголовок Body 13.5 без wrap, caption Caption 12 с wrap;
- gap заголовок/caption — `dens(2)`;
- `left_content_h = title_h + (caption ? dens(2) + caption_h : 0)`;
- `row_h = max(dens(46), left_content_h + dens(16))`;
- контролы рисуются первыми в `right_to_left(Align::Center)` с `item_spacing.x = Spacing::sm`;
- фактическая левая ширина: `max(row.width - right_used_w - Spacing::lg, 80)`;
- `left_top_y = round(row.center.y - left_content_h/2)`;
- центр заголовка: `round(left_rect.top + title_h/2)`;
- HelpTip — квадрат `dens(20)` после `pad(4)`; StatusBadge в строке получает высоту `dens(22)` и отступ `Spacing::sm`.

Hover у строки зарезервирован через `Sense::hover`, но собственной заливки нет. Disabled определяется контролом. Активность Switch/SegmentedControl возвращается через `bool`.

**Когда:** настройка с названием слева и одним основным контролом справа. Подсказка — через `.help()`, статус — через `.badge()`, не встроенный текст справа.

### 4.6. SegmentedControl

```rust
pub(crate) struct SegmentedControl;

impl SegmentedControl {
    pub(crate) fn show<T: PartialEq + Clone>(
        ui: &mut egui::Ui,
        value: &mut T,
        options: &[(T, String)],
    ) -> bool;
}
```

Высота `dens(32)`, шрифт monospace 13.5. Ширина пункта — текст + `2 × pad(10)`; gap 2 px; внешний Frame: `field`, border 1 px, `btn_rad(11)`, inner margin 3. Выбранный пункт: `surface_hi`, радиус `btn_rad(8)`, border 1 px, текст `text_hover`. Hover невыбранного меняет только цвет текста на `text`; idle — `muted`. Click по новому пункту клонирует значение и возвращает `true`. RTL разворачивает порядок элементов.

Отдельных disabled и pressed-стилей нет. Не использовать для независимых булевых фильтров или длинного списка: это взаимоисключающий выбор из небольшого числа коротких значений.

### 4.7. FilterChips

```rust
pub(crate) struct FilterChips;

impl FilterChips {
    pub(crate) fn show(ui: &mut egui::Ui, items: &mut [(&str, bool)]) -> Option<usize>;
}
```

Chips переносятся через `horizontal_wrapped`, горизонтальный gap `Spacing::sm`. Высота `dens(32)`, ширина — Caption text + `2 × pad(10)`, радиус `btn_rad(9)`, border 1 px у всех состояний. Selected: `surface_hi` и `text_hover`; hover: `text`; idle: прозрачный фон и `muted`. Click инвертирует bool и возвращает индекс изменённого элемента.

**Когда:** независимые фильтры или переключение разделов, как пять вкладок настроек. Не путать с SegmentedControl, который хранит одно значение.

### 4.8. ReorderableList

```rust
pub(crate) fn reorderable_list_height(len: usize) -> f32;

pub(crate) struct ReorderableList<'a, T> { /* id, items, drag_enabled */ }

impl<'a, T> ReorderableList<'a, T> {
    pub(crate) fn new(id: egui::Id, items: &'a mut Vec<T>) -> Self;
    pub(crate) fn drag_enabled(mut self, enabled: Vec<bool>) -> Self;

    pub(crate) fn show(
        self,
        ui: &mut egui::Ui,
        mut content: impl FnMut(&mut egui::Ui, &T) -> Vec<egui::Rect>,
    ) -> Option<(usize, usize)>;
}
```

Формула высоты:

```text
len × dens(44) + max(len - 1, 0) × dens(1)
```

Анатомия строки:

- обычный rect: полная ширина × `dens(44)`;
- divider между строками: 1 px, слева/справа по `pad(16)`;
- визуальный горизонтальный inset: `dens(6)`;
- внутренний padding Frame: `pad(10)` слева и справа, 0 сверху/снизу;
- суммарный визуальный отступ содержимого: 16 базовых px;
- номер: колонка `dens(20)`, обычный monospace 12.5, `muted` для доступной строки и `faint` для недоступной;
- горизонтальный gap содержимого: `dens(10)`.

Состояния:

- idle: прозрачный фон, рамки и тени нет;
- hover: для эталонной тёмной темы `pill`, для остальных `hover_of(surface)`;
- drag active: `surface_hi`, border 1 px, `card_shadow()`, радиус `rad(9)`; обычный/hover радиус `rad(8)`;
- невозможность drag: `Sense::hover`, номер `faint`;
- курсоры: `Grab` при доступном hover и `Grabbing` во время переноса.

Callback возвращает rect интерактивных исключений. Switch и кликабельный StatusBadge попадают в исключения, чтобы не начинать drag. Предыдущие исключения проверяются до старта, текущие отменяют ошибочно начатый drag. Перенос происходит сразу при пересечении центра соседней строки; недоступные цели пропускаются движением к началу. Метод возвращает `(from, target)` и меняет сам `Vec`.

Все рисуемые цвета и тень умножаются на `ui.opacity()`. Не добавлять списку собственную внешнюю тёмную карточку или квадратные подложки номеров.

### 4.9. Spoiler — фактический компонент Disclosure

В коде компонент называется `Disclosure`, а не `Spoiler` и не `CollapsingHeader`.

```rust
pub(crate) struct Disclosure;

impl Disclosure {
    pub(crate) fn show(
        ui: &mut egui::Ui,
        id: egui::Id,
        label: &str,
        open: &mut bool,
        add: impl FnOnce(&mut egui::Ui),
    );
}
```

Заголовок — BodyStrong с `▾`/`▴`, клик инвертирует `open`. Анимация:

```text
openness = animate_bool_with_time_and_easing(id.openness, open, 0.22, cubic_out)
layout_height = max(previous_height.unwrap_or(2000), 1)
clip_height   = previous_height.unwrap_or(0) × openness
full_height   = max(content_ui.min_rect().height(), 1)
allocated_h   = full_height × openness
```

Содержимое получает `Layout::top_down(Align::Min)`, исходные `left()` и ширину родителя. Меняются только clip rect и занимаемая высота; indent не добавляется. При `openness <= 0` содержимое не создаётся.

**Когда:** редкие зависимые настройки, длинные списки и песочница. Не использовать для основного сценария страницы.

### 4.10. StatusBadge

```rust
pub(crate) enum StatusKind { Ok, Warn, Error, Neutral }
pub(crate) struct StatusBadge<'a> { /* kind, label, interactive */ }

impl<'a> StatusBadge<'a> {
    pub(crate) fn new(kind: StatusKind, label: &'a str) -> Self;
    pub(crate) fn ok(label: &'a str) -> Self;
    pub(crate) fn clickable(mut self) -> Self;
    pub(crate) fn show(self, ui: &mut egui::Ui) -> egui::Response;
}
```

Ширина — Caption text + `2 × pad(8)`; высота — text height + `2 × dens(3)`; радиус `rad(6)`. Цвета:

- Ok: `ok_bg`/`ok`, кроме специальных значений эталонной тёмной темы;
- Warn: `warn_bg`/`warn`;
- Error: `err.gamma_multiply(0.16)`/`err`;
- Neutral: `pill`/`muted`, кроме эталонной тёмной темы.

Обычный бейдж имеет `Sense::hover`; `.clickable()` — `Sense::click()` и Pointer cursor. Отдельного hover-fill или disabled-состояния нет. Цвета умножаются на `ui.opacity()`.

**Когда:** короткий статус рядом с названием слева. Не превращать в ещё одну большую кнопку справа.

### 4.11. HelpTip

```rust
pub(crate) struct HelpTip<'a> { /* value: &'a str */ }

impl<'a> HelpTip<'a> {
    pub(crate) fn new(value: &'a str) -> Self;
    pub(crate) fn show(self, ui: &mut egui::Ui) -> egui::Response;
}
```

Hit area `dens(20) × dens(20)`, окружность диаметром `dens(15)`, знак `?` monospace `dens(10.5)`. Idle: `muted × 0.65`; hover/open: `text_hover` и заливка `surface_hi`. Клик закрепляет подсказку; повторный клик, Escape или клик вне закрывает.

Popup: `Order::Tooltip`, максимальная ширина 320, gap `dens(6)`, fill `window`, border 1 px, радиус `rad(8)`, shadow, margin `[12, 9]`. По умолчанию открывается снизу; при нехватке места — сверху с учётом высоты предыдущего кадра. X ограничивается правым краем `content_rect`.

**Когда:** пояснение настройки, которое не должно постоянно занимать место. Короткие обязательные сведения лучше давать через `.caption()`.

### 4.12. Switch

```rust
pub(crate) struct Switch;

impl Switch {
    pub(crate) fn show(ui: &mut egui::Ui, value: &mut bool) -> bool;
}
```

`Switch::show` делегирует в `toggle`; выбор варианта зависит от `layout.switch`.

Classic:

- rect 36×20, радиус `rad(10)`;
- `t = animate_bool(response.id, value)`;
- фон: `toggle_off.lerp_to_gamma(accent, t)`;
- центр кружка: `lerp(left + 10 ..= right - 10, t)`;
- кружок radius 7, цвет `knob_off.lerp_to_gamma(knob_on, t)`.

M3:

- rect 44×26, радиус `height/2`;
- выключенная рамка 2 px постепенно исчезает с `t`;
- центр кружка: `lerp(left + r ..= right - r, t)`;
- кружок: `lerp(6 ..= 9.5, t) + (hovered ? 1 : 0)`;
- цвета фона и кружка интерполируются как в classic.

Оба варианта умножают цвета на `ui.opacity()`, показывают Pointer cursor и возвращают `true` только при click. Disabled в API нет; нельзя рисовать неактивный Switch, который всё равно меняет значение.

**Когда:** одно независимое булево состояние. Для выбора одного из нескольких значений — SegmentedControl.

### 4.13. Button, ButtonVariant и ButtonSize

```rust
pub(crate) enum ButtonVariant {
    Primary,
    Secondary,
    Tonal,
    Ghost,
    Outline,
    IconSmall,
}

pub(crate) enum ButtonSize { Hero, Control, Small }

pub(crate) struct Button<'a> { /* label, icon, variant, size, enabled, tooltip, min_width */ }

impl<'a> Button<'a> {
    pub(crate) fn new(label: &'a str) -> Self;
    pub(crate) fn icon(mut self, icon: char) -> Self;
    pub(crate) fn variant(mut self, variant: ButtonVariant) -> Self;
    pub(crate) fn size(mut self, size: ButtonSize) -> Self;
    pub(crate) fn enabled(mut self, enabled: bool) -> Self;
    pub(crate) fn min_width(mut self, width: f32) -> Self;
    pub(crate) fn tooltip(mut self, text: &'a str) -> Self;
    pub(crate) fn show(self, ui: &mut egui::Ui) -> egui::Response;
}
```

По умолчанию: Secondary, Control, enabled. Высоты Hero/Control/Small — 42/32/28 через `dens`; IconSmall всегда Small. Без текста кнопка квадратная `height × height`; с текстом ширина — текст + icon slot + двусторонний padding. Padding: `2 × pad(14)` для обычной и `2 × pad(10)` для Small. Радиусы: IconSmall `rad(8)`, Small `btn_rad(9)`, остальные `btn_rad(11)`. Small использует Caption, остальные Body; иконка 12 или 14 px.

| Вариант | Idle | Hover | Disabled |
|---|---|---|---|
| Primary | `accent`, текст `on_accent` | `accent_hover` | `surface`, текст `faint`; для theme buttons=outline — прозрачный с border |
| Secondary | Обычно `surface`, border 1 | `surface_hi` | `surface`, `faint` |
| Tonal | `pill`, текст `text` | `hover_of(pill)` | `surface`, `faint` |
| Ghost | Прозрачный, текст `muted` | `surface_hi`, текст `text_hover` | Прозрачный, `faint` |
| Outline | Прозрачный, border 1, текст `text` | `surface_hi`, текст `text_hover` | Прозрачный, `faint`, border |
| IconSmall | Прозрачный, иконка `muted` | `surface_hi`, иконка `text` | Прозрачный, `faint` |

Для Primary при `layout.buttons = "outline"` действует особый контурный стиль: прозрачный фон, border 1.5, hover fill `accent × 0.18`. Secondary дополнительно зависит от `layout.buttons`; Small использует `legacy_small_style`. Отдельного pressed/active fill у `button_style` нет: вычисляются только `enabled` и `hovered`, результат клика читается из `Response`.

**Когда:** Primary — одно главное действие; Secondary — обычное; Tonal — вторичное в M3; Ghost/IconSmall — вспомогательное; Outline — действие без заливки. Legacy-адаптеры `legacy_pill`, `legacy_small_pill`, `legacy_icon_button` сохраняют старые экраны и не являются API для новых компонентов.

### 4.14. paint_app_logo

```rust
pub(crate) fn paint_app_logo(ui: &mut egui::Ui, size: f32)
```

Текстурный размер:

```text
px = max(round(size × ui.ctx.pixels_per_point), 16)
```

`LogoKey` содержит `geometry_version = 3`, `size_px`, RGB `accent`, RGB `on_accent`, `zero_radius`. Текстура кэшируется по ключу; внутри `paint_app_logo` используются цвета текущей палитры. При `Theme.radius == 0` squircle становится квадратом.

SDF-геометрия в сетке 36×36:

- скруглённый квадрат с центром `(18, 18)`, `rx = 9.4`, без внешней рамки;
- V: капсулы `(12, 9.5) → (18, 21.5)` и `(18, 21.5) → (24, 9.5)`, `stroke = 3.30`;
- нижняя капсула: `(11.5, 26.5) → (24.5, 26.5)`, `stroke = 3.04`;
- 8×8 SSAA, 64 сэмпла на пиксель;
- `aa_width = 1.1 × 36 / px`;
- coverage: `t = clamp(0.5 - distance/aa_width, 0, 1)`, затем `t² × (3 - 2t)`;
- RGB интерполируется от accent к on_accent по foreground coverage, alpha задаётся background coverage;
- усреднение каналов целочисленное, результат — `ColorImage::from_rgba_unmultiplied`.

Системные иконки используют ту же геометрию с фиксированными `#F2F2F2` и `#000000`: `rust/app.png` — 256×256 RGBA; `rust/app.ico` содержит независимо растрированные 16, 24, 32, 48, 64, 128 и 256 px. Генератор и его `--check` находятся в `rust/tools/generate_app_icons.py`.

**Когда:** фирменный знак в Navigation Rail и песочнице. Не собирать логотип заново из `line_segment` или текстовой буквы V.

### 4.15. NavPillItem

```rust
pub(crate) struct NavPillItem<'a> { /* icon, label, selected, badge, dot */ }

impl<'a> NavPillItem<'a> {
    pub(crate) fn new(icon: char, label: &'a str, selected: bool) -> Self;
    pub(crate) fn badge(mut self, badge: Option<usize>) -> Self;
    pub(crate) fn dot(mut self, dot: bool) -> Self;
    pub(crate) fn show(self, ui: &mut egui::Ui) -> egui::Response;
}
```

Геометрия и состояния описаны в разделе 2.1. Компонент не меняет страницу сам: вызывающий код обрабатывает `Response.clicked()`.

## 5. Технические запреты и ловушки egui

### 5.1. Голый `ui.vertical` внутри горизонтальной строки

В horizontal layout новый вертикальный блок может прилипнуть к `TOP`, из-за чего заголовок, caption и контрол оказываются на разных осях. Канонические строки используют:

- `Layout::left_to_right(Align::Center)` или `right_to_left(Align::Center)`;
- заранее выделенный rect с точной высотой;
- ручной расчёт объединённой высоты текста, как в `SettingRow`.

Центровка SettingRow:

```text
left_top_y     = round(row.center.y - left_content_h / 2)
title_center_y = round(left_rect.top + title_h / 2)
caption_y      = left_rect.top + title_h + dens(2)
```

Не пытаться исправить это дополнительными случайными `add_space`.

### 5.2. Встроенный `.hint_text()` и некалиброванный TextEdit в главных полях

TextEdit способен увеличить внутренний rect до собственной минимальной высоты и сместить текст/каретку. Поэтому SearchBar, Omnibox и CompactInput:

1. резервируют внешний rect через `allocate_exact_size`;
2. рисуют hint сами через `painter.text`;
3. задают TextEdit `Margin::ZERO`, `Frame::NONE`, нулевой `button_padding`;
4. помещают его через `text_ui.put(text_rect, ...)` с `Align2::LEFT_CENTER`;
5. используют высоту `max(box_h, row_height)` и центр внешнего поля.

Формула SearchBar приведена в 4.2. Старые локальные поля логина/пароля ещё содержат обычный TextEdit с `.hint_text()`; это не образец для новых основных полей и не основание размножать проблему.

### 5.3. Стандартный `CollapsingHeader`

Он добавляет собственный indent и сдвигает содержимое вправо, нарушая общую колонку. Использовать `Disclosure`: содержимое начинается на исходном `left()`, ширина остаётся родительской, анимация меняет только clip и allocated height. Формулы приведены в 4.9.

Для списка приоритетов применяется отдельная синхронная анимация:

```text
t = animate_bool_with_time_and_easing(src_prio_anim, custom, 0.24, cubic_out)
anim_h = t >= 0.999 ? full_h : round(full_h × t)
opacity = t
divider_opacity = t
```

При `t > 0 && t < 1` запрашивается repaint. При почти полном раскрытии используется полная высота, чтобы исключить остаточный 1 px clipping.

### 5.4. Painter в обход `ui.opacity()`

Если родитель установил `ui.set_opacity(t)`, прямое рисование исходным цветом визуально «отрывает» элемент от анимации. Нужно сохранять `let op = ui.opacity()` и применять `gamma_multiply(op)` к заливке, тексту, border, divider и тени. Именно так работают ReorderableList, StatusBadge и Switch.

Не смешивать непрозрачный painter с прозрачными egui-виджетами внутри одного раскрывающегося блока.

### 5.5. `line_segment` для круглой графики

У отрезка нет управляемых круглых концов и корректной SDF-геометрии капсул. Для V-стрелки, кругов, Switch и фирменных значков использовать `circle_*`, округлённые rect или SDF. `line_segment` допустим для прямого divider толщиной 1 px, но не для круглой графики и не для логотипа.

### 5.6. Дополнительные инварианты рендеринга

- Не полагаться только на point-координаты при HiDPI: логотип дополнительно округляет rect до физических пикселей.
- Не отключать `round_text_to_pixels`, hinting и subpixel binning без отдельной визуальной проверки.
- Не задавать высоту поля через растягиваемый Frame внутри ScrollArea: сначала `allocate_exact_size`.
- Не менять размер главного поля отдельно на одной вкладке: менять токен и проверять все четыре страницы.
- Не рисовать рамку вокруг системного логотипа: alpha вне squircle должен оставаться нулевым.

## 6. UX-правила добавления и удаления функций

### 6.1. Frequency-First: куда поместить новую настройку

1. **Действие нужно при каждой загрузке?** Основной сценарий находится на «скачать». Верхняя панель содержит только частотные параметры и главное действие. Редкую функцию туда не добавлять.
2. **Значение отличается для конкретной ссылки?** Проверить `JobOpts` и механизм пресета/override. Порядок применения в коде: общие `Settings` → значения пресета → `JobOpts.over`.
3. **Это глобальное поведение?** Выбрать один из пятих существующих разделов:
   - «общие» — сохранение, пресеты, окно и система;
   - «видео» — качество, монтаж, субтитры и связанные файлы;
   - «музыка и источники» — формат, метаданные, замены и порядок источников;
   - «аккаунты и доступ» — вход, cookies и интеграции;
   - «вид и обновления» — масштаб, темы и обновления.
4. **Настройка зависит от другой?** Показывать зависимую строку после родительской и только при активном условии. Для поиска добавить `|| SET_FORCE_OPEN`, иначе скрытая настройка не попадёт в индекс.
5. **Функция редкая или справочная?** Использовать `Disclosure`, а не новую постоянную карточку. Песочница компонентов является примером такого скрытого содержимого.
6. **Настройка принадлежит другой странице?** Не дублировать её в настройках без необходимости: подписки управляются на странице подписок, журнал — на странице журнала.

### 6.2. Выбор контрола и плотность строки

| Смысл | Контрол |
|---|---|
| Независимое да/нет | `Switch` / `SettingRow::show_switch` |
| Одно значение из 2–5 коротких вариантов | `SegmentedControl` / `show_segmented` |
| Несколько независимых фильтров | `FilterChips` |
| Короткий текст/имя | `CompactInput` |
| Главный URL/поиск | `SearchBar` / Omnibox |
| Много вариантов или длинные подписи | ComboBox либо отдельный раскрывающийся блок |
| Статус без изменения данных | `StatusBadge` |
| Дополнительное объяснение | `.caption()` или `.help()` |
| Редкая группа | `Disclosure` |

В `SettingRow` нет программного лимита количества контролов. Нормативный предел дизайн-системы: **один основной контрол и не более двух компактных действий справа**. Если нужно больше, действия переносятся в отдельную строку или Disclosure. Это предотвращает переполнение `right_to_left` и сокращение левой колонки до минимальных 80 px.

Дополнительные правила:

- между кнопкой и Switch остаётся штатный `Spacing::sm`;
- статус входа выводится слева через `.badge()`, а не ещё одним текстом справа;
- SegmentedControl не должен состоять из длинных предложений;
- disabled используется только для реально существующего, но временно недоступного действия;
- Primary остаётся один на экран.

### 6.3. Регистрация в поиске: SET_INDEX и SET_JUMP

Новая строка настроек проходит через `indexed_row` или `indexed_caption_row`, а не напрямую через `SettingRow::show`.

Сигнатуры:

```rust
pub(crate) fn indexed_row<'a>(
    ui: &mut egui::Ui,
    label: &'a str,
    tip: &'a str,
    badge: Option<ui_kit::StatusBadge<'a>>,
    add: impl FnOnce(&mut egui::Ui),
);

fn indexed_caption_row<'a>(
    ui: &mut egui::Ui,
    label: &'a str,
    tip: &'a str,
    caption: &'a str,
    add: impl FnOnce(&mut egui::Ui),
);
```

Перед строкой `section(ui, tab, title)` задаёт `SET_GROUP = "{tab.label} / {section}"`. `indexed_row_inner` добавляет `(group, label, tip)` в `SET_INDEX`, рисует SettingRow и передаёт её rect в `paint_jump`.

Алгоритм поиска:

1. При непустом query создаётся пустой `SET_INDEX`, включается `SET_FORCE_OPEN`.
2. Все настройки один раз рисуются в невидимой `egui::Area` на `(-30000, -30000)`, шириной 700 и без интерактивности.
3. В haystack входят `group + label + tip`; строка приводится к lowercase, `ё` заменяется на `е`.
4. Каждое слово запроса должно встретиться в haystack; дубликаты `(group, label)` удаляются.
5. При выборе результата поиск очищается, вкладка восстанавливается через `SettingsTab::from_group`, для группы с «витрины» открывается список, создаётся `SET_JUMP = (group, label, now, false)`.

Подсветка и прокрутка:

```text
left  = 2.2 - (now - jump_time)
rect  = row.rect.expand2((6, 1))
alpha = max(min(left, 1) × 0.55, 0.15)
```

Первый кадр выполняет `scroll_to_rect(rect, Align::Center)`. Рамка: `rad(8)`, 1.5 px, `StrokeKind::Outside`; repaint продолжается до исчезновения jump.

При изменении названия/раздела обновить все явные SET_JUMP-цели, включая `open_account_source` и переход `--page=extension`. Группа и label являются логическими ключами, а не только видимым текстом.

Существующие входные точки должны продолжать работать:

- `--page=settings`, `--page=extension`, `--page=log`, `--page=subs`;
- `--field=...` заполняет главный `urls`;
- `--search=...` заполняет поиск настроек и обычно сочетается с `--page=settings`.

### 6.4. Пресеты и overrides

Не каждая настройка обязана входить в пресет. Решение принимается по смыслу: пресет нужен, если значение разумно переиспользовать для разных загрузок и переопределять у отдельной ссылки.

Фактический `PRESET_KEYS` содержит 15 полей:

```text
out_dir, max_height, max_fps, edit, edit_replace,
music_format, subs, thumbnail, sponsorblock, split_chapters,
sort, playlist, lyrics, custom_source_priority, music_order
```

`Settings::preset_values()` сериализует Settings и оставляет только эти ключи. `with_values()` принимает только известные ключи; `for_job()` применяет общие настройки, пресет и override в указанном порядке. При добавлении ключа нужно синхронно проверить:

- тип и serde-значение поля;
- UI сохранения/обновления пресета;
- редактор отдельной ссылки;
- применение в `for_job`;
- обратную совместимость старых пресетов и `Settings::default`;
- тесты приоритетов и overrides.

Системные поля аккаунтов, темы, масштаба, трея и обновлений не следует добавлять в PRESET_KEYS только потому, что они тоже находятся в Settings.

### 6.5. Обязательная проверка при удалении функции

1. **Удалить контрол и его бизнес-обработчик вместе.** Не оставлять неработающий Switch, кнопку или StatusBadge.
2. **Убрать пустые карточки.** Если в SettingCard не осталось видимых строк, удалять и вызов карточки, и её section.
3. **Проверить divider.** Не должно остаться divider первым, последним или двумя подряд. Условный divider должен находиться под тем же условием, что и следующая видимая строка.
4. **Проверить зависимые строки.** Если удалена родительская настройка, удалить или перепривязать условия `if setting || force`.
5. **Очистить поисковые ключи.** Удалить соответствующие вызовы `indexed_row`, явные SET_JUMP-записи, специальные открытия Disclosure и ссылки из `open_account_source`.
6. **Сохранить CLI.** Проверить `--page`, `--search`, `--field`; при переименовании оставшегося раздела обновить mapping без изменения публичных значений флагов.
7. **Проверить пресеты и JSON.** Удаление поля из PRESET_KEYS не должно ломать чтение старых файлов. Для сохраняемых данных предусмотреть serde default/legacy-совместимость; не удалять молча пользовательские значения, если они ещё нужны миграции.
8. **Проверить другие страницы.** Не оставить пустой баннер, summary, пункт меню или переход на удалённую функцию.
9. **Проверить все темы и масштабы.** Особое внимание: эталонная dark, light, neon, paper, material; 80% и 150%; узкое окно. Отсутствие строки не должно сдвинуть инвариант Y главного поля.
10. **Запустить проверки:** `cargo fmt --check`, `cargo check -p vgd --bin vgd-gui`, `cargo test --workspace`, `git diff --check`; визуально проверить изменённую страницу.

### 6.6. Минимальный чек-лист нового компонента

- Использует `Pal`, `Lay`, `Spacing`, `Heights`, `TextRole`, а не локальные случайные значения.
- Имеет явные idle/hover/active/disabled/drag либо документировано, почему состояние неприменимо.
- Центрирует текст через известный rect, а не подбирает `add_space`.
- Учитывает `ui.opacity()` и HiDPI.
- Не добавляет вложенную карточку и не меняет Y основных полей.
- Возвращает событие наружу и не импортирует бизнес-логику приложения в `ui_kit`.
- Проверен в песочнице и на реальной странице, в dark/light/material и при 80/150% масштаба.
## 7. Архитектурные инварианты страниц вне «Настроек»

Дизайн-система защищает не только `settings_ui.rs`, но и три рабочие страницы приложения.

### 7.1. Страница «скачать» (`Page::Download`)
1. **Неподвижность панели быстрых действий:** ряд под `Omnibox` (селектор качества слева + кнопки выбора папки, `вставить` и главная `↓ скачать` справа) является статичным якорем экрана. Раскрытие блока `параметры` **не имеет права** скрывать, сдвигать или переносить капсулу выбора качества внутрь раскрытой карточки.
2. **Запрет дублирования контролов:** ни один параметр не может отображаться одновременно над карточкой `параметры` и внутри неё. Раскрытая карточка содержит только дополнительные переопределения задачи (`фрагмент`, `только звук`, `микс → отдельные треки`, `макс. fps`, `для монтажа`, выбор папки).
3. **Меню выбора папки:** активная папка помечается строго через `StatusBadge::ok("сейчас")`, а не голым цветным текстом; список папок отделяется от нижних кнопок (`другая папка…`, `открыть`) штатным `SettingCard::divider`.
4. **Чистота шапки:** между `PageHeader("very good downloader")` и `Omnibox` запрещены любые списки поддерживаемых сайтов, подзаголовки и промо-строки.

### 7.2. Страница «подписки» (`Page::Subs`)
1. **Строка добавления (`H_HERO = dens(42)`):** `Omnibox` и кнопка `добавить` (`ButtonSize::Hero`) стоят на одной линии `Y = 96 px` (в базовой теме) и никогда не растягиваются по `available_height()`.
2. **Позиция пояснений:** любой вводный/справочный текст располагается строго **под** строкой ввода (`dens(10)` сверху, `TextRole::Caption`, цвет `muted`), никогда — над ней.

### 7.3. Страница «журнал» (`Page::Log`)
1. **Связность поиска и вывода:** расстояние между `SearchBar` и карточкой журнала фиксировано плотным зазором `Spacing::sm` (`pad(8)`), чтобы они считывались как единый инструмент.
2. **Двухрежимная геометрия контейнера:**
   - **Пустой журнал (`entries.is_empty()`):** кнопки `копировать`/`очистить` не загромождают пустой экран; рендерится компактная карточка высотой `dens(52)` на фоне `surface` без рамки. Запрещено растягивать пустой прямоугольник до низа окна.
   - **Непустой журнал:** карточка получает шапку `dens(36)` (счётчик найденного слева, компактные действия справа, снизу `divider`) и растёт по контенту вплоть до `available_height() - Spacing::xl`.
3. **Выравнивание лога:** текст внутри области журнала всегда строится строго от верхнего левого угла (`Layout::top_down(Align::Min)`), моноширинным кеглем, без горизонтального или вертикального центрирования.

## 8. Количественные лимиты и правила текста (UX Guardrails)

### 8.1. Жёсткие численные потолки (защита от перегруза)
- **Навигация верхнего уровня (`Navigation Rail`):** строго **4 страницы**. Новая крупная фича встраивается в существующую страницу, а не создаёт 5-ю иконку в сайдбаре.
- **Разделы в «Настройках» (`FilterChips`):** строго **5 вкладок** (`общие`, `видео`, `музыка и источники`, `аккаунты и доступ`, `вид и обновления`). Запрещено дробить настройки на новые мелкие категории.
- **Плотность одной карточки (`SettingCard`):** от **1 до 7 строк**. Если карточка разрастается до 8+ строк, редкие параметры выносятся в `Disclosure` или карточка делится на две логические группы по частотности (частые — в первой карточке вкладки, редкие — ниже).
- **Варианты в `SegmentedControl`:** максимум **6 коротких значений** (суммарная ширина обязана помещаться в одну строку при `column = 640` и масштабе `125%` без переноса!). Если вариантов больше или слова длинные — менять паттерн на выпадающий список / `Disclosure`.
- **Правый слот `SettingRow`:** максимум **1 основной контрол** (или связка из 2 компактных кнопок / кнопки + `Switch` с зазором `Spacing::sm`). Запрещено ставить два `Switch` в одну строку.

### 8.2. Правила микрокопирайтинга (Voice & Tone)
1. **Никаких «стен текста» над карточками:** запрещено писать многострочные инструкции между заголовком секции и `SettingCard`.
2. **Разделение `.caption()` и `.help()`:**
   - `.caption()` — только динамическое текущее значение (например, путь `E:\music`) или критическое условие работы в **1 короткую строку** (до ~70 символов).
   - `.help()` (`HelpTip ?`) — все технические детали, ограничения сервисов, объяснения про DRM, форматы и куки (до 2–3 лаконичных предложений).
3. **Длина подписей на контролах:**
   - Кнопки и сегменты: **1–2 слова** (`выбрать`, `войти`, `как есть`, `mp3 320`), глаголы в инфинитиве для действий.
   - `StatusBadge`: **1–2 слова** статуса без знаков препинания (`готов`, `сейчас`, `вход выполнен`, `нет входа`).

## 9. Протокол принятия решений в спорных случаях (для разработчика и AI-агентов)

Если новая задача вступает в конфликт с ограничениями разделов 1–8, **запрещено молча изобретать локальные костыли** (уменьшать шрифт до 9–10 px, лепить вторую строку сегментов, добавлять вложенные рамки или сдвигать `Y` главного поля).

Действовать строго по алгоритму:
1. **Проверить возможность упрощения:** можно ли выразить функцию через уже существующий паттерн (`SettingRow`, `StatusBadge`, `Disclosure`, `ReorderableList`)?
2. **Приоритет математики над «подгонкой на глаз»:** любой новый элемент должен вычислять свои границы от `Spacing`, `Heights`, `dens()`, `pad()` и проверять невыход за `avail_left_w >= 80 px` и `min_safe_pad_x`.
3. **Остановка на дизайн-ревью:** если функция требует нового типа виджета, нарушает потолок плотности строки или меняет главный экран «скачать», агент **обязан остановиться до написания кода**, описать конфликт с `docs/DESIGN_SYSTEM.md` и предложить пользователю 2–3 чистых архитектурных варианта (при необходимости — с быстрым интерактивным HTML-превью).
