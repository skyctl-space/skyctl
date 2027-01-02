//! `GET /api/updates`, `POST /api/updates/check`, `PUT /api/updates/settings` and `PUT /api/updates/versions/:version` (ADR 0098).

use crate::access_http::{deny, no_store};
use crate::api::AppState;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::Value;

/// The page's list: the running version, what the box keeps about each version it ran, and their release notes. Nothing secret: the same for every device.
pub async fn get(State(st): State<AppState>) -> Response {
    no_store(Json(full_view(&st)).into_response())
}

/// What stops an install or a pin now (the one list the desktop shell uses too), as a code the page translates, or `None`.
fn busy(st: &AppState) -> Option<skyctl_shell_logic::Busy> {
    let status = serde_json::to_value(&*st.engine.status.borrow()).unwrap_or(Value::Null);
    skyctl_shell_logic::busy_why(&status, skyctl_shell_logic::Stop::Update)
}

/// The page's state plus `busy` (why Install, Go back and Pin are greyed right now).
pub fn full_view(st: &AppState) -> Value {
    let mut v = st.opts.updates.view();
    v["busy"] = match busy(st) {
        Some(b) => serde_json::json!({"code": b.code, "text": b.text}),
        None => Value::Null,
    };
    v
}

fn refused(r: super::install::Refused) -> Response {
    use super::install::Refused::*;
    match r {
        Unavailable => deny(StatusCode::SERVICE_UNAVAILABLE, "error.updates.not_here", &[]),
        Pinned => deny(StatusCode::CONFLICT, "error.updates.pinned", &[]),
        Busy(why) => deny(StatusCode::CONFLICT, "error.updates.busy", &[("reason", why)]),
        Already => deny(StatusCode::CONFLICT, "error.updates.already_installing", &[]),
        UnknownVersion => deny(StatusCode::NOT_FOUND, "error.updates.unknown_version", &[]),
        Direction => deny(StatusCode::BAD_REQUEST, "error.updates.wrong_direction", &[]),
        BelowFloor => deny(StatusCode::BAD_REQUEST, "error.updates.below_floor", &[]),
    }
}

fn version_of(b: &Value) -> Option<String> {
    b.get("version").and_then(Value::as_str).filter(|v| v.len() <= 40).map(str::to_string)
}

/// `POST /api/updates/install` `{version}`: update to a newer version the repository lists (or an installer kept on the box). Answers 202 at once with the
/// page's state; the helper copies the settings, installs, and the new version has four minutes to answer or the old one comes back by itself. Admin only,
/// audited; refused with the reason while something runs that an update would interrupt, and while pinned.
pub async fn install(State(st): State<AppState>, body: Result<Json<Value>, axum::extract::rejection::JsonRejection>) -> Response {
    let Ok(Json(b)) = body else { return deny(StatusCode::BAD_REQUEST, "error.updates.invalid", &[("field", "body".into())]) };
    let Some(version) = version_of(&b) else { return deny(StatusCode::BAD_REQUEST, "error.updates.invalid", &[("field", "version".into())]) };
    let why = busy(&st).map(|b| b.text.to_string());
    match st.opts.updates.begin_install("update", &version, None, why) {
        Ok(_) => no_store((StatusCode::ACCEPTED, Json(full_view(&st))).into_response()),
        Err(r) => refused(r),
    }
}

/// `POST /api/updates/go-back` `{version, settings: "copy"|"keep"}`: go back to an older version (from 1.0.0-beta5 on). `copy` puts back the settings copy taken
/// when that version was left (what that undoes is in `GET /api/updates`, `versions[].undo`), `keep` keeps today's. Today's are copied first either way.
pub async fn go_back(State(st): State<AppState>, body: Result<Json<Value>, axum::extract::rejection::JsonRejection>) -> Response {
    let Ok(Json(b)) = body else { return deny(StatusCode::BAD_REQUEST, "error.updates.invalid", &[("field", "body".into())]) };
    let Some(version) = version_of(&b) else { return deny(StatusCode::BAD_REQUEST, "error.updates.invalid", &[("field", "version".into())]) };
    let restore = match b.get("settings").and_then(Value::as_str) {
        Some("copy") => "copy",
        Some("keep") => "keep",
        _ => return deny(StatusCode::BAD_REQUEST, "error.updates.invalid", &[("field", "settings".into())]),
    };
    let why = busy(&st).map(|b| b.text.to_string());
    match st.opts.updates.begin_install("go_back", &version, Some(restore), why) {
        Ok(_) => no_store((StatusCode::ACCEPTED, Json(full_view(&st))).into_response()),
        Err(r) => refused(r),
    }
}

