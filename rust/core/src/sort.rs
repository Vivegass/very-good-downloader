//! Сортировка видео по папкам: Категория / Канал (в коде и topics.json — «тема», topic).
//!
//! Категория определяется по ключевым словам (название, теги, канал, плейлист) из topics.json,
//! если ничего не совпало — по категории YouTube. Каналы с похожими никами
//! («STEALTH X» и «Stealth X Edits») попадают в одну папку.

use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::appinfo::data_dir;

pub const INDEX_NAME: &str = ".ytdl_index.json";
pub const FALLBACK_TOPIC: &str = "Разное";

pub type Topics = Vec<(String, Vec<String>)>;

/// Порядок важен: при равном счёте побеждает тема выше.
pub fn default_topics() -> Topics {
    let t: &[(&str, &[&str])] = &[
        (
            "Эдиты",
            &[
                "edit",
                "edits",
                "эдит",
                "эдиты",
                "amv",
                "mmv",
                "montage",
                "монтаж",
                "velocity",
                "twixtor",
                "quickedit",
                "flow edit",
                "trickshot",
                "trickshotting",
                "clips in desc",
                "edit contest",
            ],
        ),
        (
            "Туториалы",
            &[
                "tutorial",
                "туториал",
                "урок",
                "how to",
                "как сделать",
                "guide",
                "гайд",
                "курс",
                "breakdown",
                "разбор",
            ],
        ),
        (
            "Моушн и VFX",
            &[
                "motion design",
                "моушн",
                "vfx",
                "cgi",
                "after effects",
                "blender",
                "houdini",
                "cinema 4d",
                "c4d",
                "3d animation",
                "render",
                "embergen",
            ],
        ),
        (
            "Игры",
            &[
                "gameplay",
                "геймплей",
                "прохождение",
                "let's play",
                "speedrun",
                "beamng",
                "cs2",
                "counter-strike",
                "minecraft",
                "gta",
                "valorant",
                "fortnite",
                "assetto corsa",
                "iracing",
                "dota",
                "rust",
            ],
        ),
        (
            "Музыка",
            &[
                "official music video",
                "music video",
                "official audio",
                "клип",
                "remix",
                "lyrics",
                "phonk",
                "album",
                "альбом",
                "концерт",
                "live performance",
            ],
        ),
        (
            "Кино",
            &[
                "trailer",
                "трейлер",
                "movie",
                "фильм",
                "film",
                "scene",
                "сцена",
                "сериал",
            ],
        ),
    ];
    t.iter()
        .map(|(k, v)| (k.to_string(), v.iter().map(|s| s.to_string()).collect()))
        .collect()
}

const CATEGORY_TOPICS: &[(&str, &str)] = &[
    ("Gaming", "Игры"),
    ("Music", "Музыка"),
    ("Film & Animation", "Кино"),
    ("Education", "Туториалы"),
    ("Howto & Style", "Туториалы"),
    ("Science & Technology", "Технологии"),
    ("Autos & Vehicles", "Авто"),
    ("Sports", "Спорт"),
    ("Comedy", "Юмор"),
    ("Entertainment", "Развлечения"),
    ("People & Blogs", "Блоги"),
    ("News & Politics", "Новости"),
    ("Travel & Events", "Путешествия"),
    ("Pets & Animals", "Животные"),
];

/// Слова, которые не отличают один канал от другого: «X Edits» = «X» = «X Official».
const NICK_NOISE: &[&str] = &[
    "official",
    "officiel",
    "channel",
    "tv",
    "yt",
    "youtube",
    "edit",
    "edits",
    "clips",
    "clip",
    "shorts",
    "music",
    "gaming",
    "games",
    "hd",
    "4k",
    "studio",
    "studios",
    "archive",
    "backup",
    "vevo",
    "topic",
    "канал",
    "официальный",
    "эдиты",
    "эдит",
    "клипы",
    "the",
];

pub fn topics_file() -> PathBuf {
    data_dir().join("topics.json")
}

