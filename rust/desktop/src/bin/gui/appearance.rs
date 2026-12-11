//! Настройки → «оформление»: выбор темы и редактор своих тем (файлы в папке themes).

use super::*;
use std::path::{Path, PathBuf};
use vgd::i18n::tr;
use vgd::theme::{self, fonts, free_stem_in, icon_sets, read_from, slug, write_to, LoadedTheme, ThemeSource, FILE_PREFIX, PACK_PREFIX};
use vgd::tr_format;

/// Состояние редактора тем.
#[derive(Default)]
pub(crate) struct ThemeUi {
    /// свои темы из папки (имя файла, тема); None — перечитать
    customs: Option<Vec<LoadedTheme>>,
    source: Option<ThemeSource>,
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
    mtime: Option<u64>,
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

impl ThemeUi {
    pub(crate) fn for_source(source: ThemeSource) -> Self {
        Self { source: Some(source), ..Default::default() }
    }
}

fn fingerprint(root: &std::path::Path, loaded: &LoadedTheme) -> Result<u64, String> {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    std::fs::read(theme::manifest_in(root, &loaded.source)?).map_err(|e| e.to_string())?.hash(&mut hasher);
    if let Some(v2) = &loaded.theme.desktop_v2 {
        let mut refs = Vec::new();
        if let Some(t) = &v2.typography { refs.extend([t.font_regular.as_ref(), t.font_bold.as_ref()].into_iter().flatten()); }
        if let Some(w) = &v2.window_background { refs.extend(w.image.iter().filter_map(|i| i.path.as_ref())); }
        if let Some(s) = &v2.surfaces { refs.extend([s.card.as_ref(), s.container.as_ref()].into_iter().flatten().filter_map(|x| x.frame_9slice.as_ref()).filter_map(|x| x.path.as_ref())); }
        if let Some(r) = &v2.rows { refs.extend(r.surface.iter().filter_map(|x| x.frame_9slice.as_ref()).filter_map(|x| x.path.as_ref())); }
        if let Some(a) = &v2.assets {
            refs.extend([a.app_logo_override.as_ref(), a.header_mascot.as_ref(), a.corner_ornament.as_ref(), a.divider_center_icon.as_ref()].into_iter().flatten());
            refs.extend(a.home_corner_sprite.iter().filter_map(|sprite| sprite.path.as_ref()));
            refs.extend(a.section_mascots.iter().flat_map(|mascots| mascots.values()));
        }
        for asset in refs { theme::read_asset_in(root, &loaded.source, asset)?.hash(&mut hasher); }
    }
    Ok(hasher.finish())
}

fn atomic_write(path: &std::path::Path, t: &Theme) -> Result<(), String> {
    use std::io::Write;
    let parent = path.parent().ok_or_else(|| tr("неверный путь темы", "invalid theme path").to_owned())?;
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let temp = parent.join(format!(".vgd-theme-{}-{}.tmp", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos()));
    let result = (|| {
        let bytes = serde_json::to_vec_pretty(t).map_err(|e| e.to_string())?;
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(&temp).map_err(|e| e.to_string())?;
        f.write_all(&bytes).map_err(|e| e.to_string())?;
        f.sync_all().map_err(|e| e.to_string())?;
        std::fs::rename(&temp, path).map_err(|e| e.to_string())
    })();
    if result.is_err() { let _ = std::fs::remove_file(temp); }
    result
}

fn path_present(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

/// Символическая ссылка или junction (точка повторной обработки Windows).
fn is_link(meta: &std::fs::Metadata) -> bool {
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return true;
        }
    }
    false
}

fn unique_suffix() -> String {
    format!(
        "{}-{}",
        std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos()
    )
}

/// Приватная временная папка рядом с местом публикации (чтобы rename был атомарным).
fn fresh_stage(parent: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(parent)
        .map_err(|e| tr_format!("не создать папку {}: {e}", "couldn't create folder {}: {e}", parent.display()))?;
    let base = unique_suffix();
    for n in 0..1000u32 {
        let p = parent.join(format!(".vgd-theme-stage-{base}-{n}"));
        match std::fs::create_dir(&p) {
            Ok(()) => return Ok(p),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => {
                return Err(tr_format!(
                    "не создать временную папку {}: {e}",
                    "couldn't create temporary folder {}: {e}",
                    p.display()
                ))
            }
        }
    }
    Err(tr("не подобрать имя временной папки", "couldn't pick a temporary folder name").into())
}

