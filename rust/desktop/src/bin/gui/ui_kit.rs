//! Единая библиотека визуальных компонентов Cobalt × Material Design 3.
//!
//! Цвета и метрики всегда берутся из текущей `Pal`/`Lay`. Модуль не знает о
//! настройках, очереди и других состояниях приложения.

use super::*;
use vgd::i18n::tr;

// ---------- токены ----------

pub(crate) const SPACE_XS: f32 = 4.0;
pub(crate) const SPACE_SM: f32 = 8.0;
pub(crate) const SPACE_MD: f32 = 12.0;
pub(crate) const SPACE_LG: f32 = 16.0;
pub(crate) const SPACE_XL: f32 = 24.0;

pub(crate) const H_HERO: f32 = 42.0;
pub(crate) const H_SEARCH: f32 = 42.0;
pub(crate) const H_ROW: f32 = 46.0;
pub(crate) const H_CONTROL: f32 = 32.0;
pub(crate) const H_SMALL: f32 = 28.0;
pub(crate) const H_HEADER: f32 = 40.0;

const SMALL_TEXT_PAD: f32 = 10.0;
const BUTTON_TEXT_PAD: f32 = 14.0;
const NAV_SAFE_PAD_X: f32 = 12.0;
const NAV_PILL_MIN_WIDTH: f32 = 88.0;
const HELP_TIP_MAX_WIDTH: f32 = 320.0;

#[cfg(test)]
thread_local! {
    static TEST_OMNIBOX_RECTS: std::cell::RefCell<Vec<egui::Rect>> = const { std::cell::RefCell::new(Vec::new()) };
    static TEST_HELP_TIPS: std::cell::RefCell<Vec<(egui::Rect, String)>> = const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(test)]
pub(crate) fn test_take_omnibox_rects() -> Vec<egui::Rect> {
    TEST_OMNIBOX_RECTS.with(|rects| std::mem::take(&mut *rects.borrow_mut()))
}

#[cfg(test)]
pub(crate) fn test_take_help_tips() -> Vec<(egui::Rect, String)> {
    TEST_HELP_TIPS.with(|tips| std::mem::take(&mut *tips.borrow_mut()))
}

#[derive(Clone, Copy)]
pub(crate) struct Spacing {
    pub(crate) xs: f32,
    pub(crate) sm: f32,
    pub(crate) md: f32,
    pub(crate) lg: f32,
    pub(crate) xl: f32,
}

