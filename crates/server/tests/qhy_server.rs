//! The server with the `qhy` feature against a FAKE libqhyccd (built here from the camera crate's `tests/fake_qhy/lib.rs`): the real binary is started with the fake
//! named by `RUSTFLARE_QHY_LIB`, a QHY device on a fake USB bus, and the API is asked what a user's page asks: the camera list, opening a camera, its controls, frames,
//! the SDK status of the About block; and `--diag-cameras` is run as its own process. No QHY camera was involved (ADR 0055).
#![cfg(feature = "qhy")]

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const BIN: &str = env!("CARGO_BIN_EXE_rustflare-server");

fn build_fake(out: &Path) -> PathBuf {
    std::fs::create_dir_all(out).unwrap();
    let so = out.join(format!("libfakeqhy.{}", std::env::consts::DLL_EXTENSION));
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../camera/tests/fake_qhy/lib.rs");
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".into());
    let st = Command::new(rustc).args(["--crate-type", "cdylib", "--edition", "2021", "-O", "--crate-name", "fakeqhy", "-o"]).arg(&so).arg(&src).status().expect("rustc runs");
    assert!(st.success(), "the fake libqhyccd builds");
    so
}

fn plug_qhy(sysfs: &Path) {
    let d = sysfs.join("1-2");
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("idVendor"), "1618\n").unwrap();
    std::fs::write(d.join("idProduct"), "0586\n").unwrap();
    std::fs::write(d.join("devnum"), "4\n").unwrap();
}

