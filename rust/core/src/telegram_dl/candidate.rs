//! Telegram document -> internal music candidate: conversion, filtering, ranking.
//!
//! A TL [`Document`] (with [`DocumentAttributeAudio`] and a filename attribute)
//! is reduced to a compact [`TgCandidate`]. C10 deduplicates siblings by
//! `document_id` and keeps `message_id` as the source reference; C11 transfers
//! the file with the retained `dc_id` / `access_hash` / `file_reference` / size.
//!
//! Only formats that can plausibly carry lossless audio are accepted: native
//! lossless extensions (flac/wav/aiff/aif/ape/wv) and M4A/MP4 at >= 500 kbps.
//! The bitrate is a prefilter (`size * 8 / duration`), never proof of bit depth:
//! the real codec is verified after the probe in C14.

use grammers_tl_types::{enums::DocumentAttribute, types::Document};

use crate::music::{self, Track};

/// Minimum average bitrate for an M4A/MP4 candidate: below it the container is
/// almost certainly AAC, not ALAC. The boundary is inclusive (500,000 bps is
/// accepted).
pub(crate) const MIN_MP4_BITRATE_BPS: u64 = 500_000;

const ARCHIVE_EXTENSIONS: &[&str] = &["zip", "rar", "7z"];
const LOSSLESS_EXTENSIONS: &[&str] = &["flac", "wav", "aiff", "aif", "ape", "wv"];
const MP4_EXTENSIONS: &[&str] = &["m4a", "mp4"];
const LOSSY_EXTENSIONS: &[&str] = &["mp3", "aac", "ogg", "opus", "wma"];

/// One download-ready Telegram audio candidate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TgCandidate {
    /// Source message: reference used by C10 and for user-visible provenance.
    pub(crate) message_id: i32,
    /// Stable document identity: C10 deduplicates sibling messages by it.
    pub(crate) document_id: i64,
    /// File transfer handle for C11.
    pub(crate) access_hash: i64,
    /// File transfer handle for C11; refreshed by the RPC that owns it.
    pub(crate) file_reference: Vec<u8>,
    /// Data-centre id for C11.
    pub(crate) dc_id: i32,
    /// Declared size in bytes (C11 progress and bitrate prefilter).
    pub(crate) size: i64,
    pub(crate) mime_type: String,
    pub(crate) file_name: String,
    /// Native extension kept from the filename (or derived from the MIME type).
    pub(crate) extension: String,
    pub(crate) title: String,
    pub(crate) performer: String,
    /// Zero for provisional documents awaiting local tag verification.
    pub(crate) duration: u32,
    /// `size * 8 / duration`, overflow-safe. A ranking prefilter, not bit depth.
    pub(crate) bitrate_bps: u64,
}

impl TgCandidate {
    /// Match against the wanted track with explicit per-job flags, using the
    /// shared matcher (`variants` = allow remixes/covers/guests, `uncensored` =
    /// prefer the explicit version).
    pub(crate) fn matches_job(&self, variants: bool, uncensored: bool, want: &Track) -> bool {
        music::matches_ex(
            variants,
            uncensored,
            want,
            &self.title,
            &self.performer,
            Some(f64::from(self.duration)),
        )
    }

    /// C10 dedup identity: the same document can be posted in several messages.
    pub(crate) fn dedup_key(&self) -> i64 {
        self.document_id
    }
}

/// Why a Telegram document is not a usable music candidate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CandidateReject {
    /// Video/animation/sticker document, not an audio file.
    NotAudio,
    /// zip/rar/7z archive, rejected before any download.
    Archive,
    /// MP3/AAC/other lossy audio, rejected before any download.
    LossyAudio,
    /// Voice message, never a music track.
    Voice,
    MissingSize,
    MissingDuration,
    UnsupportedFormat,
    /// M4A/MP4 below [`MIN_MP4_BITRATE_BPS`]; the codec is unknown until C14.
    LowBitrate {
        bitrate_bps: u64,
    },
}

impl std::fmt::Display for CandidateReject {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotAudio => f.write_str("Telegram document is not audio"),
            Self::Archive => f.write_str("Telegram document is an archive"),
            Self::LossyAudio => f.write_str("Telegram document is lossy audio"),
            Self::Voice => f.write_str("Telegram document is a voice message"),
            Self::MissingSize => f.write_str("Telegram document has no positive size"),
            Self::MissingDuration => f.write_str("Telegram document has no positive duration"),
            Self::UnsupportedFormat => f.write_str("Telegram document format is not supported"),
            Self::LowBitrate { bitrate_bps } => write!(
                f,
                "Telegram MP4 document bitrate {bitrate_bps} is below the ALAC prefilter"
            ),
        }
    }
}