impl Spacing {
    pub(crate) fn current() -> Self {
        Self {
            xs: pad(SPACE_XS),
            sm: pad(SPACE_SM),
            md: pad(SPACE_MD),
            lg: pad(SPACE_LG),
            xl: pad(SPACE_XL),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Heights {
    pub(crate) hero: f32,
    pub(crate) search: f32,
    pub(crate) row: f32,
    pub(crate) control: f32,
    pub(crate) small: f32,
    pub(crate) header: f32,
}

impl Heights {
    pub(crate) fn current() -> Self {
        Self {
            hero: dens(H_HERO),
            search: dens(H_SEARCH),
            row: dens(H_ROW),
            control: dens(H_CONTROL),
            small: dens(H_SMALL),
            header: dens(H_HEADER),
        }
    }
}

// ---------- типографика ----------

#[derive(Clone, Copy)]
pub(crate) enum TextRole {
    PageTitle,
    SectionHeader,
    Body,
    BodyStrong,
    Caption,
}

#[derive(Clone, Copy)]
pub(crate) enum CaptionTone {
    Muted,
    Faint,
}

/// Базовый шрифт интерфейса; `font_scale` применён к FontData в setup_fonts().
pub(crate) fn font(role: TextRole) -> FontId {
    let size = match role {
        TextRole::PageTitle => 18.0,
        TextRole::SectionHeader | TextRole::Caption => 12.0,
        TextRole::Body | TextRole::BodyStrong => 13.5,
    };
    if matches!(role, TextRole::BodyStrong)
        || (pal().lay.bold && matches!(role, TextRole::PageTitle | TextRole::SectionHeader))
    {
        FontId::new(size, bold())
    } else {
        FontId::monospace(size)
    }
}

pub(crate) fn caption(value: impl Into<String>, tone: CaptionTone) -> RichText {
    let color = match tone {
        CaptionTone::Muted => pal().muted,
        CaptionTone::Faint => pal().faint,
    };
    RichText::new(value)
        .font(font(TextRole::Caption))
        .color(color)
}

pub(crate) fn text(value: impl Into<String>, role: TextRole) -> RichText {
    let value = value.into();
    match role {
        TextRole::PageTitle => heading(&value, 18.0),
        TextRole::SectionHeader => {
            let shown = if pal().lay.upper {
                value.to_uppercase()
            } else {
                value
            };
            RichText::new(shown)
                .font(font(TextRole::SectionHeader))
                .color(pal().muted)
        }
        TextRole::Body | TextRole::BodyStrong => {
            RichText::new(value).font(font(role)).color(pal().text)
        }
        TextRole::Caption => caption(value, CaptionTone::Muted),
    }
}

// ---------- кнопки ----------

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum ButtonVariant {
    Primary,
    Secondary,
    Tonal,
    Ghost,
    Outline,
    IconSmall,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum ButtonSize {
    Hero,
    Control,
    Small,
}

pub(crate) struct Button<'a> {
    label: &'a str,
    icon: Option<char>,
    variant: ButtonVariant,
    size: ButtonSize,
    enabled: bool,
    tooltip: Option<&'a str>,
    min_width: f32,
}

impl<'a> Button<'a> {
    pub(crate) fn new(label: &'a str) -> Self {
        Self {
            label,
            icon: None,
            variant: ButtonVariant::Secondary,
            size: ButtonSize::Control,
            enabled: true,
            tooltip: None,
            min_width: 0.0,
        }
    }

    pub(crate) fn icon(mut self, icon: char) -> Self {
        self.icon = Some(icon);
        self
    }

    pub(crate) fn variant(mut self, variant: ButtonVariant) -> Self {
        self.variant = variant;
        self
    }

    pub(crate) fn size(mut self, size: ButtonSize) -> Self {
        self.size = size;
        self
    }

    pub(crate) fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub(crate) fn min_width(mut self, width: f32) -> Self {
        self.min_width = width;
        self
    }

    pub(crate) fn tooltip(mut self, text: &'a str) -> Self {
        self.tooltip = Some(text);
        self
    }

    pub(crate) fn show(self, ui: &mut egui::Ui) -> egui::Response {
        let heights = Heights::current();
        let icon_only = self.variant == ButtonVariant::IconSmall;
        let height = if icon_only {
            heights.small
        } else {
            match self.size {
                ButtonSize::Hero => heights.hero,
                ButtonSize::Control => heights.control,
                ButtonSize::Small => heights.small,
            }
        };
        let small = icon_only || self.size == ButtonSize::Small;
        let horizontal_padding = if small {
            2.0 * pad(SMALL_TEXT_PAD)
        } else {
            2.0 * pad(BUTTON_TEXT_PAD)
        };
        let radius = if icon_only {
            rad(8)
        } else if small {
            btn_rad(9)
        } else {
            btn_rad(11)
        };
        let text_font = if small {
            font(TextRole::Caption)
        } else {
            font(TextRole::Body)
        };
        let icon_font = FontId::new(if small { 12.0 } else { 14.0 }, icons());
        let icon_slot = if self.icon.is_some() {
            (if small { 12.0 } else { 16.0 }) + pad(SPACE_XS)
        } else {
            0.0
        };
        let tooltip = self
            .tooltip
            .unwrap_or(if icon_only { self.label } else { "" });
        render_button(
            ui,
            self.icon,
            if icon_only { "" } else { self.label },
            ButtonKind::Canonical(self.variant, self.size),
            self.enabled,
            tooltip,
            height,
            horizontal_padding,
            radius,
            text_font,
            icon_font,
            icon_slot,
            self.min_width,
        )
    }
}

#[derive(Clone, Copy)]
enum ButtonKind {
    Canonical(ButtonVariant, ButtonSize),
    LegacyPrimary,
    LegacySecondary,
    LegacySmall,
    LegacyIcon,
}

fn primary_style(enabled: bool, hovered: bool) -> (Color32, Color32, Stroke) {
    let c = pal();
    let style = c.lay.buttons;
    match (enabled, style) {
        (false, 2) => (Color32::TRANSPARENT, c.faint, Stroke::new(1.0, c.border)),
        (false, _) => (c.surface, c.faint, Stroke::NONE),
        (true, 2) => (
            if hovered {
                c.accent.gamma_multiply(0.18)
            } else {
                Color32::TRANSPARENT
            },
            c.accent,
            Stroke::new(1.5, if hovered { c.accent_hover } else { c.accent }),
        ),
        (true, _) => (
            if hovered { c.accent_hover } else { c.accent },
            c.on_accent,
            Stroke::NONE,
        ),
    }
}

fn secondary_style(enabled: bool, hovered: bool) -> (Color32, Color32, Stroke) {
    let c = pal();
    let style = c.lay.buttons;
    if !enabled {
        return (
            if style == 2 {
                Color32::TRANSPARENT
            } else {
                c.surface
            },
            c.faint,
            if style == 3 {
                Stroke::NONE
            } else {
                Stroke::new(1.0, c.border)
            },
        );
    }
    let (fill, fg) = match style {
        2 => (
            if hovered {
                c.surface_hi
            } else {
                Color32::TRANSPARENT
            },
            c.text,
        ),
        4 => (if hovered { hover_of(c.pill) } else { c.pill }, c.text),
        _ => (if hovered { c.surface_hi } else { c.surface }, c.text),
    };
    let stroke = match style {
        3 | 4 => Stroke::NONE,
        _ => Stroke::new(1.0, c.border),
    };
    (fill, fg, stroke)
}

fn legacy_small_style(enabled: bool, hovered: bool) -> (Color32, Color32, Stroke) {
    let c = pal();
    let style = c.lay.buttons;
    let fill = if hovered && enabled {
        c.surface_hi
    } else if style == 2 || style == 4 {
        Color32::TRANSPARENT
    } else {
        c.pill
    };
    let stroke = if style == 3 {
        Stroke::NONE
    } else {
        Stroke::new(1.0, c.border)
    };
    (fill, if enabled { c.text } else { c.faint }, stroke)
}

fn button_style(kind: ButtonKind, enabled: bool, hovered: bool) -> (Color32, Color32, Stroke) {
    let c = pal();
    match kind {
        ButtonKind::LegacyPrimary | ButtonKind::Canonical(ButtonVariant::Primary, _) => {
            primary_style(enabled, hovered)
        }
        ButtonKind::LegacySecondary
        | ButtonKind::Canonical(ButtonVariant::Secondary, ButtonSize::Hero | ButtonSize::Control) => {
            secondary_style(enabled, hovered)
        }
        ButtonKind::LegacySmall
        | ButtonKind::Canonical(ButtonVariant::Secondary, ButtonSize::Small) => {
            legacy_small_style(enabled, hovered)
        }
        ButtonKind::Canonical(ButtonVariant::Tonal, _) => {
            let fill = if !enabled {
                c.surface
            } else if hovered {
                hover_of(c.pill)
            } else {
                c.pill
            };
            let stroke = if c.lay.buttons == 2 {
                Stroke::new(1.0, c.border)
            } else {
                Stroke::NONE
            };
            (fill, if enabled { c.text } else { c.faint }, stroke)
        }
        ButtonKind::Canonical(ButtonVariant::Ghost, _) => (
            if enabled && hovered {
                c.surface_hi
            } else {
                Color32::TRANSPARENT
            },
            if !enabled {
                c.faint
            } else if hovered {
                c.text_hover
            } else {
                c.muted
            },
            Stroke::NONE,
        ),
        ButtonKind::Canonical(ButtonVariant::Outline, _) => (
            if enabled && hovered {
                c.surface_hi
            } else {
                Color32::TRANSPARENT
            },
            if !enabled {
                c.faint
            } else if hovered {
                c.text_hover
            } else {
                c.text
            },
            Stroke::new(1.0, c.border),
        ),
        ButtonKind::LegacyIcon | ButtonKind::Canonical(ButtonVariant::IconSmall, _) => (
            if enabled && hovered {
                c.surface_hi
            } else {
                Color32::TRANSPARENT
            },
            if !enabled {
                c.faint
            } else if hovered {
                c.text
            } else {
                c.muted
            },
            Stroke::NONE,
        ),
    }
}

#[allow(clippy::too_many_arguments)]
fn render_button(
    ui: &mut egui::Ui,
    icon: Option<char>,
    label: &str,
    kind: ButtonKind,
    enabled: bool,
    tooltip: &str,
    height: f32,
    horizontal_padding: f32,
    radius: u8,
    text_font: FontId,
    icon_font: FontId,
    icon_slot: f32,
    min_width: f32,
) -> egui::Response {
    let has_text = !label.is_empty();
    let text_width = if has_text {
        text_size(ui, label, &text_font).x
    } else {
        0.0
    };
    let width = if has_text {
        text_width + if icon.is_some() { icon_slot } else { 0.0 } + horizontal_padding
    } else {
        height
    }
    .max(min_width);
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(width, height),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let hovered = enabled && resp.hovered();
    let (fill, fg, stroke) = button_style(kind, enabled, hovered);
    let p = ui.painter();
    p.rect_filled(rect, radius, fill);
    if stroke != Stroke::NONE {
        p.rect_stroke(rect, radius, stroke, StrokeKind::Inside);
    }
    if has_text {
        let mut x = rect.left() + horizontal_padding / 2.0;
        if let Some(icon) = icon {
            p.text(
                egui::pos2(x, rect.center().y + 1.0),
                Align2::LEFT_CENTER,
                glyph(icon),
                icon_font,
                fg,
            );
            x += icon_slot;
        }
        p.text(
            egui::pos2(x, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            text_font,
            fg,
        );
    } else if let Some(icon) = icon {
        if icon == I_FOLDER {
            paint_folder(p, rect.center(), fg);
        } else {
            p.text(
                rect.center(),
                Align2::CENTER_CENTER,
                glyph(icon),
                icon_font,
                fg,
            );
        }
    }
    let resp = if tooltip.is_empty() {
        resp
    } else {
        resp.on_hover_text(tooltip)
    };
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// Старые адаптеры сохраняют размеры экранов до их отдельной миграции.
pub(crate) fn legacy_pill(
    ui: &mut egui::Ui,
    icon: Option<char>,
    label: &str,
    primary: bool,
    enabled: bool,
) -> egui::Response {
    render_button(
        ui,
        icon,
        label,
        if primary {
            ButtonKind::LegacyPrimary
        } else {
            ButtonKind::LegacySecondary
        },
        enabled,
        "",
        dens(34.0),
        pad(28.0),
        btn_rad(11),
        FontId::monospace(13.5),
        FontId::new(14.0, icons()),
        if icon.is_some() { 22.0 } else { 0.0 },
        0.0,
    )
}

pub(crate) fn legacy_small_pill(ui: &mut egui::Ui, label: &str, enabled: bool) -> egui::Response {
    render_button(
        ui,
        None,
        label,
        ButtonKind::LegacySmall,
        enabled,
        "",
        dens(28.0),
        pad(22.0),
        btn_rad(9),
        FontId::monospace(12.0),
        FontId::new(12.0, icons()),
        0.0,
        0.0,
    )
}

pub(crate) fn legacy_icon_button(ui: &mut egui::Ui, icon: char, tooltip: &str) -> egui::Response {
    render_button(
        ui,
        Some(icon),
        "",
        ButtonKind::LegacyIcon,
        true,
        tooltip,
        26.0,
        0.0,
        rad(8),
        FontId::monospace(12.0),
        FontId::new(12.0, icons()),
        0.0,
        0.0,
    )
}

// ---------- тумблер ----------

pub(crate) struct Switch;

impl Switch {
    pub(crate) fn show(ui: &mut egui::Ui, value: &mut bool) -> bool {
        toggle(ui, value)
    }
}

pub(crate) fn themed_toggle(ui: &mut egui::Ui, value: &mut bool, style: vgd::theme::SwitchStyle) -> bool {
    let m3 = matches!(style, vgd::theme::SwitchStyle::M3Pill | vgd::theme::SwitchStyle::IosSmooth);
    let size = match style {
        vgd::theme::SwitchStyle::PixelCapsule => Vec2::new(44.0, 22.0),
        vgd::theme::SwitchStyle::Square => Vec2::new(36.0, 20.0),
        _ => Vec2::new(44.0, 26.0),
    };
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let t = ui.ctx().animate_bool(response.id, *value);
    let p = pal();
    let opacity = ui.opacity();
    let painter = ui.painter();
    let radius = if matches!(style, vgd::theme::SwitchStyle::Square) { 2.0 } else { size.y * 0.5 };
    let track = p.toggle_off.lerp_to_gamma(p.accent, t).gamma_multiply(opacity);
    let thumb = p.knob_off.lerp_to_gamma(p.knob_on, t).gamma_multiply(opacity);
    let x = egui::lerp(rect.left() + size.y * 0.5..=rect.right() - size.y * 0.5, t);
    let center = egui::pos2(x, rect.center().y);
    if style == vgd::theme::SwitchStyle::PixelCapsule {
        paint_pixel_capsule(painter, rect, track);
        paint_pixel_capsule(painter, egui::Rect::from_center_size(center, Vec2::splat(16.0)), thumb);
    } else {
        painter.rect_filled(rect, radius, track);
        if style == vgd::theme::SwitchStyle::Square {
            painter.rect_stroke(rect, radius, Stroke::new(1.0, p.outline.gamma_multiply(opacity)), StrokeKind::Inside);
        } else if t < 1.0 {
            painter.rect_stroke(rect, radius, Stroke::new(2.0, p.knob_off.gamma_multiply((1.0 - t) * opacity)), StrokeKind::Inside);
        }
        let thumb_radius = if m3 { egui::lerp(6.0..=9.0, t) } else { 7.0 };
        if m3 {
            painter.circle_filled(center + egui::vec2(0.0, 1.0), thumb_radius + 1.0, Color32::BLACK.gamma_multiply(0.22 * opacity));
        }
        painter.circle_filled(center, thumb_radius, thumb);
    }
    if response.clicked() { *value = !*value; true } else { false }
}

fn paint_pixel_capsule(painter: &egui::Painter, rect: egui::Rect, color: Color32) {
    let step = (rect.height() / 8.0).round();
    let ys = [rect.top(), rect.top() + step, rect.top() + 2.0 * step,
        rect.bottom() - 2.0 * step, rect.bottom() - step, rect.bottom()];
    let mut mesh = egui::Mesh::default();
    for (band, inset) in ys.windows(2).zip([2.0 * step, step, 0.0, step, 2.0 * step]) {
        let band = egui::Rect::from_min_max(
            egui::pos2(rect.left() + inset, band[0]),
            egui::pos2(rect.right() - inset, band[1]),
        );
        mesh.add_colored_rect(theme_assets::snap_rect(painter.ctx(), band, true), color);
    }
    painter.add(egui::Shape::mesh(mesh));
}

// ---------- шапка страницы ----------

pub(crate) struct PageHeader<'a> {
    title: &'a str,
}

impl<'a> PageHeader<'a> {
    pub(crate) fn new(title: &'a str) -> Self {
        Self { title }
    }

    pub(crate) fn show(
        self,
        ui: &mut egui::Ui,
        actions: impl FnOnce(&mut egui::Ui),
    ) -> egui::InnerResponse<()> {
        let height = Heights::current().header;
        let response = ui.allocate_ui_with_layout(
            Vec2::new(ui.available_width(), height),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.set_min_height(height);
                 let rect = egui::Rect::from_min_size(ui.min_rect().min, Vec2::new(ui.available_width(), height));
                 paint_topbar(ui, rect);
                // Декоративный слот уступает место заголовку и действиям на узком окне.
                if ui.available_width() >= dens(360.0) {
                    paint_header_mascot(ui, Vec2::splat(dens(24.0)));
                }
                let title = localized_display(self.title);
                ui.add(egui::Label::new(text(&title, TextRole::PageTitle)).truncate());
                ui.with_layout(Layout::right_to_left(Align::Center), actions);
            },
        );
        // Высота шапки фиксирована: межвиджетный зазор уже добавлен после неё,
        // поэтому отступ считается от объявленной высоты, а не сдвигает ось страницы.
        let gap = (Spacing::current().lg - ui.spacing().item_spacing.y).max(0.0);
        ui.add_space(gap);
        response
    }
}

// ---------- поля поиска и Omnibox ----------

#[derive(Clone, Copy)]
enum SearchKind {
    Search,
    Omnibox,
}

pub(crate) struct SearchBar<'a> {
    id: egui::Id,
    value: &'a mut String,
    hint: &'a str,
    icon: char,
    kind: SearchKind,
}

pub(crate) struct SearchBarOutput {
    pub(crate) response: egui::Response,
    pub(crate) cleared: bool,
}

impl<'a> SearchBar<'a> {
    pub(crate) fn new(id: egui::Id, value: &'a mut String, hint: &'a str) -> Self {
        Self {
            id,
            value,
            hint,
            icon: I_SEARCH,
            kind: SearchKind::Search,
        }
    }

    pub(crate) fn omnibox(id: egui::Id, value: &'a mut String, hint: &'a str) -> Self {
        Self {
            id,
            value,
            hint,
            icon: I_LINK,
            kind: SearchKind::Omnibox,
        }
    }

    pub(crate) fn icon(mut self, icon: char) -> Self {
        self.icon = icon;
        self
    }

    pub(crate) fn show(self, ui: &mut egui::Ui) -> SearchBarOutput {
        let focused = ui.memory(|m| m.has_focus(self.id));
        let field_radius = if pal().lay.field_r >= 0.0 {
            pal().lay.field_r.round().clamp(0.0, 255.0) as u8
        } else {
            rad(12)
        };
        let box_h = match self.kind {
            SearchKind::Search => Heights::current().search,
            SearchKind::Omnibox => Heights::current().hero,
        };
        let horizontal = pad(SPACE_MD).round().clamp(0.0, 120.0) as i8;
        let kind = self.kind;
        let id = self.id;
        let icon = self.icon;
        let hint = self.hint;
        let value = self.value;
        // Сначала резервируем строго заданную высоту: Frame не должен
        // растягиваться по доступной высоте ScrollArea или правого layout.
        let (outer_rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), box_h), Sense::hover());
        #[cfg(test)]
        if matches!(kind, SearchKind::Omnibox) {
            TEST_OMNIBOX_RECTS.with(|rects| rects.borrow_mut().push(outer_rect));
        }
        let mut outer_ui = ui.new_child(egui::UiBuilder::new().max_rect(outer_rect));
        egui::Frame::new()
            .fill(pal().field)
            .stroke(Stroke::new(
                1.0,
                if focused { pal().muted } else { pal().border },
            ))
            .corner_radius(field_radius)
            .inner_margin(Margin::symmetric(horizontal, 0))
            .show(&mut outer_ui, |ui| {
                let (box_rect, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), box_h), Sense::hover());
                let gap = Spacing::current().xs;
                let icon_w = dens(20.0);
                ui.painter().text(
                    egui::pos2(box_rect.left() + icon_w * 0.5, box_rect.center().y),
                    Align2::CENTER_CENTER,
                    glyph(icon),
                    FontId::new(16.0, icons()),
                    if focused { pal().text } else { pal().faint },
                );
                let clear_w = if value.is_empty() {
                    0.0
                } else {
                    Heights::current().small + gap
                };
                let body_font = font(TextRole::Body);
                let row_height = ui.fonts_mut(|fonts| fonts.row_height(&body_font));
                let text_x = box_rect.left() + icon_w + gap;
                let width = (box_rect.right() - clear_w - text_x).max(40.0);
                // TextEdit может увеличить свой inner rect до минимальной высоты.
                // Полная высота поля не даёт этому rect вытолкнуть текст и каретку вниз.
                let text_rect = egui::Rect::from_center_size(
                    egui::pos2(text_x + width * 0.5, box_rect.center().y),
                    Vec2::new(width, box_h.max(row_height)),
                );
                if value.is_empty() {
                    ui.painter().text(
                        egui::pos2(text_x, box_rect.center().y),
                        Align2::LEFT_CENTER,
                        hint,
                        font(TextRole::Body),
                        pal().faint,
                    );
                }
                let mut text_ui = ui.new_child(egui::UiBuilder::new().max_rect(text_rect));
                text_ui.spacing_mut().button_padding = Vec2::ZERO;
                let response = match kind {
                    SearchKind::Search => text_ui.put(
                        text_rect,
                        egui::TextEdit::singleline(value)
                            .id(id)
                            .margin(Margin::ZERO)
                            .frame(egui::Frame::NONE)
                            .align(Align2::LEFT_CENTER)
                            .font(TextStyle::Body)
                            .desired_width(width),
                    ),
                    SearchKind::Omnibox => text_ui.put(
                        text_rect,
                        egui::TextEdit::multiline(value)
                            .id(id)
                            .margin(Margin::ZERO)
                            .frame(egui::Frame::NONE)
                            .align(Align2::LEFT_CENTER)
                            .font(TextStyle::Body)
                            .desired_rows(1)
                            .desired_width(width),
                    ),
                };
                let mut cleared = false;
                if !value.is_empty() {
                    let button_size = Heights::current().small;
                    let clear_rect = egui::Rect::from_center_size(
                        egui::pos2(box_rect.right() - button_size * 0.5, box_rect.center().y),
                        Vec2::splat(button_size),
                    );
                    let mut clear_ui = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(clear_rect)
                            .layout(Layout::centered_and_justified(egui::Direction::LeftToRight)),
                    );
                    if Button::new(tr("очистить", "clear"))
                        .icon(I_CLOSE)
                        .variant(ButtonVariant::IconSmall)
                        .show(&mut clear_ui)
                        .clicked()
                    {
                        value.clear();
                        cleared = true;
                    }
                }
                SearchBarOutput { response, cleared }
            })
            .inner
    }
}

// ---------- компактное поле ввода ----------

pub(crate) struct CompactInput<'a> {
    id: egui::Id,
    value: &'a mut String,
    hint: &'a str,
    width: f32,
    align: Align2,
    password: bool,
}

impl<'a> CompactInput<'a> {
    pub(crate) fn new(id: egui::Id, value: &'a mut String, hint: &'a str) -> Self {
        Self {
            id,
            value,
            hint,
            width: 150.0,
            align: Align2::LEFT_CENTER,
            password: false,
        }
    }

    pub(crate) fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    pub(crate) fn align(mut self, align: Align2) -> Self {
        self.align = align;
        self
    }

    pub(crate) fn password(mut self, password: bool) -> Self {
        self.password = password;
        self
    }

