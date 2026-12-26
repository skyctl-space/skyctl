//! The shell's own log, `shell.log` in the app's folder, kept from the first line of the first start: what it started, what ended, what it told
//! the person. It goes into the diagnostics zip. No secrets are written here.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

const MAX_BYTES: u64 = 1024 * 1024;
static FILE: OnceLock<PathBuf> = OnceLock::new();

/// Local date and time, as in file names: `2026-12-25_101500`.
pub fn stamp() -> String {
    #[cfg(windows)]
    {
        // SAFETY: the call only writes the structure.
        let t = unsafe {
            let mut t = std::mem::zeroed();
            windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t);
            t
        };
        format!("{:04}-{:02}-{:02}_{:02}{:02}{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
    }
    #[cfg(not(windows))]
    {
        let local = std::process::Command::new("date").arg("+%Y-%m-%d_%H%M%S").output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).filter(|s| !s.is_empty());
        local.unwrap_or_else(|| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0).to_string())
    }
}

/// Starts the log in `dir`; a full one becomes `shell.log.1`. A panic of the app is written there too.
pub fn start(dir: &Path) {
    let _ = std::fs::create_dir_all(dir);
    let file = dir.join("shell.log");
    if std::fs::metadata(&file).is_ok_and(|m| m.len() > MAX_BYTES) {
        let _ = std::fs::rename(&file, dir.join("shell.log.1"));
    }
    let _ = FILE.set(file);
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        log(&format!("panic: {p}"));
        before(p);
    }));
}

pub fn log(line: &str) {
    let Some(file) = FILE.get() else { return };
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(file) {
        let _ = writeln!(f, "{} [{}] {line}", stamp(), std::process::id());
    }
}
