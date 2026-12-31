//! Several independent boxes seen from one page (ADR 0093). It is always there (no flag, ADR 0093 addendum of 2026-12-31); the
//! interface labels it Beta.
//!
//! The page is served by one box (the home box) and talks directly to the others with a key per box that stays on the device. No box aggregates,
//! none holds another's password. So a box has two parts to play, and both are here:
//!
//! * **home**: it keeps the list of the other boxes' origins (never a key), so that its page's Content-Security-Policy names each one;
//! * **peer**: a 6-digit code typed on another box's page gives a key bound to that page's origin ([`crate::access_http`]), and `GET /api/glance`
//!   answers the little that the all-scopes screen shows.

use crate::access_http::{deny, no_store, Conn, PKind, Principal};
use crate::api::{error_body, AppState};
use axum::extract::rejection::JsonRejection;
use axum::extract::{Extension, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use skyctl_access::store::FleetPeer;
use serde_json::{json, Value};
use std::net::{IpAddr, Ipv4Addr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// How many other boxes one home box may list.
pub const MAX_PEERS: usize = 8;

// ------------------------------------------------------------------ origins

/// Names that only exist on a local network, or that only the owner of a box or a tailnet can make point at one.
const LOCAL_SUFFIXES: [&str; 6] = [".local", ".lan", ".home.arpa", ".internal", ".ts.net", ".skyctl.link"];

/// A page origin that could be another box, in the form a browser sends it (lower case, no default port), or None. `http` or `https`; a host that
/// is a private, loopback, link-local or tailnet IPv4 address, a single-label name or a name under [`LOCAL_SUFFIXES`]; never a path, a user, a
/// space, a wildcard, a `;` or a quote (the value goes into a Content-Security-Policy) and never an IPv6 literal (the policy cannot name one).
pub fn peer_origin(raw: &str) -> Option<String> {
    let o = raw.trim().trim_end_matches('/').to_ascii_lowercase();
    let (scheme, rest) = match o.split_once("://")? {
        ("http", r) => ("http", r),
        ("https", r) => ("https", r),
        _ => return None,
    };
    let (host, port) = match rest.rsplit_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (rest, None),
    };
    let port = match port {
        None => None,
        Some(p) if !p.is_empty() && p.len() <= 5 && p.bytes().all(|b| b.is_ascii_digit()) => Some(p.parse::<u16>().ok().filter(|p| *p > 0)?),
        Some(_) => return None,
    };
    if host.is_empty() || host.len() > 253 || !host.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'.') {
        return None;
    }
    if !local_host(host) {
        return None;
    }
    // the relay's names serve https only (ADR 0085): plain http there is not a box
    if scheme == "http" && host.ends_with(".skyctl.link") {
        return None;
    }
    let default = if scheme == "https" { 443 } else { 80 };
    Some(match port.filter(|p| *p != default) {
        Some(p) => format!("{scheme}://{host}:{p}"),
        None => format!("{scheme}://{host}"),
    })
}

fn local_host(host: &str) -> bool {
    if let Ok(IpAddr::V4(ip)) = host.parse::<IpAddr>() {
        return local_v4(ip);
    }
    if host.split('.').any(|l| l.is_empty() || l.starts_with('-') || l.ends_with('-')) {
        return false;
    }
    // `2130706433`, `0x7f.1`, `10.1`: a browser reads these as addresses, so a last label must be a name
    let last = host.rsplit('.').next().unwrap_or("");
    if !last.bytes().next().is_some_and(|b| b.is_ascii_lowercase()) || last.starts_with("0x") {
        return false;
    }
    // a single label is a name on the local network, but two letters are a country's top-level domain, and some of those serve a page at the bare name
    (!host.contains('.') && host.len() > 2) || LOCAL_SUFFIXES.iter().any(|s| host.ends_with(s))
}

fn local_v4(ip: Ipv4Addr) -> bool {
    let [a, b, ..] = ip.octets();
    // 100.64.0.0/10 is what Tailscale gives its devices
    ip.is_private() || ip.is_loopback() || ip.is_link_local() || (a == 100 && (64..128).contains(&b))
}

