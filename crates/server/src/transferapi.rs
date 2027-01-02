//! The routes of the file manager's storage devices and of copy and move between them (ADR 0096).

use crate::api::{error_body, AppState};
use crate::devices::Device;
use crate::transfer::{self, ApiErr, Env, PlanReq};
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Makes the transfer hub of this server (once per settings file): the engine's status says whether something records.
pub fn attach(st: &AppState) -> Arc<transfer::Hub> {
    let rx = st.engine.status.clone();
    let storage = st.storage.clone();
    let storage2 = st.storage.clone();
    let journal = st.engine.journal.clone();
    let env = Env {
        devices: Arc::new(move || crate::devices::discover(&storage)),
        busy: Arc::new(move || {
            let s = rx.borrow();
            crate::downloads::capture_busy(&s)
                || s.plan_run.as_ref().is_some_and(|p| !matches!(p.state, "done" | "ended" | "stopped" | "failed" | "skipped"))
                || s.filter_plan.as_ref().is_some_and(|p| p.phase == "running")
        }),
        sink: Arc::new(move |name, detail| {
            journal.append(json!({ "t": chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true), "event": name, "detail": detail }));
        }),
        protected: Arc::new(move |p| storage2.is_protected(p)),
        config_file: st.storage.config_file().to_path_buf(),
    };
    transfer::attach(env)
}

fn hub(st: &AppState) -> Arc<transfer::Hub> {
    transfer::hub_for(st.storage.config_file()).unwrap_or_else(|| attach(st))
}

fn fail(e: ApiErr) -> Response {
    let text = e.text();
    (StatusCode::from_u16(e.status).unwrap_or(StatusCode::BAD_REQUEST), Json(error_body(&text))).into_response()
}

/// The devices with what uses each one now.
pub async fn devices_with_use(st: &AppState) -> Vec<Device> {
    let s2 = st.storage.clone();
    let mut list = tokio::task::spawn_blocking(move || crate::devices::discover(&s2)).await.unwrap_or_default();
    let (rec, stacking) = {
        let s = st.engine.status.borrow();
        (s.capture.state != "idle" || s.capture.buffer_queued > 0 || s.capture.stopping.is_some(), s.after_burst.stacking > 0)
    };
    let downloading = st.opts.downloads.status().is_some_and(|d| d.active > 0);
    let held = hub(st).busy_devices();
    for d in list.iter_mut() {
        if d.capture {
            if rec {
                d.in_use_by.push("recording");
            }
            if stacking {
                d.in_use_by.push("stacker");
            }
            if downloading {
                d.in_use_by.push("download");
            }
        }
        if held.contains(&d.id) {
            d.in_use_by.push("transfer");
        }
    }
    list
}

/// The folder of a device named in a request (`?device=`); `None` for no device: the capture drive, as before.
pub async fn root_for(st: &AppState, device: Option<&str>) -> Result<Option<PathBuf>, Response> {
    let Some(id) = device.filter(|d| !d.is_empty()) else { return Ok(None) };
    let s2 = st.storage.clone();
    let list = tokio::task::spawn_blocking(move || crate::devices::discover(&s2)).await.unwrap_or_default();
    match list.into_iter().find(|d| d.id == id) {
        Some(d) if d.duplicate_id => Err(fail(ApiErr { status: 409, key: "transfer.refuse.same_id", params: vec![("id", d.id)] })),
        Some(d) => Ok(Some(d.root)),
        None => Err(fail(ApiErr { status: 404, key: "error.transfer.unknown_device", params: vec![] })),
    }
}

static LAST: Mutex<Option<(Instant, Value)>> = Mutex::new(None);

/// `GET /api/storage/devices`: every device with its identity, free space and what uses it. A drive that does not answer in time gives its last
/// answer back marked `stale` with its `age_s` (as `/api/storage` does).
pub async fn devices_get(State(st): State<AppState>) -> Response {
    let work = devices_with_use(&st);
    match tokio::time::timeout(Duration::from_millis(1500), work).await {
        Ok(list) => {
            let v = json!({ "devices": list, "reserve_bytes": crate::devices::NIGHTBASE_RESERVE });
            if let Ok(mut g) = LAST.lock() {
                *g = Some((Instant::now(), v.clone()));
            }
            Json(v).into_response()
        }
        Err(_) => match LAST.lock().ok().and_then(|g| g.clone()) {
            Some((at, mut v)) => {
                v["stale"] = json!(true);
                v["age_s"] = json!(at.elapsed().as_secs());
                Json(v).into_response()
            }
            None => (StatusCode::SERVICE_UNAVAILABLE, Json(json!({ "error": "the drives did not answer yet" }))).into_response(),
        },
    }
}

