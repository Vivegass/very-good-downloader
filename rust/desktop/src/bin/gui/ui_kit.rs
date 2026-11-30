//! Единая библиотека визуальных компонентов Cobalt × Material Design 3.
//!
//! Цвета и метрики всегда берутся из текущей `Pal`/`Lay`. Модуль не знает о
//! настройках, очереди и других состояниях приложения.

use super::*;

// ---------- токены ----------

pub(crate) const SPACE_XS: f32 = 4.0;
pub(crate) const SPACE_SM: f32 = 8.0;
pub(crate) const SPACE_MD: f32 = 12.0;
pub(crate) const SPACE_LG: f32 = 16.0;
pub(crate) const SPACE_XL: f32 = 24.0;

pub(crate) const H_HERO: f32 = 44.0;
pub(crate) const H_SEARCH: f32 = 38.0;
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
    Caption,
}

#[derive(Clone, Copy)]
pub(crate) enum CaptionTone {
    Muted,
    Faint,
}

/// `font_scale` уже применён к FontData в setup_fonts(): здесь только базовые размеры.
pub(crate) fn font(role: TextRole) -> FontId {
    let size = match role {
        TextRole::PageTitle => 18.0,
        TextRole::SectionHeader | TextRole::Caption => 12.0,
        TextRole::Body => 13.5,
    };
    if pal().lay.bold && matches!(role, TextRole::PageTitle | TextRole::SectionHeader) {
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
        TextRole::Body => RichText::new(value)
            .font(font(TextRole::Body))
            .color(pal().text),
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
    };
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
        let height = match self.kind {
            SearchKind::Search => Heights::current().search,
            SearchKind::Omnibox => Heights::current().hero,
        };
        let horizontal = pad(SPACE_MD).round().clamp(0.0, 120.0) as i8;
        let kind = self.kind;
        let id = self.id;
        let value = self.value;
        egui::Frame::new()
            .fill(pal().field)
            .stroke(Stroke::new(
                1.0,
                if focused { pal().muted } else { pal().border },
            ))
            .corner_radius(field_radius)
            .inner_margin(Margin::symmetric(horizontal, 0))
            .show(ui, |ui| {
                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), height),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = Spacing::current().xs;
                        ui.label(
                            RichText::new(glyph(self.icon).to_string())
                                .family(icons())
                                .size(16.0)
                                .color(if focused { pal().text } else { pal().faint }),
                        );
                        let clear_width = if value.is_empty() {
                            0.0
                        } else {
                            Heights::current().small + Spacing::current().xs
                        };
                        let width = (ui.available_width() - clear_width).max(40.0);
                        let response = match kind {
                            SearchKind::Search => ui.add(
                                egui::TextEdit::singleline(value)
                                    .id(id)
                                    .frame(egui::Frame::NONE)
                                    .font(TextStyle::Body)
                                    .desired_width(width)
                                    .hint_text(caption(self.hint, CaptionTone::Faint)),
                            ),
                            SearchKind::Omnibox => ui.add(
                                egui::TextEdit::multiline(value)
                                    .id(id)
                                    .frame(egui::Frame::NONE)
                                    .font(TextStyle::Body)
                                    .desired_rows(1)
                                    .desired_width(width)
                                    .hint_text(caption(self.hint, CaptionTone::Faint)),
                            ),
                        };
                        let mut cleared = false;
                        if !value.is_empty()
                            && Button::new("очистить")
                                .icon(I_CLOSE)
                                .variant(ButtonVariant::IconSmall)
                                .show(ui)
                                .clicked()
                        {
                            value.clear();
                            cleared = true;
                        }
                        SearchBarOutput { response, cleared }
                    },
                )
                .inner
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
        segmented_renderer(ui, value, options, Heights::current().control, 13.5, false)
    }
}