/// Копия дерева без перехода по ссылкам/junction: только обычные файлы и папки.
fn copy_theme_tree(src: &Path, dst: &Path) -> Result<(), String> {
    let meta = std::fs::symlink_metadata(src)
        .map_err(|e| tr_format!("не прочитать {}: {e}", "couldn't read {}: {e}", src.display()))?;
    if is_link(&meta) {
        return Err(tr_format!(
            "ссылки в пакете темы не поддерживаются: {}",
            "links inside a theme package are not supported: {}",
            src.display()
        ));
    }
    if meta.is_dir() {
        std::fs::create_dir_all(dst).map_err(|e| e.to_string())?;
        for entry in std::fs::read_dir(src).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            copy_theme_tree(&entry.path(), &dst.join(entry.file_name()))?;
        }
        Ok(())
    } else if meta.is_file() {
        if let Some(parent) = dst.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::copy(src, dst)
            .map(|_| ())
            .map_err(|e| tr_format!("не скопировать {}: {e}", "couldn't copy {}: {e}", src.display()))
    } else {
        Err(tr_format!("неподдерживаемый файл: {}", "unsupported file: {}", src.display()))
    }
}

/// Удалить дерево, не заходя внутрь ссылок/junction.
fn remove_tree(path: &Path) -> std::io::Result<()> {
    let meta = match std::fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    if is_link(&meta) {
        return match std::fs::remove_dir(path) {
            Ok(()) => Ok(()),
            Err(_) => std::fs::remove_file(path),
        };
    }
    if meta.is_dir() {
        for entry in std::fs::read_dir(path)? {
            remove_tree(&entry?.path())?;
        }
        std::fs::remove_dir(path)
    } else {
        std::fs::remove_file(path)
    }
}

/// Свободное имя папки пакета: «тема», «тема 2»… (файл `тема.json` не мешает).
fn free_dirname_in(dir: &Path, name: &str) -> String {
    let base = slug(name);
    let mut candidate = base.clone();
    let mut n = 2;
    while path_present(&dir.join(&candidate)) {
        candidate = format!("{base} {n}");
        n += 1;
    }
    candidate
}

/// Корень пакета-источника: обычная папка (не ссылка) с описанием внутри.
fn package_source_root(dir: &Path, dirname: &str) -> Result<PathBuf, String> {
    let root = dir.join(dirname);
    let meta = std::fs::symlink_metadata(&root)
        .map_err(|e| tr_format!("не открыть пакет {}: {e}", "couldn't open package {}: {e}", root.display()))?;
    if is_link(&meta) || !meta.is_dir() {
        return Err(tr_format!("пакет «{}» — не обычная папка", "package «{}» is not a regular folder", dirname));
    }
    // manifest_in дополнительно проверяет, что theme.json лежит внутри пакета.
    theme::manifest_in(dir, &ThemeSource::Package { dirname: dirname.to_string() })?;
    Ok(root)
}

