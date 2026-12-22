//! Metadata only. The standalone downloader performs its login retry separately.
use super::{CancelHandle, MusicStep, kill_tree, music_step_remaining};
use crate::appinfo::command;
use crate::music::{self, Track, YandexCollection};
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
    let single = info.get("entries").is_none()
        && info["extractor_key"] == "Soundcloud"
        && numeric(&info["id"]).is_some();
    let (rows, total) = if single {
        (std::slice::from_ref(&info), Some(1))
    } else {
        (
            info["entries"].as_array().ok_or(Error::Unavailable)?.as_slice(),
            info["playlist_count"].as_u64().or(info["n_entries"].as_u64()),
        )
    };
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
        id: numeric(&info["id"]).map(|id| if single { format!("track-{id}") } else { id }),
        title: info["title"].as_str().map(str::to_owned),
        total,
        partial: total.is_some_and(|n| n != entries.len() as u64)
            || entries.iter().any(Option::is_none),
        entries,
    })
}

/// Caller supplies a validated public SoundCloud track or set URL.
pub fn soundcloud(tool: &Path, url: &str, cancel: &CancelHandle) -> Result<List, Error> {
    run(command(tool), url, cancel)
}

#[derive(Debug, PartialEq, Eq)]
pub enum YandexError {
    Invalid,
    Cancelled,
    Timeout,
    Limit,
    Access,
    Region,
    RateLimited,
    Unavailable,
}

pub struct YandexPreview {
    pub id: String,
    pub name: String,
    pub album: bool,
    pub total: Option<u64>,
    pub entries: Vec<Option<YandexItem>>,
}

pub struct YandexItem {
    pub id: String,
    pub title: String,
    pub artists: Vec<String>,
    pub album: Option<String>,
    pub duration_ms: Option<u64>,
}

fn positive_id(value: &str) -> bool {
    value.bytes().all(|b| b.is_ascii_digit())
        && value.parse::<u64>().is_ok_and(|id| id > 0)
}

fn valid_yandex_owner(user: &str) -> bool {
    !user.is_empty() && user.len() <= 128
        && user.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
        && user.bytes().any(|b| b.is_ascii_alphanumeric())
}

fn playlist_id(value: &str) -> bool {
    let uuid = match value.split_once('.') {
        Some((prefix, uuid)) if prefix.len() == 2 && prefix.bytes().all(|b| b.is_ascii_lowercase()) => uuid,
        Some(_) => return false,
        None => value,
    };
    uuid.split('-').map(str::len).eq([8, 4, 4, 4, 12])
        && uuid.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
}

/// Read a canonical path, with the exact same API routes as the standalone VGD.
/// Credentials, if present, come from the already initialized VGD profile.
pub fn yandex(path: &str, cancel: &CancelHandle) -> Result<YandexPreview, YandexError> {
    let parts: Vec<_> = path.split('/').collect();
    let target = match parts.as_slice() {
        ["track", id] if positive_id(id) => YandexCollection::Track(id),
        ["album", album, "track", id] if positive_id(album) && positive_id(id) => {
            YandexCollection::Track(id)
        }
        ["album", id] if positive_id(id) => YandexCollection::Album(id),
        ["playlist" | "playlists", id] if playlist_id(id) => YandexCollection::Playlist(id),
        ["users", user, "playlists", kind]
            if valid_yandex_owner(user) && positive_id(kind) =>
        {
            YandexCollection::UserPlaylist(user, kind)
        }
        _ => return Err(YandexError::Invalid),
    };
    if cancel.is_cancelled() {
        return Err(YandexError::Cancelled);
    }
    let _step = MusicStep::new(cancel, Duration::from_secs(16));
    let mut request = crate::http::get(&target.endpoint())
        .connect_timeout(5)
        .timeout(16)
        .no_follow();
    if let Some(token) = crate::yandex_acc::token() {
        request = request.header("Authorization", &format!("OAuth {token}"));
    }
    let response = request.send_limited(16 * 1024 * 1024);
    if cancel.is_cancelled() {
        return Err(YandexError::Cancelled);
    }
    let response = response.map_err(|_| {
        if music_step_remaining().is_some_and(|budget| budget.is_zero()) {
            YandexError::Timeout
        } else {
            YandexError::Unavailable
        }
    })?;
    yandex_response(target, response.status, &response.body)
}

