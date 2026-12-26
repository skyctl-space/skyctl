//! One zip with what is needed to find out why something does not work on Windows or macOS, made by the app's shell (also when the server does not
//! start, hangs or has crashed) or by the server (the web page's button). Everything in it passes [`redact::Redactor`].
//!
//! `state` is the app's folder (`%LOCALAPPDATA%\app.skyctl.desktop`, on a Mac `~/Library/Application Support/app.skyctl.desktop`): the settings, the logs, the pid file and the crash records. Files that
//! hold secrets (the password file, the reset code, the audit log, the read token) are never put in.

pub mod redact;

use std::io::{Read, Seek, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use redact::Redactor;
use serde_json::Value;

/// The newest part of a log that goes in.
const LOG_BYTES: u64 = 4 * 1024 * 1024;
const CRASHES_KEPT: usize = 10;
const CRASH_LINES: usize = 300;

pub struct Options<'a> {
    pub state: &'a Path,
    /// `skyctl-server.exe`: run for the libraries and, when no server answers, for the camera test.
    pub server_exe: &'a Path,
    pub port: u16,
    pub out: &'a Path,
    pub app_version: &'a str,
    /// Local date and time, as in file names.
    pub stamp: &'a str,
    /// Try the camera test when no server answers (a running server holds the cameras).
    pub camera_test: bool,
}

/// The exit code of a dead process, in words for the reader.
pub fn exit_text(code: Option<u32>) -> String {
    match code {
        None => "unknown (the app was not watching when it ended)".into(),
        Some(0) => "0 (it ended by itself, without an error)".into(),
        Some(c) => {
            let what = match c {
                0xC000_0005 => ": access violation (a crash in the program or in a maker's library)",
                0xC000_0135 => ": a DLL it needs was not found",
                0xC000_007B => ": a DLL of the wrong kind (32 bit) was found",
                0xC000_001D => ": illegal instruction",
                0xC000_00FD => ": stack overflow",
                0xC000_0374 => ": heap corruption",
                0xC000_0409 => ": the program stopped itself (fail fast, often a crash in a library)",
                0xC000_013A => ": ended with Ctrl+C",
                101 => ": a panic in SkyCtl (the log says where)",
                1 => ": an error at start, or ended from the Task Manager (the log says which)",
                _ => "",
            };
            format!("{c} (0x{c:08X}){what}")
        }
    }
}

/// The last `lines` lines of a file.
fn tail_lines(path: &Path, lines: usize) -> String {
    let t = tail(path, 256 * 1024).unwrap_or_default();
    let all: Vec<&str> = t.lines().collect();
    all[all.len().saturating_sub(lines)..].join("\n")
}

/// The newest `max` bytes of a file, from the start of a line.
fn tail(path: &Path, max: u64) -> Option<String> {
    let mut f = std::fs::File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    f.seek(std::io::SeekFrom::Start(len.saturating_sub(max))).ok()?;
    let mut b = Vec::new();
    f.take(max).read_to_end(&mut b).ok()?;
    let mut t = String::from_utf8_lossy(&b).into_owned();
    if len > max {
        if let Some(n) = t.find('\n') {
            t.drain(..=n);
        }
    }
    Some(t)
}

pub fn crashes_dir(state: &Path) -> PathBuf {
    state.join("crashes")
}

fn files_in(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
    v.sort();
    v
}

/// Keeps what a server that died last said (the log is moved aside at the next start, and older ones go).
pub fn record_crash(state: &Path, stamp: &str, exit: Option<u32>, app_version: &str) -> std::io::Result<PathBuf> {
    let dir = crashes_dir(state);
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("crash-{stamp}.txt"));
    let text = format!(
        "The SkyCtl server ended unexpectedly.\napp version: {app_version}\nnoticed: {stamp} (local time)\nexit code: {}\n\n===== the last lines of server.log\n{}\n",
        exit_text(exit),
        tail_lines(&state.join("server.log"), CRASH_LINES)
    );
    std::fs::write(&path, text)?;
    let all = files_in(&dir);
    for old in &all[..all.len().saturating_sub(CRASHES_KEPT)] {
        let _ = std::fs::remove_file(old);
    }
    Ok(path)
}

pub fn crash_count(state: &Path) -> usize {
    files_in(&crashes_dir(state)).len()
}

/// Whether the server's log ends with a clean stop.
pub fn stopped_cleanly(state: &Path) -> bool {
    tail_lines(&state.join("server.log"), 50).contains("shutdown: the engine stopped")
}

