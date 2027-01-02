//! Everything the helper touches outside itself, behind small traits so the tests run against fakes: commands (`Runner`), time (`Clock`),
//! and the folders (`Paths`, one prefix so a test works in a temporary folder).
//!
//! No command is ever run through a shell, and no password is ever an argument: secrets live only in the keyfiles the helper writes itself.

use crate::error::{HelperError, Result};
use std::cell::RefCell;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Debug, Clone, Default)]
pub struct Output {
    pub status: i32,
    pub stdout: String,
    pub stderr: String,
}

impl Output {
    pub fn ok(&self) -> bool {
        self.status == 0
    }
}

pub trait Runner {
    /// Runs `prog` (looked up on the helper's own fixed PATH) with `args`; `stdin` is written to it when given. A program that is missing
    /// is an `Output` with status 127, not an error: callers decide whether that matters.
    fn run(&self, prog: &str, args: &[&str], stdin: Option<&str>) -> Output;
}

/// The real thing: `std::process::Command`, no shell, a fixed PATH and a clean environment.
pub struct RealRunner;

pub const HELPER_PATH: &str = "/usr/sbin:/usr/bin:/sbin:/bin";

impl Runner for RealRunner {
    fn run(&self, prog: &str, args: &[&str], stdin: Option<&str>) -> Output {
        let mut cmd = Command::new(prog);
        cmd.args(args).env_clear().env("PATH", HELPER_PATH).env("LC_ALL", "C").stdout(Stdio::piped()).stderr(Stdio::piped());
        cmd.stdin(if stdin.is_some() { Stdio::piped() } else { Stdio::null() });
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => return Output { status: 127, stdout: String::new(), stderr: e.to_string() },
        };
        if let (Some(text), Some(mut pipe)) = (stdin, child.stdin.take()) {
            let _ = pipe.write_all(text.as_bytes());
        }
        match child.wait_with_output() {
            Ok(o) => Output {
                status: o.status.code().unwrap_or(-1),
                stdout: String::from_utf8_lossy(&o.stdout).into_owned(),
                stderr: String::from_utf8_lossy(&o.stderr).into_owned(),
            },
            Err(e) => Output { status: 126, stdout: String::new(), stderr: e.to_string() },
        }
    }
}

/// Time that never uses the wall clock: the monotonic clock in milliseconds and the boot id. A deadline is only meaningful with the boot id it was made under.
pub trait Clock {
    fn mono_ms(&self) -> u64;
    fn boot_id(&self) -> String;
    fn sleep_ms(&self, ms: u64);
}

pub struct RealClock;

// (only `ops` reads the clock, and it is not built without it)
#[cfg(unix)]
impl Clock for RealClock {
    fn mono_ms(&self) -> u64 {
        let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
        // CLOCK_MONOTONIC: unaffected by a wall-clock jump (a Pi without a clock battery)
        unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) };
        ts.tv_sec as u64 * 1000 + ts.tv_nsec as u64 / 1_000_000
    }
    fn boot_id(&self) -> String {
        std::fs::read_to_string("/proc/sys/kernel/random/boot_id").map(|s| s.trim().to_string()).unwrap_or_else(|_| "unknown".into())
    }
    fn sleep_ms(&self, ms: u64) {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
}

/// Every path the helper uses, under one prefix (`/` for real).
#[derive(Debug, Clone)]
pub struct Paths {
    pub root: PathBuf,
}

impl Paths {
    pub fn real() -> Self {
        Paths { root: PathBuf::from("/") }
    }
    fn p(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }
    /// The tmpfs folder of the service account: the request and the answer.
    pub fn run_dir(&self) -> PathBuf {
        self.p("run/skyctl-wifi")
    }
    pub fn request(&self) -> PathBuf {
        self.run_dir().join("request.json")
    }
    pub fn answer(&self) -> PathBuf {
        self.run_dir().join("answer.json")
    }
    /// Root-owned, for the DHCP server's configuration and leases.
    pub fn dhcp_dir(&self) -> PathBuf {
        self.p("run/skyctl-wifi-dhcp")
    }
    pub fn state_dir(&self) -> PathBuf {
        self.p("var/lib/skyctl-wifi")
    }
    pub fn state(&self) -> PathBuf {
        self.state_dir().join("state.json")
    }
    pub fn config(&self) -> PathBuf {
        self.state_dir().join("config.json")
    }
    /// The box's own secure names the hotspot's DNS answers (ADR 0085): root's, written only by the `own-names` verb.
    pub fn own_names(&self) -> PathBuf {
        self.state_dir().join("own-names.json")
    }
    pub fn lkg_dir(&self) -> PathBuf {
        self.state_dir().join("lkg")
    }
    pub fn lock(&self) -> PathBuf {
        self.state_dir().join("lock")
    }
    pub fn nm_dir(&self) -> PathBuf {
        self.p("etc/NetworkManager/system-connections")
    }
    pub fn net_class(&self) -> PathBuf {
        self.p("sys/class/net")
    }
    pub fn device_tree_model(&self) -> PathBuf {
        self.p("proc/device-tree/model")
    }
    /// The layer contract's hotspot switch (Nightbase, `docs/layer-contract.md`): `false` means the base hotspot is handed to the layer above.
    pub fn nightbase_hotspot_switch(&self) -> PathBuf {
        self.p("etc/nightbase/network.d/hotspot.enabled")
    }
    pub fn crda_default(&self) -> PathBuf {
        self.p("etc/default/crda")
    }
}