enum PackageManifest<'a> {
    Theme(&'a Theme),
    Bytes(&'a [u8]),
}

/// Собрать пакет во временной папке, проверить ядром и опубликовать rename-ом без перезаписи.
fn publish_package(
    source_root: Option<&Path>,
    assets_src: Option<&Path>,
    manifest: PackageManifest<'_>,
    dest: &Path,
) -> Result<(), String> {
    let parent = dest
        .parent()
        .ok_or_else(|| tr("неверный путь назначения", "invalid destination path").to_owned())?;
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    if path_present(dest) {
        return Err(tr_format!("уже существует: {}", "already exists: {}", dest.display()));
    }
    let parent_c = std::fs::canonicalize(parent).map_err(|e| e.to_string())?;
    if let Some(src) = source_root {
        let src_c = std::fs::canonicalize(src).map_err(|e| e.to_string())?;
        if parent_c.starts_with(&src_c) {
            return Err(tr("нельзя копировать пакет внутрь самого себя", "can't copy a package into itself").into());
        }
    }
    let stage = fresh_stage(parent)?;
    let stage_name = stage.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let result = (|| {
        if let Some(assets) = assets_src {
            let meta = std::fs::symlink_metadata(assets).map_err(|e| {
                tr_format!("не прочитать ресурсы {}: {e}", "couldn't read assets {}: {e}", assets.display())
            })?;
            if is_link(&meta) || !meta.is_dir() {
                return Err(tr_format!(
                    "папка ресурсов «{}» недопустима",
                    "assets folder «{}» is not allowed",
                    assets.display()
                ));
            }
            copy_theme_tree(assets, &stage.join("assets"))?;
        }
        let bytes = match manifest {
            PackageManifest::Theme(t) => serde_json::to_vec_pretty(t).map_err(|e| e.to_string())?,
            PackageManifest::Bytes(b) => b.to_vec(),
        };
        std::fs::write(stage.join("theme.json"), bytes).map_err(|e| e.to_string())?;
        // Проверка ядром до публикации: описание и все ссылки на ресурсы должны читаться.
        theme::load_in(parent, &format!("{PACK_PREFIX}{stage_name}"))?;
        std::fs::rename(&stage, dest)
            .map_err(|e| tr_format!("не опубликовать {}: {e}", "couldn't publish {}: {e}", dest.display()))
    })();
    if result.is_err() {
        let _ = remove_tree(&stage);
    }
    result
}

/// Создать/скопировать тему: пакет остаётся пакетом, файл — файлом.
fn copy_theme_in(dir: &Path, source: &ThemeSource, theme: &Theme) -> Result<ThemeSource, String> {
    match source {
        ThemeSource::Package { dirname } => {
            let root = package_source_root(dir, dirname)?;
            let assets = root.join("assets");
            let assets = path_present(&assets).then_some(assets);
            let new_name = free_dirname_in(dir, &theme.name);
            let dest = dir.join(&new_name);
            publish_package(Some(&root), assets.as_deref(), PackageManifest::Theme(theme), &dest)?;
            Ok(ThemeSource::Package { dirname: new_name })
        }
        _ => {
            let stem = free_stem_in(dir, &theme.name);
            atomic_write(&dir.join(format!("{stem}.json")), theme)?;
            Ok(ThemeSource::File { stem })
        }
    }
}

/// Экспорт: файл пишется как раньше, пакет собирается staging-папкой и публикуется без перезаписи.
fn export_theme_in(dir: &Path, source: &ThemeSource, theme: &Theme, dest: &Path) -> Result<(), String> {
    match source {
        ThemeSource::Package { dirname } => {
            let root = package_source_root(dir, dirname)?;
            let assets = root.join("assets");
            let assets = path_present(&assets).then_some(assets);
            publish_package(Some(&root), assets.as_deref(), PackageManifest::Theme(theme), dest)
        }
        _ => write_to(dest, theme),
    }
}

/// Импорт: theme.json с соседней assets/ становится пакетом, любой одиночный JSON — файлом.
fn import_theme_in(dir: &Path, selected: &Path) -> Result<LoadedTheme, String> {
    let file_name = selected.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let parent = selected.parent().ok_or_else(|| tr("неверный путь", "invalid path").to_owned())?;
    let assets = parent.join("assets");
    let has_assets = std::fs::symlink_metadata(&assets).map(|m| !is_link(&m) && m.is_dir()).unwrap_or(false);
    if file_name.eq_ignore_ascii_case("theme.json") && has_assets {
        // Ошибка кандидата не превращается молча в файл.
        let theme = read_from(selected)?;
        let base = parent
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| theme.name.clone());
        let dirname = free_dirname_in(dir, &base);
        let dest = dir.join(&dirname);
        let bytes = std::fs::read(selected)
            .map_err(|e| tr_format!("не прочитать {}: {e}", "couldn't read {}: {e}", selected.display()))?;
        publish_package(Some(parent), Some(&assets), PackageManifest::Bytes(&bytes), &dest)?;
        theme::load_in(dir, &format!("{PACK_PREFIX}{dirname}"))
    } else {
        let theme = read_from(selected)?;
        let stem = free_stem_in(dir, &theme.name);
        atomic_write(&dir.join(format!("{stem}.json")), &theme)?;
        Ok(LoadedTheme { source: ThemeSource::File { stem }, theme })
    }
}

