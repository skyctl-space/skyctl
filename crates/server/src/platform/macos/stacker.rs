//! Runs `skyctl-stack watch` as `skyctl-stack.service` does on Linux: started with the server, started again when it ends, at a lower priority.
//! macOS has no job object and no `MemoryMax`: the stacker holds a pipe from the server and ends itself when the pipe closes (so none is left
//! behind, even when the server is killed), and ends itself when its own allocations pass the service's limit (`skyctl-stack`, `guard`).

use skyctl_stack::watch::Config;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The unit's `Nice=19`, a step less so that a Mac that is in use still finishes a stack.
const NICE: libc::c_int = 15;

/// `active`, `activating`, `failed` or `unknown` (there is no stacker next to the server).
static STATE: Mutex<&str> = Mutex::new("unknown");

pub fn service_state() -> String { STATE.lock().unwrap_or_else(|e| e.into_inner()).to_string() }

fn set_state(s: &'static str) { *STATE.lock().unwrap_or_else(|e| e.into_inner()) = s; }

/// Its output goes to `stacker.log` beside the settings, started again when over 5 MB.
fn log_file(state_dir: &Path) -> Stdio {
    let path = state_dir.join("stacker.log");
    let keep = std::fs::metadata(&path).map_or(true, |m| m.len() < 5 << 20);
    std::fs::OpenOptions::new().create(true).write(true).append(keep).truncate(!keep).open(&path).map_or_else(|_| Stdio::null(), Stdio::from)
}

fn start(exe: &Path, state_dir: &Path) -> std::io::Result<Child> {
    let mut c = Command::new(exe);
    c.args(["watch", "--state-dir"])
        .arg(state_dir)
        .env(skyctl_stack::guard::PARENT_ENV, "1")
        .env(skyctl_stack::guard::LIMIT_ENV, crate::memory::STACKER_PRIVATE_LIMIT_MB.to_string())
        .stdin(Stdio::piped())
        .stdout(log_file(state_dir))
        .stderr(log_file(state_dir));
    // SAFETY: setpriority takes plain integers and is safe to call between fork and exec.
    unsafe {
        c.pre_exec(|| {
            libc::setpriority(libc::PRIO_PROCESS, 0, NICE);
            Ok(())
        });
    }
    c.spawn()
}

/// `SKYCTL_TEST_NO_STACKER` set (the browser tests' server): none is started even when `skyctl-stack` is beside the server, as on Linux where the unit is not there.
fn program() -> Option<PathBuf> { if std::env::var_os("SKYCTL_TEST_NO_STACKER").is_some() { return None; } std::env::current_exe().ok()?.parent().map(|d| d.join("skyctl-stack")).filter(|p| p.is_file()) }

pub fn spawn_watchdog(state_dir: PathBuf) {
    let Some(exe) = program() else {
        log::warn!("there is no skyctl-stack next to the server: bursts are not stacked while you record");
        return;
    };
    let state_dir = std::path::absolute(&state_dir).ok().filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| PathBuf::from("."));
    set_state("activating");
    let _ = std::thread::Builder::new().name("stacker-watch".into()).spawn(move || {
        let mut attempts = 0u32;
        loop {
            let started = Instant::now();
            let error = match start(&exe, &state_dir) {
                Ok(mut child) => {
                    set_state("active");
                    crate::stack_api::restarted(0, String::new());
                    // the write end of the pipe lives as long as this value: `wait` would close it first
                    let _pipe = child.stdin.take();
                    let status = child.wait();
                    format!("the stacker ended: {}", status.map_or_else(|e| e.to_string(), |s| s.to_string()))
                }
                Err(e) => e.to_string(),
            };
            set_state("failed");
            if started.elapsed() > Duration::from_secs(60) {
                attempts = 0;
            }
            attempts += 1;
            log::error!("{error} (try {attempts})");
            crate::stack_api::restarted(attempts, error);
            // as the unit (`RestartSec=10`), then longer; not while the stacker is switched off in its settings
            std::thread::sleep(Duration::from_secs((10u64 << attempts.min(5).saturating_sub(1)).min(600)));
            while !Config::load(&state_dir).enabled {
                std::thread::sleep(Duration::from_secs(10));
            }
        }
    });
}