    pub(crate) fn show(self, ui: &mut egui::Ui) -> egui::Response {
        let focused = ui.memory(|m| m.has_focus(self.id));
        let field_radius = if pal().lay.field_r >= 0.0 {
            pal().lay.field_r.round().clamp(0.0, 255.0) as u8
        } else {
            rad(12)
        };
        let width = dens(self.width);
        let height = Heights::current().control;
        let horizontal = pad(SPACE_SM).round().clamp(0.0, 120.0) as i8;
        let id = self.id;
        let hint = self.hint;
        let align = self.align;
        let password = self.password;
        let value = self.value;
        let (outer_rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
        let mut outer_ui = ui.new_child(egui::UiBuilder::new().max_rect(outer_rect));
        egui::Frame::new()
            .fill(pal().field)
            .stroke(Stroke::new(
                1.0,
                if focused { pal().muted } else { pal().border },
            ))
            .corner_radius(field_radius)
            .inner_margin(Margin::symmetric(horizontal, 0))
            .show(&mut outer_ui, |ui| {
                let (box_rect, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
                let body_font = font(TextRole::Body);
                let row_height = ui.fonts_mut(|fonts| fonts.row_height(&body_font));
                let text_rect = egui::Rect::from_center_size(
                    box_rect.center(),
                    Vec2::new(box_rect.width(), height.max(row_height)),
                );
                // Жёстко обрезаем текст и hint по внутреннему прямоугольнику
                // поля: длинный placeholder не должен вылезать на соседний контрол.
                let clip_rect = box_rect.intersect(ui.clip_rect());
                if value.is_empty() {
                    let hint_pos = if align == Align2::CENTER_CENTER {
                        box_rect.center()
                    } else {
                        egui::pos2(box_rect.left(), box_rect.center().y)
                    };
                    ui.painter_at(box_rect).text(
                        hint_pos,
                        align,
                        hint,
                        font(TextRole::Body),
                        pal().faint,
                    );
                }
                let mut text_ui = ui.new_child(egui::UiBuilder::new().max_rect(text_rect));
                text_ui.set_clip_rect(clip_rect);
                text_ui.spacing_mut().button_padding = Vec2::ZERO;
                text_ui.put(
                    text_rect,
                    egui::TextEdit::singleline(value)
                        .id(id)
                        .margin(Margin::ZERO)
                        .frame(egui::Frame::NONE)
                        .align(align)
                        .password(password)
                        .font(TextStyle::Body)
                        .desired_width(box_rect.width()),
                )
            })
            .inner
    }
}

// ---------- сегментированный переключатель ----------

pub(crate) struct SegmentedControl;

impl SegmentedControl {
    pub(crate) fn show<T: PartialEq + Clone>(
        ui: &mut egui::Ui,
        value: &mut T,
        options: &[(T, String)],
    ) -> bool {
        segmented_renderer(
            ui,
            value,
            options,
            Heights::current().control,
            13.5,
            false,
            None,
        )
    }
}

/// Подсказка на каждом пункте: те же размеры, что у `legacy_segmented`.
pub(crate) fn legacy_segmented_tips<T: PartialEq + Clone>(
    ui: &mut egui::Ui,
    value: &mut T,
    options: &[(T, String, &str)],
) -> bool {
    let pairs: Vec<(T, String)> = options
        .iter()
        .map(|(v, l, _)| (v.clone(), l.clone()))
        .collect();
    let tips: Vec<&str> = options.iter().map(|(_, _, t)| *t).collect();
    segmented_renderer(ui, value, &pairs, dens(30.0), 13.0, true, Some(&tips))
}

fn segmented_renderer<T: PartialEq + Clone>(
    ui: &mut egui::Ui,
    value: &mut T,
    options: &[(T, String)],
    height: f32,
    font_size: f32,
    legacy_metrics: bool,
    tips: Option<&[&str]>,
) -> bool {
    let mut changed = false;
    let font = FontId::monospace(font_size);
    let display_options: Vec<(T, String)> = options.iter()
        .map(|(value, label)| (value.clone(), localized_display(label)))
        .collect();
    let seg_pad_x = if legacy_metrics {
        12.0 * pal().lay.padding
    } else {
        pad(10.0)
    };
    let item_widths: Vec<f32> = display_options
        .iter()
        .map(|(_, label)| {
            let width = text_size(ui, label, &font).x + 2.0 * seg_pad_x;
            if legacy_metrics {
                width.max(48.0)
            } else {
                width
            }
        })
        .collect();
    let total =
        item_widths.iter().sum::<f32>() + 2.0 * options.len().saturating_sub(1) as f32 + 6.0;
    let rtl = ui.layout().main_dir() == egui::Direction::RightToLeft;
    egui::Frame::new()
        .fill(pal().field)
        .stroke(Stroke::new(1.0, pal().border))
        .corner_radius(btn_rad(11))
        .inner_margin(3)
        .show(ui, |ui| {
            ui.set_width((total - 6.0).max(0.0));
            ui.spacing_mut().item_spacing = Vec2::new(2.0, 2.0);
            ui.horizontal(|ui| {
                // Подсказка привязана к пункту, а не к позиции на экране: RTL меняет порядок отображения.
                let mut items: Vec<(&(T, String), f32, Option<&str>)> = display_options
                    .iter()
                    .enumerate()
                    .zip(item_widths.iter().copied())
                    .map(|((i, option_label), item_width)| {
                        (
                            option_label,
                            item_width,
                            tips.and_then(|t| t.get(i).copied()),
                        )
                    })
                    .collect();
                if rtl {
                    items.reverse();
                }
                for ((option, label), item_width, tip) in items {
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(item_width, height), Sense::click());
                    let selected = option == value;
                    let fill = if selected {
                        pal().surface_hi
                    } else {
                        Color32::TRANSPARENT
                    };
                    ui.painter().rect_filled(rect, btn_rad(8), fill);
                    if selected {
                        ui.painter().rect_stroke(
                            rect,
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
                        rect.center(),
                        Align2::CENTER_CENTER,
                        label,
                        font.clone(),
                        color,
                    );
                    let resp = if let Some(tip) = tip {
                        resp.on_hover_text(tip)
                    } else {
                        resp
                    };
                    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                    if resp.clicked() && !selected {
                        *value = option.clone();
                        changed = true;
                    }
                }
            });
        });
    changed
}

pub(crate) fn legacy_segmented<T: PartialEq + Clone>(
    ui: &mut egui::Ui,
    value: &mut T,
    options: &[(T, String)],
) -> bool {
    segmented_renderer(ui, value, options, dens(30.0), 13.0, true, None)
}

// ---------- фильтры ----------

pub(crate) struct FilterChips;

impl FilterChips {
    pub(crate) fn show(ui: &mut egui::Ui, items: &mut [(&str, bool)]) -> Option<usize> {
        let mut changed = None;
        let font = font(TextRole::Caption);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = Spacing::current().sm;
            for (index, (label, selected)) in items.iter_mut().enumerate() {
                let width = text_size(ui, label, &font).x + 2.0 * pad(SMALL_TEXT_PAD);
                let (rect, resp) = ui.allocate_exact_size(
                    Vec2::new(width, Heights::current().control),
                    Sense::click(),
                );
                let fill = if *selected {
                    pal().surface_hi
                } else {
                    Color32::TRANSPARENT
                };
                ui.painter().rect_filled(rect, btn_rad(9), fill);
                ui.painter().rect_stroke(
                    rect,
                    btn_rad(9),
                    Stroke::new(1.0, pal().border),
                    StrokeKind::Inside,
                );
                let color = if *selected {
                    pal().text_hover
                } else if resp.hovered() {
                    pal().text
                } else {
                    pal().muted
                };
                ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    *label,
                    font.clone(),
                    color,
                );
                if resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    *selected = !*selected;
                    changed = Some(index);
                }
            }
        });
        changed
    }
}

// ---------- раскрывающийся блок без сдвига содержимого ----------

pub(crate) struct Disclosure;

impl Disclosure {
    pub(crate) fn show(
        ui: &mut egui::Ui,
        id: egui::Id,
        label: &str,
        open: &mut bool,
        add: impl FnOnce(&mut egui::Ui),
    ) {
        let header = format!("{} {}", label, if *open { "▴" } else { "▾" });
        let response = ui
            .add(egui::Label::new(text(header, TextRole::BodyStrong)).sense(Sense::click()))
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if response.clicked() {
            *open = !*open;
        }
        let openness = ui.ctx().animate_bool_with_time_and_easing(
            id.with("openness"),
            *open,
            0.22,
            egui::emath::easing::cubic_out,
        );
        if openness <= 0.0 {
            return;
        }

        // Содержимое всегда получает left() и ширину родительской колонки.
        // Во время анимации меняются только clip rect и занимаемая высота.
        let width = ui.available_width();
        let start = ui.cursor().min;
        let height_id = id.with("content-height");
        let previous_height = ui.memory_mut(|memory| memory.data.get_temp::<f32>(height_id));
        let layout_height = previous_height.unwrap_or(2000.0).max(1.0);
        let content_rect = egui::Rect::from_min_size(start, Vec2::new(width, layout_height));
        let mut content_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(content_rect)
                .layout(Layout::top_down(Align::Min)),
        );
        content_ui.set_clip_rect(egui::Rect::from_min_size(
            start,
            Vec2::new(width, previous_height.unwrap_or(0.0) * openness),
        ));
        content_ui.add_space(Spacing::current().xs);
        add(&mut content_ui);
        let full_height = content_ui.min_rect().height().max(1.0);
        ui.memory_mut(|memory| memory.data.insert_temp(height_id, full_height));
        ui.allocate_rect(
            egui::Rect::from_min_size(start, Vec2::new(width, full_height * openness)),
            Sense::hover(),
        );
    }
}

// ---------- карточки и строки настроек ----------

fn card_frame(inner_margin: Margin) -> egui::Frame {
    let p = pal();
    let frame = egui::Frame::new()
        .corner_radius(rad(12))
        .inner_margin(inner_margin)
        .shadow(card_shadow());
    match p.lay.cards {
        1 => frame
            .fill(p.surface.gamma_multiply(0.55))
            .stroke(Stroke::new(1.0, p.border)),
        2 => frame,
        _ => frame.fill(p.surface),
    }
}

/// Угловой орнамент рисуется поверх карточки в отдельном слое-ребёнке:
/// он не занимает места в раскладке и не перехватывает щелчки (Sense::hover).
fn paint_card_corner(ui: &mut egui::Ui, rect: egui::Rect) {
    let size = dens(20.0);
    if rect.width() < dens(480.0) {
        return;
    }
    let corner = egui::Rect::from_min_size(
        egui::pos2(rect.right() - size - dens(6.0), rect.top() + dens(6.0)),
        Vec2::splat(size),
    );
    let mut corner_ui = ui.new_child(egui::UiBuilder::new().max_rect(corner));
    paint_corner_ornament(&mut corner_ui, Vec2::splat(size));
}

pub(crate) fn legacy_card(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    if let Some(surface) = desktop_v2().and_then(|v| v.surfaces.and_then(|s| s.card)) {
        themed_card(ui, surface, margin(12.0, 6.0), add);
        return;
    }
    card_frame(margin(12.0, 6.0)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui);
    });
}

pub(crate) struct SettingCard;

/// An opt-in section frame. The stable group key is independent of its translated title.
pub(crate) struct SectionFrame {
    slice: vgd::theme::NineSlice,
    frame: egui::TextureHandle,
    mascot: egui::TextureHandle,
}

impl SectionFrame {
    pub(crate) fn load(group: &str) -> Option<Self> {
        ACTIVE_DESKTOP_V2.with(|active| {
            let active = active.borrow();
            let v2 = active.as_ref()?;
            let mascot = v2.assets.as_ref()?.section_mascots.as_ref()?.get(group)?;
            let slice = v2.surfaces.as_ref()?.container.as_ref()?.frame_9slice.as_ref()?;
            with_theme_resources(|resources| {
                Some(Self {
                    slice: slice.clone(),
                    frame: resources.texture("section_frame")?.clone(),
                    mascot: resources.texture(&format!("section:{}", mascot.as_str()))?.clone(),
                })
            })
        })
    }

    pub(crate) fn show(self, ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
        SettingCard::show_decorated(ui, title, None, Some(self), add);
    }

    pub(crate) fn show_featured(
        self, ui: &mut egui::Ui, title: &str, caption: &str, add: impl FnOnce(&mut egui::Ui),
    ) {
        SettingCard::show_decorated(ui, title, Some(caption), Some(self), add);
    }
}

pub(crate) fn has_perched_mascot() -> bool {
    ACTIVE_DESKTOP_V2.with(|active| {
        active.borrow().as_ref()
            .and_then(|v2| v2.assets.as_ref())
            .and_then(|assets| assets.mascot_anchor)
            == Some(vgd::theme::MascotAnchor::PerchedTopLeft)
    })
}