fn segmented_renderer<T: PartialEq + Clone>(
    ui: &mut egui::Ui,
    value: &mut T,
    options: &[(T, String)],
    height: f32,
    font_size: f32,
    legacy_metrics: bool,
) -> bool {
    let mut changed = false;
    let font = FontId::monospace(font_size);
    let horizontal_padding = if legacy_metrics {
        24.0 * pal().lay.padding
    } else {
        2.0 * pad(SMALL_TEXT_PAD)
    };
    let total: f32 = options
        .iter()
        .map(|(_, label)| (text_size(ui, label, &font).x + horizontal_padding).max(48.0) + 2.0)
        .sum::<f32>()
        + 6.0;
    let width = total.min(ui.available_width());
    egui::Frame::new()
        .fill(pal().field)
        .stroke(Stroke::new(1.0, pal().border))
        .corner_radius(btn_rad(11))
        .inner_margin(3)
        .show(ui, |ui| {
            ui.set_max_width((width - 6.0).max(0.0));
            ui.spacing_mut().item_spacing = Vec2::new(2.0, 2.0);
            ui.horizontal_wrapped(|ui| {
                let rtl = ui.layout().main_dir() == egui::Direction::RightToLeft;
                let items: Vec<&(T, String)> = if rtl {
                    options.iter().rev().collect()
                } else {
                    options.iter().collect()
                };
                for (option, label) in items {
                    let size = text_size(ui, label, &font).x + horizontal_padding;
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(size.max(48.0), height), Sense::click());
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
    segmented_renderer(ui, value, options, dens(30.0), 13.0, true)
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
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
        ui.painter().rect_filled(rect, 0, pal().divider);
    }
}

pub(crate) struct SettingRow<'a> {
    title: &'a str,
    caption: Option<&'a str>,
    help: Option<&'a str>,
    badge: Option<StatusBadge<'a>>,
    leading_icon: Option<char>,
}

impl<'a> SettingRow<'a> {
    pub(crate) fn new(title: &'a str) -> Self {
        Self {
            title,
            caption: None,
            help: None,
            badge: None,
            leading_icon: None,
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

    pub(crate) fn leading_icon(mut self, icon: char) -> Self {
        self.leading_icon = Some(icon);
        self
    }

    pub(crate) fn show(
        self,
        ui: &mut egui::Ui,
        control: impl FnOnce(&mut egui::Ui),
    ) -> egui::InnerResponse<()> {
        let min_height = Heights::current().row;
        ui.allocate_ui_with_layout(
            Vec2::new(ui.available_width(), min_height),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.set_min_height(min_height);
                ui.spacing_mut().item_spacing.x = Spacing::current().xs;
                if let Some(icon) = self.leading_icon {
                    ui.label(
                        RichText::new(glyph(icon).to_string())
                            .family(icons())
                            .size(16.0)
                            .color(pal().muted),
                    );
                }
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = Spacing::current().xs;
                        ui.label(text(self.title, TextRole::Body));
                        if let Some(help) = self.help {
                            HelpTip::new(help).show(ui);
                        }
                    });
                    if let Some(value) = self.caption {
                        ui.add(egui::Label::new(caption(value, CaptionTone::Muted)).wrap());
                    }
                    if let Some(badge) = self.badge {
                        badge.show(ui);
                    }
                });
                ui.with_layout(Layout::right_to_left(Align::Center), control);
            },
        )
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
}

impl<'a> StatusBadge<'a> {
    pub(crate) fn new(kind: StatusKind, label: &'a str) -> Self {
        Self { kind, label }
    }

