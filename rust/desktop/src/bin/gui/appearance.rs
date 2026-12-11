//! Настройки → «оформление»: выбор темы и редактор своих тем (файлы в папке themes).

use super::*;
use vgd::i18n::tr;
use vgd::theme::{fonts, free_stem_in, icon_sets, read_from, slug, write_to, FILE_PREFIX};
use vgd::tr_format;

/// Состояние редактора тем.
#[derive(Default)]
pub(crate) struct ThemeUi {
    /// свои темы из папки (имя файла, тема); None — перечитать
    customs: Option<Vec<(String, Theme)>>,
    /// поле «название» (применяется кнопкой «переименовать»)
    name_edit: String,
    /// для какой темы заполнено name_edit
    name_for: String,
    /// тему меняли — записать в файл, когда отпустят мышь
    dirty: bool,
    /// «удалить» нажато один раз — ждём подтверждения
    confirm_delete: bool,
    msg: String,
    /// файлы тем, которые не прочитались (опечатка в JSON и т. п.)
    errors: Vec<String>,
    /// время изменения файла выбранной своей темы — чтобы подхватить правку в блокноте
    mtime: Option<std::time::SystemTime>,
    next_check: Option<std::time::Instant>,
    /// Состояние живой песочницы ui_kit; в Settings не сохраняется.
    preview_search: String,
    preview_omnibox: String,
    preview_segment: u32,
    preview_chips: [bool; 3],
    preview_switch: bool,
    preview_reorder: Vec<String>,
    sandbox_open: bool,
}