// A public background source must never inherit the signed-in VGD profile.
// Do not forward challenge data, links, cookies or the raw body to callers.
#[doc(hidden)]
pub enum YandexFeedResponse {
    Page(YandexPreview),
    Challenge,
    RateLimited { retry_after: Option<String> },
}

#[doc(hidden)]
pub fn yandex_public_feed(
    path: &str,
    cancel: &CancelHandle,
) -> Result<YandexFeedResponse, YandexError> {
    let parts: Vec<_> = path.split('/').collect();
    let ["users", user, "playlists", kind] = parts.as_slice() else {
        return Err(YandexError::Invalid);
    };
    if !valid_yandex_owner(user) || !positive_id(kind) {
        return Err(YandexError::Invalid);
    }
    if cancel.is_cancelled() {
        return Err(YandexError::Cancelled);
    }
    let target = YandexCollection::UserPlaylist(user, kind);
    yandex_feed_get(target, None, cancel)
}

#[doc(hidden)]
pub fn yandex_owned_feed(
    path: &str,
    oauth: &str,
    cancel: &CancelHandle,
) -> Result<YandexFeedResponse, YandexError> {
    yandex_owned_feed_with(path, oauth, cancel, |target, authorization| {
        yandex_feed_get(target, Some(authorization), cancel)
    })
}