/// `PUT /api/updates/pin` (hold the app and its packages with `apt-mark hold`) and `DELETE /api/updates/pin` (release them).
pub async fn pin(State(st): State<AppState>, on: bool) -> Response {
    let why = busy(&st).map(|b| b.text.to_string());
    match st.opts.updates.set_pin(on, why) {
        Ok(()) => no_store(Json(full_view(&st)).into_response()),
        Err(super::install::PinRefused::Refused(r)) => refused(r),
        Err(super::install::PinRefused::Helper(f)) => deny(StatusCode::BAD_GATEWAY, "error.updates.helper_failed", &[("code", f.code)]),
    }
}

pub async fn put_pin(st: State<AppState>) -> Response {
    pin(st, true).await
}

pub async fn delete_pin(st: State<AppState>) -> Response {
    pin(st, false).await
}

/// `DELETE /api/updates/install`: the person has read how the last install ended; the notice goes away.
pub async fn dismiss(State(st): State<AppState>) -> Response {
    st.opts.updates.dismiss_install();
    no_store(Json(full_view(&st)).into_response())
}

/// `{note?: text up to 500 characters, good?: bool}` for one version of the list. The note is cleaned (`clean_text`) and only ever shown as text.
pub async fn put_version(State(st): State<AppState>, Path(version): Path<String>, body: Result<Json<Value>, axum::extract::rejection::JsonRejection>) -> Response {
    let Ok(Json(b)) = body else { return deny(StatusCode::BAD_REQUEST, "error.updates.invalid", &[("field", "body".into())]) };
    let note = match b.get("note") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) if s.len() <= 4000 => Some(s.as_str()),
        _ => return deny(StatusCode::BAD_REQUEST, "error.updates.invalid", &[("field", "note".into())]),
    };
    let good = match b.get("good") {
        None | Some(Value::Null) => None,
        Some(Value::Bool(g)) => Some(*g),
        _ => return deny(StatusCode::BAD_REQUEST, "error.updates.invalid", &[("field", "good".into())]),
    };
    if note.is_none() && good.is_none() {
        return deny(StatusCode::BAD_REQUEST, "error.updates.invalid", &[("field", "body".into())]);
    }
    match st.opts.updates.set(&version, note, good) {
        Ok(()) => no_store(Json(full_view(&st)).into_response()),
        Err(()) => deny(StatusCode::NOT_FOUND, "error.updates.unknown_version", &[]),
    }
}

/// `POST /api/updates/check`: look for updates now (the helper's `apt-get update` for the SkyCtl source). Answers at once with the state `checking`; the page asks
/// `GET /api/updates` until it is `idle`. Allowed during a recording (it only reads the repository).
pub async fn check(State(st): State<AppState>) -> Response {
    let u = st.opts.updates.clone();
    match u.start_check() {
        Ok(()) => no_store((StatusCode::ACCEPTED, Json(full_view(&st))).into_response()),
        Err(super::CheckRefused::Busy) => deny(StatusCode::CONFLICT, "error.updates.already_looking", &[]),
        Err(super::CheckRefused::Unavailable) => deny(StatusCode::SERVICE_UNAVAILABLE, "error.updates.not_here", &[]),
    }
}

/// `{look_daily: bool}`: look for updates by itself once a day (default on). It only looks, it never installs.
pub async fn put_settings(State(st): State<AppState>, body: Result<Json<Value>, axum::extract::rejection::JsonRejection>) -> Response {
    let Ok(Json(b)) = body else { return deny(StatusCode::BAD_REQUEST, "error.updates.invalid", &[("field", "body".into())]) };
    let Some(on) = b.get("look_daily").and_then(Value::as_bool) else { return deny(StatusCode::BAD_REQUEST, "error.updates.invalid", &[("field", "look_daily".into())]) };
    st.opts.updates.set_look_daily(on);
    no_store(Json(full_view(&st)).into_response())
}

/// `POST /api/debug/sim-updates` (test routes only, `SKYCTL_UPDATE_SIM=1`): `{online?, versions?, notes?, fail?}` says what the simulated repository offers.
pub async fn sim(State(st): State<AppState>, body: Result<Json<Value>, axum::extract::rejection::JsonRejection>) -> Response {
    let Some(s) = st.opts.updates.sim() else { return deny(StatusCode::SERVICE_UNAVAILABLE, "error.updates.not_here", &[]) };
    let Ok(Json(b)) = body else { return deny(StatusCode::BAD_REQUEST, "error.updates.invalid", &[("field", "body".into())]) };
    if b["reset"] == true {
        st.opts.updates.sim_reset();
    }
    if let Some(v) = b["running"].as_str() {
        st.opts.updates.sim_running(v);
    }
    s.set(&b);
    st.opts.updates.refresh_known();
    let mut v = full_view(&st);
    {
        let g = s.s.lock().unwrap_or_else(|e| e.into_inner());
        v["sim"] = serde_json::json!({"asked": g.asked, "held": g.held});
    }
    no_store(Json(v).into_response())
}
