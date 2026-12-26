//! Bounded, non-recursive extraction for Saved Messages and joined libraries.
use super::{
    candidate::{TgCandidate, MAX_ATTACHMENT},
    download,
    transport::OperationDeadline,
};
use crate::i18n::tr;
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

const MAX_FILES: usize = 512;
const MAX_AUDIO: usize = 128;
const MAX_SELECTED: usize = 3;
const MAX_TRACK: u64 = 256 << 20;
const MAX_TOTAL: u64 = 6 << 30;

fn invalid() -> &'static str {
    tr(
        "zip повреждён или не поддерживается",
        "corrupt or unsupported zip",
    )
}
fn limit() -> &'static str {
    tr(
        "превышены лимиты распаковки zip",
        "zip extraction limits exceeded",
    )
}
fn unsafe_entry() -> &'static str {
    tr(
        "небезопасный путь, ссылка или вложенный архив",
        "unsafe path, link or nested archive",
    )
}

// Check the classic single-disk directory before ZipArchive allocates its index.
// Reject ZIP64, split archives and self-extracting stubs.
fn preflight(f: &mut (impl Read + Seek)) -> Result<usize, &'static str> {
    let len = f.seek(SeekFrom::End(0)).map_err(|_| invalid())?;
    if len > MAX_ATTACHMENT as u64 {
        return Err(limit());
    }
    let mut tail = vec![0; len.min(65557) as usize];
    f.seek(SeekFrom::End(-(tail.len() as i64)))
        .and_then(|_| f.read_exact(&mut tail))
        .map_err(|_| invalid())?;
    let pos = tail
        .windows(4)
        .rposition(|w| w == b"PK\x05\x06")
        .ok_or_else(invalid)?;
    let end = &tail[pos..];
    if end.len() < 22 {
        return Err(invalid());
    }
    let word = |n: usize| u16::from_le_bytes(end[n..n + 2].try_into().unwrap()) as usize;
    let dword = |n: usize| u32::from_le_bytes(end[n..n + 4].try_into().unwrap()) as u64;
    let count = word(10);
    if word(4) != 0
        || word(6) != 0
        || word(8) != count
        || end.len() != 22 + word(20)
        || dword(12) + dword(16) + end.len() as u64 != len
    {
        return Err(invalid());
    }
    if count > MAX_FILES || dword(12) > 1024 * 1024 {
        return Err(limit());
    }
    f.rewind().map_err(|_| invalid())?;
    Ok(count)
}

pub(crate) fn extract(
    path: &Path,
    source: &TgCandidate,
    deadline: &OperationDeadline,
    mut track: impl FnMut(&Path),
) -> Result<Vec<PathBuf>, &'static str> {
    let file = File::open(path).map_err(|_| invalid())?;
    let mut paths = Vec::new();
    visit(
        file,
        path.parent().ok_or_else(invalid)?,
        source,
        deadline,
        None,
        |path| {
            track(path);
            paths.push(path.to_owned());
            Ok(())
        },
    )?;
    Ok(paths)
}