fn topics_to_json(t: &Topics) -> String {
    let mut m = Map::new();
    for (k, v) in t {
        m.insert(k.clone(), json!(v));
    }
    serde_json::to_string_pretty(&Value::Object(m)).unwrap_or_default()
}

/// Сохранить категории (из редактора в окне программы).
pub fn save_topics(t: &Topics) -> Result<(), String> {
    let f = topics_file();
    if let Some(p) = f.parent() {
        let _ = std::fs::create_dir_all(p);
    }
    std::fs::write(&f, topics_to_json(t))
        .map_err(|e| format!("не удалось сохранить категории: {e}"))
}

pub fn ensure_topics_file() -> PathBuf {
    let f = topics_file();
    if !f.exists() {
        if let Some(p) = f.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        let _ = std::fs::write(&f, topics_to_json(&default_topics()));
    }
    f
}

pub fn load_topics() -> Topics {
    let f = topics_file();
    match std::fs::read_to_string(&f) {
        Ok(text) => {
            if let Ok(Value::Object(m)) =
                serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}'))
            {
                let t: Topics = m
                    .into_iter()
                    .map(|(k, v)| {
                        let words = v
                            .as_array()
                            .map(|a| {
                                a.iter()
                                    .filter_map(|w| w.as_str())
                                    .map(|w| w.to_lowercase())
                                    .collect()
                            })
                            .unwrap_or_default();
                        (k, words)
                    })
                    .collect();
                if !t.is_empty() {
                    return t;
                }
            }
            default_topics() // битый файл: работаем со стандартными темами
        }
        Err(_) => {
            ensure_topics_file();
            default_topics()
        }
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Сколько раз `kw` встречается в `text` целым словом (как `(?<!\w)kw(?!\w)` в Python).
fn count_word(text: &str, kw: &str) -> usize {
    if kw.is_empty() {
        return 0;
    }
    let mut n = 0;
    let mut start = 0;
    while let Some(pos) = text[start..].find(kw) {
        let i = start + pos;
        let end = i + kw.len();
        let before_ok = text[..i].chars().next_back().map_or(true, |c| !is_word(c));
        let after_ok = text[end..].chars().next().map_or(true, |c| !is_word(c));
        if before_ok && after_ok {
            n += 1;
            start = end;
        } else {
            start = i + text[i..].chars().next().map_or(1, char::len_utf8);
        }
    }
    n
}

fn s(info: &Value, key: &str) -> String {
    info.get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

fn first_str(info: &Value, keys: &[&str]) -> String {
    keys.iter()
        .map(|k| s(info, k))
        .find(|v| !v.is_empty())
        .unwrap_or_default()
}

pub fn detect_topic(info: &Value, topics: &Topics) -> String {
    let title = s(info, "title").to_lowercase();
    let tags = info
        .get("tags")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(" | ")
        })
        .unwrap_or_default()
        .to_lowercase();
    let chan = first_str(info, &["channel", "uploader"]).to_lowercase();
    // Плейлист «Very Good Edits» — сильная подсказка для всех его видео.
    let pl = first_str(info, &["playlist_title", "playlist"]).to_lowercase();
    let mut best: Option<&str> = None;
    let mut best_score = 0;
    for (topic, words) in topics {
        let score: usize = words
            .iter()
            .map(|w| {
                count_word(&title, w) * 3
                    + count_word(&tags, w).min(3)
                    + count_word(&chan, w) * 2
                    + count_word(&pl, w) * 4
            })
            .sum();
        if score > best_score {
            best = Some(topic);
            best_score = score;
        }
    }
    if let Some(b) = best {
        return b.to_string();
    }
    if let Some(cats) = info.get("categories").and_then(Value::as_array) {
        for c in cats.iter().filter_map(Value::as_str) {
            if let Some((_, t)) = CATEGORY_TOPICS.iter().find(|(k, _)| *k == c) {
                return t.to_string();
            }
        }
    }
    // Не YouTube (Pinterest, TikTok, VK…): тема — название сайта, а не «Разное».
    site_name(info).unwrap_or_else(|| FALLBACK_TOPIC.to_string())
}

