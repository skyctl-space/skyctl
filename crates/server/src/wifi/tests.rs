//! The tests of the Wi-Fi section (ADR 0081): the real router and middleware, a scripted backend (`Fake`) that records what the routes asked, the
//! simulator, and the real helper path against a stand-in `systemctl` and a made-up root folder. Made-up names and passwords only; no network, no root.

use super::read::Now;
use super::*;
use skyctl_wifi_helper::sys::Paths;
use crate::access_http::Access;
use crate::api::{router, AppState, Options};
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{HeaderMap, StatusCode};
use axum::Router;
use serde_json::json;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tower::ServiceExt;

const HOST: &str = "localhost:8080";
const ORIGIN: &str = "http://localhost:8080";
const PW: &str = "correct horse battery";
const SECRET: &str = "hunter2-made-up-secret";

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("skyctl-wifi-{name}-{}-{}", std::process::id(), skyctl_access::new_id("")));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

// ------------------------------------------------------------------------------------------------------------------------ a scripted backend

#[derive(Default)]
struct Fake {
    calls: Mutex<Vec<(String, Value)>>,
    answers: Mutex<HashMap<String, Result<Value, HelperFail>>>,
    gone: Option<Unavailable>,
}

struct Shared(Arc<Fake>);

impl Fake {
    fn answer(&self, verb: &str, a: Result<Value, HelperFail>) {
        self.answers.lock().unwrap().insert(verb.to_string(), a);
    }
    fn calls(&self) -> Vec<(String, Value)> {
        self.calls.lock().unwrap().clone()
    }
    fn verbs(&self) -> Vec<String> {
        self.calls().into_iter().map(|c| c.0).collect()
    }
}

impl Backend for Shared {
    fn name(&self) -> &'static str {
        "fake"
    }
    fn unavailable(&self) -> Option<Unavailable> {
        self.0.gone
    }
    fn call(&self, verb: &str, body: Value) -> Result<Value, HelperFail> {
        self.0.calls.lock().unwrap().push((verb.to_string(), body));
        self.0.answers.lock().unwrap().get(verb).cloned().unwrap_or_else(|| Ok(json!({"ok": true})))
    }
    fn view(&self) -> Option<WifiStatus> {
        Some(WifiStatus { mode: "client".into(), ssid: Some("Made-Up Home".into()), hotspot_ssid: None, hotspot: None, hotspot_waiting: None, trial: None, last: None })
    }
}

// ------------------------------------------------------------------------------------------------------------------------ the box

struct R {
    status: StatusCode,
    headers: HeaderMap,
    json: Value,
    text: String,
}

struct T {
    app: Router,
    acc: Arc<Access>,
    h: crate::engine::Handle,
}

fn boxed_with(name: &str, wifi: Wifi) -> T {
    let dir = tmp(name);
    let storage = Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
    let (h, _t) = crate::engine::spawn(storage.clone(), Default::default(), Default::default());
    storage.protect(&dir.join("state"));
    let acc = Access::new(&dir.join("state"), h.journal.clone());
    let opts = Options { wifi: Arc::new(wifi), ..Default::default() };
    let app = router(AppState { engine: h.clone(), storage, stretch: Default::default(), demand: Default::default(), opts, access: acc.clone() }, dir);
    T { app, acc, h }
}

fn boxed(name: &str) -> (T, Arc<Fake>) {
    let f = Arc::new(Fake::default());
    (boxed_with(name, Wifi::new(Box::new(Shared(f.clone())))), f)
}

impl T {
    async fn send(&self, method: &str, path: &str, extra: &[(&str, &str)], body: Option<String>) -> R {
        let mut rq = axum::http::Request::builder().method(method).uri(path).header("host", HOST);
        for (k, v) in extra {
            rq = rq.header(*k, *v);
        }
        let b = match body {
            Some(b) => {
                rq = rq.header("content-type", "application/json");
                Body::from(b)
            }
            None => Body::empty(),
        };
        let mut rq = rq.body(b).unwrap();
        rq.extensions_mut().insert(ConnectInfo(SocketAddr::new("10.0.0.2".parse().unwrap(), 50000)));
        let r = self.app.clone().oneshot(rq).await.unwrap();
        let (status, headers) = (r.status(), r.headers().clone());
        let bytes = axum::body::to_bytes(r.into_body(), 10_000_000).await.unwrap();
        let text = String::from_utf8_lossy(&bytes).to_string();
        R { status, headers, json: serde_json::from_str(&text).unwrap_or(Value::Null), text }
    }
    async fn as_admin(&self, cookie: &str, method: &str, path: &str, body: Option<Value>) -> R {
        self.send(method, path, &[("cookie", cookie), ("origin", ORIGIN)], body.map(|b| b.to_string())).await
    }
    async fn set_password(&self) -> String {
        let r = self.send("PUT", "/api/auth/password", &[("origin", ORIGIN)], Some(json!({ "new": PW, "remember": true }).to_string())).await;
        assert_eq!(r.status, StatusCode::OK, "{}", r.text);
        cookie_of(&r.headers).expect("a cookie")
    }
    async fn pair(&self, admin: &str) -> String {
        let r = self.as_admin(admin, "POST", "/api/auth/pairing", Some(json!({ "label": "phone" }))).await;
        let code = r.json["code"].as_str().unwrap().to_string();
        let c = self.send("POST", "/api/auth/pair", &[("origin", ORIGIN)], Some(json!({ "code": code, "label": "phone" }).to_string())).await;
        assert_eq!(c.status, StatusCode::OK, "{}", c.text);
        cookie_of(&c.headers).unwrap()
    }
}