/// May a page at `origin` (already a [`peer_origin`]) ask THIS box to pair it? A `*.ts.net` page only from this box's own tailnet: anybody can
/// publish a page on another tailnet's name to the whole internet (Tailscale Funnel).
pub fn may_pair_from(origin: &str, own_names: &[String]) -> bool {
    let host = origin.split_once("://").map_or("", |(_, r)| r.rsplit_once(':').map_or(r, |(h, _)| h));
    if !host.ends_with(".ts.net") {
        return true;
    }
    let tailnet = |name: &str| name.split_once('.').map(|(_, t)| t.to_ascii_lowercase());
    let theirs = tailnet(host);
    own_names.iter().filter(|n| n.ends_with(".ts.net")).any(|n| tailnet(n) == theirs)
}

// ------------------------------------------------------------------ the home box's list

#[derive(Deserialize)]
pub struct PeerBody {
    origin: String,
    /// What the box at `origin` said it is, once a page paired with it. Kept so that another browser can show it.
    #[serde(default)]
    box_id: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    scope_id: Option<String>,
}

/// `GET /api/fleet/peers`: `{peers: [{origin, box_id, name, scope_id}]}`.
pub async fn peers_get(State(st): State<AppState>) -> Response {
    no_store(Json(json!({ "peers": st.access.store.fleet_peers() })).into_response())
}

/// `POST /api/fleet/peers {origin, box_id?, name?, scope_id?}`: an admin names another box. The page's policy names it from the next load.
pub async fn peers_post(State(st): State<AppState>, headers: axum::http::HeaderMap, Extension(conn): Extension<Conn>, Extension(who): Extension<Principal>, body: Result<Json<PeerBody>, JsonRejection>) -> Response {
    // the page that asks is of this box (an admin's request); the address it says it has is where its keys are kept
    let page = headers.get(axum::http::header::ORIGIN).and_then(|v| v.to_str().ok()).and_then(|o| peer_origin(o).filter(|p| p.eq_ignore_ascii_case(o.trim().trim_end_matches('/'))));
    change_peers(st, conn, who, body, true, page)
}

/// `DELETE /api/fleet/peers {origin}`.
pub async fn peers_delete(State(st): State<AppState>, Extension(conn): Extension<Conn>, Extension(who): Extension<Principal>, body: Result<Json<PeerBody>, JsonRejection>) -> Response {
    change_peers(st, conn, who, body, false, None)
}

/// One change at a time, so two requests cannot lose each other's entry.
static PEERS: Mutex<()> = Mutex::new(());

