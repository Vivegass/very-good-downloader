//! Экран настроек: пять разделов, общий поиск и переходы к найденным полям.

use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SettingsTab {
    General,
    Video,
    Music,
    Accounts,
    Appearance,
}

impl SettingsTab {
    const ALL: [Self; 5] = [
        Self::General,
        Self::Video,
        Self::Music,
        Self::Accounts,
        Self::Appearance,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::General => "общие",
            Self::Video => "видео",
            Self::Music => "музыка и источники",
            Self::Accounts => "аккаунты и доступ",
            Self::Appearance => "вид и обновления",
        }
    }

    fn from_group(group: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|tab| group.starts_with(tab.label()))
            .unwrap_or(Self::General)
    }
}

#[derive(Default)]
pub(crate) struct SettingsUi {
    active: Option<SettingsTab>,
    lists_open: bool,
    slsk_edit: bool,
    extension_jump_pending: bool,
    /// QR пары с телефоном: (json для QR, когда создан — ctx.time)
    lan_qr: Option<(String, f64)>,
}

impl SettingsUi {
    pub(crate) fn new(extension: bool) -> Self {
        Self {
            active: Some(if extension {
                SettingsTab::Appearance
            } else {
                SettingsTab::General
            }),
            extension_jump_pending: extension,
            ..Self::default()
        }
    }

    fn active(&self) -> SettingsTab {
        self.active.unwrap_or(SettingsTab::General)
    }
}

fn set_group(tab: SettingsTab, section: &str) {
    SET_GROUP.with(|g| *g.borrow_mut() = format!("{} / {section}", tab.label()));
}

fn section(ui: &mut egui::Ui, tab: SettingsTab, title: &str) {
    set_group(tab, title);
    ui.add_space(ui_kit::Spacing::current().md);
    ui.label(ui_kit::text(title, ui_kit::TextRole::SectionHeader));
    ui.add_space(ui_kit::Spacing::current().xs);
}

/// Секция с действием справа в той же строке: заголовок и кнопка — на одной
/// горизонтальной линии фиксированной высоты `dens(26)` (24..28 px по контракту).
/// Никакого `with_layout` на всю оставшуюся высоту: egui отдал бы ребёнку
/// весь остаток вертикали, и карточка под шапкой уезжала бы за нижний край.
/// Группа поиска задаётся тем же `set_group`, что и у `section`.
fn section_action(
    ui: &mut egui::Ui,
    tab: SettingsTab,
    title: &str,
    action: impl FnOnce(&mut egui::Ui),
) {
    set_group(tab, title);
    ui.add_space(ui_kit::Spacing::current().md);
    ui.allocate_ui_with_layout(
        Vec2::new(ui.available_width(), dens(26.0)),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.label(ui_kit::text(title, ui_kit::TextRole::SectionHeader));
            ui.with_layout(Layout::right_to_left(Align::Center), action);
        },
    );
    ui.add_space(ui_kit::Spacing::current().xs);
}

fn paint_jump(ui: &mut egui::Ui, group: &str, label: &str, rect: egui::Rect) {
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
        let rect = rect.expand2(Vec2::new(6.0, 1.0));
        if first {
            ui.scroll_to_rect(rect, Some(Align::Center));
        }
        let alpha = (left.min(1.0) * 0.55) as f32;
        ui.painter().rect_stroke(
            rect,
            rad(8),
            Stroke::new(1.5, pal().text.gamma_multiply(alpha.max(0.15))),
            StrokeKind::Outside,
        );
        ui.ctx().request_repaint();
    }
}

pub(crate) fn indexed_row<'a>(
    ui: &mut egui::Ui,
    label: &'a str,
    tip: &'a str,
    badge: Option<ui_kit::StatusBadge<'a>>,
    add: impl FnOnce(&mut egui::Ui),
) {
    indexed_row_inner(ui, label, tip, None, badge, add);
}

fn indexed_caption_row<'a>(
    ui: &mut egui::Ui,
    label: &'a str,
    tip: &'a str,
    caption: &'a str,
    add: impl FnOnce(&mut egui::Ui),
) {
    indexed_row_inner(ui, label, tip, Some(caption), None, add);
}

fn indexed_row_inner<'a>(
    ui: &mut egui::Ui,
    label: &'a str,
    tip: &'a str,
    caption: Option<&'a str>,
    badge: Option<ui_kit::StatusBadge<'a>>,
    add: impl FnOnce(&mut egui::Ui),
) {
    let group = SET_GROUP.with(|g| g.borrow().clone());
    SET_INDEX.with(|index| {
        if let Some(rows) = index.borrow_mut().as_mut() {
            rows.push((group.clone(), label.to_string(), tip.to_string()));
        }
    });
    let mut row = ui_kit::SettingRow::new(label);
    if let Some(caption) = caption {
        row = row.caption(caption);
    }
    if !tip.is_empty() {
        row = row.help(tip);
    }
    if let Some(badge) = badge {
        row = row.badge(badge);
    }
    let response = row.show(ui, add);
    paint_jump(ui, &group, label, response.response.rect);
}

fn small_button(label: &str) -> ui_kit::Button<'_> {
    ui_kit::Button::new(label).size(ui_kit::ButtonSize::Small)
}

fn account_badge(logged: bool, waiting: bool, extension: bool) -> ui_kit::StatusBadge<'static> {
    if logged {
        ui_kit::StatusBadge::new(ui_kit::StatusKind::Ok, "вход выполнен")
    } else if waiting {
        ui_kit::StatusBadge::new(ui_kit::StatusKind::Warn, "жду браузер…")
    } else if !extension {
        ui_kit::StatusBadge::new(ui_kit::StatusKind::Warn, "нужно расширение")
    } else {
        ui_kit::StatusBadge::new(ui_kit::StatusKind::Neutral, "нет входа")
    }
}

impl App {
    pub(crate) fn open_account_source(&mut self, source: &str) {
        let label = match source {
            "vk" => "vk",
            "yandex" => "яндекс музыка",
            "ytmusic" => "youtube и youtube music",
            "soundcloud" => "soundcloud",
            "bandcamp" => "bandcamp",
            "zvuk" => "звук (токен)",
            "netease" => "netease (music_u)",
            // быстрый переход из шпаргалки (music_guide::GoAccounts)
            "khinsider" => "khinsider (cloudflare)",
            "trackers" => "torznab url",
            _ => "soulseek",
        };
        self.settings_ui.active = Some(SettingsTab::Accounts);
        let now = self.ctx.input(|i| i.time);
        SET_JUMP.with(|jump| {
            *jump.borrow_mut() = Some((
                "аккаунты и доступ / вход в сервисы".into(),
                label.into(),
                now,
                false,
            ));
        });
    }

