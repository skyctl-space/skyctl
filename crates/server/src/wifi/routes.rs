//! The routes of the Wi-Fi section (ADR 0081): `GET /api/wifi` and `POST /api/wifi/<what>`.
//!
//! The order of the guards, the same for every route, none of which asks the helper:
//! 1. the access layer: every `POST` is tagged `security` in `api-routes.json`, so only an Admin (or an open box, where everyone is one) gets here; the
//!    helper cannot tell who is calling, so this is the only place the role is enforced;
//! 2. no helper on this box: 503 with the reason;
//! 3. a recording runs: refused (409), except Keep, Go back, Turn off, Extend, and what changes nothing (the plan, the password's Show);
//! 4. the body is read as JSON (16 KiB at most) and checked with the helper's own rules (`Plan::validate`, ...): 400 naming the field, never the value;
//!    only the fields the verb knows are forwarded, so the helper's closed schema is never asked a question it would refuse.
//!
//! Then the helper is asked in a blocking task. A change is audited when it was done (`security.wifi_*`, who and what kind, never a name or a password).
//! A password never comes back except the hotspot's (`password` when the helper made it, `reveal` on an Admin's tap, both audited, `no-store`, and not
//! kept for an idempotent replay: `idempotency.rs`).

use super::read::{clean_answer, strip_keys};
use super::HelperFail;
use crate::access_http::{deny, no_store, Conn, Principal};
use crate::api::AppState;
use axum::body::Bytes;
use axum::extract::{Extension, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Map, Value};
use skyctl_wifi_helper::model::{validate_country, validate_id, validate_passphrase, validate_profile_name, Plan};

const MAX_BODY: usize = 16 * 1024;

/// `GET /api/network` on Windows and macOS: the adapters that are up, `phone_urls` (what to type on a phone or tablet) and `phone_blocked` when it will not get in.
async fn windows_network(backend: &str, blocked: Option<super::winnet::PhoneBlocked>) -> Response {
    let read = tokio::task::spawn_blocking(|| {
        #[cfg(windows)]
        let (adapters, profiles) = (crate::platform::network::adapters(), crate::platform::network::profiles());
        // macOS says nothing of a network's category
        #[cfg(target_os = "macos")]
        let (adapters, profiles) = (crate::platform::network::adapters(), Default::default());
        #[cfg(not(any(windows, target_os = "macos")))]
        let (adapters, profiles) = (Vec::new(), Default::default());
        let mut v = super::winnet::answer(&adapters, &profiles);
        v["phone_urls"] = json!(crate::boxinfo::phone_urls());
        v
    });
    match read.await {
        Ok(mut v) => {
            v["available"] = json!(true);
            v["backend"] = json!(backend);
            v["phone_blocked"] = json!(blocked);
            no_store(Json(v).into_response())
        }
        Err(_) => fail_response(&HelperFail::new("internal", "the network read stopped")),
    }
}

/// What one route is.
#[derive(Clone, Copy)]
pub struct Spec {
    /// The helper's verb.
    pub verb: &'static str,
    /// Allowed while a recording runs.
    pub in_recording: bool,
    /// The audit kind of a done change, or `None` (nothing changed).
    pub audit: Option<&'static str>,
}