// Keep the exact already-proved credential for this request. Do not reread
// the profile, fall back to anonymous reads, or follow a provider redirect.
fn yandex_owned_feed_with<T>(
    path: &str,
    oauth: &str,
    cancel: &CancelHandle,
    get: impl FnOnce(YandexCollection<'_>, &str) -> Result<T, YandexError>,
) -> Result<T, YandexError> {
    let mut parts = path.split('/');
    let (Some("users"), Some(user), Some("playlists"), Some(kind), None) =
        (parts.next(), parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(YandexError::Invalid);
    };
    if !positive_id(user) || !positive_id(kind) || user.starts_with('0') || kind.starts_with('0')
        || oauth.is_empty() || oauth.len() > 4096 || !oauth.bytes().all(|b| b.is_ascii_graphic())
    {
        return Err(YandexError::Invalid);
    }
    if cancel.is_cancelled() {
        return Err(YandexError::Cancelled);
    }
    get(YandexCollection::UserPlaylist(user, kind), &format!("OAuth {oauth}"))
}

fn yandex_feed_get(
    target: YandexCollection<'_>,
    authorization: Option<&str>,
    cancel: &CancelHandle,
) -> Result<YandexFeedResponse, YandexError> {
    let _step = MusicStep::new(cancel, Duration::from_secs(16));
    let mut request = crate::http::get(&target.endpoint())
        .connect_timeout(5)
        .timeout(16)
        .no_follow();
    if let Some(authorization) = authorization {
        request = request.header("Authorization", authorization);
    }
    let response = request.send_feed_once(16 * 1024 * 1024);
    if cancel.is_cancelled() {
        return Err(YandexError::Cancelled);
    }
    let (response, retry_after) = response.map_err(|_| {
        if music_step_remaining().is_some_and(|budget| budget.is_zero()) {
            YandexError::Timeout
        } else {
            YandexError::Unavailable
        }
    })?;
    yandex_feed_response(target, response.status, &response.body, retry_after, authorization.is_some())
}

fn yandex_feed_response(
    target: YandexCollection<'_>,
    status: u16,
    body: &[u8],
    retry_after: Option<String>,
    require_owner: bool,
) -> Result<YandexFeedResponse, YandexError> {
    if status == 429 {
        return Ok(YandexFeedResponse::RateLimited { retry_after });
    }
    if matches!(status, 200 | 403) {
        if let Ok(value) = serde_json::from_slice::<Value>(body) {
            if yandex_challenge(&value) {
                return Ok(YandexFeedResponse::Challenge);
            }
            if status == 200 {
                if require_owner {
                    let YandexCollection::UserPlaylist(owner, kind) = target else {
                        return Err(YandexError::Invalid);
                    };
                    let id_matches = |field:&Value, expected:&str| {
                        field.as_str().is_some_and(|value| value == expected)
                            || field.as_u64().is_some_and(|value| value.to_string() == expected)
                    };
                    let result = &value["result"];
                    if !id_matches(&result["owner"]["uid"], owner) || !id_matches(&result["kind"], kind) {
                        return Err(YandexError::Access);
                    }
                }
                return yandex_payload(target, &value, require_owner).map(YandexFeedResponse::Page);
            }
        }
        if status == 200 {
            return Err(YandexError::Unavailable);
        }
    }
    yandex_response(target, status, body).map(YandexFeedResponse::Page)
}

fn yandex_challenge(payload: &Value) -> bool {
    fn has_value(value: &Value) -> bool {
        value.as_object().is_some()
            || value.as_str().is_some_and(|s| !s.trim().is_empty())
            || value.as_bool() == Some(true)
    }
    [payload, &payload["error"], &payload["result"]].iter().any(|value| {
        ["captcha", "captcha_sid", "captcha_img"].iter().any(|key| has_value(&value[*key]))
            || ["code", "error"].iter().any(|key| {
                matches!(value[*key].as_str(), Some("captcha-required" | "captcha_required" | "captcha"))
            })
    })
}

fn yandex_response(
    target: YandexCollection<'_>,
    status: u16,
    body: &[u8],
) -> Result<YandexPreview, YandexError> {
    match status {
        200 => {}
        401 | 403 => return Err(YandexError::Access),
        451 => return Err(YandexError::Region),
        429 => return Err(YandexError::RateLimited),
        _ => return Err(YandexError::Unavailable),
    }
    let payload: Value = serde_json::from_slice(body).map_err(|_| YandexError::Unavailable)?;
    yandex_payload(target, &payload, false)
}

fn yandex_payload(target: YandexCollection<'_>, payload: &Value, allow_unavailable:bool) -> Result<YandexPreview, YandexError> {
    let result = &payload["result"];
    let rows = target.rows(result).ok_or(YandexError::Unavailable)?;
    if rows.len() > 20_000 {
        return Err(YandexError::Limit);
    }
    let entries: Vec<_> = rows.into_iter().map(|row| {
        let track = music::yandex_track(row)?;
        let id = track.key.strip_prefix("yandex:")?;
        if !positive_id(id)
            || row["available"] == false
            || row["title"].as_str().is_none_or(|title| title.trim().is_empty())
        {
            return None;
        }
        Some(YandexItem {
            id: id.into(),
            title: track.title,
            artists: music::yandex_artists(row),
            album: (!track.album.is_empty()).then_some(track.album),
            duration_ms: row["durationMs"].as_u64().filter(|ms| (1..=86_400_000).contains(ms)),
        })
    }).collect();
    if !allow_unavailable && entries.iter().all(Option::is_none) {
        return Err(YandexError::Unavailable);
    }
    let id = match target {
        YandexCollection::Track(id) => {
            let [Some(track)] = entries.as_slice() else {
                return Err(YandexError::Unavailable);
            };
            if id != track.id {
                return Err(YandexError::Unavailable);
            }
            let name = Track {
                artist: track.artists.join(", "),
                title: track.title.clone(),
                ..Track::default()
            }.display();
            return Ok(YandexPreview { id: format!("track-{id}"), name, album: false, total: Some(1), entries });
        }
        YandexCollection::Album(id) => format!("album-{id}"),
        YandexCollection::UserPlaylist(owner, kind) => format!("playlist-{owner}:{kind}"),
        YandexCollection::Playlist(id) => format!("playlist-{id}"),
    };
    let name = result["title"].as_str().filter(|value| !value.trim().is_empty())
        .ok_or(YandexError::Unavailable)?;
    Ok(YandexPreview {
        id,
        name: name.into(),
        album: matches!(target, YandexCollection::Album(_)),
        total: result["trackCount"].as_u64(),
        entries,
    })
}

fn run(mut cmd: Command, url: &str, cancel: &CancelHandle) -> Result<List, Error> {
    cmd.args(LIST_ARGS);
    parse(read_metadata(cmd, url, cancel)?)
}

/// Read-only yt-dlp lookup. Only return public metadata, never signed stream URLs.
pub fn youtube_metadata(tool: &Path, target: &str, cancel: &CancelHandle) -> Result<Value, Error> {
    let mut cmd = command(tool);
    cmd.arg("-J");
    if target.starts_with("ytsearch") {
        cmd.arg("--flat-playlist");
    } else {
        cmd.arg("--no-playlist");
    }
    let info = read_metadata(cmd, target, cancel)?;
    Ok(public_metadata(&info))
}

fn public_metadata(info: &Value) -> Value {
    use serde_json::json;
    let item = |v: &Value| {
        let id = v["id"].as_str()?;
        if id.len()!=11 || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b)) {
            return None;
        }
        Some(json!({"url":format!("https://www.youtube.com/watch?v={id}"),
            "title":v["title"].as_str(),"channel":v["channel"].as_str().or(v["uploader"].as_str()),
            "duration":v["duration"].as_f64(),"upload_date":v["upload_date"].as_str(),
            "thumbnail":format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg")}))
    };
    if let Some(entries) = info["entries"].as_array() {
        return json!({"videos":entries.iter().filter_map(item).take(20).collect::<Vec<_>>()});
    }
    let formats = info["formats"].as_array().into_iter().flatten().map(|f|
        json!({"ext":f["ext"].as_str(),"height":f["height"].as_u64(),"fps":f["fps"].as_f64(),
            "audio":f["acodec"].as_str(),"video":f["vcodec"].as_str()})).take(250).collect::<Vec<_>>();
    json!({"video":item(info),"formats":formats})
}

#[test]
fn mcp_public_metadata() {
    let result=public_metadata(&serde_json::json!({"id":"abcdefghijk","formats":[{"height":720,"url":"secret"}],"cookies":"secret"}));
    assert_eq!(result["formats"][0]["height"],720);
    assert!(!result.to_string().contains("secret"));
}

fn read_metadata(mut cmd: Command, url: &str, cancel: &CancelHandle) -> Result<Value, Error> {
    const LIMIT: u64 = 32 * 1024 * 1024;
    if cancel.is_cancelled() {
        return Err(Error::Cancelled);
    }
    let deadline = Instant::now() + Duration::from_secs(60);
    let mut child = cmd
        .args([
            "--skip-download",
            "--ignore-config",
            "--no-plugin-dirs",
            // Keep yt-dlp's public extractor cache (SoundCloud client metadata).
            // Forcing a fresh web bootstrap breaks even accessible public sets.
            "--no-cookies",
            "--no-cookies-from-browser",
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
                    return serde_json::from_slice(bytes).map_err(|_| Error::Unavailable);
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
    #[test]
    fn music_preview_yandex_positions_discs_and_exact_metadata() {
        let track = serde_json::json!({
            "id": "42", "title": "Song", "version": "Live", "durationMs": 123456,
            "artists": [{"name": "One, Two"}, {"name": "Three"}]
        });
        let playlist = serde_json::json!({"result":{
            "title": "Mix", "trackCount": 4,
            "tracks": [{"track": track}, {"track": null}, {"track": track}]
        }});
        for target in [
            YandexCollection::UserPlaylist("listener", "3"),
            YandexCollection::Playlist("12345678-1234-1234-1234-123456789abc"),
        ] {
            let list = yandex_response(target, 200, &serde_json::to_vec(&playlist).unwrap()).unwrap();
            assert_eq!(list.total, Some(4));
            assert_eq!(list.entries.len(), 3);
            assert!(list.entries[1].is_none());
            for entry in [&list.entries[0], &list.entries[2]] {
                let entry = entry.as_ref().unwrap();
                assert_eq!(entry.id, "42");
                assert_eq!(entry.title, "Song (Live)");
                assert_eq!(entry.artists, ["One, Two", "Three"]);
                assert_eq!(entry.duration_ms, Some(123456));
            }
        }
        let album = serde_json::json!({"result":{"title": "Album", "trackCount": 3,
            "volumes": [[track, {"id": 13, "title": "Missing", "available": false}], [track]]}});
        let list = yandex_response(YandexCollection::Album("5"), 200, &serde_json::to_vec(&album).unwrap()).unwrap();
        assert!(list.album);
        assert_eq!(list.total, Some(3));
        assert!(list.entries[1].is_none());
        assert_eq!(list.entries[2].as_ref().unwrap().id, "42");
        let single = serde_json::json!({"result":[track]});
        let body = serde_json::to_vec(&single).unwrap();
        assert_eq!(yandex_response(YandexCollection::Track("42"), 200, &body).unwrap().total, Some(1));
        assert!(matches!(yandex_response(YandexCollection::Track("99"), 200, &body), Err(YandexError::Unavailable)));
    }

    #[test]
    fn music_preview_yandex_owned_transport_pins_canonical_route_and_credential() {
        let view=yandex_owned_feed_with("users/41/playlists/7","fixture",&CancelHandle::default(),
            |target,authorization| {
                assert_eq!(target.endpoint(),"https://api.music.yandex.net/users/41/playlists/7?rich-tracks=true");
                assert_eq!(authorization,"OAuth fixture");
                {
                    let wrong=br#"{"result":{"owner":{"uid":42},"kind":7,"title":"List","trackCount":0,"tracks":[]}}"#;
                    assert!(matches!(yandex_feed_response(target,200,wrong,None,true),Err(YandexError::Access)));
                    let good=br#"{"result":{"owner":{"uid":41},"kind":7,"title":"List","trackCount":0,"tracks":[]}}"#;
                    yandex_feed_response(target,200,good,None,true)
                }
            }).unwrap();
        assert!(matches!(view,YandexFeedResponse::Page(page) if page.id=="playlist-41:7"));
    }

    #[test]
    fn music_preview_yandex_owned_transport_never_sends_invalid_inputs() {
        for (path,token) in [
            ("users/41/playlists/7?foreign=1","fixture"),("users/name/playlists/7","fixture"),
            ("users/41/playlists/7",""),("users/41/playlists/7","fixture\nnew-header"),
        ] {
            assert!(matches!(yandex_owned_feed_with(path,token,&CancelHandle::default(),
                |_,_| -> Result<YandexFeedResponse,YandexError> { panic!("invalid route or authorization") }),Err(YandexError::Invalid)));
        }
    }

    #[test]
    fn music_preview_yandex_owned_transport_surfaces_challenge_and_rate_limit_without_retries() {
        for (status,body) in [(200,br#"{"error":{"code":"captcha-required"}}"#.as_slice()),(429,b"".as_slice())] {
            let result=yandex_owned_feed_with("users/41/playlists/7","fixture",&CancelHandle::default(),
                |target,_|yandex_feed_response(target,status,body,Some("120".into()),true)).unwrap();
            if status==200 { assert!(matches!(result,YandexFeedResponse::Challenge)); }
            else { assert!(matches!(result,YandexFeedResponse::RateLimited{retry_after:Some(delay)} if delay=="120")); }
        }
    }

    #[test]
    fn music_preview_yandex_feed_rate_limit_keeps_the_header() {
        let target = YandexCollection::UserPlaylist("listener", "3");
        assert!(matches!(
            yandex_feed_response(target, 429, b"", Some("120".into()), false),
            Ok(YandexFeedResponse::RateLimited { retry_after: Some(delay) }) if delay == "120"
        ));
    }

    #[test]
    fn music_preview_yandex_feed_challenge_wins_over_the_playlist() {
        let target = YandexCollection::UserPlaylist("listener", "3");
        let body = br#"{"error":{"code":"captcha-required"},"result":{"title":"List","trackCount":1,"tracks":[]}}"#;
        assert!(matches!(
            yandex_feed_response(target, 200, body, None, false),
            Ok(YandexFeedResponse::Challenge)
        ));
    }

    #[test]
    fn music_preview_yandex_feed_access_is_not_an_empty_playlist() {
        let target = YandexCollection::UserPlaylist("listener", "3");
        assert!(matches!(
            yandex_feed_response(target, 403, b"{}", None, false),
            Err(YandexError::Access)
        ));
        assert!(matches!(
            yandex_feed_response(target, 451, b"{}", None, false),
            Err(YandexError::Region)
        ));
        let body = br#"{"result":{"title":"Spotlight","trackCount":1,"tracks":[{"track":{"id":"42","title":"A","artists":[{"name":"B"}]}}]}}"#;
        assert!(matches!(
            yandex_feed_response(target, 200, body, None, false),
            Ok(YandexFeedResponse::Page(list)) if list.entries.len() == 1
        ));
    }

    #[test]
    fn music_preview_yandex_access_and_limits() {
        let target = YandexCollection::UserPlaylist("listener", "3");
        assert!(target.endpoint().ends_with("/users/listener/playlists/3?rich-tracks=true"));
        for (status, error) in [
            (401, YandexError::Access),
            (403, YandexError::Access),
            (451, YandexError::Region),
            (429, YandexError::RateLimited),
            (302, YandexError::Unavailable),
        ] {
            assert_eq!(yandex_response(target, status, b"{}").err(), Some(error));
        }
        let big = serde_json::json!({"result":{"tracks": vec![Value::Null; 20_001]}});
        assert_eq!(yandex_response(target, 200, &serde_json::to_vec(&big).unwrap()).err(), Some(YandexError::Limit));
        let cancel = CancelHandle::default();
        cancel.cancel();
        assert!(matches!(yandex("album/5/track/42", &cancel), Err(YandexError::Cancelled)));
        for id in ["12345678-1234-1234-1234-123456789abc", "lk.12345678-1234-1234-1234-123456789abc", "ik.12345678-1234-1234-1234-123456789abc"] {
            assert!(matches!(yandex(&format!("playlists/{id}"), &cancel), Err(YandexError::Cancelled)));
            assert_eq!(YandexCollection::Playlist(id).endpoint(), format!("https://api.music.yandex.net/playlist/{id}?rich-tracks=true"));
        }
        assert!(matches!(yandex("playlists/lk.not-a-uuid", &cancel), Err(YandexError::Invalid)));
        assert!(matches!(yandex("users/../playlists/3", &cancel), Err(YandexError::Invalid)));
    }

    #[test]
    fn music_preview_single_track_is_not_a_playlist_id() {
        let item = serde_json::json!({"extractor_key":"Soundcloud","id":"123","title":"Song","duration":42});
        let list = super::parse(item).unwrap();
        assert_eq!(list.id.as_deref(), Some("track-123"));
        assert_eq!(list.total, Some(1));
        assert_eq!(list.entries[0].as_ref().unwrap().id, "123");
        assert!(super::parse(serde_json::json!({"id":"123"})).is_err());
    }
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
