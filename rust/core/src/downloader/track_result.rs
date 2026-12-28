use super::{DlError, Downloader};
use crate::music::Track;
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub struct TrackResult {
    pub id: i64,
    pub outcome: Result<(PathBuf, String), TrackFailure>,
}

#[derive(Debug, PartialEq)]
pub enum TrackFailure { Cancelled, ReviewRequired, Deferred { retry_after: Option<u32> }, Unavailable, InvalidFile }

impl TrackResult {
    fn checked(id: i64, cancelled: bool, result: Result<(PathBuf, String), DlError>) -> Self {
        let outcome = match result {
            _ if cancelled => Err(TrackFailure::Cancelled),
            Err(DlError::Cancelled(_)) => Err(TrackFailure::Cancelled),
            Err(DlError::ReviewRequired) => Err(TrackFailure::ReviewRequired),
            Err(DlError::Deferred { retry_after }) => Err(TrackFailure::Deferred { retry_after }),
            Err(_) => Err(TrackFailure::Unavailable),
            Ok((path, source)) => {
                let ext = path.extension().and_then(|v| v.to_str()).unwrap_or_default().to_ascii_lowercase();
                if matches!(ext.as_str(), "flac"|"mp3"|"aac"|"m4a"|"opus"|"ogg"|"wav"|"webm"|"alac"|"mp4"|"aiff")
                    && path.symlink_metadata().is_ok_and(|m| m.is_file() && m.len()>0) {
                    Ok((path, source))
                } else { Err(TrackFailure::InvalidFile) }
            }
        };
        Self { id, outcome }
    }
}

impl Downloader {
    /// One normalized recording. The caller owns a private staging directory.
    pub fn download_recording(&mut self, id: i64, track: &Track, dir: &Path) -> TrackResult {
        let result = self.acquire_one(track, dir);
        TrackResult::checked(id, self.cancel.is_cancelled(), result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn telegram_deferred_track_result_is_not_unavailable() {
        let result = TrackResult::checked(3, false, Err(DlError::Deferred { retry_after: Some(12) }));
        assert_eq!(result.outcome, Err(TrackFailure::Deferred { retry_after: Some(12) }));
        let cancelled = TrackResult::checked(3, true, Err(DlError::Deferred { retry_after: None }));
        assert_eq!(cancelled.outcome, Err(TrackFailure::Cancelled));
    }
    #[test]
    fn music_track_result_keeps_ids_on_partial_failure() {
        let path = std::env::temp_dir().join(format!("{}.mp3", super::super::rand_u64()));
        std::fs::write(&path, b"ID3").unwrap();
        let second = TrackResult::checked(2,false,Ok((path.clone(),"test".into())));
        let first = TrackResult::checked(1,false,Err(DlError::Failed(String::new())));
        std::fs::remove_file(&path).unwrap();
        assert_eq!((second.id,second.outcome.unwrap().0),(2,path));
        assert_eq!((first.id,first.outcome),(1,Err(TrackFailure::Unavailable)));
    }
    #[test]
    fn music_track_result_no_partial_on_cancel() {
        for cancel in [true,false] {
            assert_eq!(TrackResult::checked(7,cancel,Ok(("x.part".into(),String::new()))).outcome,
                Err(if cancel {TrackFailure::Cancelled} else {TrackFailure::InvalidFile}));
        }
    }
}