impl SettingCard {
    pub(crate) fn show(
        ui: &mut egui::Ui,
        add: impl FnOnce(&mut egui::Ui),
    ) -> egui::InnerResponse<()> {
        let response =
            if let Some(surface) = desktop_v2()
                .filter(|_| !has_perched_mascot())
                .and_then(|v| v.surfaces.and_then(|s| s.container))
            {
                themed_card(ui, surface, margin(SPACE_LG, SPACE_MD), add)
            } else {
                card_frame(margin(SPACE_LG, SPACE_MD)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    add(ui);
                })
            };
        if !has_perched_mascot() {
            paint_card_corner(ui, response.response.rect);
        }
        response
    }

    pub(crate) fn show_perched(
        ui: &mut egui::Ui,
        title: &str,
        caption: &str,
        add: impl FnOnce(&mut egui::Ui),
    ) {
        Self::show_decorated(ui, title, Some(caption), None, add);
    }

    fn show_decorated(
        ui: &mut egui::Ui,
        title: &str,
        caption: Option<&str>,
        group: Option<SectionFrame>,
        add: impl FnOnce(&mut egui::Ui),
    ) {
        let width = ui.available_width();
        let can_perch = ui.ctx().content_rect().width() * ui.ctx().pixels_per_point() > 560.0
            && width >= dens(480.0);
        let featured = caption.is_some();
        let sprite_size = if featured { dens(76.0) } else { dens(46.0) };
        let side_space = if can_perch { sprite_size + dens(18.0) } else { dens(12.0) };
        let header_height = match (featured, can_perch) {
            (true, true) => dens(85.0),
            (true, false) => dens(56.0),
            (false, true) => dens(49.0),
            (false, false) => dens(29.0),
        };
        ui.add_space(pad(SPACE_MD));
        ui.allocate_ui_with_layout(
            Vec2::new(width, header_height),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.add_space(side_space);
                ui.vertical(|ui| {
                    ui.set_max_width((width - 2.0 * side_space - pad(SPACE_SM)).max(1.0));
                    ui.add(egui::Label::new(text(title, TextRole::PageTitle)).wrap());
                    if let Some(caption) = caption {
                        ui.add(egui::Label::new(text(caption, TextRole::Caption)).wrap());
                    }
                });
            },
        );

        // The measured frame goes underneath the content and the two sprites above it.
        let frame_shape = ui.painter().add(egui::Shape::Noop);
        let rect = egui::Frame::new().inner_margin(margin(14.0, 8.0)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        }).response.rect;
        let v2 = desktop_v2();
        let legacy_slice = v2.as_ref().and_then(|v| v.surfaces.as_ref())
            .and_then(|s| s.container.as_ref()).and_then(|s| s.frame_9slice.as_ref());
        with_theme_resources(|resources| {
            let frame = if let Some(group) = &group {
                Some((&group.slice, &group.frame))
            } else {
                legacy_slice.zip(resources.texture("frame_9slice"))
            };
            if let Some((slice, texture)) = frame {
                let shape = theme_assets::nine_slice_shape(
                    ui.ctx(), rect, texture, slice.insets.unwrap_or_default(),
                    slice.scale.unwrap_or(1.0), THEME_PIXEL_SNAP.with(|snap| snap.get()),
                );
                ui.painter().set(frame_shape, shape);
            }
            if can_perch {
                let mascot = if let Some(group) = &group {
                    Some(&group.mascot)
                } else {
                    resources.texture("header_mascot")
                };
                if let Some(texture) = mascot {
                    let [w, h] = texture.size();
                    let fit = sprite_size / w.max(h) as f32;
                    let size = Vec2::new(w as f32 * fit, h as f32 * fit);
                    let origin = rect.left_top() + Vec2::new(dens(8.0), -size.y + 3.0);
                    paint_theme_sprite(ui, texture, egui::Rect::from_min_size(origin, size), Color32::WHITE);
                }
                if let Some(texture) = resources.texture("corner_ornament") {
                    let size = if featured { Vec2::new(dens(46.0), dens(28.0)) } else { Vec2::new(dens(34.0), dens(21.0)) };
                    let lift = if featured { dens(25.0) } else { dens(10.0) };
                    let origin = rect.right_top() - Vec2::new(size.x + dens(15.0), size.y + lift);
                    paint_theme_sprite(ui, texture, egui::Rect::from_min_size(origin, size), Color32::WHITE);
                }
            }
        });
        if featured && v2.and_then(|v| v.dividers).and_then(|d| d.divider_style)
            == Some(vgd::theme::DividerStyle::Ornament)
        {
            let (footer, _) = ui.allocate_exact_size(Vec2::new(width, dens(37.0)), Sense::hover());
            with_theme_resources(|resources| {
                if let Some(heart) = resources.texture("divider_center_icon") {
                    let [w, h] = heart.size();
                    let icon = egui::Rect::from_center_size(
                        footer.center(), dens(2.0) * Vec2::new(w as f32, h as f32),
                    );
                    let y = icon.center().y;
                    let ends = [
                        [egui::pos2(footer.left() + pad(40.0), y), icon.left_center() - Vec2::new(pad(9.0), 0.0)],
                        [icon.right_center() + Vec2::new(pad(9.0), 0.0), egui::pos2(footer.right() - pad(40.0), y)],
                    ];
                    for [left, right] in ends {
                        let rule = egui::Rect::from_min_max(left, right + Vec2::new(0.0, 2.0));
                        if rule.is_positive() {
                            ui.painter().rect_filled(theme_assets::snap_rect(ui.ctx(), rule, true), 0, pal().text);
                        }
                    }
                    paint_theme_sprite(ui, heart, icon, Color32::WHITE);
                }
            });
        }
    }

    pub(crate) fn divider(ui: &mut egui::Ui) {
        Self::divider_with_opacity(ui, 1.0);
    }

    pub(crate) fn divider_with_opacity(ui: &mut egui::Ui, opacity: f32) {
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
        let themed = desktop_v2().and_then(|v| v.dividers.and_then(|d| d.divider_style));
        if themed == Some(vgd::theme::DividerStyle::None) { return; }
        let alpha = opacity.clamp(0.0, 1.0);
        let color = pal().divider.gamma_multiply(alpha);
         if themed == Some(vgd::theme::DividerStyle::Ornament) && !has_perched_mascot() {
            let sprite = with_theme_resources(|r| r.texture("divider_center_icon").cloned());
            if let Some(texture) = sprite {
                let center_w = rect.height().max(dens(16.0));
                let left = egui::Rect::from_min_max(rect.min, egui::pos2(rect.center().x - center_w * 0.6, rect.bottom()));
                let right = egui::Rect::from_min_max(egui::pos2(rect.center().x + center_w * 0.6, rect.top()), rect.max);
                ui.painter().rect_filled(left, 0, color);
                ui.painter().rect_filled(right, 0, color);
                let icon = egui::Rect::from_center_size(rect.center(), Vec2::splat(center_w));
                 paint_theme_sprite(ui, &texture, icon, Color32::WHITE.gamma_multiply(alpha));
                return;
            }
        }
        if themed == Some(vgd::theme::DividerStyle::Dashed) {
            let mut x = rect.left();
            while x < rect.right() {
                let end = (x + dens(5.0)).min(rect.right());
                ui.painter().line_segment([egui::pos2(x, rect.center().y), egui::pos2(end, rect.center().y)], Stroke::new(1.0, color));
                x += dens(9.0);
            }
        } else {
            ui.painter().rect_filled(rect, 0, color);
        }
    }
}

fn themed_card(
    ui: &mut egui::Ui,
    surface: vgd::theme::Surface,
    inner_margin: Margin,
    add: impl FnOnce(&mut egui::Ui),
) -> egui::InnerResponse<()> {
    let width = ui.available_width();
    let radius = surface.radius.unwrap_or(rad(12) as f32).max(0.0);
    egui::Frame::NONE
        .inner_margin(inner_margin)
        .show(ui, |ui| {
            let rect = ui.max_rect();
            let fill = pal().surface;
            if let Some(slice) = surface.frame_9slice.as_ref() {
                with_theme_resources(|resources| {
                    if let Some(texture) = resources.texture("frame_9slice") {
                        if let Some(shadow) = surface.shadow.as_ref() {
                            theme_assets::paint_shadow(ui.painter(), rect, shadow, radius);
                        }
                        theme_assets::paint_nine_slice(
                            ui.painter(),
                            rect,
                            texture,
                            slice.insets.unwrap_or([0; 4]),
                            slice.scale.unwrap_or(1.0),
                            THEME_PIXEL_SNAP.with(|snap| snap.get()),
                        );
                    } else {
                        theme_assets::paint_surface(ui.painter(), rect, fill, &surface, radius);
                    }
                });
            } else {
                theme_assets::paint_surface(ui.painter(), rect, fill, &surface, radius);
            }
            ui.set_width(width);
            add(ui);
        })
}

pub(crate) fn paint_topbar(ui: &egui::Ui, rect: egui::Rect) {
    let Some(topbar) = desktop_v2().and_then(|v| v.topbar) else { return };
    let painter = ui.painter();
    if let Some(shadow) = topbar.shadow.as_ref() {
        theme_assets::paint_shadow(painter, rect, shadow, 0.0);
    }
    if let Some(bg) = topbar.bg {
        painter.rect_filled(rect, 0, rgb(bg));
    }
    if let Some(border) = topbar.bottom_border {
        let rgba = border.color.unwrap_or(vgd::theme::Rgba([pal().divider.r(), pal().divider.g(), pal().divider.b(), 255]));
        let color = Color32::from_rgba_unmultiplied(rgba.0[0], rgba.0[1], rgba.0[2], rgba.0[3]);
        let y = rect.bottom() - border.width.unwrap_or(1.0).max(0.0);
        painter.line_segment([egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)], Stroke::new(border.width.unwrap_or(1.0), color));
    }
}

fn paint_theme_sprite(ui: &egui::Ui, texture: &egui::TextureHandle, rect: egui::Rect, tint: Color32) {
    let uv = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
    let rect = theme_assets::snap_rect(ui.ctx(), rect, THEME_PIXEL_SNAP.with(|snap| snap.get()));
    ui.painter().image(texture.id(), rect, uv, tint);
}

/// Texture of an optional themed navigation icon.
/// Keys are "download", "settings", "subs" and "log".
pub(crate) fn nav_icon_texture(key: &str) -> Option<egui::TextureHandle> {
    ACTIVE_DESKTOP_V2.with(|active| {
        let active = active.borrow();
        let path = active.as_ref()?.assets.as_ref()?.nav_icons.as_ref()?.get(key)?;
        with_theme_resources(|resources| {
            resources.texture(&format!("nav:{}", path.as_str())).cloned()
        })
    })
}

/// Paints a themed navigation icon inside `rect`; false when the theme has none.
pub(crate) fn paint_nav_icon(ui: &egui::Ui, key: &str, rect: egui::Rect, tint: Color32) -> bool {
    let Some(texture) = nav_icon_texture(key) else {
        return false;
    };
    let [w, h] = texture.size();
    if w == 0 || h == 0 {
        return false;
    }
    let fit = rect.width().min(rect.height()) / w.max(h) as f32;
    let rect = egui::Rect::from_center_size(rect.center(), Vec2::new(w as f32 * fit, h as f32 * fit));
    paint_theme_sprite(ui, &texture, rect, tint);
    true
}

pub(crate) fn paint_header_mascot(ui: &mut egui::Ui, size: Vec2) -> egui::Response {
    if has_perched_mascot() || with_theme_resources(|r| r.texture("header_mascot").is_none()) {
        let (_, response) = ui.allocate_exact_size(Vec2::ZERO, Sense::hover());
        return response;
    }
    let (slot, response) = ui.allocate_exact_size(size, Sense::hover());
    with_theme_resources(|resources| {
        if let Some(texture) = resources.texture("header_mascot") {
            let [w, h] = texture.size();
            if w > 0 && h > 0 {
                let fit = (slot.width() / w as f32).min(slot.height() / h as f32);
                let rect = egui::Rect::from_center_size(slot.center(), Vec2::new(w as f32 * fit, h as f32 * fit));
                paint_theme_sprite(ui, texture, rect, Color32::WHITE);
            }
        }
    });
    response
}

pub(crate) fn paint_home_corner_sprite(ui: &egui::Ui) {
    let Some(sprite) = desktop_v2().and_then(|v| v.assets).and_then(|a| a.home_corner_sprite) else {
        return;
    };
    with_theme_resources(|resources| {
        let Some(texture) = resources.texture("home_corner_sprite") else { return };
        let [w, h] = texture.size();
        let bounds = ui.max_rect().shrink(dens(20.0));
        let scale = dens(sprite.scale.unwrap_or(1.0))
            .min(bounds.width() * 0.22 / w as f32)
            .min(bounds.height() * 0.22 / h as f32);
        if scale <= 0.0 {
            return;
        }
        let size = Vec2::new(w as f32, h as f32) * scale;
        let x = match sprite.anchor.unwrap_or(vgd::theme::HomeCornerAnchor::BottomRight) {
            vgd::theme::HomeCornerAnchor::BottomLeft => bounds.left(),
            vgd::theme::HomeCornerAnchor::BottomRight => bounds.right() - size.x,
        };
        let rect = egui::Rect::from_min_size(egui::pos2(x, bounds.bottom() - size.y), size);
        paint_theme_sprite(ui, texture, rect, Color32::WHITE);
    });
}

pub(crate) fn paint_corner_ornament(ui: &mut egui::Ui, size: Vec2) -> egui::Response {
    if with_theme_resources(|r| r.texture("corner_ornament").is_none()) {
        let (_, response) = ui.allocate_exact_size(Vec2::ZERO, Sense::hover());
        return response;
    }
    let (slot, response) = ui.allocate_exact_size(size, Sense::hover());
    with_theme_resources(|resources| {
        if let Some(texture) = resources.texture("corner_ornament") {
            paint_theme_sprite(ui, texture, slot, Color32::WHITE);
        }
    });
    response
}

pub(crate) struct SettingRow<'a> {
    title: &'a str,
    caption: Option<&'a str>,
    help: Option<&'a str>,
    badge: Option<StatusBadge<'a>>,
}