/// Переименовать: файл может получить новое имя, у пакета меняется только название внутри theme.json.
fn rename_theme_in(dir: &Path, source: &ThemeSource, theme: &Theme) -> Result<ThemeSource, String> {
    match source {
        ThemeSource::File { stem } => {
            let old = dir.join(format!("{stem}.json"));
            let new_stem = if slug(&theme.name) == *stem { stem.clone() } else { free_stem_in(dir, &theme.name) };
            let new = dir.join(format!("{new_stem}.json"));
            atomic_write(&new, theme)?;
            if new != old {
                let _ = std::fs::remove_file(&old);
            }
            Ok(ThemeSource::File { stem: new_stem })
        }
        ThemeSource::Package { .. } => {
            let manifest = theme::manifest_in(dir, source)?;
            atomic_write(&manifest, theme)?;
            Ok(source.clone())
        }
        ThemeSource::Builtin { .. } => {
            Err(tr("у встроенной темы нет файла", "a built-in theme has no file").into())
        }
    }
}

/// Удалить только выбранный источник; соседний одноимённый файл/папка не затрагиваются.
fn delete_theme_in(dir: &Path, source: &ThemeSource) -> Result<(), String> {
    match source {
        ThemeSource::File { stem } => {
            let path = dir.join(format!("{stem}.json"));
            std::fs::remove_file(&path)
                .map_err(|e| tr_format!("не удалить {}: {e}", "couldn't delete {}: {e}", path.display()))
        }
        ThemeSource::Package { dirname } => {
            let root = dir.join(dirname);
            let meta = std::fs::symlink_metadata(&root).map_err(|e| {
                tr_format!("не открыть пакет {}: {e}", "couldn't open package {}: {e}", root.display())
            })?;
            if is_link(&meta) || !meta.is_dir() {
                return Err(tr_format!("пакет «{}» — не обычная папка", "package «{}» is not a regular folder", dirname));
            }
            remove_tree(&root)
                .map_err(|e| tr_format!("не удалить {}: {e}", "couldn't delete {}: {e}", root.display()))
        }
        ThemeSource::Builtin { .. } => {
            Err(tr("встроенную тему нельзя удалить", "a built-in theme can't be deleted").into())
        }
    }
}

fn source_key(source: &ThemeSource) -> String {
    match source {
        ThemeSource::Builtin { key } => key.clone(),
        ThemeSource::File { stem } => format!("{FILE_PREFIX}{stem}"),
        ThemeSource::Package { dirname } => format!("{PACK_PREFIX}{dirname}"),
    }
}

impl App {
    /// Сменить тему (ключ как в Settings::theme) и сразу применить.
    fn select_theme(&mut self, ctx: &egui::Context, loaded: LoadedTheme) {
        self.flush_theme();
        if self.themes.dirty { return; }
        let key = match &loaded.source {
            ThemeSource::Builtin { key } => key.clone(),
            ThemeSource::File { stem } => format!("{FILE_PREFIX}{stem}"),
            ThemeSource::Package { dirname } => format!("{}{dirname}", theme::PACK_PREFIX),
        };
        if let Err(e) = apply_loaded_theme(ctx, &loaded) {
            self.themes.msg = e;
            return;
        }
        self.theme = loaded.theme.clone();
        self.s.theme = key;
        self.themes.source = Some(loaded.source);
        self.themes.confirm_delete = false;
        self.themes.mtime = None;
    }

    fn custom_source(&self) -> Option<ThemeSource> {
        match self.themes.source.as_ref()? {
            source @ (ThemeSource::File { .. } | ThemeSource::Package { .. }) => Some(source.clone()),
            ThemeSource::Builtin { .. } => None,
        }
    }

    /// Записать изменённую свою тему в файл.
    fn flush_theme(&mut self) {
        if !self.themes.dirty {
            return;
        }
        let Some(source) = self.themes.source.as_ref() else { return };
        let path = match theme::manifest_in(&theme::dir(), source) { Ok(p) => p, Err(e) => { self.themes.msg = e; return; } };
        match atomic_write(&path, &self.theme) {
            Ok(()) => {
                self.themes.dirty = false;
                self.themes.msg.clear();
                self.themes.customs = None;
                self.themes.mtime = theme::load_in(&theme::dir(), &self.s.theme).ok().and_then(|l| fingerprint(&theme::dir(), &l).ok());
            }
            Err(e) => self.themes.msg = e,
        }
    }

