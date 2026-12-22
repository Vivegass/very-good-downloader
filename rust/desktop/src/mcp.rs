//! Desktop capability boundary. No Player dependency or generic IPC forwarding.
use crate::{
    appinfo, ipc,
    queue::{Queue, State},
    settings::{JobOpts, MusicFileFormat, MusicPreset},
};
use serde_json::{json, Value as V};
use std::{
    fs,
    sync::mpsc,
    time::{Duration, Instant},
};
pub type Result<T> = std::result::Result<T, &'static str>;

#[derive(serde::Serialize, serde::Deserialize, Clone, Default)]
#[serde(default)]
pub struct Policy {
    #[cfg(debug_assertions)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub test_port: Option<u16>,
    pub enabled: bool,
    pub search: bool,
    pub download: bool,
    pub control: bool,
    pub history: bool,
    pub auto_batch: bool,
    key: String,
}
impl Policy {
    pub fn load() -> Self {
        fs::read(appinfo::data_dir().join("mcp.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }
    pub fn save(&mut self) -> std::io::Result<()> {
        let dir = appinfo::data_dir();
        fs::create_dir_all(&dir)?;
        self.key = hex::encode(rand::random::<[u8; 32]>());
        let tmp = dir.join("mcp.json.tmp");
        fs::write(&tmp, serde_json::to_vec(self)?)?;
        fs::rename(tmp, dir.join("mcp.json"))
    }
    pub fn token(&self) -> Result<&str> {
        if self.enabled && self.key.len() == 64 && self.key.bytes().all(|b| b.is_ascii_hexdigit()) {
            Ok(&self.key)
        } else {
            Err("mcp_disabled")
        }
    }
}

pub fn video_url(url: &str) -> Result<String> {
    let id = [
        "https://www.youtube.com/watch?v=",
        "https://youtube.com/watch?v=",
        "https://youtu.be/",
        "https://www.youtube.com/shorts/",
        "https://music.youtube.com/watch?v=",
    ]
    .iter()
    .find_map(|p| url.strip_prefix(p))
    .ok_or("youtube_url_required")?
    .split(['&', '?', '#'])
    .next()
    .unwrap_or("");
    if id.len() != 11
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
    {
        return Err("invalid_video_id");
    }
    Ok(format!("https://www.youtube.com/watch?v={id}"))
}

fn music_url(url: &str) -> Result<(String, bool)> {
    let path = url
        .strip_prefix("https://www.deezer.com/")
        .or_else(|| url.strip_prefix("https://deezer.com/"))
        .ok_or("deezer_url_required")?;
    let (kind, id) = path.split_once('/').ok_or("invalid_music_url")?;
    if !matches!(kind, "track" | "album" | "artist")
        || !id.bytes().all(|b| b.is_ascii_digit())
        || id.parse::<i64>().unwrap_or(0) <= 0
    {
        return Err("invalid_music_url");
    }
    Ok((
        format!("https://www.deezer.com/{kind}/{id}"),
        kind != "track",
    ))
}

#[derive(Debug)]
enum Action {
    Add(Vec<String>, JobOpts, bool),
    List(bool, usize, usize),
    Status(u64),
    Cancel(u64),
    Retry(u64),
}
impl Action {
    fn parse(call: &V, p: &Policy) -> Result<Self> {
        let a = &call["arguments"];
        let id = || a["id"].as_u64().ok_or("invalid_id");
        let name = call["name"].as_str().ok_or("missing_name")?;
        match name {
            "get_status" if p.download || p.control || p.history => Ok(Self::Status(id()?)),
            "get_queue" | "get_history"
                if (name == "get_queue" && p.control) || (name == "get_history" && p.history) =>
            {
                Ok(Self::List(
                    name == "get_history",
                    a["offset"].as_u64().unwrap_or(0) as usize,
                    a["limit"].as_u64().unwrap_or(50).min(100) as usize,
                ))
            }
            "cancel_download" if p.control => Ok(Self::Cancel(id()?)),
            "retry_download" if p.control && p.download => Ok(Self::Retry(id()?)),
            "download_video" | "download_audio" | "download_music" | "download_batch"
                if p.download =>
            {
                let kind = match name {
                    "download_batch" => a["kind"].as_str().ok_or("missing_kind")?,
                    _ => &name[9..],
                };
                let mut opts = JobOpts::default();
                let fmt = a["format"].as_str().unwrap_or("auto");
                match kind {
                    "video" => {
                        if let Some(h) = a["quality"].as_str() {
                            let height = match h {
                                "best" => 0,
                                "2160p" => 2160,
                                "1440p" => 1440,
                                "1080p" => 1080,
                                "720p" => 720,
                                "480p" => 480,
                                _ => return Err("invalid_quality"),
                            };
                            opts.over.insert("max_height".into(), json!(height));
                        }
                        match fmt {
                            "auto" => (),
                            "mp4" => {
                                opts.over.insert("edit".into(), json!("h264"));
                                opts.over.insert("edit_replace".into(), json!(true));
                            }
                            _ => return Err("invalid_format"),
                        }
                    }
                    "audio" | "music" => {
                        opts.audio_only = kind == "audio";
                        if kind == "music" {
                            opts.music_preset = match a["quality"].as_str() {
                                None => None,
                                Some("high") => Some(MusicPreset::High),
                                Some("medium") => Some(MusicPreset::Medium),
                                Some("hi_res") => Some(MusicPreset::HiRes),
                                _ => return Err("invalid_quality"),
                            };
                        } else if !a["quality"].is_null() {
                            return Err("invalid_quality");
                        }
                        opts.music_file_format = match fmt {
                            "auto" => None,
                            "flac" => Some(MusicFileFormat::Flac),
                            "mp3" => Some(MusicFileFormat::Mp3),
                            "opus" => Some(MusicFileFormat::Opus),
                            _ => return Err("invalid_format"),
                        };
                    }
                    _ => return Err("invalid_kind"),
                }
                opts.over.insert("playlist".into(), json!(false));
                let raw = if name == "download_batch" {
                    a["urls"].as_array().ok_or("invalid_urls")?.as_slice()
                } else {
                    std::slice::from_ref(&a["url"])
                };
                if !(1..=20).contains(&raw.len()) {
                    return Err("invalid_batch_size");
                }
                let mut bulk = raw.len() > 1;
                let mut urls = vec![];
                for value in raw {
                    let url = value.as_str().ok_or("invalid_url")?;
                    let url = if kind == "music" {
                        let (u, multi) = music_url(url)?;
                        bulk |= multi;
                        u
                    } else {
                        video_url(url)?
                    };
                    if !urls.contains(&url) {
                        urls.push(url)
                    }
                }
                Ok(Self::Add(urls, opts, bulk && !p.auto_batch))
            }
            _ => Err("permission_denied"),
        }
    }
    fn run(self, q: &mut Queue) -> Result<V> {
        // GUI ids restart at 1. Issue opaque session handles so stale client
        // references cannot cancel a different job after a restart.
        use std::hash::{BuildHasher, RandomState};
        static SESSION: std::sync::LazyLock<RandomState> =
            std::sync::LazyLock::new(RandomState::new);
        let handle = |id: u64| 1 + (SESSION.hash_one(id) & ((1u64 << 52) - 1));
        let lookup = |reference: u64| {
            q.jobs
                .iter()
                .find(|j| handle(j.id) == reference)
                .map(|j| j.id)
                .ok_or("unknown_job")
        };
        let summary = |j: &crate::queue::Job| {
            // Never forward raw job URLs, free-form errors or local file paths.
            let source = video_url(&j.url)
                .ok()
                .or_else(|| music_url(&j.url).ok().map(|x| x.0));
            json!({"id":handle(j.id),"state":format!("{:?}",j.state).to_lowercase(),
                "percent":j.percent,"files":j.files.len(),"source":source})
        };
        match self {
            Self::Add(urls, opts, _) => {
                let ids = urls
                    .into_iter()
                    .map(|u| handle(q.add(u, opts.clone(), None, None)))
                    .collect::<Vec<_>>();
                q.start();
                Ok(json!({"ids":ids}))
            }
            Self::List(history, offset, limit) => {
                let rows = q
                    .jobs
                    .iter()
                    .rev()
                    .filter(|j| j.state.is_active() != history)
                    .skip(offset)
                    .take(limit)
                    .map(summary)
                    .collect::<Vec<_>>();
                Ok(json!({"jobs":rows}))
            }
            Self::Status(id) => q.job(lookup(id)?).map(summary).ok_or("unknown_job"),
            Self::Cancel(reference) => {
                let id = lookup(reference)?;
                if !q.job(id).is_some_and(|j| j.state.is_active()) {
                    return Err("not_active");
                }
                q.cancel(id);
                Ok(json!({"cancel_requested":reference}))
            }
            Self::Retry(reference) => {
                let id = lookup(reference)?;
                if !q
                    .job(id)
                    .is_some_and(|j| matches!(j.state, State::Error | State::Cancelled))
                {
                    return Err("not_retryable");
                }
                q.retry(id);
                Ok(json!({"retry_requested":reference}))
            }
        }
    }
}

pub fn confirmation(call: &V, p: &Policy) -> Result<Option<String>> {
    Ok(match Action::parse(call, p)? {
        Action::Add(urls, _, true) => Some(urls.join("\n")),
        _ => None,
    })
}

#[derive(Clone)]
pub struct Request {
    call: V,
    key: String,
    deadline: Instant,
    reply: mpsc::Sender<Result<V>>,
}
impl std::fmt::Debug for Request {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("McpRequest")
    }
}
impl PartialEq for Request {
    fn eq(&self, other: &Self) -> bool {
        self.deadline == other.deadline && self.call == other.call
    }
}
impl Request {
    pub fn apply(self, q: &mut Queue) -> bool {
        let result = (|| {
            let p = Policy::load();
            if Instant::now() >= self.deadline || p.token()? != self.key {
                return Err("expired");
            }
            Action::parse(&self.call, &p)?.run(q)
        })();
        let changed = result.as_ref().is_ok_and(|v| {
            v.get("ids").is_some()
                || v.get("cancel_requested").is_some()
                || v.get("retry_requested").is_some()
        });
        let _ = self.reply.send(result);
        changed
    }
}

pub fn dispatch(key: Option<&str>, body: &[u8], send: &dyn Fn(ipc::Incoming) -> bool) -> Result<V> {
    let key = key.ok_or("denied")?;
    let policy = Policy::load();
    if policy.token()? != key {
        return Err("denied");
    }
    let call = serde_json::from_slice(body).map_err(|_| "invalid_json")?;
    Action::parse(&call, &policy)?;
    let (tx, rx) = mpsc::channel();
    let timeout = Duration::from_secs(5);
    if !send(ipc::Incoming::Mcp(Request {
        key: key.into(),
        call,
        deadline: Instant::now() + timeout,
        reply: tx,
    })) {
        return Err("offline");
    }
    rx.recv_timeout(timeout).map_err(|_| "queue_timeout")?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mcp_queue_views_hide_secrets() {
        let mut q = Queue::new(Default::default(), std::sync::Arc::new(|_| {}));
        q.add(
            "https://example.org/?token=secret".into(),
            Default::default(),
            None,
            None,
        );
        let active = Action::List(false, 0, 10).run(&mut q).unwrap();
        let id = active["jobs"][0]["id"].as_u64().unwrap();
        assert_eq!(Action::Status(id).run(&mut q).unwrap()["state"], "queued");
        assert!(Action::Status(0).run(&mut q).is_err());
        assert!(!active.to_string().contains("secret"));
        assert!(Action::Retry(id).run(&mut q).is_err());
        q.jobs[0].state = State::Error;
        q.jobs[0].error = "secret".into();
        let history = Action::List(true, 0, 10).run(&mut q).unwrap();
        assert_eq!(history["jobs"][0]["state"], "error");
        assert!(!history.to_string().contains("secret"));
        assert!(Action::Cancel(id).run(&mut q).is_err());
    }

    #[test]
    fn mcp_audio_and_catalog_routing() {
        let p = Policy {
            download: true,
            ..Default::default()
        };
        for (kind, url) in [
            ("audio", "https://youtu.be/abcdefghijk?list=x"),
            ("music", "https://www.deezer.com/album/123"),
        ] {
            let call =
                json!({"name":format!("download_{kind}"),"arguments":{"url":url,"format":"opus"}});
            let Action::Add(urls, opts, bulk) = Action::parse(&call, &p).unwrap() else {
                panic!()
            };
            assert_eq!(bulk, kind == "music");
            assert_eq!(crate::music::is_music_url(&urls[0]), bulk);
            assert_eq!(opts.audio_only, !bulk);
            assert_eq!(opts.music_file_format, Some(MusicFileFormat::Opus));
            assert!(!urls[0].contains("list="));
        }
    }
    #[test]
    fn mcp_permissions_batch_and_overrides() {
        let mut p = Policy::default();
        let mut c = json!({"name":"download_batch","arguments":{"kind":"video","urls":["https://youtu.be/abcdefghijk","https://youtu.be/01234567890"],"quality":"720p","format":"mp4","out_dir":"bad"}});
        assert!(confirmation(&c, &p).is_err());
        p.download = true;
        assert!(confirmation(&c, &p).unwrap().is_some());
        let Action::Add(_, opts, _) = Action::parse(&c, &p).unwrap() else {
            panic!()
        };
        assert_eq!(opts.over["max_height"], 720);
        assert!(!opts.over.contains_key("out_dir"));
        c["arguments"]["urls"][1] = json!("https://127.0.0.1/");
        assert!(Action::parse(&c, &p).is_err());
        assert!(video_url("https://www.youtube.com.evil/watch?v=abcdefghijk").is_err());
        assert!(music_url("https://deezer.com/album/42").unwrap().1);
        assert!(
            Action::parse(&json!({"name":"cancel_download","arguments":{"id":1}}), &p).is_err()
        );
    }
}
