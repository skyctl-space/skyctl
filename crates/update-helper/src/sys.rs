//! Everything the helper touches outside itself, behind small traits so the tests run against a fake `apt-get`: commands (`Runner`) and the folders
//! (`Paths`, one prefix so a test works in a temporary folder). No command is ever run through a shell.

use crate::error::{HelperError, Result};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Default)]
pub struct Output {
    pub status: i32,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
}

impl Output {
    pub fn ok(&self) -> bool {
        self.status == 0 && !self.timed_out
    }
    /// stdout and stderr together.
    pub fn text(&self) -> String {
        format!("{}\n{}", self.stdout, self.stderr)
    }
}

pub trait Runner {
    /// Runs `prog` (found on the helper's fixed PATH) with `args` and a clean environment (`LC_ALL=C`, no questions asked); a program that is missing is
    /// an `Output` with status 127. The run is stopped after `limit`.
    fn run(&self, prog: &str, args: &[&str], limit: Duration) -> Output;
    /// The same in a folder (`apt-get download` writes into the working folder). A runner that has no folders runs it where it is.
    fn run_in(&self, _dir: &Path, prog: &str, args: &[&str], limit: Duration) -> Output {
        self.run(prog, args, limit)
    }
}

pub const HELPER_PATH: &str = "/usr/sbin:/usr/bin:/sbin:/bin";

pub struct RealRunner;

impl Runner for RealRunner {
    fn run(&self, prog: &str, args: &[&str], limit: Duration) -> Output {
        self.go(None, prog, args, limit)
    }
    fn run_in(&self, dir: &Path, prog: &str, args: &[&str], limit: Duration) -> Output {
        self.go(Some(dir), prog, args, limit)
    }
}

impl RealRunner {
    fn go(&self, dir: Option<&Path>, prog: &str, args: &[&str], limit: Duration) -> Output {
        let mut cmd = Command::new(prog);
        if let Some(d) = dir {
            cmd.current_dir(d);
        }
        cmd.args(args)
            .env_clear()
            .env("PATH", HELPER_PATH)
            .env("LC_ALL", "C")
            .env("DEBIAN_FRONTEND", "noninteractive")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => return Output { status: 127, stderr: e.to_string(), ..Default::default() },
        };
        // read both pipes on threads so a chatty program never blocks on a full pipe while it is waited for
        let (mut so, mut se) = (child.stdout.take(), child.stderr.take());
        let t1 = std::thread::spawn(move || { let mut s = String::new(); if let Some(p) = so.as_mut() { let _ = std::io::Read::read_to_string(p, &mut s); } s });
        let t2 = std::thread::spawn(move || { let mut s = String::new(); if let Some(p) = se.as_mut() { let _ = std::io::Read::read_to_string(p, &mut s); } s });
        let start = Instant::now();
        let (status, timed_out) = loop {
            match child.try_wait() {
                Ok(Some(st)) => break (st.code().unwrap_or(-1), false),
                Ok(None) if start.elapsed() > limit => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break (-1, true);
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(50)),
                Err(_) => break (126, false),
            }
        };
        Output { status, stdout: t1.join().unwrap_or_default(), stderr: t2.join().unwrap_or_default(), timed_out }
    }
}

/// The folders, under one prefix (`/` in the real helper).
#[derive(Debug, Clone)]
pub struct Paths {
    pub root: PathBuf,
}

impl Paths {
    pub fn real() -> Paths {
        Paths { root: PathBuf::from("/") }
    }
    fn p(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }
    /// The tmpfs folder of the service account: the request and the answer.
    pub fn run_dir(&self) -> PathBuf {
        self.p("run/skyctl-update")
    }
    pub fn request(&self) -> PathBuf {
        self.run_dir().join("request.json")
    }
    pub fn answer(&self) -> PathBuf {
        self.run_dir().join("answer.json")
    }
    /// Root's: what the helper keeps (the lock, the settings copies, the kept installers).
    pub fn state_dir(&self) -> PathBuf {
        self.p("var/lib/skyctl-updates")
    }
    pub fn lock(&self) -> PathBuf {
        self.state_dir().join("lock")
    }
    pub fn apt_sources(&self) -> PathBuf {
        self.p("etc/apt/sources.list.d")
    }
    /// The app's state folder (`StateDirectory=skyctl`): what a settings copy is taken from and put back into.
    pub fn app_state(&self) -> PathBuf {
        self.p("var/lib/skyctl")
    }
    /// Root's: one folder per copy of the settings, `<version>-<time>`.
    pub fn settings_dir(&self) -> PathBuf {
        self.state_dir().join("settings")
    }
    /// Root's: the installers of versions that ran, and the sha-256 recorded when each was downloaded.
    pub fn keep_dir(&self) -> PathBuf {
        self.state_dir().join("keep")
    }
    /// What an install is doing now (the service account's, in the tmpfs folder: the app reads it).
    pub fn progress(&self) -> PathBuf {
        self.run_dir().join("progress.json")
    }
    /// What the last install ended with and what a power cut left half done (root's folder, readable by all: it holds no secret).
    pub fn last(&self) -> PathBuf {
        self.state_dir().join("last.json")
    }
    pub fn pending(&self) -> PathBuf {
        self.state_dir().join("pending.json")
    }
    /// The manifests of the settings copies, readable by the app (names and hashes, no contents): what going back would undo.
    pub fn copies_index(&self) -> PathBuf {
        self.state_dir().join("copies.json")
    }
}