    /// Файл выбранной своей темы изменили снаружи (в блокноте) — перечитать и применить, раз в секунду.
    pub(crate) fn watch_theme_file(&mut self, ctx: &egui::Context) {
        let Some(source) = self.themes.source.clone() else { return };
        if self.themes.dirty {
            return;
        }
        let now = std::time::Instant::now();
        if self.themes.next_check.is_some_and(|t| now < t) {
            return;
        }
        self.themes.next_check = Some(now + std::time::Duration::from_secs(1));
        ctx.request_repaint_after(std::time::Duration::from_millis(1100));
        let key = match &source { ThemeSource::File { stem } => format!("{FILE_PREFIX}{stem}"), ThemeSource::Package { dirname } => format!("{}{dirname}", theme::PACK_PREFIX), ThemeSource::Builtin { .. } => return };
        let loaded = match theme::load_in(&theme::dir(), &key) { Ok(l) => l, Err(e) => { self.themes.msg = e; return; } };
        let revision = match fingerprint(&theme::dir(), &loaded) { Ok(r) => r, Err(e) => { self.themes.msg = e; return; } };
        if self.themes.mtime == Some(revision) { return; }
        self.themes.mtime = Some(revision);
        self.themes.customs = None;
        match apply_loaded_theme(ctx, &loaded) {
            Ok(()) => {
                self.theme = loaded.theme.clone();
                self.themes.name_for.clear();
                self.themes.msg = tr("файл темы изменён — применено", "theme file changed — applied").into();
                self.themes.source = Some(loaded.source);
            }
            Err(e) => self.themes.msg = e,
        }
    }

    /// Новая своя тема в папке: копия текущей (файл остаётся файлом, пакет — пакетом) — и выбрать её.
    fn add_custom_theme(&mut self, ctx: &egui::Context, mut t: Theme) {
        t.sanitize();
        let dir = theme::dir();
        let source = self.themes.source.clone().unwrap_or(ThemeSource::Builtin { key: String::new() });
        match copy_theme_in(&dir, &source, &t) {
            Ok(new_source) => {
                self.themes.customs = None;
                self.select_theme(ctx, LoadedTheme { source: new_source, theme: t });
            }
            Err(e) => self.themes.msg = e,
        }
    }

    pub(crate) fn ui_appearance(
        &mut self, ui: &mut egui::Ui, title: &str, frame: Option<ui_kit::SectionFrame>,
    ) {
        if let Some(frame) = frame {
            frame.show(ui, title, |ui| self.ui_appearance_controls(ui, true));
        } else {
            self.ui_appearance_controls(ui, false);
        }
    }

