//! The stacker's page: its status, settings and finished stacks. The stacker (`skyctl-stack`) is a separate program that talks to
//! the recorder through files (docs/guide/stacking.md); this module only reads those files for the web page, edits the stacker's
//! settings file, and makes thumbnails. Nothing here can start or stop the stacker: that is `systemctl`'s job.

use crate::api::AppState;
use axum::extract::{Path as UrlPath, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use skyctl_core::{Frame, PixelFormat};
use skyctl_stack::{calib::Settings, session::Entry, ser::Ser, watch::Config};
use serde_json::{json, Value};
use std::path::{Component, Path, PathBuf};

pub(crate) fn state_dir(st: &AppState) -> PathBuf {
    st.storage.config_file().parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."))
}

pub(crate) fn clean_relative(p: &str) -> bool {
    !p.is_empty() && Path::new(p).components().all(|c| matches!(c, Component::Normal(_)))
}

/// Raw dark and flat recordings in the storage folder (and its date folders), with what they were taken with, so the page can offer them.
fn calibration_files(root: &Path) -> Vec<Value> {
    let mut dirs = vec![root.to_path_buf()];
    if let Ok(rd) = std::fs::read_dir(root) {
        dirs.extend(rd.flatten().map(|e| e.path()).filter(|p| p.is_dir() && p.file_name().map_or(false, |n| n != "stacks" && n != "logs" && n != "calibration")));
    }
    // the calibration library: calibration/<camera>/darks and flats
    if let Ok(cams) = std::fs::read_dir(root.join("calibration")) {
        for cam in cams.flatten().map(|e| e.path()).filter(|p| p.is_dir()) {
            dirs.extend(["darks", "flats"].iter().map(|k| cam.join(k)).filter(|p| p.is_dir()));
        }
    }
    let mut out = Vec::new();
    for d in dirs {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let kind = if name.starts_with("dark_") { "dark" } else if name.starts_with("flat_") { "flat" } else { continue };
            let is_master = name.ends_with(skyctl_stack::master::SUFFIX);
            if !(name.ends_with(".ser") || is_master) || name.contains("_part") || name.starts_with("._") {
                continue;
            }
            // an entry with a saved master is listed once, by the master (ADR 0033); a raw recording with no master is listed as it always was
            if !is_master && skyctl_stack::master::master_path(&skyctl_stack::master::stem_of(&p)).exists() {
                continue;
            }
            let frames = if is_master { skyctl_stack::master::frames_of(&p) } else { Ser::open(&p).ok().map(|s| s.frames() as u32) };
            let Some(frames) = frames else { continue };
            let s = Settings::from_sidecar(&p);
            out.push(json!({ "path": p.strip_prefix(root).unwrap_or(&p).to_string_lossy(), "kind": kind, "frames": frames, "master": is_master, "exposure_us": s.exposure_us, "gain": s.gain }));
        }
    }
    out.sort_by(|a, b| b["path"].as_str().cmp(&a["path"].as_str()));
    out
}

// Windows and macOS have no systemd: the server runs the stacker itself.
#[cfg(any(windows, target_os = "macos"))]
pub(crate) use crate::platform::stacker::{service_state, spawn_watchdog};

#[cfg(not(any(windows, target_os = "macos")))]
pub(crate) fn service_state() -> String {
    match std::process::Command::new("systemctl").args(["is-active", "skyctl-stack"]).output() {
        Ok(o) => String::from_utf8_lossy(&o.stdout).trim().to_string(), // active | inactive | failed | activating
        Err(_) => "unknown".into(),
    }
}

/// What the watchdog has done: how many times it started the stacker since it last saw it running, and why the last try failed.
static RESTARTS: std::sync::Mutex<(u32, String)> = std::sync::Mutex::new((0, String::new()));

#[cfg(any(windows, target_os = "macos"))]
pub(crate) fn restarted(attempts: u32, error: String) { *RESTARTS.lock().unwrap() = (attempts, error); }