/// Validate the central directory first. With a remote reader, open only
/// members whose filename contains the requested title, including its version.
/// The downloader must still verify the actual recording and codec.
pub(crate) fn visit(
    mut file: impl Read + Seek,
    directory: &Path,
    source: &TgCandidate,
    deadline: &OperationDeadline,
    title: Option<&str>,
    mut handle: impl FnMut(&Path) -> Result<(), &'static str>,
) -> Result<(), &'static str> {
    let active = || {
        deadline.ensure_active().map_err(|_| {
            tr(
                "распаковка прервана или истёк таймаут",
                "extraction cancelled or timed out",
            )
        })
    };
    active()?;
    let count = preflight(&mut file)?;
    let mut zip = zip::ZipArchive::new(file).map_err(|_| invalid())?;
    if zip.len() != count || zip.offset() != 0 {
        return Err(invalid());
    }
    if zip
        .decompressed_size()
        .is_some_and(|n| n > u128::from(MAX_TOTAL))
    {
        return Err(limit());
    }
    let wanted = title.map(super::bot::catalog_name);
    let mut audio = Vec::new();
    let mut audio_count = 0;
    for (i, raw) in zip.file_names().enumerate() {
        active()?;
        let name = raw.trim_end_matches('/');
        if name.is_empty()
            || name.len() > 1024
            || name.contains(['\\', ':'])
            || name.chars().any(char::is_control)
            || name
                .split('/')
                .any(|c| matches!(c, "" | "." | "..") || c.ends_with([' ', '.']))
        {
            return Err(unsafe_entry());
        }
        if raw.ends_with('/') {
            continue;
        }
        let leaf = name.rsplit('/').next().unwrap();
        let Some((stem, ext)) = leaf.rsplit_once('.') else {
            continue;
        };
        let ext = ext.to_ascii_lowercase();
        if matches!(
            ext.as_str(),
            "zip" | "7z" | "rar" | "tar" | "gz" | "xz" | "bz2"
        ) {
            return Err(unsafe_entry());
        }
        if !matches!(
            ext.as_str(),
            "flac" | "aif" | "aiff" | "wav" | "ape" | "wv" | "m4a" | "mp4"
        ) {
            continue;
        }
        audio_count += 1;
        if audio_count > MAX_AUDIO {
            return Err(limit());
        }
        if let Some(want) = &wanted {
            if want.is_empty()
                || !format!(" {} ", super::bot::catalog_name(stem)).contains(&format!(" {want} "))
            {
                continue;
            }
            if audio.len() >= MAX_SELECTED {
                return Err(tr(
                    "слишком много совпадений в zip",
                    "too many matches in zip",
                ));
            }
        }
        audio.push((i, crate::sort::safe_name(leaf, 140), ext));
    }
    if wanted.is_some() && audio_count > 0 && audio.is_empty() {
        return Err(tr(
            "в оглавлении zip нет нужного названия",
            "no matching title in zip directory",
        ));
    }
    // Reading a local header can require a network request. For remote
    // archives unselected members are never opened or materialized.
    let mut total = 0u64;
    let indices: Vec<_> = if wanted.is_some() {
        audio.iter().map(|(i, _, _)| *i).collect()
    } else {
        (0..count).collect()
    };
    for i in indices {
        active()?;
        let entry = zip.by_index(i).map_err(|_| invalid())?;
        if entry.enclosed_name().is_none()
            || entry.is_symlink()
            || entry.encrypted()
            || !matches!(
                entry.unix_mode().unwrap_or(0) & 0o170000,
                0 | 0o100000 | 0o040000
            )
        {
            return Err(unsafe_entry());
        }
        if entry.is_dir() {
            continue;
        }
        let size = entry.size();
        total = total.checked_add(size).ok_or_else(limit)?;
        if size > MAX_TRACK
            || total > MAX_TOTAL
            || size > entry.compressed_size().saturating_mul(200)
        {
            return Err(limit());
        }
        if (wanted.is_some() && total > super::candidate::MAX_DIRECT as u64)
            || (source.size <= super::candidate::MAX_DIRECT && total > 768 << 20)
        {
            return Err(limit());
        }
    }
    if audio.is_empty() {
        return Err(tr(
            "в zip нет поддерживаемого аудио",
            "no supported audio in zip",
        ));
    }
    for (index, name, ext) in audio {
        active()?;
        let mut entry = zip.by_index(index).map_err(|_| invalid())?;
        let mut member = source.clone();
        member.file_name = name;
        member.extension = ext;
        let result = download::write_member(directory, &member, |out| {
            let mut left = entry.size();
            let mut buf = [0; 65536];
            loop {
                active().map_err(std::io::Error::other)?;
                let n = entry.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                left = left
                    .checked_sub(n as u64)
                    .ok_or_else(|| std::io::Error::other(limit()))?;
                out.write_all(&buf[..n])?;
            }
            if left != 0 {
                return Err(std::io::Error::other(invalid()));
            }
            out.flush()
        });
        if let Ok(path) = result {
            handle(&path)?;
        } else {
            active()?;
            return Err(tr(
                "не удалось проверить crc или записать файл zip",
                "zip crc check or file write failed",
            ));
        }
    }
    Ok(())
}
