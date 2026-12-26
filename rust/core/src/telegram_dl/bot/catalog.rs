//! Metadata only. Never return an audio URL, preview, or untrusted redirect.
use super::*;
use crate::{i18n::tr, music};

pub(super) fn apple_id(t: &Track) -> Option<u64> {
    let parse = |s: &str| {
        s.parse::<u64>()
            .ok()
            .filter(|id| *id != 0 && s.bytes().all(|b| b.is_ascii_digit()))
    };
    if let Some(key) = t.key.strip_prefix("apple:").and_then(parse) {
        return Some(key);
    }
    let url = url::Url::parse(t.source.as_deref()?).ok()?;
    if url.scheme() != "https"
        || url.host_str() != Some("music.apple.com")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
    {
        return None;
    }
    let path: Vec<_> = url.path_segments()?.collect();
    if path.contains(&"song") {
        return parse(path.last()?);
    }
    if !path.contains(&"album") {
        return None;
    }
    let mut ids = url.query_pairs().filter(|(k, _)| k == "i");
    let id = parse(&ids.next()?.1)?;
    ids.next().is_none().then_some(id)
}

fn apple_track(row: &Value) -> Option<Track> {
    let id = row["trackId"].as_u64().filter(|id| *id > 0)?;
    if row["kind"] != "song" {
        return None;
    }
    Some(Track {
        key: format!("apple:{id}"),
        title: row["trackName"].as_str()?.into(),
        artist: row["artistName"].as_str()?.into(),
        duration: Some(row["trackTimeMillis"].as_f64()? / 1000.0),
        album: row["collectionName"].as_str().unwrap_or_default().into(),
        ..Default::default()
    })
}

fn unique(want: &Track, rows: impl Iterator<Item = Track>, known: Option<u64>) -> Option<Track> {
    let mut matches = Vec::new();
    for row in rows {
        if row.duration.is_none_or(|d| d <= 0.0 || !d.is_finite())
            || !same_recording(want, &row.title, &row.artist, row.duration)
        {
            continue;
        }
        let exact = match known {
            Some(id) if row.key == format!("apple:{id}") => true,
            Some(_) => continue,
            None => match (
                want.isrc.as_deref().and_then(cache::normalize_isrc),
                row.isrc.as_deref(),
            ) {
                (Some(id), Some(other)) if same_isrc(&id, other) => true,
                (Some(_), _) if row.key.starts_with("spotify:") => continue,
                _ => false,
            },
        };

        if row.key.starts_with("spotify:") && canonical_track_url(&row).is_none() {
            continue;
        }
        let album =
            !want.album.trim().is_empty() && catalog_name(&row.album) == catalog_name(&want.album);
        if !exact && !album && want.duration.is_none_or(|d| !d.is_finite() || d <= 0.0) {
            continue;
        }
        matches.push(((exact, album), row));
    }
    matches.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
    let (score, first) = matches.first()?;
    if matches
        .iter()
        .any(|(s, r)| s == score && r.key != first.key)
    {
        return None;
    }
    Some(first.clone())
}

fn spotify_rows(want: &Track, data: &Value) -> Option<Track> {
    let page = &data["tracks"];
    let rows = page["items"].as_array()?;
    if page["next"].is_string()
        || page["total"]
            .as_u64()
            .is_some_and(|n| n > rows.len() as u64)
    {
        return None;
    }
    unique(
        want,
        rows.iter()
            .filter_map(|row| music::spotify_track(row, None, None)),
        None,
    )
}

