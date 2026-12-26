//! The Send diagnostics button: `GET /api/diag` (is it available, is a file being made, the newest file, what the crash recorder caught),
//! `POST /api/diag/collect` (start the collection) and `GET /api/diag/download` (the newest file).
//!
//! The collection is `skyctl-diag` (scripts/skyctl-diag) run by systemd as root in a separate unit, because it reads the kernel log and the
//! USB devices; the app only starts the unit (a polkit rule written by the package allows exactly those two units) and reads the progress file the
//! script writes. With the camera test the script stops this app for about a minute: the page waits and reconnects.

use crate::api::AppState;
use axum::body::Body;
use axum::extract::State;
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::PathBuf;

fn dir() -> PathBuf {
    PathBuf::from(std::env::var("SKYCTL_DIAG_DIR").unwrap_or_else(|_| "/var/lib/skyctl-diag".into()))
}

const UNIT_FULL: &str = "skyctl-diag-collect.service";
const UNIT_QUICK: &str = "skyctl-diag-collect-quick.service";

fn unit_installed() -> bool {
    std::env::var_os("SKYCTL_DIAG_DIR").is_some() || std::path::Path::new("/lib/systemd/system").join(UNIT_FULL).exists() || std::path::Path::new("/etc/systemd/system").join(UNIT_FULL).exists()
}

fn systemctl_active(unit: &str) -> bool {
    std::process::Command::new("systemctl").args(["is-active", "--quiet", unit]).status().is_ok_and(|s| s.success())
}

/// The newest bundle in the folder the unit writes to: (name, bytes).
pub fn newest_bundle(d: &std::path::Path) -> Option<(String, u64)> {
    let mut v: Vec<_> = std::fs::read_dir(d.join("bundles")).ok()?.flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("skyctl-diag-") && e.file_name().to_string_lossy().ends_with(".tgz"))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.file_name().to_string_lossy().into_owned(), e.metadata().ok()?.len())))
        .collect();
    v.sort();
    v.pop().map(|(_, n, l)| (n, l))
}

/// Windows and macOS (not in the tests, which drive the Linux collector's fakes on any computer): the app's folder, next to the settings.
#[cfg(any(windows, all(target_os = "macos", not(test))))]
fn state_dir(st: &AppState) -> PathBuf {
    st.storage.config_file().parent().map(|p| p.to_path_buf()).unwrap_or_default()
}