/// «Pinterest», «TikTok», «VK»… для видео не с YouTube.
pub fn site_name(info: &Value) -> Option<String> {
    let ex = s(info, "extractor_key");
    if ex.is_empty()
        || ex.starts_with("Youtube")
        || ex == "Generic" && s(info, "webpage_url_domain").is_empty()
    {
        return None;
    }
    const KNOWN: &[(&str, &str)] = &[
        ("pinterest", "Pinterest"),
        ("tiktok", "TikTok"),
        ("instagram", "Instagram"),
        ("vk.com", "VK"),
        ("vkvideo", "VK"),
        ("twitter", "X (Twitter)"),
        ("x.com", "X (Twitter)"),
        ("reddit", "Reddit"),
        ("vimeo", "Vimeo"),
        ("rutube", "Rutube"),
        ("twitch", "Twitch"),
        ("dailymotion", "Dailymotion"),
        ("facebook", "Facebook"),
        ("ok.ru", "Одноклассники"),
        ("bilibili", "Bilibili"),
        ("soundcloud", "SoundCloud"),
        ("coub", "Coub"),
        ("dzen", "Дзен"),
        ("streamable", "Streamable"),
        ("kick", "Kick"),
    ];
    let domain = s(info, "webpage_url_domain").to_lowercase();
    let key = ex.to_lowercase();
    let hit = |k: &str| {
        if k.contains('.') {
            domain == k || domain.ends_with(&format!(".{k}"))
        } else {
            domain.contains(k) || key.starts_with(k)
        }
    };
    if let Some((_, n)) = KNOWN.iter().find(|(k, _)| hit(k)) {
        return Some(n.to_string());
    }
    let d = domain.trim_start_matches("www.").trim_start_matches("m.");
    Some(if d.is_empty() { ex } else { d.to_string() })
}

/// Имя папки без запрещённых в Windows символов.
pub fn safe_name(name: &str, limit: usize) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if "<>:\"/\\|?*".contains(c) || (c as u32) < 0x20 {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim().trim_end_matches(['.', ' ']);
    let cut: String = trimmed.chars().take(limit).collect();
    let cut = cut.trim_end_matches(['.', ' ']).to_string();
    if cut.is_empty() {
        "Без названия".into()
    } else {
        cut
    }
}

fn nick_tokens(name: &str) -> Vec<String> {
    let lower = name.to_lowercase().replace('ё', "е");
    let tokens: Vec<String> = lower
        .split(|c: char| !is_word(c))
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .collect();
    let core: Vec<String> = tokens
        .iter()
        .filter(|t| !NICK_NOISE.contains(&t.as_str()))
        .cloned()
        .collect();
    if core.is_empty() {
        tokens
    } else {
        core
    }
}

/// difflib.SequenceMatcher(None, a, b).ratio() для коротких строк (без эвристики autojunk).
pub fn seq_ratio(a: &str, b: &str) -> f64 {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let total = a.len() + b.len();
    if total == 0 {
        return 1.0;
    }
    fn matches(a: &[char], b: &[char]) -> usize {
        // Самый длинный общий кусок (первый по a, затем по b), потом рекурсивно слева и справа.
        let (mut bi, mut bj, mut best) = (0, 0, 0);
        let mut prev = vec![0usize; b.len() + 1];
        for i in 0..a.len() {
            let mut cur = vec![0usize; b.len() + 1];
            for j in 0..b.len() {
                if a[i] == b[j] {
                    cur[j + 1] = prev[j] + 1;
                    let k = cur[j + 1];
                    if k > best {
                        best = k;
                        bi = i + 1 - k;
                        bj = j + 1 - k;
                    }
                }
            }
            prev = cur;
        }
        if best == 0 {
            return 0;
        }
        best + matches(&a[..bi], &b[..bj]) + matches(&a[bi + best..], &b[bj + best..])
    }
    2.0 * matches(&a, &b) as f64 / total as f64
}

