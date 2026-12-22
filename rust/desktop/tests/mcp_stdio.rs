//! End-to-end stdio -> HTTP -> queue on an isolated loopback port.
#![cfg(debug_assertions)]
use serde_json::{json, Value};
use std::{
    io::{BufRead, BufReader, Write},
    process::{Command, Stdio},
    sync::Arc,
    time::Duration,
};
use vgd::{appinfo, ipc, mcp::Policy, queue::Runner};

#[test]
fn mcp_stdio_queue() {
    // The global SQLite handle lives until process exit on Windows. Own the
    // temporary directory from the parent so cleanup happens after that exit.
    if std::env::var_os("VGD_MCP_CHILD").is_none() {
        let root = std::env::temp_dir().join(format!("vgd-mcp-{}", rand::random::<u64>()));
        std::fs::create_dir(&root).unwrap();
        let status = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "mcp_stdio_queue"])
            .env("VGD_MCP_CHILD", "1")
            .env("APPDATA", &root)
            .status()
            .unwrap();
        std::fs::remove_dir_all(root).unwrap();
        assert!(status.success());
        return;
    }
    let root = std::path::PathBuf::from(std::env::var_os("APPDATA").unwrap());
    exercise(root, false);
}

#[test]
#[ignore = "online: downloads public test media to target/mcp-live-*"]
fn mcp_live_downloads() {
    let root = std::env::current_dir()
        .unwrap()
        .parent()
        .unwrap()
        .join("target")
        .join(format!("mcp-live-{}", rand::random::<u64>()));
    std::fs::create_dir(&root).unwrap();
    println!("test profile {}", root.display());
    exercise(root, true);
}

fn exercise(root: std::path::PathBuf, live: bool) {
    let probe = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let profile = root.join("VeryGoodDownloader");
    assert!(appinfo::init(appinfo::Paths {
        data_dir: Some(profile),
        default_out: Some(root.join("out")),
        tools: if live {
            vec![]
        } else {
            vec![(
                "yt-dlp".into(),
                appinfo::Tool {
                    program: root.join("intentionally-missing.exe"),
                    prefix: vec![],
                },
            )]
        },
        ..Default::default()
    }));
    let mut p = Policy::default();
    p.test_port = Some(probe.local_addr().unwrap().port());
    p.enabled = true;
    p.search = live;
    p.download = true;
    p.control = true;
    p.history = true;
    p.save().unwrap();
    let mut settings = vgd::settings::Settings::default();
    settings.p2p_enabled = false;
    settings.telegram_channels_enabled = false;
    settings.music_out_dir = root.join("music").to_string_lossy().into_owned();
    let runner = Arc::new(Runner::new(settings, Arc::new(|_, _| {})));
    let worker = runner.clone();
    let server = std::thread::spawn(move || {
        for _ in 0..if live { 1000 } else { 2 } {
            let (socket, addr) = probe.accept().unwrap();
            if live && socket.peek(&mut [0]).unwrap_or(0) == 0 {
                break;
            }
            socket
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            ipc::handle(socket, addr.ip(), &|m| {
                if let ipc::Incoming::Mcp(r) = m {
                    worker.with(|q| r.apply(q));
                }
            })
            .unwrap();
        }
    });
    let mut child = Command::new(env!("CARGO_BIN_EXE_vgd-mcp"))
        .env("APPDATA", &root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut id = 0;
    let mut call = |name: &str, args: Value| {
        id += 1;
        let msg = if name == "initialize" {
            json!({"jsonrpc":"2.0","id":id,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"test","version":"1"}}})
        } else {
            json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":name,"arguments":args}})
        };
        writeln!(input, "{msg}").unwrap();
        let mut line = String::new();
        out.read_line(&mut line).unwrap();
        let v: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(v["id"], id);
        v["result"].clone()
    };
    assert_eq!(call("initialize", json!({}))["serverInfo"]["name"], "vgd");
    if live {
        let mut passed = 0;
        for (search, key, query, tool, mut args) in [
            (
                "search_video",
                "videos",
                "Big Buck Bunny trailer Blender Foundation",
                "download_video",
                json!({"quality":"480p","format":"mp4"}),
            ),
            (
                "search_music",
                "tracks",
                "Kevin MacLeod Monkeys Spinning Monkeys",
                "download_music",
                json!({"quality":"medium","format":"mp3"}),
            ),
        ] {
            let results = call(search, json!({"query":query,"limit":3}));
            // A change in the ranking must never trigger an unrelated download.
            let expected = if key == "videos" {
                "https://www.youtube.com/watch?v=aqz-KE-bpKQ"
            } else {
                "https://www.deezer.com/track/2124184357"
            };
            let item = results["structuredContent"][key]
                .as_array()
                .and_then(|items| items.iter().find(|i| i["url"] == expected))
                .unwrap_or_else(|| panic!("fixture missing: {expected}"));
            println!("{tool}: {} {}", item["title"], item["url"]);
            args["url"] = item["url"].clone();
            let add = call(tool, args);
            let id = add["structuredContent"]["ids"][0]
                .as_u64()
                .expect("queue id");
            let mut last = String::new();
            for _ in 0..180 {
                let result = call("get_status", json!({"id":id}));
                let status = &result["structuredContent"];
                let state = status["state"].as_str().expect("job state");
                if last != state {
                    println!("{status}");
                    last = state.into();
                }
                if matches!(state, "done" | "error" | "cancelled") {
                    let jobs = runner.jobs();
                    let j = jobs.last().unwrap();
                    println!("files {:?}, error {}", j.files, j.error);
                    let extension = if key == "videos" { ".mp4" } else { ".mp3" };
                    if state == "done"
                        && status["files"] == 1
                        && j.files.len() == 1
                        && j.files[0].ends_with(extension)
                        && std::fs::metadata(&j.files[0]).is_ok_and(|m| m.len() > 0)
                    {
                        passed += 1
                    }
                    break;
                }
                std::thread::sleep(Duration::from_secs(2));
            }
        }
        drop(input);
        assert!(child.wait().unwrap().success());
        drop(std::net::TcpStream::connect(("127.0.0.1", p.test_port.unwrap())).unwrap());
        server.join().unwrap();
        assert_eq!(passed, 2);
        return;
    }
    let result = call(
        "download_audio",
        json!({"url":"https://youtu.be/abcdefghijk","format":"mp3"}),
    );
    assert_eq!(result["isError"], false, "{result}");
    let job = result["structuredContent"]["ids"][0].as_u64().unwrap();
    let jobs = runner.jobs();
    assert_eq!(jobs.len(), 1);
    assert!(jobs[0].opts.audio_only);
    assert_eq!(
        jobs[0].opts.music_file_format,
        Some(vgd::settings::MusicFileFormat::Mp3)
    );
    let status = call("get_status", json!({"id":job}));
    assert_eq!(status["structuredContent"]["id"], job, "{status}");
    p.enabled = false;
    p.save().unwrap();
    assert_eq!(
        call("get_queue", json!({}))["content"][0]["text"],
        "mcp_disabled"
    );
    drop(input);
    assert!(child.wait().unwrap().success());
    server.join().unwrap();
    drop(runner);
}
