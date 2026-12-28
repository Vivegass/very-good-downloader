//! Окно программы: минималистичный тёмный интерфейс — ссылка, очередь, настройки, журнал.
#![windows_subsystem = "windows"]

use eframe::egui;
use egui::{
    Align, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Layout,
    Margin, RichText, Sense, Stroke, StrokeKind, TextStyle, Vec2,
};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use vgd::appinfo::{open_path, reveal, APP_NAME, APP_VERSION};
use vgd::downloader::{plan_existing, update_ytdlp, ytdlp_version};
use vgd::i18n::tr;
use vgd::ipc;
use vgd::tr_format;
#[path = "gui/batch_ui.rs"]
mod batch_ui;
use vgd::queue::{Event as QEvent, Job, Outcome, Queue, State};
use vgd::settings::{
    JobOpts, MainMode, MusicFileFormat, MusicFolderLayout, MusicPreset, NoFlacAction, ProxyMode,
    Settings, Subscription, BROWSERS,
};
use vgd::sort::{apply_plan, default_topics, load_topics, save_topics, Topics};
use vgd::theme::{self, Rgb, Theme};

#[path = "gui/appearance.rs"]
mod appearance;
#[path = "gui/autoscroll.rs"]
mod autoscroll;
use autoscroll::AutoScroll;
#[path = "gui/music_guide.rs"]
mod music_guide;
#[path = "gui/settings_ui.rs"]
mod settings_ui;
#[path = "gui/theme_assets.rs"]
mod theme_assets;
#[path = "gui/ui_kit.rs"]
mod ui_kit;
#[path = "gui/update_ui.rs"]
mod update_ui;

// ---------- палитра ----------

// Цвета берутся из текущей темы (vgd::theme): тёмная по умолчанию, светлая, свои из папки themes.

#[derive(Clone, Copy)]
struct Pal {
    bg: Color32,
    sidebar: Color32,
    sidebar_line: Color32,
    surface: Color32,
    surface_hi: Color32,
    pill: Color32,
    border: Color32,
    divider: Color32,
    outline: Color32,
    window: Color32,
    field: Color32,
    selection: Color32,
    text: Color32,
    text_hover: Color32,
    muted: Color32,
    faint: Color32,
    accent: Color32,
    accent_hover: Color32,
    on_accent: Color32,
    toggle_off: Color32,
    knob_off: Color32,
    knob_on: Color32,
    track: Color32,
    ok: Color32,
    ok_bg: Color32,
    err: Color32,
    warn: Color32,
    warn_bg: Color32,
    /// множитель скругления углов
    radius: f32,
    /// значки обычными символами вместо Segoe MDL2
    symbols: bool,
    lay: Lay,
}

/// Раскладка и форма из темы (layout), в удобном для рисования виде.
#[derive(Clone, Copy)]
struct Lay {
    /// 0 — слева, 1 — сверху, 2 — снизу
    nav: u8,
    nav_labels: bool,
    nav_width: f32,
    /// 0 — значок программы, 1 — значок и название, 2 — ничего
    header: u8,
    column: f32,
    /// 0 — заливка, 1 — рамка, 2 — без фона
    cards: u8,
    /// 0 — нет, 1 — тень, 2 — свечение
    shadow: u8,
    density: f32,
    padding: f32,
    /// 0 — скруглённые, 1 — прямоугольные, 2 — контур, 3 — плоские, 4 — тональные (Material 3)
    buttons: u8,
    /// скругление кнопок / поля для ссылок в точках; < 0 — по radius
    btn_r: f32,
    field_r: f32,
    /// тумблеры в стиле Material 3
    m3_switch: bool,
    bg: [Color32; 3],
    bg_n: usize,
    image_opacity: f32,
    bold: bool,
    upper: bool,
    light: bool,
}

fn idx(v: &str, opts: &[&str]) -> u8 {
    opts.iter().position(|o| *o == v).unwrap_or(0) as u8
}

impl Lay {
    fn of(t: &Theme) -> Self {
        let l = &t.layout;
        let mut bg = [rgb(t.bg); 3];
        for (i, c) in l.background.iter().take(3).enumerate() {
            bg[i] = rgb(*c);
        }
        Lay {
            nav: idx(&l.nav, &["left", "top", "bottom"]),
            nav_labels: l.nav_labels,
            nav_width: l.nav_width,
            header: idx(&l.header, &["logo", "name", "none"]),
            column: l.column,
            cards: idx(&l.cards, &["fill", "outline", "none"]),
            shadow: idx(&l.shadow, &["none", "shadow", "glow"]),
            density: l.density,
            padding: l.padding,
            buttons: idx(&l.buttons, &["pill", "rect", "outline", "flat", "tonal"]),
            btn_r: l.button_radius,
            field_r: l.field_radius,
            m3_switch: l.switch == "m3",
            bg,
            bg_n: l.background.len().min(3),
            image_opacity: l.image_opacity,
            bold: l.bold_headings,
            upper: l.caps == "upper",
            light: t.is_light(),
        }
    }
}

fn rgb(c: Rgb) -> Color32 {
    Color32::from_rgb(c.0[0], c.0[1], c.0[2])
}

impl Pal {
    fn of(t: &Theme) -> Self {
        Pal {
            bg: rgb(t.bg),
            sidebar: rgb(t.sidebar),
            sidebar_line: rgb(t.sidebar_line),
            surface: rgb(t.surface),
            surface_hi: rgb(t.surface_hi),
            pill: rgb(t.pill),
            border: rgb(t.border),
            divider: rgb(t.divider),
            outline: rgb(t.outline),
            window: rgb(t.window),
            field: rgb(t.field),
            selection: rgb(t.selection),
            text: if !t.is_light() && t.text.0 == [255, 255, 255] {
                Color32::from_rgb(236, 236, 236)
            } else {
                rgb(t.text)
            },
            text_hover: rgb(t.text_hover),
            muted: rgb(t.muted),
            faint: rgb(t.faint),
            accent: rgb(t.accent),
            accent_hover: rgb(t.accent_hover),
            on_accent: rgb(t.on_accent),
            toggle_off: rgb(t.toggle_off),
            knob_off: rgb(t.knob_off),
            knob_on: rgb(t.knob_on),
            track: rgb(t.track),
            ok: rgb(t.ok),
            ok_bg: rgb(t.ok_bg),
            err: rgb(t.err),
            warn: rgb(t.warn),
            warn_bg: rgb(t.warn_bg),
            radius: t.radius,
            symbols: t.icons == "symbols",
            lay: Lay::of(t),
        }
    }
}

thread_local! {
    static PAL: std::cell::Cell<Pal> = std::cell::Cell::new(Pal::of(&theme::dark()));
    /// поиск по настройкам: пока Some — row() записывает сюда (группа, пункт, пояснение)
    static SET_INDEX: std::cell::RefCell<Option<Vec<(String, String, String, String)>>> = const { std::cell::RefCell::new(None) };
    /// группа настроек, которую сейчас рисуем
    static SET_GROUP: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
    /// пока собираем указатель — все группы открыты
    static SET_FORCE_OPEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// выбранный в поиске пункт: (группа, пункт, когда выбран, уже прокручен)
    static SET_JUMP: std::cell::RefCell<Option<(String, String, f64, bool)>> = const { std::cell::RefCell::new(None) };
}

/// Цвета текущей темы.
fn pal() -> Pal {
    PAL.with(|p| p.get())
}

/// Скругление с учётом темы.
fn rad(r: u8) -> u8 {
    (r as f32 * pal().radius).round().clamp(0.0, 255.0) as u8
}

/// Скругление кнопок: у прямоугольных — почти без него.
fn btn_rad(r: u8) -> u8 {
    let lay = pal().lay;
    if lay.btn_r >= 0.0 {
        lay.btn_r.round().min(255.0) as u8
    } else if lay.buttons == 1 {
        rad(r).min(3)
    } else {
        rad(r)
    }
}

/// Слой наведения (как state layer в Material 3): цвет чуть ближе к цвету текста.
fn hover_of(c: Color32) -> Color32 {
    c.lerp_to_gamma(pal().text, 0.08)
}

/// Отступ по горизонтали: множитель темы, при скруглении больше обычного — шире, чтобы текст не прилипал к углам.
fn pad(x: f32) -> f32 {
    let p = pal();
    x * p.lay.padding * (1.0 + (p.radius - 1.0).max(0.0) * 0.5)
}

/// Высота строк и кнопок с учётом плотности.
fn dens(x: f32) -> f32 {
    (x * pal().lay.density).round()
}

/// Внутренние поля карточек и плашек.
fn margin(x: f32, y: f32) -> Margin {
    let p = pal();
    Margin::symmetric(
        pad(x).round().clamp(0.0, 120.0) as i8,
        (y * p.lay.padding * p.lay.density)
            .round()
            .clamp(0.0, 120.0) as i8,
    )
}

/// Тень или свечение под карточками.
fn card_shadow() -> egui::Shadow {
    let p = pal();
    match p.lay.shadow {
        1 => egui::Shadow {
            offset: [0, 4],
            blur: 18,
            spread: 0,
            color: Color32::from_black_alpha(if p.lay.light { 28 } else { 110 }),
        },
        2 => egui::Shadow {
            offset: [0, 0],
            blur: 16,
            spread: 0,
            color: p.accent.gamma_multiply(0.28),
        },
        _ => egui::Shadow::NONE,
    }
}

/// Заголовок страницы.
fn heading(text: &str, size: f32) -> RichText {
    let display = localized_display(text);
    let r = RichText::new(display).size(size).color(pal().text);
    if pal().lay.bold {
        r.family(bold())
    } else {
        r
    }
}

/// Фон окна: градиент сверху вниз и картинка из темы.
fn paint_background(ui: &egui::Ui) {
    let p = pal();
    let rect = ui.max_rect();
    let v2_background = THEME_RESOURCES.with(|r| r.borrow().window_background().cloned());
    if let Some(background) = v2_background {
        let painter = ui.painter();
        painter.rect_filled(rect, 0, background.solid.map(rgb).unwrap_or(p.bg));
        if let Some(gradient) = background.gradient {
            if let Some(colors) = gradient.colors {
                let colors: Vec<_> = colors.into_iter().map(rgb).collect();
                if !colors.is_empty() {
                    theme_assets::paint_gradient(
                        painter,
                        rect,
                        &colors,
                        gradient.angle_deg.unwrap_or(90.0),
                    );
                }
            }
        }
        if let Some(image) = background.image {
            if let Some(tex) = THEME_RESOURCES.with(|r| r.borrow().texture("window_background").cloned()) {
                let [w, h] = tex.size();
                let image_aspect = w as f32 / h.max(1) as f32;
                let rect_aspect = rect.width() / rect.height().max(1.0);
                let uv = if image.mode == Some(theme::ImageMode::Tile) {
                    egui::Rect::from_min_max(
                        egui::Pos2::ZERO,
                        egui::pos2(rect.width() / w.max(1) as f32, rect.height() / h.max(1) as f32),
                    )
                } else if image_aspect > rect_aspect {
                    let f = rect_aspect / image_aspect;
                    egui::Rect::from_min_max(egui::pos2((1.0 - f) / 2.0, 0.0), egui::pos2((1.0 + f) / 2.0, 1.0))
                } else {
                    let f = image_aspect / rect_aspect;
                    egui::Rect::from_min_max(egui::pos2(0.0, (1.0 - f) / 2.0), egui::pos2(1.0, (1.0 + f) / 2.0))
                };
                painter.image(
                    tex.id(),
                    rect,
                    uv,
                    Color32::WHITE.gamma_multiply(image.opacity.unwrap_or(1.0).clamp(0.0, 1.0)),
                );
            }
        }
        return;
    }
    if let Some(v2) = THEME_RESOURCES.with(|r| {
        r.borrow().texture("window_background").cloned()
    }) {
        let [w, h] = v2.size();
        let image_aspect = w as f32 / h.max(1) as f32;
        let rect_aspect = rect.width() / rect.height().max(1.0);
        let uv = if image_aspect > rect_aspect {
            let f = rect_aspect / image_aspect;
            egui::Rect::from_min_max(egui::pos2((1.0 - f) / 2.0, 0.0), egui::pos2((1.0 + f) / 2.0, 1.0))
        } else {
            let f = image_aspect / rect_aspect;
            egui::Rect::from_min_max(egui::pos2(0.0, (1.0 - f) / 2.0), egui::pos2(1.0, (1.0 + f) / 2.0))
        };
        ui.painter().image(v2.id(), rect, uv, Color32::WHITE);
    }
    if p.lay.bg_n >= 2 {
        let mut m = egui::Mesh::default();
        let n = p.lay.bg_n;
        for i in 0..n {
            let y = egui::lerp(rect.top()..=rect.bottom(), i as f32 / (n - 1) as f32);
            m.colored_vertex(egui::pos2(rect.left(), y), p.lay.bg[i]);
            m.colored_vertex(egui::pos2(rect.right(), y), p.lay.bg[i]);
            if i > 0 {
                let k = (i * 2) as u32;
                m.add_triangle(k - 2, k - 1, k);
                m.add_triangle(k - 1, k, k + 1);
            }
        }
        ui.painter().add(egui::Shape::mesh(m));
    }
    BG_IMG.with(|b| {
        if let Some(tex) = &b.borrow().1 {
            // как «cover»: заполнить всё, лишнее обрезать
            let [w, h] = tex.size();
            let (ia, ra) = (
                w as f32 / h.max(1) as f32,
                rect.width() / rect.height().max(1.0),
            );
            let uv = if ia > ra {
                let f = ra / ia;
                egui::Rect::from_min_max(
                    egui::pos2((1.0 - f) / 2.0, 0.0),
                    egui::pos2((1.0 + f) / 2.0, 1.0),
                )
            } else {
                let f = ia / ra;
                egui::Rect::from_min_max(
                    egui::pos2(0.0, (1.0 - f) / 2.0),
                    egui::pos2(1.0, (1.0 + f) / 2.0),
                )
            };
            ui.painter().image(
                tex.id(),
                rect,
                uv,
                Color32::WHITE.gamma_multiply(p.lay.image_opacity),
            );
        }
    });
}

// Значки из шрифта Segoe MDL2 Assets (есть в каждой Windows 10/11).
/// метка в settings.json → collapsed: «параметры» на главной свёрнуты
const OPTS_COLLAPSED: &str = "главная: параметры";
const I_DOWNLOAD: char = '\u{E896}';
const I_SETTINGS: char = '\u{E713}';
/// Журнал: CommandPrompt — терминальный глиф, есть во всех версиях Segoe MDL2
/// (кодовая точка E8A5 на части машин рисуется пустым квадратом-тофу).
const I_LOG: char = '\u{E756}';
const I_LINK: char = '\u{E71B}';
const I_PASTE: char = '\u{E77F}';
const I_FOLDER: char = '\u{E8B7}';
const I_CLOSE: char = '\u{E711}';
const I_RETRY: char = '\u{E72C}';
const I_SUBS: char = '\u{E728}';
const I_PAUSE: char = '\u{E769}';
const I_PLAY: char = '\u{E768}';
const I_UP: char = '\u{E70E}';
const I_DOWN: char = '\u{E70D}';
const I_SEARCH: char = '\u{E721}';

fn icons() -> FontFamily {
    FontFamily::Name("icons".into())
}

/// Значок с учётом темы: в наборе «символы» — обычные знаки вместо Segoe MDL2.
fn glyph(icon: char) -> char {
    if !pal().symbols {
        return icon;
    }
    match icon {
        I_DOWNLOAD => '↓',
        I_SETTINGS => '⚙',
        I_LOG => '☰',
        I_LINK => '🔗',
        I_PASTE => '📋',
        I_FOLDER => '📁',
        I_CLOSE => '✕',
        I_RETRY => '↻',
        I_SUBS => '★',
        I_PAUSE => '⏸',
        I_PLAY => '▶',
        I_UP => '▲',
        I_DOWN => '▼',
        I_SEARCH => '⌕',
        other => other,
    }
}

// ---------- названия ----------

fn browser_name(b: &str) -> &'static str {
    match b {
        "firefox" => "firefox",
        "chrome" => "chrome",
        "edge" => "edge",
        "brave" => "brave",
        "opera" => "opera",
        "vivaldi" => "vivaldi",
        "chromium" => "chromium",
        "file" => tr("файл…", "file…"),
        _ => tr("нет", "none"),
    }
}

fn height_short(h: u32) -> &'static str {
    match h {
        2160 => "4k",
        1440 => "1440p",
        1080 => "1080p",
        720 => "720p",
        480 => "480p",
        _ => tr("макс", "max"),
    }
}

fn stage_name(s: &str) -> &'static str {
    match s {
        "video" => tr("видео", "video"),
        "audio" => tr("звук", "audio"),
        "merge" => tr("склейка", "merging"),
        "edit" => tr("перекодирование", "encoding"),
        "subs" => tr("субтитры", "subtitles"),
        "done" => tr("готово", "done"),
        "error" => tr("ошибка", "error"),
        "wait" => tr("ожидание", "waiting"),
        "cancel" => tr("отменено", "canceled"),
        "queued" => tr("в очереди", "queued"),
        "paused" => tr("на паузе", "paused"),
        _ => tr("подготовка", "preparing"),
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Download,
    Settings,
    Subs,
    Log,
}

/// Stable key for optional themed navigation icons.
fn nav_icon_key(page: Page) -> &'static str {
    match page {
        Page::Download => "download",
        Page::Settings => "settings",
        Page::Subs => "subs",
        Page::Log => "log",
    }
}

enum Event {
    /// от рабочих нитей очереди (vgd::queue)
    Queue(QEvent),
    Log(String),
    Status(String),
    RetagDone,
    SortPlan(Vec<(PathBuf, PathBuf)>),
    YtdlpVersion(String),
    /// ссылки из браузера, Spotify или второго запуска программы; «показать окно»
    External(ipc::Incoming),
    /// установка кнопок в Spotify закончилась: успех / текст ошибки
    SpotifyDone(Result<(), String>),
    /// вход в Яндекс: код, страница и дедлайн кода (unix, сек) (Some) или вход закончился (None)
    YandexCode(Option<(String, String, u64)>),
    /// обновление программы: проверка, прогресс скачивания (gui/update_ui.rs)
    Update(update_ui::UpdEvent),
    /// выбор по названию: запрос и что нашлось в каталоге
    Catalog(String, Result<vgd::catalog::Catalog, String>),
    /// окно дискографии: номер открытия окна и релизы исполнителя
    Artist(u64, Result<vgd::catalog::Artist, String>),
    /// обложка загружена (None — не вышло)
    Cover(String, Option<egui::ColorImage>),
}

/// Выбор по названию: что спрошено у каталога, что показано, когда менялся текст.
#[derive(Default)]
struct CatState {
    typed: String,
    typed_at: f64,
    asked: String,
    shown: String,
    res: Option<Result<vgd::catalog::Catalog, String>>,
    loading: bool,
    /// показать все найденные, а не первые
    more: bool,
    /// список закрыт для этого текста
    closed: String,
}

/// Окно дискографии.
struct Disco {
    /// номер открытия: ответ от прошлого окна не попадёт в новое
    token: u64,
    name: String,
    picture: String,
    artist: Option<Result<vgd::catalog::Artist, String>>,
    picked: Vec<bool>,
    /// альбомы, EP, синглы, сборники
    kinds: [bool; 4],
    live: bool,
    nodup: bool,
}

fn disco_kinds() -> [(&'static str, &'static str); 4] {
    [
        ("album", tr("альбомы", "albums")),
        ("ep", "EP"),
        ("single", tr("синглы", "singles")),
        ("compile", tr("сборники", "compilations")),
    ]
}

impl Disco {
    fn new(token: u64, name: String, picture: String) -> Self {
        Disco {
            token,
            name,
            picture,
            artist: None,
            picked: Vec::new(),
            kinds: [true, true, false, false],
            live: false,
            nodup: true,
        }
    }

    /// Галочки по фильтрам сверху (ручные галочки сбрасываются при смене фильтра).
    fn apply(&mut self) {
        if let Some(Ok(a)) = &self.artist {
            self.picked = a
                .releases
                .iter()
                .map(|r| {
                    let k = disco_kinds()
                        .iter()
                        .position(|(x, _)| *x == r.kind)
                        .unwrap_or(0);
                    self.kinds[k] && (self.live || !r.live) && (!self.nodup || !r.dup)
                })
                .collect();
        }
    }
}

enum Action {
    Cancel(u64),
    Pause(u64),
    Resume(u64),
    /// сдвинуть карточку вверх (-1) или вниз (+1)
    Move(u64, i32),
    /// открыть/закрыть настройки ссылки
    EditOpts(u64),
    Remove(u64),
    Retry(u64),
    /// «показать в папке»: выделить главный файл в Проводнике (плейлист — открыть его папку)
    Reveal(Vec<String>),
    /// щелчок по названию готовой загрузки: открыть файл программой по умолчанию (плейлист — папку)
    Open(Vec<String>),
}

/// Черновик музыкальных карточек «параметров»: значения для следующих ссылок,
/// общие настройки не меняют (см. `.swarm-presets/CONTRACT.md`, раздел 3.3).
/// Инициализируется из настроек, подгоняется под выбранный пресет.
#[derive(Clone)]
struct MusicDraft {
    file_format: MusicFileFormat,
    lyrics_lrc: bool,
    no_flac_action: NoFlacAction,
    verify_audio: bool,
    /// «фиты, ремиксы и каверы»: разрешать версии with/feat/remix/cover,
    /// которых не было в запросе (по умолчанию строго отсекаются).
    allow_variants: bool,
    /// «оригинал без цензуры»: для русских треков искать версии без запикиваний мата
    /// (p2p и ранние заливы в обход цензуры стримингов).
    prefer_uncensored: bool,
    folder_layout: MusicFolderLayout,
    /// своя папка музыки на эти ссылки ("" — подпапка «Музыка» в папке загрузок)
    out_dir: String,
}

impl MusicDraft {
    fn from_settings(s: &Settings) -> Self {
        MusicDraft {
            file_format: s.music_file_format,
            lyrics_lrc: s.lyrics_lrc,
            no_flac_action: s.no_flac_action,
            verify_audio: s.verify_audio,
            allow_variants: s.allow_variants,
            prefer_uncensored: s.prefer_uncensored,
            folder_layout: s.music_folder_layout,
            out_dir: s.music_out_dir.clone(),
        }
    }

    /// Папка музыки для черновика: та же формула, что `music::music_root`.
    fn music_root(&self, s: &Settings) -> PathBuf {
        if self.out_dir.trim().is_empty() {
            PathBuf::from(&s.out_dir).join(tr("Музыка", "music"))
        } else {
            PathBuf::from(self.out_dir.trim())
        }
    }

    /// Отличается ли черновик от общих настроек (подпись и кнопка «сбросить»).
    fn differs_from(&self, s: &Settings) -> bool {
        let mut base = MusicDraft::from_settings(s);
        base.clamp_to_preset(s.effective_music_preset());
        self.file_format != base.file_format
            || self.lyrics_lrc != base.lyrics_lrc
            || self.no_flac_action != base.no_flac_action
            || self.verify_audio != base.verify_audio
            || self.allow_variants != base.allow_variants
            || self.prefer_uncensored != base.prefer_uncensored
            || self.folder_layout != base.folder_layout
            || self.out_dir != base.out_dir
    }

    /// Подогнать черновик под пресет: недоступные для пресета значения сбрасываются,
    /// «если нет flac» ставится по умолчанию пресета (в hi-res — «пропускать»,
    /// но пользователь может переопределить его для текущей загрузки).
    fn clamp_to_preset(&mut self, preset: MusicPreset) {
        match preset {
            MusicPreset::HiRes => {
                self.no_flac_action = NoFlacAction::Skip;
                if matches!(
                    self.file_format,
                    MusicFileFormat::Mp3 | MusicFileFormat::Opus
                ) {
                    self.file_format = MusicFileFormat::Auto;
                }
            }
            MusicPreset::Medium => {
                self.no_flac_action = NoFlacAction::BestLossy;
                if self.file_format == MusicFileFormat::Flac {
                    self.file_format = MusicFileFormat::Auto;
                }
            }
            _ => {}
        }
    }
}

struct App {
    page: Page,
    s: Settings,
    urls: String,
    /// очередь загрузок (общая с Android, vgd::queue): карточки, нити, пауза, порядок
    q: Queue,
    tx: Sender<Event>,
    rx: Receiver<Event>,
    /// карточка, у которой открыты свои настройки
    edit_job: Option<u64>,
    /// поле «название нового пресета»
    preset_new: String,
    /// вход в Яндекс идёт: код, страница и дедлайн кода (unix, сек)
    ya_code: Option<(String, String, u64)>,
    /// выбор по названию под полем ссылок
    cat: CatState,
    /// окно дискографии
    disco: Option<Disco>,
    disco_seq: u64,
    /// «--disco=27» — открыть окно дискографии исполнителя Deezer при запуске (для снимков окна)
    start_disco: Option<i64>,
    /// обложки по адресу: None — грузится или не загрузилась
    covers: std::collections::HashMap<String, Option<egui::TextureHandle>>,
    /// «войти через браузер» нажато: какой сервис и когда (ждём куки от расширения)
    acc_wait: Option<(&'static str, f64)>,
    log: Vec<String>,
    /// журнал: строка поиска и «поставить в неё курсор» (Ctrl+F)
    log_find: String,
    log_find_focus: bool,
    /// журнал: кэш единственного TextEdit — собранный текст под (число строк, запрос, ширина)
    log_cache_text: String,
    log_cache_key: Option<(usize, String, u32)>,
    log_cache_job: Arc<egui::text::LayoutJob>,
    /// журнал: липнуть к низу, пока пользователь сам не отмотал вверх (и нет выделения)
    log_stick: bool,
    status: String,
    sort_plan: Option<Vec<(PathBuf, PathBuf)>>,
    sort_root: PathBuf,
    confirm_exit: bool,
    exiting: bool,
    side_task: bool,
    retag_in_flight: bool,
    ytdlp: String,
    logo: Option<egui::TextureHandle>,
    ctx: egui::Context,
    /// параметры для следующих ссылок: фрагмент, только звук
    next_opts: JobOpts,
    show_opts: bool,
    /// шпаргалка по источникам: открытое модальное окно и скрытая навсегда плашка
    guide_open: bool,
    guide_banner_hidden: bool,
    /// музыкальные карточки «параметров»: черновик на следующие ссылки
    music_draft: MusicDraft,
    /// строка поиска на странице настроек
    set_search: String,
    /// выбранный раздел и временное состояние блоков настроек
    settings_ui: settings_ui::SettingsUi,
    /// буфер обмена: последняя увиденная ссылка и предложение её скачать
    clip_last: String,
    clip_offer: Option<String>,
    clip_at: f64,
    /// поле «добавить подписку»
    sub_new: String,
    subs_started: bool,
    /// значок в трее и его меню
    _tray: Option<TrayIcon>,
    tray_rx: Receiver<TrayIconEvent>,
    menu_rx: Receiver<MenuEvent>,
    tray_open: MenuId,
    tray_quit: MenuId,
    hidden: bool,
    /// новый масштаб интерфейса — применяется в начале следующего кадра, а не посреди отрисовки
    pending_zoom: Option<f32>,
    /// после «установить в браузер»: в какой браузер ставим (показываем шаги)
    ext_steps: Option<&'static str>,
    /// открыто из установщика (`--page=extension`): сразу предложить выбрать браузер
    ext_wizard: bool,
    /// редактор категорий: (название до правки, название, ключевые слова через запятую)
    topics_edit: Option<Vec<(String, String, String)>>,
    /// главный экран: раскрыт список папок загрузок
    show_folders: bool,
    /// текущая тема оформления и редактор тем (gui/appearance.rs)
    theme: Theme,
    themes: appearance::ThemeUi,
    /// заявки из браузера/Spotify (`POST /add`): номер → карточки; их состояние отдаётся по `/status`
    tickets: Vec<(u64, Vec<u64>)>,
    /// запуск в фоне при входе в Windows (запись в реестре)
    autostart: bool,
    /// запущено в фоне: окно создано за краем экрана (eframe всё равно показывает его после первого кадра —
    /// прячем на первых кадрах), при первом показе — поставить по центру
    offscreen: bool,
    hide_frames: u8,
    /// обновление программы (gui/update_ui.rs)
    upd: update_ui::UpdateUi,
}

impl App {
    /// `inbox` — ссылки, принятые портом ещё до создания окна (порт занимает `main`);
    /// `background` — запуск без окна (`--background`, из расширения или Spotify).
    fn new(
        cc: &eframe::CreationContext<'_>,
        inbox: Receiver<ipc::Incoming>,
        background: bool,
    ) -> Self {
        let (tx, rx) = channel();
        // Масштаб только из настроек: Ctrl+колесо/Ctrl+= в egui отключены, чтобы не путались с сохранённым.
        cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
        cc.egui_ctx.tessellation_options_mut(|options| {
            options.feathering = true;
            options.round_text_to_pixels = true;
        });
        // Ссылки из расширения браузера, Spotify и второго запуска — и те, что пришли, пока окно создавалось.
        {
            let tx = tx.clone();
            let ctx = cc.egui_ctx.clone();
            std::thread::spawn(move || {
                for m in inbox {
                    let _ = tx.send(Event::External(m));
                    ctx.request_repaint();
                }
            });
        }
        if let Ok(exe) = std::env::current_exe() {
            vgd::appinfo::fix_autostart(&exe);
        }
        let mut s = Settings::load();
        // Язык интерфейса: системный определяется ОС, явный выбор из settings.json.
        vgd::i18n::set(s.language);
        // «параметры» на главной развёрнуты, пока их не свернули (запоминается в settings.json → collapsed)
        let opts_open = !s.collapsed.iter().any(|c| c == OPTS_COLLAPSED);
        // Своей темы больше нет в папке — тёмная.
        if let Some(stem) = s.theme.strip_prefix(theme::FILE_PREFIX) {
            if !theme::dir().join(format!("{stem}.json")).is_file() {
                s.theme.clear();
            }
        }
        let loaded = theme::load_in(&theme::dir(), &s.theme).unwrap_or_else(|_| theme::load_in(&theme::dir(), "").expect("built-in dark theme"));
        let theme = loaded.theme.clone();
        let _ = apply_loaded_theme(&cc.egui_ctx, &loaded);
        // инструкция по темам — в папку тем (только если её нет или она старее)
        std::thread::spawn(|| {
            let _ = theme::guide::ensure(&theme::dir());
        });
        cc.egui_ctx.set_zoom_factor(s.ui_scale.clamp(0.5, 3.0));
        let logo = eframe::icon_data::from_png_bytes(include_bytes!("../../../app.png"))
            .ok()
            .map(|ic| {
                let img = egui::ColorImage::from_rgba_unmultiplied(
                    [ic.width as usize, ic.height as usize],
                    &ic.rgba,
                );
                cc.egui_ctx
                    .load_texture("logo", img, egui::TextureOptions::LINEAR)
            });
        {
            let tx = tx.clone();
            let ctx = cc.egui_ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(Event::YtdlpVersion(
                    ytdlp_version().unwrap_or_else(|| tr("не найден", "not found").into()),
                ));
                ctx.request_repaint();
            });
        }
        // Прогрев сети: на некоторых компьютерах первый запрос процесса ждёт секунды (медленный DNS) —
        // пусть это случится сейчас, а не когда человек начнёт искать трек по названию.
        std::thread::spawn(|| {
            let _ = vgd::http::get("https://api.deezer.com/infos")
                .timeout(20)
                .send();
        });
        // Spotify обновился и кнопки «скачать» пропали — вернуть (только пока Spotify закрыт).
        if s.spotify_app {
            let tx = tx.clone();
            std::thread::spawn(move || {
                let ltx = tx.clone();
                if let Some(Err(e)) = vgd::spotify_app::repair(&|m| {
                    let _ = ltx.send(Event::Log(m));
                }) {
                    let _ = tx.send(Event::Log(tr_format!("Ошибка: Spotify: {e}", "error: spotify: {e}")));
                }
            });
        }
        let tray = make_tray(&cc.egui_ctx);
        // Без значка в трее спрятанное окно было бы не открыть — тогда показываем.
        let start_hidden = background && tray.0.is_some();

