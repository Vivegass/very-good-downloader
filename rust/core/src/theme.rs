//! Темы оформления окна: цвета, скругление углов, шрифт и набор значков.
//!
//! Встроенные темы зашиты в программу, свои лежат файлами JSON в
//! `%APPDATA%\VeryGoodDownloader\themes\` — одна тема = один файл, им можно делиться.
//! В файле можно указать не все поля: недостающие берутся из тёмной темы.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::appinfo::data_dir;

pub mod m3;
use m3::M3;
use crate::i18n::tr;
use crate::tr_format;

/// Цвет «#rrggbb».
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb(pub [u8; 3]);

impl Rgb {
    pub const fn hex(v: u32) -> Self {
        Rgb([(v >> 16) as u8, (v >> 8) as u8, v as u8])
    }
    pub fn to_hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.0[0], self.0[1], self.0[2])
    }
    pub fn parse(s: &str) -> Option<Self> {
        let h = s.trim().trim_start_matches('#');
        let h: String = match h.len() {
            3 => h.chars().flat_map(|c| [c, c]).collect(),
            6 => h.to_string(),
            _ => return None,
        };
        u32::from_str_radix(&h, 16).ok().map(Rgb::hex)
    }
    /// Яркость 0..1 — чтобы понять, светлая тема или тёмная.
    pub fn luma(self) -> f32 {
        let [r, g, b] = self.0;
        (0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32) / 255.0
    }
}

impl Serialize for Rgb {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_hex())
    }
}

impl<'de> Deserialize<'de> for Rgb {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Rgb::parse(&s)
            .ok_or_else(|| serde::de::Error::custom(crate::i18n::trf(
                "цвет «{s}» — нужно #rrggbb",
                "color «{s}» — expected #rrggbb",
                &[("s", &s)],
            )))
    }
}

/// Цвет с прозрачностью: читается «#rrggbb» или «#rrggbbaa», пишется «#rrggbbaa».
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rgba(pub [u8; 4]);

impl Rgba {
    pub fn to_hex(self) -> String {
        format!(
            "#{:02x}{:02x}{:02x}{:02x}",
            self.0[0], self.0[1], self.0[2], self.0[3]
        )
    }
    pub fn parse(s: &str) -> Option<Self> {
        let h = s.trim().trim_start_matches('#');
        if h.len() != 6 && h.len() != 8 {
            return None;
        }
        if !h.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let mut out = [0u8; 4];
        for i in 0..h.len() / 2 {
            out[i] = u8::from_str_radix(&h[i * 2..i * 2 + 2], 16).ok()?;
        }
        if h.len() == 6 {
            out[3] = 0xff;
        }
        Some(Rgba(out))
    }
}

impl Serialize for Rgba {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_hex())
    }
}

impl<'de> Deserialize<'de> for Rgba {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Rgba::parse(&s).ok_or_else(|| {
            serde::de::Error::custom(crate::i18n::trf(
                "цвет «{s}» — нужно #rrggbb или #rrggbbaa",
                "color «{s}» — expected #rrggbb or #rrggbbaa",
                &[("s", &s)],
            ))
        })
    }
}

/// Путь к ресурсу темы относительно папки `assets/` пакета.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AssetPath(pub String);