/// A box or scope id as another box said it.
fn id_ok(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn change_peers(st: AppState, conn: Conn, who: Principal, body: Result<Json<PeerBody>, JsonRejection>, add: bool, page: Option<String>) -> Response {
    let Json(b) = match body {
        Ok(j) => j,
        Err(e) => return crate::access_http::bad_body(e),
    };
    let acc = st.access;
    let Some(origin) = peer_origin(&b.origin) else {
        return deny(StatusCode::BAD_REQUEST, "error.fleet.origin_invalid", &[("origin", b.origin.chars().filter(|c| !c.is_control()).take(80).collect())]);
    };
    let _one = PEERS.lock().unwrap_or_else(|e| e.into_inner());
    let before = acc.store.fleet_peers();
    let mut list = before.clone();
    let had = list.iter().any(|p| p.origin == origin);
    if add {
        let mut entry = list.iter().find(|p| p.origin == origin).cloned().unwrap_or_else(|| FleetPeer { origin: origin.clone(), ..Default::default() });
        // the other box's words about itself are somebody else's text
        if let Some(id) = b.box_id.filter(|i| id_ok(i)) {
            // the same box at a new address takes the place of the old one
            list.retain(|p| p.origin == origin || p.box_id != id);
            entry.box_id = id;
        }
        if let Some(id) = b.scope_id.filter(|i| id_ok(i)) {
            entry.scope_id = id;
        }
        if let Some(n) = b.name {
            entry.name = skyctl_core::clean_text(&n, skyctl_core::TextLimit { chars: 40, bytes: 160 });
        }
        if let Some(from) = page {
            entry.added_from = from;
        }
        match list.iter().position(|p| p.origin == origin) {
            Some(i) => list[i] = entry,
            None if list.len() >= MAX_PEERS => return deny(StatusCode::BAD_REQUEST, "error.fleet.too_many", &[("max", MAX_PEERS.to_string())]),
            None => list.push(entry),
        }
    } else {
        list.retain(|p| p.origin != origin);
    }
    if list != before {
        if let Err(e) = acc.store.set_fleet_peers(list.clone()) {
            return deny(StatusCode::INTERNAL_SERVER_ERROR, "error.access.save_failed", &[("e", e.to_string())]);
        }
    }
    if add != had {
        acc.record(if add { "security.fleet_peer_added" } else { "security.fleet_peer_removed" }, who.actor().as_ref(), Some(&conn.address), json!({ "origin": origin }));
    }
    no_store(Json(json!({ "peers": list })).into_response())
}

/// `DELETE /api/fleet/key`: a fleet key ends itself (the home page forgets this box). Only a key that was made for another box's page; it can end
/// no other credential.
pub async fn key_delete(State(st): State<AppState>, Extension(conn): Extension<Conn>, Extension(who): Extension<Principal>) -> Response {
    let acc = st.access;
    let id = who.id.clone().filter(|id| who.kind == PKind::Token && acc.store.token_binding(id).is_some());
    let Some(id) = id else { return deny(StatusCode::BAD_REQUEST, "error.fleet.not_a_fleet_key", &[]) };
    match acc.store.revoke_token(&id) {
        Ok(_) => {
            acc.record("security.token_revoked", who.actor().as_ref(), Some(&conn.address), json!({ "token_id": id }));
            StatusCode::NO_CONTENT.into_response()
        }
        Err(e) => deny(StatusCode::INTERNAL_SERVER_ERROR, "error.access.save_failed", &[("e", e.to_string())]),
    }
}

// ------------------------------------------------------------------ the glance

/// When the last picture came, seen from outside the engine: the unix time at which the open camera's frame count last changed.
#[derive(Clone, Default)]
pub struct LastFrame(Arc<Mutex<Option<i64>>>);

impl LastFrame {
    /// Follows the status. Started only with the fleet on, and only inside a runtime.
    pub fn follow(engine: &crate::engine::Handle) -> LastFrame {
        let me = LastFrame::default();
        let Ok(rt) = tokio::runtime::Handle::try_current() else { return me };
        let (seen, mut rx) = (me.clone(), engine.status.clone());
        rt.spawn(async move {
            let mut frames = None;
            loop {
                let now = rx.borrow_and_update().camera.as_ref().map(|c| c.frames);
                if now != frames && now.is_some_and(|n| n > 0) {
                    *seen.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(chrono::Utc::now().timestamp());
                }
                frames = now;
                if rx.changed().await.is_err() {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
        });
        me
    }

    pub fn unix(&self) -> Option<i64> {
        *self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The states of a run that is over.
const OVER: [&str; 4] = ["done", "ended", "stopped", "failed"];

/// One thing that needs saying, in the shape of a notice: the page translates by `key` and shows `text` without one.
fn alert(level: &str, key: &str, params: &[(&str, String)]) -> Value {
    let text = crate::msg::keyed(key, params);
    let mut v = error_body(&text);
    v["text"] = v.as_object_mut().and_then(|o| o.remove("error")).unwrap_or(Value::Null);
    v["level"] = json!(level);
    // the alerts the box makes from its state are as of now
    v["at_unix"] = json!(chrono::Utc::now().timestamp());
    v
}

/// The little the all-scopes screen shows of a box, from its status. No site, no serial number, no file path, no address.
pub fn glance(s: &crate::status::Status) -> Value {
    let mut alerts: Vec<Value> = Vec::new();
    if s.engine_stalled_s.is_some() {
        alerts.push(alert("error", "fleet.alert.engine", &[]));
    }
    if s.flip_help.is_some() {
        alerts.push(alert("error", "fleet.alert.flip", &[]));
    }
    if s.camera_gave_up.is_some() {
        alerts.push(alert("error", "fleet.alert.camera", &[]));
    }
    if s.capture.stopped_early.is_some() {
        alerts.push(alert("error", "fleet.alert.stopped_early", &[]));
    }
    if s.plan_run.as_ref().is_some_and(|r| r.unsafe_.is_some() || r.state == "failed" || r.state == "holding") {
        alerts.push(alert("error", "fleet.alert.run", &[]));
    }
    for n in s.notices.iter().rev().filter(|n| n.level != "info").take(3) {
        let at = chrono::DateTime::parse_from_rfc3339(&n.at).map_or_else(|_| chrono::Utc::now().timestamp(), |d| d.timestamp());
        alerts.push(json!({ "level": n.level, "text": n.text, "key": n.key, "params": n.params, "at_unix": at }));
    }
    let need = alerts.iter().any(|a| a["level"] == "error");
    let run = s.plan_run.as_ref().filter(|r| !OVER.contains(&r.state));
    let state = if need {
        "need"
    } else if let Some(r) = run {
        match r.state {
            "paused" => "paused",
            "waiting" => "waiting",
            _ => "running",
        }
    } else if s.capture.state != "idle" {
        "recording"
    } else {
        "idle"
    };
    json!({
        "state": state,
        "alerts": alerts,
        "run": s.plan_run.as_ref().map(|r| json!({
            "plan": r.plan_name, "state": r.state, "target": r.target_name, "target_index": r.target_index, "targets_total": r.targets_total,
            "waiting_for": r.waiting_for, "waiting_until_unix": r.waiting_until_unix, "started_unix": r.started_unix, "ended_unix": r.ended_unix,
        })),
        "guide": s.guide.as_ref().map(|g| json!({ "state": g.state, "rms_arcsec": g.rms_arcsec, "rms_px": g.rms_px })),
        "mount": s.mount.is_some(),
        // a mount that is parked (not unparked, not on the way): a solar computer left parked is one line on All scopes
        "parked": s.mount.as_ref().is_some_and(|m| m.park == Some(skyctl_core::ParkState::Parked)),
        "rig": s.rig.as_ref().map(|r| json!({ "setup": r.setup, "camera": r.camera, "mount": r.mount })),
        "focal_mm": s.optics.effective_focal_mm,
    })
}

/// The heads of this box (ADR 0093): today one, the main camera, also while none is open.
pub fn heads(s: &crate::status::Status, box_id: &str, last_frame_unix: Option<i64>) -> Value {
    json!([{
        "id": format!("{box_id}/main"),
        "role": "main",
        "camera": s.camera.as_ref().map(|c| c.name.clone()),
        "filter": s.filter_wheel.as_ref().and_then(|w| w.filter.clone()),
        "temperature_c": s.camera.as_ref().and_then(|c| c.temperature_c),
        "capture": { "state": s.capture.state, "done": s.capture.done, "total": s.capture.total, "paused": s.capture.paused },
        "last_frame_unix": last_frame_unix,
    }])
}

#[derive(Deserialize)]
pub struct ProofQuery {
    /// Names the key without giving it away ([`skyctl_access::fleet_kid`]).
    kid: String,
    /// The page's fresh random challenge.
    n: String,
}

/// `GET /api/fleet/proof?kid=&n=` (ADR 0093, addendum of 2026-12-31): the box proves it holds a page's key before the page sends it. Answers
/// `{proof}`, the HMAC-SHA-256 of the challenge keyed with the key's stored hash (the page has the key, so it knows the hash). The box keeps no
/// state: a replayed answer proves nothing about a challenge the page has not sent. Open to any page like `hello`; an unknown key, a bad shape
/// and a key that ended are all the same 404, so the route is not an oracle for which keys exist.
pub async fn proof_get(State(st): State<AppState>, query: Result<axum::extract::Query<ProofQuery>, axum::extract::rejection::QueryRejection>) -> Response {
    use axum::http::{header, HeaderValue};
    let found = query.ok().and_then(|q| {
        let q = q.0;
        let hex = q.kid.len() == 16 && q.kid.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        let challenge = (16..=64).contains(&q.n.len()) && q.n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
        if !hex || !challenge {
            return None;
        }
        let (hash, origin) = st.access.store.fleet_proof_key(&q.kid, skyctl_access::unix_now())?;
        Some(skyctl_access::fleet_proof(&hash, st.engine.journal.box_id(), &origin, &q.n))
    });
    let mut r = match found {
        Some(proof) => no_store(Json(json!({ "proof": proof })).into_response()),
        None => no_store(deny(StatusCode::NOT_FOUND, "error.fleet.no_proof", &[])),
    };
    // like `hello`, so that any page may ask; the answer proves nothing to a page that has no key
    r.headers_mut().insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
    r
}

/// `GET /api/glance`.
pub async fn glance_get(State(st): State<AppState>, Extension(last): Extension<LastFrame>) -> Response {
    let mut s = st.engine.status_now();
    st.engine.mark_stall(&mut s);
    crate::rig::stamp(&mut s, st.storage.config_file());
    // the run and its progress are put into the status on this side: without them a running box looks idle
    crate::night::stamp(&mut s, &st.opts.night);
    let mut body = glance(&s);
    let b = crate::boxinfo::load(st.storage.config_file());
    let id = st.engine.journal.box_id();
    body["box_id"] = json!(id);
    body["name"] = json!(crate::boxinfo::effective_name(&b, id));
    body["version"] = json!(crate::status::build_version());
    // what the computer is for (the same word `hello` says): a solar computer has no night to draw
    body["mode"] = json!(crate::boxinfo::effective_mode(&b.mode, crate::boxinfo::deepsky_offered()).0);
    body["scope"] = crate::boxinfo::scope(st.storage.config_file(), id);
    body["events"] = json!({ "epoch": st.engine.journal.epoch(), "seq": st.engine.journal.head() });
    body["server_time_unix_ms"] = json!(chrono::Utc::now().timestamp_millis());
    body["heads"] = heads(&s, id, last.unix());
    let drive = st.storage.snapshot(Duration::from_millis(300), |s| serde_json::to_value(s.info()).unwrap_or(Value::Null)).await;
    body["drive"] = drive.map_or(Value::Null, |d| json!({ "free": d["free"], "total": d["total"], "available": d["available"] }));
    no_store(Json(body).into_response())
}

// ------------------------------------------------------------------ nearby boxes

/// A box avahi heard.
#[derive(Debug, PartialEq, serde::Serialize)]
pub struct Nearby {
    pub box_id: String,
    pub name: String,
    pub version: String,
    pub mode: String,
    pub origin: String,
}

fn txt_value<'a>(txt: &'a str, key: &str) -> Option<&'a str> {
    // `"id=b_x" "name=Garden Pi" ...`
    txt.split("\" \"").map(|e| e.trim_matches('"')).find_map(|e| e.strip_prefix(key).and_then(|r| r.strip_prefix('=')))
}

/// The resolved lines of `avahi-browse -rtpk _skyctl._tcp`: `=;iface;proto;name;type;domain;host;address;port;txt`. What a neighbour announces is
/// somebody else's text: it is cleaned, its host must pass [`peer_origin`], and `own_id` (this box) is left out.
pub fn parse_nearby(out: &str, own_id: &str) -> Vec<Nearby> {
    let mut found: Vec<Nearby> = Vec::new();
    for line in out.lines() {
        let f: Vec<&str> = line.splitn(10, ';').collect();
        if f.len() != 10 || f[0] != "=" {
            continue;
        }
        let (host, port, txt) = (f[6], f[8], f[9]);
        push_nearby(&mut found, own_id, host, port, |k| txt_value(txt, k).map(str::to_string));
    }
    found
}

/// One announced computer, from what it said of itself (`get` reads its TXT record): somebody else's text, so it is cleaned, its host must pass
/// [`peer_origin`], `own_id` is left out, a box heard twice is kept once, and the list stops at 32. Shared by the `avahi-browse` path and the
/// built-in listener ([`crate::mdnsbrowse`]).
pub fn push_nearby(found: &mut Vec<Nearby>, own_id: &str, host: &str, port: &str, get: impl Fn(&str) -> Option<String>) {
    use skyctl_core::{clean_text, TextLimit};
    let limit = TextLimit { chars: 40, bytes: 160 };
    let Some(origin) = peer_origin(&format!("http://{host}:{port}")) else { return };
    let Some(id) = get("id").filter(|i| i.len() <= 64 && i.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')) else { return };
    if id == own_id || found.iter().any(|n| n.box_id == id) || found.len() >= 32 {
        return;
    }
    let text = |k: &str| clean_text(&get(k).unwrap_or_default(), limit);
    found.push(Nearby { box_id: id, name: text("name"), version: text("ver"), mode: text("mode"), origin });
}

/// The computers the built-in listener heard (`avahi-browse` is not there).
pub fn nearby_from_mdns(heard: &std::collections::HashMap<String, crate::mdnsbrowse::Heard>, own_id: &str) -> Vec<Nearby> {
    let mut found: Vec<Nearby> = Vec::new();
    let mut names: Vec<&String> = heard.keys().collect();
    names.sort();
    for inst in names {
        let h = &heard[inst];
        let (Some(host), Some(port)) = (h.host.as_deref(), h.port) else { continue };
        push_nearby(&mut found, own_id, host.trim_end_matches('.'), &port.to_string(), |k| h.txt.iter().find_map(|e| e.strip_prefix(k).and_then(|r| r.strip_prefix('=')).map(str::to_string)));
    }
    found
}

/// How long one browse is answered again: each browse is a process of up to 8 s.
const NEARBY_FOR: Duration = Duration::from_secs(10);

/// `GET /api/boxes/nearby`: `{available, source, boxes}`. `avahi-browse` is asked first; where it is not there the server's own listener browses (`source` is `avahi` or `mdns`). `available` is false only when neither could.
pub async fn nearby_get(State(st): State<AppState>) -> Response {
    static LAST: tokio::sync::Mutex<Option<(std::time::Instant, Value)>> = tokio::sync::Mutex::const_new(None);
    // held over the browse: whoever asks meanwhile waits for this one's answer
    let mut last = LAST.lock().await;
    if let Some((_, body)) = last.as_ref().filter(|(at, _)| at.elapsed() < NEARBY_FOR) {
        return no_store(Json(body.clone()).into_response());
    }
    let mut cmd = tokio::process::Command::new("avahi-browse");
    cmd.args(["--resolve", "--terminate", "--parsable", "--no-db-lookup", "_skyctl._tcp"]).kill_on_drop(true).stdin(std::process::Stdio::null());
    let out = tokio::time::timeout(Duration::from_secs(8), cmd.output()).await.ok().and_then(Result::ok).filter(|o| o.status.success());
    let own = st.engine.journal.box_id().to_string();
    let body = match out {
        Some(o) => json!({ "available": true, "source": "avahi", "boxes": parse_nearby(&String::from_utf8_lossy(&o.stdout), &own) }),
        // no avahi-browse (the package `avahi-utils` is only recommended): the server listens itself, no tailnet listing (ADR 0093, 2026-12-31)
        None => match tokio::task::spawn_blocking(|| crate::mdnsbrowse::browse(crate::mdnsbrowse::GROUP, crate::mdnsbrowse::LISTEN_FOR)).await {
            Ok(Ok(heard)) => json!({ "available": true, "source": "mdns", "boxes": nearby_from_mdns(&heard, &own) }),
            _ => json!({ "available": false, "source": "none", "boxes": [] }),
        },
    };
    *last = Some((std::time::Instant::now(), body.clone()));
    no_store(Json(body).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_on_the_local_network_is_a_peer_and_nothing_else_is() {
        for (raw, want) in [
            ("http://garden-pi.local:8080", "http://garden-pi.local:8080"),
            ("HTTP://Garden-Pi.local:80/", "http://garden-pi.local"),
            ("http://192.168.4.7:8080", "http://192.168.4.7:8080"),
            ("http://10.0.0.5", "http://10.0.0.5"),
            ("http://127.0.0.1:19642", "http://127.0.0.1:19642"),
            ("http://100.101.102.103:8080", "http://100.101.102.103:8080"),
            ("http://dome-nuc:8080", "http://dome-nuc:8080"),
            ("https://ab12.skyctl.link:443", "https://ab12.skyctl.link"),
            ("https://pi.tail1234.ts.net", "https://pi.tail1234.ts.net"),
            ("http://nas:8080", "http://nas:8080"),
        ] {
            assert_eq!(peer_origin(raw).as_deref(), Some(want), "{raw}");
        }
        for raw in [
            "null", "*", "http://*", "http://*.local", "https://example.com", "http://evil.local.example.com", "http://8.8.8.8", "http://0.0.0.0", "ws://garden-pi.local",
            "file:///etc/passwd", "http://", "http://garden-pi.local/path", "http://user@garden-pi.local", "http://garden-pi.local:0", "http://garden-pi.local:99999",
            "http://garden-pi.local:8080;script-src *", "http://garden-pi.local https://evil.com", "http://garden-pi.local,evil", "http://[::1]:8080", "http://[fd00::1]", "http://ai", "http://tk:8080", "http://ab12.skyctl.link",
            "http://2130706433", "http://0x7f.0.0.1", "http://10.1", "http://-x.local", "http://a..local", "'self'",
        ] {
            assert_eq!(peer_origin(raw), None, "{raw}");
        }
    }

    #[test]
    fn a_tailnet_page_must_be_of_this_boxs_own_tailnet() {
        let own = vec!["garden".to_string(), "garden.tail1234.ts.net".to_string()];
        assert!(may_pair_from("https://dome.tail1234.ts.net", &own));
        assert!(!may_pair_from("https://dome.tail9999.ts.net", &own));
        assert!(!may_pair_from("https://dome.tail1234.ts.net", &[]));
        assert!(may_pair_from("http://garden-pi.local:8080", &[]));
    }

    #[test]
    fn what_a_neighbour_announces_is_cleaned_and_its_address_checked() {
        let out = "+;eth0;IPv4;x;_skyctl._tcp;local\n\
            =;eth0;IPv4;Garden;_skyctl._tcp;local;garden-pi.local;192.168.1.5;8080;\"txtvers=1\" \"id=b_abc\" \"name=Garden\u{202e} Pi\" \"ver=1.2\" \"mode=deepsky\"\n\
            =;wlan0;IPv4;Garden;_skyctl._tcp;local;garden-pi.local;192.168.1.6;8080;\"id=b_abc\"\n\
            =;eth0;IPv4;Me;_skyctl._tcp;local;me.local;192.168.1.9;80;\"id=b_me\"\n\
            =;eth0;IPv4;Far;_skyctl._tcp;local;evil.example.com;1.2.3.4;80;\"id=b_far\"\n\
            =;eth0;IPv4;Bad;_skyctl._tcp;local;bad.local;192.168.1.7;80;\"id=<script>\"\n";
        let n = parse_nearby(out, "b_me");
        assert_eq!(n, vec![Nearby { box_id: "b_abc".into(), name: "Garden Pi".into(), version: "1.2".into(), mode: "deepsky".into(), origin: "http://garden-pi.local:8080".into() }]);
    }
}