/// How long an install waits: the new version has `answer` to say it is there and then must stay up for `stable`; the check looks every `poll`.
#[derive(Debug, Clone, Copy)]
pub struct Timing {
    pub answer: Duration,
    pub stable: Duration,
    pub poll: Duration,
}

impl Timing {
    /// The owner's answer (ADR 0098, decision 4): 4 minutes, and 60 seconds of staying up.
    pub const REAL: Timing = Timing { answer: Duration::from_secs(240), stable: Duration::from_secs(60), poll: Duration::from_secs(2) };
}

/// What the helper asks the running system after an install: is the app there, which version is it, is its unit up and has it restarted.
pub trait Probe {
    /// The version `GET /api/hello` answers (as the app writes it), `None` when it does not answer.
    fn hello_version(&self) -> Option<String>;
    /// `(active, restarts)` of `skyctl.service`.
    fn unit(&self, runner: &dyn Runner) -> (bool, u32);
    fn sleep(&self, d: Duration) {
        std::thread::sleep(d);
    }
    fn now(&self) -> Instant {
        Instant::now()
    }
}

pub struct RealProbe;

impl Probe for RealProbe {
    fn hello_version(&self) -> Option<String> {
        use std::io::Read;
        for port in [8080u16, 80] {
            let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
            let Ok(mut c) = std::net::TcpStream::connect_timeout(&addr, Duration::from_secs(2)) else { continue };
            let _ = c.set_read_timeout(Some(Duration::from_secs(3)));
            let _ = c.set_write_timeout(Some(Duration::from_secs(3)));
            if c.write_all(b"GET /api/hello HTTP/1.0\r\nHost: localhost\r\nConnection: close\r\n\r\n").is_err() {
                continue;
            }
            let mut body = String::new();
            let _ = (&mut c).take(64 * 1024).read_to_string(&mut body);
            let Some((head, json)) = body.split_once("\r\n\r\n") else { continue };
            if !head.starts_with("HTTP/1.0 200") && !head.starts_with("HTTP/1.1 200") {
                continue;
            }
            if let Some(v) = serde_json::from_str::<serde_json::Value>(json).ok().and_then(|j| j.get("version").and_then(|v| v.as_str().map(str::to_string))) {
                return Some(v);
            }
        }
        None
    }
    fn unit(&self, runner: &dyn Runner) -> (bool, u32) {
        let o = runner.run("systemctl", &["show", "skyctl.service", "-p", "ActiveState", "-p", "NRestarts"], Duration::from_secs(10));
        let t = o.stdout;
        let active = t.lines().any(|l| l.trim() == "ActiveState=active");
        let restarts = t.lines().find_map(|l| l.trim().strip_prefix("NRestarts=")).and_then(|n| n.parse().ok()).unwrap_or(0);
        (active, restarts)
    }
}

static REAL_PROBE: RealProbe = RealProbe;

pub struct Ctx<'a> {
    pub paths: Paths,
    pub runner: &'a dyn Runner,
    pub probe: &'a dyn Probe,
    pub timing: Timing,
    /// the uid of the app's account: it owns what the app must read (the progress file) and what is put back into its state folder
    pub owner: Option<u32>,
    /// print what the helper does to the journal (the real helper does)
    pub echo: bool,
}

impl<'a> Ctx<'a> {
    pub fn new(paths: Paths, runner: &'a dyn Runner) -> Ctx<'a> {
        Ctx { paths, runner, probe: &REAL_PROBE, timing: Timing::REAL, owner: None, echo: false }
    }
    pub fn say(&self, text: &str) {
        if self.echo {
            eprintln!("skyctl-update: {text}");
        }
    }
}

/// Writes a file by a temporary name and a rename, mode as given, owned by `owner` when given (set on the open file, never by path).
pub fn write_atomic_owned(path: &Path, text: &str, mode: u32, owner: Option<u32>) -> Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let dir = path.parent().ok_or_else(|| HelperError::new("io", "no folder"))?;
    std::fs::create_dir_all(dir)?;
    let tmp = path.with_extension("tmp");
    let _ = std::fs::remove_file(&tmp);
    {
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(mode).open(&tmp)?;
        if let Some(uid) = owner {
            use std::os::fd::AsRawFd;
            // SAFETY: fchown on a file we hold open; -1 leaves the group as it is
            let rc = unsafe { libc::fchown(f.as_raw_fd(), uid, u32::MAX) };
            if rc != 0 && unsafe { libc::geteuid() } == 0 {
                return Err(HelperError::new("io", "cannot give the answer to the app's account"));
            }
        }
        f.write_all(text.as_bytes())?;
        f.sync_all().ok();
    }
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// One helper at a time: a lock file in the state folder, held while the value lives.
pub struct Lock(std::fs::File);

impl Lock {
    pub fn take(paths: &Paths) -> Result<Lock> {
        std::fs::create_dir_all(paths.state_dir())?;
        let f = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(paths.lock())?;
        use std::os::fd::AsRawFd;
        // SAFETY: flock on a file we hold open
        if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
            return Err(HelperError::new("busy", "another update step is running"));
        }
        Ok(Lock(f))
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        use std::os::fd::AsRawFd;
        // SAFETY: releasing the lock of the file this value holds
        unsafe { libc::flock(self.0.as_raw_fd(), libc::LOCK_UN) };
    }
}