pub const SCAN: Spec = Spec { verb: "scan", in_recording: false, audit: None };
pub const PLAN: Spec = Spec { verb: "plan", in_recording: true, audit: None };
pub const APPLY: Spec = Spec { verb: "apply", in_recording: false, audit: Some("security.wifi_applied") };
pub const CONFIRM: Spec = Spec { verb: "confirm", in_recording: true, audit: Some("security.wifi_kept") };
pub const REVERT: Spec = Spec { verb: "revert", in_recording: true, audit: Some("security.wifi_reverted") };
pub const HOTSPOT_ON: Spec = Spec { verb: "hotspot-on", in_recording: false, audit: Some("security.wifi_hotspot_on") };
pub const HOTSPOT_OFF: Spec = Spec { verb: "hotspot-off", in_recording: true, audit: Some("security.wifi_hotspot_off") };
pub const HOTSPOT_EXTEND: Spec = Spec { verb: "hotspot-extend", in_recording: true, audit: Some("security.wifi_hotspot_extended") };
pub const PASSWORD: Spec = Spec { verb: "password", in_recording: false, audit: Some("security.wifi_password_changed") };
pub const REVEAL: Spec = Spec { verb: "reveal", in_recording: true, audit: Some("security.wifi_password_revealed") };
pub const COUNTRY: Spec = Spec { verb: "country", in_recording: false, audit: Some("security.wifi_country_set") };
pub const UNBLOCK: Spec = Spec { verb: "unblock", in_recording: false, audit: Some("security.wifi_unblocked") };
pub const ADOPT: Spec = Spec { verb: "adopt", in_recording: false, audit: Some("security.wifi_adopted") };

/// Every audit kind this module writes (the catalogue of the audit log's documentation lists them).
#[allow(dead_code)]
pub const AUDIT_KINDS: &[&str] = &[
    "security.wifi_applied", "security.wifi_kept", "security.wifi_reverted", "security.wifi_hotspot_on", "security.wifi_hotspot_off",
    "security.wifi_hotspot_extended", "security.wifi_password_changed", "security.wifi_password_revealed", "security.wifi_country_set",
    "security.wifi_unblocked", "security.wifi_adopted",
];

/// A refusal before the helper: status, key and parameters.
struct Refuse(StatusCode, &'static str, Vec<(&'static str, String)>);

fn invalid(field: &str, detail: &str) -> Refuse {
    Refuse(StatusCode::BAD_REQUEST, "error.wifi.invalid", vec![("field", field.chars().take(60).collect()), ("detail", detail.chars().take(200).collect())])
}

fn respond(r: Refuse) -> Response {
    let params: Vec<(&str, String)> = r.2.iter().map(|(k, v)| (*k, v.clone())).collect();
    deny(r.0, r.1, &params)
}

/// The message of a helper failure: the status, the key, the parameters.
pub fn failure(f: &HelperFail) -> (StatusCode, &'static str, Vec<(&'static str, String)>) {
    let detail = || ("detail", f.detail.clone());
    match f.code.as_str() {
        "invalid" => (StatusCode::BAD_REQUEST, "error.wifi.invalid", vec![("field", f.field.clone().unwrap_or_default()), detail()]),
        "trial_pending" => (StatusCode::CONFLICT, "error.wifi.trial_pending", vec![]),
        "no_trial" => (StatusCode::CONFLICT, "error.wifi.no_trial", vec![]),
        "not_up" | "client_not_up" => (StatusCode::CONFLICT, "error.wifi.not_up", vec![detail()]),
        "no_hotspot" => (StatusCode::CONFLICT, "error.wifi.no_hotspot", vec![]),
        "no_duration" => (StatusCode::CONFLICT, "error.wifi.no_duration", vec![]),
        "hotspot_on" => (StatusCode::CONFLICT, "error.wifi.hotspot_on", vec![]),
        "country_unset" => (StatusCode::CONFLICT, "error.wifi.country_unset", vec![]),
        "would_lock_out" => (StatusCode::UNPROCESSABLE_ENTITY, "error.wifi.would_lock_out", vec![]),
        "dual_not_available" => (StatusCode::UNPROCESSABLE_ENTITY, "error.wifi.dual_not_available", vec![detail()]),
        "ap_channel_not_allowed" => (StatusCode::UNPROCESSABLE_ENTITY, "error.wifi.ap_channel_not_allowed", vec![detail()]),
        "no_ap_mode" => (StatusCode::UNPROCESSABLE_ENTITY, "error.wifi.no_ap_mode", vec![]),
        "tools_missing" => (StatusCode::UNPROCESSABLE_ENTITY, "error.wifi.tools_missing", vec![detail()]),
        "no_radio" => (StatusCode::UNPROCESSABLE_ENTITY, "error.wifi.no_radio", vec![]),
        "radio_blocked" => (StatusCode::CONFLICT, "error.wifi.radio_blocked", vec![]),
        "not_editable" => (StatusCode::UNPROCESSABLE_ENTITY, "error.wifi.not_editable", vec![detail()]),
        "helper_unavailable" => (StatusCode::SERVICE_UNAVAILABLE, "error.wifi.no_helper", vec![]),
        "no_request_dir" => (StatusCode::SERVICE_UNAVAILABLE, "error.wifi.no_run_dir", vec![]),
        "timed_out" => (StatusCode::GATEWAY_TIMEOUT, "error.wifi.timed_out", vec![]),
        "no_answer" => (StatusCode::BAD_GATEWAY, "error.wifi.no_answer", vec![detail()]),
        _ => (StatusCode::BAD_GATEWAY, "error.wifi.helper_failed", vec![("code", f.code.clone()), detail()]),
    }
}