fn modified(p: &std::path::Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

impl App {
    /// Сменить тему (ключ как в Settings::theme) и сразу применить.
    fn select_theme(&mut self, ctx: &egui::Context, key: &str, t: Theme) {
        self.flush_theme();
        self.theme = t;
        self.s.theme = key.to_string();
        self.themes.confirm_delete = false;
        self.themes.mtime = None;
        apply_theme(ctx, &self.s.theme, &self.theme);
    }

    fn custom_stem(&self) -> Option<String> {
        self.s.theme.strip_prefix(FILE_PREFIX).map(String::from)
    }

    /// Записать изменённую свою тему в файл.
    fn flush_theme(&mut self) {
        if !self.themes.dirty {
            return;
        }
        self.themes.dirty = false;
        if let Some(stem) = self.custom_stem() {
            let path = theme::dir().join(format!("{stem}.json"));
            if let Err(e) = write_to(&path, &self.theme) {
                self.themes.msg = e;
            }
            self.themes.mtime = modified(&path);
            self.themes.customs = None;
        }
    }

    /// Файл выбранной своей темы изменили снаружи (в блокноте) — перечитать и применить, раз в секунду.
    pub(crate) fn watch_theme_file(&mut self, ctx: &egui::Context) {
        let Some(stem) = self.custom_stem() else {
            return;
        };
        if self.themes.dirty {
            return;
        }
        let now = std::time::Instant::now();
        if self.themes.next_check.is_some_and(|t| now < t) {
            return;
        }
        self.themes.next_check = Some(now + std::time::Duration::from_secs(1));
        ctx.request_repaint_after(std::time::Duration::from_millis(1100));
        let path = theme::dir().join(format!("{stem}.json"));
        let m = modified(&path);
        if self.themes.mtime.is_none() {
            self.themes.mtime = m;
            return;
        }
        if m.is_none() || m == self.themes.mtime {
            return;
        }
        self.themes.mtime = m;
        self.themes.customs = None;
        match read_from(&path) {
            Ok(t) => {
                self.theme = t;
                self.themes.name_for.clear();
                self.themes.msg = tr("файл темы изменён — применено", "theme file changed — applied").into();
                apply_theme(ctx, &self.s.theme, &self.theme);
            }
            Err(e) => self.themes.msg = e,
        }
    }

    /// Новая своя тема в папке (имя файла подбирается свободное) — и выбрать её.
    fn add_custom_theme(&mut self, ctx: &egui::Context, mut t: Theme) {
        t.sanitize();
        let dir = theme::dir();
        let stem = free_stem_in(&dir, &t.name);
        match write_to(&dir.join(format!("{stem}.json")), &t) {
            Ok(()) => {
                self.themes.customs = None;
                self.select_theme(ctx, &format!("{FILE_PREFIX}{stem}"), t);
            }
            Err(e) => self.themes.msg = e,
        }
    }

    pub(crate) fn ui_appearance(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if self.themes.dirty && !ctx.input(|i| i.pointer.any_down()) {
            self.flush_theme();
        }
        if self.themes.customs.is_none() {
            let (list, errors) = theme::list_custom();
            self.themes.customs = Some(list);
            self.themes.errors = errors;
        }
        let custom = self.custom_stem();
        if self.themes.name_for != self.s.theme {
            self.themes.name_for = self.s.theme.clone();
            self.themes.name_edit = self.theme.name.clone();
        }

        card(ui, |ui| {
            row(ui, tr("тема", "theme"), tr("встроенные темы не меняются. своя тема — файл в папке тем: им можно поделиться (кнопка «экспорт») или взять чужой («импорт»).", "built-in themes can't be edited. a custom theme — a file in the themes folder: share yours (click «export») or add someone else's (click «import»)."), |ui| {
                let mut pick: Option<(String, Theme)> = None;
                let r = egui::ComboBox::from_id_salt("theme_pick")
                    .selected_text(RichText::new(&self.theme.name).size(12.5))
                    .width(190.0)
                    .show_ui(ui, |ui| {
                        for (key, t) in theme::builtins() {
                            if ui.selectable_label(self.s.theme == key, &t.name).clicked() {
                                pick = Some((key.to_string(), t));
                            }
                        }
                        let customs = self.themes.customs.clone().unwrap_or_default();
                        if !customs.is_empty() {
                            ui.separator();
                        }
                        for (stem, t) in customs {
                            let key = format!("{FILE_PREFIX}{stem}");
                            if ui.selectable_label(self.s.theme == key, &t.name).on_hover_text(format!("{stem}.json")).clicked() {
                                pick = Some((key, t));
                            }
                        }
                    });
                if r.response.clicked() {
                    // папку могли поменять руками — перечитать к следующему кадру
                    self.themes.customs = None;
                }
                if let Some((key, t)) = pick {
                    self.select_theme(&ctx, &key, t);
                }
            });
            divider(ui);
            row(ui, tr("свои темы", "custom themes"), tr("«создать» — копия текущей темы: в ней можно менять цвета, скругление, шрифт и значки. раскладка (навигация сверху/снизу, вид карточек и кнопок, фон-градиент, размер шрифта) задаётся в файле темы — в папке тем лежит пример со всеми полями и пояснениями. «импорт» — добавить тему из файла .json.", "«create» — copies the active theme: change its colors, corner radius, font and icons. layout (top/bottom navigation, card and button style, background gradient, font size) is defined in the theme file — the themes folder has an annotated example with every field. «import» — add a theme from a .json file."), |ui| {
                if small_pill(ui, tr("папка тем", "themes folder")).clicked() {
                    let dir = theme::dir();
                    theme::ensure_example(&dir);
                    if let Err(e) = theme::guide::ensure(&dir) {
                        self.themes.msg = tr_format!("не записать инструкцию: {e}", "couldn't write the guide: {e}");
                    }
                    open_path(&dir);
                    self.themes.customs = None;
                }
                if small_pill(ui, tr("импорт…", "import…")).clicked() {
                    if let Some(p) = rfd::FileDialog::new().add_filter(tr("тема", "theme"), &["json"]).pick_file() {
                        match read_from(&p) {
                            Ok(t) => {
                                self.themes.msg = tr_format!("тема «{}» добавлена", "theme «{}» added", t.name);
                                self.add_custom_theme(&ctx, t);
                            }
                            Err(e) => self.themes.msg = e,
                        }
                    }
                }
                if small_pill(ui, tr("создать", "create")).clicked() {
                    let mut t = self.theme.clone();
                    t.name = if custom.is_some() {
                        tr_format!("{} копия", "{} copy", t.name)
                    } else {
                        tr_format!("моя {}", "my {}", t.name)
                    };
                    self.themes.msg.clear();
                    self.add_custom_theme(&ctx, t);
                }
                if let Some(stem) = custom.as_deref() {
                    let del = if self.themes.confirm_delete { tr("точно удалить?", "delete?") } else { tr("удалить", "delete") };
                    if small_pill(ui, del).clicked() {
                        if self.themes.confirm_delete {
                            self.delete_theme(&ctx, stem);
                        } else {
                            self.themes.confirm_delete = true;
                        }
                    }
                }
            });
        });

        for e in &self.themes.errors {
            ui.add_space(4.0);
            ui.add(egui::Label::new(RichText::new(e).size(11.5).color(pal().err)).wrap());
        }
        if !self.themes.errors.is_empty() {
            hint(ui, tr("исправьте файл и нажмите на список тем — он перечитается. как читать ошибку — в «КАК СДЕЛАТЬ ТЕМУ.html» в папке тем.", "fix the file and click the theme list — it will reload. for help reading errors — see «КАК СДЕЛАТЬ ТЕМУ.html» in the themes folder."));
        }

        // Живая песочница ui_kit: все состояния локальны и не попадают в Settings.
        ui.add_space(10.0);
        ui_kit::Disclosure::show(
            ui,
            egui::Id::unique("ui-kit-sandbox"),
            tr("показать песочницу компонентов", "show component sandbox"),
            &mut self.themes.sandbox_open,
            |ui| {
                ui_kit::SettingCard::show(ui, |ui| {
                    ui.horizontal(|ui| {
                        for size in [16.0, 24.0, 34.0] {
                            ui.allocate_ui_with_layout(
                                Vec2::new(64.0, 34.0),
                                Layout::bottom_up(Align::Center),
                                |ui| ui_kit::paint_app_logo(ui, size),
                            );
                        }
                    });
                    ui.horizontal(|ui| {
                        for label in ["16 px", "24 px", "34 px"] {
                            ui.allocate_ui_with_layout(
                                Vec2::new(64.0, 16.0),
                                Layout::top_down(Align::Center),
                                |ui| {
                                    ui.label(ui_kit::caption(label, ui_kit::CaptionTone::Faint));
                                },
                            );
                        }
                    });
                    ui_kit::SettingCard::divider(ui);
                    ui.label(ui_kit::text(
                        tr("заголовок раздела", "section heading"),
                        ui_kit::TextRole::SectionHeader,
                    ));
                    ui.label(ui_kit::text(
                        tr("основной текст · 13,5 px", "body text · 13,5 px"),
                        ui_kit::TextRole::Body,
                    ));
                    ui.label(ui_kit::caption(
                        tr("подпись и метаданные · 12 px", "caption and metadata · 12 px"),
                        ui_kit::CaptionTone::Muted,
                    ));
                });
                ui.add_space(ui_kit::Spacing::current().md);

                ui_kit::SettingCard::show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui_kit::Button::new(tr("главная", "primary"))
                            .icon(I_DOWNLOAD)
                            .variant(ui_kit::ButtonVariant::Primary)
                            .size(ui_kit::ButtonSize::Hero)
                            .show(ui);
                        ui_kit::Button::new(tr("обычная", "secondary"))
                            .icon(I_PASTE)
                            .variant(ui_kit::ButtonVariant::Secondary)
                            .show(ui);
                        ui_kit::Button::new(tr("тональная", "tonal"))
                            .variant(ui_kit::ButtonVariant::Tonal)
                            .show(ui);
                        ui_kit::Button::new(tr("незаметная", "ghost"))
                            .variant(ui_kit::ButtonVariant::Ghost)
                            .show(ui);
                        ui_kit::Button::new(tr("контурная", "outline"))
                            .variant(ui_kit::ButtonVariant::Outline)
                            .show(ui);
                        ui_kit::Button::new(tr("маленькая", "small"))
                            .size(ui_kit::ButtonSize::Small)
                            .show(ui);
                        ui_kit::Button::new(tr("недоступно", "disabled")).enabled(false).show(ui);
                        ui_kit::Button::new(tr("закрыть", "close"))
                            .icon(I_CLOSE)
                            .variant(ui_kit::ButtonVariant::IconSmall)
                            .tooltip(tr("закрыть", "close"))
                            .show(ui);
                    });
                    ui_kit::SettingCard::divider(ui);
                    let search_output = ui_kit::SearchBar::new(
                        egui::Id::unique("ui-kit-preview-search"),
                        &mut self.themes.preview_search,
                        tr("поиск по настройкам", "search settings"),
                    )
                    .icon(I_SEARCH)
                    .show(ui);
                    let _ = search_output.response.changed() || search_output.cleared;
                    ui.add_space(ui_kit::Spacing::current().xs);
                    let omnibox_output = ui_kit::SearchBar::omnibox(
                        egui::Id::unique("ui-kit-preview-omnibox"),
                        &mut self.themes.preview_omnibox,
                        tr("ссылка или название трека", "link or track name"),
                    )
                    .icon(I_LINK)
                    .show(ui);
                    let _ = omnibox_output.response.changed() || omnibox_output.cleared;
                    ui_kit::SettingCard::divider(ui);
                    let options = vec![
                        (0_u32, tr("макс", "max").to_string()),
                        (2160_u32, "4k".to_string()),
                        (1080_u32, "1080p".to_string()),
                    ];
                    ui_kit::SettingRow::new(tr("качество видео", "video quality")).show_segmented(
                        ui,
                        &mut self.themes.preview_segment,
                        &options,
                    );
                    let mut chips = [
                        (tr("видео", "video"), self.themes.preview_chips[0]),
                        (tr("музыка", "music"), self.themes.preview_chips[1]),
                        (tr("готовые", "done"), self.themes.preview_chips[2]),
                    ];
                    ui_kit::FilterChips::show(ui, &mut chips);
                    self.themes.preview_chips = [chips[0].1, chips[1].1, chips[2].1];
                });
                ui.add_space(ui_kit::Spacing::current().md);

                ui_kit::SettingCard::show(ui, |ui| {
                    ui_kit::SettingRow::new(tr("папка загрузок", "download folder"))
                        .caption("E:\\music")
                        .help(tr("путь к папке и действия выровнены по общей оси строки", "the folder path and actions line up on the same axis"))
                        .show(ui, |ui| {
                            ui_kit::Button::new(tr("открыть", "open"))
                                .size(ui_kit::ButtonSize::Small)
                                .show(ui);
                            ui_kit::Button::new(tr("выбрать", "choose"))
                                .size(ui_kit::ButtonSize::Small)
                                .show(ui);
                        });
                    ui_kit::SettingCard::divider(ui);
                    ui_kit::SettingRow::new(tr("автоматическая проверка", "auto-check"))
                        .caption(tr("спокойный M3 Switch без дополнительного акцента", "subtle m3 switch with no extra accent"))
                        .show_switch(ui, &mut self.themes.preview_switch);
                    ui_kit::SettingCard::divider(ui);
                    ui.horizontal_wrapped(|ui| {
                        ui_kit::StatusBadge::new(ui_kit::StatusKind::Ok, tr("готово", "done")).show(ui);
                        ui_kit::StatusBadge::new(ui_kit::StatusKind::Warn, tr("внимание", "caution")).show(ui);
                        ui_kit::StatusBadge::new(ui_kit::StatusKind::Error, tr("ошибка", "error")).show(ui);
                        ui_kit::StatusBadge::new(ui_kit::StatusKind::Neutral, tr("ожидание", "waiting")).show(ui);
                    });
                });
                ui.add_space(ui_kit::Spacing::current().xl);

                ui.label(ui_kit::text(
                    tr("навигация m3 pill", "m3 pill navigation"),
                    ui_kit::TextRole::SectionHeader,
                ));
                let labels = [tr("скачать", "download"), tr("подписки", "subs"), tr("настройки", "settings"), tr("журнал", "log")];
                let safe_width = ui_kit::nav_safe_width(ui, pal().lay.nav_width, &labels);
                ui.label(ui_kit::caption(
                    format!("safe zone: {safe_width:.0} px"),
                    ui_kit::CaptionTone::Faint,
                ));
                ui.horizontal_wrapped(|ui| {
                    ui_kit::NavPillItem::new(I_DOWNLOAD, tr("скачать", "download"), true).show(ui);
                    ui_kit::NavPillItem::new(I_SUBS, tr("подписки", "subs"), false).show(ui);
                    ui_kit::NavPillItem::new(I_SETTINGS, tr("настройки", "settings"), false).show(ui);
                });
                ui.add_space(ui_kit::Spacing::current().md);

                ui.label(ui_kit::text(
                    tr("перетаскиваемый список", "reorderable list"),
                    ui_kit::TextRole::SectionHeader,
                ));
                if self.themes.preview_reorder.is_empty() {
                    self.themes.preview_reorder = [tr("видео", "video"), tr("музыка", "music"), tr("подписки", "subscriptions"), tr("архив", "archive")]
                        .into_iter()
                        .map(String::from)
                        .collect();
                }
                ui_kit::SettingCard::show(ui, |ui| {
                    ui_kit::ReorderableList::new(
                        egui::Id::unique("ui-kit-preview-reorder"),
                        &mut self.themes.preview_reorder,
                    )
                    .show(ui, |ui, item| {
                        ui.label(ui_kit::text(item.as_str(), ui_kit::TextRole::Body));
                        Vec::new()
                    });
                });
            },
        );

        let Some(stem) = custom else {
            if !self.themes.msg.is_empty() {
                hint(ui, &self.themes.msg.clone());
            }
            return;
        };

        ui.add_space(6.0);
        let mut changed = false;
        card(ui, |ui| {
            row(ui, tr("название", "name"), "", |ui| {
                if small_pill(ui, tr("сохранить", "save")).clicked() {
                    self.rename_theme(&stem);
                }
                ui_kit::CompactInput::new(
                    egui::Id::unique("theme-name"),
                    &mut self.themes.name_edit,
                    tr("название", "name"),
                )
                .width(180.0)
                .show(ui);
            });
            divider(ui);
            row(
                ui,
                tr("скругление углов", "corner radius"),
                tr("0 — квадратные углы, 1 — как в тёмной теме, 3 — совсем круглые.", "0 — square corners, 1 — like the dark theme, 3 — fully rounded."),
                |ui| {
                    // справа налево: число, левее — ползунок
                    ui.label(
                        RichText::new(format!("{:.1}", self.theme.radius))
                            .size(12.5)
                            .color(pal().text),
                    );
                    if slider(ui, &mut self.theme.radius, 0.0..=3.0, 0.1) {
                        changed = true;
                    }
                },
            );
            divider(ui);
            row(ui, tr("шрифт", "font"), "", |ui| {
                let opts: Vec<(String, String)> = fonts()
                    .iter()
                    .map(|(k, l)| (k.to_string(), l.to_string()))
                    .collect();
                if segmented(ui, &mut self.theme.font, &opts) {
                    changed = true;
                }
            });
            divider(ui);
            row(
                ui,
                tr("значки", "icons"),
                tr("«тонкие» — значки windows (segoe mdl2), «символы» — обычные знаки ↓ ⚙ ☰ ✕.", "«thin» — windows icons (segoe mdl2), «symbols» — plain characters ↓ ⚙ ☰ ✕."),
                |ui| {
                    let opts: Vec<(String, String)> = icon_sets()
                        .iter()
                        .map(|(k, l)| (k.to_string(), l.to_string()))
                        .collect();
                    if segmented(ui, &mut self.theme.icons, &opts) {
                        changed = true;
                    }
                },
            );
            divider(ui);
            ui.add_space(8.0);
            ui.label(
                RichText::new(tr("цвета — щелчок по квадратику открывает пипетку", "colors — click a swatch to open the color picker"))
                    .size(12.0)
                    .color(pal().muted),
            );
            ui.add_space(6.0);
            egui::Grid::new("theme_colors")
                .num_columns(2)
                .spacing([18.0, 6.0])
                .show(ui, |ui| {
                    for (i, (label, c)) in self.theme.colors_mut().into_iter().enumerate() {
                        ui.horizontal(|ui| {
                            let r = egui::color_picker::color_edit_button_srgb(ui, &mut c.0)
                                .on_hover_text(c.to_hex());
                            if r.changed() {
                                changed = true;
                            }
                            ui.label(RichText::new(label).size(12.0).color(pal().text));
                        });
                        if i % 2 == 1 {
                            ui.end_row();
                        }
                    }
                });
            ui.add_space(6.0);
            divider(ui);
            row(ui, tr("файл темы", "theme file"), tr("одна тема — один файл .json: его можно отправить другу, а он добавит его кнопкой «импорт».", "one theme — one .json file: send it to a friend, who can add it with «import»."), |ui| {
                if small_pill(ui, tr("экспорт…", "export…")).clicked() {
                    self.flush_theme();
                    if let Some(p) = rfd::FileDialog::new()
                        .add_filter(tr("тема", "theme"), &["json"])
                        .set_file_name(format!("{}.json", slug(&self.theme.name)))
                        .save_file()
                    {
                        self.themes.msg = match write_to(&p, &self.theme) {
                            Ok(()) => tr_format!("сохранено: {}", "saved: {}", p.display()),
                            Err(e) => e,
                        };
                    }
                }
            });
        });
        if !self.themes.msg.is_empty() {
            hint(ui, &self.themes.msg.clone());
        }
        if changed {
            self.theme.sanitize();
            self.themes.dirty = true;
            apply_theme(&ctx, &self.s.theme, &self.theme);
        }
    }

    fn rename_theme(&mut self, stem: &str) {
        let name = self.themes.name_edit.trim().to_string();
        if name.is_empty() {
            return;
        }
        self.theme.name = name.clone();
        let dir = theme::dir();
        self.themes.mtime = None;
        let old = dir.join(format!("{stem}.json"));
        // Имя файла — по названию, если такое свободно.
        let new_stem = if slug(&name) == stem {
            stem.to_string()
        } else {
            free_stem_in(&dir, &name)
        };
        let new = dir.join(format!("{new_stem}.json"));
        match write_to(&new, &self.theme) {
            Ok(()) => {
                if new != old {
                    let _ = std::fs::remove_file(&old);
                }
                self.s.theme = format!("{FILE_PREFIX}{new_stem}");
                self.themes.name_for = self.s.theme.clone();
                self.themes.dirty = false;
                self.themes.customs = None;
                self.themes.msg.clear();
            }
            Err(e) => self.themes.msg = e,
        }
    }

    fn delete_theme(&mut self, ctx: &egui::Context, stem: &str) {
        self.themes.dirty = false;
        let path = theme::dir().join(format!("{stem}.json"));
        match std::fs::remove_file(&path) {
            Ok(()) => {
                self.themes.msg = tr_format!("тема «{}» удалена", "theme «{}» deleted", self.theme.name);
                self.themes.customs = None;
                self.select_theme(ctx, "", theme::dark());
            }
            Err(e) => self.themes.msg = tr_format!("не удалить {}: {e}", "couldn't delete {}: {e}", path.display()),
        }
    }
}