        // «--page=settings» / «--page=log» — открыть сразу нужную страницу.
        // «--page=extension» — из установщика: настройки с выбором браузера для расширения.
        let page_arg = std::env::args().find_map(|a| a.strip_prefix("--page=").map(String::from));
        let ext_wizard = page_arg.as_deref() == Some("extension");
        let page = match page_arg.as_deref() {
            Some("settings") | Some("extension") => Page::Settings,
            Some("log") => Page::Log,
            Some("subs") => Page::Subs,
            _ => Page::Download,
        };
        // Черновик музыкальных карточек — из настроек, с поправкой на выбранный пресет.
        let mut music_draft = MusicDraft::from_settings(&s);
        music_draft.clamp_to_preset(s.effective_music_preset());
        Self {
            page,
            q: {
                let (tx, ctx) = (tx.clone(), cc.egui_ctx.clone());
                Queue::new(
                    s.clone(),
                    Arc::new(move |e| {
                        let _ = tx.send(Event::Queue(e));
                        ctx.request_repaint();
                    }),
                )
            },
            s,
            // «--field=daft punk» — открыть с этим текстом в поле (для снимков окна)
            urls: std::env::args()
                .find_map(|a| a.strip_prefix("--field=").map(String::from))
                .unwrap_or_default(),
            tx,
            rx,
            edit_job: None,
            preset_new: String::new(),
            ya_code: None,
            cat: CatState::default(),
            disco: None,
            disco_seq: 0,
            start_disco: std::env::args()
                .find_map(|a| a.strip_prefix("--disco=").and_then(|x| x.parse().ok())),
            covers: std::collections::HashMap::new(),
            acc_wait: None,
            log: Vec::new(),
            log_find: String::new(),
            log_find_focus: false,
            log_cache_text: String::new(),
            log_cache_key: None,
            log_cache_job: Arc::new(egui::text::LayoutJob::default()),
            log_stick: true,
            status: String::new(),
            sort_plan: None,
            sort_root: PathBuf::new(),
            confirm_exit: false,
            exiting: false,
            side_task: false,
            retag_in_flight: false,
            ytdlp: "…".into(),
            logo,
            ctx: cc.egui_ctx.clone(),
            next_opts: JobOpts::default(),
            show_opts: opts_open,
            guide_open: false,
            guide_banner_hidden: false,
            music_draft,
            // «--search=куки» вместе с «--page=settings» — открыть настройки с этим поиском
            set_search: std::env::args()
                .find_map(|a| a.strip_prefix("--search=").map(String::from))
                .unwrap_or_default(),
            settings_ui: settings_ui::SettingsUi::new(ext_wizard),
            clip_last: String::new(),
            clip_offer: None,
            clip_at: 0.0,
            sub_new: String::new(),
            subs_started: false,
            _tray: tray.0,
            tray_rx: tray.1,
            menu_rx: tray.2,
            tray_open: tray.3,
            tray_quit: tray.4,
            hidden: start_hidden,
            pending_zoom: None,
            ext_steps: None,
            ext_wizard,
            topics_edit: None,
            show_folders: false,
            theme,
            themes: appearance::ThemeUi::for_source(loaded.source),
            tickets: Vec::new(),
            autostart: vgd::appinfo::autostart(),
            offscreen: background,
            hide_frames: 0,
            upd: Default::default(),
        }
    }

    /// Идёт загрузка (в любой из двух нитей).
    fn busy(&self) -> bool {
        self.q.busy()
    }

    fn add_log(&mut self, msg: String) {
        if msg.starts_with("[download]") {
            return;
        }
        self.log.push(msg);
        if self.log.len() > 3000 {
            let extra = self.log.len() - 3000;
            self.log.drain(..extra);
        }
    }

    fn save_settings(&mut self) {
        self.s.out_dir = self.s.out_dir.trim().to_string();
        if self.s.out_dir.is_empty() {
            self.s.out_dir = vgd::settings::default_out();
        }
        if let Err(e) = self.s.save() {
            self.add_log(tr_format!("ошибка сохранения настроек: {e}", "could not save settings: {e}"));
            return;
        }
        self.q.set_settings(self.s.clone());
    }

    fn paste(&mut self) {
        if let Some(text) = arboard::Clipboard::new()
            .ok()
            .and_then(|mut c| c.get_text().ok())
        {
            let text = text.trim();
            if !text.is_empty() {
                if !self.urls.trim().is_empty() && !self.urls.ends_with('\n') {
                    self.urls.push('\n');
                }
                self.urls.push_str(text);
            }
        }
    }

    /// Мягкое авто-переключение режима: музыкальная ссылка или текстовый запрос «артист — название»
    /// включают «музыка». Обратно не переключаем: youtube-ссылка в режиме «музыка» качается
    /// музыкальным каскадом, а не видеофайлом.
    fn auto_music_mode(&mut self) {
        if self.s.main_mode != MainMode::Video || self.urls.trim().is_empty() {
            return;
        }
        let music = self.urls.lines().any(|l| {
            let t = l.trim();
            let u = t.to_ascii_lowercase();
            // чистые музыкальные ссылки (spotify, яндекс музыка, deezer, bandcamp, звук, soundcloud, …);
            // youtube-видео музыкальной ссылкой не считаем — за ним качается видеофайл
            if u.starts_with("http") || u.starts_with("vgdlist:") {
                return vgd::music::is_music_url(t) && !u.contains("youtube.com/");
            }
            // текстовый запрос — обычный текст со словами, не ссылка и не обрывок адреса
            vgd::music::is_search(t) && t.contains(' ')
        });
        if music {
            self.s.main_mode = MainMode::Music;
            self.save_settings();
        }
    }

    /// Параметры следующей загрузки. В режиме музыки — выбранный пресет и черновик карточек
    /// (пер-загрузка, `Some(..)` в `JobOpts`); в режиме видео — как раньше.
    /// Глобальные настройки карточки не меняют.
    fn job_opts_for_mode(&self) -> JobOpts {
        let mut o = self.next_opts.clone();
        if self.s.main_mode == MainMode::Music {
            let preset = self.s.effective_music_preset();
            o.music_preset = Some(preset);
            o.music_file_format = Some(self.music_draft.file_format);
            // «средний» сам знает, что делать без FLAC (строка неактивна) — не переопределяем.
            // В hi-res по умолчанию «пропускать», но пользователь может разрешить лучший lossy
            // для этой загрузки — поэтому передаём выбор черновика.
            o.no_flac_action = match preset {
                MusicPreset::Medium => None,
                _ => Some(self.music_draft.no_flac_action),
            };
            o.verify_audio = Some(self.music_draft.verify_audio);
            o.allow_variants = Some(self.music_draft.allow_variants);
            o.prefer_uncensored = Some(self.music_draft.prefer_uncensored);
            o.music_folder_layout = Some(self.music_draft.folder_layout);
            o.lyrics_lrc = Some(self.music_draft.lyrics_lrc);
            o.music_out_dir = Some(self.music_draft.out_dir.clone());
        }
        o
    }

    fn add_and_start(&mut self, ctx: &egui::Context) {
        let mut lines: Vec<String> = self
            .urls
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(String::from)
            .collect();
        if lines.is_empty() {
            self.paste();
            lines = self
                .urls
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(String::from)
                .collect();
        }
        if lines.is_empty() {
            return;
        }
        // Одна ссылка на исполнителя (Deezer, Spotify, Apple Music) — окно дискографии: что именно качать.
        if let [one] = lines.as_slice() {
            let u = one.to_lowercase();
            if u.contains("/artist/")
                && !u.contains('#')
                && (u.contains("deezer.com/")
                    || u.contains("open.spotify.com/")
                    || u.contains("music.apple.com/"))
            {
                let link = one.clone();
                self.urls.clear();
                self.open_disco(
                    ctx,
                    tr("исполнитель", "artist").into(),
                    String::new(),
                    move || {
                        vgd::music::artist_link(&link)
                            .unwrap_or_else(|| Err(tr("не понял ссылку на исполнителя", "couldn't read the artist link").into()))
                    },
                );
                return;
            }
        }
        self.save_settings();
        let opts = self.job_opts_for_mode();
        for url in lines {
            self.enqueue(url, opts.clone(), None);
        }
        self.urls.clear();
        self.page = Page::Download;
        self.start_worker(ctx);
    }

    /// Обложка по адресу (грузится в фоне; пока нет — None).
    fn cover(&mut self, ctx: &egui::Context, url: &str) -> Option<egui::TextureHandle> {
        if url.is_empty() {
            return None;
        }
        if let Some(t) = self.covers.get(url) {
            return t.clone();
        }
        self.covers.insert(url.to_string(), None);
        let (tx, ctx, url) = (self.tx.clone(), ctx.clone(), url.to_string());
        std::thread::spawn(move || {
            let img = vgd::http::get(&url)
                .timeout(20)
                .retries(1)
                .send()
                .ok()
                .and_then(|r| image::load_from_memory(&r.body).ok())
                .map(|i| {
                    let i = i.thumbnail(112, 112).to_rgba8();
                    egui::ColorImage::from_rgba_unmultiplied(
                        [i.width() as usize, i.height() as usize],
                        i.as_raw(),
                    )
                });
            let _ = tx.send(Event::Cover(url, img));
            ctx.request_repaint();
        });
        None
    }

    /// Открыть окно дискографии; `find` (в фоне) находит исполнителя в каталоге.
    fn open_disco(
        &mut self,
        ctx: &egui::Context,
        name: String,
        picture: String,
        find: impl FnOnce() -> Result<i64, String> + Send + 'static,
    ) {
        self.disco_seq += 1;
        let token = self.disco_seq;
        self.disco = Some(Disco::new(token, name, picture));
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let r = find().and_then(vgd::catalog::artist);
            let _ = tx.send(Event::Artist(token, r));
            ctx.request_repaint();
        });
    }

    /// Скачать выбранное в выборе по названию / окне дискографии.
    fn enqueue_now(&mut self, ctx: &egui::Context, url: String) {
        self.save_settings();
        let opts = self.job_opts_for_mode();
        self.enqueue(url, opts, None);
        self.page = Page::Download;
        self.start_worker(ctx);
    }

    /// Выбор по названию: исполнители, альбомы и треки из каталога под полем ссылок.
    fn ui_catalog(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let line = self.urls.trim().to_string();
        let one = !line.is_empty()
            && !line.contains('\n')
            && line.chars().count() >= 3
            && vgd::music::is_search(&line);
        if !one || self.cat.closed == line {
            return;
        }
        let now = ctx.input(|i| i.time);
        if self.cat.typed != line {
            self.cat.typed = line.clone();
            self.cat.typed_at = now;
            self.cat.more = false;
        }
        // Спрашиваем каталог, когда текст не меняется полсекунды.
        if self.cat.asked != line {
            if now - self.cat.typed_at >= 0.45 {
                self.cat.asked = line.clone();
                self.cat.loading = true;
                let (tx, ctx2, q) = (self.tx.clone(), ctx.clone(), line.clone());
                std::thread::spawn(move || {
                    let r = vgd::catalog::search(&q);
                    let _ = tx.send(Event::Catalog(q, r));
                    ctx2.request_repaint();
                });
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(150));
            }
        }
        let fresh = self.cat.shown == line;
        if !fresh && !self.cat.loading {
            return;
        }
        let res = if fresh { self.cat.res.clone() } else { None };
        enum Act {
            Url(String),
            Artist(i64, String, String),
        }
        let mut act = None;
        let mut close = false;
        let mut more = self.cat.more;
        card(ui, |ui| {
            ui.horizontal(|ui| {
                if res.is_none() {
                    ui.spinner();
                }
                ui.label(
                    RichText::new(if res.is_none() {
                        tr("ищу в каталоге…", "searching catalog…")
                    } else {
                        tr("что скачать?", "what do you want to download?")
                    })
                    .size(12.0)
                    .color(pal().muted),
                );
                ui.label(
                    RichText::new(tr("ctrl+enter — сразу лучший трек", "ctrl+enter — download the best match"))
                        .size(11.0)
                        .color(pal().faint),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon_button(ui, I_CLOSE, tr("скрыть список", "hide list")).clicked() {
                        close = true;
                    }
                });
            });
            let Some(res) = res else { return };
            let c = match res {
                Err(e) => {
                    hint(
                        ui,
                        &tr_format!("каталог не ответил: {e}. ctrl+enter всё равно найдёт трек.", "catalog didn't respond: {e}. ctrl+enter can still find the track."),
                    );
                    return;
                }
                Ok(c) if c.is_empty() => {
                    hint(ui, tr("в каталоге ничего не нашлось — ctrl+enter поищет трек по названию на youtube music и других.", "no catalog matches — ctrl+enter will search by track name on youtube music and other sources."));
                    return;
                }
                Ok(c) => c,
            };
            let (na, nb, nt) = if more {
                (c.artists.len(), c.albums.len(), c.tracks.len())
            } else {
                (1, 3, 4)
            };
            let sections: [(&str, &[vgd::catalog::Hit], usize); 3] = [
                (tr("исполнители", "artists"), &c.artists, na),
                (tr("альбомы", "albums"), &c.albums, nb),
                (tr("треки", "tracks"), &c.tracks, nt),
            ];
            for (title, hits, n) in sections {
                if hits.is_empty() {
                    continue;
                }
                ui.add_space(4.0);
                ui.label(RichText::new(title).size(11.0).color(pal().faint));
                for (k, h) in hits.iter().take(n).enumerate() {
                    let tex = self.cover(ctx, &h.cover);
                    let r = ui
                        .scope(|ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                cover_img(ui, tex.as_ref(), 34.0, h.kind == "artist");
                                ui.vertical(|ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&h.title).size(13.0).color(pal().text),
                                        )
                                        .truncate(),
                                    );
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&h.sub).size(11.0).color(pal().muted),
                                        )
                                        .truncate(),
                                    );
                                });
                            });
                        })
                        .response;
                    let r = ui
                        .interact(
                            r.rect,
                            egui::Id::unique(("cat-hit", title, k)),
                            Sense::click(),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    let tip = if h.kind == "artist" {
                        tr("дискография — выбрать, что скачать", "discography — browse releases, then pick what to download")
                    } else {
                        tr("скачать", "download")
                    };
                    let r = r.on_hover_text(tip);
                    if r.hovered() {
                        ui.painter().rect_filled(
                            r.rect.expand(2.0),
                            rad(6),
                            pal().text.gamma_multiply(0.05),
                        );
                        let t = if h.kind == "artist" {
                            tr("дискография ›", "discography ›")
                        } else {
                            tr("↓ скачать", "↓ download")
                        };
                        ui.painter().text(
                            r.rect.right_center() - Vec2::new(8.0, 0.0),
                            Align2::RIGHT_CENTER,
                            t,
                            FontId::monospace(11.5),
                            pal().text,
                        );
                    }
                    if r.clicked() {
                        act = Some(if h.kind == "artist" {
                            Act::Artist(h.id, h.title.clone(), h.cover.clone())
                        } else {
                            Act::Url(h.url.clone())
                        });
                    }
                }
            }
            let hidden = c.artists.len().saturating_sub(1)
                + c.albums.len().saturating_sub(3)
                + c.tracks.len().saturating_sub(4);
            if !more && hidden > 0 {
                ui.add_space(4.0);
                if small_pill(ui, &tr_format!("ещё {hidden}", "{hidden} more")).clicked() {
                    more = true;
                }
            }
        });
        ui.add_space(8.0);
        self.cat.more = more;
        if close {
            self.cat.closed = line.clone();
        }
        match act {
            Some(Act::Url(u)) => {
                self.urls.clear();
                self.enqueue_now(ctx, u);
            }
            Some(Act::Artist(id, name, pic)) => self.open_disco(ctx, name, pic, move || Ok(id)),
            None => {}
        }
    }

    /// Окно дискографии: какие релизы исполнителя качать.
    fn ui_disco(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.disco.take() else {
            return;
        };
        let mut close = false;
        let mut go: Option<String> = None;
        let mut subscribe = false;
        let pic = self.cover(ctx, &d.picture);
        let covers: Vec<Option<egui::TextureHandle>> = match &d.artist {
            Some(Ok(a)) => a
                .releases
                .iter()
                .map(|r| self.cover(ctx, &r.cover))
                .collect(),
            _ => Vec::new(),
        };
        let subscribed = match &d.artist {
            Some(Ok(a)) => self
                .s
                .subscriptions
                .iter()
                .any(|s| s.url == format!("https://www.deezer.com/artist/{}", a.id)),
            _ => false,
        };
        let screen = ctx.content_rect();
        let w = (screen.width() - 60.0).clamp(300.0, 620.0);
        let resp = egui::Modal::new(egui::Id::unique("disco")).show(ctx, |ui| {
            ui.set_width(w);
            ui.horizontal(|ui| {
                cover_img(ui, pic.as_ref(), 44.0, true);
                ui.vertical(|ui| {
                    ui.label(heading(&d.name.to_lowercase(), 16.0));
                    ui.label(
                        RichText::new(tr("дискография · папки «год - альбом»", "discography · «year - album» folders"))
                            .size(11.5)
                            .color(pal().muted),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                    if icon_button(ui, I_CLOSE, tr("закрыть", "close")).clicked() {
                        close = true;
                    }
                });
            });
            ui.add_space(8.0);
            let a = match &d.artist {
                None => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(
                            RichText::new(tr("загружаю релизы…", "loading releases…"))
                                .size(12.5)
                                .color(pal().muted),
                        );
                    });
                    return;
                }
                Some(Err(e)) => {
                    hint(ui, &tr_format!("не вышло: {e}", "couldn't load releases: {e}"));
                    return;
                }
                Some(Ok(a)) => a.clone(),
            };
            // Фильтры: типы релизов, концертные, без повторов.
            let mut changed = false;
            ui.horizontal_wrapped(|ui| {
                for (i, (k, label)) in disco_kinds().iter().enumerate() {
                    let n = a.releases.iter().filter(|r| r.kind == *k).count();
                    if n == 0 {
                        continue;
                    }
                    if chip(ui, &format!("{label} {n}"), d.kinds[i]).clicked() {
                        d.kinds[i] = !d.kinds[i];
                        changed = true;
                    }
                }
                let nl = a.releases.iter().filter(|r| r.live).count();
                if nl > 0
                    && chip(ui, &tr_format!("концертные {}", "live {}", nl), d.live).clicked()
                {
                    d.live = !d.live;
                    changed = true;
                }
                if chip(ui, tr("без повторов", "hide duplicates"), d.nodup)
                    .on_hover_text(tr("deluxe, remaster, anniversary, clean — одна версия", "deluxe, remaster, anniversary, clean — one version"))
                    .clicked()
                {
                    d.nodup = !d.nodup;
                    changed = true;
                }
            });
            if changed {
                d.apply();
            }
            ui.add_space(6.0);
            let list_h = (screen.height() - 300.0).clamp(160.0, 420.0);
            egui::ScrollArea::vertical()
                .max_height(list_h)
                .auto_shrink([false, true])
                .show_auto(ui, |ui| {
                    for (i, r) in a.releases.iter().enumerate() {
                        ui.horizontal(|ui| {
                            if let Some(p) = d.picked.get_mut(i) {
                                ui.checkbox(p, "");
                            }
                            cover_img(ui, covers.get(i).and_then(|c| c.as_ref()), 28.0, false);
                            let kind = disco_kinds()
                                .iter()
                                .find(|(k, _)| *k == r.kind)
                                .map(|(_, l)| *l)
                                .unwrap_or("");
                            let mut marks =
                                vec![kind.trim_end_matches('ы').trim_end_matches('и').to_string()];
                            if r.live {
                                marks.push(tr("концертный", "live").into());
                            }
                            if r.dup {
                                marks.push(tr("другая версия", "alt version").into());
                            }
                            ui.label(RichText::new(&r.year).size(12.0).color(pal().faint));
                            // Название обрезается «…» до пометок справа, а не наезжает на них.
                            let marks = marks.join(" · ");
                            let mw = text_size(ui, &marks, &FontId::monospace(11.0)).x + 12.0;
                            ui.scope(|ui| {
                                ui.set_max_width((ui.available_width() - mw).max(60.0));
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&r.title).size(12.5).color(pal().text),
                                    )
                                    .truncate(),
                                );
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(RichText::new(&marks).size(11.0).color(pal().faint));
                            });
                        });
                    }
                });
            ui.add_space(8.0);
            let n = d.picked.iter().filter(|p| **p).count();
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(tr_format!(
                        "выбрано: {} из {}",
                        "selected: {} of {}",
                        n,
                        a.releases.len()
                    ))
                        .size(12.0)
                        .color(pal().muted),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if pill(ui, Some(I_DOWNLOAD), tr("скачать", "download"), true, n > 0).clicked() && n > 0
                    {
                        let ids: Vec<i64> = a
                            .releases
                            .iter()
                            .zip(&d.picked)
                            .filter(|(_, p)| **p)
                            .map(|(r, _)| r.id)
                            .collect();
                        go = Some(vgd::catalog::pick_url(a.id, &ids));
                    }
                    if small_pill(ui, tr("популярное", "top tracks"))
                        .on_hover_text(tr("50 самых популярных треков одной папкой", "50 most popular tracks in one folder"))
                        .clicked()
                    {
                        go = Some(vgd::catalog::top_url(a.id));
                    }
                    if !subscribed
                        && small_pill(ui, tr("подписаться", "subscribe"))
                            .on_hover_text(
                                tr("новые релизы исполнителя будут качаться сами (вкладка «подписки»)", "new releases by this artist will download automatically («subscriptions» tab)"),
                            )
                            .clicked()
                    {
                        subscribe = true;
                    }
                });
            });
        });
        if resp.should_close() {
            close = true;
        }
        if subscribe {
            if let Some(Ok(a)) = &d.artist {
                let url = format!("https://www.deezer.com/artist/{}", a.id);
                self.s.subscriptions.push(Subscription {
                    url,
                    name: a.name.clone(),
                    audio_only: true,
                    ..Default::default()
                });
                let i = self.s.subscriptions.len() - 1;
                self.save_settings();
                self.check_subs(Some(i));
                self.status = tr_format!(
                    "подписка на «{}»: новые релизы будут качаться сами",
                    "subscribed to «{}»: new releases will download automatically",
                    a.name.to_lowercase()
                );
            }
        }
        if let Some(u) = go {
            self.urls.clear();
            self.enqueue_now(ctx, u);
            close = true;
        }
        if !close {
            self.disco = Some(d);
        }
    }

    /// Поставить ссылку в очередь.
    fn enqueue(&mut self, url: String, opts: JobOpts, sub_url: Option<String>) -> u64 {
        let title = match &sub_url {
            Some(_) => self
                .s
                .subscriptions
                .iter()
                .find(|s| s.url == url)
                .map(|s| s.name.clone())
                .filter(|n| !n.is_empty()),
            None => None,
        };
        let id = self.q.add(url, opts, sub_url, title);
        self.after_sync();
        id
    }

    /// Очередь для рабочих нитей — ссылки «в очереди» в порядке карточек.
    fn sync_queue(&mut self) {
        self.q.sync();
        self.after_sync();
    }

    fn after_sync(&mut self) {
        // Статус мог быть выставлен до смены языка — принимаем обе формы.
        if self.status == "все загрузки завершены" || self.status == "all downloads complete" {
            self.status.clear();
        }
    }

    /// Проверить подписки: новые видео/треки; при первой проверке — только запомнить, что уже есть.
    fn check_subs(&mut self, only: Option<usize>) {
        let subs = self.s.subscriptions.clone();
        for (i, sub) in subs.iter().enumerate() {
            if only.is_some_and(|o| o != i) {
                continue;
            }
            // Уже в очереди — не дублируем.
            if self.q.jobs.iter().any(|j| {
                j.sub_url.as_deref() == Some(&sub.url)
                    && matches!(j.state, State::Queued | State::Running | State::Paused)
            }) {
                continue;
            }
            let opts = JobOpts {
                audio_only: sub.audio_only,
                max_age_days: sub.max_age_days,
                seed_only: !sub.seeded,
                ..Default::default()
            };
            self.enqueue(sub.url.clone(), opts, Some(sub.url.clone()));
        }
        let ctx = self.ctx.clone();
        self.start_worker(&ctx);
    }

    fn start_worker(&mut self, _ctx: &egui::Context) {
        self.q.start();
    }

    fn apply(&mut self, a: Action) {
        match a {
            Action::Cancel(id) => {
                if self.q.cancel(id) {
                    self.status = tr("отменяю загрузку…", "canceling download…").into();
                }
                self.after_sync();
            }
            // Пауза: ссылка остаётся на своём месте, «продолжить» докачает с того же места.
            Action::Pause(id) => {
                self.q.pause(id);
                self.after_sync();
            }
            Action::Resume(id) => {
                self.q.resume(id);
                self.after_sync();
            }
            Action::Move(id, dir) => {
                self.q.move_job(id, dir);
                self.after_sync();
            }
            Action::EditOpts(id) => {
                self.edit_job = if self.edit_job == Some(id) {
                    None
                } else {
                    Some(id)
                };
            }
            Action::Remove(id) => self.q.remove(id),
            // Повторить отменённую или упавшую загрузку: скачанное раньше пропустится по архиву.
            Action::Retry(id) => {
                self.q.retry(id);
                self.after_sync();
            }
            Action::Reveal(files) => self.go_to_files(&files, false),
            Action::Open(files) => self.go_to_files(&files, true),
        }
    }

    /// Показать (`open == false`) или открыть скачанное; файла нет — его папка, нет и папки — в журнал.
    fn go_to_files(&mut self, files: &[String], open: bool) {
        match vgd::opener::target(files) {
            vgd::opener::Target::File(f) if open => open_path(&f),
            vgd::opener::Target::File(f) => reveal(&f),
            vgd::opener::Target::Folder(d) => open_path(&d),
            vgd::opener::Target::Missing(m) => {
                self.add_log(tr_format!("Ошибка: {m}", "error: {m}"));
                self.status = m;
            }
        }
    }

    fn clear_done(&mut self) {
        self.q.clear_done();
    }

    fn update_ytdlp(&mut self, ctx: &egui::Context) {
        if self.busy() || self.side_task {
            info(tr("Обновление", "update"), tr("Дождитесь окончания загрузок.", "wait for downloads to finish."));
            return;
        }
        self.side_task = true;
        self.status = tr("обновляю yt-dlp…", "updating yt-dlp…").into();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let log_tx = tx.clone();
            let r = update_ytdlp(&|m| {
                let _ = log_tx.send(Event::Log(m));
            });
            let _ = tx.send(match r {
                Ok(v) => Event::YtdlpVersion(v),
                Err(e) => Event::Status(tr_format!("не удалось обновить yt-dlp: {e}", "couldn't update yt-dlp: {e}")),
            });
            ctx.request_repaint();
        });
    }

    /// Сменить папку загрузок (старая и новая остаются в списке недавних).
    fn set_out_dir(&mut self, dir: String) {
        let old = self.s.out_dir.clone();
        self.s.remember_dir(&old);
        self.s.out_dir = dir.clone();
        self.s.remember_dir(&dir);
        self.save_settings();
    }

    fn pick_out_dir(&mut self) {
        let start = if Path::new(&self.s.out_dir).is_dir() {
            PathBuf::from(&self.s.out_dir)
        } else {
            PathBuf::from(vgd::settings::default_out())
        };
        if let Some(d) = rfd::FileDialog::new().set_directory(start).pick_folder() {
            self.set_out_dir(d.display().to_string());
        }
    }

    /// Выбрать папку музыки для следующих ссылок (черновик карточки; общие настройки не меняются).
    /// `None` — пользователь отменил диалог.
    fn pick_music_dir(&self) -> Option<String> {
        let root = self.music_draft.music_root(&self.s);
        let start = if root.is_dir() {
            root
        } else {
            PathBuf::from(vgd::settings::default_out())
        };
        rfd::FileDialog::new()
            .set_directory(start)
            .pick_folder()
            .map(|d| d.display().to_string())
    }

    /// Picker and retagging both stay off the egui thread.
    fn retag_music(&mut self, ctx: &egui::Context) {
        if self.retag_in_flight || self.side_task || self.busy() {
            return;
        }
        self.retag_in_flight = true;
        let music_root = vgd::music::music_root(&self.s);
        let out_dir = PathBuf::from(&self.s.out_dir);
        let default_out = PathBuf::from(vgd::settings::default_out());
        let start_candidates = [
            music_root,
            out_dir,
            default_out,
        ];
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let mut dialog = rfd::FileDialog::new();
            if let Some(start) = start_candidates.into_iter().find(|path| path.is_dir()) {
                dialog = dialog.set_directory(start);
            }
            if let Some(root) = dialog.pick_folder() {
                let log_tx = tx.clone();
                let log_ctx = ctx.clone();
                vgd::media::retag_batch(&root, false, false, |line| {
                    let _ = log_tx.send(Event::Log(line));
                    log_ctx.request_repaint();
                });
            }
            let _ = tx.send(Event::RetagDone);
            ctx.request_repaint();
        });
    }

    fn open_topics(&mut self) {
        self.topics_edit = Some(
            load_topics()
                .into_iter()
                .map(|(n, w)| (n.clone(), n, w.join(", ")))
                .collect(),
        );
    }

    /// Сохранить категории из редактора; переименованные — переименовать и их папки в папке загрузок.
    fn save_topics_edit(&mut self, rows: Vec<(String, String, String)>) {
        let mut topics: Topics = Vec::new();
        for (orig, name, words) in &rows {
            let name = vgd::sort::safe_name(name.trim(), 80);
            if name.is_empty() || topics.iter().any(|(n, _)| n.eq_ignore_ascii_case(&name)) {
                continue;
            }
            let words: Vec<String> = words
                .split([',', '\n'])
                .map(|w| w.trim().to_lowercase())
                .filter(|w| !w.is_empty())
                .collect();
            if !orig.is_empty() && *orig != name {
                let (from, to) = (
                    Path::new(&self.s.out_dir).join(orig),
                    Path::new(&self.s.out_dir).join(&name),
                );
                if from.is_dir() && !to.exists() {
                    match std::fs::rename(&from, &to) {
                        Ok(_) => self.add_log(tr_format!("Папка «{orig}» переименована в «{name}».", "folder «{orig}» renamed to «{name}».")),
                        Err(e) => {
                            self.add_log(tr_format!("Не удалось переименовать папку «{orig}»: {e}", "couldn't rename folder «{orig}»: {e}"))
                        }
                    }
                }
            }
            topics.push((name, words));
        }
        self.status = match save_topics(&topics) {
            Ok(_) => tr_format!("категории сохранены: {}", "categories saved: {}", topics.len()),
            Err(e) => e,
        };
    }

    fn sort_existing(&mut self, ctx: &egui::Context) {
        if self.busy() || self.side_task {
            info(tr("Разложить", "organize"), tr("Дождитесь окончания загрузок.", "wait for downloads to finish."));
            return;
        }
        self.save_settings();
        let root = PathBuf::from(&self.s.out_dir);
        if !root.is_dir() {
            return;
        }
        self.side_task = true;
        self.sort_root = root.clone();
        self.status = tr("ищу скачанные видео и узнаю их каналы…", "scanning downloaded videos and looking up their channels…").into();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let log_tx = tx.clone();
            let r = plan_existing(
                &root,
                &|m| {
                    let _ = log_tx.send(Event::Log(m));
                },
                None,
            );
            let _ = tx.send(match r {
                Ok(plan) => Event::SortPlan(plan),
                Err(e) => Event::Status(tr_format!("не удалось: {e}", "failed: {e}")),
            });
            ctx.request_repaint();
        });
    }

    fn handle_events(&mut self, ctx: &egui::Context) {
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                Event::Queue(ev) => match self.q.handle(ev) {
                    Outcome::Log(m) => self.add_log(m),
                    Outcome::Finished(id) => self.on_finished(id),
                    Outcome::Idle => {
                        let active = self.q.active();
                        if !active
                            && !self.q.jobs.iter().any(|j| j.state == State::Error)
                            && !self.q.jobs.is_empty()
                        {
                            self.status = tr("все загрузки завершены", "all downloads complete").into();
                        }
                        if !active && self.status.starts_with("отменяю") {
                            self.status.clear();
                        }
                    }
                    Outcome::Progress(_) => {}
                },
                Event::Log(m) => self.add_log(m),
                Event::RetagDone => {
                    self.retag_in_flight = false;
                }
                Event::Update(e) => self.on_update_event(e),
                Event::Catalog(q, r) => {
                    if q == self.cat.asked {
                        self.cat.res = Some(r);
                        self.cat.shown = q;
                        self.cat.loading = false;
                    }
                }
                Event::Artist(token, r) => {
                    if let Some(d) = self.disco.as_mut().filter(|d| d.token == token) {
                        if let Ok(a) = &r {
                            d.name = a.name.clone();
                            if !a.picture.is_empty() {
                                d.picture = a.picture.clone();
                            }
                        }
                        d.artist = Some(r);
                        d.apply();
                    }
                }
                Event::Cover(url, img) => {
                    let tex =
                        img.map(|ci| ctx.load_texture(&url, ci, egui::TextureOptions::LINEAR));
                    self.covers.insert(url, tex);
                }
                Event::YandexCode(c) => {
                    if c.is_none() {
                        self.side_task = false;
                    }
                    self.ya_code = c;
                }
                Event::SpotifyDone(r) => {
                    self.side_task = false;
                    match r {
                        Ok(()) => {
                            self.s.spotify_app = true;
                            self.save_settings();
                            if let Ok(exe) = std::env::current_exe() {
                                vgd::spotify_app::set_autorepair(true, &exe);
                            }
                            self.status = tr("кнопки «скачать» в spotify готовы", "spotify «download» buttons are ready").into();
                        }
                        Err(e) => {
                            self.add_log(tr_format!("Ошибка: Spotify: {e}", "error: spotify: {e}"));
                            self.status = format!("spotify: {e}");
                        }
                    }
                }
                Event::Status(s) => {
                    self.side_task = false;
                    self.status = s;
                }
                Event::YtdlpVersion(v) => {
                    if self.side_task {
                        self.status = format!("yt-dlp: {v}");
                    }
                    self.side_task = false;
                    self.ytdlp = v;
                }
                Event::External(ipc::Incoming::Show) => self.show_window(ctx),
                Event::External(ipc::Incoming::Mcp(request)) => {
                    if request.apply(&mut self.q) {
                        self.after_sync();
                    }
                }
                // Ссылки из браузера / Spotify: сразу в очередь, окно не показываем (спрятано — остаётся
                // в трее, открыто — карточка просто появляется в списке). Об окончании скажет уведомление.
                Event::External(ipc::Incoming::Add { urls, ticket }) => {
                    if !urls.is_empty() {
                        let n = urls.len();
                        let opts = self.next_opts.clone();
                        let ids: Vec<u64> = urls
                            .into_iter()
                            .map(|url| self.enqueue(url, opts.clone(), None))
                            .collect();
                        if let Some(t) = ticket {
                            self.tickets.push((t, ids));
                        }
                        self.start_worker(ctx);
                        self.add_log(tr_format!("Из браузера: ссылок {n}", "from browser: {n} links"));
                    }
                }
                Event::SortPlan(plan) => {
                    self.side_task = false;
                    if plan.is_empty() {
                        self.status = tr("раскладывать нечего", "nothing to organize").into();
                        info(
                            tr("Разложить", "organize"),
                            tr("В корне папки нет неразложенных видео, скачанных программой.", "no unsorted videos from this app in the top-level downloads folder."),
                        );
                    } else {
                        self.status = tr_format!(
                            "найдено файлов для раскладки: {}",
                            "files to organize: {}",
                            plan.len()
                        );
                        self.sort_plan = Some(plan);
                    }
                }
            }
        }
        self.update_tickets();
    }

    /// Загрузка закончилась: подписка запоминает проверку, уведомление Windows.
    fn on_finished(&mut self, id: u64) {
        let job = self.q.job(id).map(|j| {
            (
                j.files.clone(),
                j.title.clone(),
                j.sub_url.clone(),
                j.state,
                j.error.clone(),
            )
        });
        let Some((files, title, sub_url, st, err)) = job else {
            return;
        };
        // Подписка проверена: запоминаем, что «старое» уже учтено, и время проверки.
        if let (Some(url), State::Done) = (sub_url, st) {
            if let Some(sub) = self.s.subscriptions.iter_mut().find(|s| s.url == url) {
                sub.seeded = true;
                sub.last_check = now_secs();
                if sub.name.is_empty() && !title.starts_with("http") {
                    sub.name = title.clone();
                }
            }
            self.save_settings();
        }
        // Уведомление Windows: щелчок открывает папку с файлом.
        if self.s.notify_done && st == State::Done && !files.is_empty() {
            let dir = Path::new(&files[0])
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| PathBuf::from(&self.s.out_dir));
            vgd::appinfo::toast(
                tr("Скачано", "downloaded"),
                &tr_format!("{} · файлов: {}", "{} · files: {}", title, files.len()),
                &dir,
            );
        }
        // Окно спрятано — без уведомления об ошибке никто бы не узнал, что не скачалось.
        if self.s.notify_done && st == State::Error && self.hidden {
            vgd::appinfo::toast(
                if self.q.job(id).and_then(|j| j.batch.totals()).is_some_and(|t| t.partial()) {
                    tr("завершено частично", "partially completed")
                } else { tr("Не скачалось", "download failed") },
                &format!("{title} · {err}"),
                Path::new(&self.s.out_dir),
            );
        }
    }

    /// Состояние заявок из браузера/Spotify для `GET /status`: пока что-то ждёт или качается — `queued`/`running`,
    /// потом `done` (что-то скачалось) или `error`. Законченные заявки больше не пересчитываем.
    fn update_tickets(&mut self) {
        if self.tickets.is_empty() {
            return;
        }
        let q = &self.q;
        self.tickets.retain(|(t, ids)| ipc::update_queue_ticket(*t, q, ids));
    }

    // ---------- боковая панель ----------

    /// Пункты навигации: страница, значок, подпись, число в кружке.
    fn nav_pages(&self) -> [(Page, char, &'static str, Option<usize>); 4] {
        let running = self
            .q
            .jobs
            .iter()
            .filter(|j| matches!(j.state, State::Queued | State::Running))
            .count();
        let badge = (running > 0).then_some(running);
        [
            (Page::Download, I_DOWNLOAD, tr("скачать", "download"), badge),
            (Page::Settings, I_SETTINGS, tr("настройки", "settings"), None),
            // «subs» вместо «subscriptions»: длинное слово упирается в края узкой боковой панели.
            (Page::Subs, I_SUBS, tr("подписки", "subs"), None),
            (Page::Log, I_LOG, tr("журнал", "log"), None),
        ]
    }

    /// Значок программы и (в теме с header = "name") её название.
    fn nav_header(&self, ui: &mut egui::Ui, size: f32, two_lines: bool) {
        let lay = pal().lay;
        if lay.header == 2 {
            return;
        }
        if !ui_kit::paint_theme_logo(ui, size) {
            if let Some(logo) = &self.logo {
                ui.add(egui::Image::new(logo).fit_to_exact_size(Vec2::splat(size)));
            }
        }
        if lay.header == 1 {
            let t = RichText::new(if two_lines {
                "very good
downloader"
            } else {
                "very good downloader"
            })
            .size(12.5)
            .color(pal().text);
            ui.label(if lay.bold { t.family(bold()) } else { t });
        }
    }

    /// Навигация полосой сверху или снизу.
    fn ui_navbar(&mut self, ui: &mut egui::Ui) {
        let lay = pal().lay;
        let pages = self.nav_pages();
        let font = FontId::monospace(12.0);
        let widths: Vec<f32> = pages
            .iter()
            .map(|(_, _, l, _)| nav_row_width(ui, l, lay.nav_labels, &font))
            .collect();
        let total: f32 = widths.iter().sum::<f32>() + 4.0 * (pages.len() as f32 - 1.0);
        ui.horizontal_centered(|ui| {
            ui.add_space(14.0);
            let start = ui.cursor().left();
            self.nav_header(ui, 22.0, false);
            // без названия слева — пункты по центру полосы
            let used = ui.cursor().left() - start;
            let full = ui.available_width() + used;
            let gap = if lay.header == 2 || lay.nav == 2 {
                ((full - total) / 2.0 - used).max(12.0)
            } else {
                18.0
            };
            ui.add_space(gap);
            ui.spacing_mut().item_spacing.x = 4.0;
            for ((page, icon, label, badge), w) in pages.into_iter().zip(widths) {
                if nav_row(ui, icon, nav_icon_key(page), label, self.page == page, badge, w, lay.nav_labels).clicked() {
                    self.page = page;
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(14.0);
                ui.label(
                    RichText::new(format!("v{APP_VERSION}"))
                        .size(10.5)
                        .color(pal().faint),
                );
            });
        });
    }

    fn ui_sidebar(&mut self, ui: &mut egui::Ui) {
        let update_available = self.upd.available();
        ui.add_space(dens(18.0));
        ui.vertical_centered(|ui| {
            if pal().lay.header != 2 {
                ui_kit::paint_app_logo(ui, dens(34.0));
                ui.add_space(dens(14.0));
            }
            for (page, icon, label, badge) in self.nav_pages() {
                let response = ui_kit::NavPillItem::new(icon, label, self.page == page)
                    .nav_key(nav_icon_key(page))
                    .badge(badge)
                    .dot(page == Page::Settings && update_available)
                    .show(ui);
                if response.clicked() {
                    self.page = page;
                }
                ui.add_space(dens(4.0));
            }
        });
        ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
            ui.add_space(10.0);
            ui.label(
                RichText::new(format!("v{APP_VERSION}"))
                    .size(10.5)
                    .color(pal().faint),
            );
        });
    }

    // ---------- скачать ----------

    fn ui_download(&mut self, ui: &mut egui::Ui) {
        ui_kit::paint_home_corner_sprite(ui);
        let ctx = ui.ctx().clone();
        egui::ScrollArea::vertical().id_salt("download").auto_shrink([false, false]).show_auto(ui, |ui| {
            centered(ui, |ui| {
                ui.add_space(ui_kit::Spacing::current().xl);
                ui_kit::PageHeader::new("very good downloader").show(ui, |_| {});
                ui.add_space(ui_kit::Spacing::current().lg);

                // Умное переключение режима: музыкальная ссылка или запрос в поле — включаем «музыка».
                self.auto_music_mode();
                let mode_before = self.s.main_mode;
                let hero = ui_kit::Heights::current().hero;

                // Поле ссылок использует тот же Omnibox, что поиск и песочница UI-кита.
                // Справа через Spacing::sm — переключатель «видео | музыка» строго той же
                // высоты (Heights::hero), с той же заливкой field, рамкой и скруглением.
                // Оба на одной горизонтальной оси: никаких vertical внутри строки.
                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), hero),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = ui_kit::Spacing::current().sm;
                        let gap = ui.spacing().item_spacing.x;
                        let switch_w = mode_switch_width(ui);
                        let omni_w = (ui.available_width() - switch_w - gap).max(dens(120.0));
                        ui.scope(|ui| {
                            ui.set_max_width(omni_w);
                            let hint: &str = if mode_before == MainMode::Music {
                                tr("вставь ссылку, плейлист или название трека", "paste a link, a playlist or a track name")
                            } else {
                                tr("вставь ссылку на видео или плейлист", "paste a video or playlist link")
                            };
                            ui_kit::SearchBar::omnibox(
                                egui::Id::unique("urls"),
                                &mut self.urls,
                                hint,
                            )
                            .show(ui);
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            mode_switch(ui, &mut self.s.main_mode);
                        });
                    },
                );
                if self.s.main_mode != mode_before {
                    self.save_settings();
                }
                // Режим мог измениться щелчком по свитчеру в этом же кадре — берём свежий.
                let music = self.s.main_mode == MainMode::Music;
                ui.add_space(8.0);
                self.ui_catalog(ui, &ctx);

                // Готовность базовых источников — для плашки и чипа «? гид» (только в музыке).
                let summary = vgd::accounts::readiness_summary(&self.s);
                let show_banner = music
                    && !self.guide_banner_hidden
                    && (!self.s.guide_dismissed || summary.ready < 2);
                let spotify = self.urls.to_lowercase().contains("spotify");
                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), hero),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = ui_kit::Spacing::current().sm;
                        let gap = ui.spacing().item_spacing.x;
                        // Верхняя панель не меняется при раскрытии «параметров».
                        // Ширины считаем заранее: при узком окне прячем второстепенное
                        // (чип «? гид» → кнопка папки → подпись «вставить»), чтобы ничего не налезало.
                        let dl_w = pill_width(ui, tr("скачать", "download"));
                        let paste_w = pill_width(ui, tr("вставить", "paste"));
                        let paste_icon_w = dens(22.0) + pad(28.0);
                        let folder_w = dens(34.0);
                        // резерв под чип «? гид»: ширину рисует music_guide — считаем по подписи
                        let chip_w =
                            text_size(ui, tr("? гид", "? guide"), &FontId::monospace(12.0)).x + 2.0 * pad(10.0);
                        let mut preset_labels: Vec<&str> = vec![tr("высокий", "high"), tr("средний", "medium"), "hi-res"];
                        if self.s.custom_source_priority || self.s.music_preset == MusicPreset::Custom
                        {
                            preset_labels.push(tr("свой", "custom"));
                        }
                        let presets_w = segmented_width(ui, &preset_labels, 13.0, true);
                        let avail = ui.available_width();
                        let mut chip_on = music && !show_banner;
                        let mut folder_on = true;
                        let mut paste_text = true;
                        let mut right_w = buttons_row_width(
                            dl_w,
                            paste_w,
                            paste_icon_w,
                            folder_w,
                            chip_w,
                            gap,
                            chip_on,
                            folder_on,
                            paste_text,
                        );
                        if presets_w + gap + right_w > avail {
                            chip_on = false;
                            right_w = buttons_row_width(
                                dl_w,
                                paste_w,
                                paste_icon_w,
                                folder_w,
                                chip_w,
                                gap,
                                chip_on,
                                folder_on,
                                paste_text,
                            );
                        }
                        if presets_w + gap + right_w > avail {
                            folder_on = false;
                            right_w = buttons_row_width(
                                dl_w,
                                paste_w,
                                paste_icon_w,
                                folder_w,
                                chip_w,
                                gap,
                                chip_on,
                                folder_on,
                                paste_text,
                            );
                        }
                        if presets_w + gap + right_w > avail {
                            paste_text = false;
                            right_w = buttons_row_width(
                                dl_w,
                                paste_w,
                                paste_icon_w,
                                folder_w,
                                chip_w,
                                gap,
                                chip_on,
                                folder_on,
                                paste_text,
                            );
                        }
                        let seg_w = (avail - right_w - gap).max(dens(120.0));
                        ui.scope(|ui| {
                            ui.set_max_width(seg_w);
                            if music {
                                // Музыкальные пресеты качества с подсказкой на каждом пункте.
                                let mut preset = self.s.effective_music_preset();
                                let mut opts: Vec<(MusicPreset, String, &str)> = vec![
                                    (
                                        MusicPreset::High,
                                        tr("высокий", "high").into(),
                                        tr("честный CD/Studio FLAC с быстрым фоллбэком", "genuine CD- or studio-quality FLAC with fast fallback"),
                                    ),
                                    (
                                        MusicPreset::Medium,
                                        tr("средний", "medium").into(),
                                        tr("быстрый MP3/AAC/Opus за ~5 сек", "MP3/AAC/opus in ~5 sec"),
                                    ),
                                    (
                                        MusicPreset::HiRes,
                                        "hi-res".into(),
                                        tr("турнир всех FLAC-источников на 24-bit/96–192 кГц без lossy", "24-bit/96–192 kHz hi-res shootout across all FLAC sources. no lossy fallback."),
                                    ),
                                ];
                                if self.s.custom_source_priority
                                    || self.s.music_preset == MusicPreset::Custom
                                {
                                    opts.push((
                                        MusicPreset::Custom,
                                        tr("свой", "custom").into(),
                                        tr("свой порядок источников из «настройки → музыка и источники»", "set your own source order under settings → music"),
                                    ));
                                }
                                if segmented_tips(ui, &mut preset, &opts) {
                                    match preset {
                                        MusicPreset::Custom => {
                                            self.s.custom_source_priority = true;
                                        }
                                        p => {
                                            self.s.custom_source_priority = false;
                                            self.s.music_preset = p;
                                        }
                                    }
                                    self.music_draft.clamp_to_preset(self.s.effective_music_preset());
                                    self.save_settings();
                                }
                            } else {
                                let mut h = self.s.max_height;
                                let opts: Vec<(u32, String)> =
                                    [0, 2160, 1440, 1080, 720].iter().map(|v| (*v, height_short(*v).to_string())).collect();
                                if segmented(ui, &mut h, &opts) {
                                    self.s.max_height = h;
                                    self.save_settings();
                                }
                            }
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            if pill(ui, Some(I_DOWNLOAD), tr("скачать", "download"), true, true).on_hover_text("Ctrl+Enter").clicked() {
                                self.add_and_start(&ctx);
                            }
                            let paste_r = if paste_text {
                                pill(ui, Some(I_PASTE), tr("вставить", "paste"), false, true)
                            } else {
                                // места мало: остаётся только значок
                                pill(ui, Some(I_PASTE), "", false, true)
                            };
                            if paste_r.on_hover_text(tr("вставить ссылку из буфера и сразу скачать", "paste a link from the clipboard and download it right away")).clicked() {
                                self.paste();
                                self.add_and_start(&ctx);
                            }
                            if folder_on {
                                let (r, resp) = ui.allocate_exact_size(Vec2::splat(dens(34.0)), Sense::click());
                                let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tr("открыть папку загрузок", "open the downloads folder"));
                                let style = pal().lay.buttons;
                                let fill = match style {
                                    4 => if resp.hovered() { hover_of(pal().pill) } else { pal().pill },
                                    _ if resp.hovered() => pal().surface_hi,
                                    2 => Color32::TRANSPARENT,
                                    _ => pal().surface,
                                };
                                ui.painter().rect_filled(r, btn_rad(11), fill);
                                if style != 3 && style != 4 {
                                    ui.painter().rect_stroke(r, btn_rad(11), Stroke::new(1.0, pal().border), StrokeKind::Inside);
                                }
                                paint_folder(ui.painter(), r.center(), pal().text);
                                if resp.clicked() {
                                    let _ = std::fs::create_dir_all(&self.s.out_dir);
                                    open_path(Path::new(&self.s.out_dir));
                                }
                            }
                            // Чип «? гид» — только в музыке и когда плашка скрыта.
                            if chip_on && music_guide::guide_chip(ui) {
                                self.guide_open = true;
                            }
                        });
                    },
                );
                // Плашка готовности источников — под строкой пресетов, только в режиме музыки.
                if music && show_banner {
                    match music_guide::readiness_banner(ui, &self.s, &summary) {
                        music_guide::BannerEvent::Open => self.guide_open = true,
                        music_guide::BannerEvent::Dismiss => {
                            self.s.guide_dismissed = true;
                            self.guide_banner_hidden = true;
                            self.save_settings();
                        }
                        music_guide::BannerEvent::None => {}
                    }
                }
                self.ui_update_banner(ui);
                ui.add_space(6.0);
                // кратко о текущих настройках — щелчок открывает настройки
                if spotify {
                    egui::Frame::new().fill(pal().warn_bg).corner_radius(rad(10)).inner_margin(margin(12.0, 8.0)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.add(egui::Label::new(RichText::new(
                            tr("spotify отдаёт программе только первые 100 треков плейлиста. если треков больше — откройте плейлист                              в браузере и нажмите там кнопку «скачать плейлист» (расширение very good downloader): она передаст весь список.", "spotify only gives the app the first 100 tracks in a playlist. for longer playlists, open the playlist in your browser and choose \"download playlist\" in the very good downloader extension to send the full list."),
                        ).size(11.5).color(pal().warn)).wrap());
                    });
                    ui.add_space(6.0);
                }
                if self.s.ext_version.is_empty() && ipc::extension_version().is_none() {
                    if link(ui, tr("↓ кнопки скачивания прямо на сайтах — установить расширение для браузера", "↓ download buttons right on supported sites — install the browser extension")).clicked() {
                        self.page = Page::Settings;
                    }
                    ui.add_space(4.0);
                }
                // Скопированная ссылка — предложить скачать.
                if let Some(url) = self.clip_offer.clone() {
                    egui::Frame::new().fill(pal().surface).stroke(Stroke::new(1.0, pal().border)).corner_radius(rad(10)).inner_margin(Margin::symmetric(12, 6)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(tr("скопирована ссылка:", "link copied:")).size(12.0).color(pal().muted));
                            let w = ui.available_width() - 150.0;
                            ui.allocate_ui(Vec2::new(w.max(60.0), 20.0), |ui| {
                                ui.add(egui::Label::new(RichText::new(&url).size(12.0).color(pal().text)).truncate());
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if icon_button(ui, I_CLOSE, tr("не надо", "dismiss")).clicked() {
                                    self.clip_offer = None;
                                }
                                if small_pill(ui, tr("скачать", "download")).clicked() {
                                    self.clip_offer = None;
                                    self.urls = url.clone();
                                    self.add_and_start(&ctx);
                                }
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
                // Параметры для следующих ссылок: фрагмент «с / до» и «только звук».
                ui.horizontal(|ui| {
                    let music_custom = music && self.music_draft.differs_from(&self.s);
                    let custom = self.next_opts.is_variant()
                        || !self.next_opts.preset.is_empty()
                        || !self.next_opts.over.is_empty()
                        || self.next_opts.force_redownload
                        || music_custom;
                    let label = if custom {
                        let mut parts = Vec::new();
                        if !self.next_opts.preset.is_empty() {
                            parts.push(tr_format!(
                                "пресет «{}»",
                                "preset «{}»",
                                self.next_opts.preset
                            ));
                        }
                        if !self.next_opts.over.is_empty() {
                            parts.push(tr("свои настройки", "custom settings").into());
                        }
                        if self.next_opts.has_section() {
                            parts.push(tr_format!(
                                "фрагмент {}–{}",
                                "clip {}–{}",
                                self.next_opts.from.trim().if_empty(tr("начало", "start")),
                                self.next_opts.to.trim().if_empty(tr("конец", "end"))
                            ));
                        }
                        if self.next_opts.audio_only {
                            parts.push(tr("только звук", "audio only").into());
                        }
                        if self.next_opts.split_tracks {
                            parts.push(tr("микс → треки", "mix → tracks").into());
                        }
                        if self.next_opts.force_redownload {
                            parts.push(tr("скачивать заново", "re-download").into());
                        }
                        if music_custom {
                            parts.push(tr("свои настройки музыки", "custom music settings").into());
                        }
                        tr_format!("параметры: {}", "options: {}", parts.join(" · "))
                    } else {
                        String::new()
                    };
                    // Заметный заголовок, а не бледная ссылка: его не находили.
                    let head = tr_format!(
                        "параметры {}",
                        "options {}",
                        if self.show_opts { "▴" } else { "▾" }
                    );
                    let r = ui
                        .add(egui::Label::new(RichText::new(head).size(13.5).strong().color(pal().text)).sense(Sense::click()))
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(if self.show_opts {
                            tr("свернуть", "collapse")
                        } else if music {
                            tr("формат, тексты песен, микс → треки, папка и структура для следующих ссылок", "format, lyrics, mix splitting, folder, and layout for the next links")
                        } else {
                            tr("фрагмент, только звук, микс → треки, качество и формат для следующих ссылок", "clip, audio only, mix splitting, quality, and format for the next links")
                        });
                    if r.hovered() {
                        let y = r.rect.bottom();
                        ui.painter().line_segment([egui::pos2(r.rect.left(), y), egui::pos2(r.rect.right(), y)], Stroke::new(1.0, pal().text));
                    }
                    if r.clicked() {
                        self.show_opts = !self.show_opts;
                        self.s.collapsed.retain(|c| c != OPTS_COLLAPSED);
                        if !self.show_opts {
                            self.s.collapsed.push(OPTS_COLLAPSED.into());
                        }
                        self.save_settings();
                    }
                    if custom {
                        ui.label(RichText::new(label.trim_start_matches(tr("параметры: ", "options: "))).size(12.0).color(pal().muted));
                    }
                    if custom && link(ui, tr("сбросить", "reset")).clicked() {
                        self.next_opts = JobOpts::default();
                        // Музыкальные карточки — тоже разовые: возвращаем их к общим настройкам.
                        self.music_draft = MusicDraft::from_settings(&self.s);
                        self.music_draft
                            .clamp_to_preset(self.s.effective_music_preset());
                    }
                });
                if self.show_opts {
                    ui.add_space(4.0);
                    if music {
                        // В музыке — свои карточки: пресет и черновик пер-загрузки.
                        self.ui_music_opts(ui);
                    } else {
                    grouped_card(ui, "video_capture_options", tr("фрагмент и звук", "clip and audio"), |ui| {
                        row(ui, tr("фрагмент", "clip"), tr("скачать только часть видео: время «с» и «до» — 1:30, 01:02:03 или секунды. пустое поле — с начала / до конца. края режутся точно по кадру.", "download a clip: enter start and end times like 1:30, 01:02:03, or seconds. leave either blank to use the start or end of the video. cuts are frame-accurate."), |ui| {
                            ui_kit::CompactInput::new(
                                egui::Id::unique("next-opt-to"),
                                &mut self.next_opts.to,
                                tr("до", "to"),
                            )
                            .width(70.0)
                            .align(Align2::CENTER_CENTER)
                            .show(ui);
                            ui.label(RichText::new("—").color(pal().muted));
                            ui_kit::CompactInput::new(
                                egui::Id::unique("next-opt-from"),
                                &mut self.next_opts.from,
                                tr("с", "from"),
                            )
                            .width(70.0)
                            .align(Align2::CENTER_CENTER)
                            .show(ui);
                        });
                        divider(ui);
                        row(ui, tr("только звук", "audio only"), tr("для видео — сохранить только звук (формат как в «музыка»).", "for video — save audio only (uses the «music» format)."), |ui| {
                            toggle(ui, &mut self.next_opts.audio_only);
                        });
                        divider(ui);
                        row(ui, tr("микс → отдельные треки", "mix → tracks"), tr("микс или альбом одним видео режется на треки: по главам youtube, а если их нет — по таймкодам в описании или в закреплённом комментарии. треки — в «музыка\\<название видео>», формат как в настройках музыки, теги: альбом — название видео, номер, название трека, обложка.", "a mix or album in one video is split into tracks: by youtube chapters, or by timestamps in the description or pinned comment. tracks go to «music\\<video title>», same format as in music settings; tags: album = video title, track number, title, cover."), |ui| {
                            toggle(ui, &mut self.next_opts.split_tracks);
                        });
                        divider(ui);
                        row(ui, tr("скачивать заново", "re-download"), tr("игнорирует историю скачанного и перезаписывает файл, даже если он уже есть в папке (удалённые файлы и другие форматы качаются сами и без этой галочки)", "ignores download history and overwrites the file, even if it already exists (missing files and other formats are downloaded even when this is off)"), |ui| {
                            toggle(ui, &mut self.next_opts.force_redownload);
                        });
                    });
                    ui.add_space(4.0);
                    opts_editor(ui, &self.s, &mut self.next_opts, false, true);
                    }
                    ui.add_space(4.0);
                }
                // В развёрнутых параметрах папка уже показана в opts_editor.
                if !self.show_opts {
                    ui.horizontal(|ui| {
                        if link(ui, &tr_format!("папка: {} ▾", "folder: {} ▾", short_dir(&self.s.out_dir))).on_hover_text(&self.s.out_dir).clicked() {
                            self.show_folders = !self.show_folders;
                        }
                        ui.label(RichText::new("·").size(11.5).color(pal().faint));
                        let summary = if music { self.music_summary() } else { self.summary() };
                        let r = ui.add(egui::Label::new(RichText::new(summary).size(11.5).color(pal().faint)).sense(Sense::click()).truncate());
                        if r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tr("открыть настройки", "open settings")).clicked() {
                            self.page = Page::Settings;
                        }
                    });
                }
                if self.show_folders && !self.show_opts {
                    ui.add_space(4.0);
                    let mut pick: Option<String> = None;
                    let mut other = false;
                    let current = self.s.out_dir.clone();
                    let recent: Vec<String> = self
                        .s
                        .recent_dirs
                        .iter()
                        .filter(|d| !d.eq_ignore_ascii_case(&current) && Path::new(d.as_str()).is_dir())
                        .cloned()
                        .collect();
                    let folders = |ui: &mut egui::Ui| {
                        for d in std::iter::once(&current).chain(recent.iter()) {
                            let is_current = *d == current;
                            ui.allocate_ui_with_layout(
                                Vec2::new(ui.available_width(), ui_kit::Heights::current().row),
                                Layout::left_to_right(Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = ui_kit::Spacing::current().sm;
                                    let (r, _) = ui.allocate_exact_size(Vec2::splat(dens(20.0)), Sense::hover());
                                    paint_folder(ui.painter(), r.center(), if is_current { pal().text } else { pal().muted });
                                    let w = (ui.available_width() - 90.0).max(60.0);
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(w, ui_kit::Heights::current().control),
                                        Layout::left_to_right(Align::Center),
                                        |ui| {
                                            ui.add(egui::Label::new(RichText::new(d.as_str()).size(12.5).color(if is_current { pal().text } else { pal().muted })).truncate());
                                        },
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if is_current {
                                            ui_kit::StatusBadge::ok(tr("сейчас", "current")).show(ui);
                                        } else if small_pill(ui, tr("выбрать", "choose")).clicked() {
                                            pick = Some(d.clone());
                                        }
                                    });
                                },
                            );
                        }
                        ui_kit::SettingCard::divider(ui);
                        ui.allocate_ui_with_layout(
                            Vec2::new(ui.available_width(), ui_kit::Heights::current().row),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = ui_kit::Spacing::current().sm;
                                if small_pill(ui, tr("другая папка…", "other folder…")).clicked() {
                                    other = true;
                                }
                                if small_pill(ui, tr("открыть", "open")).clicked() {
                                    let _ = std::fs::create_dir_all(&current);
                                    open_path(Path::new(&current));
                                }
                            },
                        );
                    };
                    if let Some(frame) = ui_kit::SectionFrame::load("download_folders") {
                        frame.show(ui, tr("папки загрузок", "download folders"), folders);
                    } else {
                        ui_kit::SettingCard::show(ui, folders);
                    }
                    if let Some(d) = pick {
                        self.set_out_dir(d);
                        self.show_folders = false;
                    }
                    if other {
                        self.pick_out_dir();
                        self.show_folders = false;
                    }
                }

                let title = tr("очередь", "queue");
                batch_ui::history(ui);
                if let Some(frame) = ui_kit::SectionFrame::load("queue") {
                    frame.show(ui, title, |ui| {
                        if self.has_clearable_jobs() {
                            ui.allocate_ui_with_layout(
                                Vec2::new(ui.available_width(), ui_kit::Heights::current().small),
                                Layout::right_to_left(Align::Center),
                                |ui| self.queue_clear_action(ui),
                            );
                        }
                        self.ui_queue_items(ui, true);
                    });
                } else {
                    ui.add_space(16.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(title).size(14.0).color(pal().text));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| self.queue_clear_action(ui));
                    });
                    ui.add_space(4.0);
                    self.ui_queue_items(ui, false);
                }
                if !self.status.is_empty() {
                    ui.add_space(4.0);
                    ui.label(RichText::new(&self.status).size(11.5).color(pal().muted));
                }
                ui.add_space(16.0);
            });
        });
    }

    fn has_clearable_jobs(&self) -> bool {
        self.q.jobs.iter().any(|job| !matches!(job.state, State::Queued | State::Running))
    }

    fn queue_clear_action(&mut self, ui: &mut egui::Ui) {
        if self.has_clearable_jobs() && link(ui, tr("убрать готовые", "clear done")).clicked() {
            self.clear_done();
        }
    }

    fn ui_queue_items(&mut self, ui: &mut egui::Ui, framed: bool) {
        if self.q.jobs.is_empty() {
            let message = |ui: &mut egui::Ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(tr("пусто — вставь ссылку выше или нажми «скачать» в браузере", "empty — paste a link above or click «download» in your browser")).size(12.0).color(pal().faint));
            };
            if framed {
                message(ui);
            } else {
                egui::Frame::new()
                    .stroke(Stroke::new(1.0, pal().outline))
                    .corner_radius(rad(12))
                    .inner_margin(margin(14.0, 14.0))
                    .show(ui, message);
            }
        }
        let mut actions = Vec::new();
        let n = self.q.jobs.len();
        let mut opts_changed = false;
        for i in 0..n {
            job_card(ui, &self.q.jobs[i], self.q.wait_message(self.q.jobs[i].id).as_deref(), i == 0, i + 1 == n, &mut actions);
            let j = &mut self.q.jobs[i];
            if self.edit_job == Some(j.id) && matches!(j.state, State::Queued | State::Paused) {
                ui.add_space(2.0);
                let music = vgd::music::is_music_url(&j.url);
                if opts_editor(ui, &self.s, &mut j.opts, music, false) {
                    opts_changed = true;
                }
            }
            ui.add_space(6.0);
        }
        if opts_changed {
            self.sync_queue();
        }
        for action in actions {
            self.apply(action);
        }
    }

    fn music_summary(&self) -> String {
        let preset = match self.s.effective_music_preset() {
            MusicPreset::High => tr("высокий", "high"),
            MusicPreset::Medium => tr("средний", "medium"),
            MusicPreset::HiRes => "hi-res",
            MusicPreset::Custom => tr("свой", "custom"),
        };
        let root = vgd::music::music_root(&self.s);
        tr_format!(
            r"музыка  ·  пресет {}  ·  теги и обложки  ·  {}",
            "music  ·  preset {}  ·  tags & covers  ·  {}",
            preset,
            short_dir(&root.display().to_string())
        )
    }

    /// Музыкальные карточки «параметров»: ровно две, в том же стиле, что у видео.
    /// Значения — черновик на следующие ссылки (`music_draft`), глобальные настройки не меняют.
    fn ui_music_opts(&mut self, ui: &mut egui::Ui) {
        let preset = self.s.effective_music_preset();
        let mut draft = self.music_draft.clone();
        let mut pick_music = false;

        // Карточка 1: формат файла, тексты песен, микс → треки.
        grouped_card(ui, "music_file_options", tr("аудиофайл", "audio file"), |ui| {
            row(ui, tr("формат файла", "file format"), tr("формат готового файла. «авто» — нативный поток источника без перекодирования; flac — честный lossless; mp3 320 и opus — если нужен маленький файл. набор зависит от пресета.", "\"auto\" keeps the source format without re-encoding. choose FLAC for lossless audio, or MP3 320 or opus for smaller files. available formats depend on your preset."), |ui| {
                let opts: Vec<(MusicFileFormat, String)> = match preset {
                    MusicPreset::HiRes => vec![
                        (MusicFileFormat::Auto, tr("авто", "auto").into()),
                        (MusicFileFormat::Flac, "flac".into()),
                    ],
                    MusicPreset::Medium => vec![
                        (MusicFileFormat::Auto, tr("авто", "auto").into()),
                        (MusicFileFormat::Mp3, "mp3".into()),
                        (MusicFileFormat::Opus, "opus".into()),
                    ],
                    _ => vec![
                        (MusicFileFormat::Auto, tr("авто", "auto").into()),
                        (MusicFileFormat::Flac, "flac".into()),
                        (MusicFileFormat::Mp3, "mp3".into()),
                        (MusicFileFormat::Opus, "opus".into()),
                    ],
                };
                segmented(ui, &mut draft.file_format, &opts);
            });
            divider(ui);
            row(ui, tr("тексты песен (.lrc)", "lyrics (.lrc)"), tr("найденный текст сохраняется рядом с треком (.lrc) и записывается внутрь файла, если формат это поддерживает.", "saves lyrics alongside the track as an .lrc file and embeds them if the format supports it."), |ui| {
                toggle(ui, &mut draft.lyrics_lrc);
            });
            divider(ui);
            row(ui, tr("микс → отдельные треки", "mix → tracks"), tr("микс или альбом одним видео режется на треки: по главам youtube, а если их нет — по таймкодам в описании или в закреплённом комментарии. треки — в «музыка\\<название видео>».", "a mix or album in one video is split into tracks: by youtube chapters, or by timestamps in the description or pinned comment. tracks go in \"music\\<video title>\"."), |ui| {
                toggle(ui, &mut self.next_opts.split_tracks);
            });
            divider(ui);
            row(ui, tr("скачивать заново", "re-download"), tr("игнорирует историю скачанного и перезаписывает файл, даже если он уже есть в папке (удалённые файлы и другие форматы качаются сами и без этой галочки)", "ignores download history and overwrites the file, even if it already exists (missing files and other formats are downloaded even when this is off)"), |ui| {
                toggle(ui, &mut self.next_opts.force_redownload);
            });
        });
        ui.add_space(4.0);

        // Карточка 2: если нет flac, проверка, структура папки, папка.
        let music_dir = draft.music_root(&self.s).display().to_string();
        let dir_label = short_dir(&music_dir);
        grouped_card(ui, "music_output_options", tr("качество и папка", "quality and folder"), |ui| {
            match preset {
                MusicPreset::Medium => {
                    // В «средний» потери не ищутся: строка честно неактивна.
                    row(ui, tr("если нет flac", "if no flac"), tr("пресет «средний» всегда берёт лучший lossy без перекодирования — отдельно выбирать нечего.", "the medium preset already picks the best lossy format without re-encoding."), |ui| {
                        ui_kit::StatusBadge::new(ui_kit::StatusKind::Neutral, tr("как у пресета", "preset default"))
                            .show(ui);
                    });
                }
                _ => {
                    let tip = if preset == MusicPreset::HiRes {
                        tr("hi-res по умолчанию — «пропускать»: честный отказ «честный FLAC не найден». для этой загрузки можно разрешить «лучший lossy» — тогда при неудаче поиска возьмётся лучший нативный mp3/aac без фейкового апконверта во FLAC.", "hi-res skips the track by default if genuine FLAC isn’t available. choose \"best lossy\" to save the best MP3/AAC source as is instead of upscaling it to FLAC.")
                    } else {
                        tr("честного FLAC нигде нет: «лучший lossy» — забрать лучший нативный mp3/aac без фейкового апконверта во FLAC; «пропускать» — не качать и написать об этом в журнале.", "if genuine FLAC isn’t available anywhere, \"best lossy\" keeps the best source MP3/AAC as is. \"skip\" skips the download and logs why.")
                    };
                    row(ui, tr("если нет flac", "if no flac"), tip, |ui| {
                        segmented(
                            ui,
                            &mut draft.no_flac_action,
                            &[
                                (NoFlacAction::BestLossy, tr("лучший lossy", "best lossy").to_string()),
                                (NoFlacAction::Skip, tr("пропускать", "skip").to_string()),
                            ],
                        );
                    });
                }
            }
            divider(ui);
            row(ui, tr("проверка звука и спектра", "audio & spectrum check"), tr("отпечаток (~0,7 с на трек) отсекает каверы и чужие записи, спектральная проверка — фейковые «FLAC», собранные из mp3.", "audio fingerprinting takes about 0.7 seconds per track and filters out covers and mismatches. the spectrum check flags FLAC upscaled from lossy audio."), |ui| {
                toggle(ui, &mut draft.verify_audio);
            });
            divider(ui);
            row(
                ui,
                tr("фиты, ремиксы и каверы", "feats, remixes & covers"),
                tr("если выключено — строго пропускает чужие фиты (with/feat), ремиксы, slowed и каверы, которых не было в запросе.", "turn this off to skip unrequested features (with/feat), remixes, slowed versions, and covers."),
                |ui| {
                    toggle(ui, &mut draft.allow_variants);
                },
            );
            divider(ui);
            row(
                ui,
                tr("оригинал без цензуры", "uncensored original"),
                tr("для русских треков ищет версии без запикиваний мата в p2p и ранних заливах в обход цензуры стримингов.", "looks for unbleeped versions of russian tracks on P2P sources and in early uploads that predate streaming edits."),
                |ui| {
                    toggle(ui, &mut draft.prefer_uncensored);
                },
            );
            divider(ui);
            row(ui, tr("структура папки", "folder layout"), tr("как раскладывать скачанные треки: «плейлист» — <музыка>/<плейлист>, «артист / альбом» — <музыка>/<артист>/<альбом>, «в одну» — всё прямо в папку музыки.", "how to organize downloaded tracks: «playlist» — <музыка>/<плейлист>, «artist / album» — <музыка>/<артист>/<альбом>, «flat» — everything goes straight into the music folder."), |ui| {
                segmented(
                    ui,
                    &mut draft.folder_layout,
                    &[
                        (MusicFolderLayout::Playlist, tr("плейлист", "playlist").to_string()),
                        (MusicFolderLayout::ArtistAlbum, tr("артист / альбом", "artist / album").to_string()),
                        (MusicFolderLayout::Flat, tr("в одну", "flat").to_string()),
                    ],
                );
            });
            divider(ui);
            row(ui, tr("папка", "folder"), tr("куда складывать музыку для этих ссылок. «другая…» меняет папку только для них; пусто — подпапка «Музыка» в папке загрузок.", "choose where to save music for these links. \"other…\" changes only this batch. leave it blank to use the \"music\" subfolder in downloads."), |ui| {
                if small_pill(ui, tr("другая…", "other…")).clicked() {
                    pick_music = true;
                }
                ui.add(
                    egui::Label::new(
                        RichText::new(&dir_label).size(12.0).color(pal().muted),
                    )
                    .truncate(),
                )
                .on_hover_text(&music_dir);
            });
            ui.add_space(dens(6.0));
            ui.label(
                RichText::new(
                    tr("эти настройки — только для ссылок, добавленных сейчас; общие не меняются.", "applies only to this batch. your default settings stay the same."),
                )
                .size(11.0)
                .color(pal().faint),
            );
        });

        self.music_draft = draft;
        if pick_music {
            // Папка — только для этих ссылок: общие настройки не трогаем.
            if let Some(d) = self.pick_music_dir() {
                self.music_draft.out_dir = d;
            }
        }
    }

    fn summary(&self) -> String {
        let mut parts = Vec::new();
        parts.push(match self.s.edit.as_str() {
            "h264" => tr("копия h.264", "h.264 copy").to_string(),
            "prores" => tr("копия prores", "prores copy").to_string(),
            _ => tr("без копии для монтажа", "no editing copy").to_string(),
        });
        if self.s.max_fps > 0 {
            parts.push(tr_format!("до {} fps", "up to {} fps", self.s.max_fps));
        }
        if self.s.sort {
            parts.push(tr("категория / канал", "category / channel").into());
        }
        parts.join("  ·  ")
    }

    // ---------- настройки ----------

    // ---------- подписки ----------

    fn ui_subs(&mut self, ui: &mut egui::Ui) {
        let before = self.s.clone();
        egui::ScrollArea::vertical().id_salt("subs").auto_shrink([false, false]).show_auto(ui, |ui| {
            centered(ui, |ui| {
                ui.add_space(ui_kit::Spacing::current().xl);
                ui_kit::PageHeader::new(tr("подписки", "subscriptions")).show(ui, |ui| {
                    if small_pill_enabled(ui, tr("проверить все", "check all"), !self.s.subscriptions.is_empty()).clicked() {
                        self.check_subs(None);
                    }
                });
                ui.add_space(ui_kit::Spacing::current().lg);
                // добавить: фиксированная строка не зависит от высоты ScrollArea
                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), ui_kit::Heights::current().hero),
                    Layout::right_to_left(Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = ui_kit::Spacing::current().sm;
                        let url = self.sub_new.trim().to_string();
                        if ui_kit::Button::new(tr("добавить", "add"))
                            .enabled(ipc::is_web_url(&url))
                            .size(ui_kit::ButtonSize::Hero)
                            .show(ui)
                            .clicked()
                        {
                            if !self.s.subscriptions.iter().any(|x| x.url == url) {
                                self.s.subscriptions.push(Subscription { url: url.clone(), ..Default::default() });
                                let i = self.s.subscriptions.len() - 1;
                                self.save_settings();
                                self.check_subs(Some(i));
                            }
                            self.sub_new.clear();
                        }
                        ui_kit::SearchBar::omnibox(
                            egui::Id::unique("subscription-url"),
                            &mut self.sub_new,
                            tr("ссылка на канал или плейлист", "channel or playlist link"),
                        )
                        .show(ui);
                    },
                );
                ui.add_space(dens(10.0));
                ui.add(
                    egui::Label::new(ui_kit::caption(
                        tr(
                            "каналы и плейлисты (youtube, soundcloud, youtube music, tiktok…): программа качает только новые видео и треки. \
                             при первой проверке она запоминает, что уже есть, — старое не качается.",
                            "subscribe to channels and playlists (youtube, soundcloud, youtube music, tiktok…). the first check records what’s already there. after that, only new uploads download.",
                        ),
                        ui_kit::CaptionTone::Muted,
                    ))
                    .wrap(),
                );
                ui.add_space(dens(14.0));
                let mut subscriptions = |ui: &mut egui::Ui| {
                    if self.s.subscriptions.is_empty() {
                        ui.label(RichText::new(tr("пока нет подписок", "no subscriptions")).size(12.0).color(pal().faint));
                    }
                    let mut remove = None;
                    let mut check = None;
                    for (i, sub) in self.s.subscriptions.iter_mut().enumerate() {
                        egui::Frame::new().fill(pal().surface).corner_radius(rad(12)).inner_margin(Margin { left: 14, right: 8, top: 8, bottom: 8 }).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                let title = if sub.name.is_empty() { sub.url.clone() } else { sub.name.clone() };
                                let w = ui.available_width() - 70.0;
                                ui.allocate_ui(Vec2::new(w.max(60.0), 20.0), |ui| {
                                    ui.add(egui::Label::new(RichText::new(title).size(13.5).color(pal().text)).truncate()).on_hover_text(&sub.url);
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if icon_button(ui, I_CLOSE, tr("удалить подписку", "unsubscribe")).clicked() {
                                        remove = Some(i);
                                    }
                                    if icon_button(ui, I_RETRY, tr("проверить сейчас", "check now")).clicked() {
                                        check = Some(i);
                                    }
                                });
                            });
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(ago(sub.last_check)).size(11.5).color(pal().faint));
                                ui.add_space(10.0);
                                toggle(ui, &mut sub.audio_only);
                                ui.label(RichText::new(tr("только звук", "audio only")).size(11.5).color(pal().muted));
                                ui.add_space(10.0);
                                ui.label(RichText::new(tr("не старше", "max age")).size(11.5).color(pal().muted));
                                let opts: Vec<(u32, String)> = [0u32, 7, 30, 90].iter().map(|d| (*d, if *d == 0 { tr("всё", "any").into() } else { tr_format!("{d} дн", "{d} days", d = d) })).collect();
                                segmented(ui, &mut sub.max_age_days, &opts);
                            });
                        });
                        ui.add_space(6.0);
                    }
                    if let Some(i) = remove {
                        self.s.subscriptions.remove(i);
                    }
                    if let Some(i) = check {
                        self.check_subs(Some(i));
                    }
                };
                if let Some(frame) = ui_kit::SectionFrame::load("subscriptions") {
                    frame.show(ui, tr("каналы и плейлисты", "channels and playlists"), subscriptions);
                } else {
                    subscriptions(ui);
                }
                ui.add_space(12.0);
                grouped_card(ui, "subscription_checks", tr("проверка подписок", "subscription checks"), |ui| {
                    row(ui, tr("проверять при запуске программы", "check on startup"), "", |ui| {
                        toggle(ui, &mut self.s.subs_on_start);
                    });
                    divider(ui);
                    let exe = std::env::current_exe().unwrap_or_default().with_file_name("vgd.exe");
                    let cmd = format!("schtasks /create /tn \"Very Good Downloader\" /sc hourly /tr \"\\\"{}\\\" sync\"", exe.display());
                    row(ui, tr("проверять каждый час, даже без окна", "check hourly, even with the window closed"), "консольная vgd.exe sync проверяет подписки без окна. кнопка копирует команду для планировщика заданий windows: вставьте её в «командную строку» и нажмите enter. удалить задание: schtasks /delete /tn \"Very Good Downloader\"", |ui| {
                        if small_pill(ui, tr("скопировать команду", "copy command")).clicked() {
                            ui.ctx().copy_text(cmd.clone());
                            self.status = tr("команда скопирована — вставьте её в командную строку", "command copied — paste it into command prompt").into();
                        }
                    });
                });
                ui.add_space(20.0);
            });
        });
        if !same(&before, &self.s) {
            self.save_settings();
        }
    }

    // ---------- расширение ----------

    fn install_extension(&mut self, name: &'static str, browser: &Path, page: &str) {
        let dst = match vgd::appinfo::install_extension_files() {
            Ok(d) => d,
            Err(e) => {
                self.status = e;
                return;
            }
        };
        if let Ok(exe) = std::env::current_exe() {
            ipc::register_protocol(&exe); // чтобы кнопка в браузере могла открыть закрытую программу
        }
        // Chromium не открывает chrome://-страницы из внешних CLI-аргументов, поэтому
        // адрес страницы расширений — в буфер обмена: пользователь вставит его сам.
        if let Ok(mut c) = arboard::Clipboard::new() {
            let _ = c.set_text(page);
        }
        let _ = std::process::Command::new(browser).arg(page).spawn();
        // Проводник на уровень выше, с выделенной папкой extension — её сразу видно и можно перетащить.
        reveal(&dst);
        self.status = tr_format!("адрес {page} в буфере обмена — вставьте его в адресную строку браузера, включите «режим разработчика» и перетащите папку extension (путь — кнопкой «папка»)", "copied {page}. paste it into your browser’s address bar, turn on developer mode, and drag in the extension folder. click \"folder\" to get its path."
        )
        .into();
        self.ext_steps = Some(name);
    }

    /// Firefox ставит только подписанные Mozilla расширения: открываем .xpi — Firefox сам спросит «Добавить?».
    fn install_firefox(&mut self, browser: &Path) {
        let Some(xpi) = vgd::appinfo::firefox_xpi() else {
            self.status =
                tr("расширение для firefox не найдено рядом с программой — переустановите программу", "firefox extension not found next to the app — reinstall the app")
                    .into();
            return;
        };
        if let Ok(exe) = std::env::current_exe() {
            ipc::register_protocol(&exe);
        }
        let _ = std::process::Command::new(browser).arg(&xpi).spawn();
        self.ext_steps = Some("Firefox");
    }

    // ---------- журнал ----------

    fn ui_log(&mut self, ui: &mut egui::Ui) {
        // Раскраска строк журнала — как было у прежнего Label-рендера (1-в-1 по цветам).
        fn line_color(line: &str) -> Color32 {
            // Журнал двуязычный: строка могла быть написана до переключения языка
            // или прийти из ядра на другом языке. Красным — ошибки обоих языков,
            // жёлтым — предупреждения обоих.
            let line = line.trim_start();
            let lower = line.to_lowercase();
            if line.starts_with("Ошибка") || lower.starts_with("error") {
                pal().err
            } else if line.starts_with("Внимание")
                || line.starts_with("Предупреждение")
                || lower.starts_with("warning")
            {
                pal().warn
            } else if line.starts_with("Скачано")
                || line.starts_with("Готово")
                || lower.starts_with("downloaded")
                || lower.starts_with("done")
            {
                pal().text
            } else {
                pal().muted
            }
        }
        // Строка → сегменты (текст, совпало_с_запросом): поиск без учёта регистра, посимвольно.
        fn split_segments<'a>(line: &'a str, q: &[char]) -> Vec<(&'a str, bool)> {
            if q.is_empty() || line.is_empty() {
                return vec![(line, false)];
            }
            let chars: Vec<(usize, char)> = line.char_indices().collect();
            let byte_at = |ci: usize| chars.get(ci).map(|(b, _)| *b).unwrap_or(line.len());
            let lower = |c: char| c.to_lowercase().collect::<Vec<_>>();
            let mut segs = Vec::new();
            let mut start = 0usize;
            let mut i = 0usize;
            while i + q.len() <= chars.len() {
                let hit = (0..q.len()).all(|k| lower(chars[i + k].1) == lower(q[k]));
                if hit {
                    if start < i {
                        segs.push((&line[byte_at(start)..byte_at(i)], false));
                    }
                    segs.push((&line[byte_at(i)..byte_at(i + q.len())], true));
                    i += q.len();
                    start = i;
                } else {
                    i += 1;
                }
            }
            if start < chars.len() {
                segs.push((&line[byte_at(start)..], false));
            }
            if segs.is_empty() {
                segs.push((line, false));
            }
            segs
        }
        // LayoutJob единственного TextEdit: цвета строк + фон совпадений из поиска.
        fn build_cache(lines: &[&str], query: &str) -> egui::text::LayoutJob {
            let p = pal();
            let font = FontId::monospace(12.0);
            let find_bg = p.surface.lerp_to_gamma(p.accent, 0.30);
            let q: Vec<char> = query.chars().collect();
            let mut job = egui::text::LayoutJob::default();
            job.wrap.break_anywhere = true;
            for (idx, line) in lines.iter().enumerate() {
                let color = line_color(line);
                for (seg, hit) in split_segments(line, &q) {
                    job.append(
                        seg,
                        0.0,
                        egui::TextFormat {
                            font_id: font.clone(),
                            color,
                            background: if hit { find_bg } else { Color32::TRANSPARENT },
                            ..Default::default()
                        },
                    );
                }
                if idx + 1 < lines.len() {
                    job.append(
                        "\n",
                        0.0,
                        egui::TextFormat {
                            font_id: font.clone(),
                            color,
                            ..Default::default()
                        },
                    );
                }
            }
            job
        }
        // Выделенный фрагмент текста по диапазону курсоров (индексы — символы).
        fn selected_text(text: &str, range: &egui::text_selection::CCursorRange) -> Option<String> {
            let pa: usize = range.primary.index.into();
            let sa: usize = range.secondary.index.into();
            let (a, b) = (pa.min(sa), pa.max(sa));
            if a == b {
                return None;
            }
            Some(text.chars().skip(a).take(b - a).collect())
        }

        centered(ui, |ui| {
            let spacing = ui_kit::Spacing::current();
            ui.add_space(spacing.xl);
            ui_kit::PageHeader::new(tr("журнал", "log")).show(ui, |_| {});
            let query = self.log_find.trim().to_lowercase();
            let found = if query.is_empty() {
                self.log.len()
            } else {
                self.log
                    .iter()
                    .filter(|l| l.to_lowercase().contains(&query))
                    .count()
            };
            ui.add_space(spacing.lg);
            let field = ui_kit::SearchBar::new(
                egui::Id::unique("log-search"),
                &mut self.log_find,
                tr("поиск в журнале — ctrl+f", "search log — ctrl+f"),
            )
            .show(ui)
            .response;
            if std::mem::take(&mut self.log_find_focus) {
                field.request_focus();
            }
            // Esc в поле поиска — сбросить его.
            if field.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.log_find.clear();
            }
            ui.add_space(spacing.sm);

            // Единый стабильный Id текста журнала: выделение живёт в состоянии TextEdit
            // и не зависит от виртуализации строк при скролле/новых событиях.
            let log_id = ui.make_persistent_id("log-text");
            if self
                .log_cache_key
                .as_ref()
                .map(|(_, q, _)| q != &query)
                .unwrap_or(false)
            {
                // Новый запрос — выделение в старом тексте больше не про тот фрагмент.
                egui::text_edit::TextEditState::default().store(ui.ctx(), log_id);
                self.log_cache_key = None;
            }

            let frame = ui_kit::SectionFrame::load("log");
            let framed = frame.is_some();
            let mut contents = |ui: &mut egui::Ui| {
                if self.log.is_empty() {
                    let height = dens(52.0);
                    let (outer_rect, _) =
                        ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
                    let mut outer_ui = ui.new_child(egui::UiBuilder::new().max_rect(outer_rect));
                    egui::Frame::new()
                        .fill(pal().surface)
                        .corner_radius(rad(12))
                        .inner_margin(Margin::symmetric(16, 0))
                        .show(&mut outer_ui, |ui| {
                            ui.allocate_ui_with_layout(
                                Vec2::new(ui.available_width(), height),
                                Layout::left_to_right(Align::Center),
                                |ui| {
                                    ui.label(ui_kit::caption(
                                        tr("пока пусто — здесь появятся события и ошибки загрузки", "nothing yet — download activity and errors will show up here"),
                                        ui_kit::CaptionTone::Muted,
                                    ));
                                },
                            );
                        });
                    return;
                }

                let header_h = dens(36.0);
                let divider_h = dens(1.0);
                let max_content_h =
                    (ui.available_height() - spacing.xl - header_h - divider_h).max(dens(80.0));
                let row_h = ui.fonts_mut(|fonts| fonts.row_height(&FontId::monospace(12.0)));
                let content_h = if found == 0 {
                    dens(80.0)
                } else {
                    (found as f32 * (row_h + ui.spacing().item_spacing.y) + dens(28.0))
                        .clamp(dens(80.0), max_content_h)
                };
                let total_h = header_h + divider_h + content_h;
                let (outer_rect, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), total_h), Sense::hover());
                let mut outer_ui = ui.new_child(egui::UiBuilder::new().max_rect(outer_rect));
                egui::Frame::new()
                    .fill(pal().surface)
                    .stroke(if framed { Stroke::NONE } else { Stroke::new(1.0, pal().divider) })
                    .corner_radius(rad(12))
                    .inner_margin(Margin::ZERO)
                    .show(&mut outer_ui, |ui| {
                        egui::Frame::new()
                            .inner_margin(Margin::symmetric(14, 0))
                            .show(ui, |ui| {
                                ui.allocate_ui_with_layout(
                                    Vec2::new(ui.available_width(), header_h),
                                    Layout::left_to_right(Align::Center),
                                    |ui| {
                                        let count = if query.is_empty() {
                                            tr_format!("строк: {}", "lines: {}", found)
                                        } else {
                                            tr_format!("найдено: {}", "found: {}", found)
                                        };
                                        ui.label(
                                            ui_kit::caption(count, ui_kit::CaptionTone::Muted).color(
                                                if found > 0 { pal().muted } else { pal().warn },
                                            ),
                                        );
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            ui.spacing_mut().item_spacing.x = spacing.sm;
                                            if small_pill(ui, tr("очистить", "clear")).clicked() {
                                                self.log.clear();
                                                self.log_cache_text.clear();
                                                self.log_cache_job =
                                                    Arc::new(egui::text::LayoutJob::default());
                                                self.log_cache_key = None;
                                                self.log_stick = true;
                                                egui::text_edit::TextEditState::default()
                                                    .store(ui.ctx(), log_id);
                                            }
                                            // С выделением копируется выделенное, без — весь видимый журнал.
                                            if small_pill(ui, tr("копировать", "copy")).clicked() {
                                                let selected = egui::text_edit::TextEditState::load(
                                                    ui.ctx(),
                                                    log_id,
                                                )
                                                .and_then(|st| st.cursor.char_range())
                                                .and_then(|r| selected_text(&self.log_cache_text, &r));
                                                match selected {
                                                    Some(t) => {
                                                        ui.ctx().copy_text(t);
                                                        self.status = tr("скопировано выделенное", "selection copied").into();
                                                    }
                                                    None => {
                                                        let lines: Vec<&str> = self
                                                            .log
                                                            .iter()
                                                            .filter(|l| {
                                                                query.is_empty()
                                                                    || l.to_lowercase().contains(&query)
                                                            })
                                                            .map(String::as_str)
                                                            .collect();
                                                        ui.ctx().copy_text(lines.join("\n"));
                                                        self.status = tr("скопировано", "copied").into();
                                                    }
                                                }
                                            }
                                        });
                                    },
                                );
                            });
                        ui_kit::SettingCard::divider(ui);
                        let (content_rect, _) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), content_h),
                            Sense::hover(),
                        );
                        let mut content_ui =
                            ui.new_child(egui::UiBuilder::new().max_rect(content_rect));
                        egui::Frame::new()
                            .inner_margin(14)
                            .show(&mut content_ui, |ui| {
                                ui.set_min_size(ui.available_size());
                                if found == 0 {
                                    egui::ScrollArea::vertical()
                                        .id_salt("log")
                                        .auto_shrink([false, false])
                                        .stick_to_bottom(true)
                                        .show_auto(ui, |ui| {
                                            ui.label(ui_kit::caption(
                                                tr("ничего не найдено", "no matches"),
                                                ui_kit::CaptionTone::Muted,
                                            ));
                                        });
                                } else {
                                    // Кэш текста и раскраски: пересборка только при новых строках,
                                    // смене запроса или ширины области.
                                    let width = ui.available_width();
                                    let key = (self.log.len(), query.clone(), width.to_bits());
                                    if self.log_cache_key.as_ref() != Some(&key) {
                                        let lines: Vec<&str> = self
                                            .log
                                            .iter()
                                            .filter(|l| {
                                                query.is_empty() || l.to_lowercase().contains(&query)
                                            })
                                            .map(String::as_str)
                                            .collect();
                                        let job = build_cache(&lines, &query);
                                        self.log_cache_text = job.text.clone();
                                        self.log_cache_job = Arc::new(job);
                                        self.log_cache_key = Some(key);
                                    }
                                    // Автоскролл вниз — только пока пользователь не выделил текст,
                                    // не зажал ЛКМ и сам не отмотал журнал вверх от дна.
                                    let pointer_down = ui.input(|i| i.pointer.primary_down());
                                    let has_selection =
                                        egui::text_edit::TextEditState::load(ui.ctx(), log_id)
                                            .and_then(|st| st.cursor.char_range())
                                            .is_some_and(|r| r.primary.index != r.secondary.index);
                                    let stick = self.log_stick && !pointer_down && !has_selection;
                                    let text_slice: &str = &self.log_cache_text;
                                    let job = self.log_cache_job.clone();
                                    let out = egui::ScrollArea::vertical()
                                        .id_salt("log")
                                        .auto_shrink([false, false])
                                        .stick_to_bottom(stick)
                                        .show_auto(ui, |ui| {
                                            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                                                ui.set_min_size(ui.available_size());
                                                ui.set_width(ui.available_width());
                                                let mut slice: &str = text_slice;
                                                let mut layouter = |ui: &egui::Ui,
                                                                    _buf: &dyn egui::TextBuffer,
                                                                    wrap_width: f32| {
                                                    let mut j = (*job).clone();
                                                    j.wrap.max_width = wrap_width;
                                                    ui.fonts_mut(|f| f.layout_job(j))
                                                };
                                                ui.add(
                                                    egui::TextEdit::multiline(&mut slice)
                                                        .id(log_id)
                                                        .interactive(true)
                                                        .frame(egui::Frame::NONE)
                                                        .margin(Margin::ZERO)
                                                        .desired_width(ui.available_width())
                                                        .desired_rows(1)
                                                        .layouter(&mut layouter),
                                                );
                                            });
                                        });
                                    // Состояние «у дна» на следующий кадр: новые фоновые строки
                                    // не должны сдёргивать экран, пока идёт выделение/чтение вверх.
                                    let st = &out.state;
                                    let viewport_h = out.inner_rect.height();
                                    let at_bottom = out.content_size.y <= viewport_h
                                        || ((out.content_size.y - viewport_h).max(0.0)
                                            - st.clamped_offset().y)
                                            .abs()
                                            < 2.0;
                                    let sel_after =
                                        egui::text_edit::TextEditState::load(ui.ctx(), log_id)
                                            .and_then(|s| s.cursor.char_range())
                                            .is_some_and(|r| r.primary.index != r.secondary.index);
                                    let down_after = ui.input(|i| i.pointer.primary_down());
                                    self.log_stick = at_bottom && !sel_after && !down_after;
                                }
                            });
                    });
            };
            if let Some(frame) = frame {
                frame.show(ui, tr("события загрузки", "download activity"), contents);
            } else {
                contents(ui);
            }
        });
    }

    // ---------- окна поверх ----------

    fn ui_sort_plan(&mut self, ctx: &egui::Context) {
        let Some(plan) = &self.sort_plan else { return };
        let mut close = false;
        let mut go = false;
        egui::Modal::new(egui::Id::unique("sortplan")).show(ctx, |ui| {
            ui.set_width(760.0);
            ui.label(heading(
                &tr_format!("разложить {} файл(ов)?", "organize {} file(s)?", plan.len()),
                18.0,
            ));
            ui.add_space(4.0);
            ui.label(
                RichText::new(tr("сначала посмотрите, куда что переедет", "preview the moves, then confirm"))
                    .size(12.0)
                    .color(pal().muted),
            );
            ui.add_space(10.0);
            egui::Frame::new()
                .fill(pal().bg)
                .corner_radius(rad(10))
                .inner_margin(10)
                .show(ui, |ui| {
                    egui::ScrollArea::both()
                        .max_height(360.0)
                        .auto_shrink([false, true])
                        .show_auto(ui, |ui| {
                            for (src, dst) in plan {
                                let rel = dst
                                    .parent()
                                    .and_then(|p| p.strip_prefix(&self.sort_root).ok())
                                    .map(|p| p.display().to_string())
                                    .unwrap_or_default();
                                let name = src
                                    .file_name()
                                    .map(|n| n.to_string_lossy().into_owned())
                                    .unwrap_or_default();
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(rel).size(12.0).color(pal().text));
                                    ui.label(
                                        RichText::new(format!("←  {name}"))
                                            .size(12.0)
                                            .color(pal().muted),
                                    );
                                });
                            }
                        });
                });
            ui.add_space(12.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if pill(ui, None, tr("переместить", "move"), true, true).clicked() {
                    go = true;
                }
                if pill(ui, None, tr("отмена", "cancel"), false, true).clicked() {
                    close = true;
                }
            });
        });
        if go {
            let plan = self.sort_plan.take().unwrap_or_default();
            let tx = self.tx.clone();
            let n = apply_plan(&plan, &|m| {
                let _ = tx.send(Event::Log(m));
            });
            self.status = tr_format!("разложено файлов: {n}", "files organized: {n}");
        } else if close {
            self.sort_plan = None;
        }
    }

    /// Редактор категорий: название (= папка) и слова, по которым видео туда попадает.
    fn ui_topics(&mut self, ctx: &egui::Context) {
        let Some(rows) = self.topics_edit.as_mut() else {
            return;
        };
        let mut close = false;
        let mut save = false;
        let mut remove = None;
        let mut up = None;
        egui::Modal::new(egui::Id::unique("topics")).show(ctx, |ui| {
            ui.set_width(620.0);
            ui.label(heading(tr("категории", "categories"), 18.0));
            ui.add_space(4.0);
            ui.add(egui::Label::new(RichText::new(
                "категория — это папка в папке загрузок. видео попадает в неё, если в названии, тегах, нике канала или плейлисте есть её слова. \
                 при равенстве выигрывает категория выше. ничего не подошло — рубрика youtube (игры, музыка…) или «разное».",
            ).size(12.0).color(pal().muted)).wrap());
            ui.add_space(10.0);
            egui::ScrollArea::vertical().max_height(380.0).auto_shrink([false, true]).show_auto(ui, |ui| {
                for (i, (_, name, words)) in rows.iter_mut().enumerate() {
                    egui::Frame::new().fill(pal().surface).corner_radius(rad(10)).inner_margin(Margin::symmetric(10, 8)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(name).hint_text(tr("название", "name")).desired_width(200.0));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if icon_button(ui, I_CLOSE, tr("удалить категорию", "remove category")).clicked() {
                                    remove = Some(i);
                                }
                                if i > 0 && small_pill(ui, tr("выше", "move up")).clicked() {
                                    up = Some(i);
                                }
                            });
                        });
                        ui.add(
                            egui::TextEdit::multiline(words)
                                .hint_text(tr("слова через запятую: edit, эдит, amv", "comma-separated words: edit, amv"))
                                .desired_rows(2)
                                .desired_width(f32::INFINITY),
                        );
                    });
                    ui.add_space(6.0);
                }
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if small_pill(ui, tr("+ категория", "+ category")).clicked() {
                    rows.push((String::new(), String::new(), String::new()));
                }
                if small_pill(ui, tr("стандартные", "defaults")).on_hover_text(tr("вернуть категории, которые были при установке", "restore the categories that shipped with the app")).clicked() {
                    *rows = default_topics().into_iter().map(|(n, w)| (String::new(), n, w.join(", "))).collect();
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if pill(ui, None, tr("сохранить", "save"), true, true).clicked() {
                        save = true;
                    }
                    if pill(ui, None, tr("отмена", "cancel"), false, true).clicked() {
                        close = true;
                    }
                });
            });
        });
        if let Some(i) = remove {
            rows.remove(i);
        }
        if let Some(i) = up {
            rows.swap(i, i - 1);
        }
        if save {
            if let Some(rows) = self.topics_edit.take() {
                self.save_topics_edit(rows);
            }
        } else if close {
            self.topics_edit = None;
        }
    }

    fn ui_confirm_exit(&mut self, ctx: &egui::Context) {
        if !self.confirm_exit {
            return;
        }
        egui::Modal::new(egui::Id::unique("exit")).show(ctx, |ui| {
            ui.set_width(340.0);
            ui.label(heading(tr("идёт загрузка", "download in progress"), 18.0));
            ui.add_space(4.0);
            ui.add(
                egui::Label::new(
                    RichText::new(tr("прервать её и выйти? уже скачанное сохранится, остальное докачается при следующем запуске.", "stop the download and quit? any progress is saved, and the download resumes the next time you open the app."))
                        .size(12.5)
                        .color(pal().muted),
                )
                .wrap(),
            );
            ui.add_space(14.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if pill(ui, None, tr("выйти", "quit"), true, true).clicked() {
                    self.q.stop_all();
                    self.exiting = true;
                    self.confirm_exit = false;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                if pill(ui, None, tr("остаться", "stay"), false, true).clicked() {
                    self.confirm_exit = false;
                }
            });
        });
    }
}