pub fn similar_nicks(a: &str, b: &str) -> bool {
    let (ta, tb) = (nick_tokens(a), nick_tokens(b));
    let (ka, kb) = (ta.concat(), tb.concat());
    if ka.is_empty() || kb.is_empty() {
        return false;
    }
    if ka == kb {
        return true;
    }
    // «troubled duck» и «troubled duck and plugdi»: короткий ник — начало длинного целыми словами.
    let (short, long) = if ta.len() <= tb.len() {
        (&ta, &tb)
    } else {
        (&tb, &ta)
    };
    if short.concat().chars().count() >= 4
        && long.len() >= short.len()
        && long[..short.len()] == short[..]
    {
        return true;
    }
    // Опечатки и вариации написания длинных ников.
    ka.chars().count().min(kb.chars().count()) >= 6 && seq_ratio(&ka, &kb) >= 0.9
}

/// Хранит соответствие канал → папка в общей SQLite `channel_aliases`.
pub struct Sorter {
    root: PathBuf,
    /// Fallback только для уже виденных/записанных aliases; legacy читается лениво.
    memory_aliases: Vec<(String, String)>,
    topics: Topics,
}

impl Sorter {
    pub fn new(root: impl AsRef<Path>) -> Self {
        let mut sorter = Self {
            root: root.as_ref().to_path_buf(),
            memory_aliases: Vec::new(),
            topics: load_topics(),
        };
        sorter.bootstrap_aliases(crate::db::Db::global().ok());
        sorter
    }

    /// Явный Db + Topics (тесты, изоляция); legacy `.ytdl_index.json` — только чтение.
    #[cfg(test)]
    pub(crate) fn new_with_db(root: impl AsRef<Path>, db: &crate::db::Db, topics: Topics) -> Self {
        let mut sorter = Self {
            root: root.as_ref().to_path_buf(),
            memory_aliases: Vec::new(),
            topics,
        };
        sorter.bootstrap_aliases(Some(db));
        sorter
    }

    fn bootstrap_aliases(&mut self, db: Option<&crate::db::Db>) {
        let Some(db) = db else { return };
        if !self.root.is_dir() {
            return;
        }
        if let Ok(key) = crate::db::dir_key(&self.root) {
            let _ = crate::db::channel_aliases_migrate_legacy(
                db,
                &key,
                &self.root.join(INDEX_NAME),
            );
        }
    }

    fn memory_aliases_with_legacy(&self) -> Vec<(String, String)> {
        let mut aliases = crate::db::read_legacy_channel_aliases(&self.root.join(INDEX_NAME))
            .unwrap_or_default();
        for (id, folder) in &self.memory_aliases {
            if !aliases.iter().any(|(known_id, _)| known_id == id) {
                aliases.push((id.clone(), folder.clone()));
            }
        }
        aliases
    }

    fn remember_alias(&mut self, id: &str, folder: &str) {
        if id.is_empty() {
            return;
        }
        if !self.memory_aliases.iter().any(|(known_id, _)| known_id == id) {
            self.memory_aliases.push((id.to_string(), folder.to_string()));
        }
    }

    fn memory_channel_folder(&mut self, name: &str, cid: &str, id_present: bool) -> String {
        let aliases = self.memory_aliases_with_legacy();
        if id_present {
            if let Some((_, folder)) = aliases.iter().find(|(id, _)| id == cid) {
                return folder.clone();
            }
        }
        let mut known: Vec<String> = Vec::new();
        for (_, folder) in aliases {
            if !known.contains(&folder) {
                known.push(folder);
            }
        }
        let candidate = pick_folder(name, known, &self.root);
        if id_present {
            self.remember_alias(cid, &candidate);
        }
        candidate
    }

    pub fn channel_folder(&mut self, info: &Value) -> String {
        let db = crate::db::Db::global().ok();
        self.channel_folder_in(info, db)
    }