impl<'a> SettingRow<'a> {
    pub(crate) fn new(title: &'a str) -> Self {
        Self {
            title,
            caption: None,
            help: None,
            badge: None,
        }
    }

    pub(crate) fn caption(mut self, text: &'a str) -> Self {
        self.caption = Some(text);
        self
    }

    pub(crate) fn help(mut self, text: &'a str) -> Self {
        self.help = Some(text);
        self
    }

    pub(crate) fn badge(mut self, badge: StatusBadge<'a>) -> Self {
        self.badge = Some(badge);
        self
    }

    pub(crate) fn show(
        self,
        ui: &mut egui::Ui,
        control: impl FnOnce(&mut egui::Ui),
    ) -> egui::InnerResponse<()> {
        let spacing = Spacing::current();
        let row_theme = desktop_v2().and_then(|v| v.rows);
        let title_font = font(TextRole::Body);
        let caption_font = font(TextRole::Caption);
        let width = ui.available_width();
        let left_w = (width * 0.5 - spacing.lg).max(80.0);
        let title_text = localized_display(self.title);
        let title_galley = ui
            .fonts_mut(|fonts| fonts.layout_no_wrap(title_text, title_font, pal().text));
        let title_h = title_galley.rect.height();
        let caption_galley = self.caption.map(|value| {
            ui.fonts_mut(|fonts| fonts.layout(value.to_owned(), caption_font, pal().muted, left_w))
        });
        let gap_y = dens(2.0);
        let cap_h = caption_galley
            .as_ref()
            .map_or(0.0, |galley| galley.rect.height());
        let left_content_h = if caption_galley.is_some() {
            title_h + gap_y + cap_h
        } else {
            title_h
        };
        let row_h = Heights::current().row.max(left_content_h + dens(16.0));
        let (row_rect, response) = ui.allocate_exact_size(Vec2::new(width, row_h), Sense::hover());
        if let Some(rows) = row_theme.as_ref() {
            let card = rows.row_style == Some(vgd::theme::RowStyle::Card);
            if card || rows.row_bg.is_some() {
                let fill = rows.row_bg.map(rgb).unwrap_or(pal().surface);
                let fill = if response.hovered() {
                    rows.row_hover_bg.map(rgb).unwrap_or(pal().surface_hi)
                } else { fill };
                let radius = rows.surface.as_ref().and_then(|s| s.radius).unwrap_or(rad(8) as f32);
                if let Some(surface) = rows.surface.as_ref() {
                    if let Some(slice) = surface.frame_9slice.as_ref() {
                        with_theme_resources(|resources| {
                            if let Some(texture) = resources.texture("frame_9slice") {
                                if let Some(shadow) = surface.shadow.as_ref() {
                                    theme_assets::paint_shadow(ui.painter(), row_rect, shadow, radius);
                                }
                                theme_assets::paint_nine_slice(
                                    ui.painter(),
                                    row_rect,
                                    texture,
                                    slice.insets.unwrap_or([0; 4]),
                                    slice.scale.unwrap_or(1.0),
                                    THEME_PIXEL_SNAP.with(|snap| snap.get()),
                                );
                            } else {
                                theme_assets::paint_surface(ui.painter(), row_rect, fill, surface, radius);
                            }
                        });
                    } else {
                        theme_assets::paint_surface(ui.painter(), row_rect, fill, surface, radius);
                    }
                } else {
                    ui.painter().rect_filled(row_rect, radius, fill);
                }
            }
        }

        let right_rect = row_rect;
        let mut right_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(right_rect)
                .layout(Layout::right_to_left(Align::Center)),
        );
        right_ui.spacing_mut().item_spacing.x = spacing.sm;
        control(&mut right_ui);
        let right_used_w = right_ui.min_rect().width().min(width);

        let pad_x = row_theme.as_ref().and_then(|r| r.padding).map(|p| pad(p[0])).unwrap_or(0.0);
        let left_top_y = (row_rect.center().y - left_content_h * 0.5).round();
        let avail_left_w = (row_rect.width() - right_used_w - spacing.lg).max(80.0);
        let left_rect = egui::Rect::from_min_size(
            egui::pos2(row_rect.left() + pad_x, left_top_y),
            Vec2::new((avail_left_w - pad_x * 2.0).max(0.0), left_content_h),
        );
        let title_center_y = (left_rect.top() + title_h * 0.5).round();
        let title_w = title_galley.rect.width();
        ui.painter().galley(
            egui::pos2(left_rect.left(), (title_center_y - title_h * 0.5).round()),
            title_galley,
            pal().text,
        );
        let mut next_x = left_rect.left() + title_w;
        if let Some(help) = self.help {
            next_x += pad(4.0);
            let help_rect = egui::Rect::from_center_size(
                egui::pos2(next_x + dens(10.0), title_center_y),
                Vec2::splat(dens(20.0)),
            );
            let mut help_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(help_rect)
                    .layout(Layout::centered_and_justified(egui::Direction::LeftToRight)),
            );
            HelpTip::new(help).show(&mut help_ui);
            next_x = help_rect.right();
        }
        if let Some(badge) = self.badge {
            next_x += spacing.sm;
            let badge_w =
                text_size(ui, badge.label, &font(TextRole::Caption)).x + 2.0 * pad(SMALL_TEXT_PAD);
            let badge_rect = egui::Rect::from_center_size(
                egui::pos2(next_x + badge_w * 0.5, title_center_y),
                Vec2::new(badge_w, dens(22.0)),
            );
            let mut badge_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(badge_rect)
                    .layout(Layout::centered_and_justified(egui::Direction::LeftToRight)),
            );
            badge.show(&mut badge_ui);
        }
        if let Some(galley) = caption_galley {
            let caption_pos = egui::pos2(left_rect.left(), left_rect.top() + title_h + gap_y);
            ui.painter().galley(caption_pos, galley, pal().muted);
        }
        egui::InnerResponse {
            inner: (),
            response,
        }
    }

    pub(crate) fn show_switch(self, ui: &mut egui::Ui, value: &mut bool) -> bool {
        let mut changed = false;
        self.show(ui, |ui| {
            changed = Switch::show(ui, value);
        });
        changed
    }

    pub(crate) fn show_segmented<T: PartialEq + Clone>(
        self,
        ui: &mut egui::Ui,
        value: &mut T,
        options: &[(T, String)],
    ) -> bool {
        let mut changed = false;
        self.show(ui, |ui| {
            changed = SegmentedControl::show(ui, value, options);
        });
        changed
    }
}

// ---------- статусный бейдж ----------

#[derive(Clone, Copy)]
pub(crate) enum StatusKind {
    Ok,
    Warn,
    Error,
    Neutral,
}

#[derive(Clone, Copy)]
pub(crate) struct StatusBadge<'a> {
    kind: StatusKind,
    label: &'a str,
    interactive: bool,
}

impl<'a> StatusBadge<'a> {
    pub(crate) fn new(kind: StatusKind, label: &'a str) -> Self {
        Self {
            kind,
            label,
            interactive: false,
        }
    }

    pub(crate) fn ok(label: &'a str) -> Self {
        Self::new(StatusKind::Ok, label)
    }

    pub(crate) fn clickable(mut self) -> Self {
        self.interactive = true;
        self
    }

    pub(crate) fn show(self, ui: &mut egui::Ui) -> egui::Response {
        let label = localized_display(self.label);
        let font = font(TextRole::Caption);
        let metrics = text_size(ui, &label, &font);
        let width = metrics.x + 2.0 * pad(8.0);
        let height = metrics.y + 2.0 * dens(3.0);
        let sense = if self.interactive {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), sense);
        let p = pal();
        let reference_dark =
            !p.lay.light && p.bg == Color32::BLACK && p.sidebar == Color32::from_rgb(11, 11, 11);
        let (mut fill, mut color) = match self.kind {
            StatusKind::Ok if reference_dark => (
                Color32::from_rgb(16, 24, 18),
                Color32::from_rgb(116, 214, 128),
            ),
            StatusKind::Ok => (p.ok_bg, p.ok),
            StatusKind::Warn => (p.warn_bg, p.warn),
            StatusKind::Error => (p.err.gamma_multiply(0.16), p.err),
            StatusKind::Neutral if reference_dark => (
                Color32::from_rgb(28, 28, 28),
                Color32::from_rgb(119, 119, 119),
            ),
            StatusKind::Neutral => (p.pill, p.muted),
        };
        let v2 = desktop_v2();
        if let Some(controls) = v2.as_ref().and_then(|v| v.controls.as_ref()) {
            let pal_override = controls.status_palette.as_ref();
            let chip = match self.kind {
                StatusKind::Ok => pal_override.and_then(|p| p.ready.as_ref()),
                StatusKind::Neutral => pal_override.and_then(|p| p.neutral.as_ref()),
                StatusKind::Warn => pal_override.and_then(|p| p.warning.as_ref()),
                StatusKind::Error => pal_override.and_then(|p| p.error.as_ref()),
            };
            if let Some(chip) = chip {
                if let Some(bg) = chip.bg { fill = rgb(bg); }
                if let Some(fg) = chip.fg { color = rgb(fg); }
            }
            if let Some(alpha) = controls.bg_alpha { fill = fill.gamma_multiply(alpha.clamp(0.0, 1.0)); }
        }
        let op = ui.opacity();
        if v2.as_ref().and_then(|v| v.controls.as_ref()).and_then(|c| c.status_style) != Some(vgd::theme::StatusStyle::Text) {
            ui.painter().rect_filled(rect, rad(6), fill.gamma_multiply(op));
        }
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, label, font, color.gamma_multiply(op));
        if self.interactive {
            resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        } else {
            resp
        }
    }
}

// ---------- подсказка ----------

pub(crate) struct HelpTip<'a> {
    value: &'a str,
}

impl<'a> HelpTip<'a> {
    pub(crate) fn new(value: &'a str) -> Self {
        Self { value }
    }

    pub(crate) fn show(self, ui: &mut egui::Ui) -> egui::Response {
        let (rect, resp) = ui.allocate_exact_size(Vec2::splat(dens(20.0)), Sense::click());
        #[cfg(test)]
        TEST_HELP_TIPS.with(|tips| tips.borrow_mut().push((rect, self.value.to_owned())));
        let memory_id = egui::Id::unique("help-tip-open");
        let was_open =
            ui.data(|data| data.get_temp::<Option<egui::Id>>(memory_id).flatten() == Some(resp.id));
        let clicked = resp.clicked();
        if clicked {
            ui.data_mut(|data| {
                data.insert_temp(memory_id, (!was_open).then_some(resp.id));
            });
        }
        let open =
            ui.data(|data| data.get_temp::<Option<egui::Id>>(memory_id).flatten() == Some(resp.id));
        let active = open || resp.hovered();
        let color = if active {
            pal().text_hover
        } else {
            pal().muted.gamma_multiply(0.65)
        };
        if active {
            ui.painter()
                .circle_filled(rect.center(), dens(15.0) * 0.5, pal().surface_hi);
        }
        ui.painter()
            .circle_stroke(rect.center(), dens(15.0) * 0.5, Stroke::new(1.0, color));
        // Центрируем сам знак, без верхнего и нижнего полей строки шрифта темы.
        let mark = ui.painter().layout_no_wrap(
            "?".into(),
            FontId::monospace(dens(10.5)),
            color,
        );
        let origin = rect.center() - mark.mesh_bounds.center().to_vec2();
        ui.painter().galley(origin, mark, color);

        if active {
            let screen = ui.ctx().content_rect();
            let tip_id = resp.id.with("popup");
            let rect_id = tip_id.with("rect");
            let previous_rect = ui.data(|data| data.get_temp::<egui::Rect>(rect_id));
            let estimated_h = previous_rect.map_or(dens(88.0), |rect| rect.height());
            let gap = dens(6.0);
            let below_y = rect.bottom() + gap;
            let tip_y = if below_y + estimated_h <= screen.bottom() {
                below_y
            } else {
                (rect.top() - gap - estimated_h).max(screen.top())
            };
            let tip_pos = egui::pos2(
                rect.left()
                    .min((screen.right() - HELP_TIP_MAX_WIDTH).max(screen.left())),
                tip_y,
            );
            let area = egui::Area::new(tip_id)
                .order(egui::Order::Tooltip)
                .fixed_pos(tip_pos)
                .show(ui.ctx(), |ui| {
                    ui.set_max_width(HELP_TIP_MAX_WIDTH);
                    egui::Frame::new()
                        .fill(pal().window)
                        .stroke(Stroke::new(1.0, pal().border))
                        .shadow(card_shadow())
                        .corner_radius(rad(8))
                        .inner_margin(Margin::symmetric(12, 9))
                        .show(ui, |ui| {
                            ui.add(
                                egui::Label::new(
                                    text(self.value, TextRole::Caption)
                                        .color(pal().text.gamma_multiply(0.88)),
                                )
                                .wrap(),
                            );
                        });
                });
            ui.data_mut(|data| data.insert_temp(rect_id, area.response.rect));
            if open && !clicked {
                let escape = ui.input(|input| input.key_pressed(egui::Key::Escape));
                let outside = ui.input(|input| {
                    input.pointer.any_pressed()
                        && input.pointer.latest_pos().is_some_and(|pointer| {
                            !area.response.rect.contains(pointer) && !rect.contains(pointer)
                        })
                });
                if escape || outside {
                    ui.data_mut(|data| data.insert_temp::<Option<egui::Id>>(memory_id, None));
                }
            }
        }
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    }
}

