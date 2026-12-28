use super::{Settings, Value};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

fn lock(path: &Path) -> io::Result<File> {
    fs::create_dir_all(path.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path.with_extension("lock"))?;
    file.lock()?;
    Ok(file)
}

pub(crate) fn atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let mut opts = OpenOptions::new();
    opts.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let (tmp, mut file) = loop {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let tmp = path.with_extension(format!("{}-{n}.tmp", std::process::id()));
        match opts.open(&tmp) {
            Ok(file) => break (tmp, file),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    };
    let result = (|| {
        if let Ok(metadata) = path.metadata() {
            file.set_permissions(metadata.permissions())?;
        }
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        if let Err(e) = fs::remove_file(tmp) {
            eprintln!("settings.json: {e}");
        }
    }
    result?;
    #[cfg(unix)]
    File::open(path.parent().unwrap())?.sync_all()?;
    Ok(())
}

fn read(path: &Path) -> io::Result<Value> {
    let raw = fs::read_to_string(path)?;
    let value: Value = serde_json::from_str(raw.trim_start_matches('\u{feff}'))
        .map_err(|_| io::ErrorKind::InvalidData)?;
    if !value.is_object() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    serde_json::from_value::<Settings>(value.clone())?;
    Ok(value)
}

// Only called with the sidecar lock held. Never rotate corrupt bytes into the backup.
fn current(path: &Path) -> io::Result<Option<Value>> {
    match read(path) {
        Ok(v) => Ok(Some(v)),
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::InvalidData | io::ErrorKind::NotFound
            ) =>
        {
            match read(&path.with_extension("bak")) {
                Ok(mut v) => {
                    clear_pairing(&mut v);
                    atomic(path, &serde_json::to_vec_pretty(&v)?)?;
                    Ok(Some(v))
                }
                Err(b) if b.kind() == io::ErrorKind::NotFound && b.kind() == e.kind() => Ok(None),
                Err(_) => Err(e),
            }
        }
        Err(e) => Err(e),
    }
}

// A backup predates the last rotation or revocation. Never trust its credentials.
fn clear_pairing(value: &mut Value) {
    for key in ["lan_paired_token", "lan_cert_pin", "lan_pc_url"] {
        value[key] = Value::String(String::new());
    }
}

impl Settings {
    pub fn load_in(path: &Path) -> io::Result<Self> {
        let _lock = lock(path)?;
        let mut s = match current(path)? {
            Some(v) => serde_json::from_value::<Self>(v)?,
            None => Self::default(),
        };
        s.baseline = Some(serde_json::to_value(&s)?.into());
        Ok(s)
    }

    pub fn save_in(&mut self, path: &Path) -> io::Result<()> {
        let candidate = serde_json::to_value(&*self)?;
        let _lock = lock(path)?;
        let previous = current(path)?;
        let mut merged = previous.clone().unwrap_or_else(|| candidate.clone());
        for (key, value) in candidate.as_object().unwrap() {
            if self
                .baseline
                .as_ref()
                .is_none_or(|old| old.get(key) != Some(value))
            {
                merged[key] = value.clone();
            }
        }
        let mut saved: Self = serde_json::from_value(merged.clone())?;
        saved.baseline = Some(serde_json::to_value(&saved)?.into());
        let bytes = serde_json::to_vec_pretty(&merged)?;
        if previous.as_ref() != Some(&merged) {
            if let Some(mut old) = previous {
                clear_pairing(&mut old);
                atomic(
                    &path.with_extension("bak"),
                    &serde_json::to_vec_pretty(&old)?,
                )?;
            }
            atomic(path, &bytes)?;
        }
        *self = saved;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_store_recovery_and_failed_backup() {
        let dir = std::env::temp_dir().join(format!("vgd-store-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("settings.json");
        let mut s = Settings::load_in(&path).unwrap();
        s.lan_device_name = "first".into();
        s.save_in(&path).unwrap();
        let bak = path.with_extension("bak");
        fs::create_dir(&bak).unwrap();
        s.lan_device_name = "next".into();
        assert!(s.save_in(&path).is_err());
        assert_eq!(read(&path).unwrap()["lan_device_name"], "first");
        fs::remove_dir(&bak).unwrap();
        s.save_in(&path).unwrap();
        fs::write(&path, "{").unwrap();
        assert_eq!(Settings::load_in(&path).unwrap().lan_device_name, "first");
        fs::remove_file(bak).unwrap();
        fs::write(&path, "{").unwrap();
        assert!(Settings::load_in(&path).is_err());
        assert!(s.save_in(&path).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"{");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn settings_store_lan_rotation_revoke_and_backup() {
        let dir = std::env::temp_dir().join(format!("vgd-rotation-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("settings.json");
        let mut ipc = Settings::load_in(&path).unwrap();
        ipc.lan_paired_token = "old".into();
        ipc.save_in(&path).unwrap();
        let mut window = ipc.clone();
        for token in ["new", ""] {
            ipc.lan_paired_token = token.into();
            ipc.save_in(&path).unwrap();
            window.lan_bridge_enabled = !window.lan_bridge_enabled;
            window.save_in(&path).unwrap();
            assert_eq!(Settings::load_in(&path).unwrap().lan_paired_token, token);
            assert_eq!(read(&path.with_extension("bak")).unwrap()["lan_paired_token"], "");
        }
        fs::write(path.with_extension("bak"), r#"{"lan_paired_token":"old"}"#).unwrap();
        fs::write(&path, "{").unwrap();
        assert!(Settings::load_in(&path).unwrap().lan_paired_token.is_empty());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn settings_store_concurrent_snapshots() {
        let dir = std::env::temp_dir().join(format!("vgd-merge-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("settings.json");
        fs::write(&path, r#"{"future":42}"#).unwrap();
        let mut a = Settings::load_in(&path).unwrap();
        let mut b = a.clone();
        a.lan_paired_token = "test".into();
        b.lan_device_name = "phone".into();
        std::thread::scope(|scope| {
            scope.spawn(|| a.save_in(&path).unwrap());
            scope.spawn(|| b.save_in(&path).unwrap());
        });
        let value = read(&path).unwrap();
        assert_eq!(value["future"], 42);
        assert_eq!(value["lan_paired_token"], "test");
        assert_eq!(value["lan_device_name"], "phone");
        fs::remove_dir_all(dir).unwrap();
    }
}