fn fail_response(f: &HelperFail) -> Response {
    let (status, key, params) = failure(f);
    let params: Vec<(&str, String)> = params.iter().map(|(k, v)| (*k, v.clone())).collect();
    deny(status, key, &params)
}

/// The fields of the body this verb knows, checked, and nothing else. `Ok(forward, mode)`: `mode` is what the audit says of an apply.
fn read_body(spec: &Spec, body: &Bytes) -> Result<(Map<String, Value>, Option<String>), Refuse> {
    if body.len() > MAX_BODY {
        return Err(Refuse(StatusCode::PAYLOAD_TOO_LARGE, "error.access.body_too_big", vec![]));
    }
    let v: Value = if body.iter().all(|b| b.is_ascii_whitespace()) { json!({}) } else { serde_json::from_slice(body).map_err(|_| invalid("body", "the body is not JSON"))? };
    let Value::Object(o) = v else { return Err(invalid("body", "the body is an object")) };
    let mut out = Map::new();
    let mut mode = None;
    let minutes = |o: &Map<String, Value>, out: &mut Map<String, Value>| -> Result<(), Refuse> {
        if let Some(m) = o.get("minutes").filter(|m| !m.is_null()) {
            let n = m.as_u64().filter(|n| (1..=24 * 60).contains(n)).ok_or_else(|| invalid("minutes", "a duration is 1 minute to 24 hours"))?;
            out.insert("minutes".into(), json!(n));
        }
        Ok(())
    };
    match spec.verb {
        "plan" | "apply" => {
            let plan = o.get("plan").ok_or_else(|| invalid("plan", "a plan is needed"))?;
            let p: Plan = serde_json::from_value(plan.clone()).map_err(|e| invalid("plan", &schema_hint(&e)))?;
            p.validate().map_err(|e| invalid(e.field.as_deref().unwrap_or("plan"), &e.detail))?;
            mode = plan.get("mode").and_then(|m| m.as_str()).map(str::to_string);
            out.insert("plan".into(), plan.clone());
        }
        "confirm" => {
            if let Some(id) = o.get("trial_id").filter(|v| !v.is_null()) {
                let id = id.as_str().ok_or_else(|| invalid("trial_id", "an id is text"))?;
                validate_id("trial_id", id).map_err(|e| invalid("trial_id", &e.detail))?;
                out.insert("trial_id".into(), json!(id));
            }
            // Keep anyway, after the helper said `not_up`: the person has looked and decides the planned connection need not be up yet
            if let Some(f) = o.get("force").filter(|v| !v.is_null()) {
                let f = f.as_bool().ok_or_else(|| invalid("force", "force is true or false"))?;
                out.insert("force".into(), json!(f));
            }
        }
        "hotspot-on" | "hotspot-extend" => minutes(&o, &mut out)?,
        "password" => {
            if let Some(p) = o.get("password").filter(|v| !v.is_null()) {
                let p = p.as_str().ok_or_else(|| invalid("password", "a password is text"))?;
                validate_passphrase("password", p).map_err(|e| invalid("password", &e.detail))?;
                out.insert("password".into(), json!(p));
            }
        }
        "country" => {
            let c = o.get("country").and_then(|c| c.as_str()).ok_or_else(|| invalid("country", "which country"))?;
            validate_country("country", c).map_err(|e| invalid("country", &e.detail))?;
            out.insert("country".into(), json!(c));
        }
        "adopt" => {
            let p = o.get("profile").and_then(|c| c.as_str()).ok_or_else(|| invalid("profile", "which profile"))?;
            validate_profile_name("profile", p).map_err(|e| invalid("profile", &e.detail))?;
            out.insert("profile".into(), json!(p));
        }
        _ => {}
    }
    Ok((out, mode))
}