    fn channel_folder_in(&mut self, info: &Value, db: Option<&crate::db::Db>) -> String {
        let cid = first_str(info, &["channel_id", "uploader_id"]);
        let mut name = first_str(info, &["channel", "uploader", "creator", "uploader_id"]);
        if name.is_empty() {
            name = "Неизвестный канал".into();
        }
        let id_present = !cid.is_empty();

        if id_present && !self.root.is_dir() {
            // Раньше `save()` создавал root; alias не теряем, если root ещё нет.
            let _ = std::fs::create_dir_all(&self.root);
        }

        let key = match db {
            Some(_) if id_present => crate::db::dir_key(&self.root).ok(),
            Some(_) if self.root.is_dir() => crate::db::dir_key(&self.root).ok(),
            _ => None,
        };
        let scope = db.and_then(|db| key.map(|key| (db, key)));
        let Some((db, key)) = scope else {
            return self.memory_channel_folder(&name, &cid, id_present);
        };

        let known = if id_present {
            match crate::db::channel_alias_folder(db, &key, &cid) {
                Ok(Some(folder)) => return folder,
                Ok(None) => {}
                Err(_) => return self.memory_channel_folder(&name, &cid, id_present),
            }
            match crate::db::channel_alias_folders(db, &key) {
                Ok(folders) => folders,
                Err(_) => return self.memory_channel_folder(&name, &cid, id_present),
            }
        } else {
            match crate::db::channel_alias_folders(db, &key) {
                Ok(folders) => folders,
                Err(_) => return self.memory_channel_folder(&name, &cid, id_present),
            }
        };
        let candidate = pick_folder(&name, known, &self.root);

        if !id_present {
            return candidate;
        }

        match crate::db::channel_alias_insert_or_get(db, &key, &cid, &candidate) {
            Ok(folder) => {
                self.remember_alias(&cid, &folder);
                folder
            }
            Err(_) => {
                // DB error: рабочий in-memory fallback, без JSON
                self.remember_alias(&cid, &candidate);
                candidate
            }
        }
    }

    /// (тема, папка канала)
    pub fn target_dir(&mut self, info: &Value) -> (String, String) {
        let topic = safe_name(&detect_topic(info, &self.topics), 80);
        (topic, self.channel_folder(info))
    }
}

fn pick_folder(name: &str, known: Vec<String>, root: &Path) -> String {
    let mut matched = known.into_iter().find(|f| similar_nicks(name, f));
    if matched.is_none() {
        // Папки, созданные раньше вручную или без индекса, тоже учитываем.
        let existing = existing_channel_dirs(root);
        matched = existing.into_iter().find(|f| similar_nicks(name, f));
    }
    matched.unwrap_or_else(|| safe_name(name, 80))
}

fn existing_channel_dirs(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let Ok(topics) = std::fs::read_dir(root) else {
        return out;
    };
    for t in topics.flatten().filter(|e| e.path().is_dir()) {
        if let Ok(chans) = std::fs::read_dir(t.path()) {
            for c in chans.flatten().filter(|e| e.path().is_dir()) {
                let n = c.file_name().to_string_lossy().into_owned();
                if !out.contains(&n) {
                    out.push(n);
                }
            }
        }
    }
    out
}

/// `[id]` из 11 символов в имени файла.
pub fn video_id_in_name(name: &str) -> Option<String> {
    let bytes = name.as_bytes();
    let mut i = 0;
    while let Some(p) = name[i..].find('[') {
        let start = i + p + 1;
        let end = start + 11;
        if bytes.get(end) == Some(&b']') {
            if let Some(id) = name.get(start..end) {
                if id
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
                {
                    return Some(id.to_string());
                }
            }
        }
        i = start;
    }
    None
}