    pub(crate) fn show(self, ui: &mut egui::Ui) -> egui::Response {
        let font = font(TextRole::Caption);
        let width = text_size(ui, self.label, &font).x + 2.0 * pad(SMALL_TEXT_PAD);
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, dens(22.0)), Sense::hover());
        let (fill, color) = match self.kind {
            StatusKind::Ok => (pal().ok_bg, pal().ok),
            StatusKind::Warn => (pal().warn_bg, pal().warn),
            StatusKind::Error => (pal().err.gamma_multiply(0.16), pal().err),
            StatusKind::Neutral => (pal().pill, pal().muted),
        };
        ui.painter().rect_filled(rect, rad(11), fill);
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            self.label,
            font,
            color,
        );
        resp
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
        let (rect, resp) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
        let color = if resp.hovered() {
            pal().text
        } else {
            pal().faint
        };
        ui.painter()
            .circle_stroke(rect.center(), 7.5, Stroke::new(1.0, color));
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            "?",
            FontId::monospace(10.5),
            color,
        );
        resp.on_hover_ui(|ui| {
            ui.set_max_width(HELP_TIP_MAX_WIDTH);
            egui::Frame::new()
                .fill(pal().window)
                .stroke(Stroke::new(1.0, pal().border))
                .corner_radius(rad(10))
                .inner_margin(margin(SPACE_MD, SPACE_SM))
                .show(ui, |ui| {
                    ui.add(egui::Label::new(caption(self.value, CaptionTone::Muted)).wrap());
                });
        })
    }
}

// ---------- фирменный знак ----------

/// Монолитная V-стрелка без растровой текстуры и внешней обводки.
pub(crate) fn paint_app_logo(ui: &mut egui::Ui, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let p = ui.painter();
    let radius = if pal().radius == 0.0 {
        0
    } else {
        (size * 0.28).round().clamp(0.0, 255.0) as u8
    };
    p.rect_filled(rect, radius, pal().accent);

    let s = size / 36.0;
    let point = |x: f32, y: f32| rect.min + Vec2::new(x * s, y * s);
    let a = point(10.5, 11.5);
    let b = point(18.0, 22.5);
    let c = point(25.5, 11.5);
    let v_stroke = Stroke::new(3.6 * s, pal().on_accent);
    p.line_segment([a, b], v_stroke);
    p.line_segment([b, c], v_stroke);
    for center in [a, b, c] {
        p.circle_filled(center, 1.8 * s, pal().on_accent);
    }

    let left = point(12.5, 26.5);
    let right = point(23.5, 26.5);
    let line_stroke = Stroke::new(3.2 * s, pal().on_accent);
    p.line_segment([left, right], line_stroke);
    for center in [left, right] {
        p.circle_filled(center, 1.6 * s, pal().on_accent);
    }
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
        .max(NAV_PILL_MIN_WIDTH)
        .max(max_label + 2.0 * min_safe_pad_x())
}

pub(crate) struct NavPillItem<'a> {
    icon: char,
    label: &'a str,
    selected: bool,
}

impl<'a> NavPillItem<'a> {
    pub(crate) fn new(icon: char, label: &'a str, selected: bool) -> Self {
        Self {
            icon,
            label,
            selected,
        }
    }

    pub(crate) fn show(self, ui: &mut egui::Ui) -> egui::Response {
        let capsule_size = Vec2::new(dens(56.0), dens(32.0));
        let label_font = font(TextRole::Caption);
        let label_size = text_size(ui, self.label, &label_font);
        let width = capsule_size.x.max(label_size.x + 2.0 * min_safe_pad_x());
        let height = capsule_size.y + pad(SPACE_XS) + label_size.y;
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
        let hot = self.selected || resp.hovered();
        let capsule = egui::Rect::from_center_size(
            egui::pos2(rect.center().x, rect.top() + capsule_size.y / 2.0),
            capsule_size,
        );
        if hot {
            ui.painter()
                .rect_filled(capsule, btn_rad(16), pal().surface_hi);
        }
        let color = if hot { pal().text_hover } else { pal().muted };
        ui.painter().text(
            capsule.center(),
            Align2::CENTER_CENTER,
            glyph(self.icon),
            FontId::new(16.0, icons()),
            color,
        );
        ui.painter().text(
            egui::pos2(rect.center().x, rect.bottom() - label_size.y / 2.0),
            Align2::CENTER_CENTER,
            self.label,
            label_font,
            color,
        );
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    }
}

// ---------- перетаскиваемый список ----------

#[derive(Clone, Copy)]
struct ReorderDrag {
    from: usize,
    insertion: usize,
}

