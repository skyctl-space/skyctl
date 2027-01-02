//! N4(a) of the refactor's safety net: the SHAPE of every route's answer (`crates/server/data/api-routes.json`), on one fixed simulator state,
//! through the in-process router (`api::router`, the one the other API tests use, with the real middleware and the real engine).
//!
//! One golden file per route under `crates/server/tests/golden/api-shapes/`: the request that was sent, the status code, the content type and the SHAPE of
//! the body: keys and types, never values; an array is the merge of the shapes of its elements (`[]` when empty); a key that is not in every element is
//! written `key?`; a field that was null in some elements and not in others is `{"or_null": ..}`. `RECORD_GOLDENS=1` rewrites them, like the scenarios.
//!
//! The rules of the walk (each route is called ONCE, in this order, on one engine):
//! - the GET routes first, then the others with a body from `body_for` (a valid minimal body where that shows the answer of a success, an invalid one
//!   where a valid body would act on the machine this test runs on: the host name, the time zone and clock, the password, the drive, the startup unit,
//!   the diagnostic collector, the download of plate-solver data). After each non-GET route the engine is brought back to idle (`settle`), and the routes that
//!   close a device or drop the camera come last, so that every route sees the same state.
//! - a route whose body comes from the machine (`HOST`: the host name, the clock, the drives, the serial ports, the USB cameras) records the status CLASS
//!   and the top-level keys only: a Mac, a CI runner and a Pi must read the same file. Each is listed below with its reason.
//! - `/api/status` goes through the net's own normaliser (`host_free`); no other key is dropped anywhere.
//! - a route that is added to `api-routes.json` without a file here fails the test (and one whose file is no longer produced fails too).

use super::harness::*;
use super::super::*;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::Router;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::net::SocketAddr;
use tower::ServiceExt;

const ROUTES: &str = include_str!("../../../data/api-routes.json");

/// Routes whose answer comes from the machine the test runs on (or is pinned by a test of its own): the status class and the top-level keys are recorded, not the rest.
const HOST: &[(&str, &str)] = &[
    ("GET /api/openapi.json", "the OpenAPI document itself: pinned by the four tests of `openapi.rs` and `docs/reference/openapi.json` (a 300 KB shape here would only repeat it)"),
    ("GET /api/box", "the host name, the mDNS name, the setup state and the version come from the machine"),
    ("PUT /api/box", "answers the same host-probed box record"),
    ("GET /api/hello", "the host name and the addresses of the machine"),
    ("GET /api/box/time", "the time zone and the clock of the machine (timedatectl)"),
    ("GET /api/cameras", "the USB cameras and the libraries found on the machine, besides the simulators"),
    ("GET /api/filter-wheels", "the USB devices found on the machine, besides the simulators"),
    ("GET /api/rotators", "the USB and serial devices found on the machine, besides the simulators"),
    ("GET /api/flat-covers", "the serial devices found on the machine, besides the simulators"),
    ("GET /api/focusers", "the USB and serial devices found on the machine, besides the simulators"),
    ("GET /api/mount/ports", "the serial ports of the machine"),
    ("GET /api/mount/detect", "the serial ports and the Bluetooth adapter of the machine"),
    ("GET /api/mount/scan", "the Bluetooth adapter of the machine"),
    ("GET /api/storage", "the drives mounted on the machine"),
    ("GET /api/storage/devices", "the drives mounted on the machine"),
    ("GET /api/diag", "the diagnostic collector's unit (installed with the package)"),
    ("GET /api/diag/download", "the diagnostic file (made by the collector)"),
    ("GET /api/debug/logs", "the log files on the drive and the internal log folder"),
    ("GET /api/helper/planet", "the length proposal reads the machine: the RAM buffer ceiling, the free space on the drive and the measured frame rate"),
    ("GET /api/debug/state", "the engine's internal state: memory, host and sizes"),
    ("POST /api/site/handshake", "the machine's addresses and host name"),
    ("PUT /api/box/hostname", "renames the machine (answers 400 to the invalid name sent, before the host name is touched)"),
    ("PUT /api/box/timezone", "sets the machine's zone (answers 400 to the invalid body sent)"),
    ("PUT /api/box/clock", "sets the machine's clock (answers 400 to the invalid body sent)"),
    ("POST /api/diag/collect", "starts the collector unit (answers 400 to the invalid body sent)"),
    ("GET /api/events", "the events that happened: which kinds there are depends on the run (the net's scenarios compare them, as decisions, in events.txt)"),
    ("GET /api/debug/events", "the events of the log on the drive: which kinds there are depends on the run"),
    ("GET /api/remote", "what the machine's own `tailscale` command says: installed or not depends on the machine"),
    ("GET /api/audit", "the audit log: its events depend on who called what, in the order of the run"),
    ("GET /guide.jpg", "a picture exists only while a guide camera is connected (none in this scenario): 204"),
    ("GET /snapshot.jpg", "a picture exists or not depending on how soon the preview was made: 200 or 204"),
];