fn cookie_of(h: &HeaderMap) -> Option<String> {
    h.get_all("set-cookie").iter().filter_map(|v| v.to_str().ok()).find(|c| c.starts_with("skyctl_session=") && !c.starts_with("skyctl_session=;")).map(|c| c.split(';').next().unwrap().to_string())
}

fn plan(mode: &str) -> Value {
    json!({ "plan": { "mode": mode, "network": { "ssid": "Made-Up Home", "password": SECRET }, "hotspot": { "ssid": "Made-Up Hotspot", "password": SECRET } } })
}

const ALL_POSTS: &[(&str, &str)] = &[
    ("/api/wifi/scan", "scan"), ("/api/wifi/plan", "plan"), ("/api/wifi/apply", "apply"), ("/api/wifi/confirm", "confirm"), ("/api/wifi/revert", "revert"),
    ("/api/wifi/hotspot/on", "hotspot-on"), ("/api/wifi/hotspot/off", "hotspot-off"), ("/api/wifi/hotspot/extend", "hotspot-extend"),
    ("/api/wifi/password", "password"), ("/api/wifi/reveal", "reveal"), ("/api/wifi/country", "country"), ("/api/wifi/unblock", "unblock"), ("/api/wifi/adopt", "adopt"),
];

/// A valid body for each route.
fn body_for(path: &str) -> Value {
    match path {
        "/api/wifi/plan" | "/api/wifi/apply" => plan("both"),
        "/api/wifi/country" => json!({ "country": "FR" }),
        "/api/wifi/adopt" => json!({ "profile": "old-hotspot" }),
        _ => json!({}),
    }
}

// ------------------------------------------------------------------------------------------------------------------------ the guards

#[tokio::test]
async fn a_box_without_the_helper_says_it_is_not_available_here_and_changes_nothing() {
    let t = boxed_with("none", Wifi::default());
    let g = t.send("GET", "/api/wifi", &[], None).await;
    assert_eq!(g.status, StatusCode::OK, "{}", g.text);
    assert_eq!(g.json["available"], false);
    // the key says why on this system: a Mac or Windows computer has its own words (`Unavailable::key`)
    let no_helper = Unavailable::NoHelper.key();
    assert_eq!(g.json["reason"]["key"], no_helper);
    if no_helper == "error.wifi.no_helper" { assert!(g.json["reason"]["text"].as_str().unwrap().contains("no Wi-Fi helper")); }
    for (path, _) in ALL_POSTS {
        let r = t.send("POST", path, &[], Some(body_for(path).to_string())).await;
        assert_eq!(r.status, StatusCode::SERVICE_UNAVAILABLE, "{path}: {}", r.text);
        assert_eq!(r.json["key"], no_helper, "{path}");
    }
    // and the status says nothing of Wi-Fi
    assert!(t.send("GET", "/api/status", &[], None).await.json.get("wifi").is_none());
}

#[tokio::test]
async fn a_missing_request_folder_is_its_own_reason() {
    let f = Arc::new(Fake { gone: Some(Unavailable::NoRunDir), ..Default::default() });
    let t = boxed_with("norun", Wifi::new(Box::new(Shared(f.clone()))));
    let r = t.send("POST", "/api/wifi/revert", &[], Some("{}".into())).await;
    assert_eq!((r.status, r.json["key"].as_str()), (StatusCode::SERVICE_UNAVAILABLE, Some("error.wifi.no_run_dir")));
    assert!(f.calls().is_empty());
}

#[tokio::test]
async fn only_an_admin_changes_the_wifi_and_the_helper_is_never_asked_for_anyone_else() {
    let (t, f) = boxed("roles");
    let admin = t.set_password().await;
    let phone = t.pair(&admin).await;
    for (path, _) in ALL_POSTS {
        let body = Some(body_for(path).to_string());
        // nobody signed in
        let r = t.send("POST", path, &[("origin", ORIGIN)], body.clone()).await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{path}");
        // a paired device is not an admin
        let r = t.send("POST", path, &[("cookie", &phone), ("origin", ORIGIN)], body).await;
        assert_eq!(r.status, StatusCode::FORBIDDEN, "{path}");
    }
    // reading the saved networks is the admin's too
    assert_eq!(t.send("GET", "/api/wifi", &[("cookie", &phone)], None).await.status, StatusCode::FORBIDDEN);
    assert!(f.calls().is_empty(), "the helper was asked: {:?}", f.verbs());
    // the admin gets through, each route to its own verb
    for (path, verb) in ALL_POSTS {
        let r = t.as_admin(&admin, "POST", path, Some(body_for(path))).await;
        assert_eq!(r.status, StatusCode::OK, "{path}: {}", r.text);
        assert_eq!(f.calls().last().unwrap().0, *verb, "{path}");
        assert_eq!(r.headers["cache-control"], "no-store", "{path}");
    }
    assert_eq!(f.calls().len(), ALL_POSTS.len());
}