/// serde's message names a missing or an unknown field (a key, never a value); every other message may quote what was typed, so it is not repeated.
fn schema_hint(e: &serde_json::Error) -> String {
    let m = e.to_string();
    if m.starts_with("missing field") || m.starts_with("unknown field") {
        m.split(" at line").next().unwrap_or("").chars().take(160).collect()
    } else {
        "a value is missing, of the wrong type or not one of the allowed words".into()
    }
}

/// The helper's request id: the verb and a hash of the caller's idempotency key (or the id the server made) and the body, so the same retried request is one
/// change and a different request never gets another's answer.
fn request_id(spec: &Spec, key: &str, forward: &Map<String, Value>) -> String {
    let h = skyctl_access::sha_hex_bytes(format!("{key}\0{}", Value::Object(forward.clone())).as_bytes());
    format!("{}-{}", spec.verb, &h[..24])
}

fn recording(st: &AppState) -> bool {
    st.engine.status.borrow().capture.state != "idle"
}

/// The one body of every `POST`.
async fn run(st: AppState, conn: Conn, who: Principal, spec: Spec, body: Bytes) -> Response {
    if let Some(why) = st.opts.wifi.unavailable() {
        return deny(StatusCode::SERVICE_UNAVAILABLE, why.key(), &[]);
    }
    if !spec.in_recording && recording(&st) {
        return deny(StatusCode::CONFLICT, "error.wifi.refused_while_recording", &[]);
    }
    let (mut forward, mode) = match read_body(&spec, &body) {
        Ok(x) => x,
        Err(r) => return respond(r),
    };
    drop(body);
    let supplied_password = forward.contains_key("password");
    if matches!(spec.verb, "apply" | "hotspot-on" | "hotspot-off" | "hotspot-extend" | "password" | "adopt" | "country" | "unblock") {
        let key = crate::idempotency::REQUEST_ID.try_with(|s| s.clone()).unwrap_or_default();
        let id = request_id(&spec, &key, &forward);
        forward.insert("id".into(), json!(id));
    }
    let wifi = st.opts.wifi.clone();
    let result = tokio::task::spawn_blocking(move || wifi.call(spec.verb, Value::Object(forward))).await;
    let answer = match result {
        Ok(Ok(v)) => v,
        Ok(Err(f)) => return fail_response(&f),
        Err(_) => return fail_response(&HelperFail::new("internal", "the Wi-Fi call stopped")),
    };
    let mut answer = clean_answer(spec.verb, answer);
    // a password goes back only where the design says: the hotspot's, when the helper made it, and on an Admin's Show
    let generated = spec.verb == "password" && !supplied_password;
    if spec.verb != "reveal" {
        strip_keys(&mut answer, if generated { &["qr"] } else { &["password", "qr"] });
    }
    if let Some(kind) = spec.audit {
        let detail = match spec.verb {
            "apply" => json!({ "mode": mode, "changed": answer["changed"] }),
            "password" => json!({ "generated": generated }),
            "country" => json!({ "country": answer["country"] }),
            "hotspot-on" | "hotspot-extend" => json!({ "minutes": answer["seconds_left"] }),
            _ => json!({}),
        };
        st.access.record(kind, who.actor().as_ref(), Some(&conn.address), detail);
    }
    no_store(Json(answer).into_response())
}