/// Keeps the stacker service alive. systemd already restarts it after a crash (`Restart=on-failure`), but not after it was stopped, or
/// after it failed too often: this starts it again, with a growing pause between tries, and says so in the log and in `/api/stack`
/// (`restart`). It does nothing where there is no such unit (a development machine) and while the stacker is switched off in its settings.
#[cfg(not(any(windows, target_os = "macos")))]
pub fn spawn_watchdog(state_dir: PathBuf) {
    let has_unit = std::process::Command::new("systemctl").args(["cat", "skyctl-stack.service"]).output().map(|o| o.status.success()).unwrap_or(false);
    if !has_unit {
        return;
    }
    tokio::spawn(async move {
        let mut next_try = std::time::Instant::now();
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(20)).await;
            let dir = state_dir.clone();
            let state = tokio::task::spawn_blocking(service_state).await.unwrap_or_default();
            let enabled = tokio::task::spawn_blocking(move || Config::load(&dir).enabled).await.unwrap_or(true);
            if state == "active" || state == "activating" || state == "unknown" || !enabled {
                if state == "active" {
                    *RESTARTS.lock().unwrap() = (0, String::new());
                }
                continue;
            }
            if std::time::Instant::now() < next_try {
                continue;
            }
            let attempts = RESTARTS.lock().unwrap().0 + 1;
            let out = tokio::task::spawn_blocking(|| std::process::Command::new("systemctl").args(["start", "skyctl-stack.service"]).output()).await;
            let err = match out {
                Ok(Ok(o)) if o.status.success() => String::new(),
                Ok(Ok(o)) => String::from_utf8_lossy(&o.stderr).trim().to_string(),
                Ok(Err(e)) => e.to_string(),
                Err(e) => e.to_string(),
            };
            if err.is_empty() {
                log::warn!("the stacker service was {state}: started it again (try {attempts})");
            } else {
                log::error!("the stacker service is {state} and could not be started (try {attempts}): {err}");
            }
            *RESTARTS.lock().unwrap() = (attempts, err);
            next_try = std::time::Instant::now() + std::time::Duration::from_secs((20u64 << attempts.min(5)).min(600));
        }
    });
}

fn collect(st: &AppState) -> Value {
    let dir = state_dir(st);
    let root = st.storage.dir();
    let status: Value = std::fs::read_to_string(dir.join("stack-status.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
    let manifest: Vec<Entry> = skyctl_stack::session::read_manifest(&root.join("stacks"));
    let mut stacks: Vec<(u64, Value)> = manifest
        .iter()
        .filter_map(|e| {
            let mtime = std::fs::metadata(root.join("stacks").join(&e.output)).and_then(|m| m.modified()).ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
            let mut v = serde_json::to_value(e).ok()?;
            v["path"] = json!(format!("stacks/{}", e.output));
            v["thumb"] = json!(e.output);
            v["mtime"] = json!(mtime);
            Some((mtime, v))
        })
        .collect();
    stacks.sort_by(|a, b| b.0.cmp(&a.0));
    let total = stacks.len();
    json!({
        "service": service_state(),
        "restart": { "attempts": RESTARTS.lock().unwrap().0, "error": RESTARTS.lock().unwrap().1 },
        "status": status,
        "config": Config::load(&dir),
        "stacks": stacks.into_iter().take(48).map(|s| s.1).collect::<Vec<_>>(),
        "total": total,
        "calibration": calibration_files(&root),
    })
}

pub async fn stack_get(State(st): State<AppState>) -> Json<Value> {
    Json(tokio::task::spawn_blocking(move || collect(&st)).await.unwrap_or(Value::Null))
}

/// Changes some of the stacker's settings (any of: enabled, policy, min_gap_s, keep_percent, multipoint, ap_half, search, min_structure, threads, float, flat, darks, include_unmarked, disc_mask, disc_scale).
pub async fn stack_config_put(State(st): State<AppState>, Json(patch): Json<Value>) -> Response {
    let path = state_dir(&st).join("stack.json");
    let mut cur: serde_json::Map<String, Value> = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let Some(p) = patch.as_object() else { return (StatusCode::BAD_REQUEST, Json(json!({ "error": "send an object" }))).into_response() };
    for key in ["enabled", "policy", "min_gap_s", "keep_percent", "multipoint", "ap_half", "search", "min_structure", "threads", "float", "flat", "darks", "include_unmarked", "disc_mask", "disc_scale"] {
        if let Some(v) = p.get(key) {
            cur.insert(key.into(), v.clone());
        }
    }
    let mut cfg: Config = match serde_json::from_value(Value::Object(cur.clone())) {
        Ok(c) => c,
        Err(e) => return (StatusCode::BAD_REQUEST, Json(json!({ "error": format!("not a valid setting: {e}") }))).into_response(),
    };
    cfg.keep_percent = cfg.keep_percent.clamp(1.0, 100.0);
    cfg.threads = cfg.threads.clamp(1, 4);
    cfg.ap_half = cfg.ap_half.clamp(8, 64);
    cfg.search = cfg.search.clamp(4, 40);
    cfg.min_structure = cfg.min_structure.clamp(0.0, 1.0);
    cfg.disc_scale = cfg.disc_scale.clamp(0.8, 1.2);
    cfg.min_gap_s = cfg.min_gap_s.clamp(0.0, 600.0);
    if cfg.flat.as_deref().map_or(false, |f| !clean_relative(f)) || cfg.darks.iter().any(|d| !clean_relative(d)) {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "flat and dark files are named relative to the storage folder" }))).into_response();
    }
    let tmp = path.with_extension("json.tmp");
    let body = serde_json::to_vec_pretty(&cfg).unwrap_or_default();
    if let Err(e) = std::fs::write(&tmp, body).and_then(|_| std::fs::rename(&tmp, &path)) {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": format!("could not save: {e}") }))).into_response();
    }
    Json(cfg).into_response()
}