/// `POST /api/transfer/plan`: what a copy or move would do. Changes nothing.
pub async fn plan(State(st): State<AppState>, Json(b): Json<PlanReq>) -> Response {
    let h = hub(&st);
    match tokio::task::spawn_blocking(move || h.plan(b)).await {
        Ok(Ok(v)) => Json(v).into_response(),
        Ok(Err(e)) => fail(e),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

#[derive(Deserialize)]
pub struct StartBody {
    token: String,
    #[serde(default)]
    confirm: bool,
}

pub async fn copy(State(st): State<AppState>, Json(b): Json<StartBody>) -> Response {
    start(st, b, "copy").await
}

pub async fn move_(State(st): State<AppState>, Json(b): Json<StartBody>) -> Response {
    if !b.confirm {
        return fail(ApiErr { status: 400, key: "error.transfer.confirm", params: vec![] });
    }
    start(st, b, "move").await
}

async fn start(st: AppState, b: StartBody, op: &'static str) -> Response {
    let h = hub(&st);
    match tokio::task::spawn_blocking(move || h.start(&b.token, op)).await {
        Ok(Ok(v)) => Json(v).into_response(),
        Ok(Err(e)) => fail(e),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

pub async fn get(State(st): State<AppState>) -> Response {
    Json(hub(&st).list_json()).into_response()
}

pub async fn cancel(State(st): State<AppState>) -> Response {
    let h = hub(&st);
    match tokio::task::spawn_blocking(move || h.cancel()).await {
        Ok(Ok(v)) => Json(v).into_response(),
        Ok(Err(e)) => fail(e),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

pub async fn resume(State(st): State<AppState>) -> Response {
    let h = hub(&st);
    match tokio::task::spawn_blocking(move || h.resume()).await {
        Ok(Ok(v)) => Json(v).into_response(),
        Ok(Err(e)) => fail(e),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

/// After a change of capture drive: copies the darks and flats library (`calibration/`) of the old one to the new one, as the one transfer job.
pub async fn start_library_copy(st: &AppState, from: &str, to: &str) -> Value {
    let h = hub(st);
    let req = PlanReq { op: "copy".into(), from: transfer::FromSide { device: from.to_string(), paths: vec!["calibration".into()] }, to: transfer::ToSide { device: to.to_string() }, with_stacks: false, with_calibration: false };
    let h2 = h.clone();
    let r = tokio::task::spawn_blocking(move || -> Result<Value, ApiErr> {
        let plan = h2.plan(req)?;
        let token = plan["token"].as_str().unwrap_or_default().to_string();
        if plan["can_start"] != json!(true) {
            return Err(ApiErr { status: 409, key: "error.transfer.library_not_possible", params: vec![] });
        }
        let started = h2.start(&token, "copy")?;
        h2.mark_library_copy();
        Ok(started)
    })
    .await;
    match r {
        Ok(Ok(v)) => json!({ "started": true, "job": v["id"] }),
        Ok(Err(e)) => json!({ "started": false, "error": e.text(), "key": e.key }),
        Err(e) => json!({ "started": false, "error": e.to_string() }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tower::ServiceExt;

    async fn get(app: &axum::Router, uri: &str) -> (StatusCode, Value) {
        let r = app.clone().oneshot(axum::http::Request::get(uri).body(axum::body::Body::empty()).unwrap()).await.unwrap();
        let s = r.status();
        let b = axum::body::to_bytes(r.into_body(), 10_000_000).await.unwrap();
        (s, serde_json::from_slice(&b).unwrap_or(Value::Null))
    }

    #[tokio::test]
    async fn the_devices_are_listed_by_identity_and_the_file_routes_take_a_device() {
        let dir = std::env::temp_dir().join(format!("skyctl-devices-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data/2026-12-27/jupiter_cam_setup")).unwrap();
        std::fs::write(dir.join("data/2026-12-27/jupiter_cam_setup/burst_001.ser"), b"x").unwrap();
        let storage = Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (engine, _t) = crate::engine::spawn(storage.clone(), Default::default(), Default::default());
        let st = AppState { engine, storage, stretch: Default::default(), demand: Default::default(), access: crate::access_http::Access::temp(), opts: Default::default() };
        let app = crate::api::router(st, dir.clone());
        let (s, v) = get(&app, "/api/storage/devices").await;
        assert_eq!(s, StatusCode::OK, "{v}");
        let first = v["devices"].as_array().unwrap().iter().find(|d| d["capture"] == json!(true)).unwrap_or_else(|| panic!("no capture drive: {v}"));
        assert!(first.get("mount").is_none() && first.get("root").is_none(), "no mount point on the wire");
        let id = first["id"].as_str().unwrap().to_string();
        // the listing of a named device, and a device that is not there
        let q = id.replace(':', "%3A").replace('/', "%2F");
        let (s, l) = get(&app, &format!("/api/files/list?device={q}&path=")).await;
        assert_eq!(s, StatusCode::OK, "{l}");
        assert!(l["entries"].as_array().unwrap().iter().any(|e| e["name"] == json!("2026-12-27")), "{l}");
        let (s, e) = get(&app, "/api/files/list?device=nope&path=").await;
        assert_eq!((s, e["key"].clone()), (StatusCode::NOT_FOUND, json!("error.transfer.unknown_device")));
        let (s, _) = get(&app, &format!("/files/2026-12-27/jupiter_cam_setup/burst_001.ser?device={q}")).await;
        assert_eq!(s, StatusCode::OK);
        let (s, t) = get(&app, "/api/transfer").await;
        assert_eq!((s, t["job"].clone()), (StatusCode::OK, Value::Null));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