impl App {
    /// Показать окно из трея.
    fn show_window(&mut self, ctx: &egui::Context) {
        self.hidden = false;
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    }
}

/// Значок в трее: щелчок — открыть окно; меню — «Открыть», «Выход».
fn make_tray(
    ctx: &egui::Context,
) -> (
    Option<TrayIcon>,
    Receiver<TrayIconEvent>,
    Receiver<MenuEvent>,
    MenuId,
    MenuId,
) {
    let (ttx, trx) = channel();
    let (mtx, mrx) = channel();
    let c1 = ctx.clone();
    TrayIconEvent::set_event_handler(Some(move |e| {
        let _ = ttx.send(e);
        c1.request_repaint();
    }));
    let c2 = ctx.clone();
    MenuEvent::set_event_handler(Some(move |e| {
        let _ = mtx.send(e);
        c2.request_repaint();
    }));
    let open = MenuItem::new(tr("Открыть", "Open"), true, None);
    let quit = MenuItem::new(tr("Выход", "Quit"), true, None);
    let menu = Menu::new();
    let _ = menu.append(&open);
    let _ = menu.append(&quit);
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../../../app.png"))
        .ok()
        .and_then(|ic| tray_icon::Icon::from_rgba(ic.rgba, ic.width, ic.height).ok());
    let mut b = TrayIconBuilder::new()
        .with_tooltip(APP_NAME)
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false);
    if let Some(i) = icon {
        b = b.with_icon(i);
    }
    (
        b.build().ok(),
        trx,
        mrx,
        open.id().clone(),
        quit.id().clone(),
    )
}