/// Видео или звук — файл, в теге которого может быть id.
pub fn is_media(name: &str) -> bool {
    let ext = name
        .rsplit_once('.')
        .map(|(_, e)| e.to_lowercase())
        .unwrap_or_default();
    ["mkv", "mp4", "mov", "webm", "m4a", "opus", "mp3", "flac"].contains(&ext.as_str())
}

/// Файл относится к видео с таким именем (без расширения): само видео, обложка, субтитры, копия для монтажа.
pub fn same_stem(name: &str, stem: &str) -> bool {
    let (name, stem) = (name.to_lowercase(), stem.to_lowercase());
    name.strip_prefix(&stem)
        .is_some_and(|rest| rest.starts_with('.') || rest.starts_with("_edit."))
}

/// Скачанные видео в корне папки, сгруппированные по id (в порядке появления): id берётся из имени
/// файла (`[id]`, старые загрузки) или из тега самого файла (новые — в имени id нет).
pub fn group_root_files(root: &Path) -> Vec<(String, Vec<PathBuf>)> {
    let mut order: Vec<String> = Vec::new();
    let mut groups: HashMap<String, Vec<PathBuf>> = HashMap::new();
    if let Ok(rd) = std::fs::read_dir(root) {
        let mut entries: Vec<_> = rd.flatten().filter(|e| e.path().is_file()).collect();
        entries.sort_by_key(|e| e.file_name());
        let mut plain: Vec<PathBuf> = Vec::new();
        for e in entries {
            if let Some(id) = video_id_in_name(&e.file_name().to_string_lossy()) {
                if !groups.contains_key(&id) {
                    order.push(id.clone());
                }
                groups.entry(id).or_default().push(e.path());
            } else {
                plain.push(e.path());
            }
        }
        // Без [id] в имени: id — в теге видео; обложка, субтитры и копия для монтажа идут за ним по имени.
        let name_of = |p: &Path| {
            p.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        };
        let mut used = vec![false; plain.len()];
        for i in 0..plain.len() {
            let name = name_of(&plain[i]);
            if used[i] || !is_media(&name) {
                continue;
            }
            // «Разложить» спрашивает сведения у YouTube — берём только его id (11 знаков).
            let Some(id) = crate::media::probe(&plain[i])
                .video_id
                .filter(|id| video_id_in_name(&format!("[{id}]")).is_some())
            else {
                continue;
            };
            let stem = plain[i]
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            for k in 0..plain.len() {
                if !used[k] && same_stem(&name_of(&plain[k]), &stem) {
                    used[k] = true;
                    if !groups.contains_key(&id) {
                        order.push(id.clone());
                    }
                    groups.entry(id.clone()).or_default().push(plain[k].clone());
                }
            }
        }
    }
    order
        .into_iter()
        .map(|id| {
            let files = groups.remove(&id).unwrap_or_default();
            (id, files)
        })
        .collect()
}

