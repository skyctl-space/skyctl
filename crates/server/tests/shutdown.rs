//! The real binary on the simulators stops on SIGTERM within seconds, with every simulated device open and a browser-like status socket that keeps
//! answering (the box of 2026-12-22 sat 3 minutes after "connections still open 5 s after the stop signal" until systemd killed it), and writes the
//! clean-stop record the cooler restore reads at the next start.
#![cfg(unix)]

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const BIN: &str = env!("CARGO_BIN_EXE_skyctl-server");

fn request(port: u16, method: &str, path: &str, body: &str) -> (String, String) {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
    write!(s, "{method} {path} HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
    let mut raw = Vec::new();
    let _ = s.read_to_end(&mut raw);
    let text = String::from_utf8_lossy(&raw).into_owned();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    (head.to_string(), body.to_string())
}

fn post_ok(port: u16, path: &str, body: &str) {
    let (head, text) = request(port, "POST", path, body);
    assert!(head.starts_with("HTTP/1.1 200"), "POST {path}: {head}\n{text}");
}

/// A status socket as a page keeps it: upgraded, then a masked ping every 500 ms so the server always hears from it (it is never dropped as dead).
fn open_status_socket(port: u16, stop: Arc<AtomicBool>) -> std::thread::JoinHandle<()> {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(s, "GET /api/ws HTTP/1.1\r\nHost: localhost\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n").unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let mut head = Vec::new();
    let mut b = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        s.read_exact(&mut b).unwrap();
        head.push(b[0]);
    }
    let head = String::from_utf8_lossy(&head).into_owned();
    assert!(head.starts_with("HTTP/1.1 101"), "the status socket opens: {head}");
    let mut reader = s.try_clone().unwrap();
    std::thread::spawn(move || {
        let mut sink = [0u8; 65536];
        reader.set_read_timeout(Some(Duration::from_millis(200))).unwrap();
        while !stop.load(Ordering::Relaxed) {
            if s.write_all(&[0x89, 0x80, 1, 2, 3, 4]).is_err() { return; }
            let t = Instant::now();
            while t.elapsed() < Duration::from_millis(500) {
                match reader.read(&mut sink) {
                    Ok(0) => return,
                    Ok(_) => {}
                    Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
                    Err(_) => return,
                }
            }
        }
    })
}

/// A preview stream held open, as a page's picture does.
fn open_preview(port: u16) -> TcpStream {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(s, "GET /stream.mjpg HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap();
    s
}

struct Server(Child);
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start(tmp: &Path) -> (Server, u16) {
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let child = Command::new(BIN)
        .args(["--bind", &format!("127.0.0.1:{port}"), "--data-dir"])
        .arg(tmp.join("data"))
        .arg("--config-file")
        .arg(tmp.join("config.json"))
        .arg("--state-dir")
        .arg(tmp.join("state"))
        .env("SKYCTL_REMOTE_BIND", "off")
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("the server starts");
    let deadline = Instant::now() + Duration::from_secs(30);
    while TcpStream::connect(("127.0.0.1", port)).is_err() {
        assert!(Instant::now() < deadline, "the server did not come up");
        std::thread::sleep(Duration::from_millis(100));
    }
    (Server(child), port)
}

#[test]
fn sigterm_with_every_simulator_open_and_a_page_connected_stops_within_seconds() {
    let tmp = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("shutdown-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let (mut srv, port) = start(&tmp);

    post_ok(port, "/api/camera/open", r#"{"driver":"simulator","id":"sim0"}"#);
    post_ok(port, "/api/mount/connect", r#"{"driver":"simulator"}"#);
    post_ok(port, "/api/filter-wheel/open", r#"{"driver":"simulator","id":"0"}"#);
    post_ok(port, "/api/rotator/open", r#"{"driver":"simulator","id":"0"}"#);
    post_ok(port, "/api/focuser/open", r#"{"driver":"simulator","id":"sim_eaf"}"#);
    let (_, list) = request(port, "GET", "/api/guide-camera/list", "");
    let list: serde_json::Value = serde_json::from_str(&list).unwrap_or_default();
    if let Some(g) = list.as_array().and_then(|a| a.iter().find(|d| d["driver"] == "simulator-guide")) {
        post_ok(port, "/api/guide-camera/connect", &serde_json::json!({ "driver": "simulator-guide", "id": g["id"] }).to_string());
    }

    let stop = Arc::new(AtomicBool::new(false));
    let socket = open_status_socket(port, stop.clone());
    let _preview = open_preview(port);
    std::thread::sleep(Duration::from_secs(2)); // frames flow, the socket has sent its pings

    let t = Instant::now();
    assert_eq!(unsafe { libc::kill(srv.0.id() as i32, libc::SIGTERM) }, 0);
    let status = loop {
        if let Some(st) = srv.0.try_wait().unwrap() { break st; }
        assert!(t.elapsed() < Duration::from_secs(20), "the server did not exit within 20 s of SIGTERM (systemd would kill it at TimeoutStopSec)");
        std::thread::sleep(Duration::from_millis(100));
    };
    stop.store(true, Ordering::Relaxed);
    let _ = socket.join();
    eprintln!("the server exited {:.1} s after SIGTERM ({status})", t.elapsed().as_secs_f64());
    assert!(status.success(), "a clean stop exits 0: {status}");

    let cfg: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(tmp.join("config.json")).unwrap()).unwrap();
    assert!(cfg["cooler_stopped"]["at"].as_u64().is_some(), "the clean-stop record is written: {cfg}");
    let _ = std::fs::remove_dir_all(&tmp);
}
