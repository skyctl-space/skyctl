//! Runs `skyctl-stack watch` as `skyctl-stack.service` does on Linux: started with the server, started again when it ends, at a lower
//! priority and with a memory limit. It is in a job object that closes with the server, so no stacker is ever left behind.

use skyctl_stack::watch::Config;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows_sys::Win32::System::JobObjects::{AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOB_OBJECT_LIMIT_PROCESS_MEMORY};
use windows_sys::Win32::System::Threading::{BELOW_NORMAL_PRIORITY_CLASS, CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW};

/// `active`, `activating`, `failed` or `unknown` (there is no stacker next to the server).
static STATE: Mutex<&str> = Mutex::new("unknown");

pub fn service_state() -> String { STATE.lock().unwrap_or_else(|e| e.into_inner()).to_string() }

fn set_state(s: &'static str) { *STATE.lock().unwrap_or_else(|e| e.into_inner()) = s; }

fn job() -> std::io::Result<OwnedHandle> {
    // SAFETY: a job without a name, owned at once; the limits have the size passed.
    unsafe {
        let h = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if h.is_null() {
            return Err(std::io::Error::last_os_error());
        }
        let job = OwnedHandle::from_raw_handle(h);
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_PROCESS_MEMORY;
        limits.ProcessMemoryLimit = crate::memory::STACKER_PRIVATE_LIMIT_MB as usize * 1024 * 1024;
        if SetInformationJobObject(job.as_raw_handle(), JobObjectExtendedLimitInformation, &limits as *const _ as *const _, std::mem::size_of_val(&limits) as u32) == 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(job)
    }
}

/// Its output goes to `stacker.log` beside the settings (a console of its own would be a second window), started again when over 5 MB.
fn log_file(state_dir: &Path) -> Stdio {
    let path = state_dir.join("stacker.log");
    let keep = std::fs::metadata(&path).map_or(true, |m| m.len() < 5 << 20);
    std::fs::OpenOptions::new().create(true).write(true).append(keep).truncate(!keep).open(&path).map_or_else(|_| Stdio::null(), Stdio::from)
}

fn start(exe: &Path, state_dir: &Path, job: &OwnedHandle) -> std::io::Result<Child> {
    let mut child = Command::new(exe)
        .args(["watch", "--state-dir"])
        .arg(state_dir)
        .stdin(Stdio::null())
        .stdout(log_file(state_dir))
        .stderr(log_file(state_dir))
        .creation_flags(BELOW_NORMAL_PRIORITY_CLASS | CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW)
        .spawn()?;
    // SAFETY: both handles are open for the call.
    if unsafe { AssignProcessToJobObject(job.as_raw_handle(), child.as_raw_handle()) } == 0 {
        let e = std::io::Error::last_os_error();
        let _ = child.kill();
        let _ = child.wait();
        return Err(e);
    }
    Ok(child)
}

fn program() -> Option<PathBuf> { std::env::current_exe().ok()?.parent().map(|d| d.join("skyctl-stack.exe")).filter(|p| p.is_file()) }

pub fn spawn_watchdog(state_dir: PathBuf) {
    let Some(exe) = program() else {
        log::warn!("there is no skyctl-stack.exe next to the server: bursts are not stacked while you record");
        return;
    };
    let state_dir = std::path::absolute(&state_dir).ok().filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| PathBuf::from("."));
    set_state("activating");
    let _ = std::thread::Builder::new().name("stacker-watch".into()).spawn(move || {
        let job = match job() {
            Ok(j) => j,
            Err(e) => {
                log::error!("the stacker cannot be started: {e}");
                return set_state("failed");
            }
        };
        let mut attempts = 0u32;
        loop {
            let started = Instant::now();
            let error = match start(&exe, &state_dir, &job) {
                Ok(mut child) => {
                    set_state("active");
                    crate::stack_api::restarted(0, String::new());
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