// ---------- фирменный знак ----------

/// Монолитная V-стрелка: аналитическая SDF-растеризация и кэшированная текстура.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct LogoKey {
    geometry_version: u8,
    size_px: u32,
    accent: [u8; 3],
    on_accent: [u8; 3],
    zero_radius: bool,
}

fn capsule_sdf(p: [f32; 2], a: [f32; 2], b: [f32; 2], thickness: f32) -> f32 {
    let ab = [b[0] - a[0], b[1] - a[1]];
    let ap = [p[0] - a[0], p[1] - a[1]];
    let t = ((ap[0] * ab[0] + ap[1] * ab[1]) / (ab[0] * ab[0] + ab[1] * ab[1])).clamp(0.0, 1.0);
    let dx = p[0] - (a[0] + ab[0] * t);
    let dy = p[1] - (a[1] + ab[1] * t);
    (dx * dx + dy * dy).sqrt() - thickness * 0.5
}

fn round_box_sdf(p: [f32; 2], radius: f32) -> f32 {
    let q = [
        (p[0] - 18.0).abs() - (18.0 - radius),
        (p[1] - 18.0).abs() - (18.0 - radius),
    ];
    let outside = (q[0].max(0.0).powi(2) + q[1].max(0.0).powi(2)).sqrt();
    outside + q[0].max(q[1]).min(0.0) - radius
}

fn sdf_coverage(distance: f32, width: f32) -> f32 {
    let t = (0.5 - distance / width.max(f32::EPSILON)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn logo_image(key: LogoKey) -> egui::ColorImage {
    const SAMPLES: usize = 8;
    let n = key.size_px as usize;
    let mut rgba = vec![0_u8; n * n * 4];
    let radius = if key.zero_radius { 0.0 } else { 9.4 };
    let aa_width = 1.1 * 36.0 / n as f32;
    for y in 0..n {
        for x in 0..n {
            let mut sum = [0_u32; 4];
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let p = [
                        36.0 * (x as f32 + (sx as f32 + 0.5) / SAMPLES as f32) / n as f32,
                        36.0 * (y as f32 + (sy as f32 + 0.5) / SAMPLES as f32) / n as f32,
                    ];
                    let background = sdf_coverage(round_box_sdf(p, radius), aa_width);
                    let v1 = capsule_sdf(p, [12.0, 9.5], [18.0, 21.5], 3.30);
                    let v2 = capsule_sdf(p, [18.0, 21.5], [24.0, 9.5], 3.30);
                    let line = capsule_sdf(p, [11.5, 26.5], [24.5, 26.5], 3.04);
                    let foreground = sdf_coverage(v1.min(v2).min(line), aa_width);
                    let mut c = [0_u8; 4];
                    for (channel, (accent, on_accent)) in c[..3]
                        .iter_mut()
                        .zip(key.accent.iter().zip(key.on_accent.iter()))
                    {
                        *channel = (*accent as f32
                            + (*on_accent as f32 - *accent as f32) * foreground)
                            .round() as u8;
                    }
                    c[3] = (255.0 * background).round() as u8;
                    for (dst, src) in sum.iter_mut().zip(c) {
                        *dst += src as u32;
                    }
                }
            }
            let offset = (y * n + x) * 4;
            for channel in 0..4 {
                rgba[offset + channel] = (sum[channel] / (SAMPLES * SAMPLES) as u32) as u8;
            }
        }
    }
    egui::ColorImage::from_rgba_unmultiplied([n, n], &rgba)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct DownloadTrayKey {
    size_px: u32,
    color: [u8; 4],
}

fn download_tray_image(key: DownloadTrayKey) -> egui::ColorImage {
    const SAMPLES: usize = 8;
    const ARC_SEGMENTS: usize = 6;
    let n = key.size_px as usize;
    let mut rgba = vec![0_u8; n * n * 4];
    let aa_width = 1.1 * 24.0 / n as f32;
    for y in 0..n {
        for x in 0..n {
            let offset = (y * n + x) * 4;
            rgba[offset..offset + 3].copy_from_slice(&key.color[..3]);
            let mut alpha = 0_u32;
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let point = [
                        24.0 * (x as f32 + (sx as f32 + 0.5) / SAMPLES as f32) / n as f32,
                        24.0 * (y as f32 + (sy as f32 + 0.5) / SAMPLES as f32) / n as f32,
                    ];
                    let mut distance = capsule_sdf(point, [12.0, 4.0], [12.0, 14.2], 1.95)
                        .min(capsule_sdf(point, [8.2, 10.5], [12.0, 14.5], 1.95))
                        .min(capsule_sdf(point, [12.0, 14.5], [15.8, 10.5], 1.95))
                        .min(capsule_sdf(point, [4.5, 15.0], [4.5, 18.2], 1.95))
                        .min(capsule_sdf(point, [19.5, 18.2], [19.5, 15.0], 1.95))
                        .min(capsule_sdf(point, [5.5, 19.2], [18.5, 19.2], 1.95));
                    for segment in 0..ARC_SEGMENTS {
                        let point_on_arc = |center: [f32; 2], angle: f32| {
                            [center[0] + angle.cos(), center[1] + angle.sin()]
                        };
                        let t0 = segment as f32 / ARC_SEGMENTS as f32;
                        let t1 = (segment + 1) as f32 / ARC_SEGMENTS as f32;
                        let left_a = point_on_arc(
                            [5.5, 18.2],
                            std::f32::consts::PI + std::f32::consts::FRAC_PI_2 * t0,
                        );
                        let left_b = point_on_arc(
                            [5.5, 18.2],
                            std::f32::consts::PI + std::f32::consts::FRAC_PI_2 * t1,
                        );
                        let right_a = point_on_arc(
                            [18.5, 18.2],
                            std::f32::consts::FRAC_PI_2 - std::f32::consts::FRAC_PI_2 * t0,
                        );
                        let right_b = point_on_arc(
                            [18.5, 18.2],
                            std::f32::consts::FRAC_PI_2 - std::f32::consts::FRAC_PI_2 * t1,
                        );
                        distance = distance
                            .min(capsule_sdf(point, left_a, left_b, 1.95))
                            .min(capsule_sdf(point, right_a, right_b, 1.95));
                    }
                    alpha += (255.0 * sdf_coverage(distance, aa_width)).round() as u32;
                }
            }
            let coverage = alpha / (SAMPLES * SAMPLES) as u32;
            rgba[offset + 3] = (coverage * key.color[3] as u32 / 255) as u8;
        }
    }
    egui::ColorImage::from_rgba_unmultiplied([n, n], &rgba)
}

fn paint_download_tray(ui: &egui::Ui, rect: egui::Rect, color: Color32) {
    let pixels_per_point = ui.ctx().pixels_per_point();
    let px = ((rect.width() * pixels_per_point).round() as usize).max(16);
    let key = DownloadTrayKey {
        size_px: px as u32,
        color: [color.r(), color.g(), color.b(), color.a()],
    };
    let cache_id = egui::Id::unique(("vgd-download-tray-sdf-v1", key));
    let texture = ui
        .data(|data| data.get_temp::<egui::TextureHandle>(cache_id))
        .unwrap_or_else(|| {
            let texture = ui.ctx().load_texture(
                format!("download-tray-v1-{}-{:02x?}", key.size_px, key.color),
                download_tray_image(key),
                egui::TextureOptions::LINEAR,
            );
            ui.data_mut(|data| data.insert_temp(cache_id, texture.clone()));
            texture
        });
    let rect = round_rect_to_physical_pixels(rect, pixels_per_point);
    ui.painter().image(
        texture.id(),
        rect,
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        Color32::WHITE,
    );
}

fn round_rect_to_physical_pixels(rect: egui::Rect, pixels_per_point: f32) -> egui::Rect {
    let round = |value: f32| (value * pixels_per_point).round() / pixels_per_point;
    egui::Rect::from_min_max(
        egui::pos2(round(rect.left()), round(rect.top())),
        egui::pos2(round(rect.right()), round(rect.bottom())),
    )
}

pub(crate) fn paint_theme_logo(ui: &mut egui::Ui, size: f32) -> bool {
    let requested = ACTIVE_DESKTOP_V2.with(|active| {
        active
            .borrow()
            .as_ref()
            .and_then(|theme| theme.assets.as_ref())
            .is_some_and(|assets| assets.app_logo_override.is_some())
    });
    if !requested {
        return false;
    }
    let Some(texture) = with_theme_resources(|r| r.texture("app_logo_override").cloned()) else {
        return false;
    };
    let (slot, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let [w, h] = texture.size();
    let fit = size / w.max(h) as f32;
    let rect = egui::Rect::from_center_size(slot.center(), Vec2::new(w as f32 * fit, h as f32 * fit));
    paint_theme_sprite(ui, &texture, rect, Color32::WHITE);
    true
}

pub(crate) fn paint_app_logo(ui: &mut egui::Ui, size: f32) {
    if paint_theme_logo(ui, size) {
        return;
    }
    let p = pal();
    let px = ((size * ui.ctx().pixels_per_point()).round() as usize).max(16);
    let key = LogoKey {
        geometry_version: 3,
        size_px: px as u32,
        accent: [p.accent.r(), p.accent.g(), p.accent.b()],
        on_accent: [p.on_accent.r(), p.on_accent.g(), p.on_accent.b()],
        zero_radius: p.radius == 0.0,
    };
    let cache_id = egui::Id::unique(("vgd-app-logo-sdf-v3", key));
    let texture = ui
        .data(|d| d.get_temp::<egui::TextureHandle>(cache_id))
        .unwrap_or_else(|| {
            let texture = ui.ctx().load_texture(
                format!(
                    "app-logo-v{}-{}-{:02x?}-{:02x?}-{}",
                    key.geometry_version, key.size_px, key.accent, key.on_accent, key.zero_radius
                ),
                logo_image(key),
                egui::TextureOptions::LINEAR,
            );
            ui.data_mut(|d| d.insert_temp(cache_id, texture.clone()));
            texture
        });
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let rect = round_rect_to_physical_pixels(rect, ui.ctx().pixels_per_point());
    ui.painter().image(
        texture.id(),
        rect,
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        Color32::WHITE,
    );
}

// ---------- навигация M3 Pill ----------

pub(crate) fn min_safe_pad_x() -> f32 {
    NAV_SAFE_PAD_X * pad(1.0)
}

pub(crate) fn nav_safe_width(ui: &egui::Ui, base_nav_width: f32, labels: &[&str]) -> f32 {
    let font = font(TextRole::Caption);
    let max_label = labels
        .iter()
        .flat_map(|label| label.split_whitespace())
        .map(|word| text_size(ui, word, &font).x)
        .fold(0.0, f32::max);
    base_nav_width
        .max(dens(NAV_PILL_MIN_WIDTH))
        .max(max_label + 2.0 * min_safe_pad_x())
}

pub(crate) struct NavPillItem<'a> {
    icon: char,
    nav_key: &'a str,
    label: &'a str,
    selected: bool,
    badge: Option<usize>,
    dot: bool,
}

impl<'a> NavPillItem<'a> {
    pub(crate) fn new(icon: char, label: &'a str, selected: bool) -> Self {
        Self {
            icon,
            nav_key: "",
            label,
            selected,
            badge: None,
            dot: false,
        }
    }

    /// Optional themed image for this item ("download", "settings", "subs", "log").
    pub(crate) fn nav_key(mut self, key: &'a str) -> Self {
        self.nav_key = key;
        self
    }

    pub(crate) fn badge(mut self, badge: Option<usize>) -> Self {
        self.badge = badge;
        self
    }

    pub(crate) fn dot(mut self, dot: bool) -> Self {
        self.dot = dot;
        self
    }

    pub(crate) fn show(self, ui: &mut egui::Ui) -> egui::Response {
        let p = pal();
        let item_rect_size = Vec2::new(ui.available_width(), dens(54.0));
        let (item_rect, resp) = ui.allocate_exact_size(item_rect_size, Sense::click());
        let pill_rect = egui::Rect::from_center_size(
            egui::pos2(item_rect.center().x, item_rect.top() + dens(16.0)),
            Vec2::new(dens(56.0), dens(32.0)),
        );
        let pill_radius = if p.radius == 0.0 {
            0
        } else {
            dens(16.0).round().clamp(0.0, 255.0) as u8
        };
        if self.selected {
            ui.painter()
                .rect_filled(pill_rect, pill_radius, p.surface_hi);
        } else if resp.hovered() {
            ui.painter()
                .rect_filled(pill_rect, pill_radius, hover_of(p.sidebar));
        }
        let color = if self.selected {
            p.text_hover
        } else if resp.hovered() {
            p.text
        } else {
            p.muted
        };
        let icon_rect = egui::Rect::from_center_size(pill_rect.center(), Vec2::splat(dens(24.0)));
        if paint_nav_icon(ui, self.nav_key, icon_rect, color) {
            // Тема дала пиксельную иконку для этого пункта.
        } else if self.icon == I_DOWNLOAD {
            // Трей скачивания — вектор, значок шрифта на этой позиции хуже читается.
            paint_download_tray(
                ui,
                icon_rect,
                if self.selected { p.text_hover } else { p.muted },
            );
        } else {
            ui.painter().text(
                pill_rect.center(),
                Align2::CENTER_CENTER,
                glyph(self.icon),
                FontId::new(dens(16.0), icons()),
                color,
            );
        }
        let marker = egui::pos2(pill_rect.right() - dens(7.0), pill_rect.top() + dens(5.0));
        if let Some(count) = self.badge {
            let label = count.min(99).to_string();
            let radius = dens(if count > 9 { 8.0 } else { 7.0 });
            ui.painter().circle_filled(marker, radius, p.accent);
            ui.painter().text(
                marker,
                Align2::CENTER_CENTER,
                label,
                FontId::monospace(dens(9.0)),
                p.on_accent,
            );
        } else if self.dot {
            ui.painter().circle_filled(marker, dens(3.5), p.accent);
        }
        let label = localized_display(self.label);
        ui.painter().text(
            egui::pos2(item_rect.center().x, item_rect.bottom() - dens(9.0)),
            Align2::CENTER_CENTER,
            label,
            font(TextRole::Caption),
            color,
        );
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    }
}