    pub(crate) fn ui_settings(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let before = self.s.clone();
        if std::mem::take(&mut self.settings_ui.extension_jump_pending) {
            self.set_search.clear();
            self.settings_ui.active = Some(SettingsTab::Appearance);
            let now = ctx.input(|i| i.time);
            SET_JUMP.with(|jump| {
                *jump.borrow_mut() = Some((
                    "вид и обновления / интеграции".into(),
                    "расширение браузера".into(),
                    now,
                    false,
                ));
            });
        }
        let query = self.set_search.trim().to_lowercase();
        let found = if query.is_empty() {
            Vec::new()
        } else {
            SET_INDEX.with(|index| *index.borrow_mut() = Some(Vec::new()));
            SET_FORCE_OPEN.with(|force| force.set(true));
            egui::Area::new(egui::Id::unique("settings-index"))
                .fixed_pos(egui::pos2(-30000.0, -30000.0))
                .interactable(false)
                .show(&ctx, |ui| {
                    ui.set_invisible();
                    ui.set_width(700.0);
                    self.settings_body(ui, &ctx, None);
                });
            SET_FORCE_OPEN.with(|force| force.set(false));
            let all = SET_INDEX
                .with(|index| index.borrow_mut().take())
                .unwrap_or_default();
            let words: Vec<&str> = query.split_whitespace().collect();
            let mut seen = std::collections::HashSet::new();
            all.into_iter()
                .filter(|(group, label, tip)| {
                    let hay = format!("{group} {label} {tip}")
                        .to_lowercase()
                        .replace('ё', "е");
                    words
                        .iter()
                        .all(|word| hay.contains(&word.replace('ё', "е")))
                })
                .filter(|(group, label, _)| seen.insert((group.clone(), label.clone())))
                .collect::<Vec<_>>()
        };

        egui::ScrollArea::vertical()
            .id_salt("settings")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                centered(ui, |ui| {
                    ui.add_space(ui_kit::Spacing::current().xl);
                    ui_kit::PageHeader::new("настройки").show(ui, |_| {});
                    ui.add_space(ui_kit::Spacing::current().lg);
                    ui_kit::SearchBar::new(
                        egui::Id::unique("settings-search"),
                        &mut self.set_search,
                        "поиск по настройкам…",
                    )
                    .show(ui);
                    if query.is_empty() {
                        ui.add_space(ui_kit::Spacing::current().sm);
                        let active = self.settings_ui.active();
                        let mut chips = [
                            (SettingsTab::General.label(), active == SettingsTab::General),
                            (SettingsTab::Video.label(), active == SettingsTab::Video),
                            (SettingsTab::Music.label(), active == SettingsTab::Music),
                            (SettingsTab::Accounts.label(), active == SettingsTab::Accounts),
                            (
                                SettingsTab::Appearance.label(),
                                active == SettingsTab::Appearance,
                            ),
                        ];
                        if let Some(index) = ui_kit::FilterChips::show(ui, &mut chips) {
                            self.settings_ui.active = Some(SettingsTab::ALL[index]);
                        }
                        self.settings_body(ui, &ctx, Some(self.settings_ui.active()));
                    } else {
                        ui.add_space(ui_kit::Spacing::current().sm);
                        if found.is_empty() {
                            hint(ui, "ничего не нашлось — попробуйте другое слово");
                        } else {
                            let mut go = None;
                            ui_kit::SettingCard::show(ui, |ui| {
                                let mut last_group = String::new();
                                for (group, label, tip) in &found {
                                    if *group != last_group {
                                        if !last_group.is_empty() {
                                            ui_kit::SettingCard::divider(ui);
                                        }
                                        ui.label(ui_kit::text(
                                            group,
                                            ui_kit::TextRole::SectionHeader,
                                        ));
                                        last_group = group.clone();
                                    }
                                    let response = ui
                                        .scope(|ui| {
                                            ui.set_width(ui.available_width());
                                            ui.add_space(6.0);
                                            ui.label(ui_kit::text(label, ui_kit::TextRole::Body));
                                            if !tip.is_empty() {
                                                let short: String = tip.chars().take(160).collect();
                                                ui.add(
                                                    egui::Label::new(ui_kit::caption(
                                                        short,
                                                        ui_kit::CaptionTone::Muted,
                                                    ))
                                                    .wrap(),
                                                );
                                            }
                                            ui.add_space(6.0);
                                        })
                                        .response;
                                    let response = ui
                                        .interact(
                                            response.rect,
                                            egui::Id::unique(("set-hit", group, label)),
                                            Sense::click(),
                                        )
                                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                                    if response.hovered() {
                                        ui.painter().rect_filled(
                                            response.rect,
                                            rad(6),
                                            pal().text.gamma_multiply(0.05),
                                        );
                                    }
                                    if response.clicked() {
                                        go = Some((group.clone(), label.clone()));
                                    }
                                }
                            });
                            if let Some((group, label)) = go {
                                self.set_search.clear();
                                self.settings_ui.active = Some(SettingsTab::from_group(&group));
                                if group.contains("витрины") {
                                    self.settings_ui.lists_open = true;
                                }
                                let now = ctx.input(|i| i.time);
                                SET_JUMP.with(|jump| {
                                    *jump.borrow_mut() = Some((group, label, now, false));
                                });
                            }
                        }
                    }
                    if !self.status.is_empty() && self.side_task {
                        hint(ui, &self.status);
                    }
                    ui.add_space(14.0);
                    ui.label(
                        RichText::new(format!(
                            "{APP_NAME} {APP_VERSION} · yt-dlp + ffmpeg · настройки сохраняются сразу"
                        ))
                        .size(10.5)
                        .color(pal().faint),
                    );
                });
            });
        if !same(&before, &self.s) {
            self.save_settings();
        }
    }

    fn settings_body(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, only: Option<SettingsTab>) {
        for tab in SettingsTab::ALL {
            if only.is_some_and(|selected| selected != tab) {
                continue;
            }
            match tab {
                SettingsTab::General => self.ui_settings_general(ui, ctx),
                SettingsTab::Video => self.ui_settings_video(ui),
                SettingsTab::Music => self.ui_settings_music(ui),
                SettingsTab::Accounts => self.ui_settings_accounts(ui),
                SettingsTab::Appearance => self.ui_settings_appearance(ui, ctx),
            }
        }
        SET_GROUP.with(|group| group.borrow_mut().clear());
    }

    fn ui_settings_general(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        section(ui, SettingsTab::General, "сохранение");
        ui_kit::SettingCard::show(ui, |ui| {
            let out_dir = self.s.out_dir.clone();
            indexed_caption_row(
                ui,
                "папка загрузок",
                "куда сохраняются новые загрузки",
                &out_dir,
                |ui| {
                    if small_button("открыть").show(ui).clicked() {
                        let _ = std::fs::create_dir_all(&self.s.out_dir);
                        open_path(Path::new(&self.s.out_dir));
                    }
                    if small_button("выбрать").show(ui).clicked() {
                        self.pick_out_dir();
                    }
                },
            );
            ui_kit::SettingCard::divider(ui);
            indexed_row(
                ui,
                "раскладывать по папкам категория / канал",
                "категория выбирается по ключевым словам, тегам, каналу и плейлисту",
                None,
                |ui| {
                    ui_kit::Switch::show(ui, &mut self.s.sort);
                },
            );
            ui_kit::SettingCard::divider(ui);
            indexed_row(
                ui,
                "категории и уже скачанное",
                "настройте категории или разложите уже скачанные файлы после предпросмотра плана",
                None,
                |ui| {
                    if small_button("разложить…")
                        .enabled(!self.side_task)
                        .show(ui)
                        .clicked()
                    {
                        self.sort_existing(ctx);
                    }
                    if small_button("категории…").show(ui).clicked() {
                        self.open_topics();
                    }
                },
            );
            ui_kit::SettingCard::divider(ui);
            indexed_row(
                ui,
                "плейлисты и каналы целиком",
                "выключено — из ссылки с плейлистом берётся только само видео",
                None,
                |ui| {
                    ui_kit::Switch::show(ui, &mut self.s.playlist);
                },
            );
            ui_kit::SettingCard::divider(ui);
            indexed_row(
                ui,
                "файл «откуда скачано»",
                "рядом появляется «_откуда скачано.txt» с именем файла, сайтом и исходной ссылкой",
                None,
                |ui| {
                    ui_kit::Switch::show(ui, &mut self.s.source_log);
                },
            );
        });

        section(ui, SettingsTab::General, "пресеты");
        ui_kit::SettingCard::show(ui, |ui| {
            let mut remove = None;
            let mut update = None;
            for (index, preset) in self.s.presets.iter().enumerate() {
                if index > 0 {
                    ui_kit::SettingCard::divider(ui);
                }
                let label = preset.name.to_lowercase();
                let summary = preset_summary(&preset.values);
                indexed_row(ui, &label, &summary, None, |ui| {
                    if small_button("удалить").show(ui).clicked() {
                        remove = Some(index);
                    }
                    if small_button("взять текущие").show(ui).clicked() {
                        update = Some(index);
                    }
                });
            }
            if let Some(index) = update {
                self.s.presets[index].values = self.s.preset_values();
            }
            if let Some(index) = remove {
                self.s.presets.remove(index);
            }
            if !self.s.presets.is_empty() {
                ui_kit::SettingCard::divider(ui);
            }
            indexed_row(
                ui,
                "сохранить текущие как пресет",
                "пресет можно выбрать в параметрах на главной или у отдельной ссылки в очереди",
                None,
                |ui| {
                    let name = self.preset_new.trim().to_string();
                    if small_button("сохранить")
                        .enabled(!name.is_empty())
                        .show(ui)
                        .clicked()
                        && !name.is_empty()
                    {
                        let values = self.s.preset_values();
                        match self
                            .s
                            .presets
                            .iter_mut()
                            .find(|preset| preset.name.eq_ignore_ascii_case(&name))
                        {
                            Some(preset) => preset.values = values,
                            None => self.s.presets.push(vgd::settings::Preset { name, values }),
                        }
                        self.preset_new.clear();
                    }
                    ui_kit::CompactInput::new(
                        egui::Id::unique("preset-new-name"),
                        &mut self.preset_new,
                        "название",
                    )
                    .width(150.0)
                    .show(ui);
                },
            );
        });

        section(ui, SettingsTab::General, "окно и система");
        ui_kit::SettingCard::show(ui, |ui| {
            indexed_row(
                ui,
                "предлагать скачать скопированную ссылку",
                "на главной появится предложение скачать новую ссылку из буфера обмена",
                None,
                |ui| {
                    ui_kit::Switch::show(ui, &mut self.s.clipboard_watch);
                },
            );
            ui_kit::SettingCard::divider(ui);
            indexed_row(
                ui,
                "уведомление, когда скачалось",
                "уведомление windows; щелчок открывает папку с файлом",
                None,
                |ui| {
                    ui_kit::Switch::show(ui, &mut self.s.notify_done);
                },
            );
            ui_kit::SettingCard::divider(ui);
            indexed_row(
                ui,
                "закрывать в трей",
                "крестик прячет окно к часам, а загрузки и приём ссылок продолжаются",
                None,
                |ui| {
                    ui_kit::Switch::show(ui, &mut self.s.tray);
                },
            );
            ui_kit::SettingCard::divider(ui);
            indexed_row(
                ui,
                "запускать при входе в windows",
                "программа стартует в трее без открытия окна",
                None,
                |ui| {
                    if ui_kit::Switch::show(ui, &mut self.autostart) {
                        if let Ok(exe) = std::env::current_exe() {
                            vgd::appinfo::set_autostart(self.autostart, &exe);
                        }
                    }
                },
            );
        });
    }

    fn ui_settings_video(&mut self, ui: &mut egui::Ui) {
        let force = SET_FORCE_OPEN.with(|force| force.get());
        section(ui, SettingsTab::Video, "качество и монтаж");
        ui_kit::SettingCard::show(ui, |ui| {
            indexed_row(
                ui,
                "качество",
                "по меньшей стороне кадра; если нужного разрешения нет, берётся ближайшее ниже",
                None,
                |ui| {
                    let options: Vec<(u32, String)> = vgd::settings::HEIGHTS
                        .iter()
                        .map(|height| (*height, height_short(*height).to_string()))
                        .collect();
                    ui_kit::SegmentedControl::show(ui, &mut self.s.max_height, &options);
                },
            );
            ui_kit::SettingCard::divider(ui);
            indexed_row(
                ui,
                "макс. fps",
                "если нужной частоты нет, видео пересчитывается в h.264 mp4",
                None,
                |ui| {
                    let options: Vec<(u32, String)> = vgd::settings::FPS_LIMITS
                        .iter()
                        .map(|fps| {
                            (
                                *fps,
                                if *fps == 0 {
                                    "нет".into()
                                } else {
                                    fps.to_string()
                                },
                            )
                        })
                        .collect();
                    ui_kit::SegmentedControl::show(ui, &mut self.s.max_fps, &options);
                },
            );
            ui_kit::SettingCard::divider(ui);
            indexed_row(
                ui,
                "копия для монтажа",
                "рядом с оригиналом создаётся h.264 mp4 или prores mov; hdr переводится в sdr",
                None,
                |ui| {
                    let options = vec![
                        ("none".to_string(), "нет".into()),
                        ("h264".to_string(), "h.264".into()),
                        ("prores".to_string(), "prores".into()),
                    ];
                    ui_kit::SegmentedControl::show(ui, &mut self.s.edit, &options);
                },
            );
            if self.s.edit != "none" || force {
                ui_kit::SettingCard::divider(ui);
                indexed_row(
                    ui,
                    "вместо оригинала",
                    "сохранить только выбранную монтажную версию без исходного mkv",
                    None,
                    |ui| {
                        ui_kit::Switch::show(ui, &mut self.s.edit_replace);
                    },
                );
            }
            ui_kit::SettingCard::divider(ui);
            indexed_row(
                ui,
                "обложка .jpg",
                "сохранить картинку-обложку рядом с видео",
                None,
                |ui| {
                    ui_kit::Switch::show(ui, &mut self.s.thumbnail);
                },
            );
            ui_kit::SettingCard::divider(ui);
            indexed_row(
                ui,
                "субтитры",
                "языки через запятую; автосубтитры берутся только на языке оригинала",
                None,
                |ui| {
                    if self.s.subs || force {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.s.sub_langs)
                                .desired_width(70.0)
                                .align(Align2::CENTER_CENTER),
                        );
                    }
                    ui_kit::Switch::show(ui, &mut self.s.subs);
                },
            );
            if self.s.subs || force {
                ui_kit::SettingCard::divider(ui);
                indexed_row(
                    ui,
                    "автосубтитры (язык оригинала)",
                    "сохранять автоматические субтитры языка оригинала",
                    None,
                    |ui| {
                        ui_kit::Switch::show(ui, &mut self.s.auto_subs);
                    },
                );
            }
            ui_kit::SettingCard::divider(ui);
            indexed_row(
                ui,
                "вырезать рекламу (sponsorblock)",
                "вырезать спонсорские вставки и саморекламу по базе sponsorblock для youtube",
                None,
                |ui| {
                    ui_kit::Switch::show(ui, &mut self.s.sponsorblock);
                },
            );
            ui_kit::SettingCard::divider(ui);
            indexed_row(
                ui,
                "разбить по главам",
                "сохранить каждую главу отдельным файлом в папке рядом с видео",
                None,
                |ui| {
                    ui_kit::Switch::show(ui, &mut self.s.split_chapters);
                },
            );
        });
    }

    fn ui_settings_music(&mut self, ui: &mut egui::Ui) {
        let force = SET_FORCE_OPEN.with(|force| force.get());
        section(ui, SettingsTab::Music, "формат и файлы");
        ui_kit::SettingCard::show(ui, |ui| {
            indexed_row(
                ui,
                "формат",
                "«как есть» — лучший звук без перекодирования; mp3 320 и m4a — для совместимости",
                None,
                |ui| {
                    let options = vec![
                        ("best".to_string(), "как есть".into()),
                        ("mp3".to_string(), "mp3 320".into()),
                        ("m4a".to_string(), "m4a".into()),
                        ("flac".to_string(), "flac".into()),
                    ];
                    ui_kit::SegmentedControl::show(ui, &mut self.s.music_format, &options);
                },
            );
            ui_kit::SettingCard::divider(ui);
            indexed_row(
                ui,
                "номер трека в имени файла",
                "«01 - исполнитель - название» сохраняет порядок плейлиста в любой папке",
                None,
                |ui| {
                    ui_kit::Switch::show(ui, &mut self.s.music_numbers);
                },
            );
            ui_kit::SettingCard::divider(ui);
            indexed_row(
                ui,
                "тексты песен",
                "сохранить текст внутри файла и .lrc рядом с ним",
                None,
                |ui| {
                    ui_kit::Switch::show(ui, &mut self.s.lyrics);
                },
            );
            ui_kit::SettingCard::divider(ui);
            indexed_row(
                ui,
                "сверять замену по звуку",
                "сравнить найденный трек с 30-секундным отрывком оригинала deezer",
                None,
                |ui| {
                    ui_kit::Switch::show(ui, &mut self.s.music_verify);
                },
            );
            ui_kit::SettingCard::divider(ui);
            indexed_row(
                ui,
                "отсеивать фейковый flac",
                "проверяет спектр высоких частот и пропускает пережатые из mp3 файлы, продолжая поиск настоящего lossless",
                None,
                |ui| {
                    ui_kit::Switch::show(ui, &mut self.s.music_anti_fake_flac);
                },
            );
            ui_kit::SettingCard::divider(ui);
            indexed_row(
                ui,
                "искать замену недоступным трекам",
                "искать трек на других поддерживаемых сервисах, если оригинал недоступен",
                None,
                |ui| {
                    let mut enabled = !self.s.music_no_replace;
                    if ui_kit::Switch::show(ui, &mut enabled) {
                        self.s.music_no_replace = !enabled;
                    }
                },
            );
            if !self.s.music_no_replace || force {
                ui_kit::SettingCard::divider(ui);
                indexed_row(
                    ui,
                    "замены — в отдельную папку",
                    "класть найденные на других сервисах треки в «_из других мест»",
                    None,
                    |ui| {
                        ui_kit::Switch::show(ui, &mut self.s.music_replace_dir);
                    },
                );
            }
        });
        self.ui_source_priority(ui);
    }

    fn ui_source_priority(&mut self, ui: &mut egui::Ui) {
        section(ui, SettingsTab::Music, "приоритет источников звука");
        let mut go_account = None;
        ui_kit::SettingCard::show(ui, |ui| {
            indexed_caption_row(
                ui,
                "свой список приоритетов",
                "строго следовать составу и порядку списка; без автоматического подъёма аккаунтов и p2p",
                "ищет звук строго по вашему порядку, перебивая даже родной сервис",
                |ui| {
                    let mut custom = self.s.custom_source_priority;
                    if ui_kit::Switch::show(ui, &mut custom) && custom {
                        self.s.music_order = vgd::accounts::user_order(&self.s)
                            .iter()
                            .map(|key| key.to_string())
                            .collect();
                    }
                    self.s.custom_source_priority = custom;
                },
            );
            let custom = self.s.custom_source_priority;
            let included = vgd::accounts::custom_order(&self.s);
            let mut order: Vec<String> = vgd::accounts::user_order(&self.s)
                .into_iter()
                .map(str::to_string)
                .collect();
            if custom {
                order.sort_by_key(|key| !included.contains(&key.as_str()));
            }
            let draggable: Vec<bool> = order
                .iter()
                .map(|key| !custom || included.contains(&key.as_str()))
                .collect();
            let original = order.clone();
            let mut include_change = None;
            let t = ui.ctx().animate_bool_with_time_and_easing(
                ui.make_persistent_id("src_prio_anim"),
                self.s.custom_source_priority,
                0.24,
                egui::emath::easing::cubic_out,
            );
            if t > 0.001 {
                ui_kit::SettingCard::divider_with_opacity(ui, t);
                let full_h = ui_kit::reorderable_list_height(order.len());
                let fully_open = t >= 0.999;
                let anim_h = if fully_open {
                    full_h
                } else {
                    (full_h * t).round()
                };
                let (clip_rect, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), anim_h), Sense::hover());
                let list_rect =
                    egui::Rect::from_min_size(clip_rect.min, Vec2::new(clip_rect.width(), full_h));
                let mut list_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(list_rect)
                        .layout(Layout::top_down(Align::LEFT)),
                );
                if !fully_open {
                    list_ui.set_clip_rect(clip_rect);
                }
                list_ui.set_opacity(t);
                ui_kit::ReorderableList::new(egui::Id::unique("music-source-order"), &mut order)
                    .drag_enabled(draggable)
                    .show(&mut list_ui, |ui, key| {
                        let excluded = custom && !included.contains(&key.as_str());
                        let name = vgd::accounts::SOURCES
                            .iter()
                            .find(|(source, _)| source == key)
                            .map(|(_, name)| name.to_lowercase())
                            .unwrap_or_else(|| key.to_lowercase());
                        let p = pal();
                        let source_color = if excluded { p.faint } else { p.text };
                        ui.label(ui_kit::text(name, ui_kit::TextRole::Body).color(source_color));
                        let mut exclusions = Vec::new();
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = ui_kit::Spacing::current().sm;
                            if custom {
                                let mut enabled = included.contains(&key.as_str());
                                let switch = ui.scope(|ui| {
                                    if ui_kit::Switch::show(ui, &mut enabled) {
                                        include_change = Some((key.clone(), enabled));
                                    }
                                });
                                exclusions.push(switch.response.rect);
                            }
                            let logged = match key.as_str() {
                                "vk" => vgd::vk_web::logged_in(),
                                "yandex" => vgd::yandex_acc::logged_in(),
                                "ytmusic" => vgd::accounts::logged_in("youtube"),
                                "soundcloud" => vgd::accounts::logged_in("soundcloud"),
                                "soulseek" => {
                                    !self.s.slsk_username.is_empty()
                                        && !self.s.slsk_password.is_empty()
                                }
                                "trackers" => vgd::accounts::p2p_available(),
                                // Звук активен только со своим токеном; NetEase работает без входа.
                                "zvuk" => !self.s.zvuk_token.trim().is_empty(),
                                "netease" => true,
                                // Bandcamp готов и без входа ($0 релизы — FLAC);
                                // купленные подключаются галочкой bc_acc в аккаунтах.
                                "bandcamp" => true,
                                _ => true,
                            };
                            let requires_login = matches!(
                                key.as_str(),
                                "vk" | "yandex" | "ytmusic" | "soundcloud" | "soulseek"
                            );
                            let lossless_only =
                                matches!(key.as_str(), "hires" | "ia" | "netease" | "bandcamp")
                                    && !vgd::accounts::lossless(&self.s);
                            let inactive_token = key == "zvuk" && !logged;
                            let badge = if excluded {
                                ui_kit::StatusBadge::new(ui_kit::StatusKind::Neutral, "отключён")
                            } else if requires_login && !logged {
                                ui_kit::StatusBadge::new(ui_kit::StatusKind::Neutral, "нет входа")
                                    .clickable()
                            } else if logged && requires_login {
                                ui_kit::StatusBadge::new(ui_kit::StatusKind::Ok, "вход выполнен")
                            } else if lossless_only {
                                ui_kit::StatusBadge::new(
                                    ui_kit::StatusKind::Neutral,
                                    "только lossless",
                                )
                            } else if inactive_token {
                                ui_kit::StatusBadge::new(ui_kit::StatusKind::Neutral, "нужен токен")
                                    .clickable()
                            } else {
                                ui_kit::StatusBadge::new(ui_kit::StatusKind::Ok, "готов")
                            };
                            let badge_response = badge.show(ui);
                            if !excluded && (requires_login && !logged || inactive_token) {
                                exclusions.push(badge_response.rect);
                                if badge_response.clicked() {
                                    go_account = Some(key.clone());
                                }
                            }
                        });
                        exclusions
                    });
            }
            if t > 0.0 && t < 1.0 {
                ui.ctx().request_repaint();
            }
            if let Some((key, enabled)) = &include_change {
                if *enabled && !self.s.music_order.iter().any(|item| item == key) {
                    self.s.music_order.push(key.clone());
                } else if !*enabled {
                    self.s.music_order.retain(|item| item != key);
                }
            }
            if custom {
                if order != original || include_change.is_some() {
                    self.s.music_order = order
                        .into_iter()
                        .filter(|key| {
                            if let Some((changed, enabled)) = &include_change {
                                if changed == key {
                                    return *enabled;
                                }
                            }
                            included.contains(&key.as_str())
                        })
                        .collect();
                }
            } else if order != original {
                self.s.music_order = order;
            }
        });
        if let Some(source) = go_account {
            self.open_account_source(&source);
        }
    }

    fn ui_settings_accounts(&mut self, ui: &mut egui::Ui) {
        let now = ui.input(|i| i.time);
        let waiting = match self.acc_wait {
            Some((key, at)) if !vgd::accounts::logged_in(key) && now - at < 180.0 => {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_secs(1));
                Some(key)
            }
            Some(_) => {
                self.acc_wait = None;
                None
            }
            None => None,
        };
        let extension = ipc::extension_version().is_some() || !self.s.ext_version.is_empty();
        // Шапка «вход в сервисы» и кнопка шпаргалки — одной строкой высотой 26 px:
        // раньше `with_layout` растягивался на всю оставшуюся высоту вкладки.
        section_action(
            ui,
            SettingsTab::Accounts,
            "вход в сервисы",
            |ui| {
                if music_guide::accounts_button(ui) {
                    music_guide::request_open();
                }
            },
        );
        ui_kit::SettingCard::show(ui, |ui| {
            let logged = vgd::vk_web::logged_in();
            indexed_row(
                ui,
                "vk",
                "звук и поиск замены от вашего аккаунта; пароль вводится только на странице vk",
                Some(ui_kit::StatusBadge::new(
                    if logged {
                        ui_kit::StatusKind::Ok
                    } else {
                        ui_kit::StatusKind::Neutral
                    },
                    if logged {
                        "вход выполнен"
                    } else {
                        "нет входа"
                    },
                )),
                |ui| {
                    ui_kit::Switch::show(ui, &mut self.s.vk_search);
                    if small_button(if logged {
                        "войти заново"
                    } else {
                        "войти в vk"
                    })
                    .min_width(dens(156.0))
                    .show(ui)
                    .clicked()
                    {
                        if let Err(error) = vgd::vk_web::open_login() {
                            self.status = format!("vk: {error}");
                        }
                    }
                },
            );
            ui_kit::SettingCard::divider(ui);
            let logged = vgd::yandex_acc::logged_in();
            indexed_row(
                ui,
                "яндекс музыка",
                "вход кодом на странице яндекса; с подпиской плюс доступны прямые треки и поиск замены",
                Some(ui_kit::StatusBadge::new(
                    if logged {
                        ui_kit::StatusKind::Ok
                    } else {
                        ui_kit::StatusKind::Neutral
                    },
                    if logged {
                        "вход выполнен"
                    } else {
                        "нет входа"
                    },
                )),
                |ui| {
                    ui_kit::Switch::show(ui, &mut self.s.yandex_acc);
                    if logged {
                        if small_button("выйти")
                            .min_width(dens(156.0))
                            .show(ui)
                            .clicked()
                        {
                            vgd::yandex_acc::logout();
                        }
                    } else {
                        if small_button("по коду")
                            .enabled(!self.side_task)
                            .show(ui)
                            .clicked()
                            && !self.side_task
                        {
                            // Начать вход «по коду»: запрос — в фоне (нить), результат — через событие.
                            self.side_task = true;
                            self.status = "яндекс музыка: получаю код…".into();
                            let (tx, ctx) = (self.tx.clone(), ui.ctx().clone());
                            std::thread::spawn(move || {
                                let _ = tx.send(Event::YaDeviceAuth(Some(
                                    vgd::yandex_acc::start_device_auth().map(|d| YaPrompt {
                                        user_code: d.user_code,
                                        device_code: d.device_code,
                                        url: d.verification_url,
                                        interval: d.interval_sec,
                                        expires: d.expires_in_sec,
                                    }),
                                )));
                                ctx.request_repaint();
                            });
                        }
                        if small_button("войти в яндекс")
                            .min_width(dens(156.0))
                            .enabled(!self.side_task)
                            .show(ui)
                            .clicked()
                            && !self.side_task
                        {
                            self.side_task = true;
                            let (tx, ctx) = (self.tx.clone(), ui.ctx().clone());
                            std::thread::spawn(move || {
                                let stx = tx.clone();
                                let sctx = ctx.clone();
                                let result = vgd::yandex_acc::login(&|code, url| {
                                    let _ = stx.send(Event::YandexCode(Some((
                                        code.to_string(),
                                        url.to_string(),
                                    ))));
                                    let _ = stx.send(Event::Log(format!(
                                        "Вход в Яндекс Музыку: код {code} — {url}"
                                    )));
                                    vgd::appinfo::open_url(url);
                                    sctx.request_repaint();
                                });
                                let _ = tx.send(Event::YandexCode(None));
                                let _ = tx.send(Event::Status(match result {
                                    Ok(()) => "яндекс музыка: вход выполнен".into(),
                                    Err(error) => format!("яндекс музыка: {error}"),
                                }));
                                ctx.request_repaint();
                            });
                        }
                    }
                },
            );
            if let Some((code, url)) = self.ya_code.clone() {
                egui::Frame::new()
                    .fill(pal().surface_hi)
                    .corner_radius(rad(10))
                    .inner_margin(margin(12.0, 10.0))
                    .show(ui, |ui| {
                        ui.label(ui_kit::caption(
                            "введите этот код на странице яндекса:",
                            ui_kit::CaptionTone::Muted,
                        ));
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&code).size(26.0).color(pal().text).strong());
                            if small_button("открыть страницу").show(ui).clicked() {
                                vgd::appinfo::open_url(&url);
                            }
                            if small_button("копировать").show(ui).clicked() {
                                if let Ok(mut clipboard) = arboard::Clipboard::new() {
                                    let _ = clipboard.set_text(code.clone());
                                }
                            }
                        });
                    });
            }
            // Вход «по коду»: карточка с крупным кодом под строкой яндекса.
            // Фоновый поллинг уже запущен (нить из события `YaDeviceAuth`): каждый кадр
            // читаем его последний ответ, итог — в статус строки и закрытие карточки.
            if let Some(d) = self.ya_device.clone() {
                let result = d.poll.lock().unwrap().clone();
                match result {
                    Some(Ok(())) => {
                        d.open.store(false, Ordering::Relaxed);
                        self.ya_device = None;
                        self.status = "яндекс музыка: вход выполнен".into();
                    }
                    Some(Err(error)) => {
                        d.open.store(false, Ordering::Relaxed);
                        self.ya_device = None;
                        self.status = format!("яндекс музыка: {error}");
                    }
                    None => {
                        let now = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|t| t.as_secs())
                            .unwrap_or(0);
                        let left = d.prompt.expires.saturating_sub(now);
                        egui::Frame::new()
                            .fill(pal().surface_hi)
                            .corner_radius(rad(10))
                            .inner_margin(margin(12.0, 10.0))
                            .show(ui, |ui| {
                                ui.label(ui_kit::caption(
                                    "введите этот код на странице яндекса:",
                                    ui_kit::CaptionTone::Muted,
                                ));
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(&d.prompt.user_code)
                                            .size(26.0)
                                            .color(pal().text)
                                            .strong()
                                            .monospace(),
                                    );
                                    if small_button("копировать").show(ui).clicked() {
                                        ui.ctx().copy_text(d.prompt.user_code.clone());
                                    }
                                    if small_button("открыть ya.ru/device").show(ui).clicked() {
                                        ui.ctx().open_url(egui::OpenUrl {
                                            url: d.prompt.url.clone(),
                                            new_tab: true,
                                        });
                                    }
                                });
                                ui.label(
                                    RichText::new(format!(
                                        "код действует ещё {}:{}",
                                        left / 60,
                                        format!("{:02}", left % 60)
                                    ))
                                    .size(11.0)
                                    .color(pal().faint),
                                );
                            });
                        // Обратный отсчёт живёт, пока код не подтверждён.
                        ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
                    }
                }
            }
            for (key, label, url) in [
                (
                    "youtube",
                    "youtube и youtube music",
                    "https://music.youtube.com/#vgd-login",
                ),
                (
                    "soundcloud",
                    "soundcloud",
                    "https://soundcloud.com/#vgd-login",
                ),
                ("bandcamp", "bandcamp", "https://bandcamp.com/#vgd-login"),
            ] {
                ui_kit::SettingCard::divider(ui);
                let logged = vgd::accounts::logged_in(key);
                let tip = acc_gives(key);
                indexed_row(
                    ui,
                    label,
                    tip,
                    Some(account_badge(logged, waiting == Some(key), extension)),
                    |ui| {
                        let enabled = if key == "youtube" {
                            &mut self.s.ytm_acc
                        } else if key == "soundcloud" {
                            &mut self.s.sc_acc
                        } else {
                            &mut self.s.bc_acc
                        };
                        let mut start = ui_kit::Switch::show(ui, enabled) && *enabled && !logged;
                        if logged {
                            if small_button("выйти")
                                .min_width(dens(156.0))
                                .show(ui)
                                .clicked()
                            {
                                vgd::accounts::logout(key);
                                *enabled = false;
                            }
                        } else if small_button("войти через браузер")
                            .min_width(dens(156.0))
                            .show(ui)
                            .clicked()
                        {
                            *enabled = true;
                            start = true;
                        }
                        if start {
                            vgd::appinfo::open_url(url);
                            self.acc_wait = Some((key, now));
                        }
                    },
                );
            }
            ui_kit::SettingCard::divider(ui);
            self.ui_soulseek_row(ui);
            ui_kit::SettingCard::divider(ui);
            self.ui_proxy_mode_row(ui);
            ui_kit::SettingCard::divider(ui);
            self.ui_p2p_socks_row(ui);
            ui_kit::SettingCard::divider(ui);
            self.ui_torznab_row(ui);
            ui_kit::SettingCard::divider(ui);
            self.ui_dht_fallback_row(ui);
            ui_kit::SettingCard::divider(ui);
            self.ui_deezer_arl_row(ui);
            ui_kit::SettingCard::divider(ui);
            self.ui_netease_row(ui);
            ui_kit::SettingCard::divider(ui);
            self.ui_khinsider_row(ui);
            ui_kit::SettingCard::divider(ui);
            self.ui_zvuk_row(ui);
            ui_kit::SettingCard::divider(ui);
            indexed_row(
                ui,
                "куки для 18+ и закрытых",
                "берутся только при необходимости; firefox или cookies.txt обычно удобнее зашифрованных кук chrome",
                None,
                |ui| {
                    let previous = self.s.cookies.clone();
                    egui::ComboBox::from_id_salt("cookies")
                        .width(120.0)
                        .selected_text(browser_name(&self.s.cookies))
                        .show_ui(ui, |ui| {
                            for browser in BROWSERS {
                                ui.selectable_value(
                                    &mut self.s.cookies,
                                    browser.to_string(),
                                    browser_name(browser),
                                );
                            }
                        });
                    if self.s.cookies == "file" && previous != "file" {
                        match rfd::FileDialog::new()
                            .set_title("Файл cookies.txt (формат Netscape)")
                            .add_filter("cookies.txt", &["txt"])
                            .pick_file()
                        {
                            Some(file) => self.s.cookies_file = file.display().to_string(),
                            None => self.s.cookies = previous,
                        }
                    }
                },
            );
        });
        self.ui_lan(ui);
        self.ui_list_accounts(ui, extension);
        // модальное окно шпаргалки, открытое кнопкой вкладки (или раньше):
        // show_modal сам синхронизирует переданный флаг
        let ctx = ui.ctx().clone();
        let mut guide_open = music_guide::is_open();
        match music_guide::show_modal(&ctx, &self.s, &mut guide_open) {
            music_guide::GuideIntent::GoAccounts(source) => self.open_account_source(source),
            _ => {}
        }
    }

    /// Мост с телефоном (W5): включение LAN listener, QR пары и токен.
    fn ui_lan(&mut self, ui: &mut egui::Ui) {
        section(ui, SettingsTab::Accounts, "мост с телефоном");
        let paired = !self.s.lan_paired_token.trim().is_empty();
        ui_kit::SettingCard::show(ui, |ui| {
            indexed_row(
                ui,
                "приём с телефона",
                "телефон отправляет ссылки на этот пк по wi-fi. С чужих адресов работает только токен пары: без него (и расширениям с других машин) всё отклоняется. Переключение действует сразу, без перезапуска",
                Some(ui_kit::StatusBadge::new(
                    if paired {
                        ui_kit::StatusKind::Ok
                    } else {
                        ui_kit::StatusKind::Neutral
                    },
                    if paired {
                        "телефон спарен"
                    } else {
                        "выключено"
                    },
                )),
                |ui| {
                    if ui_kit::Switch::show(ui, &mut self.s.lan_bridge_enabled) {
                        ipc::set_lan_enabled(self.s.lan_bridge_enabled);
                        if self.s.lan_bridge_enabled {
                            self.settings_ui.lan_qr = None; // новый QR с новым кодом
                        }
                    }
                },
            );
            if self.s.lan_bridge_enabled {
                ui_kit::SettingCard::divider(ui);
                self.ui_lan_qr(ui);
                ui_kit::SettingCard::divider(ui);
                indexed_row(
                    ui,
                    "токен пары",
                    "его знает только телефон, спаренный по qr. Сменится при следующем удачном паровании; в sync bundle не входит",
                    Some(ui_kit::StatusBadge::new(
                        if paired {
                            ui_kit::StatusKind::Ok
                        } else {
                            ui_kit::StatusKind::Warn
                        },
                        if paired {
                            "выдан"
                        } else {
                            "будет создан сам"
                        },
                    )),
                    |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.s.lan_paired_token)
                                .password(true)
                                .hint_text("создаётся автоматически")
                                .desired_width(160.0),
                        );
                    },
                );
                ui_kit::SettingCard::divider(ui);
                indexed_row(
                    ui,
                    "имя пк в qr",
                    "как телефон подписывает этот компьютер",
                    None,
                    |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.s.lan_device_name)
                                .hint_text(vgd::lan::device_name())
                                .desired_width(160.0),
                        );
                        if small_button("по умолчанию").show(ui).clicked()
                            && !self.s.lan_device_name.is_empty()
                        {
                            self.s.lan_device_name.clear();
                            self.settings_ui.lan_qr = None;
                        }
                    },
                );
            }
        });
    }

    /// QR пары: свежий одноразовый код, матрица egui Painter'ом (тихая зона, палитра), без PNG.
    fn ui_lan_qr(&mut self, ui: &mut egui::Ui) {
        let now = ui.input(|i| i.time);
        let ttl = vgd::lan::PAIR_TTL_SECS as f64;
        // Код протух — новый (и с ним же пересчитываются адреса).
        if self
            .settings_ui
            .lan_qr
            .as_ref()
            .is_none_or(|(_, at)| now - *at >= ttl - 5.0)
        {
            let ips = vgd::lan::lan_ips();
            let code = ipc::new_pair_code();
            let json = vgd::lan::qr_json(&ips, &code);
            self.settings_ui.lan_qr = Some((json, now));
        }
        let (json, at) = self
            .settings_ui
            .lan_qr
            .as_ref()
            .map(|(j, at)| (j.clone(), *at))
            .unwrap_or_default();
        let left = (ttl - (now - at)).max(0.0);
        let value: serde_json::Value = serde_json::from_str(&json).unwrap_or_default();
        let ips: Vec<String> = value["ips"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|i| i.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();

        // Заголовок настройки остаётся стандартным и регистрирует строку в поиске.
        indexed_row(
            ui,
            "qr для телефона",
            "настройки телефона → «подключить пк» → навести камеру. Код живёт 2 минуты и сгорает после первой удачной пары",
            Some(ui_kit::StatusBadge::new(
                ui_kit::StatusKind::Neutral,
                "одноразовый",
            )),
            |_| {},
        );

        // QR живёт в отдельном контейнере с реальной высотой, а не в
        // стандартной однострочной SettingRow.
        let spacing = ui_kit::Spacing::current();
        let body_font = ui_kit::font(ui_kit::TextRole::Body);
        let caption_font = ui_kit::font(ui_kit::TextRole::Caption);
        let body_h = ui.fonts_mut(|fonts| fonts.row_height(&body_font));
        let small_h = ui_kit::Heights::current().small;
        let ip_lines = ips.len().max(1) as f32;
        let left_h = ip_lines * (body_h + spacing.xs) + spacing.sm + small_h + spacing.xs + small_h;

        let avail_w = ui.available_width();
        let pad_x = spacing.md;
        let pad_y = spacing.sm;
        let inner_w = (avail_w - 2.0 * pad_x).max(0.0);
        let gap = spacing.lg;
        let min_left = dens(120.0);
        let qr_side = dens(168.0);
        let qr_w = qr_side.min((inner_w - gap - min_left).max(0.0));
        let show_qr = qr_w >= dens(48.0);
        let left_w = if show_qr {
            (inner_w - qr_w - gap).max(0.0)
        } else {
            inner_w
        };
        let timer_text = format!("код ещё {} с — потом сам сменится", left as u64);
        let timer_h = if show_qr {
            ui.fonts_mut(|fonts| {
                fonts
                    .layout(timer_text.clone(), caption_font.clone(), pal().muted, qr_w)
                    .rect
                    .height()
            })
        } else {
            0.0
        };
        let right_h = qr_w + spacing.xs + timer_h;
        let content_h = left_h.max(right_h).ceil();
        let (block, _) =
            ui.allocate_exact_size(Vec2::new(avail_w, content_h + 2.0 * pad_y), Sense::hover());
        let inner = egui::Rect::from_min_size(
            block.min + Vec2::new(pad_x, pad_y),
            Vec2::new(inner_w, content_h),
        );

        let left_rect = egui::Rect::from_min_size(inner.min, Vec2::new(left_w, content_h));
        let mut left_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(left_rect)
                .layout(Layout::top_down(Align::Min)),
        );
        left_ui.spacing_mut().item_spacing.y = 0.0;
        if ips.is_empty() {
            left_ui.label(ui_kit::caption(
                "адрес пк не определился — телефон и пк в одной сети?",
                ui_kit::CaptionTone::Muted,
            ));
            left_ui.add_space(spacing.xs);
        } else {
            for ip in &ips {
                left_ui.label(ui_kit::text(
                    format!("{}:{}", ip, vgd::lan::PORT),
                    ui_kit::TextRole::Body,
                ));
                left_ui.add_space(spacing.xs);
            }
        }
        left_ui.add_space(spacing.sm);
        if small_button("новый код").show(&mut left_ui).clicked() {
            self.settings_ui.lan_qr = None;
        }
        left_ui.add_space(spacing.xs);
        if small_button("копировать код").show(&mut left_ui).clicked() {
            if let Ok(mut clipboard) = arboard::Clipboard::new() {
                let _ =
                    clipboard.set_text(value["one_time_code"].as_str().unwrap_or("").to_string());
            }
        }

        if show_qr {
            let qr_rect = egui::Rect::from_min_size(
                egui::pos2(left_rect.right() + gap, inner.top()),
                Vec2::new(qr_w, content_h),
            );
            let mut qr_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(qr_rect)
                    .layout(Layout::top_down(Align::Min)),
            );
            qr_ui.spacing_mut().item_spacing.y = 0.0;
            lan_qr_painter(&mut qr_ui, &json, qr_w);
            qr_ui.add_space(spacing.xs);
            qr_ui.label(ui_kit::caption(timer_text, ui_kit::CaptionTone::Muted));
        }
    }

    fn ui_soulseek_row(&mut self, ui: &mut egui::Ui) {
        let filled = !self.s.slsk_username.is_empty() && !self.s.slsk_password.is_empty();
        let editing = !filled || self.settings_ui.slsk_edit;
        indexed_row(
            ui,
            "soulseek",
            "логин и пароль для поиска отдельных flac-треков; после смены данных перезапустите программу",
            Some(ui_kit::StatusBadge::new(
                if filled {
                    ui_kit::StatusKind::Ok
                } else {
                    ui_kit::StatusKind::Neutral
                },
                if filled {
                    "данные заданы"
                } else {
                    "нет входа"
                },
            )),
            |ui| {
                if editing {
                    if filled {
                        if small_button("готово").show(ui).clicked() {
                            self.settings_ui.slsk_edit = false;
                        }
                    }
                    ui.add(
                        egui::TextEdit::singleline(&mut self.s.slsk_password)
                            .password(true)
                            .hint_text("пароль")
                            .desired_width(100.0),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut self.s.slsk_username)
                            .hint_text("логин")
                            .desired_width(100.0),
                    );
                } else {
                    if small_button("очистить").show(ui).clicked() {
                        self.s.slsk_username.clear();
                        self.s.slsk_password.clear();
                    }
                    if small_button("изменить").show(ui).clicked() {
                        self.settings_ui.slsk_edit = true;
                    }
                }
            },
        );
    }

    /// Прокси для сервисов: youtube и стриминги с бот-защитой — по доменам через прокси,
    /// soulseek-пиеры и российские сервисы всегда напрямую; «весь трафик» и «напрямую» — крайние режимы.
    fn ui_proxy_mode_row(&mut self, ui: &mut egui::Ui) {
        let label = match self.s.proxy_mode {
            ProxyMode::AutoSelective => "авто по доменам",
            ProxyMode::Global => "весь трафик",
            ProxyMode::Direct => "напрямую",
        };
        indexed_row(
            ui,
            "прокси для сервисов",
            "«авто по доменам»: youtube и стриминги с бот-защитой идут через прокси, soulseek-пиеры и российские сервисы (яндекс, vk, звук, hitmoz) — напрямую. «весь трафик» — через прокси всё, «напрямую» — прокси не используется",
            Some(ui_kit::StatusBadge::new(ui_kit::StatusKind::Neutral, label)),
            |ui| {
                ui_kit::SegmentedControl::show(
                    ui,
                    &mut self.s.proxy_mode,
                    &[
                        (ProxyMode::AutoSelective, "авто по доменам".to_string()),
                        (ProxyMode::Global, "весь трафик".to_string()),
                        (ProxyMode::Direct, "напрямую".to_string()),
                    ],
                );
            },
        );
    }

    fn ui_p2p_socks_row(&mut self, ui: &mut egui::Ui) {
        let filled = !self.s.p2p_socks.trim().is_empty();
        indexed_row(
            ui,
            "p2p через socks5",
            "прокси для P2P-трафика (Soulseek + BitTorrent): обходит резку peer-протокола провайдером. Пусто — найти локальный прокси автоматически (v2rayN, Clash, Nekoray…); можно задать свой адрес вида 127.0.0.1:10808. Применяется после перезапуска",
            Some(ui_kit::StatusBadge::new(
                if filled {
                    ui_kit::StatusKind::Ok
                } else {
                    ui_kit::StatusKind::Neutral
                },
                if filled {
                    "задан"
                } else {
                    "напрямую"
                },
            )),
            |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.s.p2p_socks)
                        .hint_text("127.0.0.1:10808")
                        .desired_width(160.0),
                );
            },
        );
    }

    /// Torznab (Prowlarr/Jackett): адреса API и общий ключ, кнопка проверки
    /// `t=caps`. Сеть — в отдельной нити, результат приходит через `Event::Status`.
    fn ui_torznab_row(&mut self, ui: &mut egui::Ui) {
        let env_override = std::env::var("VGD_TORZNAB_URL")
            .ok()
            .is_some_and(|v| !v.trim().is_empty());
        let filled = !self.s.torznab_url.trim().is_empty() || env_override;
        indexed_row(
            ui,
            "torznab url",
            "адреса api индексаторов (prowlarr / jackett) для поиска flac на приватных трекерах; несколько — через запятую или с новой строки. переменная окружения vgd_torznab_url переопределяет поле",
            Some(ui_kit::StatusBadge::new(
                if filled {
                    ui_kit::StatusKind::Ok
                } else {
                    ui_kit::StatusKind::Neutral
                },
                if env_override {
                    "задан в env"
                } else if filled {
                    "задан"
                } else {
                    "не задан"
                },
            )),
            |ui| {
                if small_button("проверить")
                    .enabled(!self.side_task)
                    .show(ui)
                    .clicked()
                {
                    let (url, key) = (self.s.torznab_url.clone(), self.s.torznab_api_key.clone());
                    if url.trim().is_empty() {
                        self.status = "torznab: адрес не задан".into();
                    } else {
                        self.side_task = true;
                        self.status = "torznab: проверяю…".into();
                        let (tx, ctx) = (self.tx.clone(), ui.ctx().clone());
                        std::thread::spawn(move || {
                            let _ = tx.send(Event::Status(
                                match vgd::p2p::torznab_check_caps(&url, &key) {
                                    Ok(text) => format!("torznab: {text}"),
                                    Err(e) => format!("torznab: {e}"),
                                },
                            ));
                            ctx.request_repaint();
                        });
                    }
                }
                let spacing = ui_kit::Spacing::current();
                let input_points =
                    (ui.max_rect().width() - dens(90.0) - spacing.sm - dens(120.0) - spacing.lg)
                        .clamp(dens(70.0), dens(150.0));
                let input_width = input_points / pal().lay.density.max(0.01);
                ui_kit::CompactInput::new(
                    egui::Id::unique("torznab-url"),
                    &mut self.s.torznab_url,
                    "http://127.0.0",
                )
                .width(input_width)
                .show(ui);
            },
        );
        ui_kit::SettingCard::divider(ui);
        indexed_row(
            ui,
            "torznab api key",
            "общий apikey для всех адресов; пусто — если ключ уже внутри адреса. переменная окружения vgd_torznab_key переопределяет поле",
            None,
            |ui| {
                ui_kit::CompactInput::new(
                    egui::Id::unique("torznab-key"),
                    &mut self.s.torznab_api_key,
                    "apikey",
                )
                .width(150.0)
                .password(true)
                .show(ui);
            },
        );
    }

    /// Необязательный dht-fallback (bitsearch) — тихий поиск, если трекеры пусты.
    fn ui_dht_fallback_row(&mut self, ui: &mut egui::Ui) {
        indexed_row(
            ui,
            "dht-fallback (bitsearch)",
            "если трекеры и p2p-индексаторы ничего не нашли — тихий поиск по dht-индексу bitsearch (4 секунды на запрос, любая ошибка — пусто). медленнее и ненадёжнее, по умолчанию выключен",
            None,
            |ui| {
                ui_kit::Switch::show(ui, &mut self.s.dht_fallback_enabled);
            },
        );
    }

    fn ui_deezer_arl_row(&mut self, ui: &mut egui::Ui) {
        let filled = !self.s.deezer_arl.trim().is_empty();
        indexed_row(
            ui,
            "deezer (arl)",
            "токен своего аккаунта: с ним Deezer отдаёт flac; без него — общедоступные токены, обычно mp3 320. Проверяется при первом скачивании, перезапуск не нужен",
            Some(ui_kit::StatusBadge::new(
                if filled {
                    ui_kit::StatusKind::Ok
                } else {
                    ui_kit::StatusKind::Neutral
                },
                if filled {
                    "задан"
                } else {
                    "не задан"
                },
            )),
            |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.s.deezer_arl)
                        .password(true)
                        .hint_text("arl")
                        .desired_width(160.0),
                );
            },
        );
    }

    fn ui_netease_row(&mut self, ui: &mut egui::Ui) {
        let filled = !self.s.netease_music_u.trim().is_empty();
        indexed_row(
            ui,
            "netease (music_u)",
            "необязательная vip-cookie netease cloud music: резерв после пула публичных шлюзов — с ней netease отдаёт flac, который шлюзы недодали. Взять: music.163.com → войти → f12 → application → cookies → music_u",
            Some(ui_kit::StatusBadge::new(
                if filled {
                    ui_kit::StatusKind::Ok
                } else {
                    ui_kit::StatusKind::Neutral
                },
                if filled {
                    "задана"
                } else {
                    "не задана"
                },
            )),
            |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.s.netease_music_u)
                        .password(true)
                        .hint_text("music_u")
                        .desired_width(160.0),
                );
            },
        );
    }

    fn ui_khinsider_row(&mut self, ui: &mut egui::Ui) {
        let state = vgd::khinsider_web::state(); // "ready" | "expired" | "none"
        let (kind, label) = match state.as_str() {
            "ready" => (ui_kit::StatusKind::Ok, "активен"),
            "expired" => (ui_kit::StatusKind::Warn, "нужно обновить"),
            _ => (ui_kit::StatusKind::Neutral, "не пройден"),
        };
        indexed_row(
            ui,
            "khinsider (cloudflare)",
            "осты игр с khinsider.com: flac в lossless и mp3 в lossy; сайт за cloudflare — раз в пару недель подтверждайте проверку",
            Some(ui_kit::StatusBadge::new(kind, label)),
            |ui| {
                if small_button("пройти проверку")
                    .min_width(dens(156.0))
                    .show(ui)
                    .clicked()
                {
                    if let Err(error) = vgd::khinsider_web::open_login() {
                        self.status = format!("khinsider: {error}");
                    }
                }
            },
        );
    }

    fn ui_zvuk_row(&mut self, ui: &mut egui::Ui) {
        let filled = !self.s.zvuk_token.trim().is_empty();
        indexed_row(
            ui,
            "звук (токен)",
            "x-auth-token своего аккаунта: без него источник «звук» пропускается, с ним — прямой flac без drm и свои плейлисты по ссылке. Взять: zvuk.com → войти → f12 → network → любой запрос → заголовок x-auth-token",
            Some(ui_kit::StatusBadge::new(
                if filled {
                    ui_kit::StatusKind::Ok
                } else {
                    ui_kit::StatusKind::Neutral
                },
                if filled {
                    "задан"
                } else {
                    "не задан"
                },
            )),
            |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.s.zvuk_token)
                        .password(true)
                        .hint_text("x-auth-token")
                        .desired_width(160.0),
                );
            },
        );
    }

    fn ui_integrations(&mut self, ui: &mut egui::Ui) {
        section(ui, SettingsTab::Appearance, "интеграции");
        self.ui_extension_wizard(ui);
        // Ровно две строки: расширение браузера и приложение spotify. Аддон spicetify
        // (`vgd.js`) — та же интеграция: его статус объединён со состоянием кнопок
        // (см. `ui_spotify_row`), отдельной строки у него больше нет.
        ui_kit::SettingCard::show(ui, |ui| {
            self.ui_extension_row(ui);
            ui_kit::SettingCard::divider(ui);
            self.ui_spotify_row(ui);
        });
        self.ui_extension_steps(ui);
    }

    fn browser_buttons(&mut self, ui: &mut egui::Ui) {
        let browsers = vgd::appinfo::browsers();
        let firefox = vgd::appinfo::firefox();
        if browsers.is_empty() && firefox.is_none() {
            // Ни один браузер не найден: открыть страницу за пользователя нельзя.
            // Даём оба адреса по отдельности — адрес страницы и путь папки расширения.
            ui.label(ui_kit::caption(
                "поддерживаемые браузеры не найдены — установите расширение вручную",
                ui_kit::CaptionTone::Muted,
            ));
            if small_button("адрес страницы")
                .show(ui)
                .on_hover_text(
                    "копирует адрес страницы расширений (chrome://extensions/) в буфер обмена",
                )
                .clicked()
            {
                if let Ok(mut c) = arboard::Clipboard::new() {
                    let _ = c.set_text("chrome://extensions/");
                }
                self.status = "адрес страницы расширений скопирован — вставьте его в адресную строку браузера, включите «режим разработчика» и перетащите папку extension (путь — кнопкой «папка»)".into();
                self.ext_steps = Some("браузер не найден (вручную)");
            }
            if small_button("папка")
                .show(ui)
                .on_hover_text("копирует путь к папке extension в буфер обмена")
                .clicked()
            {
                self.copy_extension_folder();
            }
            return;
        }
        if let Some(browser) = firefox {
            if small_button("firefox").show(ui).clicked() {
                self.install_firefox(&browser);
            }
        }
        for (name, exe, page) in browsers.iter().rev() {
            // Подписи браузеров — в строчных: lowercase-типографика всего приложения.
            let label: &'static str = match *name {
                "Яндекс.Браузер" => "яндекс",
                "Chrome" => "chrome",
                "Brave" => "brave",
                "Edge" => "edge",
                other => other,
            };
            if small_button(label)
                .show(ui)
                .on_hover_text(format!(
                    "установить расширение: скопирует адрес {page} — вставьте его в адресную строку браузера"
                ))
                .clicked()
            {
                self.install_extension(label, &exe.clone(), page);
            }
        }
        // Путь к папке extension — отдельной кнопкой: при клике на браузер в буфер
        // обмена идёт адрес страницы расширений, а не путь (см. `install_extension`).
        if small_button("папка")
            .show(ui)
            .on_hover_text("копирует путь к папке extension в буфер обмена")
            .clicked()
        {
            self.copy_extension_folder();
        }
    }

    /// Скопировать путь к папке extension (после установки — постоянная копия) в буфер обмена.
    fn copy_extension_folder(&mut self) {
        match vgd::appinfo::install_extension_files() {
            Ok(dst) => {
                if let Ok(mut c) = arboard::Clipboard::new() {
                    let _ = c.set_text(dst.display().to_string());
                }
                self.status = "путь папки extension скопирован — вставьте его в адресную строку Проводника или перетащите папку на страницу расширений".into();
            }
            Err(e) => self.status = e,
        }
    }

    /// Мастер первого запуска: выбор браузера до появления строки в настройках.
    fn ui_extension_wizard(&mut self, ui: &mut egui::Ui) {
        let seen = ipc::extension_version()
            .or_else(|| (!self.s.ext_version.is_empty()).then(|| self.s.ext_version.clone()));
        if self.ext_wizard && seen.is_none() {
            egui::Frame::new()
                .fill(pal().ok_bg)
                .corner_radius(rad(12))
                .inner_margin(margin(14.0, 10.0))
                .show(ui, |ui| {
                    ui.label(ui_kit::text(
                        "поставьте расширение — на сайтах появятся кнопки ↓",
                        ui_kit::TextRole::Body,
                    ));
                    ui.horizontal_wrapped(|ui| {
                        self.browser_buttons(ui);
                        if small_button("позже").show(ui).clicked() {
                            self.ext_wizard = false;
                        }
                    });
                });
            ui.add_space(6.0);
        }
    }

    /// Одна строка: название + статус слева, компактные кнопки установки справа.
    fn ui_extension_row(&mut self, ui: &mut egui::Ui) {
        let seen = ipc::extension_version()
            .or_else(|| (!self.s.ext_version.is_empty()).then(|| self.s.ext_version.clone()));
        indexed_row(
            ui,
            "расширение браузера",
            "кнопки ↓ на youtube, spotify, soundcloud, яндекс музыке, apple music, vk и других сайтах; установка в chrome, edge, яндекс браузер и firefox",
            Some(ui_kit::StatusBadge::new(
                if seen.is_some() {
                    ui_kit::StatusKind::Ok
                } else {
                    ui_kit::StatusKind::Neutral
                },
                if seen.is_some() {
                    "подключено"
                } else {
                    "не подключено"
                },
            )),
            |ui| {
                self.browser_buttons(ui);
            },
        );
    }

    fn ui_extension_steps(&mut self, ui: &mut egui::Ui) {
        if let Some(name) = self.ext_steps {
            ui.add_space(6.0);
            egui::Frame::new()
                .fill(pal().ok_bg)
                .corner_radius(rad(12))
                .inner_margin(margin(12.0, 8.0))
                .show(ui, |ui| {
                    let firefox = name == "Firefox";
                    let manual = name.contains("(вручную)");
                    let steps: &[&str] = if firefox {
                        &[
                            "1. подтвердите «добавить» в firefox;",
                            "2. разрешите доступ к сайтам;",
                            "3. при первом запуске разрешите открытие ссылок vgd://.",
                        ]
                    } else if manual {
                        &[
                            "1. вставьте скопированный адрес (chrome://extensions/) в адресную строку браузера;",
                            "2. включите «режим разработчика»;",
                            "3. нажмите «папка» выше и перетащите папку extension на страницу расширений.",
                        ]
                    } else {
                        &[
                            "1. вставьте скопированный адрес в адресную строку браузера (chromium не открывает chrome:// извне);",
                            "2. включите «режим разработчика»;",
                            "3. нажмите «папка» выше и перетащите папку extension на страницу расширений (если расширение уже было — обновите его).",
                        ]
                    };
                    let header = if manual {
                        "установка расширения вручную".to_string()
                    } else {
                        format!("установка в {name}")
                    };
                    ui.label(ui_kit::text(header, ui_kit::TextRole::Body));
                    for step in steps {
                        ui.add(
                            egui::Label::new(ui_kit::caption(*step, ui_kit::CaptionTone::Muted))
                                .wrap(),
                        );
                    }
                    if small_button("понятно, скрыть").show(ui).clicked() {
                        self.ext_steps = None;
                    }
                });
        }
    }

    /// Строка «приложение spotify» — вся интеграция Spicetify (`vgd.js`) в одной строке.
    /// Статус объединяется по приоритету: кнопок нет → «не установлено»; кнопки на месте,
    /// но `%APPDATA%\spicetify\Extensions\vgd.js` отличается от вшитого `EXTENSION_JS` →
    /// «нужно обновить»; кнопки на месте и аддон совпадает → «актуально».
    /// «обновить» и «переустановить» делают одно и то же: свежий `vgd.js` + `spicetify apply`.
    fn ui_spotify_row(&mut self, ui: &mut egui::Ui) {
        use vgd::spotify_app::Status;
        let now = ui.input(|i| i.time);
        // Оба статуса (кнопки и сверка аддона) читаются вместе и не чаще раза в 3 с.
        let id = egui::Id::unique("spotify-status");
        let cached: Option<(f64, u8, u8)> = ui.data(|data| data.get_temp(id));
        let (status, addon) = match cached {
            Some((time, status, addon)) if now - time < 3.0 => (status, addon),
            _ => {
                let status = vgd::spotify_app::status() as u8;
                let addon = match vgd::spotify_app::extension_match() {
                    Some(true) => 1,
                    Some(false) => 2,
                    None => 0,
                };
                ui.data_mut(|data| data.insert_temp(id, (now, status, addon)));
                (status, addon)
            }
        };
        let status = [Status::NoSpotify, Status::Store, Status::Off, Status::On][status as usize];
        let fresh = addon == 1; // vgd.js совпадает со вшитым в программу
        let (text, kind, primary, refresh) = match status {
            Status::On if fresh => ("актуально", ui_kit::StatusKind::Ok, "переустановить", true),
            Status::On => ("нужно обновить", ui_kit::StatusKind::Warn, "обновить", true),
            Status::Off => (
                "не установлено",
                ui_kit::StatusKind::Neutral,
                "установить",
                false,
            ),
            Status::NoSpotify => (
                "spotify не найден",
                ui_kit::StatusKind::Neutral,
                "установить",
                false,
            ),
            Status::Store => (
                "microsoft store не поддерживается",
                ui_kit::StatusKind::Error,
                "установить",
                false,
            ),
        };
        indexed_row(
            ui,
            "приложение spotify",
            "кнопки скачивания в интерфейсе spotify через spicetify: аддон vgd.js сверяется со встроенным в программу и обновляется без переустановки всего spicetify; после обновления spotify кнопки возвращаются сами",
            Some(ui_kit::StatusBadge::new(kind, text)),
            |ui| {
                if self.s.spotify_app && small_button("не следить").show(ui).clicked() {
                    self.s.spotify_app = false;
                    if let Ok(exe) = std::env::current_exe() {
                        vgd::spotify_app::set_autorepair(false, &exe);
                    }
                }
                let can = !self.side_task && matches!(status, Status::On | Status::Off);
                if small_button(primary).enabled(can).show(ui).clicked() && can {
                    self.side_task = true;
                    let (tx, ctx) = (self.tx.clone(), ui.ctx().clone());
                    if refresh {
                        // Единое действие «обновить»/«переустановить»:
                        // перезапись свежего vgd.js + spicetify apply.
                        self.status = "обновляю аддон spicetify…".into();
                        std::thread::spawn(move || {
                            let log_tx = tx.clone();
                            let result = vgd::spotify_app::refresh_extension(&|message| {
                                let _ = log_tx.send(Event::Log(message));
                            });
                            let _ = tx.send(Event::Status(match result {
                                Ok(()) => "аддон spicetify обновлён".into(),
                                Err(error) => format!("spicetify: {error}"),
                            }));
                            ctx.request_repaint();
                        });
                    } else {
                        // Полная установка: spicetify + vgd.js + apply (spotify перезапустится).
                        self.status = "ставлю кнопки в spotify (spotify перезапустится)…".into();
                        std::thread::spawn(move || {
                            let log_tx = tx.clone();
                            let result = vgd::spotify_app::install(true, &|message| {
                                let _ = log_tx.send(Event::Log(message));
                            });
                            let _ = tx.send(Event::SpotifyDone(result));
                            ctx.request_repaint();
                        });
                    }
                }
            },
        );
    }

    fn ui_list_accounts(&mut self, ui: &mut egui::Ui, extension: bool) {
        section(
            ui,
            SettingsTab::Accounts,
            "витрины только со списками треков",
        );
        let force = SET_FORCE_OPEN.with(|force| force.get());
        let mut open = force || self.settings_ui.lists_open;
        ui_kit::Disclosure::show(
            ui,
            egui::Id::unique("settings-list-accounts"),
            "показать список сервисов",
            &mut open,
            |ui| {
                ui_kit::SettingCard::show(ui, |ui| {
                    for (index, account) in vgd::accounts::ACCOUNTS
                        .iter()
                        .filter(|account| !account.audio)
                        .enumerate()
                    {
                        if index > 0 {
                            ui_kit::SettingCard::divider(ui);
                        }
                        let label = account.name.to_lowercase();
                        indexed_row(
                            ui,
                            &label,
                            account.gives,
                            Some(ui_kit::StatusBadge::new(
                                if extension {
                                    ui_kit::StatusKind::Neutral
                                } else {
                                    ui_kit::StatusKind::Warn
                                },
                                if extension {
                                    "через браузер"
                                } else {
                                    "нужно расширение"
                                },
                            )),
                            |ui| {
                                if small_button("открыть").show(ui).clicked() {
                                    vgd::appinfo::open_url(list_site(account.key));
                                }
                            },
                        );
                    }
                });
            },
        );
        if !force {
            self.settings_ui.lists_open = open;
        }
    }

    fn ui_settings_appearance(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        section(ui, SettingsTab::Appearance, "масштаб интерфейса");
        ui_kit::SettingCard::show(ui, |ui| {
            indexed_row(
                ui,
                "масштаб",
                "размер интерфейса в обычном окне",
                None,
                |ui| {
                    let options: Vec<(u32, String)> = [80_u32, 90, 100, 110, 125, 150]
                        .iter()
                        .map(|value| (*value, format!("{value}%")))
                        .collect();
                    let mut current = (self.s.ui_scale * 100.0).round() as u32;
                    if ui_kit::SegmentedControl::show(ui, &mut current, &options) {
                        self.s.ui_scale = current as f32 / 100.0;
                        self.pending_zoom = Some(self.s.ui_scale);
                    }
                },
            );
            ui_kit::SettingCard::divider(ui);
            indexed_row(
                ui,
                "подстраивать масштаб под окно",
                "узкое окно — мельче, развёрнутое — крупнее; выключено — фиксированный масштаб",
                None,
                |ui| {
                    ui_kit::Switch::show(ui, &mut self.s.auto_scale);
                },
            );
        });
        section(ui, SettingsTab::Appearance, "оформление");
        self.ui_appearance(ui);
        self.ui_integrations(ui);
        section(ui, SettingsTab::Appearance, "обновления");
        ui_kit::SettingCard::show(ui, |ui| {
            let version = format!("yt-dlp {}", self.ytdlp);
            indexed_row(
                ui,
                &version,
                "если видео перестали скачиваться, обновите yt-dlp",
                None,
                |ui| {
                    if small_button("обновить")
                        .enabled(!self.side_task && !self.busy())
                        .show(ui)
                        .clicked()
                    {
                        self.update_ytdlp(ctx);
                    }
                },
            );
            self.ui_update_rows(ui);
        });
    }
}

// ---------- QR пары с телефоном ----------

/// Матрица QR на egui Painter: тихая зона 4 модуля, палитра темы. Без PNG и сети.
fn lan_qr_painter(ui: &mut egui::Ui, json: &str, side: f32) {
    let Ok(code) = qrcode::QrCode::new(json.as_bytes()) else {
        ui.label(ui_kit::caption(
            "не удалось построить qr",
            ui_kit::CaptionTone::Muted,
        ));
        return;
    };
    let quiet = 4usize;
    let modules = code.width() + quiet * 2;
    let module = side / modules as f32;
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(side), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, pal().window);
    for (i, c) in code.to_colors().into_iter().enumerate() {
        if c != qrcode::Color::Dark {
            continue;
        }
        let x = (i % code.width()) as f32 + quiet as f32;
        let y = (i / code.width()) as f32 + quiet as f32;
        painter.rect_filled(
            egui::Rect::from_min_size(
                rect.min + Vec2::new(x * module, y * module),
                Vec2::splat(module * 1.02), // лёгкое перекрытие — без белых щелей
            ),
            0.0,
            pal().text,
        );
    }
}
