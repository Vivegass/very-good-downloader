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
                ui.add(egui::Label::new(text(self.title, TextRole::PageTitle)).truncate());
                ui.with_layout(Layout::right_to_left(Align::Center), actions);
            },
        );
        ui.add_space(Spacing::current().lg);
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
    let seg_pad_x = if legacy_metrics {
        12.0 * pal().lay.padding
    } else {
        pad(10.0)
    };
    let item_widths: Vec<f32> = options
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
                let mut items: Vec<(&(T, String), f32, Option<&str>)> = options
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

pub(crate) fn legacy_card(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    card_frame(margin(12.0, 6.0)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui);
    });
}

pub(crate) struct SettingCard;

impl SettingCard {
    pub(crate) fn show(
        ui: &mut egui::Ui,
        add: impl FnOnce(&mut egui::Ui),
    ) -> egui::InnerResponse<()> {
        card_frame(margin(SPACE_LG, SPACE_MD)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        })
    }

    pub(crate) fn divider(ui: &mut egui::Ui) {
        Self::divider_with_opacity(ui, 1.0);
    }

    pub(crate) fn divider_with_opacity(ui: &mut egui::Ui, opacity: f32) {
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
        ui.painter().rect_filled(
            rect,
            0,
            pal().divider.gamma_multiply(opacity.clamp(0.0, 1.0)),
        );
    }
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
        let title_font = font(TextRole::Body);
        let caption_font = font(TextRole::Caption);
        let width = ui.available_width();
        let left_w = (width * 0.5 - spacing.lg).max(80.0);
        let title_galley = ui
            .fonts_mut(|fonts| fonts.layout_no_wrap(self.title.to_owned(), title_font, pal().text));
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

        let right_rect = row_rect;
        let mut right_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(right_rect)
                .layout(Layout::right_to_left(Align::Center)),
        );
        right_ui.spacing_mut().item_spacing.x = spacing.sm;
        control(&mut right_ui);
        let right_used_w = right_ui.min_rect().width().min(width);

        let left_top_y = (row_rect.center().y - left_content_h * 0.5).round();
        let avail_left_w = (row_rect.width() - right_used_w - spacing.lg).max(80.0);
        let left_rect = egui::Rect::from_min_size(
            egui::pos2(row_rect.left(), left_top_y),
            Vec2::new(avail_left_w, left_content_h),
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
        let font = font(TextRole::Caption);
        let metrics = text_size(ui, self.label, &font);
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
        let (fill, color) = match self.kind {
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
        let op = ui.opacity();
        ui.painter()
            .rect_filled(rect, rad(6), fill.gamma_multiply(op));
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            self.label,
            font,
            color.gamma_multiply(op),
        );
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
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            "?",
            FontId::monospace(dens(10.5)),
            color,
        );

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

pub(crate) fn paint_app_logo(ui: &mut egui::Ui, size: f32) {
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
    label: &'a str,
    selected: bool,
    badge: Option<usize>,
    dot: bool,
}

impl<'a> NavPillItem<'a> {
    pub(crate) fn new(icon: char, label: &'a str, selected: bool) -> Self {
        Self {
            icon,
            label,
            selected,
            badge: None,
            dot: false,
        }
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
        if self.icon == I_DOWNLOAD {
            // Трей скачивания — вектор, значок шрифта на этой позиции хуже читается.
            let icon_rect =
                egui::Rect::from_center_size(pill_rect.center(), Vec2::splat(dens(24.0)));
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
        ui.painter().text(
            egui::pos2(item_rect.center().x, item_rect.bottom() - dens(9.0)),
            Align2::CENTER_CENTER,
            self.label,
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
    len as f32 * dens(44.0) + len.saturating_sub(1) as f32 * dens(1.0)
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
        let row_height = dens(44.0);
        let row_gap = dens(1.0);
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
            ui.painter().line_segment(
                [
                    egui::pos2(list_rect.left() + pad(16.0), y),
                    egui::pos2(list_rect.right() - pad(16.0), y),
                ],
                Stroke::new(1.0, p.divider.gamma_multiply(op)),
            );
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
                            let (number_rect, _) = ui.allocate_exact_size(
                                Vec2::new(dens(20.0), row_height),
                                Sense::hover(),
                            );
                            ui.painter().text(
                                number_rect.left_center(),
                                Align2::LEFT_CENTER,
                                (index + 1).to_string(),
                                FontId::monospace(12.5),
                                (if can_drag(index) { p.muted } else { p.faint })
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