impl eframe::App for App {
    fn raw_input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        autoscroll::input(ctx, input);
    }

    /// Вызывается и когда окно спрятано в трей — здесь обрабатываем щелчки по значку.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        while let Ok(e) = self.tray_rx.try_recv() {
            match e {
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
                | TrayIconEvent::DoubleClick { .. } => self.show_window(ctx),
                _ => {}
            }
        }
        while let Ok(e) = self.menu_rx.try_recv() {
            if e.id == self.tray_open {
                self.show_window(ctx);
            } else if e.id == self.tray_quit {
                self.show_window(ctx);
                self.exiting = true;
                self.q.stop_all();
                self.save_settings();
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        // Запуск в фоне: eframe показывает окно после первого кадра — прячем обратно.
        if self.hidden && self.hide_frames < 4 {
            self.hide_frames += 1;
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            ctx.request_repaint();
        }
        // Окно впервые показывается после запуска в фоне — с края экрана в центр.
        if self.offscreen && !self.hidden {
            self.offscreen = false;
            let (monitor, rect) =
                ctx.input(|i| (i.viewport().monitor_size, i.viewport().outer_rect));
            if let (Some(m), Some(r)) = (monitor, rect) {
                let pos = egui::pos2(
                    ((m.x - r.width()) / 2.0).max(0.0),
                    ((m.y - r.height()) / 2.0).max(0.0),
                );
                ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos));
            } else {
                ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(
                    120.0, 80.0,
                )));
            }
        }
        // Подписки — и при запуске в фоне, когда окно ещё не показано.
        if !self.subs_started {
            self.subs_started = true;
            if self.s.subs_on_start && !self.s.subscriptions.is_empty() {
                self.check_subs(None);
            }
        }
        // Обновления — и в фоне: найдётся новая версия, пока окно в трее, — скажет уведомление.
        self.update_start();
        self.update_tick();
        if self.hidden {
            self.handle_events(ctx);
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // Масштаб: свой из настроек, а с «подстраивать под окно» — ещё и по ширине окна.
        self.pending_zoom = None;
        let want = if self.s.auto_scale {
            let zf = ctx.zoom_factor();
            let raw_w = ctx.input(|i| {
                let native = i
                    .viewport()
                    .native_pixels_per_point
                    .unwrap_or(i.pixels_per_point / zf);
                i.viewport_rect().width() * i.pixels_per_point / native.max(0.1)
            });
            auto_zoom(self.s.ui_scale, raw_w)
        } else {
            self.s.ui_scale.clamp(0.5, 3.0)
        };
        if (ctx.zoom_factor() - want).abs() > 0.001 {
            ctx.set_zoom_factor(want);
        }
        self.handle_events(&ctx);
        if let Some(id) = self.start_disco.take() {
            self.open_disco(&ctx, tr("исполнитель", "artist").into(), String::new(), move || Ok(id));
        }
        self.ui_disco(&ctx);
        if self.s.clipboard_watch {
            let now = ctx.input(|i| i.time);
            if now - self.clip_at > 1.0 {
                self.clip_at = now;
                if let Some(t) = arboard::Clipboard::new()
                    .ok()
                    .and_then(|mut c| c.get_text().ok())
                {
                    let t = t.trim().to_string();
                    if t != self.clip_last {
                        let first = self.clip_last.is_empty();
                        self.clip_last = t.clone();
                        // То, что было в буфере ещё до запуска, не предлагаем.
                        if !first
                            && supported_link(&t)
                            && !self.q.jobs.iter().any(|j| j.url == t)
                            && self.urls.trim() != t
                        {
                            self.clip_offer = Some(t);
                        }
                    }
                }
            }
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
        }
        match ipc::extension_version() {
            Some(v) if v != self.s.ext_version => {
                self.s.ext_version = v;
                self.ext_steps = None;
                self.ext_wizard = false;
                self.save_settings();
            }
            Some(_) => {}
            // Ждём, пока расширение отзовётся (после установки в браузере) — без лишней нагрузки.
            None => ctx.request_repaint_after(std::time::Duration::from_secs(2)),
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            // Размер окна в «обычных» точках (без масштаба интерфейса) — чтобы открыть таким же.
            if let Some(r) = ctx.input(|i| i.viewport().inner_rect) {
                let z = ctx.zoom_factor();
                self.s.win_w = (r.width() * z).round();
                self.s.win_h = (r.height() * z).round();
            }
            self.save_settings();
            // Крестик при включённом трее — окно прячется к часам, программа и загрузки продолжают работать
            // (как у Telegram, Discord). Совсем выйти — правой кнопкой по значку → «выход».
            if self.s.tray && self._tray.is_some() && !self.exiting {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                self.hidden = true;
            } else if self.busy() && !self.exiting {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.confirm_exit = true;
            }
        }
        if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::Enter)) {
            self.add_and_start(&ctx);
        }
        // Ctrl+F с любой страницы — журнал с курсором в поиске.
        if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::F)) {
            self.page = Page::Log;
            self.log_find_focus = true;
        }

        // Навигация: слева (как раньше) или полосой сверху/снизу — по теме.
        let nav_frame = egui::Frame::new()
            .fill(pal().sidebar)
            .stroke(Stroke::new(1.0, pal().sidebar_line));
        match pal().lay.nav {
            1 => {
                egui::Panel::top("nav_top")
                    .exact_size(dens(50.0))
                    .resizable(false)
                    .frame(nav_frame)
                    .show(ui, |ui| self.ui_navbar(ui));
            }
            2 => {
                egui::Panel::bottom("nav_bottom")
                    .exact_size(dens(54.0))
                    .resizable(false)
                    .frame(nav_frame)
                    .show(ui, |ui| self.ui_navbar(ui));
            }
            _ => {
                let nav_width = ui_kit::nav_safe_width(
                    ui,
                    pal().lay.nav_width,
                    &[tr("скачать", "download"), tr("подписки", "subs"), tr("настройки", "settings"), tr("журнал", "log")],
                );
                egui::Panel::left("nav")
                    .exact_size(nav_width)
                    .resizable(false)
                    .frame(nav_frame)
                    .show(ui, |ui| self.ui_sidebar(ui));
            }
        }
        egui::CentralPanel::default_margins()
            .frame(egui::Frame::new().fill(pal().bg))
            .show(ui, |ui| {
                paint_background(ui);
                match self.page {
                    Page::Download => self.ui_download(ui),
                    Page::Settings => self.ui_settings(ui),
                    Page::Subs => self.ui_subs(ui),
                    Page::Log => self.ui_log(ui),
                }
            });

        self.ui_sort_plan(&ctx);
        self.ui_topics(&ctx);
        self.ui_confirm_exit(&ctx);
        self.ui_update_ask(&ctx);
        // Шпаргалка по источникам — модальное окно поверх всего (вызовы с главного экрана).
        if self.guide_open {
            if let music_guide::GuideIntent::GoAccounts(src) =
                music_guide::show_modal(&ctx, &self.s, &mut self.guide_open)
            {
                self.guide_open = false;
                self.page = Page::Settings;
                self.open_account_source(src);
            }
        }
        autoscroll::finish(&ctx);
        self.watch_theme_file(&ctx);
        if self.busy() || self.side_task {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
    }
}