/// Горизонтальный ползунок: полоса, заполненная часть цветом акцента и кружок; тянуть или щёлкнуть.
fn slider(
    ui: &mut egui::Ui,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    step: f32,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(170.0, 22.0), Sense::click_and_drag());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let (lo, hi) = (*range.start(), *range.end());
    let track = rect.shrink2(Vec2::new(8.0, 0.0));
    let mut changed = false;
    if let Some(pos) = resp.interact_pointer_pos() {
        if resp.dragged() || resp.clicked() {
            let t = ((pos.x - track.left()) / track.width()).clamp(0.0, 1.0);
            let v = ((lo + t * (hi - lo)) / step).round() * step;
            if (v - *value).abs() > f32::EPSILON {
                *value = v.clamp(lo, hi);
                changed = true;
            }
        }
    }
    let t = ((*value - lo) / (hi - lo)).clamp(0.0, 1.0);
    let x = egui::lerp(track.left()..=track.right(), t);
    let y = rect.center().y;
    let p = ui.painter();
    let bar = egui::Rect::from_min_max(
        egui::pos2(track.left(), y - 2.0),
        egui::pos2(track.right(), y + 2.0),
    );
    p.rect_filled(bar, 2, pal().track);
    p.rect_filled(
        egui::Rect::from_min_max(bar.min, egui::pos2(x, bar.max.y)),
        2,
        pal().accent,
    );
    let hot = resp.hovered() || resp.dragged();
    p.circle_filled(egui::pos2(x, y), if hot { 8.0 } else { 7.0 }, pal().accent);
    p.circle_filled(egui::pos2(x, y), 3.0, pal().on_accent);
    changed
}