// ---------- перетаскиваемый список ----------

#[derive(Clone, Copy)]
struct ReorderDrag {
    from: usize,
    grab_offset: f32,
}

pub(crate) fn reorderable_list_height(len: usize) -> f32 {
    let rows = desktop_v2().and_then(|v| v.rows);
    let height = dens(44.0) + rows.as_ref().and_then(|r| r.padding).map(|p| dens(p[1] * 2.0)).unwrap_or(0.0);
    let gap = rows.as_ref().and_then(|r| r.row_gap).map(dens).unwrap_or_else(|| if rows.as_ref().is_some_and(|r| r.row_style == Some(vgd::theme::RowStyle::Card)) { dens(4.0) } else { dens(1.0) });
    len as f32 * height + len.saturating_sub(1) as f32 * gap
}

pub(crate) struct ReorderableList<'a, T> {
    id: egui::Id,
    items: &'a mut Vec<T>,
    drag_enabled: Option<Vec<bool>>,
}

impl<'a, T> ReorderableList<'a, T> {
    pub(crate) fn new(id: egui::Id, items: &'a mut Vec<T>) -> Self {
        Self {
            id,
            items,
            drag_enabled: None,
        }
    }

    pub(crate) fn drag_enabled(mut self, enabled: Vec<bool>) -> Self {
        self.drag_enabled = Some(enabled);
        self
    }

    /// Меняет порядок сразу при пересечении середины соседней строки.
    /// Возвращённые content-прямоугольники исключают интерактивные контролы из drag.
    pub(crate) fn show(
        self,
        ui: &mut egui::Ui,
        mut content: impl FnMut(&mut egui::Ui, &T) -> Vec<egui::Rect>,
    ) -> Option<(usize, usize)> {
        let drag_id = self.id.with("drag");
        let mut drag = ui.data(|d| d.get_temp::<Option<ReorderDrag>>(drag_id).flatten());
        let row_theme = desktop_v2().and_then(|v| v.rows);
        let row_height = dens(44.0) + row_theme.as_ref().and_then(|r| r.padding).map(|p| dens(p[1] * 2.0)).unwrap_or(0.0);
        let row_gap = row_theme.as_ref().and_then(|r| r.row_gap).map(dens).unwrap_or_else(|| if row_theme.as_ref().is_some_and(|r| r.row_style == Some(vgd::theme::RowStyle::Card)) { dens(4.0) } else { dens(1.0) });
        let visual_inset = dens(6.0);
        let full_h = reorderable_list_height(self.items.len());
        let (list_rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), full_h), Sense::hover());
        let p = pal();
        let op = ui.opacity();
        let reference_dark =
            !p.lay.light && p.bg == Color32::BLACK && p.sidebar == Color32::from_rgb(11, 11, 11);
        let can_drag = |index: usize| {
            self.drag_enabled
                .as_ref()
                .and_then(|v| v.get(index))
                .copied()
                .unwrap_or(true)
        };
        let rects: Vec<egui::Rect> = (0..self.items.len())
            .map(|index| {
                egui::Rect::from_min_size(
                    egui::pos2(
                        list_rect.left(),
                        list_rect.top() + index as f32 * (row_height + row_gap),
                    ),
                    Vec2::new(list_rect.width(), row_height),
                )
            })
            .collect();
        for index in 1..rects.len() {
            let y = rects[index].top();
            if row_theme.as_ref().is_none_or(|r| r.row_style != Some(vgd::theme::RowStyle::Card)) {
            ui.painter().line_segment(
                [
                    egui::pos2(list_rect.left() + pad(16.0), y),
                    egui::pos2(list_rect.right() - pad(16.0), y),
                ],
                Stroke::new(if has_perched_mascot() { 2.0 } else { 1.0 }, p.divider.gamma_multiply(op)),
            );
            }
        }

        let lifted = drag.map(|state| state.from);
        let order = (0..self.items.len())
            .filter(|index| Some(*index) != lifted)
            .chain(lifted.into_iter());
        for index in order {
            let normal_rect = rects[index];
            let exclusions_id = self.id.with(("exclusions", index));
            let previous_exclusions = ui.data(|data| {
                data.get_temp::<Vec<egui::Rect>>(exclusions_id)
                    .unwrap_or_default()
            });
            let pointer = ui.ctx().input(|input| input.pointer.interact_pos());
            let over_exclusion = pointer.is_some_and(|pointer| {
                previous_exclusions
                    .iter()
                    .any(|rect| rect.contains(pointer))
            });
            let visual_rect = normal_rect.shrink2(Vec2::new(visual_inset, 0.0));
            let mut rect = visual_rect;
            if let Some(state) = drag.filter(|state| state.from == index) {
                if let Some(pointer) = ui.ctx().input(|i| i.pointer.latest_pos()) {
                    let y = pointer.y - state.grab_offset - normal_rect.height() / 2.0;
                    rect = egui::Rect::from_min_size(
                        egui::pos2(visual_rect.left(), y),
                        visual_rect.size(),
                    );
                }
            }
            let response = ui.interact(
                normal_rect,
                self.id.with(("row", index)),
                if can_drag(index) {
                    Sense::click_and_drag()
                } else {
                    Sense::hover()
                },
            );
            if response.hovered() && can_drag(index) && !over_exclusion {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
            }
            let started = response.drag_started() && can_drag(index) && !over_exclusion;
            if started {
                let pointer_y = pointer
                    .map(|point| point.y)
                    .unwrap_or(normal_rect.center().y);
                drag = Some(ReorderDrag {
                    from: index,
                    grab_offset: pointer_y - normal_rect.center().y,
                });
            }

            let active = drag.is_some_and(|state| state.from == index);
            let row_fill = if active {
                p.surface_hi
            } else if response.hovered() {
                if reference_dark {
                    p.pill
                } else {
                    hover_of(p.surface)
                }
            } else {
                Color32::TRANSPARENT
            };
            let row_fill = if row_theme.as_ref().is_some_and(|r| r.row_style == Some(vgd::theme::RowStyle::Card)) {
                if response.hovered() {
                    row_theme.as_ref().and_then(|r| r.row_hover_bg).map(rgb).unwrap_or(p.surface_hi)
                } else {
                    row_theme.as_ref().and_then(|r| r.row_bg).map(rgb).unwrap_or(p.surface)
                }
            } else { row_fill };
            let mut frame = egui::Frame::new()
                .fill(row_fill.gamma_multiply(op))
                .corner_radius(rad(if active { 9 } else { 8 }))
                .inner_margin(Margin {
                    left: pad(10.0).round().clamp(0.0, 120.0) as i8,
                    right: pad(10.0).round().clamp(0.0, 120.0) as i8,
                    top: 0,
                    bottom: 0,
                });
            if active {
                let mut shadow = card_shadow();
                shadow.color = shadow.color.gamma_multiply(op);
                frame = frame
                    .stroke(Stroke::new(1.0, p.border.gamma_multiply(op)))
                    .shadow(shadow);
            }
            let mut current_exclusions = Vec::new();
            ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(rect)
                    .layout(Layout::left_to_right(Align::Center)),
                |ui| {
                    frame.show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.set_min_height(row_height);
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = dens(10.0);
                            let badge = desktop_v2().and_then(|v| v.controls.and_then(|c| c.index_badge));
                            let badge_size = badge.as_ref().and_then(|badge| badge.size);
                            let badge_width = badge_size.map(|size| dens(size).min(row_height - dens(4.0)));
                            let (number_rect, _) = ui.allocate_exact_size(
                                Vec2::new(badge_width.unwrap_or(dens(20.0)), row_height),
                                Sense::hover(),
                            );
                            if let Some(badge) = badge.as_ref() {
                                let width = badge_width.unwrap_or(dens(18.0));
                                let badge_rect = egui::Rect::from_center_size(
                                    number_rect.left_center() + Vec2::new(width / 2.0, 0.0), Vec2::splat(width),
                                );
                                let radius = badge.radius.unwrap_or(999.0).min(255.0);
                                ui.painter().rect_filled(badge_rect, radius, badge.bg.map(rgb).unwrap_or(p.accent));
                                if let Some(border) = badge.border.as_ref() {
                                    let stroke = Stroke::new(border.width.unwrap_or(1.0), border.color.map(|c| Color32::from_rgba_unmultiplied(c.0[0],c.0[1],c.0[2],c.0[3])).unwrap_or(p.outline));
                                    ui.painter().rect_stroke(badge_rect, radius, stroke, StrokeKind::Inside);
                                }
                            }
                            ui.painter().text(
                                if badge_size.is_some() { number_rect.center() } else { number_rect.left_center() },
                                if badge_size.is_some() { Align2::CENTER_CENTER } else { Align2::LEFT_CENTER },
                                (index + 1).to_string(),
                                FontId::monospace(badge_size.map_or(12.5, |size| size * 0.54)),
                                badge.as_ref().and_then(|b| b.fg).map(rgb).unwrap_or(if can_drag(index) { p.muted } else { p.faint })
                                    .gamma_multiply(op),
                            );
                            current_exclusions = content(ui, &self.items[index]);
                        });
                    });
                },
            );
            let blocked_start = started
                && pointer.is_some_and(|pointer| {
                    current_exclusions.iter().any(|rect| rect.contains(pointer))
                });
            ui.data_mut(|data| data.insert_temp(exclusions_id, current_exclusions));
            if blocked_start {
                drag = None;
            }
        }

        let mut moved = None;
        if let Some(mut state) = drag {
            if ui.input(|i| i.pointer.any_released()) {
                drag = None;
            } else if let Some(pointer) = ui.ctx().input(|i| i.pointer.latest_pos()) {
                let mut target = state.from;
                while target > 0 && pointer.y < rects[target - 1].center().y {
                    target -= 1;
                }
                while target + 1 < rects.len() && pointer.y > rects[target + 1].center().y {
                    target += 1;
                }
                while target > 0 && !can_drag(target) {
                    target -= 1;
                }
                if target != state.from {
                    let item = self.items.remove(state.from);
                    self.items.insert(target, item);
                    moved = Some((state.from, target));
                    state.from = target;
                }
                drag = Some(state);
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                ui.ctx().request_repaint();
            }
        }
        ui.data_mut(|d| d.insert_temp(drag_id, drag));
        moved
    }
}

#[cfg(test)]
mod theme_v2_widget_tests {
    use super::*;

    fn setup_v2(v2: Option<vgd::theme::DesktopThemeV2>) {
        let mut theme = vgd::theme::dark();
        theme.desktop_v2 = v2;
        PAL.with(|p| p.set(Pal::of(&theme)));
        ACTIVE_DESKTOP_V2.with(|v| *v.borrow_mut() = theme.desktop_v2);
    }