impl std::error::Error for CandidateReject {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FormatKind {
    Archive,
    Lossy,
    Native,
    Mp4,
}

fn normalized_mime(mime: &str) -> String {
    mime.split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
}

fn extension(file_name: &str) -> Option<String> {
    let (_, ext) = file_name.rsplit_once('.')?;
    let ext = ext.trim().to_ascii_lowercase();
    (!ext.is_empty() && ext.len() <= 8 && ext.chars().all(|c| c.is_ascii_alphanumeric()))
        .then_some(ext)
}

fn extension_kind(ext: &str) -> Option<FormatKind> {
    if ARCHIVE_EXTENSIONS.contains(&ext) {
        Some(FormatKind::Archive)
    } else if LOSSLESS_EXTENSIONS.contains(&ext) {
        Some(FormatKind::Native)
    } else if MP4_EXTENSIONS.contains(&ext) {
        Some(FormatKind::Mp4)
    } else if LOSSY_EXTENSIONS.contains(&ext) {
        Some(FormatKind::Lossy)
    } else {
        None
    }
}

fn mime_kind(mime: &str) -> Option<FormatKind> {
    let mime = normalized_mime(mime);
    match mime.as_str() {
        "application/zip"
        | "application/x-zip-compressed"
        | "application/x-rar"
        | "application/x-rar-compressed"
        | "application/vnd.rar"
        | "application/x-7z"
        | "application/x-7z-compressed" => Some(FormatKind::Archive),
        "audio/mpeg" | "audio/mp3" | "audio/aac" | "audio/aacp" | "audio/x-aac" | "audio/ogg"
        | "audio/opus" | "audio/x-opus" | "audio/x-ms-wma" => Some(FormatKind::Lossy),
        "audio/flac" | "audio/x-flac" | "audio/wav" | "audio/x-wav" | "audio/wave"
        | "audio/vnd.wave" | "audio/aiff" | "audio/x-aiff" | "audio/ape" | "audio/x-ape"
        | "audio/wavpack" | "audio/x-wavpack" => Some(FormatKind::Native),
        "audio/mp4" | "audio/x-m4a" | "audio/m4a" => Some(FormatKind::Mp4),
        _ => None,
    }
}

fn mime_extension(mime: &str) -> Option<&'static str> {
    match normalized_mime(mime).as_str() {
        "audio/flac" | "audio/x-flac" => Some("flac"),
        "audio/wav" | "audio/x-wav" | "audio/wave" | "audio/vnd.wave" => Some("wav"),
        "audio/aiff" | "audio/x-aiff" => Some("aiff"),
        "audio/ape" | "audio/x-ape" => Some("ape"),
        "audio/wavpack" | "audio/x-wavpack" => Some("wv"),
        "audio/mp4" | "audio/x-m4a" | "audio/m4a" => Some("m4a"),
        _ => None,
    }
}

/// Overflow-safe average bitrate: `size * 8 / duration` in `u128`, saturated to
/// `u64::MAX`. `duration` is positive for accepted candidates; `max(1)` keeps the
/// helper total.
fn average_bitrate_bps(size: i64, duration: u32) -> u64 {
    let bits = (size.max(0) as u128) * 8;
    let bps = bits / u128::from(duration.max(1));
    u64::try_from(bps).unwrap_or(u64::MAX)
}

/// Convert one TL document into a candidate, or explain why it is unusable.
/// Archives and lossy audio are rejected here, before any download.
pub(crate) fn candidate_from_document(
    message_id: i32,
    document: &Document,
) -> Result<TgCandidate, CandidateReject> {
    parse_document(message_id, document, Origin::Music)
}

/// A file sent as a document may have no Telegram Audio attribute. Only
/// DeezLoad performs mandatory local tag and container checks after transfer.
pub(crate) fn bot_candidate(
    message_id: i32,
    document: &Document,
) -> Result<TgCandidate, CandidateReject> {
    parse_document(message_id, document, Origin::Bot)
}

#[derive(Clone, Copy, PartialEq)]
enum Origin {
    Music,
    Bot,
    Library,
}

