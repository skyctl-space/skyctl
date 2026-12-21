//! `GET /api/secure-address`, `PUT /api/secure-address`, `POST /api/secure-address/issue`, `POST /api/secure-address/forget` (ADR 0085).
//!
//! Every change is Admin only (tag `security`, checked by the access layer) and audited: `security.secure_address_enabled`, `_disabled`,
//! `_production_set`, `_issue_requested`, `_forgotten`: who and what kind, never a name, an address, a key or a challenge value. No answer carries a key
//! or a token, and every answer is `no-store`.

use super::{Refuse, SecureName};
use crate::access_http::{deny, no_store, Conn, Principal};
use crate::api::AppState;
use axum::body::Bytes;
use axum::extract::{Extension, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::json;

/// Every audit kind this module writes (the audit log's documentation lists them).
#[allow(dead_code)]
pub const AUDIT_KINDS: &[&str] = &[
    "security.secure_address_enabled", "security.secure_address_disabled", "security.secure_address_production_set", "security.secure_address_issue_requested",
    "security.secure_address_forgotten",
];

const MAX_BODY: usize = 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PutBody {
    enabled: Option<bool>,
    /// Let's Encrypt production (certificates the browsers trust). Off until the person chooses it.
    production: Option<bool>,
}

fn refused(r: Refuse) -> Response {
    deny(StatusCode::from_u16(r.0).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR), r.1, &[])
}

pub async fn get(State(st): State<AppState>) -> Response {
    no_store(Json(st.opts.secure.view()).into_response())
}

pub async fn put(State(st): State<AppState>, Extension(conn): Extension<Conn>, Extension(who): Extension<Principal>, body: Bytes) -> Response {
    if body.len() > MAX_BODY {
        return deny(StatusCode::PAYLOAD_TOO_LARGE, "error.access.body_too_big", &[]);
    }
    let b: PutBody = if body.iter().all(|c| c.is_ascii_whitespace()) {
        PutBody { enabled: None, production: None }
    } else {
        match serde_json::from_slice(&body) {
            Ok(b) => b,
            Err(_) => return deny(StatusCode::BAD_REQUEST, "error.secure_address.invalid", &[]),
        }
    };
    let n: &SecureName = &st.opts.secure;
    let before = n.view();
    let after = match n.set(b.enabled, b.production) {
        Ok(s) => s,
        Err(r) => return refused(r),
    };
    if b.enabled.is_some_and(|e| e != before["enabled"].as_bool().unwrap_or(false)) {
        st.access.record(if after.enabled { "security.secure_address_enabled" } else { "security.secure_address_disabled" }, who.actor().as_ref(), Some(&conn.address), json!({}));
    }
    if b.production.is_some_and(|p| p != before["production"].as_bool().unwrap_or(false)) {
        st.access.record("security.secure_address_production_set", who.actor().as_ref(), Some(&conn.address), json!({ "production": after.production }));
    }
    no_store(Json(n.view()).into_response())
}

pub async fn issue(State(st): State<AppState>, Extension(conn): Extension<Conn>, Extension(who): Extension<Principal>) -> Response {
    if let Err(r) = st.opts.secure.issue_now() {
        return refused(r);
    }
    st.access.record("security.secure_address_issue_requested", who.actor().as_ref(), Some(&conn.address), json!({}));
    no_store((StatusCode::ACCEPTED, Json(st.opts.secure.view())).into_response())
}

pub async fn forget(State(st): State<AppState>, Extension(conn): Extension<Conn>, Extension(who): Extension<Principal>) -> Response {
    match st.opts.secure.forget().await {
        Ok(told) => {
            st.access.record("security.secure_address_forgotten", who.actor().as_ref(), Some(&conn.address), json!({ "relay_told": told }));
            let mut v = st.opts.secure.view();
            v["relay_told"] = json!(told);
            no_store(Json(v).into_response())
        }
        Err(r) => refused(r),
    }
}
