use serde_json::Value;
use std::io::Write;
use std::process::ChildStdin;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::sync::{Mutex, MutexGuard, TryLockError};
use std::time::{Duration, Instant};
use vgd_core::downloader::{music_step_cancelled, music_step_remaining};

fn wait_slice(end: Instant) -> Option<Duration> {
    let now = Instant::now();
    let remaining = end.saturating_duration_since(now);
    let remaining = remaining.min(music_step_remaining().unwrap_or(remaining));
    (!music_step_cancelled() && !remaining.is_zero())
        .then_some(remaining.min(Duration::from_millis(100)))
}

pub(crate) fn lock<T>(agent: &Mutex<T>, end: Instant) -> Option<MutexGuard<'_, T>> {
    loop {
        let pause = wait_slice(end)?;
        match agent.try_lock() {
            Ok(guard) => return Some(guard),
            Err(TryLockError::Poisoned(err)) => return Some(err.into_inner()),
            Err(TryLockError::WouldBlock) => std::thread::sleep(pause),
        }
    }
}

pub(crate) fn receive<T>(rx: &Receiver<T>, end: Instant) -> Option<T> {
    loop {
        match rx.recv_timeout(wait_slice(end)?) {
            Ok(value) => return Some(value),
            Err(RecvTimeoutError::Disconnected) => return None,
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

pub(crate) fn request_pipe(mut stdin: ChildStdin) -> SyncSender<Value> {
    let (tx, rx) = mpsc::sync_channel(1);
    std::thread::spawn(move || {
        for request in rx {
            if writeln!(stdin, "{request}").and_then(|_| stdin.flush()).is_err() {
                break;
            }
        }
    });
    tx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_agent_waits_end_at_the_deadline() {
        let (_tx, rx) = mpsc::channel::<()>();
        let lockable = Mutex::new(());
        let _held = lockable.lock().unwrap();
        let start = Instant::now();
        assert_eq!(receive(&rx, start + Duration::from_millis(25)), None);
        assert!(lock(&lockable, start + Duration::from_millis(50)).is_none());
        assert!(start.elapsed() < Duration::from_secs(1));
    }
}