pub async fn get(State(_st): State<AppState>) -> Json<Value> {
    #[cfg(any(windows, all(target_os = "macos", not(test))))]
    {
        let state = state_dir(&_st);
        return Json(tokio::task::spawn_blocking(move || crate::platform::diag::get(&state)).await.unwrap_or_else(|_| json!({ "available": false, "reason": "internal error" })));
    }
    #[cfg_attr(any(windows, all(target_os = "macos", not(test))), allow(unreachable_code))]
    let d = dir();
    tokio::task::spawn_blocking(move || {
        if !unit_installed() {
            return json!({ "available": false, "reason": "This needs the installed package (the Debian package installs the collector). On a computer started from a build folder, run skyctl-diag in a terminal." });
        }
        let mut progress: Value = std::fs::read_to_string(d.join("progress.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({}));
        let running_unit = systemctl_active(UNIT_FULL) || systemctl_active(UNIT_QUICK);
        // a progress file that says "running" while no unit runs is a collection that was cut short (a power cut, a stopped unit)
        if progress["state"] == "running" && !running_unit && std::env::var_os("SKYCTL_DIAG_DIR").is_none() {
            progress["state"] = json!("failed");
            progress["error"] = json!("The collection stopped before it finished. Try again.");
        }
        let crashes = std::fs::read_dir(d.join("crashes")).map(|r| r.flatten().count()).unwrap_or(0);
        let newest = newest_bundle(&d).map(|(n, l)| json!({ "name": n, "bytes": l }));
        json!({ "available": true, "progress": progress, "file": newest, "recorder": systemctl_active("skyctl-diag-watch.service"), "crashes": crashes })
    })
    .await
    .unwrap_or_else(|_| json!({ "available": false, "reason": "internal error" }))
    .into()
}

#[derive(Deserialize)]
pub struct CollectBody {
    #[serde(default)]
    camera_test: bool,
}

pub async fn collect(State(st): State<AppState>, Json(b): Json<CollectBody>) -> Response {
    // no camera test on Windows: the server cannot stop itself for it (the tray's file has it when the server is not running)
    #[cfg(any(windows, all(target_os = "macos", not(test))))]
    {
        let _ = b.camera_test;
        return if crate::platform::diag::collect(state_dir(&st)) {
            (StatusCode::ACCEPTED, Json(json!({ "started": true, "camera_test": false }))).into_response()
        } else {
            (StatusCode::CONFLICT, Json(json!({ "error": "A diagnostic file is already being made." }))).into_response()
        };
    }
    #[cfg_attr(any(windows, all(target_os = "macos", not(test))), allow(unreachable_code))]
    if !unit_installed() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "the diagnostic collector is not installed (it comes with the Debian package)" }))).into_response();
    }
    if b.camera_test && st.engine.status.borrow().capture.state != "idle" {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "A recording is running, and the camera test stops the app. Stop the recording first, or make the file without the camera test." }))).into_response();
    }
    if systemctl_active(UNIT_FULL) || systemctl_active(UNIT_QUICK) {
        return (StatusCode::CONFLICT, Json(json!({ "error": "A diagnostic file is already being made." }))).into_response();
    }
    let unit = if b.camera_test { UNIT_FULL } else { UNIT_QUICK };
    let out = tokio::task::spawn_blocking(move || std::process::Command::new("systemctl").args(["start", "--no-block", unit]).output()).await;
    match out {
        Ok(Ok(o)) if o.status.success() => (StatusCode::ACCEPTED, Json(json!({ "started": true, "camera_test": b.camera_test }))).into_response(),
        Ok(Ok(o)) => (StatusCode::BAD_REQUEST, Json(json!({ "error": format!("could not start the collection: {}", String::from_utf8_lossy(&o.stderr).trim()) }))).into_response(),
        _ => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": "could not start the collection" }))).into_response(),
    }
}

pub async fn download(State(_st): State<AppState>) -> Response {
    #[cfg(not(any(windows, all(target_os = "macos", not(test)))))]
    let (found, content_type) = { let d = dir(); (newest_bundle(&d).map(|(n, _)| (d.join("bundles").join(&n), n)), "application/gzip") };
    #[cfg(any(windows, all(target_os = "macos", not(test))))]
    let (found, content_type) = (crate::platform::diag::newest(&state_dir(&_st)).map(|(p, n, _)| (p, n)), "application/zip");
    let Some((path, name)) = found else { return (StatusCode::NOT_FOUND, Json(json!({ "error": "no diagnostic file has been made yet" }))).into_response() };
    // a few MB at most (the collector keeps it small), so it is read whole
    match tokio::fs::read(path).await {
        Ok(bytes) => {
            let body = Body::from(bytes);
            Response::builder()
                .header(header::CONTENT_TYPE, content_type)
                .header(header::CONTENT_DISPOSITION, format!("attachment; filename=\"{name}\""))
                .body(body)
                .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
        }
        Err(_) => (StatusCode::NOT_FOUND, Json(json!({ "error": "the file is gone" }))).into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_bundle_is_found_and_other_files_are_ignored() {
        let t = std::env::temp_dir().join(format!("rf-diag-{}", std::process::id()));
        let b = t.join("bundles");
        std::fs::create_dir_all(&b).unwrap();
        assert!(newest_bundle(&t).is_none());
        std::fs::write(b.join("notes.txt"), "x").unwrap();
        std::fs::write(b.join("skyctl-diag-2026-12-08_100000.tgz"), "old").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(b.join("skyctl-diag-2026-12-08_110000.tgz"), "newer").unwrap();
        let (n, l) = newest_bundle(&t).unwrap();
        assert_eq!((n.as_str(), l), ("skyctl-diag-2026-12-08_110000.tgz", 5));
        std::fs::remove_dir_all(&t).unwrap();
    }
}