/// What a verb runs with. `crash_after` makes the Nth `step()` fail, so a test can kill the helper between any two steps of a change.
pub struct Ctx<'a> {
    pub paths: Paths,
    pub runner: &'a dyn Runner,
    pub clock: &'a dyn Clock,
    /// The helper's own path, for the transient timers (`systemd-run`): `ExecStart` of the template unit.
    pub helper_exe: String,
    pub secrets: RefCell<Vec<String>>,
    pub logs: RefCell<Vec<String>>,
    pub echo: bool,
    /// The follower's looks, every few seconds, are not written to the journal.
    pub quiet: std::cell::Cell<bool>,
    pub crash_after: RefCell<Option<usize>>,
    /// How long dual mode waits for the client's channel (the start verb waits BEFORE it takes the lock and then sets this to 0).
    pub client_wait_ms: std::cell::Cell<u64>,
    pub steps_done: RefCell<usize>,
}

impl<'a> Ctx<'a> {
    pub fn new(paths: Paths, runner: &'a dyn Runner, clock: &'a dyn Clock) -> Self {
        Ctx {
            paths,
            runner,
            clock,
            helper_exe: "/usr/lib/skyctl/skyctl-wifi-helper".into(),
            secrets: RefCell::new(Vec::new()),
            logs: RefCell::new(Vec::new()),
            echo: false,
            quiet: std::cell::Cell::new(false),
            crash_after: RefCell::new(None),
            client_wait_ms: std::cell::Cell::new(60_000),
            steps_done: RefCell::new(0),
        }
    }

    pub fn add_secrets(&self, s: Vec<String>) {
        self.secrets.borrow_mut().extend(s.into_iter().filter(|x| !x.is_empty()));
    }

    /// Blanks every secret the helper knows. Applied to every log line, every answer and every error detail.
    pub fn redact(&self, text: &str) -> String {
        let mut out = text.to_string();
        for s in self.secrets.borrow().iter() {
            out = out.replace(s.as_str(), "***");
        }
        out
    }

    pub fn log(&self, line: &str) {
        let l = self.redact(line);
        if self.echo {
            eprintln!("skyctl-wifi: {l}");
        }
        self.logs.borrow_mut().push(l);
    }

    /// A point between two steps of a change where the process could die (tests only arm it).
    pub fn step(&self, name: &str) -> Result<()> {
        *self.steps_done.borrow_mut() += 1;
        let mut c = self.crash_after.borrow_mut();
        if let Some(n) = *c {
            if n == 0 {
                *c = None;
                return Err(HelperError::new("crashed", format!("killed at {name}")));
            }
            *c = Some(n - 1);
        }
        Ok(())
    }

    /// Runs a command and logs it (the arguments are never secret, see the module comment; redacted anyway).
    pub fn run(&self, prog: &str, args: &[&str], stdin: Option<&str>) -> Output {
        let o = self.runner.run(prog, args, stdin);
        if !self.quiet.get() {
            self.log(&format!("{prog} {} -> {}", args.join(" "), o.status));
        }
        o
    }

    /// A command that must succeed.
    pub fn must(&self, prog: &str, args: &[&str]) -> Result<Output> {
        let o = self.run(prog, args, None);
        if o.ok() {
            Ok(o)
        } else {
            let msg = o.stderr.trim().lines().next().unwrap_or("").to_string();
            Err(HelperError::new("command_failed", self.redact(&format!("{prog} {} failed: {msg}", args.first().copied().unwrap_or("")))))
        }
    }
}

/// Writes a file atomically: a temporary file in the same folder, fsync, rename. Mode is set before the secret is written.
pub fn write_atomic(path: &Path, content: &str, mode: u32) -> std::io::Result<()> {
    write_atomic_owned(path, content, mode, None)
}

/// Like `write_atomic`, and gives the file to `owner` through the OPEN DESCRIPTOR before it is renamed into place. Never a path-based chown: in a folder
/// the app's account owns, a link swapped in after the rename would send a root `chown` to any file on the box.
pub fn write_atomic_owned(path: &Path, content: &str, mode: u32, owner: Option<u32>) -> std::io::Result<()> {
    #[cfg(unix)]
    use std::os::{fd::AsRawFd, unix::fs::OpenOptionsExt};
    let dir = path.parent().ok_or_else(|| std::io::Error::other("no folder"))?;
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(".{}.tmp", path.file_name().and_then(|n| n.to_str()).unwrap_or("x")));
    let _ = std::fs::remove_file(&tmp);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    options.mode(mode);
    #[cfg(not(unix))]
    let _ = mode;
    let mut f = options.open(&tmp)?;
    f.write_all(content.as_bytes())?;
    #[cfg(not(unix))]
    let _ = owner;
    #[cfg(unix)]
    if let Some(uid) = owner {
        // best effort: a test as a plain user owns the file already
        unsafe { libc::fchown(f.as_raw_fd(), uid, u32::MAX) };
    }
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp, path)?;
    if let Ok(d) = std::fs::File::open(dir) {
        let _ = d.sync_all();
    }
    Ok(())
}