    fn frame(ctx: &egui::Context, events: Vec<egui::Event>, mut draw: impl FnMut(&mut egui::Ui)) {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(560.0, 180.0))),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| draw(ui));
        output.textures_delta.clear();
    }

    #[test]
    fn theme_v2_render_widgets_card_row_switch_clicks_once() {
        setup_v2(Some(vgd::theme::DesktopThemeV2 {
            surfaces: Some(vgd::theme::Surfaces {
                container: Some(vgd::theme::Surface { corner_style: Some(vgd::theme::CornerStyle::PixelStepped), ..Default::default() }),
                ..Default::default()
            }),
            rows: Some(vgd::theme::Rows { row_style: Some(vgd::theme::RowStyle::Card), ..Default::default() }),
            controls: Some(vgd::theme::Controls { switch_style: Some(vgd::theme::SwitchStyle::IosSmooth), ..Default::default() }),
            ..Default::default()
        }));
        let ctx = egui::Context::default();
        let mut enabled = false;
        let rect = std::cell::Cell::new(egui::Rect::NOTHING);
        frame(&ctx, vec![], |ui| {
            let row = SettingRow::new("mixed-case title").show(ui, |ui| { Switch::show(ui, &mut enabled); });
            rect.set(row.response.rect);
        });
        let click = egui::pos2(rect.get().right() - 22.0, rect.get().center().y);
        frame(&ctx, vec![egui::Event::PointerMoved(click), egui::Event::PointerButton { pos: click, button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE }], |ui| {
            SettingRow::new("mixed-case title").show(ui, |ui| { Switch::show(ui, &mut enabled); });
        });
        frame(&ctx, vec![egui::Event::PointerButton { pos: click, button: egui::PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE }], |ui| {
            SettingRow::new("mixed-case title").show(ui, |ui| { Switch::show(ui, &mut enabled); });
        });
        assert!(enabled, "a child switch in a card row must receive the click");
    }

    #[test]
    fn theme_v2_render_widgets_unrelated_override_keeps_stock_toggle_path() {
        let ctx_a = egui::Context::default();
        let ctx_b = egui::Context::default();
        let run = |ctx: &egui::Context| {
            let mut value = false;
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                Switch::show(ui, &mut value);
            });
            let shapes = output.shapes.iter().map(|p| format!("{:?}", p.shape)).collect::<Vec<_>>();
            output.textures_delta.clear();
            shapes
        };
        setup_v2(None);
        let legacy = run(&ctx_a);
        setup_v2(Some(vgd::theme::DesktopThemeV2 {
            typography: Some(vgd::theme::Typography { text_case: Some(vgd::theme::TextCase::Sentence), ..Default::default() }),
            ..Default::default()
        }));
        let partial = run(&ctx_b);
        assert_eq!(legacy, partial, "typography-only v2 must not opt stock toggle into another painter");
    }

    #[test]
    fn theme_v2_render_widgets_reorder_drag_and_control_exclusion() {
        setup_v2(None);
        let control_rect = std::cell::Cell::new(egui::Rect::NOTHING);
        let render = |ctx: &egui::Context, items: &mut Vec<&'static str>, events: Vec<egui::Event>, with_control: bool| {
            let mut input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(560.0, 180.0))),
                events,
                ..Default::default()
            };
            input.time = Some(0.1);
            let mut output = ctx.run_ui(input, |ui| {
                ReorderableList::new(egui::Id::new(("widget-reorder", with_control)), items).show(ui, |ui, item| {
                    ui.label(*item);
                    if with_control {
                        let response = ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.button("control"));
                        control_rect.set(response.inner.rect);
                        vec![response.inner.rect]
                    } else { Vec::new() }
                });
            });
            output.textures_delta.clear();
        };
        let events = |pos, pressed| vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE },
        ];
        let ctx = egui::Context::default();
        let mut items = vec!["first", "second"];
        render(&ctx, &mut items, vec![], false);
        let from = egui::pos2(100.0, 22.0);
        render(&ctx, &mut items, events(from, true), false);
        render(&ctx, &mut items, vec![egui::Event::PointerMoved(egui::pos2(100.0, 70.0))], false);
        render(&ctx, &mut items, events(egui::pos2(100.0, 70.0), false), false);
        assert_eq!(items, ["second", "first"], "dragging the row body must reorder the intended item");

        let ctx = egui::Context::default();
        let mut items = vec!["first", "second"];
        render(&ctx, &mut items, vec![], true);
        let from_control = control_rect.get().center();
        render(&ctx, &mut items, events(from_control, true), true);
        render(&ctx, &mut items, vec![egui::Event::PointerMoved(egui::pos2(500.0, 70.0))], true);
        render(&ctx, &mut items, events(egui::pos2(500.0, 70.0), false), true);
        assert_eq!(items, ["first", "second"], "drag starting on a child control must be excluded");
    }

    #[test]
    fn theme_v2_render_widgets_localized_case_precedes_draw_but_values_stay_verbatim() {
        let render = |case| {
            setup_v2(Some(vgd::theme::DesktopThemeV2 {
                typography: Some(vgd::theme::Typography { text_case: Some(case), ..Default::default() }),
                ..Default::default()
            }));
            let ctx = egui::Context::default();
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                SettingRow::new("прИвет WORLD").show(ui, |ui| { ui.label("MiXeD https://EXAMPLE.test/Path"); });
            });
            let shapes = format!("{:?}", output.shapes);
            output.textures_delta.clear();
            shapes
        };
        let sentence = render(vgd::theme::TextCase::Sentence);
        assert!(sentence.contains("ПрИвет WORLD"), "sentence casing is applied to the localized row title before galley creation");
        assert!(sentence.contains("MiXeD https://EXAMPLE.test/Path"), "user-provided mixed case and URL remain verbatim");
        let preserve = render(vgd::theme::TextCase::Preserve);
        assert!(preserve.contains("прИвет WORLD"), "preserve mode retains the source label");
    }

    #[test]
    fn theme_v2_render_widgets_builtin_reference_dark_and_sdf_logo() {
        setup_v2(None);
        let p = pal();
        assert!(!p.lay.light, "builtin dark must not use light rendering");
        assert_eq!(p.bg, Color32::BLACK);
        assert_eq!(p.sidebar, Color32::from_rgb(11, 11, 11));

        let reference_fill = Color32::from_rgb(16, 24, 18);
        let reference_fg = Color32::from_rgb(116, 214, 128);
        assert_ne!(reference_fill, p.ok_bg, "reference-dark fill must not collapse to generic fallback");
        assert_eq!(reference_fg, p.ok);
        crate::theme_assets::test_reset_texture_reads();

        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            StatusBadge::ok("original reference dark").show(ui);
            paint_app_logo(ui, 24.0);
        });

        let badge_rect = output.shapes.iter().find_map(|painted| match &painted.shape {
            egui::Shape::Rect(rect) if rect.fill == reference_fill => Some(rect.rect),
            _ => None,
        });
        assert!(badge_rect.is_some(), "original reference_dark StatusBadge fill must be painted; shapes={:#?}", output.shapes);

        let badge_text = output.shapes.iter().find_map(|painted| match &painted.shape {
            egui::Shape::Text(text) if text.fallback_color == reference_fg => Some(text.galley.text().to_owned()),
            _ => None,
        });
        assert_eq!(badge_text.as_deref(), Some("original reference dark"), "original reference_dark StatusBadge foreground must be painted");

        let logo_mesh = output.shapes.iter().find_map(|painted| match &painted.shape {
            egui::Shape::Mesh(mesh) => {
                let texture_name = ctx.tex_manager().read().meta(mesh.texture_id).map(|meta| meta.name.clone());
                if texture_name.as_deref().is_some_and(|name| name.starts_with("app-logo-v3-")) {
                    Some(mesh.as_ref())
                } else {
                    None
                }
            }
            _ => None,
        }).expect("original SDF logo texture mesh must be painted");

        let logo_texture_name = ctx.tex_manager().read().meta(logo_mesh.texture_id).expect("SDF logo texture meta").name.clone();
        assert!(logo_texture_name.starts_with("app-logo-v3-"), "original SDF logo texture, got {logo_texture_name}");
        assert!(!logo_texture_name.starts_with("theme:app_logo_override"), "logo override must not replace builtin SDF");
        assert_eq!(logo_mesh.vertices.len(), 4);
        assert_eq!(logo_mesh.indices, vec![0, 1, 2, 2, 1, 3]);
        assert_eq!(logo_mesh.vertices[0].uv, egui::pos2(0.0, 0.0));
        assert_eq!(logo_mesh.vertices[1].uv, egui::pos2(1.0, 0.0));
        assert_eq!(logo_mesh.vertices[2].uv, egui::pos2(0.0, 1.0));
        assert_eq!(logo_mesh.vertices[3].uv, egui::pos2(1.0, 1.0));
        assert_eq!(crate::theme_assets::test_texture_reads("app_logo_override"), 0, "builtin logo must not read app_logo_override");

        output.textures_delta.clear();
    }

    #[test]
    fn theme_v2_render_widgets_row_nineslice_and_click() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("vgd-setting-row-nineslice-{}-{unique}", std::process::id()));
        let dirname = "row_nineslice";
        let package_dir = root.join(dirname);
        let assets_dir = package_dir.join("assets");
        std::fs::create_dir_all(&assets_dir).unwrap();

        let frame_path = assets_dir.join("frame.png");
        image::save_buffer(&frame_path, &[255_u8; 12 * 10 * 4], 12, 10, image::ColorType::Rgba8).unwrap();
        assert!(frame_path.is_file());

        let insets = [2_u32, 4, 3, 1]; // [top, right, bottom, left], source is 12x10.
        let v2 = vgd::theme::DesktopThemeV2 {
            rows: Some(vgd::theme::Rows {
                row_style: Some(vgd::theme::RowStyle::Card),
                surface: Some(vgd::theme::Surface {
                    frame_9slice: Some(vgd::theme::NineSlice {
                        path: Some(vgd::theme::AssetPath::new("frame.png")),
                        insets: Some(insets),
                        scale: Some(1.0),
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            }),
            ..Default::default()
        };
        let mut package_theme = vgd::theme::dark();
        package_theme.desktop_v2 = Some(v2);
        std::fs::write(package_dir.join("theme.json"), serde_json::to_vec_pretty(&package_theme).unwrap()).unwrap();

        let loaded = vgd::theme::load_in(&root, &format!("{}{dirname}", vgd::theme::PACK_PREFIX)).unwrap();
        let ctx = egui::Context::default();
        ctx.set_pixels_per_point(1.0);
        let applied = crate::THEME_RESOURCES.with(|resources| {
            resources.borrow_mut().apply(&ctx, &loaded, &root, 0)
        });
        applied.unwrap();

        PAL.with(|p| p.set(Pal::of(&loaded.theme)));
        ACTIVE_DESKTOP_V2.with(|v| *v.borrow_mut() = loaded.theme.desktop_v2.clone());

        let switch_rect = std::cell::Cell::new(egui::Rect::NOTHING);
        let row_rect = std::cell::Cell::new(egui::Rect::NOTHING);
        let render = |events: Vec<egui::Event>, enabled: &mut bool, toggles: &mut usize| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(560.0, 180.0))),
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                let response = SettingRow::new("nested switch").show(ui, |ui| {
                    if Switch::show(ui, enabled) {
                        *toggles += 1;
                    }
                    switch_rect.set(ui.min_rect());
                });
                row_rect.set(response.response.rect);
            });
            output.textures_delta.clear();
            output
        };

        let mut enabled = false;
        let mut toggles = 0_usize;
        let output = render(vec![], &mut enabled, &mut toggles);
        let row = row_rect.get();
        assert!(row.is_positive(), "SettingRow rect must be available");

        let frame_texture_id = with_theme_resources(|resources| {
            resources.texture("frame_9slice").expect("valid temp package frame_9slice resource").id()
        });
        let frame_meshes: Vec<&egui::Mesh> = output.shapes.iter().filter_map(|painted| match &painted.shape {
            egui::Shape::Mesh(mesh) if mesh.texture_id == frame_texture_id => Some(mesh.as_ref()),
            _ => None,
        }).collect();
        assert_eq!(frame_meshes.len(), 1, "SettingRow itself must paint exactly one nine-slice mesh; shapes={:#?}", output.shapes);
        let mesh = frame_meshes[0];
        assert_eq!(mesh.vertices.len(), 36, "nine-slice must emit four vertices per cell");
        let mut expected_indices = Vec::new();
        for cell in 0..9_u32 {
            let i = cell * 4;
            expected_indices.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
        }
        assert_eq!(mesh.indices, expected_indices, "nine-slice must emit six triangles per cell");

        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for vertex in &mesh.vertices {
            min_x = min_x.min(vertex.pos.x);
            min_y = min_y.min(vertex.pos.y);
            max_x = max_x.max(vertex.pos.x);
            max_y = max_y.max(vertex.pos.y);
        }
        let mesh_rect = egui::Rect::from_min_max(egui::pos2(min_x, min_y), egui::pos2(max_x, max_y));
        let epsilon = 1e-4;
        for (actual, expected, name) in [
            (mesh_rect.left(), row.left(), "left"),
            (mesh_rect.top(), row.top(), "top"),
            (mesh_rect.right(), row.right(), "right"),
            (mesh_rect.bottom(), row.bottom(), "bottom"),
        ] {
            assert!((actual - expected).abs() < epsilon, "nine-slice {name}: actual={actual} expected={expected}");
        }

        let source_size = [12.0_f32, 10.0_f32];
        let [top, right, bottom, left] = insets.map(|value| value as f32);
        let us = [0.0, left / source_size[0], 1.0 - right / source_size[0], 1.0];
        let vs = [0.0, top / source_size[1], 1.0 - bottom / source_size[1], 1.0];
        let vertex = |y: usize, x: usize, j: usize| mesh.vertices[(y * 3 + x) * 4 + j];
        for y in 0..3 {
            for x in 0..3 {
                let p0 = vertex(y, x, 0);
                let p1 = vertex(y, x, 1);
                let p2 = vertex(y, x, 2);
                let p3 = vertex(y, x, 3);
                let expected_uv = [
                    egui::pos2(us[x], vs[y]),
                    egui::pos2(us[x + 1], vs[y]),
                    egui::pos2(us[x + 1], vs[y + 1]),
                    egui::pos2(us[x], vs[y + 1]),
                ];
                let actual_uv = [p0.uv, p1.uv, p2.uv, p3.uv];
                for j in 0..4 {
                    assert!((actual_uv[j].x - expected_uv[j].x).abs() < epsilon, "cell=({x},{y}) uv={j} x");
                    assert!((actual_uv[j].y - expected_uv[j].y).abs() < epsilon, "cell=({x},{y}) uv={j} y");
                }
            }
        }

        assert!(switch_rect.get().is_positive(), "nested switch rect must be captured; row={row:?}");
        let click = switch_rect.get().center();
        assert!(row.contains(click), "nested switch center must remain inside SettingRow");
        let _press = render(
            vec![
                egui::Event::PointerMoved(click),
                egui::Event::PointerButton { pos: click, button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE },
            ],
            &mut enabled,
            &mut toggles,
        );
        let _release = render(
            vec![
                egui::Event::PointerMoved(click),
                egui::Event::PointerButton { pos: click, button: egui::PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE },
            ],
            &mut enabled,
            &mut toggles,
        );
        assert_eq!(toggles, 1, "nested switch must receive exactly one click for real press/release");
        assert!(enabled, "nested switch value must toggle on");

        let _ = std::fs::remove_dir_all(&root);
    }
}
