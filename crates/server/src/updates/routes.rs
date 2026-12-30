//! `GET /api/updates` and `PUT /api/updates/versions/:version` (ADR 0098).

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
