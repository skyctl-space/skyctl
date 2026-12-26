//! `GET /api/power/outputs`, `PUT /api/power/outputs/{id}` and `PUT /api/power/outputs/{id}/config` (ADR 0095).

use super::{Refusal, Settings, Switch};
use crate::api::AppState;
use axum::extract::rejection::JsonRejection;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::json;

fn refused(r: Refusal) -> Response {
    let text = crate::msg::keyed(r.key, &r.params);
    (StatusCode::from_u16(r.status).unwrap_or(StatusCode::BAD_REQUEST), Json(crate::api::error_body(&text))).into_response()
}

fn bad_body(e: JsonRejection) -> Response {
    (StatusCode::BAD_REQUEST, Json(json!({ "error": e.body_text() }))).into_response()
}

/// A computer with no power outputs answers an empty list, not an error.
pub async fn get(State(st): State<AppState>) -> Response {
    let mut s = st.engine.status_now();
    crate::night::stamp(&mut s, &st.opts.night);
    Json(st.opts.power.view(&s).map_or_else(|| json!({ "ports": [], "boot_known": true }), |v| json!(v))).into_response()
}

pub async fn switch(State(st): State<AppState>, Path(id): Path<String>, body: Result<Json<Switch>, JsonRejection>) -> Response {
    match body {
        Err(e) => bad_body(e),
        Ok(Json(b)) => match st.opts.power.switch(id, b).await {
            Ok(v) => Json(v).into_response(),
            Err(r) => refused(r),
        },
    }
}

pub async fn configure(State(st): State<AppState>, Path(id): Path<String>, body: Result<Json<Settings>, JsonRejection>) -> Response {
    match body {
        Err(e) => bad_body(e),
        Ok(Json(b)) => match st.opts.power.configure(id, b).await {
            Ok(v) => Json(v).into_response(),
            Err(r) => refused(r),
        },
    }
}