// ---------- элементы интерфейса ----------

/// «…\Videos\Very Good Downloader» — две последние части пути.
fn short_dir(dir: &str) -> String {
    let comps: Vec<String> = Path::new(dir)
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    if comps.len() <= 2 {
        return dir.to_string();
    }
    format!("…\\{}", comps[comps.len() - 2..].join("\\"))
}

fn same(a: &Settings, b: &Settings) -> bool {
    serde_json::to_string(a).ok() == serde_json::to_string(b).ok()
}

/// Масштаб по ширине окна (`raw_w` — ширина в точках без масштаба интерфейса).
/// Уже, чем нужно странице, — мельче, чтобы ничего не обрезалось; шире обычного (развёрнуто на весь экран) —
/// крупнее, до +50%. Шаг 5%: при перетаскивании края шрифты не перерисовываются на каждом пикселе.
fn auto_zoom(scale: f32, raw_w: f32) -> f32 {
    // Столько точек нужно странице целиком (меню слева + колонка), и с какой ширины интерфейс начинает расти.
    const FIT: f32 = 700.0;
    const WIDE: f32 = 1150.0;
    let base = scale.clamp(0.5, 3.0);
    let z = if raw_w <= 0.0 {
        base
    } else if raw_w < FIT * base {
        raw_w / FIT
    } else if raw_w > WIDE * base {
        base * (raw_w / (WIDE * base)).sqrt().min(1.5)
    } else {
        base
    };
    ((z * 20.0).round() / 20.0).clamp(0.5, 3.0)
}

