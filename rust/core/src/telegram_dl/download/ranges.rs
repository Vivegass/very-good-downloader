//! Seekable view of an attachment. Only fetch aligned Telegram pages.
use super::*;
use std::io::{self, Read, Seek, SeekFrom};

pub(crate) struct Pages<F> {
    size: u64,
    pos: u64,
    page: Option<(u64, Vec<u8>)>,
    remaining: usize,
    exhausted: bool,
    fetch: F,
}

impl<F: FnMut(u64) -> io::Result<Vec<u8>>> Pages<F> {
    pub(crate) fn new(size: u64, fetch: F) -> Self {
        Self {
            size,
            pos: 0,
            page: None,
            exhausted: false,
            remaining: super::super::candidate::MAX_DIRECT as usize,
            fetch,
        }
    }
}

impl<F> Seek for Pages<F> {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        self.pos = match from {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::End(n) => self.size.checked_add_signed(n),
            SeekFrom::Current(n) => self.pos.checked_add_signed(n),
        }
        .ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.pos)
    }
}

impl<F: FnMut(u64) -> io::Result<Vec<u8>>> Read for Pages<F> {
    fn read(&mut self, dst: &mut [u8]) -> io::Result<usize> {
        if self.pos >= self.size || dst.is_empty() {
            return Ok(0);
        }
        let base = self.pos / CHUNK_SIZE as u64 * CHUNK_SIZE as u64;
        if self.page.as_ref().map(|p| p.0) != Some(base) {
            let expected = (self.size - base).min(CHUNK_SIZE as u64) as usize;
            self.remaining = self.remaining.checked_sub(expected).ok_or_else(|| {
                self.exhausted = true;
                io::ErrorKind::FileTooLarge
            })?;
            let bytes = (self.fetch)(base)?;
            if bytes.len() != expected {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            self.page = Some((base, bytes));
        }
        let mut bytes = &self.page.as_ref().unwrap().1[(self.pos - base) as usize..];
        let n = bytes.read(dst)?;
        self.pos += n as u64;
        Ok(n)
    }
}

// Use the existing multi-thread p2p runtime while zip performs synchronous seeks.
pub(crate) fn selected_zip(
    transport: &TelegramTransport,
    sourced: &SourcedCandidate,
    directory: &Path,
    deadline: &OperationDeadline,
    title: &str,
    track: impl FnMut(&Path),
) -> Result<Result<Vec<PathBuf>, &'static str>, DownloadError> {
    let backend = GrammersFileBackend::new(transport);
    selected_with(&backend, sourced, directory, deadline, title, track)
}

pub(super) fn selected_with(
    backend: &dyn FileBackend,
    sourced: &SourcedCandidate,
    directory: &Path,
    deadline: &OperationDeadline,
    title: &str,
    mut track: impl FnMut(&Path),
) -> Result<Result<Vec<PathBuf>, &'static str>, DownloadError> {
    tokio::task::block_in_place(|| {
        let runtime = tokio::runtime::Handle::current();
        let mut candidate = sourced.candidate.clone();
        let mut refreshed = false;
        let mut failure = None;
        let mut reader = Pages::new(candidate.size as u64, |offset| {
            if failure.is_some() {
                return Err(io::ErrorKind::Other.into());
            }
            runtime.block_on(async {
                let result = get_chunk_with_retry(backend,&candidate,offset,CHUNK_SIZE,deadline.clone()).await;
                if !refreshed && matches!(&result,Err(DownloadError::Rpc(name)) if is_stale_reference(name)) {
                    refreshed = true;
                    let updated = backend.refresh(sourced,deadline.clone()).await?;
                    verify_refreshed(&candidate,&updated)?;
                    candidate = updated;
                    return get_chunk_with_retry(backend,&candidate,offset,CHUNK_SIZE,deadline.clone()).await;
                }
                result
            }).map_err(|error| {
                failure = Some(error);
                io::Error::from(io::ErrorKind::Other)
            })
        });
        let mut paths = Vec::new();
        let result = super::super::archive::visit(
            &mut reader,
            directory,
            &sourced.candidate,
            deadline,
            Some(title),
            |path| {
                track(path);
                paths.push(path.to_owned());
                Ok(())
            },
        );

        deadline.ensure_active()?;
        if reader.exhausted {
            return Ok(Err(crate::i18n::tr(
                "превышен лимит чтения zip",
                "zip read limit exceeded",
            )));
        }
        if let Some(error) = failure {
            return Err(error);
        }
        Ok(result.map(|_| paths))
    })
}

#[test]
fn telegram_zip_page_boundaries() {
    let size = (3u64 << 30) + 2;
    let mut reads = Vec::new();
    let mut reader = Pages::new(size, |off| {
        reads.push(off);
        Ok(vec![7; (size - off).min(CHUNK_SIZE as u64) as usize])
    });
    assert!(reader.seek(SeekFrom::Current(-1)).is_err());
    reader.seek(SeekFrom::End(-3)).unwrap();
    let mut buf = [0; 3];
    reader.read_exact(&mut buf).unwrap();
    assert_eq!(buf, [7; 3]);
    assert_eq!(reader.read(&mut buf).unwrap(), 0);
    reader.rewind().unwrap();
    reader.remaining = 0;
    assert!(reader.read(&mut buf).is_err());
    assert_eq!(reads, [size - 2 - CHUNK_SIZE as u64, size - 2]);
    assert!(Pages::new(3, |_| Ok(vec![1])).read(&mut buf).is_err());
}