pub(crate) struct ReorderableList<'a, T> {
    id: egui::Id,
    items: &'a mut Vec<T>,
}

impl<'a, T> ReorderableList<'a, T> {
    pub(crate) fn new(id: egui::Id, items: &'a mut Vec<T>) -> Self {
        Self { id, items }
    }

    /// Возвращает `(откуда, куда)` после завершённого переноса.
    pub(crate) fn show(
        self,
        ui: &mut egui::Ui,
        mut content: impl FnMut(&mut egui::Ui, &T),
    ) -> Option<(usize, usize)> {
        let drag_id = self.id.with("drag");
        let mut drag = ui.data(|d| d.get_temp::<Option<ReorderDrag>>(drag_id).flatten());
        let mut rects = Vec::with_capacity(self.items.len());
        let spacing = Spacing::current();

        for (index, item) in self.items.iter().enumerate() {
            let lifted = drag.is_some_and(|state| state.from == index);
            let mut frame = egui::Frame::new()
                .corner_radius(rad(8))
                .inner_margin(margin(SPACE_SM, SPACE_XS));
            if lifted {
                frame = frame
                    .fill(pal().surface_hi)
                    .stroke(Stroke::new(1.0, pal().border))
                    .shadow(egui::Shadow {
                        offset: [0, 3],
                        blur: 10,
                        spread: 0,
                        color: Color32::from_black_alpha(if pal().lay.light { 24 } else { 80 }),
                    });
            }
            let response = frame.show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let (_, handle) =
                        ui.allocate_exact_size(Vec2::new(dens(24.0), dens(32.0)), Sense::drag());
                    let handle = handle.on_hover_cursor(egui::CursorIcon::Grab);
                    if handle.drag_started() {
                        drag = Some(ReorderDrag {
                            from: index,
                            insertion: index,
                        });
                    }
                    if handle.dragged() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                    }
                    ui.painter().text(
                        handle.rect.center(),
                        Align2::CENTER_CENTER,
                        "⠿",
                        font(TextRole::Body),
                        pal().faint,
                    );
                    content(ui, item);
                });
            });
            rects.push(response.response.rect);
            if index + 1 < self.items.len() {
                ui.add_space(spacing.xs);
            }
        }

        if let Some(mut state) = drag {
            if let Some(pointer) = ui.ctx().input(|i| i.pointer.latest_pos()) {
                state.insertion = rects
                    .iter()
                    .filter(|rect| pointer.y > rect.center().y)
                    .count();
            }
            drag = Some(state);
            if let Some(line_y) = insertion_y(&rects, state.insertion) {
                let left = rects
                    .first()
                    .map(|r| r.left())
                    .unwrap_or(ui.cursor().left());
                let right = rects
                    .first()
                    .map(|r| r.right())
                    .unwrap_or(ui.cursor().right());
                ui.painter().line_segment(
                    [egui::pos2(left, line_y), egui::pos2(right, line_y)],
                    Stroke::new(2.0, pal().accent),
                );
            }
        }

        let mut moved = None;
        if ui.input(|i| i.pointer.any_released()) {
            if let Some(state) = drag.take() {
                let mut target = state.insertion.min(self.items.len());
                if target > state.from {
                    target -= 1;
                }
                if state.from < self.items.len() && target != state.from {
                    let item = self.items.remove(state.from);
                    self.items.insert(target, item);
                    moved = Some((state.from, target));
                }
            }
        }
        ui.data_mut(|d| d.insert_temp(drag_id, drag));
        moved
    }
}

fn insertion_y(rects: &[egui::Rect], insertion: usize) -> Option<f32> {
    if rects.is_empty() {
        return None;
    }
    if insertion == 0 {
        Some(rects[0].top() - 2.0)
    } else if insertion >= rects.len() {
        Some(rects.last()?.bottom() + 2.0)
    } else {
        Some((rects[insertion - 1].bottom() + rects[insertion].top()) / 2.0)
    }
}
