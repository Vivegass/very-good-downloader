use super::*;
use vgd::queue::batch::{Batch, Item, Status};

#[derive(Clone, Default)]
struct Filter {
    query: String,
    kind: usize,
    page: usize,
    notice: String,
}

fn matches_item(row: &Item, kind: usize, query: &str) -> bool {
    let keep = match kind {
        1 => row.status.ok(),
        2 => row.status == Status::Missing,
        3 => matches!(
            row.status,
            Status::Denied | Status::Failed | Status::Mismatch | Status::Review | Status::Skipped
        ),
        4 => row.deferred.is_some() || row.status == Status::Timeout,
        5 => row.status == Status::Cancelled,
        _ => true,
    };
    keep && (query.is_empty()
        || row.title.to_lowercase().contains(query)
        || row.source.to_lowercase().contains(query))
}

fn export(batch: &Batch) -> Option<bool> {
    let path = rfd::FileDialog::new()
        .set_file_name("missing.json")
        .save_file()?;
    let items: Vec<_> = batch
        .rows()
        .into_iter()
        .filter(|r| !r.status.ok())
        .map(|r| {
            serde_json::json!({
            "track":r.title,"status":r.status,"deferred":r.deferred,"reason":if r.deferred.is_some_and(|d| d.review_required) { tr("нужна проверка Telegram", "Telegram review required") } else if r.deferred.is_some_and(|d| d.retry_after.is_none()) { tr("срок неизвестен", "wait unknown") } else if r.deferred.is_some() { tr("отложено", "deferred") } else { r.status.label() },"attempts":r.attempts,"source":r.source,"updated":r.updated,"history":r.history
            })
        })
        .collect();
    Some(serde_json::to_vec_pretty(&items).is_ok_and(|data| std::fs::write(path, data).is_ok()))
}

pub(super) fn monitor(ui: &mut egui::Ui, id: egui::Id, batch: &Batch) {
    let Some(t) = batch.totals() else { return };
    let mut open = ui.data(|d| d.get_temp::<bool>(id).unwrap_or_default());
    let percent = t.successful as f64 * 100.0 / t.total as f64;
    let summary = tr_format!(
        "обработано {}/{} · успешно {} ({:.1}%) · не скачано {} ({:.1}%) · осталось {}",
        "processed {}/{} · successful {} ({:.1}%) · missing {} ({:.1}%) · pending {}",
        t.processed,
        t.total,
        t.successful,
        percent,
        t.missing,
        t.missing as f64 * 100.0 / t.total as f64,
        t.pending
    );
    if batch.unsaved() {
        ui.colored_label(
            pal().warn,
            tr("история сохранена не полностью", "history partially saved"),
        );
    }
    ui_kit::Disclosure::show(ui, id, &summary, &mut open, |ui| {
        let key = id.with("filter");
        let mut f = ui.data(|d| d.get_temp::<Filter>(key).unwrap_or_default());
        ui.horizontal_wrapped(|ui| {
            for (i, label) in [
                tr("все", "all"),
                tr("успешно", "successful"),
                tr("не найдено", "not found"),
                tr("ошибка", "error"),
                tr("отложено", "deferred"),
                tr("отменено", "cancelled"),
            ]
            .iter()
            .enumerate()
            {
                if ui.selectable_value(&mut f.kind, i, *label).clicked() {
                    f.page = 0;
                }
            }
        });
        if ui
            .add(egui::TextEdit::singleline(&mut f.query).hint_text(tr(
                "трек, исполнитель или источник",
                "track, artist or source",
            )))
            .changed()
        {
            f.page = 0;
        }
        let query = f.query.trim().to_lowercase();
        let (count, page) = batch.page(f.page, 12, |r| matches_item(r, f.kind, &query));
        for r in page {
            let text = format!(
                "{} · {} ×{} · {}",
                r.title,
                if r.deferred.is_some_and(|d| d.review_required) { tr("нужна проверка Telegram", "Telegram review required") } else if r.deferred.is_some_and(|d| d.retry_after.is_none()) { tr("срок неизвестен", "wait unknown") } else if r.deferred.is_some() { tr("отложено", "deferred") } else { r.status.label() },
                r.attempts,
                r.source
            );
            ui.add(egui::Label::new(&text).truncate())
                .on_hover_ui(|ui| {
                    ui.label(text);
                    for (i, attempt) in r.history.iter().enumerate().rev().take(10) {
                        ui.label(format!(
                            "{} · {} · {}",
                            i + 1,
                            attempt.source,
                            attempt.status.label()
                        ));
                    }
                });
        }
        let pages = count.div_ceil(12).max(1);
        f.page = f.page.min(pages - 1);
        ui.horizontal_wrapped(|ui| {
            if f.page > 0 && link(ui, tr("назад", "back")).clicked() {
                f.page -= 1;
            }
            ui.label(format!("{}/{} · {}", f.page + 1, pages, count));
            if f.page + 1 < pages && link(ui, tr("далее", "next")).clicked() {
                f.page += 1;
            }
            if t.successful > 0 && link(ui, tr("открыть папку", "open folder")).clicked()
            {
                if let Some(dir) = batch.folder().filter(|dir| dir.is_dir()) {
                    open_path(&dir);
                } else {
                    f.notice = tr("папка недоступна", "folder unavailable").into();
                }
            }
            if link(ui, tr("экспорт пропусков", "export missing")).clicked() {
                if let Some(ok) = export(batch) {
                    f.notice = if ok {
                        tr("сохранено", "saved")
                    } else {
                        tr("ошибка записи", "write failed")
                    }
                    .into();
                }
            }
            ui.label(&f.notice);
        });
        ui.data_mut(|d| d.insert_temp(key, f));
    });
    ui.data_mut(|d| d.insert_temp(id, open));
}

pub(super) fn history(ui: &mut egui::Ui) {
    let id = egui::Id::unique("batch-history");
    let mut open = ui.data(|d| d.get_temp::<bool>(id).unwrap_or_default());
    let before = open;
    type Recent = Vec<(String, Batch)>;
    type Pending = Arc<Mutex<Option<Result<Recent, ()>>>>;
    let key = id.with("recent");
    ui_kit::Disclosure::show(
        ui,
        id,
        tr("история коллекций", "collection history"),
        &mut open,
        |ui| {
            let recent = ui
                .data(|d| d.get_temp::<Pending>(key))
                .and_then(|v| v.lock().ok()?.clone());
            if let Some(Ok(list)) = recent {
                if list.is_empty() {
                    ui.label(tr("пока пусто", "no history yet"));
                } else {
                    ui.label(tr(
                        "для продолжения добавьте ту же ссылку без перезаписи",
                        "to resume, add the same link with re-download off",
                    ));
                }
                for (i, (name, b)) in list.iter().enumerate() {
                    ui.add(egui::Label::new(name).truncate());
                    monitor(ui, id.with(i), b);
                }
            } else if recent.is_none() {
                ui.label(tr("загрузка истории…", "loading history…"));
            } else {
                ui.label(tr("история недоступна", "history unavailable"));
            }
        },
    );
    if open && !before {
        let recent: Pending = Arc::default();
        ui.data_mut(|d| d.insert_temp(key, recent.clone()));
        let ctx = ui.ctx().clone();
        std::thread::spawn(move || {
            let result = vgd_core::db::Db::global()
                .and_then(Batch::recent)
                .map_err(|_| ());
            *recent.lock().unwrap() = Some(result);
            ctx.request_repaint();
        });
    }
    ui.data_mut(|d| d.insert_temp(id, open));
}