#[tokio::test]
async fn bad_input_is_a_400_that_names_the_field_and_the_helper_is_not_asked() {
    let (t, f) = boxed("bad");
    let post = |path: &'static str, body: &str| {
        let body = body.to_string();
        let t = &t;
        async move { t.send("POST", path, &[], Some(body)).await }
    };
    let long = format!("{{\"plan\":{{\"mode\":\"client\",\"x\":\"{}\"}}}}", "a".repeat(20_000));
    let cases: Vec<(&str, String, &str)> = vec![
        ("/api/wifi/country", r#"{"country":"fr"}"#.into(), "country"),
        ("/api/wifi/country", "{}".into(), "country"),
        ("/api/wifi/hotspot/on", r#"{"minutes":0}"#.into(), "minutes"),
        ("/api/wifi/hotspot/extend", r#"{"minutes":100000}"#.into(), "minutes"),
        ("/api/wifi/hotspot/on", r#"{"minutes":"soon"}"#.into(), "minutes"),
        ("/api/wifi/password", r#"{"password":"short"}"#.into(), "password"),
        ("/api/wifi/adopt", r#"{"profile":"../etc/passwd"}"#.into(), "profile"),
        ("/api/wifi/adopt", "{}".into(), "profile"),
        ("/api/wifi/confirm", r#"{"trial_id":"a b"}"#.into(), "trial_id"),
        ("/api/wifi/confirm", r#"{"force":"yes"}"#.into(), "force"),
        ("/api/wifi/apply", "{}".into(), "plan"),
        ("/api/wifi/apply", r#"{"plan":{"mode":"client","evil":1}}"#.into(), "plan"),
        ("/api/wifi/apply", r#"{"plan":{"mode":"sideways"}}"#.into(), "plan"),
        ("/api/wifi/apply", r#"{"plan":{"mode":"hotspot","hotspot":{"ssid":"","password":"longenough1"}}}"#.into(), "plan.hotspot.ssid"),
        ("/api/wifi/apply", r#"{"plan":{"mode":"hotspot","hotspot":{"ssid":"ok","password":"short"}}}"#.into(), "plan.hotspot.password"),
        ("/api/wifi/apply", r#"{"plan":{"mode":"client","network":{"ssid":"ok","address":{"address":"192.168.1.20/24","gateway":"10.0.0.1"}}}}"#.into(), "plan.network.address.gateway"),
        ("/api/wifi/plan", "not json".into(), "body"),
        ("/api/wifi/plan", "[1]".into(), "body"),
    ];
    for (path, body, field) in cases {
        let r = post(path, &body).await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{path} {body}: {}", r.text);
        assert_eq!(r.json["key"], "error.wifi.invalid", "{path} {body}");
        // the field is named, and a value that was typed is never repeated
        assert!(r.json["params"]["field"].as_str().unwrap().starts_with(field), "{path} {body}: {}", r.text);
    }
    let r = post("/api/wifi/apply", &long).await;
    assert_eq!(r.status, StatusCode::PAYLOAD_TOO_LARGE);
    assert!(f.calls().is_empty(), "the helper was asked: {:?}", f.verbs());
    // a wrong type that quotes a value does not echo it
    let r = post("/api/wifi/apply", &json!({ "plan": { "mode": "client", "lock_24": SECRET } }).to_string()).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    assert!(!r.text.contains(SECRET), "{}", r.text);
}

#[tokio::test]
async fn only_the_known_fields_are_forwarded_with_an_id_that_is_the_same_for_a_retry() {
    let (t, f) = boxed("forward");
    let body = json!({ "country": "FR", "iface": "wlan0; reboot" });
    t.send("POST", "/api/wifi/country", &[("idempotency-key", "k1")], Some(body.to_string())).await;
    t.send("POST", "/api/wifi/country", &[("idempotency-key", "k2")], Some(body.to_string())).await;
    let c = f.calls();
    assert_eq!(c.len(), 2);
    for (_, b) in &c {
        let keys: Vec<&String> = b.as_object().unwrap().keys().collect();
        assert_eq!(keys, vec!["country", "id"], "{b}");
    }
    let (id1, id2) = (c[0].1["id"].as_str().unwrap(), c[1].1["id"].as_str().unwrap());
    assert_ne!(id1, id2);
    assert!(id1.starts_with("country-") && id1.len() <= 64 && id1.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'));
    // a retry of the same request (same key, same body) is answered from the server's stored answer and the helper is not asked again
    t.send("POST", "/api/wifi/country", &[("idempotency-key", "k1")], Some(body.to_string())).await;
    assert_eq!(f.calls().len(), 2);
}

#[tokio::test]
async fn a_recording_refuses_every_change_but_keep_go_back_turn_off_and_extend() {
    let (t, f) = boxed("rec");
    // a real recording on the simulators
    let open = t.send("POST", "/api/camera/open", &[], Some(json!({ "driver": "simulator", "id": "sim0" }).to_string())).await;
    assert_eq!(open.status, StatusCode::OK, "{}", open.text);
    // (the camera answers "no frame yet" until its first picture: ask again until it takes the recording)
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    loop {
        let seq = t.send("POST", "/api/capture/sequence", &[], Some(json!({ "frames": 100000 }).to_string())).await;
        if seq.status == StatusCode::OK {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "the recording was not accepted: {}", seq.text);
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    while t.h.status.borrow().capture.state == "idle" {
        assert!(std::time::Instant::now() < deadline, "the recording did not start");
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    let allowed = ["plan", "confirm", "revert", "hotspot-off", "hotspot-extend", "reveal"];
    for (path, verb) in ALL_POSTS {
        let r = t.send("POST", path, &[], Some(body_for(path).to_string())).await;
        if allowed.contains(verb) {
            assert_eq!(r.status, StatusCode::OK, "{path} during a recording: {}", r.text);
        } else {
            assert_eq!((r.status, r.json["key"].as_str()), (StatusCode::CONFLICT, Some("error.wifi.refused_while_recording")), "{path}");
        }
    }
    let asked: Vec<String> = f.verbs();
    assert_eq!(asked, allowed.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    // reading is not a change
    assert_eq!(t.send("GET", "/api/wifi", &[], None).await.json["recording"], true);
    let _ = t.send("POST", "/api/capture/stop", &[], None).await;
}

#[tokio::test]
async fn what_the_helper_refuses_is_a_keyed_message_that_the_catalog_has() {
    let (t, f) = boxed("refusals");
    let codes = [
        ("trial_pending", 409), ("no_trial", 409), ("not_up", 409), ("client_not_up", 409), ("no_hotspot", 409), ("no_duration", 409), ("hotspot_on", 409),
        ("country_unset", 409), ("would_lock_out", 422), ("dual_not_available", 422), ("ap_channel_not_allowed", 422), ("no_ap_mode", 422), ("tools_missing", 422),
        ("no_radio", 422), ("not_editable", 422), ("helper_unavailable", 503), ("no_request_dir", 503), ("timed_out", 504), ("no_answer", 502), ("io", 502),
        ("command_failed", 502), ("something_new", 502),
    ];
    let cat: HashMap<String, String> = serde_json::from_str(include_str!("../../data/messages.en.json")).unwrap();
    for (code, status) in codes {
        f.answer("revert", Err(HelperFail { code: code.into(), detail: "plain words".into(), field: None }));
        let r = t.send("POST", "/api/wifi/revert", &[], Some("{}".into())).await;
        assert_eq!(r.status.as_u16(), status, "{code}: {}", r.text);
        let key = r.json["key"].as_str().unwrap();
        assert!(cat.contains_key(key), "{code}: {key} is not in the catalog");
        assert!(!r.json["error"].as_str().unwrap().contains('{'), "{code}: a parameter was not given: {}", r.text);
    }
    // a helper `invalid` names its field
    f.answer("revert", Err(HelperFail { code: "invalid".into(), detail: "a thing".into(), field: Some("plan.network.ssid".into()) }));
    let r = t.send("POST", "/api/wifi/revert", &[], Some("{}".into())).await;
    assert_eq!((r.status, r.json["params"]["field"].as_str()), (StatusCode::BAD_REQUEST, Some("plan.network.ssid")));
}

#[test]
fn every_message_key_the_module_can_say_is_in_the_catalog_with_its_parameters() {
    let cat: HashMap<String, String> = serde_json::from_str(include_str!("../../data/messages.en.json")).unwrap();
    let mut keys = vec!["error.wifi.refused_while_recording", Unavailable::NoHelper.key(), Unavailable::NoRunDir.key()];
    let mut all = Vec::new();
    for code in ["invalid", "trial_pending", "no_trial", "not_up", "no_hotspot", "no_duration", "hotspot_on", "country_unset", "would_lock_out", "dual_not_available", "ap_channel_not_allowed", "no_ap_mode", "tools_missing", "no_radio", "not_editable", "helper_unavailable", "no_request_dir", "timed_out", "no_answer", "other"] {
        let (_, key, params) = routes::failure(&HelperFail::new(code, "d"));
        all.push((key, params.into_iter().map(|p| p.0).collect::<Vec<_>>()));
    }
    for k in keys.drain(..) {
        all.push((k, vec![]));
    }
    for (key, params) in all {
        let text = cat.get(key).unwrap_or_else(|| panic!("{key} is not in data/messages.en.json"));
        let mut rest = text.as_str();
        while let Some(i) = rest.find('{') {
            let j = rest[i..].find('}').unwrap() + i;
            let name = &rest[i + 1..j];
            assert!(params.contains(&name), "{key} has {{{name}}} but the call gives {params:?}");
            rest = &rest[j + 1..];
        }
    }
    for kind in routes::AUDIT_KINDS {
        assert!(kind.starts_with("security.wifi_"));
    }
}

// ------------------------------------------------------------------------------------------------------------------------ secrets and audit

#[tokio::test]
async fn a_password_is_in_no_answer_and_no_record_except_the_hotspots_once_and_on_a_shown_secret() {
    let (t, f) = boxed("secrets");
    let admin = t.set_password().await;
    // the helper (wrongly) echoes secrets in everything: the routes still hold them back
    f.answer("apply", Ok(json!({ "ok": true, "changed": true, "trial": null, "password": SECRET, "network": { "password": SECRET }, "qr": "WIFI:P:x;;" })));
    f.answer("status", Ok(json!({ "ok": true, "radio": { "iface": "wlan0", "mac": "aa:bb:cc:dd:ee:ff" }, "password": SECRET })));
    f.answer("password", Ok(json!({ "ok": true, "password": SECRET, "trial": null })));
    f.answer("reveal", Ok(json!({ "ok": true, "ssid": "Made-Up Hotspot", "password": SECRET, "qr": "WIFI:T:WPA;S:Made-Up Hotspot;P:hunter2-made-up-secret;;" })));

    let r = t.as_admin(&admin, "POST", "/api/wifi/apply", Some(plan("both"))).await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(!r.text.contains(SECRET) && !r.text.contains("WIFI:"), "{}", r.text);
    let g = t.as_admin(&admin, "GET", "/api/wifi", None).await;
    assert_eq!(g.status, StatusCode::OK, "{}", g.text);
    assert!(!g.text.contains(SECRET) && !g.text.contains("aa:bb"), "{}", g.text);
    assert_eq!(g.json["available"], true);

    // a password the person gave is never sent back; one the helper made is, once
    let given = t.as_admin(&admin, "POST", "/api/wifi/password", Some(json!({ "password": SECRET }))).await;
    assert!(!given.text.contains(SECRET), "{}", given.text);
    let made = t.as_admin(&admin, "POST", "/api/wifi/password", Some(json!({}))).await;
    assert_eq!(made.json["password"], SECRET);
    assert!(made.headers["cache-control"] == "no-store");

    // show: the only other place, always in the audit log, without the password
    let shown = t.as_admin(&admin, "POST", "/api/wifi/reveal", Some(json!({}))).await;
    assert_eq!(shown.json["password"], SECRET);
    assert!(shown.json["qr"].as_str().unwrap().starts_with("WIFI:"));

    let audit = t.as_admin(&admin, "GET", "/api/audit?limit=200", None).await;
    for kind in ["security.wifi_applied", "security.wifi_password_changed", "security.wifi_password_revealed"] {
        assert!(audit.text.contains(kind), "{kind} is not in the audit log: {}", audit.text);
    }
    assert!(!audit.text.contains(SECRET) && !audit.text.contains("Made-Up"), "the audit log holds a secret or a name: {}", audit.text);
    // not in the journal's mirror, the status, or the events either
    for path in ["/api/status", "/api/events?since=0&limit=500", "/api/debug/events"] {
        let r = t.as_admin(&admin, "GET", path, None).await;
        assert!(!r.text.contains(SECRET), "{path} holds a secret");
    }
    // the request that carried it was not kept for a replay
    let a = t.send("POST", "/api/wifi/reveal", &[("cookie", &admin), ("origin", ORIGIN), ("idempotency-key", "same")], Some("{}".into())).await;
    let b = t.send("POST", "/api/wifi/reveal", &[("cookie", &admin), ("origin", ORIGIN), ("idempotency-key", "same")], Some("{}".into())).await;
    assert!(a.headers.get("idempotent-replay").is_none() && b.headers.get("idempotent-replay").is_none());
    let n = f.verbs().iter().filter(|v| *v == "reveal").count();
    assert_eq!(n, 3, "each show asks the helper and each is audited");
    let audit = t.as_admin(&admin, "GET", "/api/audit?limit=500", None).await;
    assert_eq!(audit.text.matches("wifi_password_revealed").count(), 3);
}

#[tokio::test]
async fn a_failed_change_is_not_audited_as_done() {
    let (t, f) = boxed("failed");
    let admin = t.set_password().await;
    f.answer("apply", Err(HelperFail::new("would_lock_out", "x")));
    let r = t.as_admin(&admin, "POST", "/api/wifi/apply", Some(plan("client"))).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    let audit = t.as_admin(&admin, "GET", "/api/audit?limit=200", None).await;
    assert!(!audit.text.contains("wifi_applied"), "{}", audit.text);
    // (the access layer still records that an admin tried it, with the status)
    assert!(audit.text.contains("/api/wifi/apply"), "{}", audit.text);
    let _ = &t.acc;
}

// ------------------------------------------------------------------------------------------------------------------------ the status field

fn state_root(name: &str, state: Value, config: Value) -> PathBuf {
    let root = tmp(name);
    let dir = root.join("var/lib/skyctl-wifi");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("state.json"), state.to_string()).unwrap();
    std::fs::write(dir.join("config.json"), config.to_string()).unwrap();
    root
}

fn config(mode: &str) -> Value {
    json!({
        "mode": mode, "lock_24": true,
        "client": { "profile": "p-home", "ssid": "Made-Up Home", "autoconnect": true },
        "hotspot": { "profile": "p-hot", "ssid": "Made-Up Hotspot", "band": "bg", "start_rule": "manual" },
        "rescue": true, "confirm_minutes": 5
    })
}

fn trial(boot: &str, deadline_ms: u64) -> Value {
    json!({ "id": "t1", "boot_id": boot, "started_ms": 1000, "deadline_ms": deadline_ms, "summary": "mode both", "finalize": [], "planned_up": [], "created_ap0": false, "new_config": config("both") })
}

#[test]
fn the_status_field_is_read_from_the_helpers_files_against_the_monotonic_clock_and_the_boot_id() {
    let now = Now { boot_id: "boot-a".into(), mono_ms: 100_000 };
    let state = json!({
        "trial": trial("boot-a", 100_000 + 290_500),
        "hotspot": { "boot_id": "boot-a", "iface": "ap0", "profile": "p-hot", "deadline_ms": 100_000 + 61_000, "rescue": true, "previous": null },
        "last": { "kind": "kept", "by": "person", "trial_id": "t0" }
    });
    let root = state_root("status", state, config("both"));
    let s = read::read_status(&Paths { root: root.clone() }, &now);
    assert_eq!(
        serde_json::to_value(&s).unwrap(),
        json!({
            "mode": "both", "ssid": "Made-Up Home", "hotspot_ssid": "Made-Up Hotspot",
            "hotspot": { "rescue": true, "seconds_left": 61 },
            "trial": { "id": "t1", "seconds_left": 290, "summary": "mode both" },
            "last": { "kind": "kept", "by": "person" }
        })
    );
    // a deadline already passed is zero seconds, never a huge number
    let late = Now { boot_id: "boot-a".into(), mono_ms: 10_000_000 };
    assert_eq!(read::read_status(&Paths { root }, &late).trial.unwrap().seconds_left, 0);
    // a trial or a hotspot of another boot is no deadline now: the boot unit has put the last known good back
    let state = json!({ "trial": trial("boot-OLD", 5), "hotspot": { "boot_id": "boot-OLD", "iface": "ap0", "profile": "p", "deadline_ms": null, "rescue": false, "previous": null }, "last": null });
    let root = state_root("status-old", state, config("client"));
    let s = read::read_status(&Paths { root }, &now);
    assert!((s.trial.is_none(), s.hotspot.is_none(), s.mode.as_str()) == (true, true, "client"));
}

#[test]
fn a_box_where_the_helper_never_ran_reads_the_defaults_and_hostile_names_are_made_safe() {
    let now = Now { boot_id: "b".into(), mono_ms: 1 };
    let s = read::read_status(&Paths { root: tmp("empty") }, &now);
    assert_eq!((s.mode.as_str(), s.ssid, s.hotspot_ssid, s.trial.is_none()), ("client", None, None, true));
    let mut cfg = config("client");
    cfg["client"]["ssid"] = json!("Evil\u{202e}Net\u{0}\nname");
    let root = state_root("hostile", json!({}), cfg);
    let s = read::read_status(&Paths { root }, &now);
    assert_eq!(s.ssid.as_deref(), Some("EvilNet name"));
    // a scan's names are cleaned the same way and the radio's MAC is left out
    let v = read::clean_answer("scan", json!({ "networks": [{ "ssid": "Cafe\u{202e}\u{200b}X\u{7}", "signal": 1 }], "radio": { "mac": "aa:bb" } }));
    assert_eq!(v["networks"][0]["ssid"], "CafeX");
    assert!(v["radio"].get("mac").is_none());
}

#[tokio::test]
async fn the_status_carries_wifi_when_it_can_be_managed() {
    let (t, _f) = boxed("statusfield");
    let st = t.send("GET", "/api/status", &[], None).await;
    assert_eq!(st.json["wifi"], json!({ "mode": "client", "ssid": "Made-Up Home", "hotspot_ssid": null, "hotspot": null, "trial": null, "last": null }));
}

// ------------------------------------------------------------------------------------------------------------------------ the simulator

#[tokio::test]
async fn keep_anyway_is_offered_after_not_up_and_only_a_forced_keep_goes_through() {
    let t = boxed_with("keepanyway", Wifi::new(Box::new(sim::Sim::with_window(std::time::Duration::from_secs(300)))));
    let admin = t.set_password().await;
    let call = |path: &'static str, body: Value| {
        let (t, admin) = (&t, admin.clone());
        async move { t.as_admin(&admin, "POST", path, Some(body)).await }
    };
    let r = call("/api/wifi/apply", json!({ "plan": { "mode": "client", "network": { "ssid": sim::SIM_UNREACHABLE } } })).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let id = r.json["trial"]["id"].as_str().unwrap().to_string();
    let r = call("/api/wifi/confirm", json!({ "trial_id": id })).await;
    assert_eq!((r.status, r.json["key"].as_str()), (StatusCode::CONFLICT, Some("error.wifi.not_up")), "{}", r.text);
    // a refused Keep leaves the trial waiting
    let st = t.as_admin(&admin, "GET", "/api/status", None).await;
    assert!(st.json["wifi"]["trial"]["seconds_left"].as_u64().is_some());
    let r = call("/api/wifi/confirm", json!({ "trial_id": id, "force": false })).await;
    assert_eq!(r.json["key"], "error.wifi.not_up");
    let r = call("/api/wifi/confirm", json!({ "trial_id": id, "force": true })).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json["kept"], true);
}

#[tokio::test]
async fn the_simulator_follows_the_rules_in_the_small() {
    let t = boxed_with("sim", Wifi::new(Box::new(sim::Sim::with_window(std::time::Duration::from_secs(300)))));
    let admin = t.set_password().await;
    let call = |path: &'static str, body: Value| {
        let (t, admin) = (&t, admin.clone());
        async move { t.as_admin(&admin, "POST", path, Some(body)).await }
    };
    // a hotspot needs a country
    let r = call("/api/wifi/apply", plan("both")).await;
    assert_eq!((r.status, r.json["key"].as_str()), (StatusCode::CONFLICT, Some("error.wifi.country_unset")));
    assert_eq!(call("/api/wifi/country", json!({ "country": "FR" })).await.status, StatusCode::OK);
    let r = call("/api/wifi/apply", plan("both")).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json["changed"], true);
    assert!(!r.text.contains(SECRET));
    // the status shows the trial; a second change waits for the first
    let st = t.as_admin(&admin, "GET", "/api/status", None).await;
    assert_eq!(st.json["wifi"]["mode"], "both");
    assert!(st.json["wifi"]["trial"]["seconds_left"].as_u64().unwrap() > 200);
    assert_eq!(call("/api/wifi/apply", plan("client")).await.json["key"], "error.wifi.trial_pending");
    // Keep
    assert_eq!(call("/api/wifi/confirm", json!({})).await.status, StatusCode::OK);
    let st = t.as_admin(&admin, "GET", "/api/status", None).await;
    assert!(st.json["wifi"]["trial"].is_null());
    assert_eq!(st.json["wifi"]["last"]["kind"], "kept");
    // Show
    let shown = call("/api/wifi/reveal", json!({})).await;
    assert_eq!(shown.json["ssid"], "Made-Up Hotspot");
    // Go back after a second change
    assert_eq!(call("/api/wifi/apply", json!({ "plan": { "mode": "off" } })).await.status, StatusCode::OK);
    assert_eq!(call("/api/wifi/revert", json!({})).await.json["reverted"], true);
    assert_eq!(t.as_admin(&admin, "GET", "/api/status", None).await.json["wifi"]["mode"], "both");
    let scan = call("/api/wifi/scan", json!({})).await;
    assert_eq!(scan.json["networks"].as_array().unwrap().len(), 3);
}

#[test]
fn a_change_that_is_not_kept_goes_back_by_itself_in_the_simulator() {
    let s = sim::Sim::with_window(std::time::Duration::from_millis(1));
    s.call("country", json!({ "country": "FR" })).unwrap();
    s.call("apply", json!({ "plan": { "mode": "client", "network": { "ssid": "Made-Up Home" } } })).unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while s.view().unwrap().trial.is_some() {
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let v = s.view().unwrap();
    assert_eq!((v.ssid, v.last.map(|l| (l.kind, l.by))), (None, Some(("reverted".into(), "timer".into()))));
}

// ------------------------------------------------------------------------------------------------------------------------ the real path

const SYSTEMCTL: &str = r#"#!/bin/sh
# a stand-in for systemctl and for the helper it starts: `start skyctl-wifi@<verb>.service` reads the request, notes the verb (never the request) and writes
# the answer that the test prepared in answer-<verb>.json (none: no answer, as when the unit could not start)
D="$(cd "$(dirname "$0")" && pwd)"
echo "systemctl $*" >> "$D/calls.log"
[ "$1" = start ] || exit 1
verb="${2#skyctl-wifi@}"; verb="${verb%.service}"
R="$D/../root/run/skyctl-wifi"
[ -f "$D/start-fails" ] && { echo "Failed to start $2: Access denied" >&2; exit 1; }
if [ -f "$R/request.json" ]; then cp "$R/request.json" "$D/seen-$verb.json"; rm -f "$R/request.json"; fi
if [ -f "$D/answer-$verb.json" ]; then cp "$D/answer-$verb.json" "$R/answer.json"; chmod 600 "$R/answer.json"; fi
[ -f "$D/sleep" ] && sleep "$(cat "$D/sleep")"
exit 0
"#;

struct Rig {
    base: PathBuf,
    real: helper::Real,
}

fn rig(name: &str, installed: bool, run_dir: bool) -> Rig {
    use std::os::unix::fs::PermissionsExt;
    let base = tmp(name);
    let bin = base.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(bin.join("systemctl"), SYSTEMCTL).unwrap();
    std::fs::set_permissions(bin.join("systemctl"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let root = base.join("root");
    if installed {
        std::fs::create_dir_all(root.join("usr/lib/skyctl")).unwrap();
        std::fs::write(root.join("usr/lib/skyctl/skyctl-wifi-helper"), "x").unwrap();
    }
    if run_dir {
        std::fs::create_dir_all(root.join("run/skyctl-wifi")).unwrap();
    } else {
        std::fs::create_dir_all(&root).unwrap();
    }
    let real = helper::Real::at(root, crate::remote::helper::Env::with_path(&bin), || Now { boot_id: "b".into(), mono_ms: 0 });
    Rig { base, real }
}

impl Rig {
    fn bin(&self) -> PathBuf {
        self.base.join("bin")
    }
    fn answer(&self, verb: &str, v: Value) {
        std::fs::write(self.bin().join(format!("answer-{verb}.json")), v.to_string()).unwrap();
    }
    fn calls(&self) -> String {
        std::fs::read_to_string(self.bin().join("calls.log")).unwrap_or_default()
    }
    fn run_dir(&self) -> PathBuf {
        self.base.join("root/run/skyctl-wifi")
    }
}

#[test]
fn a_request_folder_that_appears_after_the_app_started_makes_wifi_available() {
    // the beta.2 box: the app started when /run/skyctl-wifi was not there yet; it must not stay "not available" for good
    let r = rig("late-dir", true, false);
    let w = Wifi::new(helper::Real::detect_for_tests(r.base.join("root"), crate::remote::helper::Env::with_path(&r.bin())));
    assert_eq!(w.backend_name(), "helper");
    assert!(w.unavailable().is_some(), "no folder yet");
    std::fs::create_dir_all(r.run_dir()).unwrap();
    assert!(w.unavailable().is_none(), "the folder is looked at again at every call");
}

#[test]
fn the_real_path_writes_one_request_starts_the_unit_reads_the_answer_and_leaves_nothing_behind() {
    let r = rig("real", true, true);
    assert_eq!(r.real.unavailable(), None);
    r.answer("country", json!({ "ok": true, "country": "FR" }));
    let a = r.real.call("country", json!({ "country": "FR", "id": "country-abc" })).unwrap();
    assert_eq!(a["country"], "FR");
    // exactly this unit, started with nothing else on the command line
    assert_eq!(r.calls().trim(), "systemctl start skyctl-wifi@country.service");
    let seen: Value = serde_json::from_str(&std::fs::read_to_string(r.bin().join("seen-country.json")).unwrap()).unwrap();
    assert_eq!(seen, json!({ "v": 1, "verb": "country", "country": "FR", "id": "country-abc" }));
    // the request is 0600 while it exists, and neither file stays
    assert!(!r.run_dir().join("request.json").exists() && !r.run_dir().join("answer.json").exists() && !r.run_dir().join("request.json.tmp").exists());
}

#[test]
fn a_secret_in_a_request_is_in_the_request_file_only_and_not_left_when_the_unit_cannot_start() {
    let r = rig("realsecret", true, true);
    std::fs::write(r.bin().join("start-fails"), "").unwrap();
    let e = r.real.call("password", json!({ "password": SECRET })).unwrap_err();
    assert_eq!(e.code, "no_answer");
    assert!(!e.detail.contains(SECRET) && !r.calls().contains(SECRET));
    // the stand-in refused before it read the file: it must be gone anyway
    assert!(!r.run_dir().join("request.json").exists());
    assert!(std::fs::read_dir(r.run_dir()).unwrap().next().is_none(), "the request folder is empty");
}

#[test]
fn the_helpers_refusal_is_read_from_the_answer_and_a_missing_answer_is_said() {
    let r = rig("realerr", true, true);
    r.answer("apply", json!({ "ok": false, "error": { "code": "would_lock_out", "detail": "no way in", "field": null } }));
    let e = r.real.call("apply", json!({ "plan": { "mode": "client" } })).unwrap_err();
    assert_eq!((e.code.as_str(), e.detail.as_str(), e.field), ("would_lock_out", "no way in", None));
    r.answer("plan", json!({ "ok": false, "error": { "code": "invalid", "detail": "d", "field": "plan.hotspot.ssid" } }));
    let e = r.real.call("plan", json!({})).unwrap_err();
    assert_eq!(e.field.as_deref(), Some("plan.hotspot.ssid"));
    // no answer written: the unit ran and said nothing
    let e = r.real.call("scan", json!({})).unwrap_err();
    assert_eq!(e.code, "no_answer");
    // an answer that is not JSON
    std::fs::write(r.bin().join("answer-revert.json"), "garbage").unwrap();
    assert_eq!(r.real.call("revert", json!({})).unwrap_err().code, "no_answer");
    // a stale answer of an earlier call is never taken for this one
    r.answer("unblock", json!({ "ok": true }));
    r.real.call("unblock", json!({})).unwrap();
    assert_eq!(r.real.call("hotspot-off", json!({})).unwrap_err().code, "no_answer");
}

#[test]
fn only_the_apps_verbs_ever_become_a_unit_name() {
    let r = rig("realverbs", true, true);
    for v in ["boot", "start", "revert-timer", "hotspot-expire", "revert-files", "../x", "status;id", "", "Apply"] {
        assert_eq!(r.real.call(v, json!({})).unwrap_err().code, "not_a_verb", "{v}");
    }
    assert_eq!(r.calls(), "");
    assert_eq!(r.real.call("apply", json!("not an object")).unwrap_err().code, "invalid");
}

#[test]
fn a_box_without_the_package_or_its_folder_is_not_available() {
    assert_eq!(rig("nohelper", false, true).real.unavailable(), Some(Unavailable::NoHelper));
    assert_eq!(rig("norundir", true, false).real.unavailable(), Some(Unavailable::NoRunDir));
    assert_eq!(rig("nohelper2", false, true).real.call("status", json!({})).unwrap_err().code, "helper_unavailable");
    // this machine has none either (a CI runner, a Mac)
    let w = Wifi::from_env();
    if !std::path::Path::new("/usr/lib/skyctl/skyctl-wifi-helper").exists() && std::env::var("SKYCTL_WIFI_SIM").is_err() {
        assert_eq!(w.unavailable(), Some(Unavailable::NoHelper));
        assert_eq!(w.backend_name(), "none");
    }
}

#[test]
fn the_real_view_is_the_state_files_and_calls_are_one_at_a_time() {
    let r = rig("realview", true, true);
    let root = r.base.join("root");
    let dir = root.join("var/lib/skyctl-wifi");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("config.json"), config("hotspot").to_string()).unwrap();
    let v = r.real.view().unwrap();
    assert_eq!((v.mode.as_str(), v.ssid.as_deref()), ("hotspot", Some("Made-Up Home")));
    // two callers at once: the second waits, and each gets its own answer
    r.answer("status", json!({ "ok": true, "country": "FR" }));
    std::fs::write(r.bin().join("sleep"), "0.3").unwrap();
    let real = Arc::new(r.real);
    let (a, b) = (real.clone(), real.clone());
    let t1 = std::thread::spawn(move || a.call("status", json!({})));
    let t2 = std::thread::spawn(move || b.call("status", json!({})));
    assert_eq!(t1.join().unwrap().unwrap()["country"], "FR");
    assert_eq!(t2.join().unwrap().unwrap()["country"], "FR");
}

// ------------------------------------------------------------------------------------------------------------------------ the network page's read

#[tokio::test]
async fn the_network_read_is_the_admins_and_says_not_available_without_a_helper() {
    // no helper: an answer, not a failure
    let t = boxed_with("net-none", Wifi::default());
    let g = t.send("GET", "/api/network", &[], None).await;
    assert_eq!(g.status, StatusCode::OK, "{}", g.text);
    assert_eq!(g.json["available"], false);
    assert_eq!(g.json["reason"]["key"], Unavailable::NoHelper.key());
    // a paired phone is refused, the admin is answered, with no MAC address and nothing cached
    let t = boxed_with("net-sim", Wifi::new(Box::new(super::sim::Sim::new())));
    let admin = t.set_password().await;
    let phone = t.pair(&admin).await;
    assert_eq!(t.send("GET", "/api/network", &[("cookie", &phone)], None).await.status, StatusCode::FORBIDDEN);
    let g = t.as_admin(&admin, "GET", "/api/network", None).await;
    assert_eq!(g.status, StatusCode::OK, "{}", g.text);
    assert_eq!(g.headers["cache-control"], "no-store");
    assert_eq!(g.json["available"], true);
    assert_eq!(g.json["backend"], "sim");
    let names: Vec<&str> = g.json["interfaces"].as_array().unwrap().iter().map(|i| i["name"].as_str().unwrap()).collect();
    assert_eq!(names, vec!["eth0", "wlan0", "ap0"]);
    assert!(!g.text.to_lowercase().contains("mac") && !g.text.contains("aa:bb"), "{}", g.text);
}
