use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub(crate) struct Staged(pub PathBuf);

impl Staged {
    pub fn new(target: &Path) -> io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        for _ in 0..1024 {
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let mut path = target.with_file_name(format!(".vgd-{}-{id}", std::process::id()));
            if let Some(ext) = target.extension() {
                path.set_extension(ext);
            }
            match File::create_new(&path) {
                Ok(_) => return Ok(Self(path)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(io::ErrorKind::AlreadyExists.into())
    }

    pub fn publish(&self, target: &Path, replace: bool) -> io::Result<()> {
        let file = File::options().read(true).write(true).open(&self.0)?;
        let size = file.metadata()?.len();
        if size == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        file.sync_all()?;
        if replace {
            drop(file);
            return fs::rename(&self.0, target);
        }
        publish_new(&self.0, target, file, size)
    }
}

pub(crate) fn publish_new(
    source: &Path,
    target: &Path,
    mut file: File,
    size: u64,
) -> io::Result<()> {
    match fs::hard_link(source, target) {
        Ok(()) => return Ok(()),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Err(e),
        // Android shared storage and FAT may not support links.
        Err(_) => {}
    }
    let mut dest = File::create_new(target)?;
    let result = io::copy(&mut file, &mut dest).and_then(|n| {
        if n != size {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        dest.sync_all()
    });
    if result.is_err() {
        drop(dest);
        fs::remove_file(target)?;
    }
    result
}

impl Drop for Staged {
    fn drop(&mut self) {
        if let Err(e) = fs::remove_file(&self.0) {
            if e.kind() != io::ErrorKind::NotFound {
                eprintln!("{e}");
            }
        }
    }
}

pub(super) fn flac_header(path: &Path) -> io::Result<bool> {
    let mut buf = [0; 4];
    match File::open(path)?.read_exact(&mut buf) {
        Ok(()) => Ok(&buf == b"fLaC"),
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => Ok(false),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn staged_replacement_and_conflict() {
        let original = Staged::new(&std::env::temp_dir().join("original.mp4")).unwrap();
        fs::write(&original.0, b"old").unwrap();
        let output = Staged::new(&original.0).unwrap();
        assert!(output.publish(&original.0, true).is_err());
        fs::write(&output.0, b"new").unwrap();
        assert!(output.publish(&original.0, false).is_err());
        assert!(output
            .publish(&original.0.join("missing.mp4"), true)
            .is_err());
        assert_eq!(fs::read(&original.0).unwrap(), b"old");
        output.publish(&original.0, true).unwrap();
        assert_eq!(fs::read(&original.0).unwrap(), b"new");
    }

    #[test]
    fn staged_abort_and_header() {
        let tmp = Staged::new(&std::env::temp_dir().join("sample.flac")).unwrap();
        let path = tmp.0.clone();
        for bytes in [b"".as_slice(), b"fL", b"RIFF", b"fLaCdata"] {
            fs::write(&path, bytes).unwrap();
            assert_eq!(flac_header(&path).unwrap(), bytes.starts_with(b"fLaC"));
        }
        drop(tmp);
        assert_eq!(
            flac_header(&path).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
        assert!(flac_header(path.parent().unwrap()).is_err());
    }
}