/// Переместить файлы по плану. Возвращает число перемещённых.
pub fn apply_plan(plan: &[(PathBuf, PathBuf)], log: &dyn Fn(String)) -> usize {
    let mut moved = 0;
    for (src, dst) in plan {
        if !src.exists() || dst.exists() {
            continue;
        }
        if let Some(p) = dst.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        match std::fs::rename(src, dst) {
            Ok(()) => moved += 1,
            Err(_) => {
                // Другой диск: копируем и удаляем.
                if std::fs::copy(src, dst).is_ok() && std::fs::remove_file(src).is_ok() {
                    moved += 1;
                }
            }
        }
    }
    log(format!("Перемещено файлов: {moved}"));
    moved
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nicks() {
        assert!(similar_nicks("STEALTH X", "Stealth X Edits"));
        assert!(similar_nicks("troubled duck", "troubled duck and plugdi"));
        assert!(!similar_nicks("abc", "xyz"));
        assert!(similar_nicks("Velocityedits", "Velocityedit"));
    }

    #[test]
    fn ratio_matches_difflib() {
        // difflib.SequenceMatcher(None, "abcd", "bcde").ratio() == 0.75
        assert!((seq_ratio("abcd", "bcde") - 0.75).abs() < 1e-9);
        assert!((seq_ratio("velocityedits", "velocityedit") - 24.0 / 25.0).abs() < 1e-9);
    }

    #[test]
    fn words() {
        assert_eq!(count_word("my edit | edits", "edit"), 1);
        assert_eq!(count_word("эдит эдиты", "эдит"), 1);
        assert_eq!(count_word("let's play gta", "let's play"), 1);
    }

    #[test]
    fn topic() {
        let t = default_topics();
        let info = json!({"title": "STATER edit", "categories": ["Gaming"]});
        assert_eq!(detect_topic(&info, &t), "Эдиты");
        let info = json!({"title": "something", "categories": ["Gaming"]});
        assert_eq!(detect_topic(&info, &t), "Игры");
        let info = json!({"title": "x", "playlist_title": "Very Good Edits"});
        assert_eq!(detect_topic(&info, &t), "Эдиты");
        let info = json!({"title": "cat", "extractor_key": "Pinterest", "webpage_url_domain": "pinterest.com"});
        assert_eq!(detect_topic(&info, &t), "Pinterest");
        let info = json!({"title": "cat", "extractor_key": "Generic", "webpage_url_domain": "dropbox.com"});
        assert_eq!(detect_topic(&info, &t), "dropbox.com");
        let info = json!({"title": "cat", "extractor_key": "Youtube"});
        assert_eq!(detect_topic(&info, &t), "Разное");
    }

    #[test]
    fn legacy_channel_aliases_import_order_fuzzy_exact_reopen_and_marker() {
        let base = std::env::temp_dir().join(format!(
            "vgd-sort-aliases-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let root = base.join("downloads");
        let db_dir = base.join("db");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&db_dir).unwrap();
        let legacy_path = root.join(INDEX_NAME);
        let legacy = r#"{
            "channels": {
                "id-1": "Stealth X Edits",
                "skipped": 7,
                "id-2": "Stealth X",
                "id-3": "Other",
                "also-skipped": null,
                "id-4": "Fourth"
            },
            "unrelated": true
        }"#;
        std::fs::write(&legacy_path, legacy).unwrap();
        let legacy_before = std::fs::read(&legacy_path).unwrap();

        let db = crate::db::Db::open_in(&db_dir).unwrap();
        let key = crate::db::dir_key(&root).unwrap();
        let mut sorter = Sorter::new_with_db(&root, &db, Vec::new());

        let aliases = crate::db::channel_alias_list(&db, &key).unwrap();
        let ids: Vec<&str> = aliases.iter().map(|(id, _)| id.as_str()).collect();
        assert_eq!(ids, ["id-1", "id-2", "id-3", "id-4"]);
        let folders: Vec<&str> = aliases.iter().map(|(_, f)| f.as_str()).collect();
        assert_eq!(
            folders,
            ["Stealth X Edits", "Stealth X", "Other", "Fourth"]
        );

        // Fuzzy: первое подходящее в original ordinal, не выдуманный safe_name.
        assert_eq!(
            sorter.channel_folder_in(&json!({"channel": "STEALTH X"}), Some(&db)),
            "Stealth X Edits"
        );
        // Exact id: имя канала не важно, закреплённая папка id возвращается.
        assert_eq!(
            sorter.channel_folder_in(
                &json!({
                    "channel_id": "id-2",
                    "channel": "Совершенно другое имя"
                }),
                Some(&db),
            ),
            "Stealth X"
        );
        assert_eq!(std::fs::read(&legacy_path).unwrap(), legacy_before);

        drop(sorter);
        let mut reopened = Sorter::new_with_db(&root, &db, Vec::new());
        let reopened_aliases = crate::db::channel_alias_list(&db, &key).unwrap();
        assert_eq!(reopened_aliases.len(), 4); // ничего не продублировалось
        assert_eq!(
            reopened.channel_folder_in(
                &json!({"channel_id": "id-1", "channel": "x"}),
                Some(&db),
            ),
            "Stealth X Edits"
        );

        // Marker checked before legacy I/O; an unchanged legacy file is not re-imported.
        std::fs::write(&legacy_path, b"\xFF not json anymore").unwrap();
        crate::db::channel_aliases_migrate_legacy(&db, &key, &legacy_path).unwrap();
        assert_eq!(
            crate::db::channel_alias_list(&db, &key).unwrap(),
            reopened_aliases
        );

        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn channel_aliases_concurrent_same_id_and_root_isolation() {
        use std::sync::{Arc, Barrier};
        use std::thread;

        let base = std::env::temp_dir().join(format!(
            "vgd-sort-aliases-race-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let db_dir = base.join("db");
        let root1 = base.join("root1");
        let root2 = base.join("root2");
        std::fs::create_dir_all(&db_dir).unwrap();
        std::fs::create_dir_all(&root1).unwrap();
        std::fs::create_dir_all(&root2).unwrap();

        let barrier = Arc::new(Barrier::new(2));
        let mut threads = Vec::new();
        for (root, name) in [(root1.clone(), "Stealth X"), (root1.clone(), "Stealth X Edits")] {
            let db_dir = db_dir.clone();
            let barrier = barrier.clone();
            threads.push(thread::spawn(move || {
                let db = crate::db::Db::open_in(&db_dir).unwrap();
                let mut sorter = Sorter::new_with_db(root, &db, Vec::new());
                barrier.wait();
                sorter.channel_folder_in(
                    &json!({
                        "channel_id": "shared-id",
                        "channel": name
                    }),
                    Some(&db),
                )
            }));
        }
        let first = threads.remove(0).join().unwrap();
        let second = threads.remove(0).join().unwrap();
        assert_eq!(first, second); // первый insert выигрывает; не два разных folder

        let db = crate::db::Db::open_in(&db_dir).unwrap();
        let key1 = crate::db::dir_key(&root1).unwrap();
        let key2 = crate::db::dir_key(&root2).unwrap();
        let rows1 = crate::db::channel_alias_list(&db, &key1).unwrap();
        assert_eq!(rows1.len(), 1);
        assert_eq!(rows1[0].0, "shared-id");
        assert_eq!(rows1[0].1, first);
        assert!(crate::db::channel_alias_list(&db, &key2).unwrap().is_empty());

        let mut other_root = Sorter::new_with_db(&root2, &db, Vec::new());
        let other_folder = other_root.channel_folder_in(
            &json!({
                "channel_id": "shared-id",
                "channel": "Other Channel"
            }),
            Some(&db),
        );
        assert_eq!(other_folder, "Other Channel");
        let key2 = crate::db::dir_key(&root2).unwrap();
        let rows2 = crate::db::channel_alias_list(&db, &key2).unwrap();
        assert_eq!(rows2, vec![("shared-id".to_string(), other_folder)]);
        assert_eq!(
            crate::db::channel_alias_folder(&db, &key1, "shared-id")
                .unwrap()
                .as_deref(),
            Some(first.as_str())
        );

        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn ids() {
        assert_eq!(
            video_id_in_name("ALKAREN [vnFS2RaAeGc].mkv").as_deref(),
            Some("vnFS2RaAeGc")
        );
        assert_eq!(
            video_id_in_name("[x] a [jNQXAC9IVRw]_edit.mp4").as_deref(),
            Some("jNQXAC9IVRw")
        );
        assert_eq!(video_id_in_name("no id.mkv"), None);
        assert!(
            same_stem("Blue Lies.mkv", "Blue Lies")
                && same_stem("blue lies.ru.srt", "Blue Lies")
                && same_stem("Blue Lies_edit.mp4", "Blue Lies")
        );
        assert!(
            !same_stem("Blue Lies (2).mkv", "Blue Lies")
                && !same_stem("Blue Lies 2.mkv", "Blue Lies")
        );
        assert!(is_media("a.MKV") && !is_media("a.jpg"));
    }
}