fn http(port: u16, method: &str, path: &str, body: &str) -> serde_json::Value {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    write!(s, "{method} {path} HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
    let mut raw = Vec::new();
    s.read_to_end(&mut raw).unwrap();
    let text = String::from_utf8_lossy(&raw).into_owned();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    assert!(head.starts_with("HTTP/1.1 200"), "{method} {path}: {head}\n{body}");
    let body = if head.to_lowercase().contains("transfer-encoding: chunked") {
        // one or more chunks: size line, data, CRLF
        let mut out = String::new();
        let mut rest = body;
        while let Some((size, tail)) = rest.split_once("\r\n") {
            let n = usize::from_str_radix(size.trim(), 16).unwrap_or(0);
            if n == 0 { break; }
            out.push_str(&tail[..n]);
            rest = &tail[n + 2..];
        }
        out
    } else {
        body.to_string()
    };
    serde_json::from_str(&body).unwrap_or(serde_json::Value::Null)
}

struct Server(Child);
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start(tmp: &Path, so: &Path, sysfs: &Path) -> (Server, u16) {
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let child = Command::new(BIN)
        .args(["--bind", &format!("127.0.0.1:{port}"), "--data-dir"])
        .arg(tmp.join("data"))
        .arg("--config-file")
        .arg(tmp.join("config.json"))
        .env("RUSTFLARE_QHY_LIB", so)
        .env("RUSTFLARE_USB_SYSFS", sysfs)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("the server starts");
    let deadline = Instant::now() + Duration::from_secs(20);
    while TcpStream::connect(("127.0.0.1", port)).is_err() {
        assert!(Instant::now() < deadline, "the server did not come up");
        std::thread::sleep(Duration::from_millis(100));
    }
    (Server(child), port)
}

#[test]
fn a_qhy_camera_through_the_server_and_the_diagnostic_tool() {
    let tmp = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("qhy-server-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let so = build_fake(&tmp);
    let sysfs = tmp.join("sysfs");
    std::fs::create_dir_all(&sysfs).unwrap();

    // ---- no QHY device on the bus: no QHY camera listed and the library untouched (the status names the packaged version, loaded: false)
    {
        let (_srv, port) = start(&tmp, &so, &sysfs);
        let cams = http(port, "GET", "/api/cameras", "");
        assert!(cams.as_array().unwrap().iter().all(|c| c["driver"] != "qhy"), "{cams}");
        let st = http(port, "GET", "/api/status", "");
        assert_eq!(st["qhy_sdk"]["loaded"], false);
        assert_eq!(st["qhy_sdk"]["version"], "26.07.28");
    }

    // ---- a QHY device on the bus
    plug_qhy(&sysfs);
    {
        let (_srv, port) = start(&tmp, &so, &sysfs);
        let cams = http(port, "GET", "/api/cameras", "");
        let qhy: Vec<&serde_json::Value> = cams.as_array().unwrap().iter().filter(|c| c["driver"] == "qhy").collect();
        assert_eq!(qhy.iter().map(|c| c["name"].as_str().unwrap()).collect::<Vec<_>>(), ["QHY5III585C", "QHY268M"], "{cams}");
        let id = qhy[0]["id"].as_str().unwrap().to_string();
        let r = http(port, "POST", "/api/camera/open", &format!(r#"{{"driver":"qhy","id":"{id}"}}"#));
        assert!(r.get("error").is_none(), "{r}");
        // frames flow: the status says so, with the colour pattern, the controls the camera reports and the sensor size
        let deadline = Instant::now() + Duration::from_secs(20);
        let st = loop {
            let st = http(port, "GET", "/api/status", "");
            if st["camera"]["frames"].as_u64().unwrap_or(0) >= 3 {
                break st;
            }
            assert!(Instant::now() < deadline, "no frames: {}", st["camera"]);
            std::thread::sleep(Duration::from_millis(100));
        };
        let c = &st["camera"];
        assert_eq!((c["driver"].as_str(), c["name"].as_str(), c["bayer"].as_str()), (Some("qhy"), Some("QHY5III585C"), Some("RGGB")));
        assert_eq!((c["width"].as_u64(), c["height"].as_u64()), (Some(640), Some(480)));
        let ids: Vec<&str> = c["controls"].as_array().unwrap().iter().map(|d| d["id"].as_str().unwrap()).collect();
        for want in ["exposure_us", "gain", "offset", "usb_traffic", "usb_speed", "high_bit_depth"] {
            assert!(ids.contains(&want), "{want} in {ids:?}");
        }
        assert_eq!(c["binning_modes"], serde_json::json!([1, 2]));
        // the engine reads the temperature every few seconds
        let deadline = Instant::now() + Duration::from_secs(15);
        while http(port, "GET", "/api/status", "")["camera"]["temperature_c"] != 21.5 {
            assert!(Instant::now() < deadline, "no temperature");
            std::thread::sleep(Duration::from_millis(200));
        }
        assert_eq!(c["cooler"]["available"], false, "stage A offers no cooler control");
        // the About block: the loaded library's own version, not the bundled copy (a fake), and no SDK problem
        // (the status reads the library's state every few seconds)
        let deadline = Instant::now() + Duration::from_secs(15);
        let st = loop {
            let st = http(port, "GET", "/api/status", "");
            if st["qhy_sdk"]["loaded"] == true {
                break st;
            }
            assert!(Instant::now() < deadline, "the SDK never showed as loaded: {}", st["qhy_sdk"]);
            std::thread::sleep(Duration::from_millis(200));
        };
        assert_eq!(st["qhy_sdk"]["version"], "26.07.28");
        assert_eq!(st["qhy_sdk"]["bundled"], false);
        assert!(st["camera_sdk"].as_array().unwrap().is_empty(), "{}", st["camera_sdk"]);
        // a setting travels to the camera
        let r = http(port, "PUT", "/api/camera/control", r#"{"id":"gain","value":40}"#);
        assert!(r.get("error").is_none(), "{r}");
        std::thread::sleep(Duration::from_millis(500));
        let st = http(port, "GET", "/api/status", "");
        let gain = st["camera"]["controls"].as_array().unwrap().iter().find(|d| d["id"] == "gain").unwrap()["value"].as_f64().unwrap();
        assert_eq!(gain, 40.0);
        let r = http(port, "POST", "/api/camera/close", "{}");
        assert!(r.get("error").is_none(), "{r}");
    }

    // ---- the diagnostic tool, in a process of its own: both cameras open, give frames, and the cooler was read, not written
    let run = |lib: &Path| {
        let out = Command::new(BIN).arg("--diag-cameras").env("RUSTFLARE_QHY_LIB", lib).env("RUSTFLARE_USB_SYSFS", &sysfs).output().unwrap();
        (out.status.code(), String::from_utf8_lossy(&out.stdout).into_owned())
    };
    let (code, out) = run(&so);
    assert_eq!(code, Some(0), "{out}");
    assert!(out.contains("driver qhy: 2 camera(s) listed"), "{out}");
    assert!(out.contains("driver qhy: QHY SDK 26.07.28 (26.7.28.99) loaded from") && out.contains("(not the bundled copy)"), "{out}");
    assert_eq!(out.matches("10 of 10 frames").count(), 2, "{out}");
    assert!(out.contains("cooler present: power 0 % (off)") && out.contains("sent no cooler command"), "{out}");

    // ---- a library that cannot be loaded, with a QHY device on the bus: said, not silent
    let (code, out) = run(Path::new("/nonexistent/libqhyccd.so.20"));
    assert_eq!(code, Some(1), "{out}");
    assert!(out.contains("driver qhy: QHY SDK NOT LOADED") && out.contains("driver qhy: PROBLEM"), "{out}");
}