/// Обложка (или кружок-фото у исполнителя); пока грузится — серый квадрат.
fn cover_img(ui: &mut egui::Ui, tex: Option<&egui::TextureHandle>, size: f32, round: bool) {
    let r = if round { (size / 2.0) as u8 } else { rad(6) };
    match tex {
        Some(t) => {
            ui.add(
                egui::Image::new(t)
                    .fit_to_exact_size(Vec2::splat(size))
                    .corner_radius(r),
            );
        }
        None => {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
            ui.painter().rect_filled(rect, r, pal().surface_hi);
        }
    }
}

/// Переключатель-фильтр: включён — светлый, выключен — контур.
fn chip(ui: &mut egui::Ui, text: &str, on: bool) -> egui::Response {
    let font = FontId::monospace(12.0);
    let size = text_size(ui, text, &font) + Vec2::new(20.0, 10.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let (fill, color) = if on {
        (pal().text, pal().bg)
    } else {
        (
            Color32::TRANSPARENT,
            if resp.hovered() {
                pal().text
            } else {
                pal().muted
            },
        )
    };
    ui.painter().rect_filled(rect, btn_rad(10), fill);
    if !on {
        ui.painter().rect_stroke(
            rect,
            btn_rad(10),
            Stroke::new(1.0, pal().border),
            StrokeKind::Inside,
        );
    }
    ui.painter()
        .text(rect.center(), Align2::CENTER_CENTER, text, font, color);
    resp
}

/// Колонка по центру шириной до layout.column из темы.
fn centered(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    let avail = ui.available_width();
    let w = (avail - 40.0).min(pal().lay.column);
    let side = ((avail - w) / 2.0).max(0.0);
    ui.horizontal_top(|ui| {
        ui.add_space(side);
        ui.vertical(|ui| {
            ui.set_width(w);
            add(ui);
        });
    });
}

/// Что даёт вход в сервис (из ядра — одно описание для ПК и телефона).
fn acc_gives(key: &str) -> &'static str {
    vgd::accounts::account_gives(key)
}

/// Страница сервиса, где после входа видны свои плейлисты и избранное.
fn list_site(key: &str) -> &'static str {
    match key {
        "spotify" => "https://open.spotify.com/collection/tracks",
        "deezer" => "https://www.deezer.com/",
        "tidal" => "https://listen.tidal.com/",
        "qobuz" => "https://play.qobuz.com/",
        "zvuk" => "https://zvuk.com/",
        _ => "https://splice.com/sounds",
    }
}

fn hint(ui: &mut egui::Ui, text: &str) {
    ui.add_space(6.0);
    ui.add(egui::Label::new(RichText::new(text).size(12.0).color(pal().muted)).wrap());
}

fn text_size(ui: &egui::Ui, text: &str, font: &FontId) -> Vec2 {
    ui.painter()
        .layout_no_wrap(text.to_string(), font.clone(), pal().text)
        .size()
}

/// Сегментный переключатель: прежние размеры, спокойная раскраска ui_kit.
fn segmented<T: PartialEq + Clone>(ui: &mut egui::Ui, value: &mut T, opts: &[(T, String)]) -> bool {
    ui_kit::legacy_segmented(ui, value, opts)
}

/// Сегментный переключатель с подсказкой на каждом пункте (музыкальные пресеты).
fn segmented_tips<T: PartialEq + Clone>(
    ui: &mut egui::Ui,
    value: &mut T,
    opts: &[(T, String, &str)],
) -> bool {
    ui_kit::legacy_segmented_tips(ui, value, opts)
}

/// Ширина сегментного переключателя (формула `ui_kit::segmented_renderer`) — для резервов
/// под правые кнопки, чтобы сегменты и кнопки не налезали друг на друга при узком окне.
fn segmented_width(ui: &egui::Ui, labels: &[&str], font_size: f32, legacy: bool) -> f32 {
    let font = FontId::monospace(font_size);
    let seg_pad_x = if legacy {
        12.0 * pal().lay.padding
    } else {
        pad(10.0)
    };
    let sum: f32 = labels
        .iter()
        .map(|l| (text_size(ui, l, &font).x + 2.0 * seg_pad_x).max(48.0))
        .sum();
    sum + 2.0 * labels.len().saturating_sub(1) as f32 + 6.0
}

/// Суммарная ширина правого блока кнопок (пилюли + зазоры между ними).
#[allow(clippy::too_many_arguments)]
fn buttons_row_width(
    dl_w: f32,
    paste_w: f32,
    paste_icon_w: f32,
    folder_w: f32,
    chip_w: f32,
    gap: f32,
    chip_on: bool,
    folder_on: bool,
    paste_text: bool,
) -> f32 {
    let mut ws = vec![dl_w, if paste_text { paste_w } else { paste_icon_w }];
    if folder_on {
        ws.push(folder_w);
    }
    if chip_on {
        ws.push(chip_w);
    }
    ws.iter().sum::<f32>() + ws.len().saturating_sub(1) as f32 * gap
}

// ---------- переключатель режима «видео | музыка» ----------

/// Пункты переключателя на текущем языке (значения вычисляются в рантайме).
fn mode_options() -> [(MainMode, &'static str); 2] {
    [
        (MainMode::Video, tr("видео", "video")),
        (MainMode::Music, tr("музыка", "music")),
    ]
}

/// Ширины пунктов переключателя режима и его полная ширина.
fn mode_switch_item_widths(ui: &egui::Ui) -> (Vec<f32>, f32) {
    let font = ui_kit::font(ui_kit::TextRole::Body);
    let pad_x = pad(14.0);
    let gap = ui_kit::Spacing::current().xs;
    let margin = dens(3.0);
    let items: Vec<f32> = mode_options()
        .iter()
        .map(|(_, label)| text_size(ui, label, &font).x + 2.0 * pad_x)
        .collect();
    let total = items.iter().sum::<f32>() + gap + 2.0 * margin;
    (items, total)
}

/// Ширина переключателя режима — резерв под Omnibox в общей горизонтальной строке.
fn mode_switch_width(ui: &egui::Ui) -> f32 {
    mode_switch_item_widths(ui).1
}

/// Переключатель «видео | музыка»: высота Omnibox (`Heights::hero`) и та же заливка `field`,
/// рамка и скругление, что у поля ввода, — оба элемента на одной горизонтальной оси.
/// Сегменты — как у SegmentedControl: выбран `surface_hi` c рамкой, покой — `muted`.
fn mode_switch(ui: &mut egui::Ui, value: &mut MainMode) -> bool {
    let hero = ui_kit::Heights::current().hero;
    let (items, total) = mode_switch_item_widths(ui);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(total, hero), Sense::hover());
    let field_r = if pal().lay.field_r >= 0.0 {
        pal().lay.field_r.round().clamp(0.0, 255.0) as u8
    } else {
        rad(12)
    };
    let margin = dens(3.0);
    let gap = ui_kit::Spacing::current().xs;
    let inner_h = hero - 2.0 * margin;
    let p = ui.painter();
    p.rect_filled(rect, field_r, pal().field);
    p.rect_stroke(
        rect,
        field_r,
        Stroke::new(1.0, pal().border),
        StrokeKind::Inside,
    );
    let body_font = ui_kit::font(ui_kit::TextRole::Body);
    let mut changed = false;
    let mut left = rect.left() + margin;
    for (i, ((mode, label), w)) in mode_options().iter().zip(items.iter()).enumerate() {
        let seg = egui::Rect::from_min_size(
            egui::pos2(left, rect.center().y - inner_h / 2.0),
            Vec2::new(*w, inner_h),
        );
        left += w + gap;
        let selected = *mode == *value;
        let tip = match mode {
            MainMode::Video => tr("видео и плейлисты: качество до 4k", "video and playlists: up to 4k"),
            MainMode::Music => tr("музыка: пресеты качества и каскад источников", "music: quality presets and source priority"),
        };
        let resp = ui
            .interact(seg, egui::Id::unique(("mode-switch", i)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(tip);
        if selected {
            ui.painter().rect_filled(seg, btn_rad(8), pal().surface_hi);
            ui.painter().rect_stroke(
                seg,
                btn_rad(8),
                Stroke::new(1.0, pal().border),
                StrokeKind::Inside,
            );
        }
        let color = if selected {
            pal().text_hover
        } else if resp.hovered() {
            pal().text
        } else {
            pal().muted
        };
        ui.painter().text(
            seg.center(),
            Align2::CENTER_CENTER,
            *label,
            body_font.clone(),
            color,
        );
        if resp.clicked() && !selected {
            *value = *mode;
            changed = true;
        }
    }
    changed
}

/// Карточка с несколькими строками настроек.
fn card(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    ui_kit::legacy_card(ui, add);
}

fn grouped_card(ui: &mut egui::Ui, id: &str, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    if let Some(frame) = ui_kit::SectionFrame::load(id) {
        frame.show(ui, title, add);
    } else {
        card(ui, add);
    }
}

fn divider(ui: &mut egui::Ui) {
    ui_kit::SettingCard::divider(ui);
}

/// Строка: подпись слева (подсказка при наведении через `ui_kit::HelpTip`),
/// элементы управления справа.
fn row(ui: &mut egui::Ui, label: &str, tip: &str, add: impl FnOnce(&mut egui::Ui)) {
    let group = SET_GROUP.with(|g| g.borrow().clone());
    SET_INDEX.with(|i| {
        if let Some(v) = i.borrow_mut().as_mut() {
            v.push((
                group.clone(),
                label.to_string(),
                tip.to_string(),
                String::new(),
            ));
        }
    });
    let r = if desktop_v2().and_then(|v| v.rows).is_some() {
        let row = ui_kit::SettingRow::new(label);
        if tip.is_empty() {
            row.show(ui, add)
        } else {
            row.help(tip).show(ui, add)
        }
    } else {
        let display_label = localized_display(label);
        ui.allocate_ui_with_layout(
            Vec2::new(ui.available_width(), dens(38.0)),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.set_min_height(dens(38.0));
                ui.label(RichText::new(display_label).size(13.0).color(pal().text));
                if !tip.is_empty() {
                    ui_kit::HelpTip::new(tip).show(ui);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), add);
            },
        )
    };
    // Пункт, выбранный в поиске по настройкам: прокрутить к нему и подсветить на пару секунд.
    let now = ui.input(|i| i.time);
    let hit = SET_JUMP.with(|j| {
        let mut j = j.borrow_mut();
        match j.as_mut() {
            Some((g, l, at, scrolled)) if *g == group && l == label => {
                let first = !*scrolled;
                *scrolled = true;
                let left = 2.2 - (now - *at);
                if left <= 0.0 {
                    *j = None;
                    None
                } else {
                    Some((first, left))
                }
            }
            _ => None,
        }
    });
    if let Some((first, left)) = hit {
        let rect = r.response.rect.expand2(Vec2::new(6.0, 1.0));
        if first {
            ui.scroll_to_rect(rect, Some(Align::Center));
        }
        let a = (left.min(1.0) * 0.55) as f32;
        ui.painter().rect_stroke(
            rect,
            rad(8),
            Stroke::new(1.5, pal().text.gamma_multiply(a.max(0.15))),
            StrokeKind::Outside,
        );
        ui.ctx().request_repaint();
    }
}

/// Переключатель-тумблер.
fn toggle(ui: &mut egui::Ui, value: &mut bool) -> bool {
    if let Some(style) = desktop_v2().and_then(|v| v.controls.and_then(|c| c.switch_style)) {
        return ui_kit::themed_toggle(ui, value, style);
    }
    if pal().lay.m3_switch {
        return toggle_m3(ui, value);
    }
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(36.0, 20.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let t = ui.ctx().animate_bool(resp.id, *value);
    let op = ui.opacity();
    let p = ui.painter();
    p.rect_filled(
        rect,
        rad(10),
        pal()
            .toggle_off
            .lerp_to_gamma(pal().accent, t)
            .gamma_multiply(op),
    );
    let x = egui::lerp(rect.left() + 10.0..=rect.right() - 10.0, t);
    p.circle_filled(
        egui::pos2(x, rect.center().y),
        7.0,
        pal()
            .knob_off
            .lerp_to_gamma(pal().knob_on, t)
            .gamma_multiply(op),
    );
    if resp.clicked() {
        *value = !*value;
        return true;
    }
    false
}

/// Тумблер в духе Material 3 Switch: выключен — рамка и маленький кружок, включён — залит акцентом, кружок больше.
fn toggle_m3(ui: &mut egui::Ui, value: &mut bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(44.0, 26.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let t = ui.ctx().animate_bool(resp.id, *value);
    let c = pal();
    let op = ui.opacity();
    let p = ui.painter();
    let r = rect.height() / 2.0;
    p.rect_filled(
        rect,
        r as u8,
        c.toggle_off.lerp_to_gamma(c.accent, t).gamma_multiply(op),
    );
    if t < 1.0 {
        p.rect_stroke(
            rect,
            r as u8,
            Stroke::new(2.0, c.knob_off.gamma_multiply((1.0 - t) * op)),
            StrokeKind::Inside,
        );
    }
    let x = egui::lerp(rect.left() + r..=rect.right() - r, t);
    let knob = egui::lerp(6.0..=9.5, t) + if resp.hovered() { 1.0 } else { 0.0 };
    p.circle_filled(
        egui::pos2(x, rect.center().y),
        knob,
        c.knob_off.lerp_to_gamma(c.knob_on, t).gamma_multiply(op),
    );
    if resp.clicked() {
        *value = !*value;
        return true;
    }
    false
}

fn small_pill(ui: &mut egui::Ui, text: &str) -> egui::Response {
    small_pill_enabled(ui, text, true)
}

/// Небольшая кнопка для строк настроек.
fn small_pill_enabled(ui: &mut egui::Ui, text: &str, enabled: bool) -> egui::Response {
    ui_kit::legacy_small_pill(ui, text, enabled)
}

/// Ширина кнопки pill() со значком.
fn pill_width(ui: &egui::Ui, text: &str) -> f32 {
    text_size(ui, text, &FontId::monospace(13.5)).x + 22.0 + pad(28.0)
}

/// Кнопка-«пилюля»: основная — светлая, остальные — тёмные.
fn pill(
    ui: &mut egui::Ui,
    icon: Option<char>,
    text: &str,
    primary: bool,
    enabled: bool,
) -> egui::Response {
    ui_kit::legacy_pill(ui, icon, text, primary, enabled)
}

/// Маленькая текстовая ссылка-кнопка.
fn link(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let r = ui.add(
        egui::Label::new(RichText::new(text).size(12.0).color(pal().muted)).sense(Sense::click()),
    );
    let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
    if r.hovered() {
        let y = r.rect.bottom();
        ui.painter().line_segment(
            [egui::pos2(r.rect.left(), y), egui::pos2(r.rect.right(), y)],
            Stroke::new(1.0, pal().muted),
        );
    }
    r
}

/// Значок без рамки (для карточек очереди).
fn icon_button(ui: &mut egui::Ui, icon: char, tip: &str) -> egui::Response {
    ui_kit::legacy_icon_button(ui, icon, tip)
}

/// Значок папки (в шрифте Segoe MDL2 он плохо читается на мелком размере).
fn paint_folder(p: &egui::Painter, c: egui::Pos2, color: Color32) {
    let stroke = Stroke::new(1.3, color);
    let body = egui::Rect::from_center_size(c + Vec2::new(0.0, 1.0), Vec2::new(13.0, 9.0));
    p.rect_stroke(body, 2, stroke, StrokeKind::Middle);
    let tab = egui::Rect::from_min_size(body.left_top() - Vec2::new(0.0, 2.5), Vec2::new(5.5, 2.5));
    p.rect_filled(tab, 1, color);
}

fn nav_row_width(ui: &egui::Ui, label: &str, labels: bool, font: &FontId) -> f32 {
    if labels {
        text_size(ui, label, font).x + 46.0
    } else {
        44.0
    }
}

/// Пункт навигации в строку: значок и подпись рядом (или только значок с подсказкой).
fn nav_row(
    ui: &mut egui::Ui,
    icon: char,
    nav_key: &str,
    label: &str,
    selected: bool,
    badge: Option<usize>,
    width: f32,
    labels: bool,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, dens(38.0)), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let resp = if labels {
        resp
    } else {
        resp.on_hover_text(label)
    };
    let p = ui.painter();
    if selected {
        p.rect_filled(rect, btn_rad(10), pal().surface_hi);
    } else if resp.hovered() {
        p.rect_filled(rect, btn_rad(10), pal().surface);
    }
    let fg = if selected || resp.hovered() {
        pal().text
    } else {
        pal().muted
    };
    let ifont = FontId::new(16.0, icons());
    let icon_center = if labels {
        egui::pos2(rect.left() + 20.0, rect.center().y + 1.0)
    } else {
        rect.center() + Vec2::new(0.0, 1.0)
    };
    let icon_rect = egui::Rect::from_center_size(icon_center, Vec2::splat(dens(18.0)));
    let painted = ui_kit::paint_nav_icon(ui, nav_key, icon_rect, fg);
    if labels {
        if !painted {
            p.text(icon_center, Align2::CENTER_CENTER, glyph(icon), ifont, fg);
        }
        p.text(
            egui::pos2(rect.left() + 36.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::monospace(12.0),
            fg,
        );
    } else if !painted {
        p.text(icon_center, Align2::CENTER_CENTER, glyph(icon), ifont, fg);
    }
    if let Some(n) = badge {
        let c = if labels {
            egui::pos2(rect.right() - 14.0, rect.center().y)
        } else {
            rect.right_top() + Vec2::new(-8.0, 8.0)
        };
        p.circle_filled(c, 8.0, pal().accent);
        p.text(
            c,
            Align2::CENTER_CENTER,
            n.min(99).to_string(),
            FontId::monospace(10.0),
            pal().on_accent,
        );
    }
    resp
}

/// Кратко о пресете: «1080p · до 24 fps · копия h.264 · mp3 320 · папка …».
fn preset_summary(v: &serde_json::Map<String, serde_json::Value>) -> String {
    let s = Settings::default().with_values(v);
    let mut parts = vec![height_short(s.max_height).to_string()];
    if s.max_fps > 0 {
        parts.push(tr_format!("до {} fps", "up to {} fps", s.max_fps));
    }
    if s.edit != "none" {
        let f = if s.edit == "prores" {
            "prores"
        } else {
            "h.264"
        };
        parts.push(if s.edit_replace {
            tr_format!("сразу в {f}", "straight to {f}")
        } else {
            tr_format!("копия {f}", "{f} copy")
        });
    }
    parts.push(tr_format!(
        "музыка: {}",
        "music: {}",
        if s.music_format == "best" {
            tr("как есть", "as is")
        } else {
            s.music_format.as_str()
        }
    ));
    if s.subs {
        parts.push(tr_format!("субтитры {}", "subtitles {}", s.sub_langs));
    }
    if s.sponsorblock {
        parts.push("sponsorblock".into());
    }
    if s.split_chapters {
        parts.push(tr("главы", "chapters").into());
    }
    parts.push(tr_format!("папка {}", "folder {}", s.out_dir));
    parts.join(" · ")
}

/// Пресет и свои настройки для ссылки: выбранное значение, совпадающее с пресетом/общими, не запоминается.
/// `next` — панель для следующих ссылок (без фрагмента и «только звук» — они выше).
fn opts_editor(ui: &mut egui::Ui, s: &Settings, o: &mut JobOpts, music: bool, next: bool) -> bool {
    let mut changed = false;
    let base = s.for_job(&JobOpts {
        preset: o.preset.clone(),
        ..Default::default()
    });
    let cur = s.for_job(o);
    let rows = |ui: &mut egui::Ui| {
        if !s.presets.is_empty() {
            row(ui, tr("пресет", "preset"), tr("набор настроек, сохранённый в «настройки → пресеты». «обычные» — текущие настройки программы.", "a settings set saved in «settings → presets». «general» — the app's current settings."), |ui| {
                let mut opts = vec![(String::new(), tr("обычные", "general").to_string())];
                opts.extend(s.presets.iter().map(|p| (p.name.clone(), p.name.to_lowercase())));
                let mut v = o.preset.clone();
                if segmented(ui, &mut v, &opts) {
                    o.preset = v;
                    o.over.clear();
                    changed = true;
                }
            });
            divider(ui);
        }
        let set = |o: &mut JobOpts, key: &str, v: serde_json::Value, base_v: serde_json::Value| {
            if v == base_v {
                o.over.remove(key);
            } else {
                o.over.insert(key.to_string(), v);
            }
        };
        if music {
            row(ui, tr("формат музыки", "audio format"), "", |ui| {
                let opts = vec![
                    ("best".to_string(), tr("как есть", "as is").to_string()),
                    ("mp3".to_string(), "mp3 320".to_string()),
                    ("m4a".to_string(), "m4a".to_string()),
                    ("flac".to_string(), "flac".to_string()),
                ];
                let mut v = cur.music_format.clone();
                if segmented(ui, &mut v, &opts) {
                    set(
                        o,
                        "music_format",
                        v.into(),
                        base.music_format.clone().into(),
                    );
                    changed = true;
                }
            });
        } else {
            // На главной качество закреплено под Omnibox; в редакторе ссылки очереди остаётся здесь.
            if !next {
                row(ui, tr("качество", "quality"), "", |ui| {
                    let opts: Vec<(u32, String)> = vgd::settings::HEIGHTS
                        .iter()
                        .map(|h| (*h, height_short(*h).to_string()))
                        .collect();
                    let mut v = cur.max_height;
                    if segmented(ui, &mut v, &opts) {
                        set(o, "max_height", v.into(), base.max_height.into());
                        changed = true;
                    }
                });
                divider(ui);
            }
            row(ui, tr("макс. fps", "max fps"), "", |ui| {
                let opts: Vec<(u32, String)> = vgd::settings::FPS_LIMITS
                    .iter()
                    .map(|f| {
                        (
                            *f,
                            if *f == 0 {
                                tr("макс", "max").to_string()
                            } else {
                                f.to_string()
                            },
                        )
                    })
                    .collect();
                let mut v = cur.max_fps;
                if segmented(ui, &mut v, &opts) {
                    set(o, "max_fps", v.into(), base.max_fps.into());
                    changed = true;
                }
            });
            divider(ui);
            row(ui, tr("для монтажа", "for editing"), "", |ui| {
                let mut r = cur.edit_replace;
                if cur.edit != "none" {
                    ui.label(
                        RichText::new(tr("вместо оригинала", "replace original"))
                            .size(11.5)
                            .color(pal().muted),
                    );
                    if toggle(ui, &mut r) {
                        set(o, "edit_replace", r.into(), base.edit_replace.into());
                        changed = true;
                    }
                }
                let opts = vec![
                    ("none".to_string(), tr("нет", "off").to_string()),
                    ("h264".to_string(), "h.264".to_string()),
                    ("prores".to_string(), "prores".to_string()),
                ];
                let mut v = cur.edit.clone();
                if segmented(ui, &mut v, &opts) {
                    set(o, "edit", v.into(), base.edit.clone().into());
                    changed = true;
                }
            });
        }
        divider(ui);
        row(ui, tr("папка", "folder"), "", |ui| {
            if o.over.contains_key("out_dir") && small_pill(ui, tr("как обычно", "use default")).clicked() {
                o.over.remove("out_dir");
                changed = true;
            }
            if small_pill(ui, tr("другая…", "change…")).clicked() {
                if let Some(d) = rfd::FileDialog::new()
                    .set_directory(&cur.out_dir)
                    .pick_folder()
                {
                    set(
                        o,
                        "out_dir",
                        d.display().to_string().into(),
                        base.out_dir.clone().into(),
                    );
                    changed = true;
                }
            }
            let w = (ui.available_width() - 8.0).max(40.0);
            ui.allocate_ui_with_layout(
                Vec2::new(w, 20.0),
                Layout::right_to_left(Align::Center),
                |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(short_dir(&cur.out_dir))
                                .size(12.0)
                                .color(pal().muted),
                        )
                        .truncate(),
                    )
                    .on_hover_text(&cur.out_dir);
                },
            );
        });
        if next {
            divider(ui);
            ui.add_space(4.0);
            ui.label(
                RichText::new(
                    tr("эти настройки — только для ссылок, добавленных сейчас; общие не меняются.", "these options apply only to links added now; global settings stay unchanged."),
                )
                .size(11.0)
                .color(pal().faint),
            );
            ui.add_space(4.0);
        }
    };
    if next {
        grouped_card(ui, "video_output_options", tr("качество и сохранение", "quality and saving"), rows);
    } else {
        card(ui, rows);
    }
    changed
}

