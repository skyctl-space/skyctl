//! The web page's diagnostics file on Windows: the same zip the app's tray makes (`skyctl-windiag`), made by the server itself in a thread, so
//! without the camera test (the server holds the cameras). Linux does this with `skyctl-diag` and systemd (`diag_api`).

use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::sync::Mutex;

/// Zips kept in `<state>\diag`.
const KEPT: usize = 3;

static PORT: AtomicU16 = AtomicU16::new(8080);
static RUNNING: AtomicBool = AtomicBool::new(false);
static ERROR: Mutex<Option<String>> = Mutex::new(None);

/// The port the server answers on, for the collection to ask it.
pub fn set_port(port: u16) {
    PORT.store(port, Ordering::Relaxed);
}

fn zips(state: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(state.join("diag"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("skyctl-diag-") && n.ends_with(".zip")))
        .collect();
    v.sort();
    v
}

/// The newest file: (path, name, bytes).
pub fn newest(state: &Path) -> Option<(PathBuf, String, u64)> {
    let p = zips(state).pop()?;
    let (name, len) = (p.file_name()?.to_string_lossy().into_owned(), p.metadata().ok()?.len());
    Some((p, name, len))
}

pub fn get(state: &Path) -> Value {
    let progress = if RUNNING.load(Ordering::SeqCst) {
        json!({ "state": "running" })
    } else {
        match ERROR.lock().unwrap().clone() {
            Some(e) => json!({ "state": "failed", "error": e }),
            None => json!({}),
        }
    };
    let file = newest(state).map(|(_, name, bytes)| json!({ "name": name, "bytes": bytes }));
    json!({ "available": true, "progress": progress, "file": file, "recorder": true, "crashes": skyctl_windiag::crash_count(state), "camera_test": false })
}

/// Starts making a file; `false` when one is already being made.
pub fn collect(state: PathBuf) -> bool {
    if RUNNING.swap(true, Ordering::SeqCst) {
        return false;
    }
    *ERROR.lock().unwrap() = None;
    std::thread::spawn(move || {
        let (day, time) = crate::layout::local_stamp_now();
        let stamp = format!("{day}_{time}");
        let made = (|| -> Result<(), String> {
            let dir = state.join("diag");
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let out = dir.join(format!("skyctl-diag-{stamp}.zip"));
            skyctl_windiag::collect(&skyctl_windiag::Options { state: &state, server_exe: &exe, port: PORT.load(Ordering::Relaxed), out: &out, app_version: env!("CARGO_PKG_VERSION"), stamp: &stamp, camera_test: false })?;
            let all = zips(&state);
            for old in &all[..all.len().saturating_sub(KEPT)] {
                let _ = std::fs::remove_file(old);
            }
            Ok(())
        })();
        if let Err(e) = made {
            log::warn!("diagnostics: {e}");
            *ERROR.lock().unwrap() = Some(e);
        }
        RUNNING.store(false, Ordering::SeqCst);
    });
    true
}
