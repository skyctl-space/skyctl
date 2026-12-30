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
}

pub const HELPER_PATH: &str = "/usr/sbin:/usr/bin:/sbin:/bin";

pub struct RealRunner;

impl Runner for RealRunner {
    fn run(&self, prog: &str, args: &[&str], limit: Duration) -> Output {
        let mut cmd = Command::new(prog);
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
}

pub struct Ctx<'a> {
    pub paths: Paths,
    pub runner: &'a dyn Runner,
    /// print what the helper does to the journal (the real helper does)
    pub echo: bool,
}

impl<'a> Ctx<'a> {
    pub fn new(paths: Paths, runner: &'a dyn Runner) -> Ctx<'a> {
        Ctx { paths, runner, echo: false }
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