/// Карточка одной ссылки в очереди. `first` / `last` — можно ли сдвинуть вверх / вниз.
fn job_card(ui: &mut egui::Ui, j: &Job, wait: Option<&str>, first: bool, last: bool, actions: &mut Vec<Action>) {
    let resp = egui::Frame::new()
        .fill(pal().surface)
        .corner_radius(rad(12))
        .inner_margin(Margin {
            left: 14,
            right: 8,
            top: 10,
            bottom: 10,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            // Цепочка попыток источников (музыка): щелчок по статусу показывает её.
            let cascade_id = egui::Id::unique(("cascade", j.id));
            let mut cascade_open = ui.data(|d| d.get_temp::<bool>(cascade_id).unwrap_or(false));
            ui.horizontal(|ui| {
                let (status, color) = match j.state {
                    State::Done => (stage_name("done").to_string(), pal().ok),
                    State::Error if j.batch.totals().is_some_and(|t| t.partial()) => (tr("частично", "partial").into(), pal().warn),
                    State::Error => (stage_name("error").to_string(), pal().err),
                    State::Cancelled => (stage_name("cancel").to_string(), pal().faint),
                    State::Queued => (stage_name("queued").to_string(), pal().muted),
                    State::Paused => (stage_name(if wait.is_some() { "wait" } else { "paused" }).to_string(), pal().warn),
                    State::Running => {
                        let mut s = stage_name(&j.stage).to_string();
                        if !j.item.is_empty() {
                            s = format!("{} · {s}", j.item);
                        }
                        (
                            s,
                            if j.stage == "wait" {
                                pal().warn
                            } else {
                                pal().text
                            },
                        )
                    }
                };
                let buttons = match j.state {
                    State::Queued | State::Paused => 5.0,
                    State::Running => 2.0,
                    _ => 3.0,
                };
                let status_label = if j.cascade.is_empty() {
                    status.clone()
                } else {
                    format!("{} {}", if cascade_open { "▾" } else { "▸" }, status)
                };
                let right_w = 20.0
                    + 26.0 * buttons
                    + text_size(ui, &status_label, &FontId::monospace(12.0)).x;
                let title_w = (ui.available_width() - right_w).max(80.0);
                ui.allocate_ui_with_layout(
                    Vec2::new(title_w, 20.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.set_width(title_w);
                        let tcolor = if j.state == State::Cancelled {
                            pal().faint
                        } else {
                            pal().text
                        };
                        // готово — щелчок по названию открывает файл (плейлист — папку)
                        let openable = j.state == State::Done && !j.files.is_empty();
                        let label =
                            egui::Label::new(RichText::new(&j.title).size(13.5).color(tcolor))
                                .truncate();
                        if openable {
                            let tip = if vgd::opener::is_collection(&j.files) {
                                tr("открыть папку", "open folder")
                            } else {
                                tr("открыть файл", "open file")
                            };
                            let r = ui
                                .add(label.sense(Sense::click()))
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .on_hover_text(format!("{tip}\n{}", j.url));
                            if r.hovered() {
                                let y = r.rect.bottom();
                                ui.painter().line_segment(
                                    [egui::pos2(r.rect.left(), y), egui::pos2(r.rect.right(), y)],
                                    Stroke::new(1.0, pal().muted),
                                );
                            }
                            if r.clicked() {
                                actions.push(Action::Open(j.files.clone()));
                            }
                        } else {
                            ui.add(label).on_hover_text(&j.url);
                        }
                    },
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    match j.state {
                        State::Queued | State::Running | State::Paused => {
                            if icon_button(ui, I_CLOSE, tr("отменить", "cancel")).clicked() {
                                actions.push(Action::Cancel(j.id));
                            }
                            if j.state == State::Paused {
                                if wait.is_none() && icon_button(ui, I_PLAY, tr("продолжить", "resume")).clicked() {
                                    actions.push(Action::Resume(j.id));
                                }
                            } else if icon_button(
                                ui,
                                I_PAUSE,
                                tr("пауза — потом продолжится с того же места", "pause — resume from where you left off"),
                            )
                            .clicked()
                            {
                                actions.push(Action::Pause(j.id));
                            }
                            if j.state != State::Running {
                                let tip = if j.opts.preset.is_empty() && j.opts.over.is_empty() {
                                    tr("свои настройки для этой ссылки", "custom settings for this link")
                                } else {
                                    tr("свои настройки для этой ссылки (изменены)", "custom settings for this link (edited)")
                                };
                                if icon_button(ui, I_SETTINGS, tip).clicked() {
                                    actions.push(Action::EditOpts(j.id));
                                }
                                if !last && icon_button(ui, I_DOWN, tr("ниже в очереди", "move down")).clicked()
                                {
                                    actions.push(Action::Move(j.id, 1));
                                }
                                if !first && icon_button(ui, I_UP, tr("выше в очереди", "move up")).clicked()
                                {
                                    actions.push(Action::Move(j.id, -1));
                                }
                            }
                        }
                        _ => {
                            if icon_button(ui, I_CLOSE, tr("убрать из списка", "remove")).clicked()
                            {
                                actions.push(Action::Remove(j.id));
                            }
                            if icon_button(
                                ui,
                                I_RETRY,
                                if j.batch.totals().is_some() { tr("повторить только недостающие", "retry missing only") } else { tr("скачать заново (уже скачанное пропустится)", "retry download (skips existing files)") },
                            )
                            .clicked()
                            {
                                actions.push(Action::Retry(j.id));
                            }
                            if !j.files.is_empty() {
                                let tip = if vgd::opener::is_collection(&j.files) {
                                    tr("открыть папку с файлами", "open the folder containing the downloaded files")
                                } else {
                                    tr("показать в папке", "reveal file")
                                };
                                if icon_button(ui, I_FOLDER, tip).clicked() {
                                    actions.push(Action::Reveal(j.files.clone()));
                                }
                            }
                        }
                    }
                    if j.cascade.is_empty() {
                        ui.label(RichText::new(&status).size(12.0).color(color));
                    } else {
                        // Компактный disclosure: по щелчку на статус — цепочка источников под строкой.
                        let r = ui
                            .add(
                                egui::Label::new(
                                    RichText::new(&status_label).size(12.0).color(color),
                                )
                                .sense(Sense::click()),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(tr("попытки источников — показать/скрыть", "source attempts — show/hide"));
                        if r.clicked() {
                            cascade_open = !cascade_open;
                            ui.data_mut(|d| d.insert_temp(cascade_id, cascade_open));
                        }
                    }
                });
            });
            if j.state == State::Running {
                ui.add_space(8.0);
                let w = ui.available_width() - 6.0;
                let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 4.0), Sense::hover());
                ui.painter().rect_filled(rect, 2, pal().track);
                let frac = (j.percent / 100.0).clamp(0.0, 1.0);
                if frac > 0.0 {
                    let mut fill = rect;
                    fill.set_width((rect.width() * frac).max(4.0));
                    ui.painter().rect_filled(
                        fill,
                        2,
                        if j.stage == "wait" {
                            pal().warn
                        } else {
                            pal().accent
                        },
                    );
                }
                ui.add_space(6.0);
                let mut parts = Vec::new();
                if !j.message.is_empty() {
                    parts.push(j.message.to_lowercase());
                }
                if j.percent > 0.0 && j.percent < 100.0 {
                    parts.push(format!("{:.0}%", j.percent));
                }
                if !j.speed.is_empty() {
                    parts.push(j.speed.clone());
                }
                if !j.eta.is_empty() {
                    parts.push(tr_format!("осталось {}", "{} left", j.eta));
                }
                ui.add(
                    egui::Label::new(
                        RichText::new(parts.join("  ·  "))
                            .size(11.5)
                            .color(pal().muted),
                    )
                    .truncate(),
                );
            } else if !j.error.is_empty() || !j.message.is_empty() {
                ui.add_space(4.0);
                let (t, c) = if j.error.is_empty() {
                    if j.stage == "wait" && j.state == State::Paused {
                        if wait.is_some() { ui.ctx().request_repaint_after(std::time::Duration::from_secs(1)); }
                        (wait.unwrap_or_else(|| tr("можно продолжить", "ready to resume")), pal().warn)
                    } else {
                        (j.message.as_str(), pal().muted)
                    }
                } else {
                    (j.error.as_str(), pal().err)
                };
                ui.add(egui::Label::new(RichText::new(t).size(11.5).color(c)).wrap());
            }
            batch_ui::monitor(ui, egui::Id::unique(("batch", j.id)), &j.batch);
            if !j.notice.is_empty() {
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(RichText::new(&j.notice).size(11.5).color(pal().warn)).wrap(),
                );
            }
            if cascade_open && !j.cascade.is_empty() {
                // Цепочка «источник: причина» — строки внутри карточки, без вложенной карточки.
                ui.add_space(4.0);
                for a in &j.cascade {
                    let (mark, c) = match a.status.as_str() {
                        "ok" => ("✓", pal().ok),
                        "failed" => ("✕", pal().err),
                        _ => ("—", pal().muted),
                    };
                    ui.horizontal(|ui| {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(format!("{mark} {}", a.source))
                                .size(11.0)
                                .monospace()
                                .color(c),
                        );
                        if !a.reason.is_empty() {
                            ui.add_space(4.0);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&a.reason).size(11.0).color(pal().muted),
                                )
                                .truncate(),
                            );
                        }
                    });
                }
            }
        });
    let _ = resp;
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// «2 ч назад», «вчера» — для подписок.
fn ago(ts: u64) -> String {
    if ts == 0 {
        return tr("ещё не проверялась", "never checked").into();
    }
    let d = now_secs().saturating_sub(ts);
    match d {
        0..=89 => tr("проверена только что", "checked just now").into(),
        90..=3599 => tr_format!("проверена {} мин назад", "checked {} min ago", d / 60),
        3600..=86399 => tr_format!("проверена {} ч назад", "checked {} hr ago", d / 3600),
        _ => tr_format!("проверена {} дн. назад", "checked {} days ago", d / 86400),
    }
}

/// Ссылка, которую имеет смысл предлагать скачать из буфера обмена.
fn supported_link(t: &str) -> bool {
    let t = t.trim();
    if !ipc::is_web_url(t) || t.len() > 500 {
        return false;
    }
    let l = t.to_lowercase();
    vgd::music::is_music_url(&l)
        || [
            "youtube.com/",
            "youtu.be/",
            "tiktok.com/",
            "vk.com/video",
            "vk.ru/video",
            "vkvideo.ru/",
            "rutube.ru/",
            "pinterest.",
            "pin.it/",
            "vimeo.com/",
            "twitch.tv/",
            "instagram.com/",
            "x.com/",
            "twitter.com/",
            "reddit.com/",
            "dailymotion.com/",
            "ok.ru/video",
            "coub.com/",
            "bilibili.com/",
        ]
        .iter()
        .any(|h| l.contains(h))
}

fn info(title: &str, text: &str) {
    rfd::MessageDialog::new()
        .set_title(title)
        .set_description(text)
        .set_level(rfd::MessageLevel::Info)
        .show();
}

thread_local! {
    /// для каких шрифта/значков/размера уже собраны шрифты
    static FONT_KEY: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
    /// картинка фона темы (layout.background_image) и её имя
    static BG_IMG: std::cell::RefCell<(String, Option<egui::TextureHandle>)> = const { std::cell::RefCell::new((String::new(), None)) };
    static THEME_RESOURCES: std::cell::RefCell<theme_assets::ThemeResources> = std::cell::RefCell::new(theme_assets::ThemeResources::default());
    static THEME_PIXEL_SNAP: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static ACTIVE_DESKTOP_V2: std::cell::RefCell<Option<vgd::theme::DesktopThemeV2>> = const { std::cell::RefCell::new(None) };
}

fn desktop_v2() -> Option<vgd::theme::DesktopThemeV2> {
    ACTIVE_DESKTOP_V2.with(|theme| theme.borrow().clone())
}

fn with_theme_resources<R>(f: impl FnOnce(&theme_assets::ThemeResources) -> R) -> R {
    THEME_RESOURCES.with(|resources| f(&resources.borrow()))
}

fn localized_display(text: &str) -> String {
    let mode = desktop_v2().and_then(|v| v.typography.and_then(|t| t.text_case));
    if mode.is_some() {
        theme_assets::apply_text_case(text, mode)
    } else if pal().lay.upper {
        text.to_uppercase()
    } else {
        text.to_owned()
    }
}

/// Применить тему: цвета, скругление, раскладку; шрифты и картинка фона — только если они сменились.
fn apply_theme(ctx: &egui::Context, key: &str, t: &Theme) {
    let source = if let Some(stem) = key.strip_prefix(theme::FILE_PREFIX) {
        theme::ThemeSource::File { stem: stem.to_owned() }
    } else if let Some(dirname) = key.strip_prefix(theme::PACK_PREFIX) {
        theme::ThemeSource::Package { dirname: dirname.to_owned() }
    } else {
        theme::ThemeSource::Builtin { key: key.to_owned() }
    };
    let loaded = theme::LoadedTheme { source, theme: t.clone() };
    let _ = apply_loaded_theme(ctx, &loaded);
}

fn apply_loaded_theme(ctx: &egui::Context, loaded: &theme::LoadedTheme) -> Result<(), String> {
    let t = &loaded.theme;
    THEME_RESOURCES.with(|r| {
        r.borrow_mut().apply(ctx, &loaded, &theme::dir(), 0)
    })?;
    PAL.with(|p| p.set(Pal::of(t)));
    ACTIVE_DESKTOP_V2.with(|v| *v.borrow_mut() = t.desktop_v2.clone());
    {
        let (regular, bold) = THEME_RESOURCES.with(|r| {
            let r = r.borrow();
            let (a, b) = r.fonts();
            (a.map(|x| x.to_vec()), b.map(|x| x.to_vec()))
        });
        let typography = t.desktop_v2.as_ref().and_then(|v| v.typography.as_ref());
        let scale = typography.and_then(|x| x.font_scale).unwrap_or(t.layout.font_scale);
        let snap = typography.and_then(|x| x.pixel_snap).unwrap_or(false);
        THEME_PIXEL_SNAP.with(|s| s.set(snap));
        if typography.and_then(|x| x.pixel_snap).is_some() {
            ctx.tessellation_options_mut(|options| options.round_text_to_pixels = snap);
        }
        let theme_key = match &loaded.source {
            theme::ThemeSource::Builtin { key } => format!("builtin:{key}"),
            theme::ThemeSource::File { stem } => format!("file:{stem}"),
            theme::ThemeSource::Package { dirname } => format!("pack:{dirname}"),
        };
        let key = format!(
            "{}|{}|{}|{}|{}|{}|{}",
            theme_key, t.font, t.icons, scale, t.layout.bold_headings,
            font_bytes_key(regular.as_deref()), font_bytes_key(bold.as_deref())
        );
    if FONT_KEY.with(|k| *k.borrow() != key) {
        setup_fonts(ctx, t, regular.as_deref(), bold.as_deref(), scale);
        FONT_KEY.with(|k| *k.borrow_mut() = key);
    }
    }
    let img = t.layout.background_image.clone();
    if BG_IMG.with(|b| b.borrow().0 != img) {
        let tex = (!img.is_empty())
            .then(|| theme::legacy_image_path(&theme::dir(), &loaded.source, &img))
            .flatten()
            .and_then(|path| std::fs::read(path).ok())
            .and_then(|bytes| eframe::icon_data::from_png_bytes(&bytes).ok())
            .map(|ic| {
                let ci = egui::ColorImage::from_rgba_unmultiplied(
                    [ic.width as usize, ic.height as usize],
                    &ic.rgba,
                );
                ctx.load_texture("theme_bg", ci, egui::TextureOptions::LINEAR)
            });
        BG_IMG.with(|b| *b.borrow_mut() = (img, tex));
    }
    setup_style(ctx, t.is_light());
    Ok(())
}

fn bold() -> FontFamily {
    FontFamily::Name("bold".into())
}

fn font_bytes_key(bytes: Option<&[u8]>) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut h);
    h.finish()
}

fn setup_fonts(ctx: &egui::Context, t: &Theme, custom_regular: Option<&[u8]>, custom_bold: Option<&[u8]>, scale: f32) {
    let mut fonts = FontDefinitions::default();
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
    let dir = PathBuf::from(windir).join("Fonts");
    let data = |bytes: Vec<u8>, s: f32| {
        Arc::new(
            FontData::from_owned(bytes).tweak(egui::epaint::text::FontTweak {
                scale: s,
                hinting: Some(true),
                hinting_target: egui::epaint::text::HintingTarget::Smooth(
                    egui::epaint::text::SmoothHinting {
                        light: true,
                        symmetric_rendering: false,
                        preserve_linear_metrics: true,
                    },
                ),
                subpixel_binning: Some(true),
                ..Default::default()
            }),
        )
    };
    // Прежний характер интерфейса: Cascadia Mono / Consolas; варианты темы — Segoe UI / Roboto.
    let files: &[&str] = match t.font.as_str() {
        "sans" => &["segoeui.ttf", "CascadiaMono.ttf", "consola.ttf"],
        "roboto" => &[
            "Roboto-Regular.ttf",
            "segoeui.ttf",
            "CascadiaMono.ttf",
            "consola.ttf",
        ],
        _ => &["CascadiaMono.ttf", "consola.ttf"],
    };
    let mono = files
        .iter()
        .find_map(|f| std::fs::read(dir.join(f)).ok().map(|b| (*f, b)));
    if let Some((_, bytes)) = &mono {
        fonts
            .font_data
            .insert("mono".into(), data(bytes.clone(), scale));
        for fam in [FontFamily::Proportional, FontFamily::Monospace] {
            fonts
                .families
                .entry(fam)
                .or_default()
                .insert(0, "mono".into());
        }
    }
    if let Some(bytes) = custom_regular {
        fonts.font_data.insert("theme_regular".into(), data(bytes.to_vec(), scale));
        for fam in [FontFamily::Proportional, FontFamily::Monospace] {
            fonts.families.entry(fam).or_default().insert(0, "theme_regular".into());
        }
    }
    // Отдельный полужирный вариант: заголовки, названия источников и цифры бейджей.
    let b = match &mono {
        Some(("Roboto-Regular.ttf", _)) => std::fs::read(dir.join("Roboto-Medium.ttf"))
            .ok()
            .map(|b| data(b, scale)),
        Some(("segoeui.ttf", _)) => {
            let f = if t.font == "roboto" {
                "seguisb.ttf"
            } else {
                "segoeuib.ttf"
            };
            std::fs::read(dir.join(f)).ok().map(|b| data(b, scale))
        }
        Some(("CascadiaMono.ttf", bytes)) => Some(Arc::new(
            FontData::from_owned(bytes.clone()).tweak(egui::epaint::text::FontTweak {
                scale,
                hinting: Some(true),
                hinting_target: egui::epaint::text::HintingTarget::Smooth(
                    egui::epaint::text::SmoothHinting {
                        light: true,
                        symmetric_rendering: false,
                        preserve_linear_metrics: true,
                    },
                ),
                subpixel_binning: Some(true),
                coords: egui::epaint::text::VariationCoords::new([("wght", 700.0)]),
                ..Default::default()
            }),
        )),
        _ => std::fs::read(dir.join("consolab.ttf"))
            .ok()
            .map(|b| data(b, scale)),
    };
    let mut bold_fam = Vec::new();
    if let Some(bytes) = custom_bold {
        fonts.font_data.insert("theme_bold".into(), data(bytes.to_vec(), scale));
        bold_fam.push("theme_bold".into());
    } else if custom_regular.is_some() {
        bold_fam.push("theme_regular".into());
    }
    if let Some(b) = b {
        fonts.font_data.insert("bold".into(), b);
        bold_fam.push("bold".to_string());
    }
    // Запасные шрифты для CJK и символов.
    for (key, files) in [
        ("jp", &["YuGothR.ttc", "YuGothM.ttc", "msgothic.ttc"][..]),
        ("zh", &["msyh.ttc", "simsun.ttc"][..]),
        ("ko", &["malgun.ttf"][..]),
        ("sym", &["seguisym.ttf"][..]),
    ] {
        if let Some(bytes) = files.iter().find_map(|f| std::fs::read(dir.join(f)).ok()) {
            if key == "sym" && t.icons == "symbols" {
                fonts
                    .font_data
                    .insert("sym_icons".into(), data(bytes.clone(), 1.3));
            }
            fonts.font_data.insert(key.into(), data(bytes, scale));
            for fam in [FontFamily::Proportional, FontFamily::Monospace] {
                fonts.families.entry(fam).or_default().push(key.into());
            }
        }
    }
    let text_fam = fonts
        .families
        .get(&FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();
    bold_fam.extend(text_fam.iter().cloned());
    fonts.families.insert(bold(), bold_fam);
    if t.icons == "symbols" {
        let mut fam = text_fam.clone();
        if fonts.font_data.contains_key("sym_icons") {
            fam.insert(0, "sym_icons".into());
        }
        fonts.families.insert(icons(), fam);
    } else if let Ok(bytes) = std::fs::read(dir.join("segmdl2.ttf")) {
        fonts.font_data.insert("icons".into(), data(bytes, scale));
        fonts.families.insert(icons(), vec!["icons".into()]);
    } else {
        fonts.families.insert(icons(), text_fam);
    }
    ctx.set_fonts(fonts);
}

fn setup_style(ctx: &egui::Context, light: bool) {
    let base = if light {
        egui::Visuals::light()
    } else {
        egui::Visuals::dark()
    };
    // Обе темы egui (светлая/тёмная Windows) — одинаковые, чтобы окно не зависело от системы.
    ctx.all_styles_mut(|s| {
        s.visuals = base.clone();

        s.text_styles = [
            (TextStyle::Small, FontId::monospace(11.5)),
            (TextStyle::Body, FontId::monospace(13.5)),
            (TextStyle::Button, FontId::monospace(13.5)),
            (TextStyle::Heading, FontId::monospace(20.0)),
            (TextStyle::Monospace, FontId::monospace(12.5)),
        ]
        .into();
        s.spacing.item_spacing = Vec2::new(8.0, 4.0);
        s.interaction.tooltip_delay = 0.15;
        s.spacing.button_padding = Vec2::new(12.0, 6.0);
        s.spacing.interact_size.y = 30.0;
        let v = &mut s.visuals;
        v.text_options.color_transfer_function = if light {
            egui::epaint::FontColorTransferFunction::LIGHT_MODE_DEFAULT
        } else {
            egui::epaint::FontColorTransferFunction::DARK_MODE_DEFAULT
        };
        v.text_options.font_hinting = true;
        v.text_options.subpixel_binning = true;
        v.panel_fill = pal().bg;
        v.window_fill = pal().window;
        v.window_stroke = Stroke::new(1.0, pal().border);
        v.window_corner_radius = CornerRadius::same(rad(16));
        v.menu_corner_radius = CornerRadius::same(rad(10));
        v.extreme_bg_color = pal().field;
        v.faint_bg_color = pal().surface;
        v.override_text_color = None;
        v.selection.bg_fill = pal().selection;
        v.selection.stroke = Stroke::new(1.0, pal().text);
        v.hyperlink_color = pal().text;
        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.corner_radius = CornerRadius::same(rad(10));
            w.bg_stroke = Stroke::new(1.0, pal().border);
        }
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, pal().text);
        v.widgets.noninteractive.bg_stroke = Stroke::NONE;
        v.widgets.inactive.bg_fill = pal().surface;
        v.widgets.inactive.weak_bg_fill = pal().surface;
        v.widgets.inactive.fg_stroke = Stroke::new(1.0, pal().text);
        v.widgets.hovered.bg_fill = pal().surface_hi;
        v.widgets.hovered.weak_bg_fill = pal().surface_hi;
        v.widgets.hovered.fg_stroke = Stroke::new(1.0, pal().text_hover);
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, pal().muted);
        v.widgets.active.bg_fill = pal().accent;
        v.widgets.active.weak_bg_fill = pal().accent;
        v.widgets.active.fg_stroke = Stroke::new(1.0, pal().on_accent);
        v.text_cursor.stroke = Stroke::new(2.0, pal().text);
    });
}