pub(crate) const MAX_DIRECT: i64 = 512 << 20;
pub(crate) const MAX_ATTACHMENT: i64 = 4000 << 20;

pub(crate) fn library_document(
    message_id: i32,
    document: &Document,
) -> Result<TgCandidate, CandidateReject> {
    parse_document(message_id, document, Origin::Library)
}

fn parse_document(
    message_id: i32,
    document: &Document,
    origin: Origin,
) -> Result<TgCandidate, CandidateReject> {
    if document.attributes.iter().any(|attribute| {
        matches!(
            attribute,
            DocumentAttribute::Video(_)
                | DocumentAttribute::Animated
                | DocumentAttribute::Sticker(_)
        )
    }) {
        return Err(CandidateReject::NotAudio);
    }
    let audio = document
        .attributes
        .iter()
        .find_map(|attribute| match attribute {
            DocumentAttribute::Audio(audio) => Some(audio),
            _ => None,
        });
    if audio.is_some_and(|audio| audio.voice) {
        return Err(CandidateReject::Voice);
    }

    let file_name = document
        .attributes
        .iter()
        .find_map(|attribute| match attribute {
            DocumentAttribute::Filename(filename) => Some(filename.file_name.clone()),
            _ => None,
        })
        .unwrap_or_default();
    let name_ext = extension(&file_name);
    let ext_kind = name_ext.as_deref().and_then(extension_kind);
    let type_kind = mime_kind(&document.mime_type);
    let zip = origin == Origin::Library
        && name_ext.as_deref() == Some("zip")
        && matches!(
            normalized_mime(&document.mime_type).as_str(),
            "application/zip" | "application/x-zip-compressed" | "application/octet-stream" | ""
        );
    if !zip
        && (matches!(ext_kind, Some(FormatKind::Archive))
            || matches!(type_kind, Some(FormatKind::Archive)))
    {
        return Err(CandidateReject::Archive);
    }
    if matches!(ext_kind, Some(FormatKind::Lossy)) || matches!(type_kind, Some(FormatKind::Lossy)) {
        return Err(CandidateReject::LossyAudio);
    }
    // M4A can hold AAC or ALAC; without a probe only the average bitrate hints
    // at ALAC. Either the extension or the MIME type marking MP4 applies it.
    let mp4 =
        matches!(ext_kind, Some(FormatKind::Mp4)) || matches!(type_kind, Some(FormatKind::Mp4));
    let extension = if zip {
        Some("zip".to_owned())
    } else {
        name_ext
            .filter(|ext| {
                matches!(
                    extension_kind(ext),
                    Some(FormatKind::Native | FormatKind::Mp4)
                )
            })
            .or_else(|| mime_extension(&document.mime_type).map(str::to_owned))
            .or_else(|| {
                (origin != Origin::Music
                    && matches!(
                        normalized_mime(&document.mime_type).as_str(),
                        "application/flac" | "application/x-flac"
                    ))
                .then(|| "flac".to_owned())
            })
    }
    .ok_or(CandidateReject::UnsupportedFormat)?;

    if document.size <= 0 {
        return Err(CandidateReject::MissingSize);
    }
    let duration = audio
        .map(|audio| audio.duration)
        .filter(|duration| *duration > 0)
        .map(|duration| duration as u32)
        .unwrap_or_default();
    let duration = if zip { 0 } else { duration };
    if duration == 0
        && !(origin == Origin::Library || (origin == Origin::Bot && extension == "flac"))
    {
        return Err(CandidateReject::MissingDuration);
    }
    let bitrate_bps = if duration == 0 {
        0
    } else {
        average_bitrate_bps(document.size, duration)
    };
    if mp4 && duration != 0 && bitrate_bps < MIN_MP4_BITRATE_BPS {
        return Err(CandidateReject::LowBitrate { bitrate_bps });
    }

    // Title/performer come from the audio attribute; a filename like
    // «01 - Artist - Title.flac» fills what Telegram left empty.
    let stem = file_name
        .rsplit_once('.')
        .map(|(stem, _)| stem)
        .unwrap_or(file_name.as_str());
    let (_, file_artist, file_title) = crate::media::parse_filename_meta(stem);
    let tag = |pick: fn(&grammers_tl_types::types::DocumentAttributeAudio) -> Option<&str>| {
        audio
            .and_then(pick)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    };
    let title = tag(|audio| audio.title.as_deref()).unwrap_or(file_title);
    let performer = tag(|audio| audio.performer.as_deref()).unwrap_or(file_artist);

    Ok(TgCandidate {
        message_id,
        document_id: document.id,
        access_hash: document.access_hash,
        file_reference: document.file_reference.clone(),
        dc_id: document.dc_id,
        size: document.size,
        mime_type: document.mime_type.clone(),
        file_name,
        extension,
        title,
        performer,
        duration,
        bitrate_bps,
    })
}