pub(super) async fn lookup(
    backend: &GrammersBotBackend,
    want: &Track,
    deadline: &OperationDeadline,
) -> Result<Option<Track>, BotError> {
    let mut input = want.clone();
    if let Some(id) = want
        .key
        .strip_prefix("spotify:")
        .filter(|id| id.len() == 22 && id.bytes().all(|b| b.is_ascii_alphanumeric()))
    {
        backend.note(tr(
            "spotify: идентификатор исходного трека",
            "spotify: original track identifier",
        ));
        input.source = None;
        input.key = format!("spotify:{id}");
        return Ok(Some(input));
    }
    if let Some(key) = input
        .key
        .strip_prefix("isrc:")
        .and_then(cache::normalize_isrc)
    {
        input.isrc.get_or_insert(key);
    }
    let mut apple = None;
    let id = apple_id(&input);
    if id.is_some() || (input.duration.is_none() && !input.album.trim().is_empty()) {
        let url = match id {
            Some(id) => format!("https://itunes.apple.com/lookup?id={id}&entity=song"),
            None => format!(
                "https://itunes.apple.com/search?term={}&entity=song&limit=10",
                music::qenc(&format!("{} {}", input.artist, input.title))
            ),
        };
        let json = catalog_metadata(url, 4, &backend.cancel, Some(deadline)).await?;
        apple = json
            .as_ref()
            .and_then(|v| v["results"].as_array())
            .and_then(|rows| unique(&input, rows.iter().filter_map(apple_track), id));
        if let Some(hit) = &apple {
            backend.note(tr(
                "apple music: запись подтверждена",
                "apple music: recording confirmed",
            ));
            input.duration = hit.duration;
            if input.album.is_empty() {
                input.album.clone_from(&hit.album);
            }
        } else {
            backend.note(tr(
                "apple music: нет однозначного подтверждения",
                "apple music: no unambiguous match",
            ));
        }
    }
    let Some((id, secret)) = backend.spotify.clone() else {
        backend.note(tr(
            "spotify: ключи поиска не настроены",
            "spotify: search credentials not configured",
        ));
        return Ok(apple);
    };
    let query = if let Some(isrc) = input.isrc.as_deref().and_then(cache::normalize_isrc) {
        format!("isrc:{isrc}")
    } else {
        format!("artist:{} track:{}", input.artist, input.title)
    };
    let remaining = deadline
        .remaining()
        .map_err(BotError::from)?
        .min(Duration::from_secs(10));
    let cancel = backend.cancel.clone();
    let task = tokio::task::spawn_blocking(crate::net::inherit_proxy(move || {
        let token = music::spotify_app_token(&id, &secret, 4, 0).ok()?;
        if cancel.is_cancelled() {
            return None;
        }
        let url = format!(
            "https://api.spotify.com/v1/search?type=track&limit=10&q={}",
            music::qenc(&query)
        );
        let res = crate::http::get(&url)
            .header("Authorization", &format!("Bearer {token}"))
            .timeout(5)
            .connect_timeout(3)
            .retries(0)
            .send_limited(512 * 1024)
            .ok()?;
        if res.status != 200 {
            return None;
        }
        serde_json::from_slice::<Value>(&res.body).ok()
    }));
    let response = tokio::select! {
        biased;
        _ = backend.cancel.cancelled() => return Err(BotError::Cancelled),
        result = tokio::time::timeout(remaining, task) => result.ok().and_then(Result::ok).flatten(),
    };
    deadline.ensure_active().map_err(BotError::from)?;
    if let Some(data) = response {
        if let Some(hit) = spotify_rows(&input, &data) {
            backend.note(tr(
                "spotify: запись подтверждена",
                "spotify: recording confirmed",
            ));
            return Ok(Some(hit));
        }
        backend.note(tr(
            "spotify: нет однозначного совпадения версии, isrc и длительности",
            "spotify: no unique version, isrc and duration match",
        ));
    } else {
        backend.note(tr(
            "spotify: поиск метаданных недоступен",
            "spotify: metadata lookup unavailable",
        ));
    }
    Ok(apple)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn telegram_catalog_conflicts_and_official_sources() {
        let want = Track {
            title: "Signal - Ending: North".into(),
            artist: "Test Performer".into(),
            duration: Some(170.0),
            isrc: Some("US-ABC-12-34567".into()),
            ..Default::default()
        };
        let row = json!({"id":"1234567890123456789012","name":"Signal (Ending: North)",
            "artists":[{"name":"Test Performer"}], "duration_ms":171000,"external_ids":{"isrc":"USABC1234567"}});
        let hit = |rows: Vec<Value>| spotify_rows(&want, &json!({"tracks":{"items":rows}}));
        assert_eq!(
            hit(vec![row.clone()]).unwrap().key,
            "spotify:1234567890123456789012"
        );
        for (field, bad) in [
            ("name", json!("Signal (Ending: South)")),
            ("name", json!("Signal (Ending: North) (Remix)")),
            ("name", json!("Signal (Ending: North) feat. Q")),
            ("id", json!("bad")),
            ("duration_ms", json!(188000)),
            ("external_ids", json!({"isrc":"USABC1234568"})),
            ("artists", json!([{"name":"Someone else"}])),
        ] {
            let mut other = row.clone();
            other[field] = bad;
            assert!(hit(vec![other]).is_none(), "{field}");
        }
        let mut other = row.clone();
        other["id"] = json!("2222222222222222222222");
        assert!(hit(vec![row, other]).is_none());
        let mut link = want.clone();
        link.source = Some("https://music.apple.com/us/album/name/123?i=456".into());
        assert_eq!(apple_id(&link), Some(456));
        link.source = Some("https://music.apple.com.example.org/us/song/name/456".into());
        assert_eq!(apple_id(&link), None);
        let apple = json!({"kind":"song","artistName":"Test Performer","trackName":"Signal (Ending: North)","trackTimeMillis":170000,"trackId":456});
        assert!(unique(&want, apple_track(&apple).into_iter(), Some(456)).is_some());
        assert!(unique(&want, apple_track(&apple).into_iter(), Some(123)).is_none());
        let deezer = json!({"id":7,"artist":{"name":"Test Performer"},"title":"Signal (Ending: North)","duration":171,"title_version":"(Club mix)"});
        assert_eq!(deezer_catalog_match(&want, &[deezer]), Ok(None));
        assert_eq!(
            valid_canonical_url(
                "https://open.spotify.com/intl-de/track/1234567890123456789012?si=123"
            ),
            Some("https://open.spotify.com/track/1234567890123456789012".to_owned())
        );
        assert!(valid_canonical_url("https://www.deezer.com/track/123/album").is_none());
        assert!(
            valid_canonical_url("https://open.spotify.com:8443/track/1234567890123456789012")
                .is_none()
        );
    }
}