    fn ui_appearance_controls(&mut self, ui: &mut egui::Ui, framed: bool) {
        let ctx = ui.ctx().clone();
        if self.themes.dirty && !ctx.input(|i| i.pointer.any_down()) {
            self.flush_theme();
        }
        if self.themes.customs.is_none() {
            let (list, errors) = theme::catalog_in(&theme::dir());
            self.themes.customs = Some(list);
            self.themes.errors = errors;
        }
        let custom = self.custom_source();
        if self.themes.name_for != self.s.theme {
            self.themes.name_for = self.s.theme.clone();
            self.themes.name_edit = self.theme.name.clone();
        }

        let mut selector = |ui: &mut egui::Ui| {
            row(ui, tr("тема", "theme"), tr("встроенные темы не меняются. своя тема — файл в папке тем: им можно поделиться (кнопка «экспорт») или взять чужой («импорт»).", "built-in themes can't be edited. a custom theme — a file in the themes folder: share yours (click «export») or add someone else's (click «import»)."), |ui| {
                let mut pick: Option<LoadedTheme> = None;
                let r = egui::ComboBox::from_id_salt("theme_pick")
                    .selected_text(RichText::new(&self.theme.name).size(12.5))
                    .width(190.0)
                    .show_ui(ui, |ui| {
                        for (key, t) in theme::builtins() {
                            if ui.selectable_label(self.s.theme == key, &t.name).clicked() {
                                pick = Some(LoadedTheme { source: ThemeSource::Builtin { key: key.to_string() }, theme: t });
                            }
                        }
                        let customs = self.themes.customs.clone().unwrap_or_default();
                        if !customs.is_empty() {
                            ui.separator();
                        }
                        for loaded in customs {
                            let key = match &loaded.source { ThemeSource::File { stem } => format!("{FILE_PREFIX}{stem}"), ThemeSource::Package { dirname } => format!("{}{dirname}", theme::PACK_PREFIX), ThemeSource::Builtin { key } => key.clone() };
                            let label = loaded.theme.name.clone();
                            if ui.selectable_label(self.s.theme == key, &label).clicked() {
                                pick = Some(loaded);
                            }
                        }
                    });
                if r.response.clicked() {
                    // папку могли поменять руками — перечитать к следующему кадру
                    self.themes.customs = None;
                }
                if let Some(loaded) = pick {
                    self.select_theme(&ctx, loaded);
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
                        self.import_theme(&ctx, &p);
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
                if let Some(source) = custom.as_ref() {
                    let del = if self.themes.confirm_delete { tr("точно удалить?", "delete?") } else { tr("удалить", "delete") };
                    if small_pill(ui, del).clicked() {
                        if self.themes.confirm_delete {
                            self.delete_theme(&ctx, source);
                        } else {
                            self.themes.confirm_delete = true;
                        }
                    }
                }
            });
        };
        if framed {
            selector(ui);
        } else {
            card(ui, selector);
        }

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

        let Some(source) = custom else {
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
                    self.rename_theme(&source);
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
            row(ui, tr("файл темы", "theme file"), tr("одна тема — один файл .json или папка-пакет: его можно отправить другу, а он добавит его кнопкой «импорт».", "one theme — one .json file or a package folder: send it to a friend, who can add it with «import»."), |ui| {
                if small_pill(ui, tr("экспорт…", "export…")).clicked() {
                    self.flush_theme();
                    let dir = theme::dir();
                    let source = self.themes.source.clone().unwrap_or(ThemeSource::Builtin { key: String::new() });
                    if matches!(source, ThemeSource::Package { .. }) {
                        if let Some(parent) = rfd::FileDialog::new().pick_folder() {
                            let dest = parent.join(slug(&self.theme.name));
                            self.themes.msg = match export_theme_in(&dir, &source, &self.theme, &dest) {
                                Ok(()) => tr_format!("сохранено: {}", "saved: {}", dest.display()),
                                Err(e) => e,
                            };
                        }
                    } else if let Some(p) = rfd::FileDialog::new()
                        .add_filter(tr("тема", "theme"), &["json"])
                        .set_file_name(format!("{}.json", slug(&self.theme.name)))
                        .save_file()
                    {
                        self.themes.msg = match export_theme_in(&dir, &source, &self.theme, &p) {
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

    fn import_theme(&mut self, ctx: &egui::Context, path: &Path) {
        match import_theme_in(&theme::dir(), path) {
            Ok(loaded) => {
                let name = loaded.theme.name.clone();
                self.themes.customs = None;
                self.select_theme(ctx, loaded);
                if !self.themes.dirty {
                    self.themes.msg = tr_format!("тема «{}» добавлена", "theme «{}» added", name);
                }
            }
            Err(e) => self.themes.msg = e,
        }
    }

    fn rename_theme(&mut self, source: &ThemeSource) {
        let name = self.themes.name_edit.trim().to_string();
        if name.is_empty() {
            return;
        }
        self.theme.name = name;
        let dir = theme::dir();
        self.themes.mtime = None;
        match rename_theme_in(&dir, source, &self.theme) {
            Ok(new_source) => {
                self.s.theme = source_key(&new_source);
                self.themes.name_for = self.s.theme.clone();
                self.themes.source = Some(new_source);
                self.themes.dirty = false;
                self.themes.customs = None;
                self.themes.msg.clear();
            }
            Err(e) => self.themes.msg = e,
        }
    }

    fn delete_theme(&mut self, ctx: &egui::Context, source: &ThemeSource) {
        if self.themes.source.as_ref() != Some(source) {
            return;
        }
        let name = self.theme.name.clone();
        match delete_theme_in(&theme::dir(), source) {
            Ok(()) => {
                self.themes.dirty = false;
                self.themes.confirm_delete = false;
                self.themes.msg = tr_format!("тема «{}» удалена", "theme «{}» deleted", name);
                self.themes.customs = None;
                self.select_theme(ctx, LoadedTheme { source: ThemeSource::Builtin { key: String::new() }, theme: theme::dark() });
            }
            Err(e) => self.themes.msg = e,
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

#[cfg(test)]
mod theme_v2_screen_tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_root(label: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "vgd-theme-screen-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn theme_v2_screen_catalog_keeps_file_and_package_sources_distinct() {
        let root = temp_root("catalog");
        let mut file_theme = theme::dark();
        file_theme.name = "same name".into();
        atomic_write(&root.join("same.json"), &file_theme).unwrap();
        let package = root.join("same");
        std::fs::create_dir_all(&package).unwrap();
        std::fs::write(package.join("theme.json"), serde_json::to_vec(&file_theme).unwrap()).unwrap();

        let (items, errors) = theme::catalog_in(&root);
        assert!(errors.is_empty());
        assert!(items.iter().any(|item| item.source == ThemeSource::File { stem: "same".into() }));
        assert!(items.iter().any(|item| item.source == ThemeSource::Package { dirname: "same".into() }));
        assert_ne!(items[0].source, items[1].source);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn theme_v2_screen_watcher_fingerprint_tracks_asset_bytes_at_same_path_and_size() {
        let root = temp_root("asset-revision");
        let package = root.join("pack");
        std::fs::create_dir_all(package.join("assets")).unwrap();
        let mut t = theme::dark();
        t.desktop_v2 = Some(theme::DesktopThemeV2 {
            assets: Some(theme::Assets { header_mascot: Some(theme::AssetPath::new("mascot.png")), ..Default::default() }),
            ..Default::default()
        });
        std::fs::write(package.join("theme.json"), serde_json::to_vec(&t).unwrap()).unwrap();
        let asset = package.join("assets/mascot.png");
        std::fs::write(&asset, b"aaaa").unwrap();
        let loaded = theme::load_in(&root, "pack:pack").unwrap();
        let before = fingerprint(&root, &loaded).unwrap();
        std::fs::write(&asset, b"bbbb").unwrap();
        let after = fingerprint(&root, &loaded).unwrap();
        assert_ne!(before, after);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn theme_v2_screen_failed_atomic_save_preserves_original_manifest() {
        let root = temp_root("save-failure");
        let destination = root.join("blocked.json");
        std::fs::create_dir(&destination).unwrap();
        let err = atomic_write(&destination, &theme::dark());
        assert!(err.is_err());
        assert!(destination.is_dir());
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 1);
        std::fs::remove_dir_all(root).unwrap();
    }

    fn write_package(root: &std::path::Path, dirname: &str, name: &str) -> Theme {
        let package = root.join(dirname);
        std::fs::create_dir_all(package.join("assets/icons")).unwrap();
        let mut t = theme::dark();
        t.name = name.into();
        t.desktop_v2 = Some(theme::DesktopThemeV2 {
            assets: Some(theme::Assets {
                header_mascot: Some(theme::AssetPath::new("icons/mascot.png")),
                ..Default::default()
            }),
            ..Default::default()
        });
        std::fs::write(package.join("theme.json"), serde_json::to_vec(&t).unwrap()).unwrap();
        std::fs::write(package.join("assets/icons/mascot.png"), b"png").unwrap();
        t
    }

    #[test]
    fn theme_v2_screen_package_lifecycle_copy_export_import_delete() {
        let root = temp_root("package-lifecycle");
        let themes = root.join("themes");
        std::fs::create_dir_all(&themes).unwrap();

        // Одноимённые file:x и pack:x.
        let mut file_theme = theme::dark();
        file_theme.name = "file x".into();
        atomic_write(&themes.join("x.json"), &file_theme).unwrap();
        let package_theme = write_package(&themes, "x", "pack x");
        std::fs::write(themes.join("x/unrelated.txt"), b"keep out").unwrap();

        // Копия пакета: новое имя, только theme.json + assets.
        let mut copy = package_theme.clone();
        copy.name = "pack x copy".into();
        let copied = copy_theme_in(&themes, &ThemeSource::Package { dirname: "x".into() }, &copy).unwrap();
        let ThemeSource::Package { dirname: copied_name } = copied.clone() else { panic!("package expected") };
        assert_ne!(copied_name, "x");
        assert!(themes.join("x.json").exists(), "file:x must survive package copy");
        let copied_dir = themes.join(&copied_name);
        assert!(copied_dir.join("assets/icons/mascot.png").exists());
        assert!(!copied_dir.join("unrelated.txt").exists());
        let copied_loaded = theme::load_in(&themes, &format!("{PACK_PREFIX}{copied_name}")).unwrap();
        assert_eq!(copied_loaded.theme.name, "pack x copy");
        assert_eq!(source_key(&copied), format!("{PACK_PREFIX}{copied_name}"));

        // Экспорт пакета: staging + проверка ядром, без лишних файлов и без перезаписи.
        let exported = root.join("exported");
        export_theme_in(&themes, &copied, &copied_loaded.theme, &exported).unwrap();
        assert!(exported.join("theme.json").exists());
        assert!(exported.join("assets/icons/mascot.png").exists());
        assert!(!exported.join("unrelated.txt").exists());
        let exported_loaded = theme::load_in(&root, "pack:exported").unwrap();
        assert_eq!(exported_loaded.theme.name, "pack x copy");
        assert!(export_theme_in(&themes, &copied, &copied_loaded.theme, &exported).is_err(), "export must not clobber");

        // Импорт theme.json с соседними assets: пакет, коллизии получают суффикс.
        let imported = import_theme_in(&themes, &exported.join("theme.json")).unwrap();
        let ThemeSource::Package { dirname: imported_name } = imported.source.clone() else { panic!("package expected") };
        assert_eq!(imported_name, "exported");
        assert!(themes.join("exported/assets/icons/mascot.png").exists());
        let imported_again = import_theme_in(&themes, &exported.join("theme.json")).unwrap();
        let ThemeSource::Package { dirname: imported_again_name } = imported_again.source else { panic!("package expected") };
        assert_eq!(imported_again_name, "exported 2");

        // Переименование пакета меняет название в manifest, ключ pack:exported стабилен.
        let mut renamed = imported.theme.clone();
        renamed.name = "renamed pack".into();
        let renamed_source = rename_theme_in(&themes, &imported.source, &renamed).unwrap();
        assert_eq!(renamed_source, imported.source);
        assert_eq!(source_key(&renamed_source), "pack:exported");
        assert_eq!(theme::load_in(&themes, "pack:exported").unwrap().theme.name, "renamed pack");
        assert!(themes.join("exported/assets/icons/mascot.png").exists());

        // Удаление только выбранного пакета: file:x и pack:x целы.
        delete_theme_in(&themes, &renamed_source).unwrap();
        assert!(!themes.join("exported").exists());
        assert!(themes.join("x.json").exists());
        assert!(themes.join("x/theme.json").exists());
        assert!(theme::load_in(&themes, "file:x").is_ok());
        assert!(theme::load_in(&themes, "pack:x").is_ok());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn theme_v2_screen_import_standalone_theme_json_ignores_parent_dir() {
        let root = temp_root("standalone-import");
        let downloads = root.join("Downloads");
        let themes = root.join("themes");
        std::fs::create_dir_all(downloads.join("other")).unwrap();
        std::fs::create_dir_all(&themes).unwrap();
        let mut t = theme::dark();
        t.name = "Standalone".into();
        std::fs::write(downloads.join("theme.json"), serde_json::to_vec(&t).unwrap()).unwrap();
        std::fs::write(downloads.join("unrelated.txt"), b"no").unwrap();
        std::fs::write(downloads.join("other/secret.txt"), b"no").unwrap();

        let imported = import_theme_in(&themes, &downloads.join("theme.json")).unwrap();
        let ThemeSource::File { stem } = &imported.source else { panic!("file expected") };
        assert_eq!(stem, "Standalone");
        let names: Vec<String> = std::fs::read_dir(&themes)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, vec!["Standalone.json".to_string()]);
        assert!(!themes.join("theme").exists());
        assert!(!themes.join("unrelated.txt").exists());
        assert!(!themes.join("other").exists());
        std::fs::remove_dir_all(root).unwrap();
    }
}