/// Deterministic prefilter order: descending average bitrate, then message id,
/// document id and filename for a stable tie-break. This is not a bit-depth
/// verdict; C14 probes the actual codec later.
pub(crate) fn rank(candidates: &mut [TgCandidate]) {
    candidates.sort_by(|a, b| {
        b.bitrate_bps
            .cmp(&a.bitrate_bps)
            .then_with(|| a.message_id.cmp(&b.message_id))
            .then_with(|| a.document_id.cmp(&b.document_id))
            .then_with(|| a.file_name.cmp(&b.file_name))
    });
}

/// Convert, match (explicit per-job flags) and rank a message's documents.
pub(crate) fn filter_and_rank(
    documents: impl IntoIterator<Item = (i32, Document)>,
    variants: bool,
    uncensored: bool,
    want: &Track,
) -> Vec<TgCandidate> {
    let mut candidates: Vec<TgCandidate> = documents
        .into_iter()
        .filter_map(|(message_id, document)| candidate_from_document(message_id, &document).ok())
        .filter(|candidate| candidate.matches_job(variants, uncensored, want)
            || (!variants && super::bot::same_recording(want, &candidate.title, &candidate.performer, f64::from(candidate.duration))))
        .collect();
    rank(&mut candidates);
    candidates
}

#[cfg(test)]
mod tests {
    use grammers_tl_types::types::{DocumentAttributeAudio, DocumentAttributeFilename};

    use super::*;

    fn document(
        id: i64,
        file_name: &str,
        mime_type: &str,
        size: i64,
        duration: i32,
        title: Option<&str>,
        performer: Option<&str>,
        voice: bool,
    ) -> Document {
        Document {
            id,
            access_hash: id * 7,
            file_reference: vec![0xAA, 0xBB],
            date: 1_700_000_000,
            mime_type: mime_type.to_owned(),
            size,
            thumbs: None,
            video_thumbs: None,
            dc_id: 2,
            attributes: vec![
                DocumentAttribute::Filename(DocumentAttributeFilename {
                    file_name: file_name.to_owned(),
                }),
                DocumentAttribute::Audio(DocumentAttributeAudio {
                    voice,
                    duration,
                    title: title.map(str::to_owned),
                    performer: performer.map(str::to_owned),
                    waveform: None,
                }),
            ],
        }
    }

    fn reject(
        file_name: &str,
        mime: &str,
        size: i64,
        duration: i32,
        voice: bool,
    ) -> CandidateReject {
        candidate_from_document(
            1,
            &document(1, file_name, mime, size, duration, None, None, voice),
        )
        .unwrap_err()
    }

    fn want() -> Track {
        Track {
            title: "The Siren's Embrace".to_owned(),
            artist: "Monstercat".to_owned(),
            duration: Some(180.0),
            ..Default::default()
        }
    }

    fn candidate(
        id: i64,
        file_name: &str,
        mime: &str,
        size: i64,
        duration: i32,
        title: Option<&str>,
        performer: Option<&str>,
    ) -> TgCandidate {
        candidate_from_document(
            id as i32,
            &document(id, file_name, mime, size, duration, title, performer, false),
        )
        .unwrap()
    }