macro_rules! post {
    ($name:ident, $spec:expr) => {
        pub async fn $name(State(st): State<AppState>, Extension(conn): Extension<Conn>, Extension(who): Extension<Principal>, body: Bytes) -> Response {
            run(st, conn, who, $spec, body).await
        }
    };
}

post!(scan, SCAN);
post!(plan, PLAN);
post!(apply, APPLY);
post!(confirm, CONFIRM);
post!(revert, REVERT);
post!(hotspot_on, HOTSPOT_ON);
post!(hotspot_off, HOTSPOT_OFF);
post!(hotspot_extend, HOTSPOT_EXTEND);
post!(password, PASSWORD);
post!(reveal, REVEAL);
post!(country, COUNTRY);
post!(unblock, UNBLOCK);
post!(adopt, ADOPT);

/// `GET /api/wifi`: `{available, reason?, backend, ...the helper's status}` (Admin only: it names the saved networks). A box without the helper answers
/// 200 `{available: false, reason: {key, text}}`: that is an answer, not a failure.
pub async fn get(State(st): State<AppState>) -> Response {
    let wifi = st.opts.wifi.clone();
    if let Some(why) = wifi.unavailable() {
        return no_store(Json(json!({ "available": false, "backend": wifi.backend_name(), "reason": { "key": why.key(), "text": crate::msg::render(why.key(), &[]) } })).into_response());
    }
    let w2 = wifi.clone();
    let r = tokio::task::spawn_blocking(move || w2.read_cached(|| w2.call("status", json!({})))).await;
    match r {
        Ok(Ok(v)) => {
            let mut v = clean_answer("status", v);
            strip_keys(&mut v, &["password", "qr"]);
            if let Value::Object(o) = &mut v {
                o.remove("ok");
                o.insert("available".into(), json!(true));
                o.insert("backend".into(), json!(wifi.backend_name()));
                o.insert("recording".into(), json!(recording(&st)));
            }
            no_store(Json(v).into_response())
        }
        Ok(Err(f)) => fail_response(&f),
        Err(_) => fail_response(&HelperFail::new("internal", "the Wi-Fi call stopped")),
    }
}

/// `GET /api/network`: the other network interfaces of the box with their addresses, routes and DNS servers, and the radios' state (Admin only, like
/// `GET /api/wifi`; no MAC address, no key). A box that cannot say answers 200 `{available: false, reason: {key, text}}`.
pub async fn network(State(st): State<AppState>) -> Response {
    let wifi = st.opts.wifi.clone();
    let reason = |key: &str| no_store(Json(json!({ "available": false, "backend": wifi.backend_name(), "reason": { "key": key, "text": crate::msg::render(key, &[]) } })).into_response());
    // Windows manages the network itself (the changes are refused), and what it is now can still be read
    if st.opts.desktop().is_some() && wifi.backend_name() != "sim" {
        return windows_network(wifi.backend_name(), st.opts.reach.get()).await;
    }
    if wifi.backend_name() != "sim" {
        if let Some(why) = wifi.unavailable() {
            return reason(why.key());
        }
    }
    let w2 = wifi.clone();
    match tokio::task::spawn_blocking(move || w2.network()).await {
        Ok(Some(mut v)) => {
            strip_keys(&mut v, &["mac", "password", "psk"]);
            if let Value::Object(o) = &mut v {
                o.insert("available".into(), json!(true));
                o.insert("backend".into(), json!(wifi.backend_name()));
            }
            no_store(Json(v).into_response())
        }
        Ok(None) => reason("error.network.not_here"),
        Err(_) => fail_response(&HelperFail::new("internal", "the network read stopped")),
    }
}