fn host_reason(key: &str) -> Option<&'static str> { HOST.iter().find(|(k, _)| *k == key).map(|(_, r)| *r) }

/// The routes that move the mount, after every other route but before the closers: an accepted move makes the engine refuse a Sync, a site-time send and
/// the like for a few seconds to a minute of the WALL CLOCK (`manual_slew_until`), so nothing that is judged by it may come after them. Home and
/// search-home are sent without their confirmation (the HTTP layer refuses them): the engine's own answer to them is in the refusal matrix.
const MOVES: &[&str] = &["POST /api/mount/goto", "POST /api/mount/goto-sun", "POST /api/mount/flip", "POST /api/mount/slew"];

/// The routes that close or drop a device, in the order they are called, after every other route.
const LAST: &[&str] = &[
    "POST /api/focuser/close", "POST /api/rotator/close", "POST /api/filter-wheel/close", "POST /api/flat-cover/disconnect", "POST /api/mount/disconnect",
    "POST /api/camera/close", "POST /api/debug/sim-camera-drop",
];

/// The URL to send for a route, and the body (None: no body). Defaults: a GET as it is, anything else with `{}`.
fn request_for(method: &str, path: &str, dev: &Devices) -> (String, Option<Value>) {
    let key = format!("{method} {path}");
    let uri = match key.as_str() {
        // a name that is not in the list: 404 with its error, whatever logs the machine has
        "GET /api/guide/log/analysis" => "/api/guide/log/analysis?file=probe".to_string(),
        "GET /api/debug/mount-query" => "/api/debug/mount-query?what=GU".to_string(),
        "GET /api/files/search" => "/api/files/search?q=probe".to_string(),
        "GET /api/files/stats" => "/api/files/stats?path=".to_string(),
        "GET /api/stack/thumb/*path" => "/api/stack/thumb/probe.jpg".to_string(),
        "GET /files/*path" => "/files/probe.txt".to_string(),
        "GET /api/debug/internal/*path" => "/api/debug/internal/probe.txt".to_string(),
        "GET /api/datasheet/:kind" => "/api/datasheet/camera".to_string(),
        "GET /api/events" => "/api/events?since=0&limit=1".to_string(),
        "GET /api/auth/pairing/:id" | "DELETE /api/auth/pairing/:id" | "DELETE /api/auth/sessions/:id" | "DELETE /api/auth/tokens/:id" => path.replace(":id", "probe"),
        "PUT /api/optics/setups/:name" | "DELETE /api/optics/setups/:name" | "PUT /api/optics/setups/:name/drawing" | "DELETE /api/optics/setups/:name/drawing" => path.replace(":name", "probe"),
        "POST /api/optics/setups/:name/apply" => path.replace(":name", "probe"),
        // an action the route does not know: it answers 400 before anything runs (a valid one would install or sign in on the machine this test runs on)
        "POST /api/remote/tailscale/:action" => path.replace(":action", "probe"),
        _ => path.to_string(),
    };
    let none = method == "GET" || method == "DELETE" || key == "POST /api/capture/stop" || key == "POST /api/camera/close";
    if none { return (uri, None) }
    let j = |s: &str| Some(serde_json::from_str::<Value>(s).unwrap());
    let body = match key.as_str() {
        // devices: the simulators this walk opened
        "POST /api/camera/open" => j(r#"{"driver":"simulator","id":"sim0"}"#),
        "POST /api/optics/drawing/check" => j(r#"{"text":"{}"}"#),
        // a debug route that moves the mount: sent WITHOUT its `unloaded` word, so it answers 400 before anything is asked of the mount
        "POST /api/debug/mount/speed-test" => j(r#"{"axis":"ra","multiple":500,"duration_s":1.0,"unloaded":false}"#),
        "POST /api/guide-camera/connect" => j(r#"{"driver":"simulator-guide","id":"simg0"}"#),
        "PUT /api/guide-camera/settings" => j(r#"{"exposure_s":0.5}"#),
        "POST /api/filter-wheel/open" => Some(json!({ "driver": "simulator", "id": dev.wheel })),
        "POST /api/rotator/open" => Some(json!({ "driver": "simulator", "id": dev.rotator })),
        "POST /api/flat-cover/connect" => Some(json!({ "driver": "simulator", "id": dev.cover })),
        "POST /api/focuser/open" => Some(json!({ "driver": "simulator", "id": dev.focuser })),
        "POST /api/filter-wheel/select" => j(r#"{"slot":1}"#),
        "POST /api/rotator/move" => j(r#"{"by":1.0}"#),
        "POST /api/rotator/sync" => j(r#"{"sky":0.0}"#),
        "POST /api/flat-cover/cap" => j(r#"{"open":true}"#),
        "POST /api/flat-cover/light" => j(r#"{"on":false}"#),
        "POST /api/focuser/move" => j(r#"{"by":5}"#),
        "POST /api/focuser/autofocus" => j(r#"{"span":40,"points":3,"bursts":1}"#),
        "PUT /api/power-off-when-done" | "PUT /api/cooler-off-when-done" | "PUT /api/darks/applied" | "PUT /api/flats/applied" | "PUT /api/capture/direct-io" | "PUT /api/session-log"
            | "PUT /api/debug/lost-frames" | "PUT /api/coronagraph" | "PUT /api/mount/autoflip" | "PUT /api/focus" | "PUT /api/calibration/keep-frames" | "PUT /api/camera/manual-exposure"
            | "PUT /api/mount/auto-site-time" => j(r#"{"enabled":false}"#),
        "PUT /api/mount/goto-speed" => j(r#"{"x":400.0}"#),
        "PUT /api/eclipse" => j(r#"{"mode":"auto"}"#),
        "POST /api/eclipse/rehearsal" => j(r#"{"action":"stop"}"#),
        "PUT /api/camera/control" => j(r#"{"id":"gain","value":50.0}"#),
        "POST /api/mount/connect" => j(r#"{"driver":"simulator"}"#),
        "POST /api/mount/tracking" => j(r#"{"enabled":true}"#),
        "POST /api/mount/sync" => j(r#"{"target":"sun","allow_unsynced_clock":true}"#),
        "POST /api/solver/download" => j(r#"{"action":"probe-not-an-action"}"#),
        "POST /api/mount/slew" => j(r#"{"axis":"primary","speed":0.0}"#),
        "POST /api/mount/home" | "POST /api/mount/search-home" => j(r#"{"confirm":false}"#),
        "POST /api/mount/goto" | "POST /api/mount/goto-sun" => j(r#"{"target":"sun","confirm":true,"allow_unsynced_clock":true,"allow_below_horizon":true}"#),
        "POST /api/mount/flip" => j(r#"{"record_only":true}"#),
        // a site where it is local midnight by the Sun, whatever the time of day: the goldens of the Go to routes hold the refusal "the Sun is below
        // the horizon", and a fixed longitude gives the 200 of an answer in the daytime hours of the run
        "PUT /api/site" => {
            let utc_h = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64() % 86400.0 / 3600.0;
            let lon = ((-utc_h * 15.0 + 180.0).rem_euclid(360.0)) - 180.0;
            Some(json!({ "latitude": 20.0, "longitude": lon }))
        }
        "POST /api/tracking/start" => j(r#"{"mode":"limb"}"#),
        "POST /api/capture/sequence" => j(r#"{"frames":2}"#),
        "POST /api/capture/bursts" => j(r#"{"frames":2,"interval_s":1.0,"bursts":1}"#),
        "POST /api/capture/lanes" => j(r#"{"lanes":[{"name":"a","exposure_us":1000.0,"frames":2}]}"#),
        "POST /api/capture/flats" => j(r#"{"frames":2}"#),
        "POST /api/capture/darks" | "POST /api/capture/flat-darks" => j(r#"{"frames":2}"#),
        "PUT /api/capture/buffer" => j(r#"{"mb":64}"#),
        "PUT /api/capture/auto-resume" => j(r#"{"enabled":true}"#),
        "PUT /api/storage" => j(r#"{"path":"/probe-no-such-drive"}"#),
        "PUT /api/storage/reserve" => j(r#"{"gb":1.0}"#),
        "POST /api/storage/eject" => j(r#"{"mount_point":"/probe-no-such-drive"}"#),
        "POST /api/transfer/plan" => j(r#"{"op":"copy","from":{"device":"probe-no-such-device","paths":["probe"]},"to":{"device":"probe-no-other-device"}}"#),
        "POST /api/transfer/copy" => j(r#"{"token":"probe-no-such-plan"}"#),
        "POST /api/transfer/move" => j(r#"{"token":"probe-no-such-plan","confirm":true}"#),
        "PUT /api/guiding/params" => j(r#"{"window_s":5.0,"deadband_px":2.0,"gain":0.5,"speed":0.5,"fast_speed":2.0,"fast_above_px":10.0}"#),
        "PUT /api/guiding/aggressiveness" => j(r#"{"level":50}"#),
        "PUT /api/guiding/real-pulses" => j(r#"{"enabled":false}"#),
        "PUT /api/colour" => j(r#"{"mode":"auto"}"#),
        "PUT /api/profile" => j(r#"{"id":"sun_ha"}"#),
        "PUT /api/calibration/plan" => j(r#"{"kind":"flat","choice":"auto"}"#),
        "POST /api/calibration/masters" => j(r#"{"dry_run":true}"#),
        "POST /api/catalog/export" => j(r#"{"path":"probe-no-such-folder"}"#),
        "PUT /api/tags" => j(r#"{"scope":"camera","full":"probe","tag":"pr"}"#),
        "PUT /api/camera/roi" => j(r#"{"fraction":1.0}"#),
        "PUT /api/camera/binning" => j(r#"{"bin":1}"#),
        "PUT /api/camera/read-mode" => j(r#"{"index":0}"#),
        "POST /api/files/delete" => j(r#"{"path":"probe-no-such-file"}"#),
        "PUT /api/optics" => j(r#"{"focal_length_mm":242.0,"focal_multiplier":1.0,"binning":1}"#),
        "PUT /api/ui" => j(r#"{"key":"probe","value":1}"#),
        "PUT /api/preview" => j(r#"{"stretch":true}"#),
        "PUT /api/debug/sim-solve-delay" => j(r#"{"seconds":0.0}"#),
        "POST /api/mount/pointing-offset" => j(r#"{"learn":false,"clear":false}"#),
        // invalid on purpose: a valid body would act on the machine, or on who may use the box
        "PUT /api/box/hostname" => j(r#"{"hostname":"Not A Valid Name!"}"#),
        "PUT /api/startup" | "PUT /api/box/timezone" | "PUT /api/box/clock" | "PUT /api/auth/password" | "DELETE /api/auth/password" | "POST /api/diag/collect" => j(r#"{"probe":"invalid"}"#),
        _ => j("{}"),
    };
    (uri, body)
}

/// The ids of the simulated devices (found by listing, never assumed).
#[derive(Default)]
struct Devices { wheel: String, rotator: String, cover: String, focuser: String }

fn first_sim_id(list: &Value) -> String {
    list.as_array().into_iter().flatten().find(|d| d["driver"] == "simulator").and_then(|d| d["id"].as_str()).unwrap_or("sim0").to_string()
}

// ---------------------------------------------------------------------------------------------------------------------------------
// The shape of a JSON value.

fn leaf_union(a: &str, b: &str) -> String {
    let set: BTreeSet<&str> = a.split('|').chain(b.split('|')).collect();
    set.into_iter().collect::<Vec<_>>().join("|")
}

fn merge(a: Value, b: Value) -> Value {
    match (a, b) {
        (Value::String(a), Value::String(b)) => Value::String(leaf_union(&a, &b)),
        (Value::Object(mut a), Value::Object(b)) if !(a.len() == 1 && a.contains_key("or_null")) && !(b.len() == 1 && b.contains_key("or_null")) => {
            let mut out = serde_json::Map::new();
            let keys: BTreeSet<String> = a.keys().chain(b.keys()).map(|k| k.trim_end_matches('?').to_string()).collect();
            for k in keys {
                let opt = |m: &serde_json::Map<String, Value>| m.contains_key(&format!("{k}?"));
                let (a_opt, b_opt) = (opt(&a), opt(&b));
                let in_a = a.remove(&k).or_else(|| a.remove(&format!("{k}?")));
                let in_b = b.get(&k).or_else(|| b.get(&format!("{k}?"))).cloned();
                match (in_a, in_b) {
                    (Some(x), Some(y)) => { out.insert(if a_opt || b_opt { format!("{k}?") } else { k }, merge(x, y)); }
                    (Some(x), None) | (None, Some(x)) => { out.insert(format!("{k}?"), x); }
                    (None, None) => {}
                }
            }
            Value::Object(out)
        }
        (Value::Array(a), Value::Array(b)) => match (a.into_iter().next(), b.into_iter().next()) {
            (Some(x), Some(y)) => json!([merge(x, y)]),
            (Some(x), None) | (None, Some(x)) => json!([x]),
            (None, None) => json!([]),
        },
        (Value::String(s), other) | (other, Value::String(s)) if s == "null" => match other {
            Value::String(o) => Value::String(leaf_union("null", &o)),
            Value::Object(o) if o.len() == 1 && o.contains_key("or_null") => Value::Object(o),
            other => json!({ "or_null": other }),
        },
        (a, b) if a == b => a,
        (a, b) => json!({ "one_of": [a, b] }),
    }
}

/// Keys and types, never values. Optional keys of array elements get a `?`; a value that is null in some elements and not others is `{"or_null": ..}`.
fn shape(v: &Value) -> Value {
    match v {
        Value::Null => json!("null"),
        Value::Bool(_) => json!("bool"),
        Value::Number(n) => json!(if n.is_f64() { "float" } else { "int" }),
        Value::String(_) => json!("string"),
        Value::Array(a) => match a.iter().map(shape).reduce(merge) { Some(m) => json!([m]), None => json!([]) },
        Value::Object(o) => Value::Object(o.iter().map(|(k, v)| (k.clone(), shape(v))).collect()),
    }
}

/// What is left out of ONE route's answer, at any depth, and why (never a global list).
const ROUTE_DROP: &[(&str, &str, &str)] = &[
    ("GET /api/calibration", "temp_c", "the camera's temperature is null until its first reading, a second or two after it opens"),
];

/// The net's own rule for the status (`STATUS_DROP` and the `_ms`, `_unix`, `_at` suffixes of `status_shape`): what measures the machine or the clock.
fn drop_status_keys(v: &mut Value) {
    match v {
        Value::Object(o) => {
            o.retain(|k, _| !STATUS_DROP.contains(&k.as_str()) && !k.ends_with("_ms") && !k.ends_with("_unix") && !k.ends_with("_at"));
            o.values_mut().for_each(drop_status_keys);
        }
        Value::Array(a) => a.iter_mut().for_each(drop_status_keys),
        _ => {}
    }
}

fn drop_key(v: &mut Value, key: &str) {
    match v {
        Value::Object(o) => { o.remove(key); o.values_mut().for_each(|x| drop_key(x, key)); }
        Value::Array(a) => a.iter_mut().for_each(|x| drop_key(x, key)),
        _ => {}
    }
}

/// A host-probed answer: its top-level keys (an object), or only that it is an array, or its type.
fn host_shape(v: &Value) -> Value {
    match v {
        Value::Object(o) => Value::Object(o.keys().map(|k| (k.clone(), json!("(host)"))).collect()),
        Value::Array(_) => json!("array (host)"),
        other => shape(other),
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// The walk.

fn file_name(method: &str, path: &str) -> String {
    let p: String = path.chars().map(|c| match c { '/' => '_', ':' => '@', '*' => '+', c => c }).collect();
    format!("{method}_{p}.json")
}

fn status_class(code: u16) -> String { format!("{}xx", code / 100) }

/// Brings the engine back to what the walk started from, so that the next route sees the same state.
async fn settle(s: &Scn) {
    let busy = |st: &Status| st.capture.state != "idle" || st.capture.stopping.is_some() || st.guiding.state != "off" || st.goto.is_some() || st.flip.is_some()
        || st.mount.as_ref().is_some_and(|m| m.slewing == Some(true)) || st.focuser.as_ref().is_some_and(|f| f.moving || f.autofocus.as_ref().is_some_and(|a| a.state == "running"))
        || st.rotator.as_ref().is_some_and(|r| r.moving) || st.filter_wheel.as_ref().is_some_and(|w| w.moving) || st.flat_cover.as_ref().is_some_and(|c| c.target_open.is_some())
        || st.solve.as_ref().is_some_and(|v| v.phase == "solving");
    if !busy(&s.h.status.borrow()) { return }
    let _ = s.h.call(Command::CaptureStop).await;
    let _ = s.h.call(Command::StopGuiding).await;
    let _ = s.h.call(Command::AutofocusStop).await;
    let _ = s.h.call(Command::MountStop).await;
    s.until(60.0, "the engine is idle again", |st| !busy(st)).await;
}

pub(super) async fn send(app: &Router, method: &str, uri: &str, body: Option<&Value>, headers_only: bool) -> (u16, String, Value) {
    let mut rq = axum::http::Request::builder().method(method).uri(uri).header("host", "localhost:8080");
    let b = match body { Some(b) => { rq = rq.header("content-type", "application/json"); Body::from(b.to_string()) } None => Body::empty() };
    let mut rq = rq.body(b).unwrap();
    rq.extensions_mut().insert(ConnectInfo(SocketAddr::new("10.0.0.2".parse().unwrap(), 50000)));
    let r = app.clone().oneshot(rq).await.unwrap();
    let code = r.status().as_u16();
    let ct = r.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("").split(';').next().unwrap_or("").to_string();
    if headers_only { return (code, ct, Value::Null) }
    let bytes = axum::body::to_bytes(r.into_body(), 20_000_000).await.unwrap();
    let v = if ct == "application/json" { serde_json::from_slice(&bytes).unwrap_or(Value::Null) } else if bytes.is_empty() { Value::Null } else { Value::String(format!("({} body)", if ct.starts_with("text/") { "text" } else { "binary" })) };
    (code, ct, v)
}

/// The recorded file of one route.
fn recorded(method: &str, path: &str, uri: &str, body: &Option<Value>, code: u16, ct: &str, v: &Value) -> String {
    let key = format!("{method} {path}");
    let mut o = serde_json::Map::new();
    o.insert("route".into(), json!(key));
    let sent = match body { Some(b) => format!("{method} {uri} with a body of keys {:?}", b.as_object().map(|o| o.keys().cloned().collect::<Vec<_>>()).unwrap_or_default()), None => format!("{method} {uri}") };
    o.insert("request".into(), json!(sent));
    if let Some(reason) = host_reason(&key) {
        o.insert("top_level_only".into(), json!(reason));
        o.insert("status".into(), json!(status_class(code)));
        o.insert("content_type".into(), json!(ct));
        o.insert("shape".into(), host_shape(v));
    } else {
        o.insert("status".into(), json!(code));
        o.insert("content_type".into(), json!(ct));
        let mut v = v.clone();
        if key == "GET /api/status" { host_free(&mut v); drop_status_keys(&mut v) }
        for (r, k, _) in ROUTE_DROP { if *r == key { drop_key(&mut v, k) } }
        o.insert("shape".into(), shape(&v));
    }
    serde_json::to_string_pretty(&Value::Object(o)).unwrap() + "\n"
}

/// The routes of the table, as `(method, path)`, in the order of the walk.
fn walk_order() -> Vec<(String, String)> {
    let table: Vec<Value> = serde_json::from_str(ROUTES).unwrap();
    let all: Vec<(String, String)> = table.iter().map(|r| (r["method"].as_str().unwrap().to_string(), r["path"].as_str().unwrap().to_string())).collect();
    let special = |m: &str, p: &str| { let k = format!("{m} {p}"); LAST.contains(&k.as_str()) || MOVES.contains(&k.as_str()) };
    let mut out: Vec<(String, String)> = all.iter().filter(|(m, p)| m == "GET" && !special(m, p)).cloned().collect();
    out.extend(all.iter().filter(|(m, p)| m != "GET" && !special(m, p)).cloned());
    for l in MOVES { if let Some(r) = all.iter().find(|(m, p)| format!("{m} {p}") == *l) { out.push(r.clone()) } }
    for l in LAST { if let Some(r) = all.iter().find(|(m, p)| format!("{m} {p}") == *l) { out.push(r.clone()) } }
    out
}

fn golden_dir() -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("golden").join("api-shapes") }

/// The real router (the real middleware, the open box: everyone is an admin) in front of the engine of `s`, with the simulator-only routes on.
pub(super) fn app_for(s: &Scn) -> Router {
    crate::api::router(
        crate::api::AppState { engine: s.h.clone(), storage: s.storage.clone(), stretch: Default::default(), demand: Default::default(), access: crate::access_http::Access::temp(),
            opts: crate::api::Options { test_routes: true, ..Default::default() } },
        s.dir.clone())
}

/// The state every route is seen in: the simulated camera, mount, filter wheel, rotator, flat cover and focuser open, nothing running.
async fn fixed_state(s: &Scn) -> Devices {
    let mut dev = Devices::default();
    s.ok(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await;
    s.first_picture().await;
    s.connect_sim_mount().await;
    s.until(15.0, "the mount is read", |st| st.mount.is_some()).await;
    s.until(15.0, "the mount's own position is read", |st| st.mount.as_ref().and_then(|m| m.pointing.as_ref()).is_some()).await;
    for (list, open, what) in [
        (Command::ListFilterWheels, "wheel", 0), (Command::ListRotators, "rotator", 1), (Command::ListFlatCovers, "cover", 2), (Command::ListFocusers, "focuser", 3),
    ] {
        let id = first_sim_id(&s.ok(list).await);
        let (c, slot) = match what {
            0 => (Command::OpenFilterWheel { driver: "simulator".into(), id: id.clone() }, &mut dev.wheel),
            1 => (Command::OpenRotator { driver: "simulator".into(), id: id.clone() }, &mut dev.rotator),
            2 => (Command::OpenFlatCover { driver: "simulator".into(), id: id.clone() }, &mut dev.cover),
            _ => (Command::OpenFocuser { driver: "simulator".into(), id: id.clone() }, &mut dev.focuser),
        };
        *slot = id;
        let _ = open;
        s.ok(c).await;
    }
    s.until(15.0, "the focuser, the wheel and the rotator are open", |st| st.focuser.is_some() && st.filter_wheel.is_some() && st.rotator.is_some()).await;
    dev
}

#[tokio::test]
async fn api_shapes_every_route_has_its_shape() {
    let s = Scn::start("api-shapes").await;
    let dev = fixed_state(&s).await;
    let app = app_for(&s);
    let mut files: Vec<(String, String)> = Vec::new();
    for (method, path) in walk_order() {
        let (uri, body) = request_for(&method, &path, &dev);
        // the snapshot answers 400 "no frame received yet" until the engine holds a frame: on a slow runner that was not yet so
        if path == "/api/debug/snapshot" { s.first_picture().await }
        // a stream that never ends: only its headers are read
        let headers_only = path == "/stream.mjpg" || path == "/api/ws";
        let (code, ct, v) = send(&app, &method, &uri, body.as_ref(), headers_only).await;
        files.push((file_name(&method, &path), recorded(&method, &path, &uri, &body, code, &ct, &v)));
        if method != "GET" { settle(&s).await }
    }
    s.discard();

    let dir = golden_dir();
    if recording() { let _ = std::fs::remove_dir_all(&dir); std::fs::create_dir_all(&dir).unwrap(); }
    let mut bad: Vec<String> = Vec::new();
    for (name, text) in &files {
        let p = dir.join(name);
        if recording() { std::fs::write(&p, text).unwrap(); continue }
        match std::fs::read_to_string(&p) {
            Ok(g) if g == *text => {}
            Ok(g) => bad.push(format!("api-shapes/{name} differs (- golden, + this run):\n{}", line_diff(&g, text))),
            Err(_) => bad.push(format!("api-shapes/{name} does not exist: a route was added to api-routes.json without a shape file (record it with RECORD_GOLDENS=1 and say why in the pull request). This run produced:\n{text}")),
        }
    }
    let produced: BTreeSet<&String> = files.iter().map(|(n, _)| n).collect();
    let stale: Vec<String> = std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| !produced.contains(n)).collect();
    assert!(bad.is_empty() && stale.is_empty(), "{}\nstale shape files (no such route any more): {stale:?}", bad.join("\n"));
}