fn main() -> eframe::Result {
    // Окно уже открыто — отдаём ему ссылки (или просто показываем его) и выходим.
    // Окно входа в VK и невидимый браузер для поиска в VK (отдельные процессы, см. vk_web.rs).
    if let Some(login) = std::env::args().find_map(|a| match a.as_str() {
        "--vk-login" => Some(true),
        "--vk-agent" => Some(false),
        _ => None,
    }) {
        if let Err(e) = vgd::vk_web::run_window(login) {
            eprintln!("{e}");
        }
        return Ok(());
    }
    // Окно проверки khinsider и невидимый браузер для его страниц (отдельные процессы, см. khinsider_web.rs).
    if let Some(login) = std::env::args().find_map(|a| match a.as_str() {
        "--khinsider-login" => Some(true),
        "--khinsider-agent" => Some(false),
        _ => None,
    }) {
        if let Err(e) = vgd::khinsider_web::run_window(login) {
            eprintln!("{e}");
        }
        return Ok(());
    }
    vgd::vk_web::install();
    vgd::khinsider_web::install();
    // При входе в Windows: вернуть кнопки в Spotify, если он обновился, — без окна.
    if std::env::args().any(|a| a == "--spotify-repair") {
        if let Some(Err(e)) = vgd::spotify_app::repair(&|_| {}) {
            eprintln!("{e}");
        }
        return Ok(());
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let urls = ipc::launch_urls(args.iter().cloned());
    // `vgd://show` — щелчок по уведомлению «доступна новая версия»: показать окно.
    let show_req = args.iter().any(|a| {
        a.trim()
            .trim_end_matches('/')
            .eq_ignore_ascii_case("vgd://show")
    });
    // Запуск в фоне: при входе в Windows (`--background`) или из расширения/Spotify (`vgd://…`) — без окна.
    let background = !show_req
        && args
            .iter()
            .any(|a| a == "--background" || a.to_ascii_lowercase().starts_with("vgd:"));
    // Одна копия программы. Вторая отдаёт ссылки первой (или просит показать окно) и выходит.
    // Первая могла только что стартовать и ещё не занять порт, или как раз закрываться — пробуем ~5 с.
    if !ipc::single_instance() {
        let mut primary = false;
        for _ in 0..50 {
            if ipc::forward(&urls, !background) {
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
            if ipc::single_instance() {
                primary = true;
                break;
            }
        }
        if !primary {
            return Ok(()); // первая копия есть, но не отвечает — вторую не открываем
        }
    }
    // Порт — сразу, до окна: расширение и Spotify получают ответ через доли секунды после запуска,
    // а ссылки ждут в канале, пока окно создаётся.
    let (inbox_tx, inbox) = channel();
    let _ipc_server = {
        let tx = Mutex::new(inbox_tx.clone());
        ipc::serve(move |m| tx.lock().is_ok_and(|t| t.send(m).is_ok()))
    };
    if !urls.is_empty() {
        let _ = inbox_tx.send(ipc::Incoming::Add { urls, ticket: None });
    }
    drop(inbox_tx);
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../../../app.png")).ok();
    let saved = Settings::load();
    vgd::i18n::set(saved.language);
    let size = if saved.win_w >= 560.0 && saved.win_h >= 420.0 {
        [saved.win_w, saved.win_h]
    } else {
        [780.0, 600.0]
    };
    let mut vp = egui::ViewportBuilder::default()
        .with_title(APP_NAME)
        .with_inner_size(size)
        .with_min_inner_size([560.0, 420.0])
        .with_visible(!background);
    if background {
        // eframe показывает окно после первого кадра; за краем экрана этого не видно — потом прячем.
        vp = vp.with_position([-32000.0, -32000.0]);
    }
    if let Some(icon) = icon {
        vp = vp.with_icon(Arc::new(icon));
    }
    let options = eframe::NativeOptions {
        viewport: vp,
        multisampling: 4,
        ..Default::default()
    };
    eframe::run_native(
        APP_NAME,
        options,
        Box::new(move |cc| Ok(Box::new(App::new(cc, inbox, background)))),
    )
}

trait IfEmptyStr {
    fn if_empty(&self, other: &str) -> String;
}

impl IfEmptyStr for str {
    fn if_empty(&self, other: &str) -> String {
        if self.is_empty() {
            other.to_string()
        } else {
            self.to_string()
        }
    }
}

#[cfg(test)]
mod theme_v2_screen_tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::Duration;

    fn unique() -> u128 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    }

    fn profile_root() -> PathBuf {
        static ROOT: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
        ROOT.get_or_init(|| {
            // `appinfo` инициализируется один раз на процесс. Старый render-тест
            // шрифтов проверяет, что инициализация досталась именно ему, поэтому
            // при полном прогоне сначала даём ему занять слот, а сами используем
            // его изолированную папку. При фильтрованном прогоне инициализируемся сами.
            let live = std::env::var_os("APPDATA")
                .map(|base| PathBuf::from(base).join("VeryGoodDownloader"));
            let deadline = std::time::Instant::now() + Duration::from_secs(2);
            while live
                .as_ref()
                .is_some_and(|path| &vgd::appinfo::data_dir() == path)
                && std::time::Instant::now() < deadline
            {
                std::thread::sleep(Duration::from_millis(10));
            }
            let root = std::env::temp_dir().join(format!(
                "vgd-theme-screen-integration-{}-{}",
                std::process::id(),
                unique()
            ));
            std::fs::create_dir_all(&root).unwrap();
            let _ = vgd::appinfo::init(vgd::appinfo::Paths {
                data_dir: Some(root.clone()),
                ..Default::default()
            });
            vgd::appinfo::data_dir()
        })
        .clone()
    }

    fn png(w: u32, h: u32, rgba: [u8; 4]) -> Vec<u8> {
        let image = image::RgbaImage::from_pixel(w, h, image::Rgba(rgba));
        let mut bytes = Vec::new();
        image::DynamicImage::ImageRgba8(image)
            .write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png)
            .unwrap();
        bytes
    }

    fn screen(width: f32, height: f32) -> egui::Rect {
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(width, height))
    }

    fn run_frame(
        ctx: &egui::Context,
        screen: egui::Rect,
        events: Vec<egui::Event>,
        time: f64,
        mut add: impl FnMut(&egui::Context),
    ) -> egui::FullOutput {
        let input = egui::RawInput {
            screen_rect: Some(screen),
            events,
            time: Some(time),
            ..Default::default()
        };
        let mut output = ctx.run_pass(input, &mut add);
        output.textures_delta.clear();
        output
    }

    fn run_empty(ctx: &egui::Context) {
        let mut output = run_frame(ctx, screen(560.0, 800.0), Vec::new(), 0.0, |_| {});
        output.textures_delta.clear();
    }

    fn root_frame(ctx: &egui::Context, screen: egui::Rect, mut add: impl FnMut(&mut egui::Ui)) {
        let mut root = egui::Ui::new(
            ctx.clone(),
            egui::Id::unique("theme-v2-screen-root"),
            egui::UiBuilder::new().max_rect(screen),
        );
        egui::CentralPanel::default_margins()
            .frame(egui::Frame::new().fill(pal().bg))
            .show(&mut root, |ui| add(ui));
    }

    fn collect_text(shape: &egui::Shape, out: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(text) => out.push(text.galley.text().to_owned()),
            egui::Shape::Vec(shapes) => {
                for shape in shapes {
                    collect_text(shape, out);
                }
            }
            _ => {}
        }
    }

    fn output_text(output: &egui::FullOutput) -> Vec<String> {
        let mut out = Vec::new();
        for clipped in &output.shapes {
            collect_text(&clipped.shape, &mut out);
        }
        out
    }

    fn assert_sprite_uv(output: &egui::FullOutput, slot: &str) {
        let id = with_theme_resources(|r| r.texture(slot).expect(slot).id());
        let mesh = output
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::Shape::Mesh(mesh) if mesh.texture_id == id => Some(mesh),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{slot} sprite was not painted"));
        let uv: Vec<_> = mesh.vertices.iter().map(|vertex| vertex.uv).collect();
        assert_eq!(
            uv,
            [egui::Pos2::ZERO, egui::pos2(1.0, 0.0), egui::pos2(0.0, 1.0), egui::pos2(1.0, 1.0)],
            "{slot} must sample the full texture"
        );
    }

    fn font_definition(ctx: &egui::Context, name: &str) -> Option<Vec<u8>> {
        ctx.fonts(|fonts| {
            fonts
                .definitions()
                .font_data
                .get(name)
                .map(|font| font.bytes().to_vec())
        })
    }

    #[test]
    fn theme_v2_friend_package_perches_on_measured_frame_and_limits_home_sprite() {
        let _root = profile_root();
        let sample = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../assets/sample-themes");
        let loaded = theme::load_in(&sample, "pack:deltarune_friend").unwrap();
        let ctx = egui::Context::default();
        THEME_RESOURCES.with(|resources| resources.borrow_mut().apply(&ctx, &loaded, &sample, 1)).unwrap();
        PAL.with(|p| p.set(Pal::of(&loaded.theme)));
        ACTIVE_DESKTOP_V2.with(|active| *active.borrow_mut() = loaded.theme.desktop_v2.clone());

        assert!(ui_kit::nav_icon_texture("download").is_some(), "nav icon must load");
        assert!(ui_kit::nav_icon_texture("log").is_some(), "nav icon must load");
        assert!(ui_kit::nav_icon_texture("missing").is_none());

        let mesh_bounds = |output: &egui::FullOutput, slot: &str| {
            let id = with_theme_resources(|r| r.texture(slot).expect(slot).id());
            output.shapes.iter().find_map(|clipped| match &clipped.shape {
                egui::Shape::Mesh(mesh) if mesh.texture_id == id => Some(mesh.calc_bounds()),
                _ => None,
            })
        };
        let render_card = |size| {
            run_frame(&ctx, size, Vec::new(), 0.0, |ctx| {
                root_frame(ctx, size, |ui| {
                    ui_kit::SettingCard::show_perched(ui, "title", "subtitle", |ui| {
                        ui.label("source");
                    });
                });
            })
        };
        let wide = screen(900.0, 800.0);
        let card = render_card(wide);
        let frame = mesh_bounds(&card, "frame_9slice").unwrap();
        let kris = mesh_bounds(&card, "header_mascot").unwrap();
        assert!(frame.height() < 100.0, "frame must fit measured content");
        assert!((kris.bottom() - frame.top() - 3.0).abs() <= 1.0);
        assert!(mesh_bounds(&card, "corner_ornament").unwrap().bottom() < frame.top());
        assert!(mesh_bounds(&card, "divider_center_icon").unwrap().top() >= frame.bottom());
        let narrow = render_card(screen(560.0, 800.0));
        assert!(mesh_bounds(&narrow, "header_mascot").is_none());
        assert!(mesh_bounds(&narrow, "corner_ornament").is_none());

        let mut app = test_app(&ctx, loaded.theme, loaded.source);
        let home = run_frame(&ctx, wide, Vec::new(), 1.0, |ctx| {
            root_frame(ctx, wide, |ui| app.ui_download(ui));
        });
        let friend = mesh_bounds(&home, "home_corner_sprite").unwrap();
        assert!(friend.center().x > wide.center().x && friend.center().y > wide.center().y);
        let settings = run_frame(&ctx, wide, Vec::new(), 2.0, |ctx| {
            root_frame(ctx, wide, |ui| app.ui_settings(ui));
        });
        assert!(mesh_bounds(&settings, "home_corner_sprite").is_none());
    }

    #[test]
    fn telegram_deferred_card_render() {
        let _root = profile_root();
        let mut q = Queue::new(Settings::default(), Arc::new(|_| {}));
        q.add("fixture".into(), JobOpts::default(), None, None);
        let j = &mut q.jobs[0];
        j.state = State::Paused;
        j.stage = "wait".into();
        j.message = "stale".into();
        for (width, height) in [(560.,900.), (1440.,900.), (1920.,1080.)] {
            let ctx = egui::Context::default();
            let size = screen(width, height);
            for (frame, wait) in [Some("Telegram 17s"), Some("Telegram unknown"), Some("Telegram review required"), None].into_iter().enumerate() {
                let out = run_frame(&ctx, size, vec![], frame as f64, |ctx| {
                    root_frame(ctx, size, |ui| job_card(ui, j, wait, true, true, &mut vec![]));
                });
                let text = output_text(&out).join(" ");
                assert!(!text.contains("stale"));
                if let Some(message) = wait { assert!(text.contains(message), "{text}"); }
                else { assert!(text.contains("можно продолжить") || text.contains("ready to resume"), "{text}"); }
            }
        }
    }

    #[test]
    fn batch_card_partial_and_paged_monitor() {
        use vgd::queue::batch::{Item, Batch};
        let _root = profile_root();
        let mut q = Queue::new(Settings::default(), Arc::new(|_| {}));
        let id = q.add("fixture".into(), JobOpts::default(), None, None);
        let rows: Vec<Item> = (0..2959).map(|i| serde_json::from_value(serde_json::json!({
            "key":format!("id{i}"),"title":format!("fixture row {i}"),"source":"fixture",
            "attempts":1,"status":if i<2389 {"Saved"} else {"Missing"}
        })).unwrap()).collect();
        q.jobs[0].batch = Batch::from(rows);
        q.jobs[0].state = State::Error;
        for (width, height) in [(560.,900.), (1440.,900.), (1920.,1080.)] {
            let ctx=egui::Context::default();
            let size=screen(width,height);
            ctx.data_mut(|d| d.insert_temp(egui::Id::unique(("batch",id)),true));
            for frame in 0..2 {
                let out=run_frame(&ctx,size,vec![],frame as f64,|ctx|{
                    root_frame(ctx,size,|ui|{
                        ui.set_width(ui.available_width().min(640.));
                        job_card(ui,&q.jobs[0],None,true,true,&mut vec![]);
                    });
                });
                let text=output_text(&out).join(" ");
                assert!(text.contains("2389") && text.contains("2959") && text.contains("570"),"{text}");
                assert!(text.contains("частично") || text.contains("partial"), "{text}");
                if frame==1 { assert_eq!(text.matches("fixture row").count(),12,"{text}"); }
            }
        }
    }

    #[test]
    fn theme_v2_section_frames_opt_in_and_keep_the_download_layout_in_bounds() {
        let _root = profile_root();
        let sample = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../assets/sample-themes");
        let loaded = theme::load_in(&sample, "pack:deltarune_friend").unwrap();
        let ctx = egui::Context::default();
        THEME_RESOURCES.with(|resources| resources.borrow_mut().apply(&ctx, &loaded, &sample, 1)).unwrap();
        PAL.with(|p| p.set(Pal::of(&loaded.theme)));
        ACTIVE_DESKTOP_V2.with(|active| *active.borrow_mut() = loaded.theme.desktop_v2.clone());

        let cast = loaded.theme.desktop_v2.as_ref().unwrap()
            .assets.as_ref().unwrap().section_mascots.as_ref().unwrap();
        assert_eq!(cast.len(), 23);
        for id in cast.keys() {
            assert!(ui_kit::SectionFrame::load(id).is_some(), "{id} did not load");
        }
        assert!(ui_kit::SectionFrame::load("unconfigured").is_none());

        let frame_id = with_theme_resources(|r| r.texture("section_frame").unwrap().id());
        let file_mascot_id = with_theme_resources(|r| {
            r.texture(&format!("section:{}", cast["music_file_options"].as_str())).unwrap().id()
        });
        let mut app = test_app(&ctx, loaded.theme, loaded.source);
        app.s.main_mode = MainMode::Music;
        app.show_opts = true;
        for (width, show_mascot) in [(560.0, false), (1000.0, true)] {
            let size = screen(width, 1200.0);
            let output = run_frame(&ctx, size, Vec::new(), width as f64, |ctx| {
                root_frame(ctx, size, |ui| app.ui_download(ui));
            });
            let mut frames = 0;
            let mut mascot_visible = false;
            for clipped in output.shapes {
                if let egui::Shape::Mesh(mesh) = clipped.shape {
                    if mesh.texture_id == frame_id {
                        frames += 1;
                        let bounds = mesh.calc_bounds();
                        assert!(bounds.left() >= 0.0 && bounds.right() <= width, "{bounds:?}");
                    }
                    mascot_visible |= mesh.texture_id == file_mascot_id;
                }
            }
            assert_eq!(frames, 3, "two music option groups and the queue");
            assert_eq!(mascot_visible, show_mascot);
        }
        for key in ["", "pack:deltarune_castle_funk"] {
            let loaded = theme::load_in(&sample, key).unwrap();
            THEME_RESOURCES.with(|r| r.borrow_mut().apply(&ctx, &loaded, &sample, 2)).unwrap();
            ACTIVE_DESKTOP_V2.with(|active| *active.borrow_mut() = loaded.theme.desktop_v2.clone());
            assert!(ui_kit::SectionFrame::load("queue").is_none(), "{key} must keep its layout");
        }
    }

    fn test_app(ctx: &egui::Context, theme: Theme, source: theme::ThemeSource) -> App {
        let s = Settings::default();
        let music_draft = MusicDraft::from_settings(&s);
        let sink: vgd::queue::Sink = Arc::new(|_| {});
        let (tx, rx) = channel();
        let (_ttx, tray_rx) = channel();
        let (_mtx, menu_rx) = channel();
        let open = tray_icon::menu::MenuItem::new("open", true, None);
        let quit = tray_icon::menu::MenuItem::new("quit", true, None);
        App {
            page: Page::Download,
            q: Queue::new(s.clone(), sink),
            s,
            urls: String::new(),
            tx,
            rx,
            edit_job: None,
            preset_new: String::new(),
            ya_code: None,
            cat: CatState::default(),
            disco: None,
            disco_seq: 0,
            start_disco: None,
            covers: std::collections::HashMap::new(),
            acc_wait: None,
            log: Vec::new(),
            log_find: String::new(),
            log_find_focus: false,
            log_cache_text: String::new(),
            log_cache_key: None,
            log_cache_job: Arc::new(egui::text::LayoutJob::default()),
            log_stick: true,
            status: String::new(),
            sort_plan: None,
            sort_root: PathBuf::new(),
            confirm_exit: false,
            exiting: false,
            side_task: false,
            retag_in_flight: false,
            ytdlp: String::new(),
            logo: None,
            ctx: ctx.clone(),
            next_opts: JobOpts::default(),
            show_opts: false,
            guide_open: false,
            guide_banner_hidden: true,
            music_draft,
            set_search: String::new(),
            settings_ui: settings_ui::SettingsUi::new(false),
            clip_last: String::new(),
            clip_offer: None,
            clip_at: 0.0,
            sub_new: String::new(),
            subs_started: true,
            _tray: None,
            tray_rx,
            menu_rx,
            tray_open: open.id().clone(),
            tray_quit: quit.id().clone(),
            hidden: false,
            pending_zoom: None,
            ext_steps: None,
            ext_wizard: false,
            topics_edit: None,
            show_folders: false,
            theme,
            themes: appearance::ThemeUi::for_source(source),
            tickets: Vec::new(),
            autostart: false,
            offscreen: false,
            hide_frames: 0,
            upd: update_ui::UpdateUi::default(),
        }
    }

    fn package_manifest(name: &str, with_font: bool) -> Theme {
        let mut theme = theme::dark();
        theme.name = name.into();
        theme.desktop_v2 = Some(theme::DesktopThemeV2 {
            assets: Some(theme::Assets {
                app_logo_override: Some(theme::AssetPath::new("mascot.png")),
                header_mascot: Some(theme::AssetPath::new("mascot.png")),
                corner_ornament: Some(theme::AssetPath::new("ornament.png")),
                divider_center_icon: Some(theme::AssetPath::new("ornament.png")),
                ..Default::default()
            }),
            dividers: Some(theme::Dividers {
                divider_style: Some(theme::DividerStyle::Ornament),
            }),
            typography: with_font.then(|| theme::Typography {
                font_regular: Some(theme::AssetPath::new("font.ttf")),
                ..Default::default()
            }),
            ..Default::default()
        });
        theme
    }

    #[test]
    fn theme_v2_screen_hot_reload_png_and_ttf_keeps_last_good_on_bad_json() {
        let _root = profile_root();
        let ctx = egui::Context::default();
        run_empty(&ctx);
        let dirname = format!("reload-{}", unique());
        let package = theme::dir().join(&dirname);
        std::fs::create_dir_all(package.join("assets")).unwrap();
        let source = theme::ThemeSource::Package { dirname: dirname.clone() };
        let key = format!("{}{dirname}", theme::PACK_PREFIX);

        let defaults = egui::FontDefinitions::default();
        let font_a = defaults.font_data.get("Ubuntu-Light").expect("bundled font").bytes().to_vec();
        let font_b = defaults.font_data.get("Hack").expect("bundled font").bytes().to_vec();
        assert_ne!(font_a, font_b);

        std::fs::write(package.join("theme.json"), serde_json::to_vec(&package_manifest("first", true)).unwrap()).unwrap();
        std::fs::write(package.join("assets/mascot.png"), png(4, 3, [255, 0, 0, 255])).unwrap();
        std::fs::write(package.join("assets/ornament.png"), png(3, 3, [9, 9, 9, 255])).unwrap();
        std::fs::write(package.join("assets/font.ttf"), &font_a).unwrap();

        let loaded = theme::load_in(&theme::dir(), &key).unwrap();
        let mut app = test_app(&ctx, loaded.theme.clone(), loaded.source.clone());
        app.s.theme = key.clone();
        app.watch_theme_file(&ctx);
        run_empty(&ctx);
        run_empty(&ctx);

        assert_eq!(app.theme.name, "first");
        assert_eq!(with_theme_resources(|r| r.source().cloned()), Some(source.clone()));
        let first_texture = with_theme_resources(|r| r.texture("header_mascot").map(|t| (t.id(), t.size()))).expect("mascot texture");
        assert_eq!(first_texture.1, [4, 3]);
        assert_eq!(with_theme_resources(|r| r.fonts().0.map(|b| b.to_vec())), Some(font_a.clone()));
        assert_eq!(font_definition(&ctx, "theme_regular"), Some(font_a.clone()));
        ctx.fonts(|fonts| {
            for family in [FontFamily::Proportional, FontFamily::Monospace, bold()] {
                assert_eq!(fonts.definitions().families[&family][0], "theme_regular");
            }
        });

        std::fs::write(package.join("assets/mascot.png"), png(7, 2, [0, 0, 255, 255])).unwrap();
        std::thread::sleep(Duration::from_millis(1100));
        app.watch_theme_file(&ctx);
        run_empty(&ctx);
        run_empty(&ctx);

        assert_eq!(app.theme.name, "first");
        let second_texture = with_theme_resources(|r| r.texture("header_mascot").map(|t| (t.id(), t.size()))).expect("mascot texture");
        assert_ne!(second_texture.0, first_texture.0, "same path with new PNG bytes must load a new texture");
        assert_eq!(second_texture.1, [7, 2]);
        assert_eq!(with_theme_resources(|r| r.fonts().0.map(|b| b.to_vec())), Some(font_a.clone()), "PNG reload must not disturb the font");

        std::fs::write(package.join("assets/font.ttf"), &font_b).unwrap();
        std::thread::sleep(Duration::from_millis(1100));
        app.watch_theme_file(&ctx);
        run_empty(&ctx);
        run_empty(&ctx);

        assert_eq!(app.theme.name, "first");
        assert_eq!(with_theme_resources(|r| r.texture("header_mascot").map(|t| t.size())), Some([7, 2]), "TTF reload must not disturb the texture");
        assert_eq!(with_theme_resources(|r| r.fonts().0.map(|b| b.to_vec())), Some(font_b.clone()));
        assert_eq!(font_definition(&ctx, "theme_regular"), Some(font_b.clone()), "font definitions must follow the replaced TTF");

        std::fs::write(package.join("theme.json"), b"{ this is not json").unwrap();
        std::thread::sleep(Duration::from_millis(1100));
        app.watch_theme_file(&ctx);
        run_empty(&ctx);

        assert_eq!(app.theme.name, "first", "broken manifest must keep the last good theme");
        assert_eq!(with_theme_resources(|r| r.source().cloned()), Some(source.clone()));
        let kept_texture = with_theme_resources(|r| r.texture("header_mascot").map(|t| (t.id(), t.size()))).expect("mascot texture");
        assert_eq!(kept_texture, second_texture, "broken manifest must keep the last good resources");
        assert_eq!(with_theme_resources(|r| r.fonts().0.map(|b| b.to_vec())), Some(font_b.clone()));

        std::fs::write(package.join("theme.json"), serde_json::to_vec(&package_manifest("recovered", true)).unwrap()).unwrap();
        std::thread::sleep(Duration::from_millis(1100));
        app.watch_theme_file(&ctx);
        run_empty(&ctx);
        run_empty(&ctx);

        assert_eq!(app.theme.name, "recovered", "corrected manifest must recover without reselection");
        assert_eq!(with_theme_resources(|r| r.source().cloned()), Some(source));
        assert_eq!(with_theme_resources(|r| r.texture("header_mascot").map(|t| t.size())), Some([7, 2]));
        assert_eq!(font_definition(&ctx, "theme_regular"), Some(font_b));
    }

    #[test]
    fn theme_v2_help_tip_question_centered() {
        let ctx = egui::Context::default();
        let bounds = screen(560.0, 180.0);
        setup_fonts(&ctx, &theme::dark(), None, None, 1.0);
        for scale in [1.0, 1.25, 1.5, 2.0] {
            ctx.set_pixels_per_point(scale);
            let output = run_frame(&ctx, bounds, vec![], scale as f64, |ctx| {
                root_frame(ctx, bounds, |ui| {
                    ui_kit::HelpTip::new("tip").show(ui);
                });
            });
            let circle = output.shapes.iter().find_map(|s| match &s.shape {
                egui::Shape::Circle(c) => Some(c.center),
                _ => None,
            }).expect("help circle");
            let mark = output.shapes.iter().find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == "?" => Some(t.visual_bounding_rect().center()),
                _ => None,
            }).expect("question mark");
            let offset = (mark - circle) * ctx.pixels_per_point();
            assert!(offset.length() < 0.01, "{scale}x: {offset:?} px");
        }
    }

    #[test]
    fn theme_v2_screen_560px_layout_and_search_under_sentence_preserve() {
        let _root = profile_root();
        let ctx = egui::Context::default();
        run_empty(&ctx);
        let dirname = format!("layout-{}", unique());
        let package = theme::dir().join(&dirname);
        std::fs::create_dir_all(package.join("assets")).unwrap();
        std::fs::write(package.join("assets/mascot.png"), png(6, 6, [10, 20, 30, 255])).unwrap();
        std::fs::write(package.join("assets/ornament.png"), png(5, 5, [40, 50, 60, 255])).unwrap();
        std::fs::write(package.join("theme.json"), serde_json::to_vec(&package_manifest("layout", false)).unwrap()).unwrap();
        let key = format!("{}{dirname}", theme::PACK_PREFIX);
        let loaded = theme::load_in(&theme::dir(), &key).unwrap();
        apply_loaded_theme(&ctx, &loaded).unwrap();

        let mut app = test_app(&ctx, loaded.theme.clone(), loaded.source.clone());
        app.s.theme = key;

        let narrow_screen = screen(560.0, 800.0);
        theme_assets::test_reset_texture_reads();
        let mut origin = egui::Pos2::ZERO;
        let download = run_frame(&ctx, narrow_screen, Vec::new(), 1.0, |ctx| {
            root_frame(ctx, narrow_screen, |ui| {
                origin = ui.min_rect().min;
                app.ui_download(ui);
            });
        });
        let omnibox = ui_kit::test_take_omnibox_rects().into_iter().next().expect("main omnibox");
        assert!((omnibox.height() - ui_kit::Heights::current().hero).abs() < 0.01);
        assert!((omnibox.top() - origin.y - 96.0).abs() < 0.5, "omnibox axis must stay at y=96, got {} from origin {}", omnibox.top() - origin.y, origin);
        assert!(narrow_screen.contains_rect(omnibox));
        assert!(theme_assets::test_texture_reads("header_mascot") > 0, "page header mascot must be wired");
        assert_sprite_uv(&download, "header_mascot");

        theme_assets::test_reset_texture_reads();
        ui_kit::test_take_help_tips();
        let settings = run_frame(&ctx, narrow_screen, Vec::new(), 1.1, |ctx| {
            root_frame(ctx, narrow_screen, |ui| app.ui_settings(ui));
        });
        assert!(theme_assets::test_texture_reads("header_mascot") > 0, "section header mascot must be wired");
        assert!(theme_assets::test_texture_reads("corner_ornament") > 0, "settings card ornament must be wired at 560");
        assert_sprite_uv(&settings, "corner_ornament");
        assert_sprite_uv(&settings, "divider_center_icon");
        let tips = ui_kit::test_take_help_tips();
        assert!(!tips.is_empty());
        for (rect, _) in &tips {
            assert!(
                rect.left() >= narrow_screen.left() && rect.right() <= narrow_screen.right(),
                "help tip {rect:?} must stay horizontally inside {narrow_screen:?}"
            );
            if rect.top() < narrow_screen.bottom() && rect.bottom() > narrow_screen.top() {
                assert!(
                    rect.top() >= narrow_screen.top(),
                    "visible help tip {rect:?} must start inside the viewport"
                );
            }
        }

        let narrow = screen(380.0, 800.0);
        theme_assets::test_reset_texture_reads();
        run_frame(&ctx, narrow, Vec::new(), 1.2, |ctx| {
            root_frame(ctx, narrow, |ui| app.ui_settings(ui));
        });
        assert_eq!(theme_assets::test_texture_reads("header_mascot"), 0, "mascot must give way on narrow screens");
        assert_eq!(theme_assets::test_texture_reads("corner_ornament"), 0, "ornament must give way on narrow screens");

        let navbar = run_frame(&ctx, narrow_screen, Vec::new(), 1.25, |ctx| {
            root_frame(ctx, narrow_screen, |ui| app.ui_navbar(ui));
        });
        assert_sprite_uv(&navbar, "app_logo_override");

        // Реальный многошаговый ввод мышью: наведение, нажатие, отпускание, уход.
        ui_kit::test_take_help_tips();
        run_frame(&ctx, narrow_screen, Vec::new(), 1.3, |ctx| {
            root_frame(ctx, narrow_screen, |ui| app.ui_settings(ui));
        });
        let tips = ui_kit::test_take_help_tips();
        let (tip_rect, tip_text) = tips
            .into_iter()
            .find(|(rect, _)| narrow_screen.contains_rect(*rect))
            .expect("visible help tip");
        let center = tip_rect.center();
        let mut time = 1.4;
        let mut frame = |events: Vec<egui::Event>, app: &mut App| {
            time += 0.1;
            run_frame(&ctx, narrow_screen, events, time, |ctx| {
                root_frame(ctx, narrow_screen, |ui| app.ui_settings(ui));
            })
        };
        frame(vec![egui::Event::PointerMoved(center)], &mut app);
        // egui разрешает попадание под курсор на следующем кадре.
        let hover = frame(Vec::new(), &mut app);
        assert!(output_text(&hover).iter().any(|text| text == &tip_text), "hover must open the real help popup");
        frame(
            vec![egui::Event::PointerButton {
                pos: center,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::default(),
            }],
            &mut app,
        );
        frame(
            vec![egui::Event::PointerButton {
                pos: center,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::default(),
            }],
            &mut app,
        );
        let away = screen(560.0, 800.0).left_top() + egui::vec2(8.0, 8.0);
        let moved = frame(vec![egui::Event::PointerMoved(away)], &mut app);
        assert!(output_text(&moved).iter().any(|text| text == &tip_text), "clicked help must stay open after the pointer leaves");
        frame(
            vec![egui::Event::PointerButton {
                pos: away,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::default(),
            }],
            &mut app,
        );
        frame(
            vec![egui::Event::PointerButton {
                pos: away,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::default(),
            }],
            &mut app,
        );
        let closed = frame(Vec::new(), &mut app);
        assert!(!output_text(&closed).iter().any(|text| text == &tip_text), "outside click must close the help popup");

        // Поиск: RU/EN исходные слова при sentence и preserve.
        let cases = [
            (theme::TextCase::Sentence, vgd::i18n::UiLang::Ru, "папка", "папка загрузок"),
            (theme::TextCase::Sentence, vgd::i18n::UiLang::En, "folder", "download folder"),
            (theme::TextCase::Preserve, vgd::i18n::UiLang::Ru, "папка", "папка загрузок"),
            (theme::TextCase::Preserve, vgd::i18n::UiLang::En, "folder", "download folder"),
            (theme::TextCase::Sentence, vgd::i18n::UiLang::Ru, "covers", "дозаполнить обложки и теги в папке"),
            (theme::TextCase::Sentence, vgd::i18n::UiLang::En, "обложки", "backfill missing covers & tags in folder"),
            (theme::TextCase::Preserve, vgd::i18n::UiLang::Ru, "covers", "дозаполнить обложки и теги в папке"),
            (theme::TextCase::Preserve, vgd::i18n::UiLang::En, "обложки", "backfill missing covers & tags in folder"),
        ];
        for (case, lang, query, expected) in cases {
            vgd::i18n::set(lang);
            let mut themed = loaded.theme.clone();
            themed.desktop_v2.as_mut().unwrap().typography = Some(theme::Typography {
                text_case: Some(case),
                ..Default::default()
            });
            apply_loaded_theme(
                &ctx,
                &theme::LoadedTheme { source: loaded.source.clone(), theme: themed.clone() },
            )
            .unwrap();
            app.theme = themed;
            app.set_search = query.to_owned();
            settings_ui::test_take_search_found();
            run_frame(&ctx, narrow_screen, Vec::new(), time + 0.1, |ctx| {
                root_frame(ctx, narrow_screen, |ui| app.ui_settings(ui));
            });
            time += 0.1;
            let hits = settings_ui::test_take_search_found();
            assert!(
                hits.iter().any(|(_, label, _, _)| label == expected),
                "query {query:?} ({case:?}, {lang:?}) must find {expected:?}, got {hits:?}"
            );
        }

        app.set_search.clear();
        vgd::i18n::set(vgd::i18n::UiLang::Ru);
        let mut sentence = loaded.theme.clone();
        sentence.desktop_v2.as_mut().unwrap().typography = Some(theme::Typography {
            text_case: Some(theme::TextCase::Sentence),
            ..Default::default()
        });
        apply_loaded_theme(&ctx, &theme::LoadedTheme { source: loaded.source.clone(), theme: sentence }).unwrap();
        let sentence_frame = run_frame(&ctx, narrow_screen, Vec::new(), time + 0.1, |ctx| {
            root_frame(ctx, narrow_screen, |ui| app.ui_settings(ui));
        });
        assert!(output_text(&sentence_frame).iter().any(|text| text == "Папка загрузок"));
        let mut preserve = loaded.theme.clone();
        preserve.desktop_v2.as_mut().unwrap().typography = Some(theme::Typography {
            text_case: Some(theme::TextCase::Preserve),
            ..Default::default()
        });
        apply_loaded_theme(&ctx, &theme::LoadedTheme { source: loaded.source.clone(), theme: preserve }).unwrap();
        let preserve_frame = run_frame(&ctx, narrow_screen, Vec::new(), time + 0.2, |ctx| {
            root_frame(ctx, narrow_screen, |ui| app.ui_settings(ui));
        });
        assert!(output_text(&preserve_frame).iter().any(|text| text == "папка загрузок"));
        vgd::i18n::set(vgd::i18n::UiLang::System);
    }
}
