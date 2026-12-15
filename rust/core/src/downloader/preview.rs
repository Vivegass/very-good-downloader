//! Metadata only. The standalone downloader performs its login retry separately.
use super::{CancelHandle, kill_tree};
use crate::appinfo::command;
use serde_json::Value;
use std::{
    io::Read,
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

pub(super) const LIST_ARGS: [&str; 2] = ["-J", "--flat-playlist"];

#[derive(Debug)]
pub enum Error {
    Cancelled,
    Timeout,
    Unavailable,
    Limit,
}
#[derive(Debug)]
pub struct List {
    pub id: Option<String>,
    pub title: Option<String>,
    pub total: Option<u64>,
    pub partial: bool,
    pub entries: Vec<Option<Item>>,
}
#[derive(Debug)]
pub struct Item {
    pub id: String,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub slug: Option<String>,
    pub duration_ms: Option<u64>,
    pub isrc: Option<String>,
}

fn numeric(v: &Value) -> Option<String> {
    let s = v
        .as_u64()
        .map(|n| n.to_string())
        .or_else(|| v.as_str().map(str::to_owned))?;
    (!s.is_empty() && s.len() <= 32 && s.bytes().all(|b| b.is_ascii_digit())).then_some(s)
}

fn parse(info: Value) -> Result<List, Error> {
    let rows = info["entries"].as_array().ok_or(Error::Unavailable)?;
    let total = info["playlist_count"]
        .as_u64()
        .or(info["n_entries"].as_u64());
    let mut entries = Vec::new();
    for row in rows {
        if let Some(index) = row["playlist_index"].as_u64() {
            if index > 20000 {
                return Err(Error::Limit);
            }
            while entries.len() + 1 < index as usize {
                entries.push(None)
            }
        }
        if entries.len() >= 20000 {
            return Err(Error::Limit);
        }
        entries.push(numeric(&row["id"]).map(|id| {
            let text = |key: &str| {
                row[key]
                    .as_str()
                    .filter(|s| !s.trim().is_empty())
                    .map(str::to_owned)
            };
            let slug = row["url"]
                .as_str()
                .and_then(|u| u.strip_prefix("https://soundcloud.com/"))
                .and_then(|p| p.split(['?', '#']).next())
                .and_then(|p| p.split_once('/'))
                .map(|(_, s)| s)
                .filter(|s| {
                    !s.is_empty()
                        && s.bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
                })
                .map(str::to_owned);
            Item {
                id,
                slug,
                title: text("track").or_else(|| text("title")),
                artist: text("artist")
                    .or_else(|| text("uploader"))
                    .or_else(|| text("album_artist")),
                duration_ms: row["duration"]
                    .as_f64()
                    .filter(|x| *x > 0.)
                    .map(|x| (x * 1000.).round() as u64),
                isrc: text("isrc"),
            }
        }));
    }
    Ok(List {
        id: numeric(&info["id"]),
        title: info["title"].as_str().map(str::to_owned),
        total,
        partial: total.is_some_and(|n| n != entries.len() as u64)
            || entries.iter().any(Option::is_none),
        entries,
    })
}

/// Caller supplies a validated, public SoundCloud set URL (the flat-list branch of resolve).
pub fn soundcloud(tool: &Path, url: &str, cancel: &CancelHandle) -> Result<List, Error> {
    run(command(tool), url, cancel)
}

fn run(mut cmd: Command, url: &str, cancel: &CancelHandle) -> Result<List, Error> {
    const LIMIT: u64 = 32 * 1024 * 1024;
    if cancel.is_cancelled() {
        return Err(Error::Cancelled);
    }
    let deadline = Instant::now() + Duration::from_secs(60);
    let mut child = cmd
        .args(LIST_ARGS)
        .args([
            "--skip-download",
            "--ignore-config",
            "--no-plugin-dirs",
            "--no-cache-dir",
            "--no-update",
            "--socket-timeout",
            "10",
            "--retries",
            "1",
            "--playlist-end",
            "20001",
            "--",
            url,
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|_| Error::Unavailable)?;
    let pipe = child.stdout.take().unwrap();
    let (send, recv) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let result = pipe.take(LIMIT + 1).read_to_end(&mut bytes).map(|_| bytes);
        let _ = send.send(result);
    });
    let mut data = None;
    let error = loop {
        if cancel.is_cancelled() {
            break Error::Cancelled;
        }
        if Instant::now() >= deadline {
            break Error::Timeout;
        }
        if data.is_none() {
            match recv.try_recv() {
                Ok(Ok(bytes)) if bytes.len() as u64 > LIMIT => break Error::Limit,
                Ok(Ok(bytes)) => data = Some(bytes),
                Err(std::sync::mpsc::TryRecvError::Empty) => (),
                _ => break Error::Unavailable,
            }
        }
        if let Some(bytes) = &data {
            match child.try_wait() {
                Ok(Some(status)) if status.success() => {
                    return parse(serde_json::from_slice(bytes).map_err(|_| Error::Unavailable)?);
                }
                Ok(Some(_)) => return Err(Error::Unavailable),
                Err(_) => break Error::Unavailable,
                Ok(None) => (),
            }
        }
        std::thread::sleep(Duration::from_millis(30));
    };
    kill_tree(child.id());
    let _ = child.kill();
    let _ = child.wait();
    Err(error)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn music_preview_gaps() {
        let p=parse(serde_json::json!({"playlist_count":4,"entries":[{"id":"1","title":"A"},null,{"id":3,"title":"C"}]})).unwrap();
        assert!(p.partial);
        assert_eq!(p.entries.len(), 3);
        assert!(p.entries[1].is_none());
        assert_eq!(p.entries[2].as_ref().unwrap().id, "3");
    }
    #[cfg(windows)]
    #[test]
    fn music_preview_only_list() {
        let url = "https://soundcloud.com/test/sets/sample";
        assert!(crate::music::resolve(url, &Default::default(), &|_| {}).is_none());
        let mut stub = command("powershell.exe");
        stub.args(["-NoProfile","-NonInteractive","-Command",r#"$s=[Environment]::CommandLine; if(!$s.EndsWith('-- '+ 'https://soundcloud.com/test/sets/sample') -or !$s.Contains('-J --flat-playlist --skip-download')){exit 2}; '{"entries":[{"id":"7"}]}' ; #"#]);
        assert_eq!(
            run(stub, url, &CancelHandle::default())
                .unwrap()
                .entries
                .len(),
            1
        );
    }
    #[cfg(windows)]
    #[test]
    fn music_preview_cancel() {
        let token = CancelHandle::default();
        let stop = token.clone();
        let mut stub = command("powershell.exe");
        stub.args(["-NoProfile", "-Command", "Start-Sleep 30; #"]);
        let start = Instant::now();
        let worker = std::thread::spawn(move || run(stub, "test", &token));
        std::thread::sleep(Duration::from_millis(300));
        stop.cancel();
        assert!(matches!(worker.join().unwrap(), Err(Error::Cancelled)));
        assert!(start.elapsed() < Duration::from_secs(6));
    }
}