impl AssetPath {
    pub fn new(s: impl Into<String>) -> Self {
        AssetPath(s.into())
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// Шрифт интерфейса.
pub fn fonts() -> Vec<(&'static str, &'static str)> {
    vec![
        ("mono", tr("моноширинный", "monospace")),
        ("sans", "segoe ui"),
        ("roboto", "roboto"),
    ]
}
/// Набор значков.
pub fn icon_sets() -> Vec<(&'static str, &'static str)> {
    vec![
        ("line", tr("тонкие", "thin")),
        ("symbols", tr("символы", "symbols")),
    ]
}

/// Раскладка и форма — задаются только в файле темы (в окне не редактируются).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout {
    /// навигация: "left" / "top" / "bottom"
    pub nav: String,
    /// подписи под значками навигации (false — только значки)
    pub nav_labels: bool,
    /// ширина левой навигации; от 140 — значок и подпись в строку
    pub nav_width: f32,
    /// в навигации: "logo" — значок программы, "name" — значок и название, "none" — ничего
    pub header: String,
    /// ширина колонки с содержимым
    pub column: f32,
    /// карточки: "fill" — заливка, "outline" — рамка, "none" — без фона
    pub cards: String,
    /// под карточками: "none" / "shadow" — тень / "glow" — свечение цвета акцента
    pub shadow: String,
    /// плотность: высота строк и кнопок (0.8 — компактно, 1.3 — просторно)
    pub density: f32,
    /// внутренние отступы (ещё растут вместе со скруглением)
    pub padding: f32,
    /// кнопки: "pill" — скруглённые, "rect" — прямоугольные, "outline" — контур, "flat" — плоские,
    /// "tonal" — как в Material 3: главная залита акцентом, обычные — тональные (цвет pill), маленькие — контурные
    pub buttons: String,
    /// скругление кнопок в точках (100 — «таблетка» целиком); -1 — по radius темы
    pub button_radius: f32,
    /// скругление поля для ссылок в точках; -1 — по radius темы
    pub field_radius: f32,
    /// выбранный пункт навигации: "block" — подсветка всего пункта, "pill" — «таблетка» вокруг значка (Navigation Rail)
    pub nav_indicator: String,
    /// тумблеры: "classic" — как в тёмной, "m3" — крупные, с рамкой в выключенном виде (Material 3 Switch)
    pub switch: String,
    /// фон окна — градиент сверху вниз из 2–3 цветов (пусто — сплошной цвет bg)
    pub background: Vec<Rgb>,
    /// картинка PNG из папки тем поверх фона ("" — без картинки)
    pub background_image: String,
    /// непрозрачность картинки 0..1
    pub image_opacity: f32,
    /// размер шрифта (1 — обычный)
    pub font_scale: f32,
    /// жирные заголовки страниц и разделов
    pub bold_headings: bool,
    /// подписи разделов настроек: "lower" — как есть, "upper" — ПРОПИСНЫМИ
    pub caps: String,
}

impl Default for Layout {
    fn default() -> Self {
        Layout {
            nav: "left".into(),
            nav_labels: true,
            nav_width: 76.0,
            header: "logo".into(),
            column: 640.0,
            cards: "fill".into(),
            shadow: "none".into(),
            density: 1.0,
            padding: 1.0,
            buttons: "pill".into(),
            button_radius: -1.0,
            field_radius: -1.0,
            nav_indicator: "block".into(),
            switch: "classic".into(),
            background: Vec::new(),
            background_image: String::new(),
            image_opacity: 0.25,
            font_scale: 1.0,
            bold_headings: false,
            caps: "lower".into(),
        }
    }
}

fn one_of(v: &mut String, allowed: &[&str]) {
    if !allowed.contains(&v.as_str()) {
        *v = allowed[0].to_string();
    }
}

fn clamp(v: &mut f32, lo: f32, hi: f32, def: f32) {
    *v = if v.is_finite() { v.clamp(lo, hi) } else { def };
}

impl Layout {
    pub fn sanitize(&mut self) {
        one_of(&mut self.nav, &["left", "top", "bottom"]);
        one_of(&mut self.header, &["logo", "name", "none"]);
        one_of(&mut self.cards, &["fill", "outline", "none"]);
        one_of(&mut self.shadow, &["none", "shadow", "glow"]);
        one_of(
            &mut self.buttons,
            &["pill", "rect", "outline", "flat", "tonal"],
        );
        one_of(&mut self.nav_indicator, &["block", "pill"]);
        one_of(&mut self.switch, &["classic", "m3"]);
        clamp(&mut self.button_radius, -1.0, 100.0, -1.0);
        clamp(&mut self.field_radius, -1.0, 100.0, -1.0);
        one_of(&mut self.caps, &["lower", "upper"]);
        clamp(&mut self.nav_width, 60.0, 260.0, 76.0);
        clamp(&mut self.column, 420.0, 1200.0, 640.0);
        clamp(&mut self.density, 0.7, 1.6, 1.0);
        clamp(&mut self.padding, 0.5, 2.5, 1.0);
        clamp(&mut self.image_opacity, 0.0, 1.0, 0.25);
        clamp(&mut self.font_scale, 0.8, 1.4, 1.0);
        self.background.truncate(3);
        // картинка — только имя файла в папке тем
        if self.background_image.contains(['/', '\\', ':'])
            || self.background_image.starts_with('.')
        {
            self.background_image.clear();
        }
    }
}

fn clamp_opt(v: &mut Option<f32>, lo: f32, hi: f32) {
    match v {
        Some(x) if x.is_finite() => *x = x.clamp(lo, hi),
        Some(_) => *v = None,
        None => {}
    }
}

fn clamp_pair(v: &mut Option<[f32; 2]>, lo: f32, hi: f32) {
    match v {
        Some(p) if p.iter().all(|x| x.is_finite()) => {
            p[0] = p[0].clamp(lo, hi);
            p[1] = p[1].clamp(lo, hi);
        }
        Some(_) => *v = None,
        None => {}
    }
}

// ---------- оформление рабочего стола v2 ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextCase {
    Lowercase,
    Sentence,
    Preserve,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageMode {
    Cover,
    Tile,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CornerStyle {
    Rounded,
    Sharp,
    PixelStepped,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RowStyle {
    Divided,
    Card,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DividerStyle {
    Solid,
    None,
    Dashed,
    Ornament,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StatusStyle {
    Text,
    Pill,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SwitchStyle {
    M3Pill,
    IosSmooth,
    PixelCapsule,
    Square,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextureFilter {
    Linear,
    Nearest,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DesktopThemeV2 {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub typography: Option<Typography>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_background: Option<WindowBackground>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub topbar: Option<Topbar>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surfaces: Option<Surfaces>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rows: Option<Rows>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dividers: Option<Dividers>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub controls: Option<Controls>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assets: Option<Assets>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Typography {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_regular: Option<AssetPath>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_bold: Option<AssetPath>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_scale: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pixel_snap: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_case: Option<TextCase>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WindowBackground {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub solid: Option<Rgb>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gradient: Option<Gradient>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<BackgroundImage>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Gradient {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colors: Option<Vec<Rgb>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub angle_deg: Option<f32>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BackgroundImage {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<AssetPath>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<ImageMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f32>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Topbar {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bg: Option<Rgb>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bottom_border: Option<Border>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow: Option<Shadow>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Surfaces {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card: Option<Surface>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub container: Option<Surface>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Surface {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corner_style: Option<CornerStyle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow: Option<Shadow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame_9slice: Option<NineSlice>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Shadow {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<[f32; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blur: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spread: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Rgba>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Border {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Rgba>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NineSlice {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<AssetPath>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub insets: Option<[u32; 4]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<f32>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Rows {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row_style: Option<RowStyle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row_bg: Option<Rgb>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row_hover_bg: Option<Rgb>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub padding: Option<[f32; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row_gap: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface: Option<Surface>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Dividers {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub divider_style: Option<DividerStyle>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Controls {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status_style: Option<StatusStyle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bg_alpha: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status_palette: Option<StatusPalette>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub switch_style: Option<SwitchStyle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index_badge: Option<IndexBadge>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StatusPalette {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ready: Option<Chip>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub neutral: Option<Chip>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<Chip>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<Chip>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Chip {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bg: Option<Rgb>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fg: Option<Rgb>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct IndexBadge {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bg: Option<Rgb>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fg: Option<Rgb>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border: Option<Border>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Assets {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub texture_filter: Option<TextureFilter>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_logo_override: Option<AssetPath>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header_mascot: Option<AssetPath>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mascot_anchor: Option<MascotAnchor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corner_ornament: Option<AssetPath>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub divider_center_icon: Option<AssetPath>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home_corner_sprite: Option<HomeCornerSprite>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section_mascots: Option<BTreeMap<String, AssetPath>>,
    /// Optional image overrides for the top navigation icons.
    /// Keys: "download", "settings", "subs", "log".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nav_icons: Option<BTreeMap<String, AssetPath>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MascotAnchor {
    Inline,
    PerchedTopLeft,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HomeCornerAnchor {
    BottomLeft,
    BottomRight,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HomeCornerSprite {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<AssetPath>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<HomeCornerAnchor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<f32>,
}

impl Typography {
    fn sanitize(&mut self) {
        clamp_opt(&mut self.font_scale, 0.8, 1.4);
    }
}

impl Gradient {
    fn sanitize(&mut self) {
        if let Some(c) = &mut self.colors {
            c.truncate(3);
        }
    }
}

impl BackgroundImage {
    fn sanitize(&mut self) {
        clamp_opt(&mut self.opacity, 0.0, 1.0);
    }
}

impl Shadow {
    fn sanitize(&mut self) {
        clamp_pair(&mut self.offset, -64.0, 64.0);
        clamp_opt(&mut self.blur, 0.0, 64.0);
        clamp_opt(&mut self.spread, 0.0, 64.0);
    }
}

impl Border {
    fn sanitize(&mut self) {
        clamp_opt(&mut self.width, 0.0, 8.0);
    }
}

impl NineSlice {
    fn sanitize(&mut self) {
        clamp_opt(&mut self.scale, 0.25, 8.0);
    }
}

impl Surface {
    fn sanitize(&mut self) {
        clamp_opt(&mut self.radius, 0.0, 64.0);
        if let Some(s) = &mut self.shadow {
            s.sanitize();
        }
        if let Some(n) = &mut self.frame_9slice {
            n.sanitize();
            // выбранный срез без пути или без отступов TRBL не имеет смысла
            let has_path = n.path.as_ref().is_some_and(|p| !p.is_empty());
            if !has_path || n.insets.is_none() {
                self.frame_9slice = None;
            }
        }
    }
}

impl WindowBackground {
    fn sanitize(&mut self) {
        if let Some(g) = &mut self.gradient {
            g.sanitize();
            // градиенту нужно 2 или 3 цвета
            if g.colors.as_ref().map_or(true, |c| c.len() < 2) {
                self.gradient = None;
            }
        }
        if let Some(img) = &mut self.image {
            img.sanitize();
            // картинке нужен путь
            if img.path.as_ref().map_or(true, |p| p.is_empty()) {
                self.image = None;
            }
        }
        // фон — одна альтернатива; картинка важнее градиента, градиент важнее цвета
        if self.image.is_some() {
            self.gradient = None;
            self.solid = None;
        } else if self.gradient.is_some() {
            self.solid = None;
        }
    }
}

impl Topbar {
    fn sanitize(&mut self) {
        if let Some(b) = &mut self.bottom_border {
            b.sanitize();
        }
        if let Some(s) = &mut self.shadow {
            s.sanitize();
        }
    }
}

impl Surfaces {
    fn sanitize(&mut self) {
        if let Some(s) = &mut self.card {
            s.sanitize();
        }
        if let Some(s) = &mut self.container {
            s.sanitize();
        }
    }
}

impl Rows {
    fn sanitize(&mut self) {
        clamp_pair(&mut self.padding, 0.0, 24.0);
        clamp_opt(&mut self.row_gap, 0.0, 24.0);
        if let Some(s) = &mut self.surface {
            s.sanitize();
        }
    }
}

impl IndexBadge {
    fn sanitize(&mut self) {
        clamp_opt(&mut self.size, 12.0, 48.0);
        clamp_opt(&mut self.radius, 0.0, 64.0);
        if let Some(b) = &mut self.border {
            b.sanitize();
        }
    }
}

impl Controls {
    fn sanitize(&mut self) {
        clamp_opt(&mut self.bg_alpha, 0.0, 1.0);
        if let Some(b) = &mut self.index_badge {
            b.sanitize();
        }
    }
}

/// Убрать пустые объекты рекурсивно; `true` — объект стал пустым.
fn prune_empty_objects(v: &mut serde_json::Value) -> bool {
    if let serde_json::Value::Object(m) = v {
        let keys: Vec<String> = m.keys().cloned().collect();
        for k in keys {
            let empty = match m.get_mut(&k) {
                Some(x) => prune_empty_objects(x),
                None => false,
            };
            if empty {
                m.remove(&k);
            }
        }
        return m.is_empty();
    }
    false
}

/// Убрать `None`, если после рекурсивной чистки в нём не осталось полей.
fn prune_opt<T>(v: &mut Option<T>)
where
    T: Serialize + serde::de::DeserializeOwned,
{
    let Some(x) = v else { return };
    let Ok(mut val) = serde_json::to_value(&*x) else {
        return;
    };
    if prune_empty_objects(&mut val) {
        *v = None;
    } else if let Ok(n) = serde_json::from_value(val) {
        *x = n;
    }
}

impl DesktopThemeV2 {
    /// Привести вложенные значения к допустимым и убрать пустые объекты.
    pub fn sanitize(&mut self) {
        if let Some(x) = &mut self.typography {
            x.sanitize();
        }
        if let Some(x) = &mut self.window_background {
            x.sanitize();
        }
        if let Some(x) = &mut self.topbar {
            x.sanitize();
        }
        if let Some(x) = &mut self.surfaces {
            x.sanitize();
        }
        if let Some(x) = &mut self.rows {
            x.sanitize();
        }
        if let Some(x) = &mut self.controls {
            x.sanitize();
        }
        if let Some(assets) = &mut self.assets {
            if let Some(mascots) = &mut assets.section_mascots {
                mascots.retain(|_, path| !path.is_empty());
                if mascots.is_empty() {
                    assets.section_mascots = None;
                }
            }
            if let Some(icons) = &mut assets.nav_icons {
                icons.retain(|key, path| {
                    matches!(key.as_str(), "download" | "settings" | "subs" | "log")
                        && !path.is_empty()
                });
                if icons.is_empty() {
                    assets.nav_icons = None;
                }
            }
            if let Some(sprite) = &mut assets.home_corner_sprite {
                if sprite.path.as_ref().is_some_and(|path| !path.is_empty()) {
                    clamp_opt(&mut sprite.scale, 0.25, 4.0);
                } else {
                    assets.home_corner_sprite = None;
                }
            }
        }
        self.prune();
    }

    fn prune(&mut self) {
        prune_opt(&mut self.typography);
        prune_opt(&mut self.window_background);
        prune_opt(&mut self.topbar);
        prune_opt(&mut self.surfaces);
        prune_opt(&mut self.rows);
        prune_opt(&mut self.dividers);
        prune_opt(&mut self.controls);
        prune_opt(&mut self.assets);
    }

    pub fn is_empty(&self) -> bool {
        serde_json::to_value(self)
            .ok()
            .and_then(|v| v.as_object().map(|m| m.is_empty()))
            .unwrap_or(true)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Theme {
    pub name: String,
    /// множитель скругления углов: 0 — квадратные, 1 — как в тёмной, 2 — вдвое круглее
    pub radius: f32,
    /// "mono" / "sans" (Segoe UI) / "roboto" (Roboto, если установлен, иначе Segoe UI)
    pub font: String,
    /// "line" (Segoe MDL2) / "symbols" (обычные символы ↓ ⚙ ☰)
    pub icons: String,
    pub bg: Rgb,
    pub sidebar: Rgb,
    pub sidebar_line: Rgb,
    pub surface: Rgb,
    pub surface_hi: Rgb,
    pub pill: Rgb,
    pub border: Rgb,
    pub divider: Rgb,
    pub outline: Rgb,
    pub window: Rgb,
    pub field: Rgb,
    pub selection: Rgb,
    pub text: Rgb,
    pub text_hover: Rgb,
    pub muted: Rgb,
    pub faint: Rgb,
    pub accent: Rgb,
    pub accent_hover: Rgb,
    pub on_accent: Rgb,
    pub toggle_off: Rgb,
    pub knob_off: Rgb,
    pub knob_on: Rgb,
    pub track: Rgb,
    pub ok: Rgb,
    pub ok_bg: Rgb,
    pub err: Rgb,
    pub warn: Rgb,
    pub warn_bg: Rgb,
    /// раскладка и форма (только в файле)
    pub layout: Layout,
    /// Material 3: seed и роли схемы (для Android — ColorScheme); у тем не на M3 — нет
    #[serde(skip_serializing_if = "Option::is_none")]
    pub m3: Option<M3>,
    /// Оформление рабочего стола v2 (только в файле; старые поля выше не меняются)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub desktop_v2: Option<DesktopThemeV2>,
}

impl Default for Theme {
    fn default() -> Self {
        dark()
    }
}

impl Theme {
    /// Все цвета с подписями — для редактора (порядок = порядок на экране).
    pub fn colors_mut(&mut self) -> Vec<(&'static str, &mut Rgb)> {
        vec![
            (tr("фон", "background"), &mut self.bg),
            (tr("боковая панель", "sidebar"), &mut self.sidebar),
            (tr("край боковой панели", "sidebar edge"), &mut self.sidebar_line),
            (tr("карточки и кнопки", "cards and buttons"), &mut self.surface),
            (tr("наведение", "hover"), &mut self.surface_hi),
            (tr("маленькие кнопки", "pills"), &mut self.pill),
            (tr("рамки", "borders"), &mut self.border),
            (tr("разделители в карточках", "card dividers"), &mut self.divider),
            (tr("рамка пустой очереди", "empty queue border"), &mut self.outline),
            (tr("всплывающие окна", "pop-ups"), &mut self.window),
            (tr("поля ввода", "input fields"), &mut self.field),
            (tr("выделение текста", "selection"), &mut self.selection),
            (tr("текст", "text"), &mut self.text),
            (tr("текст при наведении", "hover text"), &mut self.text_hover),
            (tr("приглушённый текст", "muted text"), &mut self.muted),
            (tr("бледный текст", "faint text"), &mut self.faint),
            (tr("акцент (главная кнопка)", "accent (primary button)"), &mut self.accent),
            (tr("акцент при наведении", "accent hover"), &mut self.accent_hover),
            (tr("текст на акценте", "text on accent"), &mut self.on_accent),
            (tr("тумблер выключен", "switch off"), &mut self.toggle_off),
            (tr("кружок тумблера выкл.", "off thumb."), &mut self.knob_off),
            (tr("кружок тумблера вкл.", "on thumb."), &mut self.knob_on),
            (tr("полоса прогресса", "progress bar"), &mut self.track),
            (tr("готово", "done"), &mut self.ok),
            (tr("фон зелёных плашек", "success background"), &mut self.ok_bg),
            (tr("ошибка", "error"), &mut self.err),
            (tr("внимание", "caution"), &mut self.warn),
            (tr("фон жёлтых плашек", "caution background"), &mut self.warn_bg),
        ]
    }

    pub fn is_light(&self) -> bool {
        self.bg.luma() > 0.5
    }

    /// Привести к допустимым значениям (после чтения чужого файла).
    pub fn sanitize(&mut self) {
        if !self.radius.is_finite() {
            self.radius = 1.0;
        }
        self.radius = self.radius.clamp(0.0, 3.0);
        if !fonts().iter().any(|(k, _)| *k == self.font) {
            self.font = "mono".into();
        }
        if !icon_sets().iter().any(|(k, _)| *k == self.icons) {
            self.icons = "line".into();
        }
        self.name = self.name.trim().to_string();
        if self.name.is_empty() {
            self.name = tr("без названия", "untitled").into();
        }
        self.layout.sanitize();
        if let Some(v2) = &mut self.desktop_v2 {
            v2.sanitize();
            if v2.is_empty() {
                self.desktop_v2 = None;
            }
        }
    }
}

/// Текущая тёмная тема (по умолчанию) — в духе cobalt.tools.
pub fn dark() -> Theme {
    Theme {
        name: tr("тёмная", "dark").into(),
        radius: 1.0,
        font: "mono".into(),
        icons: "line".into(),
        bg: Rgb::hex(0x000000),
        sidebar: Rgb::hex(0x0b0b0b),
        sidebar_line: Rgb::hex(0x161616),
        surface: Rgb::hex(0x151515),
        surface_hi: Rgb::hex(0x222222),
        pill: Rgb::hex(0x1b1b1b),
        border: Rgb::hex(0x2a2a2a),
        divider: Rgb::hex(0x202020),
        outline: Rgb::hex(0x1c1c1c),
        window: Rgb::hex(0x101010),
        field: Rgb::hex(0x0d0d0d),
        selection: Rgb::hex(0x444444),
        text: Rgb::hex(0xe8e8e8),
        text_hover: Rgb::hex(0xffffff),
        muted: Rgb::hex(0x8c8c8c),
        faint: Rgb::hex(0x555555),
        accent: Rgb::hex(0xf2f2f2),
        accent_hover: Rgb::hex(0xffffff),
        on_accent: Rgb::hex(0x000000),
        toggle_off: Rgb::hex(0x3a3a3a),
        knob_off: Rgb::hex(0x9a9a9a),
        knob_on: Rgb::hex(0x000000),
        track: Rgb::hex(0x2c2c2c),
        ok: Rgb::hex(0x74d680),
        ok_bg: Rgb::hex(0x101610),
        err: Rgb::hex(0xf06e6e),
        warn: Rgb::hex(0xe8b44c),
        warn_bg: Rgb::hex(0x1d180c),
        m3: None,
        desktop_v2: None,
        layout: Layout::default(),
    }
}

/// Светлая с синим акцентом.
pub fn light() -> Theme {
    Theme {
        name: tr("светлая", "light").into(),
        radius: 1.0,
        font: "mono".into(),
        icons: "line".into(),
        bg: Rgb::hex(0xf6f6f4),
        sidebar: Rgb::hex(0xecebe8),
        sidebar_line: Rgb::hex(0xdddcd8),
        surface: Rgb::hex(0xffffff),
        surface_hi: Rgb::hex(0xe9e9e6),
        pill: Rgb::hex(0xf3f3f1),
        border: Rgb::hex(0xd6d5d1),
        divider: Rgb::hex(0xe8e7e3),
        outline: Rgb::hex(0xdcdbd7),
        window: Rgb::hex(0xffffff),
        field: Rgb::hex(0xf0efec),
        selection: Rgb::hex(0xc9d7f7),
        text: Rgb::hex(0x1a1a1a),
        text_hover: Rgb::hex(0x000000),
        muted: Rgb::hex(0x5c5c5c),
        faint: Rgb::hex(0x7a7a77),
        accent: Rgb::hex(0x3b6cf0),
        accent_hover: Rgb::hex(0x2c58d4),
        on_accent: Rgb::hex(0xffffff),
        toggle_off: Rgb::hex(0xcfcfcb),
        knob_off: Rgb::hex(0xffffff),
        knob_on: Rgb::hex(0xffffff),
        track: Rgb::hex(0xe0dfdb),
        ok: Rgb::hex(0x2e9a45),
        ok_bg: Rgb::hex(0xe6f4e8),
        err: Rgb::hex(0xd0433f),
        warn: Rgb::hex(0xa86d12),
        warn_bg: Rgb::hex(0xfbf0da),
        m3: None,
        desktop_v2: None,
        layout: Layout::default(),
    }
}

/// Цветная: тёмно-фиолетовая с оранжевым акцентом, обычный шрифт, круглые углы.
pub fn sunset() -> Theme {
    Theme {
        name: tr("закат", "sunset").into(),
        radius: 1.6,
        font: "sans".into(),
        icons: "line".into(),
        bg: Rgb::hex(0x1a1025),
        sidebar: Rgb::hex(0x140c1d),
        sidebar_line: Rgb::hex(0x2a1a38),
        surface: Rgb::hex(0x2a1b3a),
        surface_hi: Rgb::hex(0x3a2650),
        pill: Rgb::hex(0x30203f),
        border: Rgb::hex(0x4a3260),
        divider: Rgb::hex(0x3a2650),
        outline: Rgb::hex(0x3a2650),
        window: Rgb::hex(0x22152f),
        field: Rgb::hex(0x160d20),
        selection: Rgb::hex(0x6a3a6a),
        text: Rgb::hex(0xf5e9ff),
        text_hover: Rgb::hex(0xffffff),
        muted: Rgb::hex(0xb39cc8),
        faint: Rgb::hex(0x6f5a85),
        accent: Rgb::hex(0xff8a5c),
        accent_hover: Rgb::hex(0xffa47e),
        on_accent: Rgb::hex(0x1a1025),
        toggle_off: Rgb::hex(0x4a3260),
        knob_off: Rgb::hex(0xb39cc8),
        knob_on: Rgb::hex(0x1a1025),
        track: Rgb::hex(0x3a2650),
        ok: Rgb::hex(0x7ee0a0),
        ok_bg: Rgb::hex(0x1b2a26),
        err: Rgb::hex(0xff6b8a),
        warn: Rgb::hex(0xffc861),
        warn_bg: Rgb::hex(0x2e2020),
        m3: None,
        desktop_v2: None,
        layout: Layout::default(),
    }
}

/// Совсем другая: зелёный терминал, квадратные углы.
pub fn terminal() -> Theme {
    Theme {
        name: tr("терминал", "terminal").into(),
        radius: 0.0,
        font: "mono".into(),
        icons: "line".into(),
        bg: Rgb::hex(0x050a05),
        sidebar: Rgb::hex(0x081008),
        sidebar_line: Rgb::hex(0x1a3a1a),
        surface: Rgb::hex(0x0a160a),
        surface_hi: Rgb::hex(0x123012),
        pill: Rgb::hex(0x0c1a0c),
        border: Rgb::hex(0x1f4a1f),
        divider: Rgb::hex(0x143014),
        outline: Rgb::hex(0x1a3a1a),
        window: Rgb::hex(0x081008),
        field: Rgb::hex(0x030703),
        selection: Rgb::hex(0x1f5a1f),
        text: Rgb::hex(0x7dff8a),
        text_hover: Rgb::hex(0xc8ffd0),
        muted: Rgb::hex(0x3fae4c),
        faint: Rgb::hex(0x2a6a30),
        accent: Rgb::hex(0x7dff8a),
        accent_hover: Rgb::hex(0xc8ffd0),
        on_accent: Rgb::hex(0x031003),
        toggle_off: Rgb::hex(0x1f4a1f),
        knob_off: Rgb::hex(0x3fae4c),
        knob_on: Rgb::hex(0x031003),
        track: Rgb::hex(0x143014),
        ok: Rgb::hex(0x7dff8a),
        ok_bg: Rgb::hex(0x0c200c),
        err: Rgb::hex(0xff5f56),
        warn: Rgb::hex(0xffd75f),
        warn_bg: Rgb::hex(0x1c1a08),
        m3: None,
        desktop_v2: None,
        layout: Layout::default(),
    }
}

/// Неон: навигация сверху с названием, карточки-рамки со свечением, градиент, контурные кнопки.
pub fn neon() -> Theme {
    Theme {
        name: tr("неон", "neon").into(),
        radius: 0.6,
        font: "mono".into(),
        icons: "line".into(),
        bg: Rgb::hex(0x0b0820),
        sidebar: Rgb::hex(0x0e0a26),
        sidebar_line: Rgb::hex(0x2c1f5c),
        surface: Rgb::hex(0x140f33),
        surface_hi: Rgb::hex(0x231a52),
        pill: Rgb::hex(0x120d2c),
        border: Rgb::hex(0x4b2f8f),
        divider: Rgb::hex(0x261c55),
        outline: Rgb::hex(0x3a2a78),
        window: Rgb::hex(0x120d2e),
        field: Rgb::hex(0x08061a),
        selection: Rgb::hex(0x5a2a8a),
        text: Rgb::hex(0xeae6ff),
        text_hover: Rgb::hex(0xffffff),
        muted: Rgb::hex(0xa79fd6),
        faint: Rgb::hex(0x6e66a3),
        accent: Rgb::hex(0xff3df0),
        accent_hover: Rgb::hex(0xff7af5),
        on_accent: Rgb::hex(0x14001a),
        toggle_off: Rgb::hex(0x2c2160),
        knob_off: Rgb::hex(0xa79fd6),
        knob_on: Rgb::hex(0x14001a),
        track: Rgb::hex(0x261c55),
        ok: Rgb::hex(0x3dffc5),
        ok_bg: Rgb::hex(0x0b2228),
        err: Rgb::hex(0xff4f7b),
        warn: Rgb::hex(0xffd23d),
        warn_bg: Rgb::hex(0x231a14),
        m3: None,
        desktop_v2: None,
        layout: Layout {
            nav: "top".into(),
            header: "name".into(),
            cards: "outline".into(),
            shadow: "glow".into(),
            buttons: "outline".into(),
            background: vec![Rgb::hex(0x0b0820), Rgb::hex(0x1a0b2e), Rgb::hex(0x061428)],
            bold_headings: true,
            caps: "upper".into(),
            column: 700.0,
            ..Layout::default()
        },
    }
}

/// Облако: светлая и мягкая — навигация снизу одними значками, просторно, круглые плоские кнопки, тени.
pub fn cloud() -> Theme {
    Theme {
        name: tr("облако", "cloud").into(),
        radius: 2.0,
        font: "sans".into(),
        icons: "line".into(),
        bg: Rgb::hex(0xf3f1fb),
        sidebar: Rgb::hex(0xffffff),
        sidebar_line: Rgb::hex(0xe4e0f3),
        surface: Rgb::hex(0xffffff),
        surface_hi: Rgb::hex(0xece8fb),
        pill: Rgb::hex(0xf1eefc),
        border: Rgb::hex(0xdcd6f0),
        divider: Rgb::hex(0xeeebf8),
        outline: Rgb::hex(0xd9d3ef),
        window: Rgb::hex(0xffffff),
        field: Rgb::hex(0xf6f4fd),
        selection: Rgb::hex(0xd6cdfb),
        text: Rgb::hex(0x24213a),
        text_hover: Rgb::hex(0x000000),
        muted: Rgb::hex(0x5d5878),
        faint: Rgb::hex(0x7f7a99),
        accent: Rgb::hex(0x7b61ff),
        accent_hover: Rgb::hex(0x6448f0),
        on_accent: Rgb::hex(0xffffff),
        toggle_off: Rgb::hex(0xd9d3ef),
        knob_off: Rgb::hex(0xffffff),
        knob_on: Rgb::hex(0xffffff),
        track: Rgb::hex(0xe4e0f3),
        ok: Rgb::hex(0x22955a),
        ok_bg: Rgb::hex(0xe5f6ec),
        err: Rgb::hex(0xd23f5e),
        warn: Rgb::hex(0x9a6a00),
        warn_bg: Rgb::hex(0xfbf1d9),
        m3: None,
        desktop_v2: None,
        layout: Layout {
            nav: "bottom".into(),
            nav_labels: false,
            header: "none".into(),
            shadow: "shadow".into(),
            density: 1.15,
            buttons: "flat".into(),
            background: vec![Rgb::hex(0xf7f0ff), Rgb::hex(0xeef3ff)],
            font_scale: 1.08,
            ..Layout::default()
        },
    }
}

/// Бумага: газетная — широкая левая панель со строками, квадратные углы, прямоугольные кнопки, прописные заголовки.
pub fn paper() -> Theme {
    Theme {
        name: tr("бумага", "paper").into(),
        radius: 0.0,
        font: "mono".into(),
        icons: "line".into(),
        bg: Rgb::hex(0xf2ede1),
        sidebar: Rgb::hex(0xe8e1d0),
        sidebar_line: Rgb::hex(0x1b1b1b),
        surface: Rgb::hex(0xfbf8f0),
        surface_hi: Rgb::hex(0xe9e2d0),
        pill: Rgb::hex(0xf2ede1),
        border: Rgb::hex(0x1b1b1b),
        divider: Rgb::hex(0xcfc6b0),
        outline: Rgb::hex(0x1b1b1b),
        window: Rgb::hex(0xfbf8f0),
        field: Rgb::hex(0xffffff),
        selection: Rgb::hex(0xf5c4b8),
        text: Rgb::hex(0x141414),
        text_hover: Rgb::hex(0x000000),
        muted: Rgb::hex(0x4f4a40),
        faint: Rgb::hex(0x6f695c),
        accent: Rgb::hex(0xd8361a),
        accent_hover: Rgb::hex(0xb52a10),
        on_accent: Rgb::hex(0xffffff),
        toggle_off: Rgb::hex(0xc9c0aa),
        knob_off: Rgb::hex(0xfbf8f0),
        knob_on: Rgb::hex(0xffffff),
        track: Rgb::hex(0xd9d0bb),
        ok: Rgb::hex(0x1f7a3a),
        ok_bg: Rgb::hex(0xe3eedb),
        err: Rgb::hex(0xc0261a),
        warn: Rgb::hex(0x8a5a00),
        warn_bg: Rgb::hex(0xf5e7c4),
        m3: None,
        desktop_v2: None,
        layout: Layout {
            nav_width: 190.0,
            header: "name".into(),
            cards: "outline".into(),
            buttons: "rect".into(),
            density: 0.95,
            font_scale: 1.04,
            bold_headings: true,
            caps: "upper".into(),
            column: 720.0,
            ..Layout::default()
        },
    }
}

/// Тема Material 3 из схемы: роли M3 → цвета окна, форма — по шкале M3.
/// Соответствие полей ролям — в README (раздел «Material 3»).
pub fn from_m3(name: &str, m: &M3) -> Theme {
    let s = m.roles();
    let dark = m.dark;
    let tone = |p: m3::Palette, light: f64, dark_t: f64| p.tone(if dark { dark_t } else { light });
    let (ok, warn) = (m3::success(), m3::warning());
    Theme {
        name: name.into(),
        radius: 1.0,
        font: "roboto".into(),
        icons: "line".into(),
        bg: s.surface,
        sidebar: s.surface,
        sidebar_line: s.surface,
        surface: s.surface_container,
        surface_hi: s.surface_container_highest,
        pill: s.secondary_container,
        border: s.outline,
        divider: s.outline_variant,
        outline: s.outline_variant,
        window: s.surface_container_high,
        field: s.surface_container_highest,
        selection: s.primary_container,
        text: s.on_surface,
        text_hover: s.on_surface,
        muted: s.on_surface_variant,
        faint: s.outline,
        accent: s.primary,
        accent_hover: m3::blend(s.primary, s.on_primary, 0.08),
        on_accent: s.on_primary,
        toggle_off: s.surface_container_highest,
        knob_off: s.outline,
        knob_on: s.on_primary,
        track: s.secondary_container,
        ok: tone(ok, 40.0, 80.0),
        ok_bg: tone(ok, 90.0, 30.0),
        err: s.error,
        warn: tone(warn, 40.0, 80.0),
        warn_bg: tone(warn, 90.0, 30.0),
        layout: Layout {
            nav_width: 80.0,
            nav_indicator: "pill".into(),
            buttons: "tonal".into(),
            button_radius: 100.0,
            field_radius: 4.0,
            switch: "m3".into(),
            density: 1.1,
            padding: 1.15,
            font_scale: 1.05,
            bold_headings: true,
            ..Layout::default()
        },
        m3: Some(M3 {
            seed: m.seed,
            dark,
            scheme: Some(s),
        }),
        desktop_v2: None,
    }
}

/// Material 3 из базового seed (#6750a4), тёмная и светлая.
pub fn material(dark: bool) -> Theme {
    let m = M3 {
        seed: m3::BASELINE_SEED,
        dark,
        scheme: None,
    };
    from_m3(
        if dark {
            "material 3"
        } else {
            tr("material 3 светлая", "material 3 light")
        },
        &m,
    )
}

/// Встроенные темы: ключ в настройках ("" — тёмная) и сама тема.
pub fn builtins() -> Vec<(&'static str, Theme)> {
    vec![
        ("", dark()),
        ("light", light()),
        ("sunset", sunset()),
        ("terminal", terminal()),
        ("neon", neon()),
        ("cloud", cloud()),
        ("paper", paper()),
        ("material", material(true)),
        ("material-light", material(false)),
    ]
}

/// Убрать комментарии `// …` и `/* … */` (вне строк) — в файлах тем их можно писать.
pub fn strip_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut it = text.chars().peekable();
    let mut in_str = false;
    while let Some(c) = it.next() {
        if in_str {
            out.push(c);
            if c == '\\' {
                if let Some(n) = it.next() {
                    out.push(n);
                }
            } else if c == '"' {
                in_str = false;
            }
            continue;
        }
        match (c, it.peek()) {
            ('"', _) => {
                in_str = true;
                out.push(c);
            }
            ('/', Some('/')) => {
                for n in it.by_ref() {
                    if n == '\n' {
                        out.push('\n');
                        break;
                    }
                }
            }
            ('/', Some('*')) => {
                it.next();
                let mut prev = ' ';
                for n in it.by_ref() {
                    if prev == '*' && n == '/' {
                        break;
                    }
                    prev = n;
                }
            }
            _ => out.push(c),
        }
    }
    out
}

/// Пример темы со всеми полями и пояснениями — кладётся в папку тем.
pub const EXAMPLE_FILE: &str = "_пример — все поля.json";
pub const EXAMPLE: &str = include_str!("theme_example.json");

/// Положить в папку тем пример со всеми полями (если его там ещё нет).
pub fn ensure_example(dir: &Path) {
    let p = dir.join(EXAMPLE_FILE);
    if !p.exists() {
        let _ = std::fs::create_dir_all(dir);
        let _ = std::fs::write(p, EXAMPLE);
    }
}

pub const FILE_PREFIX: &str = "file:";

/// Папка своих тем.
pub fn dir() -> PathBuf {
    data_dir().join("themes")
}

/// Прочитать тему из файла (имя, если не задано, ещё не подставлено).
fn read_theme(path: &Path) -> Result<(Theme, bool), String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| {
            crate::tr_format!(
                "не прочитать {}: {}",
                "couldn't read {}: {}",
                path.display(),
                e
            )
        })?;
    let file = path
        .file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_default();
    let bad = |e: serde_json::Error| {
        // «expected `,` at line 5 column 3» → понятнее по-русски
        let m = e
            .to_string()
            .replace(" at line ", tr(" — строка ", "— line"))
            .replace(" column ", tr(", столбец ", ", column"));
        crate::tr_format!(
            "«{}» не прочитан: {}",
            "couldn't read «{}»: {}",
            file,
            m
        )
    };
    let v: serde_json::Value =
        serde_json::from_str(&strip_comments(text.trim_start_matches('\u{feff}'))).map_err(bad)?;
    let named = v
        .get("name")
        .and_then(|n| n.as_str())
        .is_some_and(|s| !s.trim().is_empty());
    // Тема на Material 3: всё, что не задано в файле, — из ролей схемы (seed → роли → цвета окна).
    let v = match v.get("m3") {
        Some(m) if v.is_object() => {
            let m: M3 = serde_json::from_value(m.clone()).map_err(bad)?;
            let mut base = serde_json::to_value(from_m3("", &m)).map_err(bad)?;
            merge(&mut base, v);
            base
        }
        _ => v,
    };
    let t: Theme = serde_json::from_value(v).map_err(bad)?;
    Ok((t, named))
}

/// Прочитать тему из файла; без названия в файле берётся имя файла.
pub fn read_from(path: &Path) -> Result<Theme, String> {
    let (mut t, named) = read_theme(path)?;
    if !named {
        t.name = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
    }
    t.sanitize();
    Ok(t)
}

/// Наложить значения из файла поверх готовых (вложенные объекты — по полям).
fn merge(base: &mut serde_json::Value, over: serde_json::Value) {
    match (base, over) {
        (serde_json::Value::Object(b), serde_json::Value::Object(o)) => {
            for (k, v) in o {
                match b.get_mut(&k) {
                    Some(slot) => merge(slot, v),
                    None => {
                        b.insert(k, v);
                    }
                }
            }
        }
        (b, o) => *b = o,
    }
}

/// Записать тему в файл (папка создаётся).
pub fn write_to(path: &Path, t: &Theme) -> Result<(), String> {
    if let Some(p) = path.parent() {
        let _ = std::fs::create_dir_all(p);
    }
    let text = serde_json::to_string_pretty(t).map_err(|e| e.to_string())?;
    std::fs::write(path, text).map_err(|e| {
        crate::tr_format!(
            "не записать {}: {}",
            "couldn't write {}: {}",
            path.display(),
            e
        )
    })
}

/// Свои темы из папки: (имя файла без .json, тема), по названию.
pub fn list_custom_in(dir: &Path) -> Vec<(String, Theme)> {
    list_custom_report(dir).0
}

/// Свои темы из папки и ошибки чтения файлов, которые не удалось прочитать.
pub fn list_custom_report(dir: &Path) -> (Vec<(String, Theme)>, Vec<String>) {
    let mut out = Vec::new();
    let mut errors = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension()
                .and_then(|x| x.to_str())
                .map(|x| x.eq_ignore_ascii_case("json"))
                != Some(true)
            {
                continue;
            }
            let stem = p
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            match read_from(&p) {
                Ok(t) => out.push((stem, t)),
                Err(e) => errors.push(e),
            }
        }
    }
    out.sort_by_key(|(_, t)| t.name.to_lowercase());
    errors.sort();
    (out, errors)
}

pub fn list_custom() -> (Vec<(String, Theme)>, Vec<String>) {
    list_custom_report(&dir())
}

/// Имя файла из названия темы: без запрещённых в Windows знаков.
pub fn slug(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                ' '
            } else {
                c
            }
        })
        .collect();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let s = s.trim_matches('.').trim().to_string();
    let s: String = s.chars().take(60).collect();
    if s.is_empty() {
        tr("тема", "theme").into()
    } else {
        s
    }
}

/// Свободное имя файла для темы в папке: «моя тема», «моя тема 2»…
pub fn free_stem_in(dir: &Path, name: &str) -> String {
    let base = slug(name);
    let mut stem = base.clone();
    let mut n = 2;
    while dir.join(format!("{stem}.json")).exists() {
        stem = format!("{base} {n}");
        n += 1;
    }
    stem
}

pub const PACK_PREFIX: &str = "pack:";

/// Откуда взята тема.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ThemeSource {
    /// Встроенная тема (`key` как в настройках: "", "light", "material"…).
    Builtin { key: String },
    /// Файл `<stem>.json` в папке тем.
    File { stem: String },
    /// Пакет — папка с `theme.json` и ресурсами в `assets/`.
    Package { dirname: String },
}

/// Тема вместе с источником.
#[derive(Clone, Debug, PartialEq)]
pub struct LoadedTheme {
    pub source: ThemeSource,
    pub theme: Theme,
}

fn source_key(s: &ThemeSource) -> String {
    match s {
        ThemeSource::Builtin { key } => format!("builtin:{key}"),
        ThemeSource::File { stem } => format!("{FILE_PREFIX}{stem}"),
        ThemeSource::Package { dirname } => format!("{PACK_PREFIX}{dirname}"),
    }
}

fn is_device_name(part: &str) -> bool {
    let base = part
        .split('.')
        .next()
        .unwrap_or(part)
        .trim()
        .to_ascii_uppercase();
    matches!(
        base.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || (base.len() == 4
        && (base.starts_with("COM") || base.starts_with("LPT"))
        && matches!(base.as_bytes()[3], b'1'..=b'9'))
}

fn check_name(part: &str) -> Result<(), String> {
    if part.is_empty() {
        return Err(tr("пустая часть пути", "empty path part").into());
    }
    if part == "." || part == ".." {
        return Err(tr_format!(
            "«{}» нельзя: переход по папкам запрещён",
            "«{}» is not allowed: moving between folders is forbidden",
            part
        ));
    }
    if part.ends_with('.') || part.ends_with(' ') {
        return Err(tr_format!(
            "«{}»: точка или пробел в конце недопустимы",
            "«{}»: a trailing dot or space is not allowed",
            part
        ));
    }
    if part.chars().any(|c| c.is_control()) {
        return Err(tr_format!(
            "«{}»: управляющие символы недопустимы",
            "«{}»: control characters are not allowed",
            part
        ));
    }
    if is_device_name(part) {
        return Err(tr_format!(
            "«{}»: зарезервированное имя Windows",
            "«{}»: reserved Windows name",
            part
        ));
    }
    Ok(())
}

/// Проверить путь ресурса до какой-либо нормализации: относительный, через «/».
fn safe_relative(p: &str) -> Result<(), String> {
    if p.is_empty() {
        return Err(tr("пустой путь", "empty path").into());
    }
    if p.contains('\\') {
        return Err(tr(
            "обратный слэш недопустим: пишите путь через «/»",
            "backslash is not allowed: use «/»",
        )
        .into());
    }
    if p.contains(':') {
        return Err(tr(
            "двоеточие недопустимо в пути ресурса",
            "colon is not allowed in an asset path",
        )
        .into());
    }
    if p.starts_with('/') {
        return Err(tr("абсолютный путь недопустим", "absolute path is not allowed").into());
    }
    for part in p.split('/') {
        check_name(part)?;
    }
    Ok(())
}

/// Проверить имя источника (`stem` или папки пакета): один элемент пути.
fn safe_name(part: &str) -> Result<(), String> {
    if part.contains(['/', '\\', ':']) {
        return Err(tr_format!(
            "имя «{}» недопустимо: нужен один элемент пути",
            "«{}» is not allowed here: expected a single path element",
            part
        ));
    }
    check_name(part)
}

fn package_root(dir: &Path, dirname: &str) -> Result<PathBuf, String> {
    safe_name(dirname)?;
    let root = dir.join(dirname);
    let dir_c = std::fs::canonicalize(dir).map_err(|e| {
        tr_format!(
            "не открыть папку тем {}: {}",
            "couldn't open themes folder {}: {}",
            dir.display(),
            e
        )
    })?;
    let root_c = std::fs::canonicalize(&root).map_err(|e| {
        tr_format!(
            "не открыть пакет {}: {}",
            "couldn't open package {}: {}",
            root.display(),
            e
        )
    })?;
    if !root_c.starts_with(&dir_c) {
        return Err(tr_format!(
            "пакет «{}» указывает за пределы папки тем",
            "package «{}» points outside the themes folder",
            dirname
        ));
    }
    Ok(root_c)
}

/// Файл темы для источника: `<stem>.json` или `пакет/theme.json`.
pub fn manifest_in(dir: &Path, source: &ThemeSource) -> Result<PathBuf, String> {
    match source {
        ThemeSource::Builtin { .. } => {
            Err(tr("у встроенной темы нет файла", "a built-in theme has no file").into())
        }
        ThemeSource::File { stem } => {
            safe_name(stem)?;
            Ok(dir.join(format!("{stem}.json")))
        }
        ThemeSource::Package { dirname } => {
            let root = package_root(dir, dirname)?;
            let m = root.join("theme.json");
            let mc = std::fs::canonicalize(&m).map_err(|e| {
                tr_format!(
                    "не найти описание пакета {}: {}",
                    "couldn't find package manifest {}: {}",
                    m.display(),
                    e
                )
            })?;
            if !mc.starts_with(&root) {
                return Err(tr_format!(
                    "описание «{}» указывает за пределы пакета",
                    "manifest «{}» points outside the package",
                    m.display()
                ));
            }
            if !mc.is_file() {
                return Err(tr_format!(
                    "«{}» — не файл",
                    "«{}» is not a file",
                    m.display()
                ));
            }
            Ok(mc)
        }
    }
}

/// Проверить ресурс пакета и вернуть его настоящий путь.
fn resolve_asset(dir: &Path, dirname: &str, p: &str) -> Result<PathBuf, String> {
    safe_relative(p)?;
    let root = package_root(dir, dirname)?;
    let assets = root.join("assets");
    let assets_c = std::fs::canonicalize(&assets).map_err(|e| {
        tr_format!(
            "не открыть папку ресурсов {}: {}",
            "couldn't open assets folder {}: {}",
            assets.display(),
            e
        )
    })?;
    if !assets_c.starts_with(&root) {
        return Err(tr_format!(
            "папка ресурсов «{}» указывает за пределы пакета",
            "assets folder «{}» points outside the package",
            assets.display()
        ));
    }
    let target = assets.join(p);
    let target_c = std::fs::canonicalize(&target).map_err(|e| {
        tr_format!(
            "не найти ресурс {}: {}",
            "couldn't find asset {}: {}",
            p, e
        )
    })?;
    if !target_c.starts_with(&assets_c) {
        return Err(tr_format!(
            "ресурс «{}» указывает за пределы папки assets",
            "asset «{}» points outside the assets folder",
            p
        ));
    }
    if !target_c.is_file() {
        return Err(tr_format!(
            "ресурс «{}» — не файл",
            "asset «{}» is not a file",
            p
        ));
    }
    Ok(target_c)
}

/// Прочитать ресурс темы из пакета (путь — относительно `assets/`).
pub fn read_asset_in(
    dir: &Path,
    source: &ThemeSource,
    path: &AssetPath,
) -> Result<Vec<u8>, String> {
    let dirname = match source {
        ThemeSource::Package { dirname } => dirname,
        _ => {
            return Err(tr(
                "ресурсы темы доступны только из пакета (папки с theme.json)",
                "theme assets are only available from a package (a folder with theme.json)",
            )
            .into())
        }
    };
    let target = resolve_asset(dir, dirname, path.as_str())?;
    std::fs::read(&target).map_err(|e| {
        tr_format!(
            "не прочитать ресурс {}: {}",
            "couldn't read asset {}: {}",
            path.as_str(),
            e
        )
    })
}

/// Ссылки на ресурсы v2 с ожидаемыми расширениями (в контексте применения).
fn push_ref<'a>(
    out: &mut Vec<(&'a AssetPath, &'static [&'static str])>,
    p: Option<&'a AssetPath>,
    e: &'static [&'static str],
) {
    if let Some(p) = p {
        if !p.is_empty() {
            out.push((p, e));
        }
    }
}

fn asset_refs(v2: &DesktopThemeV2) -> Vec<(&AssetPath, &'static [&'static str])> {
    const FONT: &[&str] = &["ttf", "otf"];
    const IMAGE: &[&str] = &["png", "jpg", "jpeg"];
    const SPRITE: &[&str] = &["png"];
    let mut out = Vec::new();
    if let Some(t) = &v2.typography {
        push_ref(&mut out, t.font_regular.as_ref(), FONT);
        push_ref(&mut out, t.font_bold.as_ref(), FONT);
    }
    if let Some(w) = &v2.window_background {
        if let Some(i) = &w.image {
            push_ref(&mut out, i.path.as_ref(), IMAGE);
        }
    }
    if let Some(s) = &v2.surfaces {
        for sf in [s.card.as_ref(), s.container.as_ref()].into_iter().flatten() {
            if let Some(n) = &sf.frame_9slice {
                push_ref(&mut out, n.path.as_ref(), SPRITE);
            }
        }
    }
    if let Some(r) = &v2.rows {
        if let Some(sf) = &r.surface {
            if let Some(n) = &sf.frame_9slice {
                push_ref(&mut out, n.path.as_ref(), SPRITE);
            }
        }
    }
    if let Some(a) = &v2.assets {
        for p in [
            a.app_logo_override.as_ref(),
            a.header_mascot.as_ref(),
            a.corner_ornament.as_ref(),
            a.divider_center_icon.as_ref(),
        ]
        .into_iter()
        .flatten()
        {
            push_ref(&mut out, Some(p), SPRITE);
        }
        push_ref(
            &mut out,
            a.home_corner_sprite.as_ref().and_then(|sprite| sprite.path.as_ref()),
            SPRITE,
        );
        if let Some(mascots) = &a.section_mascots {
            for path in mascots.values() {
                push_ref(&mut out, Some(path), SPRITE);
            }
        }
        if let Some(icons) = &a.nav_icons {
            for path in icons.values() {
                push_ref(&mut out, Some(path), SPRITE);
            }
        }
    }
    out
}

/// Проверить ссылки v2: вне пакета их быть не может, в пакете — нужное расширение и файл.
fn check_v2_assets(dir: &Path, source: &ThemeSource, theme: &Theme) -> Result<(), String> {
    let Some(v2) = &theme.desktop_v2 else {
        return Ok(());
    };
    let refs = asset_refs(v2);
    if refs.is_empty() {
        return Ok(());
    }
    let ThemeSource::Package { dirname } = source else {
        return Err(tr(
            "ресурсы темы (assets) можно указывать только в пакете — папке с theme.json",
            "theme assets can only be referenced from a package — a folder with theme.json",
        )
        .into());
    };
    for (p, exts) in refs {
        let ext = Path::new(p.as_str())
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_default();
        if !exts.contains(&ext.as_str()) {
            return Err(tr_format!(
                "«{}»: ожидался файл {}",
                "«{}»: expected a {} file",
                p.as_str(),
                exts.join("/")
            ));
        }
        resolve_asset(dir, dirname, p.as_str())?;
    }
    Ok(())
}

/// Загрузить тему по ключу: встроенная, `file:<stem>` или `pack:<папка>`.
pub fn load_in(dir: &Path, key: &str) -> Result<LoadedTheme, String> {
    if let Some(stem) = key.strip_prefix(FILE_PREFIX) {
        safe_name(stem)?;
        let path = dir.join(format!("{stem}.json"));
        let theme = read_from(&path)?;
        let source = ThemeSource::File {
            stem: stem.to_string(),
        };
        check_v2_assets(dir, &source, &theme)?;
        return Ok(LoadedTheme { source, theme });
    }
    if let Some(dirname) = key.strip_prefix(PACK_PREFIX) {
        safe_name(dirname)?;
        let source = ThemeSource::Package {
            dirname: dirname.to_string(),
        };
        let manifest = manifest_in(dir, &source)?;
        let (mut theme, named) = read_theme(&manifest)?;
        if !named {
            theme.name = dirname.to_string();
        }
        theme.sanitize();
        check_v2_assets(dir, &source, &theme)?;
        return Ok(LoadedTheme { source, theme });
    }
    builtins()
        .into_iter()
        .find(|(k, _)| *k == key)
        .map(|(_, theme)| LoadedTheme {
            source: ThemeSource::Builtin {
                key: key.to_string(),
            },
            theme,
        })
        .ok_or_else(|| {
            tr_format!(
                "тема «{}» не найдена",
                "theme «{}» not found",
                key
            )
        })
}

/// Темы из папки: файлы `<stem>.json` и пакеты с `theme.json`, с ошибками чтения.
pub fn catalog_in(dir: &Path) -> (Vec<LoadedTheme>, Vec<String>) {
    let mut out = Vec::new();
    let mut errors = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            if p.is_dir() {
                // папка без описания — не пакет, просто пропускаем
                if !p.join("theme.json").exists() {
                    continue;
                }
                match load_in(dir, &format!("{PACK_PREFIX}{name}")) {
                    Ok(l) => out.push(l),
                    Err(err) => errors.push(err),
                }
            } else if p
                .extension()
                .and_then(|x| x.to_str())
                .map(|x| x.eq_ignore_ascii_case("json"))
                == Some(true)
            {
                let stem = p
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                match load_in(dir, &format!("{FILE_PREFIX}{stem}")) {
                    Ok(l) => out.push(l),
                    Err(err) => errors.push(err),
                }
            }
        }
    }
    out.sort_by(|a, b| source_key(&a.source).cmp(&source_key(&b.source)));
    errors.sort();
    (out, errors)
}

/// Где лежит картинка старого `layout.background_image`:
/// для файла темы — в папке тем, для пакета — в папке пакета.
pub fn legacy_image_path(dir: &Path, source: &ThemeSource, name: &str) -> Option<PathBuf> {
    if name.is_empty() || name.contains(['/', '\\', ':']) || name.starts_with('.') {
        return None;
    }
    match source {
        ThemeSource::Builtin { .. } => None,
        ThemeSource::File { .. } => Some(dir.join(name)),
        ThemeSource::Package { dirname } => {
            safe_name(dirname).ok()?;
            Some(dir.join(dirname).join(name))
        }
    }
}

/// Тема по ключу из настроек; нет такой — тёмная.
pub fn load(key: &str) -> Theme {
    if !key.starts_with(FILE_PREFIX) && !key.starts_with(PACK_PREFIX) {
        return builtins()
            .into_iter()
            .find(|(k, _)| *k == key)
            .map(|(_, t)| t)
            .unwrap_or_else(dark);
    }
    load_in(&dir(), key)
        .map(|l| l.theme)
        .unwrap_or_else(|_| dark())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgb_hex() {
        assert_eq!(Rgb::parse("#1a2B3c"), Some(Rgb([0x1a, 0x2b, 0x3c])));
        assert_eq!(Rgb::parse("fff"), Some(Rgb([255, 255, 255])));
        assert_eq!(Rgb::parse("#12345"), None);
        assert_eq!(Rgb::hex(0x0b0c0d).to_hex(), "#0b0c0d");
    }

    #[test]
    fn write_read_roundtrip() {
        let dir = std::env::temp_dir().join(format!("vgd-theme-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut t = sunset();
        t.name = "мой: закат?".into();
        t.accent = Rgb::hex(0x123456);
        let stem = free_stem_in(&dir, &t.name);
        assert_eq!(stem, "мой закат");
        let path = dir.join(format!("{stem}.json"));
        write_to(&path, &t).unwrap();
        assert_eq!(read_from(&path).unwrap(), t);
        assert_eq!(free_stem_in(&dir, &t.name), "мой закат 2");
        let list = list_custom_in(&dir);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].0, "мой закат");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn partial_file_falls_back_to_dark() {
        let dir = std::env::temp_dir().join(format!("vgd-theme-part-{}", std::process::id()));
        let path = dir.join("x.json");
        let _ = std::fs::create_dir_all(&dir);
        std::fs::write(
            &path,
            r##"{"accent": "#ff0000", "radius": 99, "icons": "что-то"}"##,
        )
        .unwrap();
        let t = read_from(&path).unwrap();
        assert_eq!(t.accent, Rgb::hex(0xff0000));
        assert_eq!(t.bg, dark().bg);
        assert_eq!(t.radius, 3.0);
        assert_eq!(t.icons, "line");
        assert_eq!(t.name, "x");
        std::fs::write(&path, r##"{"bg": "красный"}"##).unwrap();
        assert!(read_from(&path).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn example_has_every_field_and_parses() {
        let v: serde_json::Value = serde_json::from_str(&strip_comments(EXAMPLE)).unwrap();
        let t: Theme = serde_json::from_value(v.clone()).unwrap();
        let full = serde_json::to_value(dark()).unwrap();
        let keys =
            |v: &serde_json::Value| v.as_object().unwrap().keys().cloned().collect::<Vec<_>>();
        assert_eq!(keys(&v), keys(&full), "в примере должны быть все поля темы");
        assert_eq!(
            keys(&v["layout"]),
            keys(&full["layout"]),
            "и все поля layout"
        );
        let mut s = t.clone();
        s.sanitize();
        assert_eq!(s, t, "значения примера — допустимые");
    }

    #[test]
    fn comments_and_strings() {
        let j = strip_comments("{\"a\": \"http://x\", // c\n /* b */ \"b\": \"q\\\"//\"}");
        let v: serde_json::Value = serde_json::from_str(&j).unwrap();
        assert_eq!(v["a"], "http://x");
        assert_eq!(v["b"], "q\"//");
    }

    #[test]
    fn m3_from_seed_file() {
        // В файле только seed — роли и цвета окна выводятся, явно заданное в файле остаётся.
        let dir = std::env::temp_dir().join(format!("vgd-theme-m3-{}", std::process::id()));
        let path = dir.join("m.json");
        let _ = std::fs::create_dir_all(&dir);
        std::fs::write(
            &path,
            r##"{"name": "синяя", "m3": {"seed": "#00639b", "dark": false}, "text": "#101010"}"##,
        )
        .unwrap();
        let t = read_from(&path).unwrap();
        let roles =
            t.m3.as_ref()
                .and_then(|m| m.scheme.clone())
                .expect("роли выведены");
        assert_eq!(t.bg, roles.surface);
        assert_eq!(t.accent, roles.primary);
        assert_eq!(t.text, Rgb::hex(0x101010));
        assert_eq!(t.layout.buttons, "tonal");
        assert!(t.is_light());
        // записали и прочитали — то же самое (роли сохраняются в файл для Android)
        write_to(&path, &t).unwrap();
        assert_eq!(read_from(&path).unwrap(), t);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn m3_baseline_close_to_spec() {
        // Базовая схема M3 (Material Theme Builder, seed #6750a4): primary тёмной — #d0bcff, светлой — #6750a4.
        let near = |a: Rgb, b: u32| {
            let b = Rgb::hex(b);
            let d = (0..3)
                .map(|i| (a.0[i] as i32 - b.0[i] as i32).abs())
                .max()
                .unwrap();
            assert!(d <= 28, "{} vs {}", a.to_hex(), b.to_hex());
        };
        let d = m3::Scheme::from_seed(m3::BASELINE_SEED, true);
        near(d.primary, 0xd0bcff);
        near(d.on_primary, 0x381e72);
        near(d.surface, 0x141218);
        near(d.on_surface, 0xe6e0e9);
        near(d.outline, 0x938f99);
        near(d.error, 0xf2b8b5);
        let l = m3::Scheme::from_seed(m3::BASELINE_SEED, false);
        near(l.primary, 0x6750a4);
        near(l.surface, 0xfef7ff);
        near(l.secondary_container, 0xe8def8);
        near(l.outline, 0x79747e);
    }

    #[test]
    fn builtins_are_sane() {
        for (_, t) in builtins() {
            let mut s = t.clone();
            s.sanitize();
            assert_eq!(s, t, "{}", t.name);
        }
    }

    #[test]
    fn old_settings_without_theme() {
        let s: crate::settings::Settings = serde_json::from_str(r#"{"playlist": false}"#).unwrap();
        assert_eq!(s.theme, "");
        assert_eq!(load(&s.theme), dark());
    }

    // ---------- v2 ----------

    fn v2_tmp(name: &str) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!(
            "vgd-theme-v2-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    fn fnv1a(s: &str) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in s.as_bytes() {
            h ^= *b as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        h
    }

    /// Отпечатки сняты с вывода ДО добавления v2 (имя темы заменено на `<name>`:
    /// оно зависит от языка интерфейса, остальное — нет).
    const BUILTIN_FINGERPRINTS: &[(&str, u64)] = &[
        ("", 0x52a29cab0461be67),
        ("light", 0xb270248b56c3e48d),
        ("sunset", 0x2515ba65531abc68),
        ("terminal", 0x9df98d77657160c5),
        ("neon", 0x39fd990f8a5874ec),
        ("cloud", 0x99a311b3828ede9d),
        ("paper", 0xd91ad83de80913ed),
        ("material", 0xeee551a2ed934e7e),
        ("material-light", 0x8873adbf46907908),
    ];

    #[test]
    fn theme_v2_builtins_byte_identical() {
        let all = builtins();
        assert_eq!(all.len(), BUILTIN_FINGERPRINTS.len());
        for ((k, t), (ek, eh)) in all.into_iter().zip(BUILTIN_FINGERPRINTS) {
            assert_eq!(k, *ek);
            assert_eq!(t.desktop_v2, None, "у встроенной {k:?} не должно быть v2");
            let mut v = serde_json::to_value(&t).unwrap();
            v["name"] = serde_json::Value::String("<name>".into());
            let s = serde_json::to_string_pretty(&v).unwrap();
            assert_eq!(fnv1a(&s), *eh, "встроенная тема {k:?} изменилась");
        }
    }

    #[test]
    fn theme_v2_optional_sections_omitted() {
        // v2 нет — в JSON её нет
        let v = serde_json::to_value(dark()).unwrap();
        assert!(v.get("desktop_v2").is_none());
        // пустые вложенные объекты убираются рекурсивно
        let mut t = dark();
        t.desktop_v2 = Some(DesktopThemeV2 {
            typography: Some(Typography {
                pixel_snap: Some(false),
                text_case: Some(TextCase::Lowercase),
                ..Typography::default()
            }),
            surfaces: Some(Surfaces {
                card: Some(Surface::default()),
                container: None,
            }),
            controls: Some(Controls {
                bg_alpha: Some(0.0),
                ..Controls::default()
            }),
            ..DesktopThemeV2::default()
        });
        t.sanitize();
        let v2 = t.desktop_v2.expect("явные false/0/enum сохраняются");
        let ty = v2.typography.expect("false и enum не пустые");
        assert_eq!(ty.pixel_snap, Some(false));
        assert_eq!(ty.text_case, Some(TextCase::Lowercase));
        assert!(v2.surfaces.is_none());
        assert_eq!(v2.controls.unwrap().bg_alpha, Some(0.0));
    }

    #[test]
    fn theme_v2_partial_does_not_materialize_defaults() {
        let v2: DesktopThemeV2 = serde_json::from_str(
            r#"{"typography":{"pixel_snap":true},"assets":{"texture_filter":"nearest"}}"#,
        )
        .unwrap();
        assert!(v2.window_background.is_none());
        assert!(v2.topbar.is_none());
        assert_eq!(v2.typography.unwrap().pixel_snap, Some(true));
        assert_eq!(
            v2.assets.unwrap().texture_filter,
            Some(TextureFilter::Nearest)
        );
    }

    #[test]
    fn theme_v2_enums_are_snake_case() {
        let j = |x: String| x;
        assert_eq!(j(serde_json::to_string(&TextCase::Sentence).unwrap()), "\"sentence\"");
        assert_eq!(
            j(serde_json::to_string(&SwitchStyle::M3Pill).unwrap()),
            "\"m3_pill\""
        );
        assert_eq!(
            j(serde_json::to_string(&SwitchStyle::IosSmooth).unwrap()),
            "\"ios_smooth\""
        );
        assert_eq!(
            j(serde_json::to_string(&CornerStyle::PixelStepped).unwrap()),
            "\"pixel_stepped\""
        );
        assert_eq!(
            j(serde_json::to_string(&DividerStyle::None).unwrap()),
            "\"none\""
        );
        assert_eq!(
            j(serde_json::to_string(&TextureFilter::Nearest).unwrap()),
            "\"nearest\""
        );
        assert_eq!(
            j(serde_json::to_string(&ImageMode::Cover).unwrap()),
            "\"cover\""
        );
    }

    #[test]
    fn theme_v2_rgba_hex() {
        assert_eq!(Rgba::parse("#112233"), Some(Rgba([0x11, 0x22, 0x33, 0xff])));
        assert_eq!(
            Rgba::parse("#11223344"),
            Some(Rgba([0x11, 0x22, 0x33, 0x44]))
        );
        assert_eq!(Rgba::parse("#12345"), None);
        assert_eq!(Rgba::parse("#zzzzzz"), None);
        assert_eq!(Rgba([1, 2, 3, 4]).to_hex(), "#01020304");
        let r: Rgba = serde_json::from_str("\"#aabbcc\"").unwrap();
        assert_eq!(r, Rgba([0xaa, 0xbb, 0xcc, 0xff]));
        assert_eq!(serde_json::to_string(&r).unwrap(), "\"#aabbccff\"");
    }

    #[test]
    fn theme_v2_clamps_values() {
        let mut v2: DesktopThemeV2 = serde_json::from_str(
            r##"{
                "typography": {"font_scale": 9.0},
                "surfaces": {"card": {
                    "radius": 999.0,
                    "shadow": {"offset": [100.0, -100.0], "blur": 999.0, "spread": -5.0},
                    "frame_9slice": {"path": "a.png", "insets": [1, 2, 3, 4], "scale": 99.0}
                }},
                "rows": {"padding": [99.0, -1.0], "row_gap": 99.0},
                "controls": {"bg_alpha": 5.0, "index_badge": {"radius": 999.0, "border": {"width": 99.0}}},
                "window_background": {"image": {"path": "bg.png", "opacity": 9.0}}
            }"##,
        )
        .unwrap();
        v2.sanitize();
        let ty = v2.typography.unwrap();
        assert_eq!(ty.font_scale, Some(1.4));
        let card = v2.surfaces.unwrap().card.unwrap();
        assert_eq!(card.radius, Some(64.0));
        let sh = card.shadow.unwrap();
        assert_eq!(sh.offset, Some([64.0, -64.0]));
        assert_eq!(sh.blur, Some(64.0));
        assert_eq!(sh.spread, Some(0.0));
        assert_eq!(card.frame_9slice.unwrap().scale, Some(8.0));
        let rows = v2.rows.unwrap();
        assert_eq!(rows.padding, Some([24.0, 0.0]));
        assert_eq!(rows.row_gap, Some(24.0));
        let c = v2.controls.unwrap();
        assert_eq!(c.bg_alpha, Some(1.0));
        let badge = c.index_badge.unwrap();
        assert_eq!(badge.radius, Some(64.0));
        assert_eq!(badge.border.unwrap().width, Some(8.0));
        assert_eq!(
            v2.window_background.unwrap().image.unwrap().opacity,
            Some(1.0)
        );
    }

    #[test]
    fn theme_v2_background_and_nine_slice_rules() {
        let mut wb: WindowBackground = serde_json::from_str(
            r##"{"solid":"#111111","gradient":{"colors":["#000000"]},"image":{"path":"x.png"}}"##,
        )
        .unwrap();
        wb.sanitize();
        assert!(wb.gradient.is_none(), "градиенту нужно 2–3 цвета");
        assert!(wb.image.is_some());
        assert!(wb.solid.is_none(), "одна альтернатива фона");

        let mut wb: WindowBackground = serde_json::from_str(
            r##"{"gradient":{"colors":["#000000","#111111","#222222","#333333"]}}"##,
        )
        .unwrap();
        wb.sanitize();
        assert_eq!(wb.gradient.unwrap().colors.unwrap().len(), 3);

        let mut wb: WindowBackground =
            serde_json::from_str(r##"{"image":{"mode":"tile","opacity":0.5}}"##).unwrap();
        wb.sanitize();
        assert!(wb.image.is_none(), "картинке нужен путь");

        let mut sf = Surface {
            frame_9slice: Some(NineSlice {
                path: Some(AssetPath::new("f.png")),
                insets: None,
                scale: None,
            }),
            ..Surface::default()
        };
        sf.sanitize();
        assert!(sf.frame_9slice.is_none(), "нужны путь и отступы TRBL");
    }

    #[test]
    fn theme_v2_m3_and_partial_roundtrip() {
        let dir = v2_tmp("m3");
        let path = dir.join("m.json");
        std::fs::write(
            &path,
            r##"{"m3":{"seed":"#00639b","dark":false},"desktop_v2":{"topbar":{"bg":"#123456"},"dividers":{"divider_style":"dashed"}}}"##,
        )
        .unwrap();
        let t = read_from(&path).unwrap();
        let v2 = t.desktop_v2.as_ref().unwrap();
        assert_eq!(v2.topbar.as_ref().unwrap().bg, Some(Rgb::hex(0x123456)));
        assert_eq!(
            v2.dividers.as_ref().unwrap().divider_style,
            Some(DividerStyle::Dashed)
        );
        assert!(v2.surfaces.is_none());
        assert_eq!(t.layout.buttons, "tonal");
        assert!(t.m3.is_some());
        write_to(&path, &t).unwrap();
        assert_eq!(read_from(&path).unwrap(), t);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn theme_v2_catalog_files_packages_and_errors() {
        let dir = v2_tmp("catalog");
        std::fs::write(dir.join("a.json"), r#"{"name":"A"}"#).unwrap();
        std::fs::create_dir_all(dir.join("b")).unwrap();
        std::fs::write(dir.join("b").join("theme.json"), r#"{}"#).unwrap();
        // коллизия имени: файл x.json и пакет x
        std::fs::write(dir.join("x.json"), r#"{"name":"file x"}"#).unwrap();
        std::fs::create_dir_all(dir.join("x")).unwrap();
        std::fs::write(dir.join("x").join("theme.json"), r#"{"name":"pack x"}"#).unwrap();
        // битые соседи не мешают остальным, ошибки сортируются
        std::fs::write(dir.join("bad.json"), "{").unwrap();
        std::fs::write(dir.join("zz.json"), "[").unwrap();
        // папка без theme.json — не пакет
        std::fs::create_dir_all(dir.join("notapackage")).unwrap();
        let (list, errs) = catalog_in(&dir);
        let srcs: Vec<_> = list.iter().map(|l| l.source.clone()).collect();
        assert_eq!(
            srcs,
            vec![
                ThemeSource::File {
                    stem: "a".into()
                },
                ThemeSource::File {
                    stem: "x".into()
                },
                ThemeSource::Package {
                    dirname: "b".into()
                },
                ThemeSource::Package {
                    dirname: "x".into()
                },
            ]
        );
        assert_eq!(
            load_in(&dir, "pack:b").unwrap().theme.name,
            "b",
            "пакет без названия берёт имя папки"
        );
        assert_eq!(errs.len(), 2);
        assert!(errs.windows(2).all(|w| w[0] <= w[1]), "ошибки должны быть отсортированы");
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn write_pkg(root: &std::path::Path, name: &str, json: &str, files: &[&str]) {
        let pkg = root.join(name);
        std::fs::create_dir_all(pkg.join("assets")).unwrap();
        std::fs::write(pkg.join("theme.json"), json).unwrap();
        for f in files {
            let p = pkg.join(f);
            if let Some(par) = p.parent() {
                std::fs::create_dir_all(par).unwrap();
            }
            std::fs::write(p, b"x").unwrap();
        }
    }

    #[test]
    fn theme_v2_valid_assets_and_legacy_anchor() {
        let dir = v2_tmp("assets");
        write_pkg(
            &dir,
            "skin",
            r##"{
                "name": "skin",
                "desktop_v2": {
                    "typography": {"font_regular": "fonts/ui.ttf"},
                    "window_background": {"image": {"path": "bg.jpg"}},
                    "assets": {"app_logo_override": "sprites/logo.png",
                               "nav_icons": {"download": "sprites/nav.png", "bogus": "sprites/nav.png"}},
                    "surfaces": {"card": {"frame_9slice": {"path": "sprites/frame.png", "insets": [1,2,3,4]}}}
                }
            }"##,
            &[
                "assets/fonts/ui.ttf",
                "assets/bg.jpg",
                "assets/sprites/logo.png",
                "assets/sprites/frame.png",
                "assets/sprites/nav.png",
            ],
        );
        let l = load_in(&dir, "pack:skin").unwrap();
        let v2 = l.theme.desktop_v2.as_ref().unwrap();
        let nav = v2.assets.as_ref().unwrap().nav_icons.as_ref().unwrap();
        assert!(nav.contains_key("download"));
        assert!(!nav.contains_key("bogus"), "unknown keys are dropped by sanitize");
        assert!(asset_refs(v2)
            .iter()
            .any(|(path, kinds)| path.as_str() == "sprites/nav.png" && *kinds == &["png"]));
        assert_eq!(
            l.source,
            ThemeSource::Package {
                dirname: "skin".into()
            }
        );
        let bytes = read_asset_in(
            &dir,
            &l.source,
            &AssetPath::new("sprites/logo.png"),
        )
        .unwrap();
        assert_eq!(bytes, b"x");
        // старая картинка: файл темы — в папке тем, пакет — в папке пакета
        assert_eq!(
            legacy_image_path(&dir, &l.source, "old.png"),
            Some(dir.join("skin").join("old.png"))
        );
        assert_eq!(
            legacy_image_path(
                &dir,
                &ThemeSource::File {
                    stem: "f".into()
                },
                "old.png"
            ),
            Some(dir.join("old.png"))
        );
        assert_eq!(
            legacy_image_path(
                &dir,
                &ThemeSource::Builtin {
                    key: "light".into()
                },
                "old.png"
            ),
            None
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn theme_v2_asset_errors_and_outside_package() {
        let dir = v2_tmp("asset-errors");
        // в файловой теме v2-ресурсы запрещены
        std::fs::write(
            dir.join("f.json"),
            r#"{"desktop_v2":{"assets":{"header_mascot":"a.png"}}}"#,
        )
        .unwrap();
        assert!(load_in(&dir, "file:f").is_err());
        assert!(read_asset_in(
            &dir,
            &ThemeSource::File {
                stem: "f".into()
            },
            &AssetPath::new("a.png")
        )
        .is_err());
        assert!(load_in(
            &std::env::temp_dir().join("definitely-not-here"),
            "light"
        )
        .is_ok(), "встроенная тема не трогает диск");

        let pkg = dir.join("p");
        std::fs::create_dir_all(pkg.join("assets")).unwrap();
        std::fs::write(pkg.join("assets/font.png"), b"x").unwrap();
        std::fs::write(pkg.join("assets/bg.ttf"), b"x").unwrap();
        // шрифту нужен ttf/otf
        std::fs::write(
            pkg.join("theme.json"),
            r##"{"name":"p","desktop_v2":{"typography":{"font_regular":"font.png"}}}"##,
        )
        .unwrap();
        assert!(load_in(&dir, "pack:p").is_err());
        // фону нужен png/jpg/jpeg
        std::fs::write(
            pkg.join("theme.json"),
            r##"{"name":"p","desktop_v2":{"window_background":{"image":{"path":"bg.ttf"}}}}"##,
        )
        .unwrap();
        assert!(load_in(&dir, "pack:p").is_err());
        // нет файла
        std::fs::write(
            pkg.join("theme.json"),
            r##"{"name":"p","desktop_v2":{"assets":{"header_mascot":"missing.png"}}}"##,
        )
        .unwrap();
        assert!(load_in(&dir, "pack:p").is_err());
        assert!(read_asset_in(
            &dir,
            &ThemeSource::Package {
                dirname: "p".into()
            },
            &AssetPath::new("missing.png")
        )
        .is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn theme_v2_path_traversal_rejected() {
        let dir = v2_tmp("traversal");
        write_pkg(
            &dir,
            "p",
            r#"{"name":"p"}"#,
            &["assets/ok.png"],
        );
        let src = ThemeSource::Package {
            dirname: "p".into(),
        };
        for bad in [
            "",
            "../x.png",
            "a/../../x.png",
            "/abs.png",
            "//server/share/x.png",
            "C:/x.png",
            "C:x.png",
            "a\\b.png",
            "a:b.png",
            "CON.png",
            "con.png",
            "aux.png",
            "x./y.png",
            "x /y.png",
            "./x.png",
            "a//b.png",
            "a/",
        ] {
            assert!(
                read_asset_in(&dir, &src, &AssetPath::new(bad)).is_err(),
                "должен быть отклонён: {bad:?}"
            );
        }
        assert!(read_asset_in(&dir, &src, &AssetPath::new("ok.png")).is_ok());
        // тот же путь в theme.json тоже отклоняется при загрузке
        std::fs::write(
            dir.join("p").join("theme.json"),
            r##"{"name":"p","desktop_v2":{"assets":{"header_mascot":"../secret.png"}}}"##,
        )
        .unwrap();
        assert!(load_in(&dir, "pack:p").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    fn junction(link: &std::path::Path, target: &std::path::Path) -> bool {
        std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    #[cfg(windows)]
    #[test]
    fn theme_v2_escaping_junctions_rejected() {
        // junction создаётся без прав администратора (в отличие от symlink)
        let dir = v2_tmp("junction");
        let pkg = dir.join("p");
        std::fs::create_dir_all(pkg.join("assets")).unwrap();
        std::fs::write(pkg.join("theme.json"), r#"{"name":"p"}"#).unwrap();
        std::fs::write(pkg.join("assets").join("ok.png"), b"ok").unwrap();
        let out = dir.join("outside");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("secret.png"), b"secret").unwrap();
        std::fs::write(out.join("theme.json"), r#"{"name":"evil"}"#).unwrap();
        let src = ThemeSource::Package {
            dirname: "p".into(),
        };

        // промежуточная ссылка: assets/link -> outside
        let link = pkg.join("assets").join("link");
        assert!(junction(&link, &out), "не создалась junction");
        assert!(read_asset_in(&dir, &src, &AssetPath::new("link/secret.png")).is_err());
        std::fs::remove_dir(&link).unwrap();

        // лист: assets/leaf.png -> outside (junction — каталог)
        let leaf = pkg.join("assets").join("leaf.png");
        assert!(junction(&leaf, &out), "не создалась junction");
        assert!(read_asset_in(&dir, &src, &AssetPath::new("leaf.png")).is_err());
        std::fs::remove_dir(&leaf).unwrap();

        // манифест: p/theme.json -> outside
        std::fs::rename(pkg.join("theme.json"), dir.join("real.json")).unwrap();
        assert!(junction(&pkg.join("theme.json"), &out), "не создалась junction");
        assert!(manifest_in(&dir, &src).is_err());
        assert!(load_in(&dir, "pack:p").is_err());
        std::fs::remove_dir(pkg.join("theme.json")).unwrap();
        std::fs::rename(dir.join("real.json"), pkg.join("theme.json")).unwrap();

        // сама папка assets -> outside
        std::fs::rename(pkg.join("assets"), dir.join("assets-real")).unwrap();
        assert!(junction(&pkg.join("assets"), &out), "не создалась junction");
        assert!(read_asset_in(&dir, &src, &AssetPath::new("secret.png")).is_err());
        std::fs::remove_dir(pkg.join("assets")).unwrap();
        std::fs::rename(dir.join("assets-real"), pkg.join("assets")).unwrap();

        // корень пакета -> папка вне папки тем
        let far = std::env::temp_dir().join(format!(
            "vgd-theme-v2-far-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&far);
        std::fs::create_dir_all(&far).unwrap();
        std::fs::write(far.join("theme.json"), r#"{"name":"far"}"#).unwrap();
        let p2 = dir.join("p2");
        assert!(junction(&p2, &far), "не создалась junction");
        assert!(manifest_in(
            &dir,
            &ThemeSource::Package {
                dirname: "p2".into()
            }
        )
        .is_err());
        std::fs::remove_dir(&p2).unwrap();
        let _ = std::fs::remove_dir_all(&far);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
