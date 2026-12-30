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
    no_store(Json(st.opts.updates.view()).into_response())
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
        Ok(()) => no_store(Json(st.opts.updates.view()).into_response()),
        Err(()) => deny(StatusCode::NOT_FOUND, "error.updates.unknown_version", &[]),
    }
}

/// `POST /api/updates/check`: look for updates now (the helper's `apt-get update` for the SkyCtl source). Answers at once with the state `checking`; the page asks
/// `GET /api/updates` until it is `idle`. Allowed during a recording (it only reads the repository).
pub async fn check(State(st): State<AppState>) -> Response {
    let u = st.opts.updates.clone();
    match u.start_check() {
        Ok(()) => no_store((StatusCode::ACCEPTED, Json(u.view())).into_response()),
        Err(super::CheckRefused::Busy) => deny(StatusCode::CONFLICT, "error.updates.already_looking", &[]),
        Err(super::CheckRefused::Unavailable) => deny(StatusCode::SERVICE_UNAVAILABLE, "error.updates.not_here", &[]),
    }
}

/// `{look_daily: bool}`: look for updates by itself once a day (default on). It only looks, it never installs.
pub async fn put_settings(State(st): State<AppState>, body: Result<Json<Value>, axum::extract::rejection::JsonRejection>) -> Response {
    let Ok(Json(b)) = body else { return deny(StatusCode::BAD_REQUEST, "error.updates.invalid", &[("field", "body".into())]) };
    let Some(on) = b.get("look_daily").and_then(Value::as_bool) else { return deny(StatusCode::BAD_REQUEST, "error.updates.invalid", &[("field", "look_daily".into())]) };
    st.opts.updates.set_look_daily(on);
    no_store(Json(st.opts.updates.view()).into_response())
}

/// `POST /api/debug/sim-updates` (test routes only, `SKYCTL_UPDATE_SIM=1`): `{online?, versions?, notes?, fail?}` says what the simulated repository offers.
pub async fn sim(State(st): State<AppState>, body: Result<Json<Value>, axum::extract::rejection::JsonRejection>) -> Response {
    let Some(s) = st.opts.updates.sim() else { return deny(StatusCode::SERVICE_UNAVAILABLE, "error.updates.not_here", &[]) };
    let Ok(Json(b)) = body else { return deny(StatusCode::BAD_REQUEST, "error.updates.invalid", &[("field", "body".into())]) };
    if b["reset"] == true {
        st.opts.updates.sim_reset();
    }
    s.set(&b);
    st.opts.updates.refresh_known();
    no_store(Json(st.opts.updates.view()).into_response())
}