/// `GET path` from the server on this computer, as JSON. HTTP/1.0, so the answer is never chunked; every step has a time limit.
fn get(port: u16, path: &str, token: Option<&str>) -> Result<Value, String> {
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_secs(2)).map_err(|e| e.to_string())?;
    let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = s.set_write_timeout(Some(Duration::from_secs(5)));
    let auth = token.map(|t| format!("Authorization: Bearer {t}\r\n")).unwrap_or_default();
    write!(s, "GET {path} HTTP/1.0\r\nHost: localhost:{port}\r\n{auth}Connection: close\r\n\r\n").map_err(|e| e.to_string())?;
    let mut b = Vec::new();
    let started = Instant::now();
    let mut chunk = [0u8; 16 * 1024];
    loop {
        match s.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => b.extend_from_slice(&chunk[..n]),
            Err(e) => return Err(e.to_string()),
        }
        if b.len() > 8 << 20 || started.elapsed() > Duration::from_secs(10) {
            return Err("the answer did not end".into());
        }
    }
    let at = b.windows(4).position(|w| w == b"\r\n\r\n").ok_or("no answer")?;
    let status = String::from_utf8_lossy(&b[..at]).lines().next().unwrap_or_default().to_string();
    if status.split(' ').nth(1) != Some("200") {
        return Err(status);
    }
    serde_json::from_slice(&b[at + 4..]).map_err(|e| e.to_string())
}

/// Runs a program and returns what it printed, its errors and how it ended. It is killed after `wait`.
fn run(mut c: Command, wait: Duration) -> String {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = match c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn() {
        Ok(c) => c,
        Err(e) => return format!("(could not be run: {e})"),
    };
    fn drain(r: Option<impl Read + Send + 'static>) -> std::thread::JoinHandle<Vec<u8>> {
        std::thread::spawn(move || {
            let mut b = Vec::new();
            if let Some(r) = r {
                let _ = r.take(2 << 20).read_to_end(&mut b);
            }
            b
        })
    }
    let (out, err) = (drain(child.stdout.take()), drain(child.stderr.take()));
    let started = Instant::now();
    let how = loop {
        match child.try_wait() {
            Ok(Some(s)) => break format!("exit code {}", exit_text(s.code().map(|c| c as u32))),
            Ok(None) if started.elapsed() < wait => std::thread::sleep(Duration::from_millis(100)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break format!("it did not finish in {} s: it hung, and was ended (the last line above is where)", wait.as_secs());
            }
        }
    };
    let out = out.join().unwrap_or_default();
    let err = err.join().unwrap_or_default();
    let err = String::from_utf8_lossy(&err);
    let mut text = String::from_utf8_lossy(&out).into_owned();
    if !err.trim().is_empty() {
        text.push_str("\n----- messages\n");
        text.push_str(&err);
    }
    format!("{text}\n----- {how}\n")
}

fn system_version() -> String {
    if cfg!(target_os = "macos") {
        let mut c = Command::new("/usr/bin/sw_vers");
        c.arg("-productVersion");
        return format!("macOS {}", run(c, Duration::from_secs(10)).lines().next().unwrap_or("unknown").trim());
    }
    if !cfg!(windows) {
        return format!("not Windows ({})", std::env::consts::OS);
    }
    let mut c = Command::new("cmd");
    c.args(["/c", "ver"]);
    run(c, Duration::from_secs(10)).lines().find(|l| l.contains('[')).unwrap_or("unknown").trim().to_string()
}