/// Where the small PNG of `stacks/<rel>` is cached: `stacks/.thumbs/<rel, its folders joined by __>.png`.
pub fn thumb_path(stacks: &Path, rel: &str) -> PathBuf { stacks.join(".thumbs").join(format!("{}.png", rel.replace('/', "__"))) }

/// Removes the cached previews of what was just deleted below the capture folder `root`: of one stack, or of every stack of a folder of
/// `stacks/`. Anything outside `stacks/` has none. A cache: a failure is not an error.
pub fn forget_thumbs(root: &Path, deleted: &Path) {
    let stacks = root.join("stacks");
    let Ok(rel) = deleted.strip_prefix(&stacks) else { return };
    let rel = rel.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/");
    if rel.is_empty() || rel.starts_with(".thumbs") { return }
    let _ = std::fs::remove_file(thumb_path(&stacks, &rel));
    let below = format!("{}__", rel.replace('/', "__"));
    for e in std::fs::read_dir(stacks.join(".thumbs")).into_iter().flatten().flatten() {
        if e.file_name().to_string_lossy().starts_with(&below) { let _ = std::fs::remove_file(e.path()); }
    }
}

/// A small PNG of a finished stack (display only), made on first request and kept in `stacks/.thumbs/`.
pub async fn stack_thumb(State(st): State<AppState>, UrlPath(rel): UrlPath<String>) -> Response {
    if !clean_relative(&rel) || !rel.ends_with(".fits") {
        return StatusCode::BAD_REQUEST.into_response();
    }
    // through the one door: a link in stacks/ that leads out of the capture folder is not a stack
    if st.storage.capture_path(&format!("stacks/{rel}")).is_err() {
        return StatusCode::NOT_FOUND.into_response();
    }
    let root = st.storage.dir().join("stacks");
    let (fits, thumb) = (root.join(&rel), thumb_path(&root, &rel));
    let made = tokio::task::spawn_blocking(move || -> Result<PathBuf, String> {
        let newer = |a: &Path, b: &Path| matches!((std::fs::metadata(a).and_then(|m| m.modified()), std::fs::metadata(b).and_then(|m| m.modified())), (Ok(x), Ok(y)) if x >= y);
        if !(thumb.exists() && newer(&thumb, &fits)) {
            // a colour stack (three planes, ADR 0041) gets a colour picture, white balanced for the picture only
            let colour = skyctl_stack::fits::read_cards(&fits)?.iter().any(|(k, v)| k == "NAXIS3" && v == "3");
            std::fs::create_dir_all(thumb.parent().unwrap()).map_err(|e| e.to_string())?;
            let tmp = thumb.with_extension("png.tmp");
            if colour {
                let (w, h, rgb) = skyctl_stack::fits::preview_rgb(&fits, 640)?;
                let img = skyctl_capture::debayer::Rgb16 { width: w as u32, height: h as u32, data: rgb.iter().map(|&b| b as u16 * 257).collect() };
                skyctl_capture::write_png_rgb(&tmp, &img).map_err(|e| e.to_string())?;
            } else {
                let (w, h, px) = skyctl_stack::fits::preview(&fits, 640)?;
                skyctl_capture::write_png(&tmp, &Frame::new(w as u32, h as u32, PixelFormat::Mono8, px)).map_err(|e| e.to_string())?;
            }
            std::fs::rename(&tmp, &thumb).map_err(|e| e.to_string())?;
        }
        Ok(thumb)
    })
    .await;
    match made {
        Ok(Ok(p)) => match std::fs::read(&p) {
            Ok(bytes) => ([(header::CONTENT_TYPE, "image/png"), (header::CACHE_CONTROL, "max-age=300")], bytes).into_response(),
            Err(_) => StatusCode::NOT_FOUND.into_response(),
        },
        Ok(Err(e)) => (StatusCode::NOT_FOUND, Json(json!({ "error": e }))).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

#[derive(serde::Deserialize)]
pub struct RestackBody { path: String, #[serde(default)] confirm: bool }

/// Makes the stacker do a stack (or every stack in a folder of `stacks/`) again from its recording: the finished FITS files are
/// deleted and their lines leave the manifest, so the stacker finds the recordings unstacked. Needs `confirm: true` and a stacker
/// that is not in the middle of a job (it keeps the manifest). A stack whose recording is gone cannot be remade and is refused.
pub async fn stack_restack(State(st): State<AppState>, Json(b): Json<RestackBody>) -> Response {
    let bad = |c: StatusCode, e: String| (c, Json(json!({ "error": e }))).into_response();
    if !b.confirm {
        return bad(StatusCode::BAD_REQUEST, "this deletes the stacks and makes them again: send {\"confirm\": true}".into());
    }
    let rel = b.path.trim_matches('/').strip_prefix("stacks/").map(|s| s.to_string()).or_else(|| (b.path.trim_matches('/') == "stacks").then(String::new));
    let Some(rel) = rel.filter(|r| r.is_empty() || clean_relative(r)) else { return bad(StatusCode::BAD_REQUEST, "choose a stack or a folder inside stacks/".into()) };
    if st.engine.status.borrow().capture.state != "idle" {
        return bad(StatusCode::CONFLICT, "a capture is running or still writing".into());
    }
    let (dir, root) = (state_dir(&st), st.storage.dir());
    match tokio::task::spawn_blocking(move || -> Result<(usize, usize), (StatusCode, String)> {
        let status: Value = std::fs::read_to_string(dir.join("stack-status.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
        if status["state"] == "working" {
            return Err((StatusCode::CONFLICT, "the stacker is working: wait until it is idle (it keeps the list of finished stacks)".into()));
        }
        let mut manifest: Vec<Entry> = skyctl_stack::session::read_manifest(&root.join("stacks"));
        let hit = |e: &Entry| rel.is_empty() || e.output == rel || e.output.starts_with(&format!("{rel}/"));
        let (mine, keep): (Vec<Entry>, Vec<Entry>) = manifest.drain(..).partition(|e| hit(e));
        let missing = mine.iter().filter(|e| !root.join(&e.source).is_file()).count();
        if missing > 0 {
            return Err((StatusCode::BAD_REQUEST, format!("{missing} of these stacks have no recording any more: they cannot be made again")));
        }
        skyctl_stack::session::write_manifest(&root.join("stacks"), &keep).map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("could not save the list of stacks: {e}")))?;
        let mut removed = 0;
        for e in &mine {
            let fits = root.join("stacks").join(&e.output);
            if std::fs::remove_file(&fits).is_ok() {
                forget_thumbs(&root, &fits);
                removed += 1;
            }
        }
        Ok((mine.len(), removed))
    })
    .await
    {
        Ok(Ok((n, removed))) => Json(json!({ "queued": n, "deleted": removed })).into_response(),
        Ok(Err((c, e))) => bad(c, e),
        Err(e) => bad(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

#[derive(serde::Deserialize)]
pub struct MeasureBody {
    path: String,
    /// Measure again the stacks that already have numbers.
    #[serde(default)]
    again: bool,
}

/// Asks the stacker service to measure old stacks (how bright, sharp and noisy each is: ADR 0036). The server does no work itself: it
/// leaves a small request file in the stacker's folder, and the stacker (nice 19, one stack at a time, only while no recording of any kind is
/// under way, after everything waiting to be stacked) reads each FITS, writes the numbers into its header and into `stacks/manifest.json`
/// and never touches the pixels. Refused while a capture runs, and when no stacker service is running to do it.
pub async fn stack_measure(State(st): State<AppState>, Json(b): Json<MeasureBody>) -> Response {
    let bad = |c: StatusCode, e: &str| (c, Json(json!({ "error": e }))).into_response();
    let rel = b.path.trim_matches('/').to_string();
    if !(rel == "stacks" || rel.starts_with("stacks/")) || !(rel == "stacks" || clean_relative(&rel)) {
        return bad(StatusCode::BAD_REQUEST, "choose a stack or a folder inside stacks/");
    }
    if st.engine.status.borrow().capture.state != "idle" {
        return bad(StatusCode::CONFLICT, "a capture is running or still writing: the stacks are measured when it is over");
    }
    let (dir, root) = (state_dir(&st), st.storage.dir());
    let svc = tokio::task::spawn_blocking(service_state).await.unwrap_or_default();
    if svc != "active" {
        return bad(StatusCode::CONFLICT, "the stacker is not running: it does this work (start it, then try again)");
    }
    let res = tokio::task::spawn_blocking(move || -> Result<(usize, usize), String> {
        let out = root.join("stacks");
        let list = skyctl_stack::session::read_manifest(&out);
        let inside = |o: &str| {
            let full = format!("stacks/{o}");
            full == rel || rel == "stacks" || full.starts_with(&format!("{rel}/"))
        };
        let (mut want, mut have) = (Vec::<String>::new(), 0usize);
        for e in list.iter().filter(|e| inside(&e.output) && out.join(&e.output).is_file()) {
            if e.measure.is_some() && !b.again {
                have += 1;
            } else {
                want.push(format!("stacks/{}", e.output));
            }
        }
        if want.is_empty() {
            return Ok((0, have));
        }
        let reqs = dir.join(skyctl_stack::watch::MEASURE_REQUESTS);
        std::fs::create_dir_all(&reqs).map_err(|e| format!("could not leave the request for the stacker: {e}"))?;
        let name = format!("{}.json", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
        let (tmp, fin) = (reqs.join(format!("{name}.tmp")), reqs.join(&name));
        std::fs::write(&tmp, serde_json::to_vec(&json!({ "paths": want })).unwrap_or_default()).and_then(|_| std::fs::rename(&tmp, &fin)).map_err(|e| format!("could not leave the request for the stacker: {e}"))?;
        Ok((want.len(), have))
    })
    .await;
    match res {
        Ok(Ok((queued, already))) => Json(json!({ "queued": queued, "already_measured": already })).into_response(),
        Ok(Err(e)) => bad(StatusCode::INTERNAL_SERVER_ERROR, &e),
        Err(e) => bad(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
}

/// How the measuring goes: `{service, measure: {queued, done, failed, current, last_error}}` from the stacker's status file (cheap: the page polls it).
pub async fn stack_measure_get(State(st): State<AppState>) -> Json<Value> {
    let dir = state_dir(&st);
    let status: Value = tokio::task::spawn_blocking(move || std::fs::read_to_string(dir.join("stack-status.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null)).await.unwrap_or(Value::Null);
    Json(json!({ "measure": if status["measure"].is_null() { json!({ "queued": 0, "done": 0, "failed": 0, "current": null, "last_error": null }) } else { status["measure"].clone() }, "updated": status["updated"] }))
}