    #[test]
    fn telegram_candidate_rejects_mp3_archives_and_aac() {
        // Archives never reach the downloader.
        assert_eq!(
            reject("album.zip", "application/zip", 1_000_000, 300, false),
            CandidateReject::Archive
        );
        assert_eq!(
            reject("album.rar", "application/vnd.rar", 1_000_000, 300, false),
            CandidateReject::Archive
        );
        assert_eq!(
            reject(
                "album.7z",
                "application/x-7z-compressed",
                1_000_000,
                300,
                false
            ),
            CandidateReject::Archive
        );
        // MP3 by filename and by MIME type only.
        assert_eq!(
            reject("song.mp3", "audio/mpeg", 10_000_000, 300, false),
            CandidateReject::LossyAudio
        );
        assert_eq!(
            reject("song.bin", "audio/mpeg", 10_000_000, 300, false),
            CandidateReject::LossyAudio
        );
        // AAC stays lossy even at a bitrate that would pass the M4A prefilter.
        assert_eq!(
            reject("song.aac", "audio/aac", 999_999_999, 300, false),
            CandidateReject::LossyAudio
        );
        // M4A/MP4 at 320 kbps is below the ALAC prefilter.
        assert_eq!(
            reject("song.m4a", "audio/mp4", 12_000_000, 300, false),
            CandidateReject::LowBitrate {
                bitrate_bps: 320_000
            }
        );
        // Voice messages are never music, whatever the container.
        assert_eq!(
            reject("voice.ogg", "audio/ogg", 200_000, 30, true),
            CandidateReject::Voice
        );
        assert_eq!(
            reject("song.flac", "audio/flac", 0, 300, false),
            CandidateReject::MissingSize
        );
        assert_eq!(
            reject("song.flac", "audio/flac", 1_000_000, 0, false),
            CandidateReject::MissingDuration
        );
        assert_eq!(
            reject("song.opus", "audio/opus", 1_000_000, 300, false),
            CandidateReject::LossyAudio
        );
    }

    #[test]
    fn telegram_candidate_native_formats_and_alac_boundary() {
        // Native lossless extensions survive unchanged (no forced .flac).
        for (name, mime, expected) in [
            ("song.flac", "audio/flac", "flac"),
            ("song.wav", "audio/wav", "wav"),
            ("song.aiff", "audio/aiff", "aiff"),
            ("song.aif", "audio/x-aiff", "aif"),
            ("song.ape", "audio/ape", "ape"),
            ("song.wv", "audio/wavpack", "wv"),
            ("song.FLAC", "application/octet-stream", "flac"),
        ] {
            let candidate = candidate(1, name, mime, 1_000_000, 100, None, None);
            assert_eq!(candidate.extension, expected, "{name}");
        }
        // MIME only: extension is derived, not invented beyond the MIME type.
        assert_eq!(
            candidate(1, "no_extension", "audio/flac", 1_000_000, 100, None, None).extension,
            "flac"
        );
        assert_eq!(
            candidate(1, "no_extension", "audio/mp4", 10_000_000, 100, None, None).extension,
            "m4a"
        );

        // Data kept for C10 (dedup/source) and C11 (transfer handle).
        let kept = candidate_from_document(
            42,
            &document(
                9001,
                "kept.flac",
                "audio/flac",
                1_000_000,
                100,
                Some("Title"),
                Some("Artist"),
                false,
            ),
        )
        .unwrap();
        assert_eq!(kept.message_id, 42);
        assert_eq!(kept.document_id, 9001);
        assert_eq!(kept.dedup_key(), 9001);
        assert_eq!(kept.access_hash, 9001 * 7);
        assert_eq!(kept.file_reference, vec![0xAA, 0xBB]);
        assert_eq!(kept.dc_id, 2);
        assert_eq!(kept.size, 1_000_000);
        assert_eq!(kept.mime_type, "audio/flac");
        assert_eq!(kept.file_name, "kept.flac");

        // Exactly 500,000 bps is inclusive: 6,250,000 bytes over 100 s.
        let boundary = candidate(1, "song.m4a", "audio/mp4", 6_250_000, 100, None, None);
        assert_eq!(boundary.bitrate_bps, MIN_MP4_BITRATE_BPS);
        // One byte less is below the boundary.
        assert_eq!(
            candidate_from_document(
                1,
                &document(
                    1,
                    "song.m4a",
                    "audio/mp4",
                    6_249_999,
                    100,
                    None,
                    None,
                    false
                )
            )
            .unwrap_err(),
            CandidateReject::LowBitrate {
                bitrate_bps: 499_999
            }
        );
        // Overflow-safe: i64::MAX bytes over 1 s saturates instead of panicking.
        let huge = candidate(1, "song.m4a", "audio/mp4", i64::MAX, 1, None, None);
        assert_eq!(huge.bitrate_bps, u64::MAX);
        // Native lossless has no bitrate floor.
        assert_eq!(
            candidate(1, "quiet.flac", "audio/flac", 1_000, 100, None, None).bitrate_bps,
            80
        );
    }

