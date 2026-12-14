//! The seeing of bursts and the best of them stacked together (ADR 0050). Like measuring old stacks (`stack_api::stack_measure`), the server does
//! no work itself: it checks a request and leaves it as one small file in the stacker's folder, and the stacker (`rustflare-stack watch`, nice 19,
//! one job at a time, only while nothing is recording) does it.

use crate::api::AppState;
use crate::stack_api::{clean_relative, service_state, state_dir};
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// Leaves a request in the stacker's folder (one small file, written through a temporary one, as the measure requests are).
fn leave_request(dir: &Path, kind: &str, body: Value) -> Result<(), String> {
    let reqs = dir.join(kind);
    std::fs::create_dir_all(&reqs).map_err(|e| format!("could not leave the request for the stacker: {e}"))?;
    let name = format!("{}.json", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
    let (tmp, fin) = (reqs.join(format!("{name}.tmp")), reqs.join(&name));
    std::fs::write(&tmp, serde_json::to_vec(&body).unwrap_or_default()).and_then(|_| std::fs::rename(&tmp, &fin)).map_err(|e| format!("could not leave the request for the stacker: {e}"))
}

/// Every recording (`.ser`, not a continuation part, not a calibration frame) at or below `rel` of the drive, as paths below it.
fn recordings_below(root: &Path, rel: &str) -> Vec<String> {
    let base = if rel.is_empty() { root.to_path_buf() } else { root.join(rel) };
    if base.is_file() {
        return if rel.ends_with(".ser") { vec![rel.to_string()] } else { vec![] };
    }
    rustflare_stack::session::find_recordings(&base).into_iter().filter_map(|p| p.strip_prefix(root).ok().map(|r| r.to_string_lossy().to_string())).collect()
}

/// What `POST /api/stack/seeing` does once its checks are over: asks for the seeing of the recordings at or below `rel` that have none.
/// Returns (queued, already measured).
fn queue_seeing(state_dir: &Path, root: &Path, rel: &str) -> Result<(usize, usize), String> {
    let out = root.join("stacks");
    let (mut want, mut have) = (Vec::<String>::new(), 0usize);
    for r in recordings_below(root, rel) {
        if rustflare_stack::session::seeing_of(&out, &r).is_some() { have += 1 } else { want.push(r) }
    }
    if !want.is_empty() {
        leave_request(state_dir, rustflare_stack::watch::SEEING_REQUESTS, json!({ "recordings": want }))?;
    }
    Ok((want.len(), have))
}

#[derive(serde::Deserialize)]
pub struct SeeingBody {
    /// A folder (or one recording) of the drive: `""` is the whole drive.
    #[serde(default)]
    path: String,
}

/// Asks the stacker to work out the seeing of the recordings of a folder that have none (bursts recorded before the summary existed, or never
/// stacked): the stacker reads each recording once, as it does to rank its frames, at low priority, one at a time and only while nothing is
/// recording. Nothing is stacked and no picture changes. Same refusals as measuring: 409 while capturing or when no stacker is running.
pub async fn stack_seeing(State(st): State<AppState>, Json(b): Json<SeeingBody>) -> Response {
    let bad = |c: StatusCode, e: &str| (c, Json(json!({ "error": e }))).into_response();
    let rel = b.path.trim_matches('/').to_string();
    if !rel.is_empty() && (!clean_relative(&rel) || rel == "stacks" || rel.starts_with("stacks/")) {
        return bad(StatusCode::BAD_REQUEST, "choose a folder or a recording of the drive, not a stack");
    }
    if st.engine.status.borrow().capture.state != "idle" {
        return bad(StatusCode::CONFLICT, "a capture is running or still writing: the bursts are looked at when it is over");
    }
    let (dir, root) = (state_dir(&st), st.storage.dir());
    if tokio::task::spawn_blocking(service_state).await.unwrap_or_default() != "active" {
        return bad(StatusCode::CONFLICT, "the stacker is not running: it does this work (start it, then try again)");
    }
    match tokio::task::spawn_blocking(move || queue_seeing(&dir, &root, &rel)).await {
        Ok(Ok((queued, already))) => Json(json!({ "queued": queued, "already_measured": already })).into_response(),
        Ok(Err(e)) => bad(StatusCode::INTERNAL_SERVER_ERROR, &e),
        Err(e) => bad(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
}

#[derive(serde::Deserialize)]
pub struct BestBody {
    /// The recordings to stack together, paths below the drive (`2026-12-08/sun_ha_cam/seq_101010.ser`).
    #[serde(default)]
    paths: Vec<String>,
}

/// Checks a request to stack bursts together and leaves it for the stacker. Returns the stack's path below the drive.
fn queue_best(state_dir: &Path, root: &Path, paths: &[String]) -> Result<String, (StatusCode, String)> {
    let bad = |e: String| (StatusCode::BAD_REQUEST, e);
    let n = paths.len();
    if !(2..=rustflare_stack::session::BEST_MAX).contains(&n) {
        return Err(bad(format!("choose from 2 to {} recordings to stack together (you chose {n})", rustflare_stack::session::BEST_MAX)));
    }
    let mut files: Vec<PathBuf> = Vec::new();
    for p in paths {
        let p = p.trim_matches('/');
        if !clean_relative(p) || !p.ends_with(".ser") || p.starts_with("stacks/") {
            return Err(bad(format!("{p} is not a recording of the drive")));
        }
        let full = root.join(p);
        if !full.is_file() {
            return Err(bad(format!("{p} is not on the drive")));
        }
        files.push(full);
    }
    files.sort();
    files.dedup();
    if files.len() != n {
        return Err(bad("a recording is named twice".into()));
    }
    let settings = rustflare_stack::calib::Settings::from_sidecar(&files[0]);
    let rel = |f: &Path| f.strip_prefix(root).unwrap_or(f).to_string_lossy().to_string();
    if let Some(f) = files.iter().skip(1).find(|f| rustflare_stack::calib::Settings::from_sidecar(f) != settings) {
        return Err(bad(format!("{} was taken with other settings (exposure, gain, or turned over after a flip) than {}: stack bursts of one kind together", rel(f), rel(&files[0]))));
    }
    let (output, _) = rustflare_stack::session::best_name(root, &root.join("stacks"), &files);
    leave_request(state_dir, rustflare_stack::watch::COMBINE_REQUESTS, json!({ "recordings": files.iter().map(|f| rel(f)).collect::<Vec<_>>() })).map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(rel(&output))
}

/// Stack the best bursts together: the stacker ranks the frames of all the chosen recordings as one list and keeps the best part of that, into
/// one still under `stacks/` beside the day's other stacks (ADR 0050). The recordings are not changed. Refused (409) while a capture runs or is
/// still writing, and when no stacker is running; 400 for recordings that do not exist, are not recordings, or were taken with other settings.
pub async fn stack_best(State(st): State<AppState>, Json(b): Json<BestBody>) -> Response {
    let bad = |c: StatusCode, e: &str| (c, Json(json!({ "error": e }))).into_response();
    if st.engine.status.borrow().capture.state != "idle" {
        return bad(StatusCode::CONFLICT, "a capture is running or still writing: stack the bursts when it is over");
    }
    let (dir, root) = (state_dir(&st), st.storage.dir());
    if tokio::task::spawn_blocking(service_state).await.unwrap_or_default() != "active" {
        return bad(StatusCode::CONFLICT, "the stacker is not running: it does this work (start it, then try again)");
    }
    match tokio::task::spawn_blocking(move || queue_best(&dir, &root, &b.paths)).await {
        Ok(Ok(output)) => Json(json!({ "queued": true, "output": output })).into_response(),
        Ok(Err((c, e))) => bad(c, &e),
        Err(e) => bad(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
}

/// How the seeing pass and the combined stacks go: `{seeing: {queued, done, failed, current, last_error}, combine: {...}, updated}` from the
/// stacker's status file (cheap: the page polls it).
pub async fn stack_seeing_get(State(st): State<AppState>) -> Json<Value> {
    let dir = state_dir(&st);
    let status: Value = tokio::task::spawn_blocking(move || std::fs::read_to_string(dir.join("stack-status.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null)).await.unwrap_or(Value::Null);
    let idle = json!({ "queued": 0, "done": 0, "failed": 0, "current": null, "last_error": null });
    let pick = |k: &str| if status[k].is_null() { idle.clone() } else { status[k].clone() };
    Json(json!({ "seeing": pick("seeing"), "combine": pick("combine"), "updated": status["updated"] }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rf-stack-best-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_request_to_stack_bursts_together_is_checked_and_left_for_the_stacker() {
        let (state, root) = (tmp("state"), tmp("root"));
        std::fs::create_dir_all(root.join("2026-12-08/cam")).unwrap();
        for n in ["seq_100000", "seq_100100", "seq_100200"] {
            std::fs::write(root.join(format!("2026-12-08/cam/{n}.ser")), b"x").unwrap();
        }
        std::fs::write(root.join("2026-12-08/cam/seq_100100.json"), r#"{"controls":{"exposure_us":9000,"gain":120}}"#).unwrap();
        let go = |p: &[&str]| queue_best(&state, &root, &p.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        // one recording, a stack, a path that leaves the drive, a missing file, a repeated one: refused with a 400 and nothing is left for the stacker
        for bad in [vec!["2026-12-08/cam/seq_100000.ser"], vec!["2026-12-08/cam/seq_100000.ser", "stacks/x.ser"], vec!["2026-12-08/cam/seq_100000.ser", "../x.ser"], vec!["2026-12-08/cam/seq_100000.ser", "2026-12-08/cam/none.ser"], vec!["2026-12-08/cam/seq_100000.ser", "2026-12-08/cam/seq_100000.ser"]] {
            assert_eq!(go(&bad).unwrap_err().0, StatusCode::BAD_REQUEST, "{bad:?}");
        }
        assert!(!state.join(rustflare_stack::watch::COMBINE_REQUESTS).exists());
        // two recordings: the path of the stack comes back, and the request is one file in the stacker's folder
        let out = go(&["2026-12-08/cam/seq_100200.ser", "2026-12-08/cam/seq_100000.ser"]).unwrap();
        assert_eq!(out, "stacks/2026-12-08/cam/stack_best2_seq_100000.fits");
        let files: Vec<_> = std::fs::read_dir(state.join(rustflare_stack::watch::COMBINE_REQUESTS)).unwrap().flatten().collect();
        assert_eq!(files.len(), 1);
        let v: Value = serde_json::from_str(&std::fs::read_to_string(files[0].path()).unwrap()).unwrap();
        assert_eq!(v["recordings"], json!(["2026-12-08/cam/seq_100000.ser", "2026-12-08/cam/seq_100200.ser"]), "sorted by name");
        // another exposure: refused
        assert_eq!(go(&["2026-12-08/cam/seq_100000.ser", "2026-12-08/cam/seq_100100.ser"]).unwrap_err().0, StatusCode::BAD_REQUEST);
        let _ = (std::fs::remove_dir_all(&state), std::fs::remove_dir_all(&root));
    }

    #[test]
    fn the_seeing_request_names_only_recordings_that_have_none() {
        let (state, root) = (tmp("state2"), tmp("root2"));
        std::fs::create_dir_all(root.join("2026-12-08/cam")).unwrap();
        std::fs::create_dir_all(root.join("stacks")).unwrap();
        for n in ["seq_100000", "seq_100100", "seq_100200_part2", "dark_100300"] {
            std::fs::write(root.join(format!("2026-12-08/cam/{n}.ser")), b"x").unwrap();
        }
        let sg = rustflare_stack::seeing::summarise(&[1.0, 2.0, 3.0, 4.0], None).unwrap();
        rustflare_stack::seeing::record(&root.join("stacks"), "2026-12-08/cam/seq_100000.ser", &sg).unwrap();
        let (queued, already) = queue_seeing(&state, &root, "2026-12-08").unwrap();
        assert_eq!((queued, already), (1, 1), "a continuation part and a dark are not bursts");
        let f = std::fs::read_dir(state.join(rustflare_stack::watch::SEEING_REQUESTS)).unwrap().next().unwrap().unwrap().path();
        let v: Value = serde_json::from_str(&std::fs::read_to_string(f).unwrap()).unwrap();
        assert_eq!(v["recordings"], json!(["2026-12-08/cam/seq_100100.ser"]));
        let _ = (std::fs::remove_dir_all(&state), std::fs::remove_dir_all(&root));
    }
}
