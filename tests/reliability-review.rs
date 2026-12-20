//! Standalone review probes. Run with an isolated APPDATA and HTTPS_PROXY set
//! to an unreachable loopback port (see docs/REGRESSION_REVIEW_RU.md).
use std::sync::{mpsc, Arc};
use std::time::Duration;
use vgd_core::downloader::Downloader;
use vgd_core::queue::{Event, Queue, State};
use vgd_core::settings::{JobOpts, ProxyMode, Settings};

fn queue() -> (Queue, mpsc::Receiver<Event>) {
    let root = std::env::var_os("VGD_REVIEW_DIR").expect("temporary profile required");
    assert_eq!(std::env::var_os("APPDATA"), Some(root.clone()));
    let (tx, rx) = mpsc::channel();
    let settings = Settings {
        out_dir: std::path::PathBuf::from(root)
            .join("media")
            .display()
            .to_string(),
        cookies: "none".into(),
        ..Settings::default()
    };
    (
        Queue::new(
            settings,
            Arc::new(move |e| {
                let _ = tx.send(e);
            }),
        ),
        rx,
    )
}

#[test]
fn parallel_http_routes_survive_settings_reload() {
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    let root = std::path::PathBuf::from(std::env::var_os("VGD_REVIEW_DIR").unwrap());
    assert_eq!(std::env::var_os("APPDATA").unwrap(), root.as_os_str());
    // Stop after the first progress callback, before launching any external tools.
    let blocked = root.join("not-a-directory");
    std::fs::write(&blocked, b"fixture").unwrap();
    let proxy = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", proxy.local_addr().unwrap());
    let barrier = Arc::new(std::sync::Barrier::new(2));
    let url = "http://127.0.0.1:18934/route.txt";
    std::thread::scope(|s| {
        proxy.set_nonblocking(true).unwrap();
        s.spawn(move || {
            let deadline = std::time::Instant::now() + Duration::from_secs(8);
            let mut socket = loop {
                match proxy.accept() {
                    Ok((socket, _)) => break socket,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        assert!(std::time::Instant::now() < deadline, "proxy never reached");
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    Err(e) => panic!("{e}"),
                }
            };
            socket.set_nonblocking(false).unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            socket
                .set_write_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            for expected in [
                "CONNECT 127.0.0.1:18934 HTTP/1.1",
                "GET /route.txt HTTP/1.1",
            ] {
                let mut lines = BufReader::new(&socket).lines();
                assert_eq!(lines.next().unwrap().unwrap(), expected);
                for line in lines {
                    if line.unwrap().is_empty() {
                        break;
                    }
                }
                if expected.starts_with("CONNECT") {
                    socket
                        .write_all(b"HTTP/1.1 200 Connection established\r\n\r\n")
                        .unwrap();
                }
            }
            socket
                .write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nproxy",
                )
                .unwrap();
        });
        for (mode, expected) in [(ProxyMode::Direct, "origin"), (ProxyMode::Global, "proxy")] {
            let settings = Settings {
                out_dir: blocked.display().to_string(),
                proxy_mode: mode,
                p2p_socks: address.clone(),
                ..Settings::default()
            };
            let gate = barrier.clone();
            s.spawn(move || {
                let mut dl = Downloader::new(
                    settings,
                    Arc::new(move |_| {
                        gate.wait();
                        let _ = Settings::load();
                        gate.wait();
                        let result = vgd_core::http::get(url)
                            .timeout(5)
                            .retries(0)
                            .text()
                            .unwrap();
                        assert_eq!(result.trim(), expected);
                    }),
                    Arc::new(|_| {}),
                );
                assert!(dl.run(url).is_err());
            });
        }
    });
}

#[test]
fn direct_skips_offline_system_proxy() {
    assert_eq!(std::env::var("HTTPS_PROXY").unwrap(), "http://127.0.0.1:1");
    let (mut q, rx) = queue();
    let id = q.add(
        "http://127.0.0.1:18934/regtest.mp4".into(),
        JobOpts {
            proxy_mode: Some(ProxyMode::Direct),
            ..Default::default()
        },
        None,
        None,
    );
    q.start();
    let deadline = std::time::Instant::now() + Duration::from_secs(45);
    loop {
        let event = rx
            .recv_timeout(deadline.saturating_duration_since(std::time::Instant::now()))
            .expect("download did not finish");
        q.handle(event);
        let job = q.job(id).unwrap();
        if job.stage == "wait" {
            let reason = job.message.clone();
            q.stop_all();
            panic!("Direct blocked: {reason}");
        }
        if !job.state.is_active() {
            assert_eq!(job.state, State::Done, "{}", job.error);
            assert_eq!(job.files.len(), 1);
            break;
        }
    }
}

#[test]
fn manual_pause_survives_system_pause_before_finish() {
    let (mut q, _) = queue();
    let id = q.add(
        "https://example.invalid/track".into(),
        JobOpts::default(),
        None,
        None,
    );
    q.handle(Event::AttemptStarted(id, 1));
    q.sync();
    q.pause(id);
    q.pause_system();
    q.handle(Event::AttemptFinish(id, 1, State::Cancelled, vec![], None));
    assert_eq!(q.job(id).unwrap().state, State::Paused);
    assert!(!q.recoverable(id), "manual pause became auto-resumable");
}

#[test]
fn system_resume_before_worker_finish_is_not_lost() {
    let (mut q, _) = queue();
    let id = q.add(
        "http://127.0.0.1:18934/regtest.mp4".into(),
        JobOpts::default(),
        None,
        None,
    );
    q.handle(Event::AttemptStarted(id, 1));
    q.sync();
    q.pause_system();
    q.resume_system();
    q.handle(Event::AttemptFinish(id, 1, State::Cancelled, vec![], None));
    let state = q.job(id).unwrap().state;
    q.stop_all();
    assert!(matches!(state, State::Queued | State::Running), "{state:?}");
}

#[test]
fn deferred_resume_yields_to_newer_actions() {
    for action in ["pause", "cancel", "interrupt", "shutdown", "done"] {
        let (mut q, _) = queue();
        let id = q.add(
            "http://127.0.0.1:18934/regtest.mp4".into(),
            JobOpts::default(),
            None,
            None,
        );
        q.handle(Event::AttemptStarted(id, 1));
        q.sync();
        q.pause_system();
        q.resume_system();
        match action {
            "pause" => q.pause(id),
            "cancel" => {
                q.cancel(id);
            }
            "interrupt" => q.pause_system(),
            "shutdown" => q.stop_all(),
            _ => {}
        }
        let finish = if action == "done" {
            State::Done
        } else {
            State::Cancelled
        };
        q.handle(Event::AttemptFinish(id, 1, finish, vec![], None));
        let expected = match action {
            "done" => State::Done,
            "cancel" => State::Cancelled,
            _ => State::Paused,
        };
        assert_eq!(q.job(id).unwrap().state, expected, "{action}");
        assert_eq!(
            q.recoverable(id),
            matches!(action, "interrupt" | "shutdown"),
            "{action}"
        );
    }
}