    #[test]
    fn telegram_candidate_matching_and_bitrate_rank() {
        let want = want();

        // tgMonstercat-style siblings: the lossy sibling is dropped before
        // download, the lossless ones survive and rank by bitrate.
        let hq = document(
            11,
            "siren 24-96.flac",
            "audio/flac",
            50_000_000,
            180,
            Some("The Siren's Embrace"),
            Some("Monstercat"),
            false,
        );
        let sq = document(
            12,
            "siren 16-44.flac",
            "audio/flac",
            20_000_000,
            180,
            Some("The Siren's Embrace"),
            Some("Monstercat"),
            false,
        );
        let mp3 = document(
            13,
            "siren.mp3",
            "audio/mpeg",
            50_000_000,
            180,
            Some("The Siren's Embrace"),
            Some("Monstercat"),
            false,
        );
        let ranked = filter_and_rank([(11, hq), (12, sq), (13, mp3)], false, false, &want);
        assert_eq!(
            ranked.iter().map(|c| c.message_id).collect::<Vec<_>>(),
            [11, 12]
        );
        assert!(ranked[0].bitrate_bps > ranked[1].bitrate_bps);

        // Deterministic tie-break on equal bitrate: message id ascending.
        let a = document(
            21,
            "a.wav",
            "audio/wav",
            9_000_000,
            180,
            Some("The Siren's Embrace"),
            Some("Monstercat"),
            false,
        );
        let b = document(
            20,
            "b.wav",
            "audio/wav",
            9_000_000,
            180,
            Some("The Siren's Embrace"),
            Some("Monstercat"),
            false,
        );
        let tied = filter_and_rank([(21, a), (20, b)], false, false, &want);
        assert_eq!(
            tied.iter().map(|c| c.message_id).collect::<Vec<_>>(),
            [20, 21]
        );

        // Ranking is a bitrate prefilter, not a true bit-depth verdict: a big
        // WAV outranks a 24/96 FLAC until C14 probes the codec.
        let flac24 = document(
            31,
            "siren 24-96.flac",
            "audio/flac",
            50_000_000,
            180,
            Some("The Siren's Embrace"),
            Some("Monstercat"),
            false,
        );
        let wav = document(
            32,
            "siren.wav",
            "audio/wav",
            80_000_000,
            180,
            Some("The Siren's Embrace"),
            Some("Monstercat"),
            false,
        );
        let by_bitrate = filter_and_rank([(31, flac24), (32, wav)], false, false, &want);
        assert_eq!(
            by_bitrate.iter().map(|c| c.message_id).collect::<Vec<_>>(),
            [32, 31]
        );

        // Altered variant title: rejected in strict mode, allowed on request.
        let remix = candidate(
            40,
            "siren remix.flac",
            "audio/flac",
            30_000_000,
            180,
            Some("The Siren's Embrace (Remix)"),
            Some("Monstercat"),
        );
        assert!(!remix.matches_job(false, false, &want));
        assert!(remix.matches_job(true, false, &want));

        // Altered duration: far off is rejected, a small drift is tolerated.
        let long = candidate(
            41,
            "siren.flac",
            "audio/flac",
            30_000_000,
            240,
            Some("The Siren's Embrace"),
            Some("Monstercat"),
        );
        assert!(!long.matches_job(false, false, &want));
        let close = candidate(
            42,
            "siren.flac",
            "audio/flac",
            30_000_000,
            183,
            Some("The Siren's Embrace"),
            Some("Monstercat"),
        );
        assert!(close.matches_job(false, false, &want));

        // Uncensored flag: a clean edit is dropped only when it is preferred.
        let clean = candidate(
            43,
            "siren clean.flac",
            "audio/flac",
            30_000_000,
            180,
            Some("The Siren's Embrace (Clean Version)"),
            Some("Monstercat"),
        );
        assert!(!clean.matches_job(false, true, &want));
        assert!(clean.matches_job(false, false, &want));

        // Filename fallback fills missing Telegram title/performer tags.
        let from_name = candidate(
            50,
            "01 - Monstercat - The Siren's Embrace.flac",
            "audio/flac",
            30_000_000,
            180,
            None,
            None,
        );
        assert_eq!(from_name.title, "The Siren's Embrace");
        assert_eq!(from_name.performer, "Monstercat");
        assert!(from_name.matches_job(false, false, &want));
    }
}