/// The serial (`COM`, `/dev/cu.*`) ports with the USB ids behind them. Never the serial number.
fn ports() -> String {
    #[cfg(any(windows, target_os = "macos"))]
    {
        use serialport::SerialPortType as T;
        return match serialport::available_ports() {
            Err(e) => format!("the ports could not be listed: {e}\n"),
            Ok(p) if p.is_empty() => "no serial port: a mount or an accessory is not plugged in, or its cable's driver is missing\n".into(),
            Ok(p) => p
                .into_iter()
                // a Mac lists every adapter twice: only the call-out device is ever opened
                .filter(|p| !p.port_name.starts_with("/dev/tty."))
                .map(|p| match p.port_type {
                    T::UsbPort(u) => format!("{}  USB {:04x}:{:04x}  maker \"{}\"  product \"{}\"\n", p.port_name, u.vid, u.pid, u.manufacturer.unwrap_or_default(), u.product.unwrap_or_default()),
                    T::BluetoothPort => format!("{}  Bluetooth\n", p.port_name),
                    T::PciPort => format!("{}  on the computer's board\n", p.port_name),
                    T::Unknown => format!("{}  unknown kind\n", p.port_name),
                })
                .collect(),
        };
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    "the serial ports are listed on Windows and macOS only\n".into()
}

/// The app's answers that go in, by file name.
const ANSWERS: &[(&str, &str)] = &[("status", "/api/status"), ("cameras", "/api/cameras"), ("mount-ports", "/api/mount/ports"), ("debug-state", "/api/debug/state")];

/// Makes the zip at `o.out`. A part that cannot be read says so inside; only the zip itself failing is an error.
pub fn collect(o: &Options) -> Result<(), String> {
    let mut r = Redactor::new();
    for v in ["USERNAME", "COMPUTERNAME", "USERDOMAIN", "USER", "LOGNAME"] {
        if let Ok(n) = std::env::var(v) {
            r.name(&n);
        }
    }
    #[cfg(target_os = "macos")]
    for key in ["ComputerName", "LocalHostName"] {
        let mut c = Command::new("/usr/sbin/scutil");
        c.args(["--get", key]);
        if let Some(n) = run(c, Duration::from_secs(10)).lines().next() {
            r.name(n);
        }
    }
    let token = std::fs::read_to_string(o.state.join("local-read-token")).ok().map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
    if let Some(t) = &token {
        r.learn_value(t);
    }

    // everything private is learned before anything is written
    let settings: Option<Value> = std::fs::read_to_string(o.state.join("skyctl.json")).ok().and_then(|t| serde_json::from_str(&t).ok());
    if let Some(v) = &settings {
        r.learn(v);
    }
    let hello = get(o.port, "/api/hello", None);
    let answering = hello.as_ref().is_ok_and(|v| v.get("box_id").is_some());
    let answers: Vec<(&str, Result<Value, String>)> = if answering { ANSWERS.iter().map(|(n, p)| (*n, get(o.port, p, token.as_deref()))).collect() } else { Vec::new() };
    for (_, a) in &answers {
        if let Ok(v) = a {
            r.learn(v);
        }
    }

    let mut files: Vec<(String, String)> = Vec::new();
    let mut summary = format!(
        "SkyCtl diagnostics ({})\nmade: {} (local time)\napp version: {}\nserver version: {}\nsystem: {} ({})\nserver: {}\ncrashes recorded: {}\n",
        if cfg!(target_os = "macos") { "macOS" } else { "Windows" },
        o.stamp,
        o.app_version,
        hello.as_ref().ok().and_then(|v| v["version"].as_str()).unwrap_or("unknown (no answer)"),
        system_version(),
        std::env::consts::ARCH,
        match &hello {
            Ok(_) if answering => format!("answers on port {}", o.port),
            Ok(_) => format!("something else answers on port {}: it is not SkyCtl", o.port),
            Err(e) => format!("does not answer on port {}: {e}", o.port),
        },
        crash_count(o.state),
    );
    if !o.server_exe.is_file() {
        summary.push_str("the server program is missing from the installation folder (an antivirus may have removed it)\n");
    }
    files.push(("summary.txt".into(), r.text(&summary)));
    files.push(("ports.txt".into(), r.text(&ports())));

    let mut c = Command::new(o.server_exe);
    c.arg("--diag-libraries");
    files.push(("libraries.txt".into(), r.text(&run(c, Duration::from_secs(60)))));

    let camera = if answering {
        "not run: the server is running and holds the cameras (to include it, quit SkyCtl, then run SkyCtl.exe --diagnostics <file.zip>)\n".to_string()
    } else if !o.camera_test {
        "not run\n".to_string()
    } else {
        let mut c = Command::new(o.server_exe);
        c.arg("--diag-cameras").env("RUST_BACKTRACE", "1");
        run(c, Duration::from_secs(120))
    };
    files.push(("camera-test.txt".into(), r.text(&camera)));

    for (name, a) in answers {
        let text = match a {
            Ok(v) => serde_json::to_string_pretty(&r.json(&v)).unwrap_or_default(),
            Err(e) => r.text(&format!("could not be read: {e}")),
        };
        files.push((format!("api/{name}.json"), text));
    }
    if let Some(v) = &settings {
        files.push(("settings.json".into(), serde_json::to_string_pretty(&r.json(v)).unwrap_or_default()));
    }
    for name in ["shell.log", "shell.log.1", "server.log", "server.log.1", "server.log.2", "server.log.3", "stacker.log"] {
        if let Some(t) = tail(&o.state.join(name), LOG_BYTES) {
            files.push((format!("logs/{name}"), r.log(&t)));
        }
    }
    for p in files_in(&crashes_dir(o.state)) {
        if let (Some(n), Some(t)) = (p.file_name().and_then(|n| n.to_str()), tail(&p, LOG_BYTES)) {
            files.push((format!("crashes/{n}"), r.log(&t)));
        }
    }
    // the event and mount-command logs of the last three days
    let mut days: Vec<PathBuf> = std::fs::read_dir(o.state.join("logs")).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    days.sort();
    for d in &days[days.len().saturating_sub(3)..] {
        for name in ["events.jsonl", "mount.jsonl"] {
            if let (Some(day), Some(t)) = (d.file_name().and_then(|n| n.to_str()), tail(&d.join(name), LOG_BYTES)) {
                files.push((format!("events/{day}/{name}"), r.log(&t)));
            }
        }
    }
    files.push((
        "README.txt".into(),
        "Attach this zip to an issue at https://github.com/skyctl-space/skyctl/issues and say what was wrong.\nRemoved before it was written: the site's coordinates and what would give the place away, passwords and tokens, device serial numbers, Bluetooth and network addresses, e-mail addresses, the account and computer names. Look inside before you send it: a name you typed yourself (a session, a folder) is still there.\n".into(),
    ));
    write_zip(o.out, &files).map_err(|e| format!("could not write {}: {e}", o.out.display()))
}

fn write_zip(out: &Path, files: &[(String, String)]) -> Result<(), String> {
    let part = out.with_extension("zip.part");
    let made = (|| -> Result<(), String> {
        let mut z = zip::ZipWriter::new(std::fs::File::create(&part).map_err(|e| e.to_string())?);
        let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for (name, text) in files {
            z.start_file(name.as_str(), opts).map_err(|e| e.to_string())?;
            z.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
        }
        z.finish().map_err(|e| e.to_string())?;
        std::fs::rename(&part, out).map_err(|e| e.to_string())
    })();
    if made.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    made
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("skyctl-windiag-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn unzip(p: &Path) -> std::collections::BTreeMap<String, String> {
        let mut z = zip::ZipArchive::new(std::fs::File::open(p).unwrap()).unwrap();
        (0..z.len())
            .map(|i| {
                let mut f = z.by_index(i).unwrap();
                let mut t = String::new();
                f.read_to_string(&mut t).unwrap();
                (f.name().to_string(), t)
            })
            .collect()
    }

    #[test]
    fn the_zip_is_made_without_a_server_and_holds_no_secret() {
        let d = dir("dead");
        std::fs::write(d.join("skyctl.json"), r#"{"site":{"latitude_deg":9.93456,"longitude_deg":-84.08123},"data_dir":"C:\\Users\\jdoe\\Pictures"}"#).unwrap();
        std::fs::write(d.join("local-read-token"), "sk_r_abcdefghijklmnopqrstuvwxyz").unwrap();
        std::fs::write(d.join("auth.json"), r#"{"hash":"SECRETHASH"}"#).unwrap();
        std::fs::write(d.join("server.log"), "site 9.93456 -84.08123\nsk_r_abcdefghijklmnopqrstuvwxyz\nthread main panicked\n").unwrap();
        std::fs::write(d.join("shell.log"), "started from C:\\Users\\jdoe\\AppData\n").unwrap();
        std::fs::create_dir_all(d.join("logs/2026-12-25")).unwrap();
        std::fs::write(d.join("logs/2026-12-25/mount.jsonl"), "{\"cmd\":\":Gt#\",\"reply\":\"+09*56#\"}\n").unwrap();
        record_crash(&d, "2026-12-25_101112", Some(0xC000_0005), "0.34.0").unwrap();
        let out = d.join("out.zip");
        // no server program and nothing listening: the zip is still made
        collect(&Options { state: &d, server_exe: &d.join("no-such.exe"), port: 1, out: &out, app_version: "0.34.0", stamp: "2026-12-25_101500", camera_test: true }).unwrap();
        let z = unzip(&out);
        for name in ["summary.txt", "ports.txt", "libraries.txt", "camera-test.txt", "settings.json", "logs/server.log", "logs/shell.log", "crashes/crash-2026-12-25_101112.txt", "events/2026-12-25/mount.jsonl", "README.txt"] {
            assert!(z.contains_key(name), "{name} is not in {:?}", z.keys());
        }
        let all: String = z.values().cloned().collect();
        for s in ["9.93456", "84.08123", "abcdefghijklmnopqrstuvwxyz", "SECRETHASH", "jdoe", "09*56"] {
            assert!(!all.contains(s), "{s} is in the zip");
        }
        assert!(z["summary.txt"].contains("does not answer") && z["summary.txt"].contains("crashes recorded: 1"));
        assert!(z["crashes/crash-2026-12-25_101112.txt"].contains("access violation") && z["crashes/crash-2026-12-25_101112.txt"].contains("panicked"));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn only_the_newest_crashes_are_kept() {
        let d = dir("crashes");
        for i in 0..14 {
            record_crash(&d, &format!("2026-12-25_1000{i:02}"), Some(101), "x").unwrap();
        }
        assert_eq!(crash_count(&d), CRASHES_KEPT);
        assert!(!crashes_dir(&d).join("crash-2026-12-25_100000.txt").exists());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_clean_stop_is_told_from_a_death() {
        let d = dir("clean");
        std::fs::write(d.join("server.log"), "a\nshutdown: the engine stopped\n").unwrap();
        assert!(stopped_cleanly(&d));
        std::fs::write(d.join("server.log"), "a\nb\n").unwrap();
        assert!(!stopped_cleanly(&d));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
