//! The routes of the live stack (`livestack.rs`): `/api/live-stack*`.

use crate::api::{error_body, AppState};
use crate::livestack::{self, Colour, Stretch};
use axum::extract::State;
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

fn bad(e: String) -> Response { (StatusCode::BAD_REQUEST, Json(error_body(&e))).into_response() }
fn state_of(st: &AppState) -> Value { json!(st.opts.night.live_stack.status()) }

pub async fn get_status(State(st): State<AppState>) -> Json<Value> {
    Json(match st.opts.night.live_stack.status() { Some(s) => json!(s), None => json!({ "state": "idle" }) })
}

pub async fn picture(State(st): State<AppState>) -> Response {
    match st.opts.night.live_stack.picture() {
        Some(j) => ([(header::CONTENT_TYPE, "image/jpeg"), (header::CACHE_CONTROL, "no-store")], j.to_vec()).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

#[derive(Deserialize, Default)]
pub struct StartBody { exposure_s: Option<f64> }

pub async fn start(State(st): State<AppState>, body: Option<Json<StartBody>>) -> Response {
    let exposure = body.and_then(|b| b.0.exposure_s).unwrap_or(livestack::DEFAULT_EXPOSURE_S);
    match livestack::start(&st, exposure).await {
        Ok(s) => Json(json!(s)).into_response(),
        Err(e) if crate::msg::lookup(&e).is_some_and(|(k, _)| k == "error.a_live_stack_is_already_running") => (StatusCode::CONFLICT, Json(error_body(&e))).into_response(),
        Err(e) => bad(e),
    }
}

pub async fn stop(State(st): State<AppState>) -> Response {
    match livestack::stop(&st).await { Ok(()) => Json(state_of(&st)).into_response(), Err(e) => bad(e) }
}

#[derive(Deserialize)]
pub struct DisplayBody { stretch: Option<String>, colour: Option<String> }

pub async fn display(State(st): State<AppState>, Json(b): Json<DisplayBody>) -> Response {
    let stretch = match b.stretch.as_deref().map(Stretch::parse) { Some(None) => return bad(crate::msg::keyed("error.the_live_stack_stretch_is_auto_gentle_or", &[])), Some(s) => s, None => None };
    let colour = match b.colour.as_deref().map(Colour::parse) { Some(None) => return bad(crate::msg::keyed("error.the_live_stack_colour_is_natural_vivid_or", &[])), Some(c) => c, None => None };
    livestack::set_display(&st.opts.night.live_stack, stretch, colour);
    Json(state_of(&st)).into_response()
}

pub async fn reset(State(st): State<AppState>) -> Response {
    match livestack::reset(&st.opts.night.live_stack) { Ok(()) => Json(state_of(&st)).into_response(), Err(e) => bad(e) }
}

pub async fn undo(State(st): State<AppState>) -> Response {
    match livestack::undo(&st.opts.night.live_stack) { Ok(()) => Json(state_of(&st)).into_response(), Err(e) => bad(e) }
}

pub async fn snapshot(State(st): State<AppState>) -> Response {
    let Some(dirs) = st.opts.night.runs.lock().unwrap_or_else(|e| e.into_inner()).clone() else { return bad(crate::msg::keyed("error.a_live_stack_needs_the_capture_drive", &[])) };
    let shared = st.clone();
    match tokio::task::spawn_blocking(move || livestack::snapshot(&shared.opts.night.live_stack, &dirs.data_dir)).await {
        Ok(Ok(rel)) => Json(json!({ "path": rel })).into_response(),
        Ok(Err(e)) => bad(e),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}
