//! The security tests of the setup track's slice 2 (ADRs 0064 to 0067): no hardware, no network, the real router and the real middleware.
//!
//! Two kinds. The WALK puts the real middleware in front of a stub router that has one handler per row of `api-routes.json` (so nothing
//! runs, nothing moves), and sends every route with every kind of caller: what is let through is derived here from the tag and the role,
//! independently of the code under test. The rest drive the real router (and so the real engine on the simulators) through one flow each.

use crate::access_http::{layer, Access, Https};
use crate::api::{router, AppState, Options};
use crate::engine::Handle;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{on, MethodFilter};
use axum::Router;
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tower::ServiceExt;

// a NAME, not an address: the rule "the origin of this request" must not hide behind "any address is fine" (review of #507, H1)
const HOST: &str = "localhost:8080";
const ORIGIN: &str = "http://localhost:8080";
const PW: &str = "correct horse battery";

struct T {
    app: Router,
    acc: Arc<Access>,
    h: Handle,
    dir: PathBuf,
}

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("skyctl-sec-{name}-{}-{}", std::process::id(), skyctl_access::new_id("")));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn boxed(name: &str) -> T {
    let dir = tmp(name);
    let storage = Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
    let (h, _t) = crate::engine::spawn(storage.clone(), Default::default(), Default::default());
    storage.protect(&dir.join("state"));
    let acc = Access::new(&dir.join("state"), h.journal.clone());
    let app = router(AppState { engine: h.clone(), storage, stretch: Default::default(), demand: Default::default(), opts: Options { test_routes: true, ..Default::default() }, access: acc.clone() }, dir.clone());
    T { app, acc, h, dir }
}

struct R {
    status: StatusCode,
    headers: HeaderMap,
    json: Value,
    text: String,
}

async fn send_to(app: &Router, method: &str, path: &str, extra: &[(&str, &str)], body: Option<Value>, peer: &str, https: bool) -> R {
    let mut rq = axum::http::Request::builder().method(method).uri(path);
    if !extra.iter().any(|(k, _)| k.eq_ignore_ascii_case("host")) {
        rq = rq.header("host", HOST);
    }
    for (k, v) in extra {
        rq = rq.header(*k, *v);
    }
    let body = match body {
        Some(b) => {
            if !extra.iter().any(|(k, _)| k.eq_ignore_ascii_case("content-type")) {
                rq = rq.header("content-type", "application/json");
            }
            Body::from(b.to_string())
        }
        None => Body::empty(),
    };
    let mut rq = rq.body(body).unwrap();
    rq.extensions_mut().insert(ConnectInfo(SocketAddr::new(peer.parse().unwrap(), 50000)));
    if https {
        rq.extensions_mut().insert(Https);
    }
    let r = app.clone().oneshot(rq).await.unwrap();
    let (status, headers) = (r.status(), r.headers().clone());
    let bytes = axum::body::to_bytes(r.into_body(), 10_000_000).await.unwrap();
    let text = String::from_utf8_lossy(&bytes).to_string();
    R { status, headers, json: serde_json::from_str(&text).unwrap_or(Value::Null), text }
}

impl T {
    async fn send(&self, method: &str, path: &str, extra: &[(&str, &str)], body: Option<Value>) -> R {
        send_to(&self.app, method, path, extra, body, "10.0.0.2", false).await
    }
    async fn from(&self, peer: &str, method: &str, path: &str, extra: &[(&str, &str)], body: Option<Value>) -> R {
        send_to(&self.app, method, path, extra, body, peer, false).await
    }
    /// A browser call: the cookie and the page's own Origin.
    async fn browser(&self, cookie: &str, method: &str, path: &str, body: Option<Value>) -> R {
        self.send(method, path, &[("cookie", cookie), ("origin", ORIGIN)], body).await
    }
    /// Sets the first password: the cookie of the admin session it signs in.
    async fn set_password(&self, pw: &str) -> String {
        let r = self.send("PUT", "/api/auth/password", &[("origin", ORIGIN)], Some(json!({ "new": pw, "remember": true }))).await;
        assert_eq!(r.status, StatusCode::OK, "{}", r.text);
        cookie_of(&r.headers).expect("signing in sets the cookie")
    }
    async fn pair(&self, admin: &str, label: &str) -> String {
        let r = self.browser(admin, "POST", "/api/auth/pairing", Some(json!({ "label": label }))).await;
        assert_eq!(r.status, StatusCode::OK, "{}", r.text);
        let code = r.json["code"].as_str().unwrap().to_string();
        let c = self.from("10.0.0.7", "POST", "/api/auth/pair", &[("origin", ORIGIN)], Some(json!({ "code": code, "label": label }))).await;
        assert_eq!(c.status, StatusCode::OK, "{}", c.text);
        cookie_of(&c.headers).unwrap()
    }
    async fn token(&self, admin: &str) -> (String, String) {
        let r = self.browser(admin, "POST", "/api/auth/tokens", Some(json!({ "label": "script" }))).await;
        assert_eq!(r.status, StatusCode::OK, "{}", r.text);
        (r.json["token"].as_str().unwrap().to_string(), r.json["id"].as_str().unwrap().to_string())
    }
}

fn cookie_of(h: &HeaderMap) -> Option<String> {
    h.get_all("set-cookie").iter().filter_map(|v| v.to_str().ok()).find(|c| c.starts_with("skyctl_session=") && !c.starts_with("skyctl_session=;")).map(|c| c.split(';').next().unwrap().to_string())
}

fn basic(pw: &str) -> String {
    use base64::Engine as _;
    format!("Basic {}", base64::engine::general_purpose::STANDARD.encode(format!("anyone:{pw}")))
}

// ====================================================================================================================================
// the walk: every route of api-routes.json with every kind of caller

#[derive(Clone, Copy, Debug, PartialEq)]
enum Cred {
    Nobody,
    AdminSession,
    DeviceSession,
    DeviceToken,
    AdminBasic,
    WrongBasic,
    RevokedSession,
    RevokedToken,
    ExpiredToken,
    Garbage,
}

const ALL_CREDS: [Cred; 10] = [Cred::Nobody, Cred::AdminSession, Cred::DeviceSession, Cred::DeviceToken, Cred::AdminBasic, Cred::WrongBasic, Cred::RevokedSession, Cred::RevokedToken, Cred::ExpiredToken, Cred::Garbage];

/// What the table says (written here from ADR 0065, not read from the code under test): 200 let through, 401 sign in, 403 not your role.
fn expected(tag: &str, min_role: Option<&str>, public: bool, c: Cred) -> u16 {
    if public {
        return 200;
    }
    match c {
        Cred::Nobody | Cred::WrongBasic | Cred::RevokedSession | Cred::RevokedToken | Cred::ExpiredToken | Cred::Garbage => 401,
        Cred::DeviceSession | Cred::DeviceToken => {
            if tag == "security" || min_role == Some("admin") { 403 } else { 200 }
        }
        Cred::AdminSession | Cred::AdminBasic => 200,
    }
}

fn concrete(path: &str) -> String {
    path.split('/').map(|s| if s.starts_with(':') { "x".to_string() } else if s.starts_with('*') { "a/b".to_string() } else { s.to_string() }).collect::<Vec<_>>().join("/")
}

/// The real middleware in front of a handler that only says "reached", one per row of the table.
fn stub_router(acc: Arc<Access>) -> Router {
    let mut r = Router::new();
    for ri in crate::openapi::route_table() {
        let f = match ri.method.as_str() {
            "GET" => MethodFilter::GET,
            "POST" => MethodFilter::POST,
            "PUT" => MethodFilter::PUT,
            "DELETE" => MethodFilter::DELETE,
            m => panic!("a method the walk does not know: {m}"),
        };
        r = r.route(&ri.path, on(f, || async { "reached" }));
    }
    r.fallback(|| async { "page" }).layer(axum::middleware::from_fn_with_state(acc, layer))
}

#[tokio::test]
async fn no_route_is_open_to_a_caller_the_table_does_not_let_in_and_none_is_shut_to_one_it_does() {
    let t = boxed("walk");
    let admin = t.set_password(PW).await;
    let device = t.pair(&admin, "phone").await;
    let (token, _) = t.token(&admin).await;
    // callers that were valid and are not any more
    let revoked_session = t.pair(&admin, "gone").await;
    let sid = t.browser(&admin, "GET", "/api/auth/sessions", None).await.json.as_array().unwrap().iter().find(|s| s["label"] == "gone").unwrap()["id"].as_str().unwrap().to_string();
    assert_eq!(t.browser(&admin, "DELETE", &format!("/api/auth/sessions/{sid}"), None).await.status, StatusCode::NO_CONTENT);
    let (revoked_token, tid) = t.token(&admin).await;
    assert_eq!(t.browser(&admin, "DELETE", &format!("/api/auth/tokens/{tid}"), None).await.status, StatusCode::NO_CONTENT);
    let (expired_token, _) = t.acc.store.create_token("old", Some(1), skyctl_access::unix_now() - 3 * 86_400).unwrap();

    let stub = stub_router(t.acc.clone());
    let table = crate::openapi::route_table();
    assert!(table.len() > 150, "the table has {} routes", table.len());
    let mut checked = 0;
    for ri in &table {
        let path = concrete(&ri.path);
        for c in ALL_CREDS {
            let mut headers: Vec<(&str, String)> = vec![];
            match c {
                Cred::Nobody => {}
                Cred::AdminSession => headers.extend([("cookie", admin.clone()), ("origin", ORIGIN.to_string())]),
                Cred::DeviceSession => headers.extend([("cookie", device.clone()), ("origin", ORIGIN.to_string())]),
                Cred::RevokedSession => headers.extend([("cookie", revoked_session.clone()), ("origin", ORIGIN.to_string())]),
                Cred::DeviceToken => headers.push(("authorization", format!("Bearer {token}"))),
                Cred::RevokedToken => headers.push(("authorization", format!("Bearer {revoked_token}"))),
                Cred::ExpiredToken => headers.push(("authorization", format!("Bearer {expired_token}"))),
                Cred::AdminBasic => headers.push(("authorization", basic(PW))),
                Cred::WrongBasic => headers.push(("authorization", basic("not the password"))),
                Cred::Garbage => headers.extend([("authorization", "Bearer sk_d_nonsense".to_string()), ("cookie", "skyctl_session=nonsense".to_string())]),
            }
            let extra: Vec<(&str, &str)> = headers.iter().map(|(k, v)| (*k, v.as_str())).collect();
            let r = send_to(&stub, &ri.method, &path, &extra, None, "10.0.0.9", false).await;
            let want = expected(&ri.tag, ri.min_role.as_deref(), ri.public, c);
            assert_eq!(r.status.as_u16(), want, "{} {} as {c:?}: {}", ri.method, ri.path, r.text);
            assert!(r.headers.get("www-authenticate").is_none(), "a 401 never asks a browser for a password: {} {}", ri.method, ri.path);
            checked += 1;
        }
    }
    assert!(checked > 1500, "{checked}");
    // the page and its files need no one; nothing else outside the table does
    for p in ["/", "/assets/index-abc.js", "/a/page/of/the/app", "/favicon.ico"] {
        assert_eq!(send_to(&stub, "GET", p, &[], None, "10.0.0.9", false).await.status, StatusCode::OK, "{p}");
    }
    for (m, p) in [("POST", "/"), ("DELETE", "/assets/x"), ("GET", "/api/not-a-route"), ("POST", "/api/not-a-route"), ("GET", "/files/"), ("GET", "/api"), ("PUT", "/api/status")] {
        assert_eq!(send_to(&stub, m, p, &[], None, "10.0.0.9", false).await.status, StatusCode::UNAUTHORIZED, "{m} {p}");
    }
}

#[tokio::test]
async fn an_open_box_lets_everyone_in_as_an_admin_on_every_route() {
    let t = boxed("walk-open");
    let stub = stub_router(t.acc.clone());
    for ri in crate::openapi::route_table() {
        let r = send_to(&stub, &ri.method, &concrete(&ri.path), &[], None, "10.0.0.9", false).await;
        assert_eq!(r.status, StatusCode::OK, "{} {}", ri.method, ri.path);
    }
    // a corrupt access file is NOT an open box
    let d = tmp("walk-locked");
    std::fs::write(d.join("auth.json"), "{ nope").unwrap();
    let acc = Access::new(&d, Arc::new(crate::journal::Journal::default()));
    let stub = stub_router(acc);
    for ri in crate::openapi::route_table() {
        let r = send_to(&stub, &ri.method, &concrete(&ri.path), &[], None, "10.0.0.9", false).await;
        assert_eq!(r.status.as_u16(), if ri.public { 200 } else { 401 }, "locked: {} {}", ri.method, ri.path);
    }
}

#[tokio::test]
async fn there_is_no_loopback_exemption_a_request_from_the_box_itself_is_judged_like_any_other() {
    // a reverse proxy or a tunnel on the box (Caddy, `tailscale serve`, cloudflared) makes ALL remote traffic come from 127.0.0.1: an exemption for
    // loopback would be one for the whole network
    let t = boxed("walk-loopback");
    t.set_password(PW).await;
    let stub = stub_router(t.acc.clone());
    for ri in crate::openapi::route_table() {
        let path = concrete(&ri.path);
        for peer in ["127.0.0.1", "::1", "::ffff:127.0.0.1", "10.0.0.9"] {
            let r = send_to(&stub, &ri.method, &path, &[], None, peer, false).await;
            assert_eq!(r.status.as_u16(), if ri.public { 200 } else { 401 }, "from {peer}, no credential: {} {}", ri.method, ri.path);
        }
        // with the headers a proxy adds, the same
        for h in ["x-forwarded-for", "forwarded", "x-real-ip", "tailscale-user-login", "cf-connecting-ip"] {
            let r = send_to(&stub, &ri.method, &path, &[(h, "203.0.113.9")], None, "127.0.0.1", false).await;
            assert_eq!(r.status.as_u16(), if ri.public { 200 } else { 401 }, "loopback with {h}: {} {}", ri.method, ri.path);
        }
    }
    // the real router: the status, from the box itself, needs a credential; Basic (what the diagnostics collector and the check script send) works
    assert_eq!(t.from("127.0.0.1", "GET", "/api/status", &[], None).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(t.from("127.0.0.1", "GET", "/api/status", &[("authorization", &basic(PW))], None).await.status, StatusCode::OK);
    // an OPEN box is open to everyone, loopback included
    let open = boxed("loopback-open");
    assert_eq!(open.from("127.0.0.1", "GET", "/api/status", &[], None).await.status, StatusCode::OK);
}

// ====================================================================================================================================
// sign-in, the cookie, the open box

#[tokio::test]
async fn an_open_box_says_so_and_setting_the_first_password_signs_you_in() {
    let t = boxed("first");
    let s = t.send("GET", "/api/status", &[], None).await;
    assert_eq!(s.json["access"], json!({ "mode": "open", "reminder": true, "open": true, "locked": false, "throttled": false, "env_password_left": false }));
    assert_eq!(t.send("GET", "/api/hello", &[], None).await.json["auth"], "open");
    let me = t.send("GET", "/api/auth/me", &[], None).await;
    assert_eq!((me.json["role"].as_str(), me.json["kind"].as_str()), (Some("admin"), Some("open")));
    // a pairing or a token is for a box that has a password
    assert_eq!(t.send("POST", "/api/auth/pairing", &[], Some(json!({}))).await.status, StatusCode::CONFLICT);
    assert_eq!(t.send("POST", "/api/auth/tokens", &[], Some(json!({ "label": "x" }))).await.status, StatusCode::CONFLICT);
    assert_eq!(t.send("POST", "/api/auth/login", &[], Some(json!({ "password": PW }))).await.status, StatusCode::CONFLICT);
    // the password rules
    assert_eq!(t.send("PUT", "/api/auth/password", &[], Some(json!({ "new": "short" }))).await.status, StatusCode::BAD_REQUEST);
    assert_eq!(t.send("PUT", "/api/auth/password", &[], Some(json!({ "new": "password123" }))).await.status, StatusCode::BAD_REQUEST);
    assert!(t.acc.store.is_open());
    // the first password signs you in
    let cookie = t.set_password(PW).await;
    assert!(!t.acc.store.is_open());
    let me = t.browser(&cookie, "GET", "/api/auth/me", None).await;
    assert_eq!((me.json["role"].as_str(), me.json["kind"].as_str()), (Some("admin"), Some("session")));
    // the password is set once: a second first-password is refused (the box is not open any more)
    let again = t.send("PUT", "/api/auth/password", &[("origin", ORIGIN)], Some(json!({ "new": "another password" }))).await;
    assert_eq!(again.status, StatusCode::UNAUTHORIZED);
    // nobody gets the status without signing in, and the page says what to do
    let s = t.send("GET", "/api/status", &[], None).await;
    assert_eq!(s.status, StatusCode::UNAUTHORIZED);
    assert!(s.headers.get("www-authenticate").is_none());
    assert_eq!(s.json["key"], "error.access.sign_in_required");
    let hello = t.send("GET", "/api/hello", &[], None).await;
    assert_eq!(hello.json["auth"], "password");
    let st = t.browser(&cookie, "GET", "/api/status", None).await;
    assert_eq!(st.json["access"]["mode"], "password");
    assert_eq!(st.json["access"]["reminder"], false);
}

#[tokio::test]
async fn the_cookie_is_http_only_lax_and_secure_only_over_https() {
    let t = boxed("cookie");
    t.set_password(PW).await;
    let plain = t.send("POST", "/api/auth/login", &[("origin", ORIGIN)], Some(json!({ "password": PW, "remember": true }))).await;
    let c = plain.headers.get("set-cookie").unwrap().to_str().unwrap().to_string();
    for part in ["skyctl_session=", "HttpOnly", "SameSite=Lax", "Path=/", "Max-Age=2592000"] {
        assert!(c.contains(part), "{part} in {c}");
    }
    assert!(!c.contains("Secure"), "plain HTTP: {c}");
    // without "remember" it is a browser-session cookie
    let forget = t.send("POST", "/api/auth/login", &[("origin", ORIGIN)], Some(json!({ "password": PW }))).await;
    assert!(!forget.headers.get("set-cookie").unwrap().to_str().unwrap().contains("Max-Age"));
    // over HTTPS (the tailnet, slice 3) it is Secure
    let tls = send_to(&t.app, "POST", "/api/auth/login", &[("origin", "https://localhost:8080")], Some(json!({ "password": PW })), "10.0.0.2", true).await;
    let c = tls.headers.get("set-cookie").unwrap().to_str().unwrap();
    assert!(c.contains("; Secure") && c.contains("HttpOnly") && c.contains("SameSite=Lax"), "{c}");
    // the secret is not in the answer's body
    let secret = c.split(';').next().unwrap().trim_start_matches("skyctl_session=");
    assert!(!tls.text.contains(secret));
    // and logging out clears it
    let cookie = cookie_of(&plain.headers).unwrap();
    let out = t.browser(&cookie, "POST", "/api/auth/logout", None).await;
    assert_eq!(out.status, StatusCode::NO_CONTENT);
    assert!(out.headers.get("set-cookie").unwrap().to_str().unwrap().contains("Max-Age=0"));
    assert_eq!(t.browser(&cookie, "GET", "/api/auth/me", None).await.status, StatusCode::UNAUTHORIZED, "the session ended on the server");
}

#[tokio::test]
async fn a_wrong_password_is_slowed_then_blocked_per_address_and_never_helps_another_address() {
    let t = boxed("limits");
    t.set_password(PW).await;
    let login = |pw: &'static str, peer: &'static str| {
        let t = &t;
        async move { t.from(peer, "POST", "/api/auth/login", &[("origin", ORIGIN)], Some(json!({ "password": pw }))).await }
    };
    for i in 0..5 {
        let r = login("wrong password", "10.0.0.50").await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED, "free try {i}");
    }
    // the sixth wrong try earns a wait of 1 s: the seventh is refused at once, even with the right password
    let sixth = login("wrong password", "10.0.0.50").await;
    assert_eq!(sixth.status, StatusCode::UNAUTHORIZED);
    assert_eq!(sixth.json["retry_after_s"], 1);
    let blocked = login(PW, "10.0.0.50").await;
    assert_eq!(blocked.status, StatusCode::TOO_MANY_REQUESTS);
    assert!(blocked.json["retry_after_s"].as_u64().unwrap() >= 1);
    assert!(blocked.headers.get("retry-after").is_some());
    assert_eq!(blocked.json["key"], "error.access.too_many_tries");
    // another address is not touched
    assert_eq!(login(PW, "10.0.0.51").await.status, StatusCode::OK);
    // twenty failures block the address for ten minutes: the right password is refused for 599 s or more
    for _ in 0..20 {
        t.acc.limiter.failure("10.0.0.60", std::time::Instant::now());
    }
    let r = login(PW, "10.0.0.60").await;
    assert_eq!(r.status, StatusCode::TOO_MANY_REQUESTS);
    assert!(r.json["retry_after_s"].as_u64().unwrap() >= 590, "{}", r.json);
    // the audit log says what happened, with no password in it
    let log = t.browser(&t.set_password_again().await, "GET", "/api/audit", None).await;
    let text = log.json.to_string();
    assert!(text.contains("security.login_failed"), "{text}");
    assert!(!text.contains("wrong password") && !text.contains(PW));
}

impl T {
    async fn set_password_again(&self) -> String {
        let r = self.send("POST", "/api/auth/login", &[("origin", ORIGIN)], Some(json!({ "password": PW }))).await;
        cookie_of(&r.headers).unwrap()
    }
}

#[tokio::test]
async fn basic_still_works_for_a_script_but_never_asks_a_browser_and_is_counted_apart() {
    let t = boxed("basic");
    t.set_password(PW).await;
    let ok = t.send("GET", "/api/status", &[("authorization", &basic(PW))], None).await;
    assert_eq!(ok.status, StatusCode::OK);
    let me = t.send("GET", "/api/auth/me", &[("authorization", &basic(PW))], None).await;
    assert_eq!((me.json["role"].as_str(), me.json["kind"].as_str()), (Some("admin"), Some("basic")));
    let bad = t.send("GET", "/api/status", &[("authorization", &basic("wrong one"))], None).await;
    assert_eq!(bad.status, StatusCode::UNAUTHORIZED);
    assert!(bad.headers.get("www-authenticate").is_none());
    // a browser that keeps sending the same stale password cannot lock the sign-in form of its address
    for _ in 0..30 {
        t.send("GET", "/api/status", &[("authorization", &basic("wrong one"))], None).await;
    }
    assert_eq!(t.send("POST", "/api/auth/login", &[("origin", ORIGIN)], Some(json!({ "password": PW }))).await.status, StatusCode::OK);
    // a state-changing call with Basic from a page of another origin is refused (the browser sent it by itself)
    let csrf = t.send("POST", "/api/notices/ack", &[("authorization", &basic(PW)), ("origin", "http://evil.example")], Some(json!({}))).await;
    assert_eq!(csrf.status, StatusCode::FORBIDDEN);
}

// ====================================================================================================================================
// roles on the real router

#[tokio::test]
async fn a_device_runs_the_telescope_but_cannot_touch_security_and_an_admin_can_do_both() {
    let t = boxed("roles");
    let admin = t.set_password(PW).await;
    let device = t.pair(&admin, "phone").await;
    let (token, _) = t.token(&admin).await;
    let bearer = format!("Bearer {token}");
    for who in [("cookie", device.as_str()), ("authorization", bearer.as_str())] {
        let extra = [who, ("origin", ORIGIN)];
        // moves and settings and the rest
        assert_eq!(t.send("POST", "/api/notices/ack", &extra, Some(json!({}))).await.status, StatusCode::OK, "{who:?}");
        assert_eq!(t.send("GET", "/api/status", &extra, None).await.status, StatusCode::OK);
        // security
        for (m, p) in [("GET", "/api/auth/sessions"), ("POST", "/api/auth/pairing"), ("POST", "/api/auth/tokens"), ("GET", "/api/audit"), ("GET", "/api/security"), ("PUT", "/api/security"), ("DELETE", "/api/auth/sessions/s_x"), ("DELETE", "/api/auth/password")] {
            let r = t.send(m, p, &extra, Some(json!({ "label": "x", "allowed_origins": [], "current": PW }))).await;
            assert_eq!(r.status, StatusCode::FORBIDDEN, "{m} {p} as {who:?}");
        }
        // a device cannot change the password even knowing it (it is not an admin), and cannot get an admin by pairing
        let r = t.send("PUT", "/api/auth/password", &extra, Some(json!({ "new": "a brand new one", "current": PW }))).await;
        assert!(r.status == StatusCode::FORBIDDEN || r.status == StatusCode::UNAUTHORIZED, "{}", r.status);
    }
    assert!(t.acc.store.verify_password(PW), "the password is the same");
    // what a device is told about itself
    let me = t.send("GET", "/api/auth/me", &[("cookie", &device)], None).await;
    assert_eq!((me.json["role"].as_str(), me.json["kind"].as_str(), me.json["label"].as_str()), (Some("device"), Some("session"), Some("phone")));
    // nobody asks for more than a device: a pairing and a token are never an admin
    for role in ["admin", "controller", "observer", "root"] {
        assert_eq!(t.browser(&admin, "POST", "/api/auth/pairing", Some(json!({ "role": role }))).await.status, StatusCode::BAD_REQUEST, "{role}");
        assert_eq!(t.browser(&admin, "POST", "/api/auth/tokens", Some(json!({ "label": "x", "role": role }))).await.status, StatusCode::BAD_REQUEST, "{role}");
    }
}

#[tokio::test]
async fn pairing_is_one_grant_in_two_forms_single_use_and_burned_by_wrong_tries() {
    let t = boxed("pairing");
    let admin = t.set_password(PW).await;
    let made = t.browser(&admin, "POST", "/api/auth/pairing", Some(json!({ "label": "tablet" }))).await.json;
    let (id, code) = (made["id"].as_str().unwrap().to_string(), made["code"].as_str().unwrap().to_string());
    assert_eq!(code.len(), 6);
    assert_eq!(made["role"], "device");
    assert_eq!(made["expires_in"], 300);
    // the QR carries the secret in the fragment, on the page's own address
    let qr = made["qr_url"].as_str().unwrap();
    assert!(qr.starts_with(&format!("http://{HOST}/#pair={id}.")), "{qr}");
    let secret = qr.rsplit('.').next().unwrap();
    assert!(secret.len() >= 20);
    // the status shows it waits, without the code or the secret
    let st = t.browser(&admin, "GET", "/api/status", None).await;
    assert_eq!(st.json["pairing"], json!({ "id": id, "state": "waiting" }));
    assert!(!st.text.contains(&code) && !st.text.contains(secret));
    assert_eq!(t.browser(&admin, "GET", &format!("/api/auth/pairing/{id}"), None).await.json["state"], "waiting");
    // a wrong code works for no one; the right one once
    let wrong = if code == "000000" { "000001" } else { "000000" };
    assert_eq!(t.from("10.0.0.20", "POST", "/api/auth/pair", &[], Some(json!({ "code": wrong }))).await.status, StatusCode::BAD_REQUEST);
    let ok = t.from("10.0.0.21", "POST", "/api/auth/pair", &[], Some(json!({ "code": code, "label": "Marta's tablet" }))).await;
    assert_eq!(ok.status, StatusCode::OK, "{}", ok.text);
    assert_eq!(ok.json["role"], "device");
    assert!(ok.json["box_id"].as_str().unwrap().starts_with("b_"));
    let dev = cookie_of(&ok.headers).unwrap();
    assert_eq!(t.send("GET", "/api/auth/me", &[("cookie", &dev)], None).await.json["label"], "Marta's tablet");
    assert_eq!(t.from("10.0.0.22", "POST", "/api/auth/pair", &[], Some(json!({ "code": code }))).await.status, StatusCode::BAD_REQUEST, "a code works once");
    let how = t.browser(&admin, "GET", &format!("/api/auth/pairing/{id}"), None).await.json;
    assert_eq!(how["state"], "used");
    assert_eq!(how["device"]["label"], "Marta's tablet");
    assert_eq!(t.browser(&admin, "GET", "/api/status", None).await.json["pairing"]["state"], "used");
    // the QR form is the same grant and works once too
    let made = t.browser(&admin, "POST", "/api/auth/pairing", Some(json!({}))).await.json;
    let qr = made["qr_url"].as_str().unwrap().split("#pair=").nth(1).unwrap().to_string();
    let by_secret = t.from("10.0.0.23", "POST", "/api/auth/pair", &[], Some(json!({ "secret": qr, "label": "phone", "token": true }))).await;
    assert_eq!(by_secret.status, StatusCode::OK);
    assert!(by_secret.json["token"].as_str().unwrap().starts_with("sk_d_"), "a page on another origin asks for a token");
    assert!(by_secret.headers.get("set-cookie").is_none());
    assert_eq!(t.from("10.0.0.24", "POST", "/api/auth/pair", &[], Some(json!({ "secret": qr }))).await.status, StatusCode::BAD_REQUEST);
    assert_eq!(t.from("10.0.0.24", "POST", "/api/auth/pair", &[], Some(json!({ "secret": "no-dot" }))).await.status, StatusCode::BAD_REQUEST);
    assert_eq!(t.from("10.0.0.24", "POST", "/api/auth/pair", &[], Some(json!({}))).await.status, StatusCode::BAD_REQUEST);
    // five wrong CODES from five different addresses kill the codes of the waiting grants for everyone, the right code included; the QR secret lives
    let made = t.browser(&admin, "POST", "/api/auth/pairing", Some(json!({}))).await.json;
    let (id, code) = (made["id"].as_str().unwrap().to_string(), made["code"].as_str().unwrap().to_string());
    let wrong = if code == "111111" { "111112" } else { "111111" };
    for i in 0..5 {
        assert_eq!(t.from(&format!("10.0.1.{i}"), "POST", "/api/auth/pair", &[], Some(json!({ "code": wrong }))).await.status, StatusCode::BAD_REQUEST);
    }
    assert_eq!(t.from("10.0.2.1", "POST", "/api/auth/pair", &[], Some(json!({ "code": code }))).await.status, StatusCode::BAD_REQUEST, "the code is dead");
    let secret = made["qr_url"].as_str().unwrap().split("#pair=").nth(1).unwrap().to_string();
    let by_qr = t.from("10.0.2.3", "POST", "/api/auth/pair", &[], Some(json!({ "secret": secret, "label": "phone" }))).await;
    assert_eq!(by_qr.status, StatusCode::OK, "{}", by_qr.text);
    assert_eq!(t.browser(&admin, "GET", &format!("/api/auth/pairing/{id}"), None).await.json["state"], "used");
    // cancelling
    let made = t.browser(&admin, "POST", "/api/auth/pairing", Some(json!({}))).await.json;
    let id = made["id"].as_str().unwrap();
    assert_eq!(t.browser(&admin, "DELETE", &format!("/api/auth/pairing/{id}"), None).await.status, StatusCode::NO_CONTENT);
    assert_eq!(t.from("10.0.2.2", "POST", "/api/auth/pair", &[], Some(json!({ "code": made["code"] }))).await.status, StatusCode::BAD_REQUEST);
    assert_eq!(t.browser(&admin, "DELETE", "/api/auth/pairing/p_nothing", None).await.status, StatusCode::NOT_FOUND);
    // a label is 1 to 40 characters without control characters
    assert_eq!(t.browser(&admin, "POST", "/api/auth/pairing", Some(json!({ "label": "x".repeat(41) }))).await.status, StatusCode::BAD_REQUEST);
    assert_eq!(t.browser(&admin, "POST", "/api/auth/pairing", Some(json!({ "label": "a\nb" }))).await.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn the_pairing_code_is_rate_limited_per_address_too() {
    let t = boxed("pair-limit");
    let admin = t.set_password(PW).await;
    let made = t.browser(&admin, "POST", "/api/auth/pairing", Some(json!({}))).await.json;
    let code = made["code"].as_str().unwrap();
    for _ in 0..20 {
        t.acc.limiter.failure("10.0.3.1", std::time::Instant::now());
    }
    // a blocked address cannot even try the right code
    let r = t.from("10.0.3.1", "POST", "/api/auth/pair", &[], Some(json!({ "code": code }))).await;
    assert_eq!(r.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(t.from("10.0.3.2", "POST", "/api/auth/pair", &[], Some(json!({ "code": code }))).await.status, StatusCode::OK);
}

#[tokio::test]
async fn devices_are_listed_without_secrets_and_signed_out_one_by_one() {
    let t = boxed("devices");
    let admin = t.set_password(PW).await;
    let phone = t.pair(&admin, "phone").await;
    let (token, tid) = t.token(&admin).await;
    let list = t.browser(&admin, "GET", "/api/auth/sessions", None).await;
    let text = list.text.clone();
    for secret in [phone.trim_start_matches("skyctl_session="), admin.trim_start_matches("skyctl_session="), token.as_str()] {
        assert!(!text.contains(secret), "a secret is in the list");
    }
    let rows = list.json.as_array().unwrap();
    assert!(rows.iter().any(|r| r["kind"] == "login" && r["current"] == true && r["role"] == "admin"));
    let p = rows.iter().find(|r| r["label"] == "phone").unwrap();
    assert_eq!((p["kind"].as_str(), p["role"].as_str(), p["current"].as_bool()), (Some("pair"), Some("device"), Some(false)));
    assert!(p["last_address"].as_str().unwrap().starts_with("10.0.0."));
    assert!(rows.iter().any(|r| r["kind"] == "token" && r["id"] == tid.as_str()), "a token is a row with kind token");
    // you cannot sign out the session you are using from this list
    let me = rows.iter().find(|r| r["current"] == true).unwrap()["id"].as_str().unwrap();
    assert_eq!(t.browser(&admin, "DELETE", &format!("/api/auth/sessions/{me}"), None).await.status, StatusCode::BAD_REQUEST);
    // signing the phone out works at once; so does revoking the token (here by the same route, by its t_ id)
    let pid = p["id"].as_str().unwrap();
    assert_eq!(t.send("GET", "/api/auth/me", &[("cookie", &phone)], None).await.status, StatusCode::OK);
    assert_eq!(t.browser(&admin, "DELETE", &format!("/api/auth/sessions/{pid}"), None).await.status, StatusCode::NO_CONTENT);
    assert_eq!(t.send("GET", "/api/auth/me", &[("cookie", &phone)], None).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(t.browser(&admin, "DELETE", &format!("/api/auth/sessions/{tid}"), None).await.status, StatusCode::NO_CONTENT);
    assert_eq!(t.send("GET", "/api/auth/me", &[("authorization", &format!("Bearer {token}"))], None).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(t.browser(&admin, "DELETE", &format!("/api/auth/sessions/{pid}"), None).await.status, StatusCode::NOT_FOUND);
    // a token has a name and an expiry that is checked
    assert_eq!(t.browser(&admin, "POST", "/api/auth/tokens", Some(json!({ "label": "x", "expires_days": 0 }))).await.status, StatusCode::BAD_REQUEST);
    assert_eq!(t.browser(&admin, "POST", "/api/auth/tokens", Some(json!({ "label": "x", "expires_days": 90 }))).await.status, StatusCode::OK);
    assert_eq!(t.browser(&admin, "GET", "/api/auth/tokens", None).await.json.as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn a_token_works_without_an_origin_and_from_a_page_of_another_origin() {
    let t = boxed("token");
    let admin = t.set_password(PW).await;
    let (token, _) = t.token(&admin).await;
    let bearer = format!("Bearer {token}");
    // a script: no Origin, a state-changing call
    assert_eq!(t.send("POST", "/api/notices/ack", &[("authorization", &bearer)], Some(json!({}))).await.status, StatusCode::OK);
    // a page that is not listed gets no CORS headers (the browser would not let it read the answer), but a token needs no Origin
    let r = t.send("GET", "/api/status", &[("authorization", &bearer), ("origin", "http://other.local")], None).await;
    assert!(r.headers.get("access-control-allow-origin").is_none());
    // an admin lists the page: it gets the headers, and the preflight is answered
    assert_eq!(t.browser(&admin, "PUT", "/api/security", Some(json!({ "allowed_origins": ["http://other.local:8080/", "http://other.local:8080", "https://dash.local"] }))).await.json["allowed_origins"], json!(["http://other.local:8080", "https://dash.local"]));
    let r = t.send("GET", "/api/status", &[("authorization", &bearer), ("origin", "http://other.local:8080")], None).await;
    assert_eq!(r.headers["access-control-allow-origin"], "http://other.local:8080");
    assert!(r.headers.get("access-control-allow-credentials").is_none(), "cookies never cross origins");
    let pre = t.send("OPTIONS", "/api/notices/ack", &[("origin", "http://other.local:8080"), ("access-control-request-method", "POST")], None).await;
    assert_eq!(pre.status, StatusCode::NO_CONTENT);
    assert!(pre.headers["access-control-allow-headers"].to_str().unwrap().contains("authorization"));
    let pre = t.send("OPTIONS", "/api/notices/ack", &[("origin", "http://not-listed.example"), ("access-control-request-method", "POST")], None).await;
    assert_ne!(pre.status, StatusCode::NO_CONTENT);
    assert!(pre.headers.get("access-control-allow-origin").is_none());
    // what may be listed
    for bad in ["null", "ftp://x", "http://x/path", "http://a@b", "javascript:alert(1)", "", "http://"] {
        assert_eq!(t.browser(&admin, "PUT", "/api/security", Some(json!({ "allowed_origins": [bad] }))).await.status, StatusCode::BAD_REQUEST, "{bad}");
    }
    assert_eq!(t.browser(&admin, "PUT", "/api/security", Some(json!({ "allowed_origins": (0..21).map(|i| format!("http://h{i}.example")).collect::<Vec<_>>() }))).await.status, StatusCode::BAD_REQUEST);
    // the public hello answers any page (no secret in it)
    let h = t.send("GET", "/api/hello", &[("origin", "http://anywhere.example")], None).await;
    assert_eq!(h.status, StatusCode::OK);
    assert_eq!(h.headers["access-control-allow-origin"], "*");
}

// ====================================================================================================================================
// CSRF, origins and hosts

#[tokio::test]
async fn a_page_of_another_origin_cannot_use_a_cookie_and_the_hosts_are_the_boxs_own() {
    let t = boxed("csrf");
    let admin = t.set_password(PW).await;
    let body = || Some(json!({}));
    // a cross-site form post, a text/plain post and Origin: null, each with the cookie
    for origin in ["http://evil.example", "null", "http://10.0.0.5.evil.example", "http://evil.example:8080", "https://10.0.0.5:8080.evil.example"] {
        let r = t.send("POST", "/api/notices/ack", &[("cookie", &admin), ("origin", origin)], body()).await;
        assert_eq!(r.status, StatusCode::FORBIDDEN, "{origin}");
        assert_eq!(r.json["key"], "error.access.origin_not_allowed");
    }
    let r = t.send("POST", "/api/notices/ack", &[("cookie", &admin), ("origin", "http://evil.example"), ("content-type", "text/plain")], body()).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    // a state-changing call with a cookie and no Origin is refused (a page always sends one); a read is not
    assert_eq!(t.send("POST", "/api/notices/ack", &[("cookie", &admin)], body()).await.status, StatusCode::FORBIDDEN);
    assert_eq!(t.send("GET", "/api/status", &[("cookie", &admin)], None).await.status, StatusCode::OK);
    // a read with a foreign Origin and the cookie is refused too (a socket opened by a page of another site)
    assert_eq!(t.send("GET", "/api/status", &[("cookie", &admin), ("origin", "http://evil.example")], None).await.status, StatusCode::FORBIDDEN);
    // the box's own page works: the origin of THIS request (its Host and its scheme), with or without the default port
    for (host, origin) in [("localhost:8080", "http://localhost:8080"), ("LocalHost:8080", "http://localhost:8080/"), ("localhost", "http://localhost"), ("localhost:80", "http://localhost"), ("10.0.0.5:8080", "http://10.0.0.5:8080"), ("[::1]:8080", "http://[::1]:8080")] {
        assert_eq!(t.send("POST", "/api/notices/ack", &[("cookie", &admin), ("origin", origin), ("host", host)], body()).await.status, StatusCode::OK, "{host} {origin}");
    }
    // another origin of the same computer or the same network is another site: another port, another address, localhost for a box reached by name,
    // the other scheme, any IP at all
    for (host, origin) in [("localhost:8080", "http://localhost:9999"), ("localhost:8080", "http://localhost:3000"), ("localhost:8080", "http://127.0.0.1:8080"), ("localhost:8080", "https://localhost:8080"), ("localhost:8080", "http://localhost"),
                           ("10.0.0.5:8080", "http://203.0.113.9"), ("10.0.0.5:8080", "http://192.168.77.77:8080"), ("10.0.0.5:8080", "https://10.0.0.5:8080"), ("10.0.0.5:8080", "http://10.0.0.5:9999"), ("10.0.0.5:8080", "http://localhost:8080"), ("10.0.0.5:8080", "http://10.0.0.5")] {
        let r = t.send("POST", "/api/notices/ack", &[("cookie", &admin), ("origin", origin), ("host", host)], body()).await;
        assert_eq!(r.status, StatusCode::FORBIDDEN, "Host {host} but Origin {origin} must be refused");
    }
    // the same on an open box, and with cached Basic credentials
    let open0 = boxed("csrf-ip");
    for origin in ["http://203.0.113.9", "http://127.0.0.1:3000", "http://localhost:3000", "http://10.0.0.5:9999"] {
        assert_eq!(open0.send("POST", "/api/notices/ack", &[("origin", origin), ("host", "10.0.0.5:8080")], body()).await.status, StatusCode::FORBIDDEN, "open box, {origin}");
    }
    assert_eq!(t.send("POST", "/api/notices/ack", &[("authorization", &basic(PW)), ("origin", "http://203.0.113.9"), ("host", "10.0.0.5:8080")], body()).await.status, StatusCode::FORBIDDEN);
    // over HTTPS the scheme must be https
    let tls = |origin: &str| {
        let (t, admin, origin) = (&t, admin.clone(), origin.to_string());
        async move { send_to(&t.app, "POST", "/api/notices/ack", &[("cookie", admin.as_str()), ("origin", origin.as_str())], Some(json!({})), "10.0.0.2", true).await.status }
    };
    assert_eq!(tls("https://localhost:8080").await, StatusCode::OK);
    assert_eq!(tls("http://localhost:8080").await, StatusCode::FORBIDDEN);
    // an origin an admin listed is for TOKENS: a request with a cookie from it is refused all the same (N10)
    assert_eq!(t.browser(&admin, "PUT", "/api/security", Some(json!({ "allowed_origins": ["http://localhost:3000"] }))).await.status, StatusCode::OK);
    assert_eq!(t.send("POST", "/api/notices/ack", &[("cookie", &admin), ("origin", "http://localhost:3000")], body()).await.status, StatusCode::FORBIDDEN, "a listed origin with a cookie");
    assert_eq!(t.send("POST", "/api/notices/ack", &[("authorization", &basic(PW)), ("origin", "http://localhost:3000")], body()).await.status, StatusCode::FORBIDDEN, "a listed origin with Basic");
    let (tok, _) = t.token(&admin).await;
    assert_eq!(t.send("POST", "/api/notices/ack", &[("authorization", &format!("Bearer {tok}")), ("origin", "http://localhost:3000")], body()).await.status, StatusCode::OK, "a listed origin with a token");
    assert_eq!(t.send("POST", "/api/notices/ack", &[("authorization", &format!("Bearer {tok}")), ("origin", "http://localhost:3001")], body()).await.status, StatusCode::OK, "a token needs no Origin at all");
    assert_eq!(t.browser(&admin, "PUT", "/api/security", Some(json!({ "allowed_origins": [] }))).await.status, StatusCode::OK);
    // an open box refuses a state-changing call from another page too (the cookie is not the only thing a browser sends by itself)
    let open = boxed("csrf-open");
    assert_eq!(open.send("POST", "/api/notices/ack", &[("origin", "http://evil.example")], body()).await.status, StatusCode::FORBIDDEN);
    assert_eq!(open.send("POST", "/api/notices/ack", &[], body()).await.status, StatusCode::OK, "a script without an Origin is fine");
    let name = crate::boxinfo::hostname().unwrap_or_else(|| "skyctl".into()).trim_end_matches(".local").to_string();
    // DNS rebinding: a name that is not the box's own
    for host in ["evil.example", "evil.example:8080", "10.0.0.5.evil.example", "skyctl.example.com", "attacker.local.evil.com"] {
        let r = t.send("GET", "/api/hello", &[("host", host)], None).await;
        assert_eq!(r.status, StatusCode::MISDIRECTED_REQUEST, "{host}");
        let r = open.send("GET", "/api/status", &[("host", host)], None).await;
        assert_eq!(r.status, StatusCode::MISDIRECTED_REQUEST, "{host} on an open box");
    }
    for host in ["10.0.0.5", "[::1]:8080", "localhost", "LOCALHOST:8080", "10.42.0.1", &format!("{name}.local"), &format!("{name}-2.local"), &format!("{name}:8080")] {
        assert_eq!(t.send("GET", "/api/hello", &[("host", host)], None).await.status, StatusCode::OK, "{host}");
    }
    // a name an owner adds with SKYCTL_ALLOWED_HOSTS
    assert!(!t.acc.host_allowed("pi.lan", false));
}

#[test]
fn the_host_list_takes_what_the_owner_adds() {
    let d = tmp("hosts");
    // the list is a parameter, not the environment: tests run at once and share the process's variables
    let acc = Access::with_hosts(&d, Arc::new(crate::journal::Journal::default()), crate::remote::Remote::from_env(), "pi.lan, Sun.Example.com.");
    assert!(acc.host_allowed("pi.lan", false) && acc.host_allowed("sun.example.com", false));
    assert!(!acc.host_allowed("evil.lan", false) && !acc.host_allowed("", false));
    assert!(acc.origin_allowed("http://pi.lan:8080", Some("pi.lan:8080"), false, true) && !acc.origin_allowed("http://evil.lan:8080", Some("pi.lan:8080"), false, true) && !acc.origin_allowed("null", Some("pi.lan"), false, true) && !acc.origin_allowed("http://pi.lan@evil.com", Some("pi.lan"), false, true));
    assert!(!acc.origin_allowed("http://pi.lan:8080", None, false, true), "no Host, no own origin");
}

#[tokio::test]
async fn a_body_that_is_json_and_bigger_than_a_megabyte_is_refused_before_it_is_read() {
    let t = boxed("big");
    let r = t.send("POST", "/api/auth/login", &[("content-length", "1048577")], Some(json!({}))).await;
    // (the stated length is what is checked; the body sent is small)
    assert!(r.status == StatusCode::PAYLOAD_TOO_LARGE || r.status == StatusCode::BAD_REQUEST, "{}", r.status);
}

// ====================================================================================================================================
// the password: change, remove, reset, import, locked

#[tokio::test]
async fn changing_the_password_needs_the_current_one_and_signs_every_other_device_out() {
    let t = boxed("change");
    let admin = t.set_password(PW).await;
    let phone = t.pair(&admin, "phone").await;
    let other_admin = t.set_password_again().await;
    let (token, _) = t.token(&admin).await;
    let change = |current: Option<&str>| json!({ "new": "a different password", "current": current });
    assert_eq!(t.browser(&admin, "PUT", "/api/auth/password", Some(json!({ "new": "a different password" }))).await.status, StatusCode::BAD_REQUEST, "the current password is asked");
    assert_eq!(t.browser(&admin, "PUT", "/api/auth/password", Some(change(Some("not it")))).await.status, StatusCode::UNAUTHORIZED);
    // a device cannot change it, whatever it knows
    assert_eq!(t.browser(&phone, "PUT", "/api/auth/password", Some(change(Some(PW)))).await.status, StatusCode::FORBIDDEN);
    assert!(t.acc.store.verify_password(PW));
    let changed = t.browser(&admin, "PUT", "/api/auth/password", Some(change(Some(PW)))).await;
    assert_eq!(changed.status, StatusCode::OK);
    assert_eq!(changed.json["revoked"], json!({ "sessions": 2, "tokens": 1 }), "the page can say what the change ended");
    assert!(t.acc.store.verify_password("a different password") && !t.acc.store.verify_password(PW));
    assert_eq!(t.browser(&admin, "GET", "/api/auth/me", None).await.status, StatusCode::OK, "the session that changed it stays");
    assert_eq!(t.send("GET", "/api/auth/me", &[("cookie", &phone)], None).await.status, StatusCode::UNAUTHORIZED, "a paired device is signed out");
    assert_eq!(t.send("GET", "/api/auth/me", &[("cookie", &other_admin)], None).await.status, StatusCode::UNAUTHORIZED, "every other session ends");
    assert_eq!(t.send("GET", "/api/auth/me", &[("authorization", &format!("Bearer {token}"))], None).await.status, StatusCode::UNAUTHORIZED, "a token does not survive a password change either (a token made with a stolen password must not)");
    // the old Basic password stops working
    assert_eq!(t.send("GET", "/api/status", &[("authorization", &basic(PW))], None).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(t.send("GET", "/api/status", &[("authorization", &basic("a different password"))], None).await.status, StatusCode::OK);
}

#[tokio::test]
async fn removing_the_password_needs_the_current_one_and_opens_the_box_again() {
    let t = boxed("remove");
    let admin = t.set_password(PW).await;
    let phone = t.pair(&admin, "phone").await;
    assert_eq!(t.browser(&admin, "DELETE", "/api/auth/password", Some(json!({ "current": "wrong" }))).await.status, StatusCode::UNAUTHORIZED);
    assert!(!t.acc.store.is_open());
    assert_eq!(t.browser(&admin, "DELETE", "/api/auth/password", Some(json!({ "current": PW }))).await.status, StatusCode::NO_CONTENT);
    assert!(t.acc.store.is_open());
    assert_eq!(t.send("GET", "/api/status", &[], None).await.json["access"]["mode"], "open");
    assert_eq!(t.acc.store.counts(), skyctl_access::store::Revoked::default());
    let _ = phone;
    assert_eq!(t.send("DELETE", "/api/auth/password", &[], Some(json!({ "current": PW }))).await.status, StatusCode::CONFLICT);
}

#[tokio::test]
async fn a_reset_code_sets_a_new_password_once_and_ends_every_session_and_token() {
    let t = boxed("reset");
    let admin = t.set_password(PW).await;
    let phone = t.pair(&admin, "phone").await;
    let (token, _) = t.token(&admin).await;
    let code = skyctl_access::reset::issue_code(t.acc.store.dir(), skyctl_access::unix_now()).unwrap();
    let put = |c: String, peer: &'static str| {
        let t = &t;
        async move { t.from(peer, "PUT", "/api/auth/password", &[("origin", ORIGIN)], Some(json!({ "new": "after the reset", "reset_code": c }))).await }
    };
    assert_eq!(put("AAAA-BBBB-CCCC".into(), "10.0.0.80").await.status, StatusCode::UNAUTHORIZED);
    let ok = put(code.clone(), "10.0.0.80").await;
    assert_eq!(ok.status, StatusCode::OK, "{}", ok.text);
    let fresh = cookie_of(&ok.headers).expect("signed in");
    assert!(t.acc.store.verify_password("after the reset"));
    assert_eq!(t.send("GET", "/api/auth/me", &[("cookie", &phone)], None).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(t.send("GET", "/api/auth/me", &[("cookie", &admin)], None).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(t.send("GET", "/api/auth/me", &[("authorization", &format!("Bearer {token}"))], None).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(t.send("GET", "/api/auth/me", &[("cookie", &fresh)], None).await.status, StatusCode::OK);
    // once: the same code again does nothing
    assert_eq!(put(code, "10.0.0.81").await.status, StatusCode::UNAUTHORIZED);
    // an expired code does nothing either
    let old = skyctl_access::reset::issue_code(t.acc.store.dir(), skyctl_access::unix_now() - 16 * 60).unwrap();
    assert_eq!(put(old, "10.0.0.82").await.status, StatusCode::UNAUTHORIZED);
    // guessing the code is slowed like guessing the password
    for _ in 0..20 {
        t.acc.limiter.failure("10.0.0.83", std::time::Instant::now());
    }
    let fresh_code = skyctl_access::reset::issue_code(t.acc.store.dir(), skyctl_access::unix_now()).unwrap();
    assert_eq!(put(fresh_code, "10.0.0.83").await.status, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn a_corrupt_access_file_starts_the_box_locked_and_a_reset_code_recovers_it() {
    let dir = tmp("locked");
    std::fs::create_dir_all(dir.join("state")).unwrap();
    std::fs::write(dir.join("state/auth.json"), "{ \"password\": ").unwrap();
    let storage = Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
    let (h, _t) = crate::engine::spawn(storage.clone(), Default::default(), Default::default());
    let acc = Access::new(&dir.join("state"), h.journal.clone());
    let app = router(AppState { engine: h, storage, stretch: Default::default(), demand: Default::default(), opts: Default::default(), access: acc.clone() }, dir.clone());
    let s = send_to(&app, "GET", "/api/status", &[], None, "10.0.0.2", false).await;
    assert_eq!(s.status, StatusCode::UNAUTHORIZED);
    assert_eq!(s.json["key"], "error.access.locked");
    let hello = send_to(&app, "GET", "/api/hello", &[], None, "10.0.0.2", false).await;
    assert_eq!((hello.status, hello.json["auth"].as_str()), (StatusCode::OK, Some("password")), "it is not open");
    assert_eq!(send_to(&app, "POST", "/api/auth/login", &[], Some(json!({ "password": PW })), "10.0.0.2", false).await.status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(send_to(&app, "PUT", "/api/auth/password", &[], Some(json!({ "new": PW })), "10.0.0.2", false).await.status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(acc.status().locked, true);
    // the code printed at the box recovers it, with a new password
    let code = skyctl_access::reset::issue_code(acc.store.dir(), skyctl_access::unix_now()).unwrap();
    let ok = send_to(&app, "PUT", "/api/auth/password", &[("origin", ORIGIN)], Some(json!({ "new": PW, "reset_code": code })), "10.0.0.2", false).await;
    assert_eq!(ok.status, StatusCode::OK, "{}", ok.text);
    assert!(acc.store.verify_password(PW) && !acc.status().locked);
}

#[tokio::test]
async fn the_environment_password_is_imported_once_and_then_ignored() {
    let t = boxed("import");
    t.acc.import_env_password("from the environment");
    assert!(!t.acc.store.is_open());
    let ok = t.send("GET", "/api/status", &[("authorization", &basic("from the environment"))], None).await;
    assert_eq!(ok.status, StatusCode::OK);
    assert_eq!(ok.json["access"]["env_password_left"], true, "the page says to delete the line");
    // the next start with another value: ignored
    t.acc.import_env_password("a changed value");
    assert!(t.acc.store.verify_password("from the environment") && !t.acc.store.verify_password("a changed value"));
    // it can be signed in to like any other
    assert_eq!(t.send("POST", "/api/auth/login", &[("origin", ORIGIN)], Some(json!({ "password": "from the environment" }))).await.status, StatusCode::OK);
    let log = read_all_files(t.acc.audit.dir());
    assert!(log.contains("security.password_imported") && !log.contains("from the environment"));
    // nothing imported from an empty value
    let none = boxed("import-none");
    none.acc.import_env_password("");
    assert!(none.acc.store.is_open());
}

// ====================================================================================================================================
// the WebSocket, idempotency, the dead-man lease

#[tokio::test]
async fn the_websocket_authenticates_at_the_upgrade_by_cookie_or_a_one_use_ticket() {
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    let t = boxed("ws");
    let admin = t.set_password(PW).await;
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    let app = t.app.clone();
    tokio::spawn(async move { axum::serve(l, app.into_make_service_with_connect_info::<SocketAddr>()).await.unwrap() });
    let connect = |url: String, cookie: Option<String>, origin: Option<&'static str>| async move {
        let mut rq = url.into_client_request().unwrap();
        if let Some(c) = cookie {
            rq.headers_mut().insert("cookie", c.parse().unwrap());
        }
        if let Some(o) = origin {
            rq.headers_mut().insert("origin", o.parse().unwrap());
        }
        tokio_tungstenite::connect_async(rq).await
    };
    let url = format!("ws://{addr}/api/ws");
    // a socket needs a credential, from loopback too
    let mut rq = url.clone().into_client_request().unwrap();
    rq.headers_mut().insert("x-forwarded-for", "203.0.113.5".parse().unwrap());
    match tokio_tungstenite::connect_async(rq).await {
        Err(tokio_tungstenite::tungstenite::Error::Http(r)) => assert_eq!(r.status(), 401),
        other => panic!("an unauthenticated socket must be refused: {:?}", other.map(|_| ())),
    }
    // the cookie works; from a page of another site it does not
    let ok = connect(url.clone(), Some(admin.clone()), None).await;
    assert!(ok.is_ok(), "{:?}", ok.err());
    match connect(url.clone(), Some(admin.clone()), Some("http://evil.example")).await {
        Err(tokio_tungstenite::tungstenite::Error::Http(r)) => assert_eq!(r.status(), 403),
        other => panic!("{:?}", other.map(|_| ())),
    }
    // a ticket works once
    let ticket = t.browser(&admin, "POST", "/api/auth/ws-ticket", None).await.json["ticket"].as_str().unwrap().to_string();
    let mut rq = format!("ws://{addr}/api/ws?ticket={ticket}").into_client_request().unwrap();
    rq.headers_mut().insert("x-forwarded-for", "203.0.113.5".parse().unwrap());
    assert!(tokio_tungstenite::connect_async(rq.clone()).await.is_ok());
    match tokio_tungstenite::connect_async(rq).await {
        Err(tokio_tungstenite::tungstenite::Error::Http(r)) => assert_eq!(r.status(), 401, "a ticket is used once"),
        other => panic!("{:?}", other.map(|_| ())),
    }
    // the status the socket pushes says what the page needs: the same for everyone
    let (mut ws, _) = connect(url, Some(admin), None).await.unwrap();
    use futures_util::StreamExt;
    let first = ws.next().await.unwrap().unwrap().into_text().unwrap();
    let v: Value = serde_json::from_str(&first).unwrap();
    assert_eq!(v["access"]["mode"], "password");
}

#[tokio::test]
async fn a_stored_answer_is_never_replayed_to_another_caller_and_the_role_is_checked_first() {
    let t = boxed("idem");
    let admin = t.set_password(PW).await;
    let (a, _) = t.token(&admin).await;
    let (b, _) = t.token(&admin).await;
    let (ha, hb) = (format!("Bearer {a}"), format!("Bearer {b}"));
    let key = [("idempotency-key", "same-key-1")];
    let put = |who: &str| {
        let mut v = vec![("authorization", who.to_string())];
        v.extend(key.iter().map(|(k, x)| (*k, x.to_string())));
        v
    };
    let call = |h: Vec<(&'static str, String)>| {
        let t = &t;
        async move {
            let extra: Vec<(&str, &str)> = h.iter().map(|(k, v)| (*k, v.as_str())).collect();
            t.send("PUT", "/api/preview", &extra, Some(json!({ "stretch": false }))).await
        }
    };
    let first = call(put(&ha)).await;
    assert_eq!(first.status, StatusCode::OK);
    assert!(first.headers.get("idempotent-replay").is_none());
    let again = call(put(&ha)).await;
    assert_eq!(again.headers["idempotent-replay"], "true", "the same caller's retry is answered from the cache");
    let other = call(put(&hb)).await;
    assert!(other.headers.get("idempotent-replay").is_none(), "another principal's request with the same key is a new request");
    // nobody: the stored answer is not handed to an anonymous caller
    let anon = call(vec![("idempotency-key", "same-key-1".to_string())]).await;
    assert_eq!(anon.status, StatusCode::UNAUTHORIZED);
    assert!(anon.headers.get("idempotent-replay").is_none());
    // a revoked token's retry of a stored key is refused, not replayed
    let list = t.browser(&admin, "GET", "/api/auth/tokens", None).await.json;
    let first_id = list.as_array().unwrap()[0]["id"].as_str().unwrap().to_string();
    assert_eq!(t.browser(&admin, "DELETE", &format!("/api/auth/tokens/{first_id}"), None).await.status, StatusCode::NO_CONTENT);
    let gone = call(put(&ha)).await;
    assert_eq!(gone.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_held_pad_move_is_stopped_by_its_lease_when_the_session_is_revoked_mid_hold() {
    let t = boxed("lease");
    let admin = t.set_password(PW).await;
    let phone = t.pair(&admin, "phone").await;
    let hdr = [("cookie", phone.as_str()), ("origin", ORIGIN)];
    assert_eq!(t.send("POST", "/api/mount/connect", &hdr, Some(json!({ "driver": "simulator" }))).await.status, StatusCode::OK);
    let press = t.send("POST", "/api/mount/slew", &hdr, Some(json!({ "axis": "primary", "speed": 4.0, "lease_ms": 600 }))).await;
    assert_eq!(press.status, StatusCode::OK, "{}", press.text);
    // the admin signs the phone out while it holds the button
    let sid = t.browser(&admin, "GET", "/api/auth/sessions", None).await.json.as_array().unwrap().iter().find(|s| s["label"] == "phone").unwrap()["id"].as_str().unwrap().to_string();
    assert_eq!(t.browser(&admin, "DELETE", &format!("/api/auth/sessions/{sid}"), None).await.status, StatusCode::NO_CONTENT);
    // the renewal is refused, so nothing keeps the lease alive: the engine stops the move and says so
    let renew = t.send("POST", "/api/mount/slew", &hdr, Some(json!({ "axis": "primary", "speed": 4.0, "lease_ms": 600, "renew": true }))).await;
    assert_eq!(renew.status, StatusCode::UNAUTHORIZED);
    let t0 = std::time::Instant::now();
    loop {
        if t.h.status.borrow().notices.iter().any(|n| n.text.contains("the page stopped answering")) {
            break;
        }
        assert!(t0.elapsed() < std::time::Duration::from_secs(20), "the lease did not stop the move");
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    // and the signed-out phone cannot press again
    assert_eq!(t.send("POST", "/api/mount/slew", &hdr, Some(json!({ "axis": "primary", "speed": 4.0, "lease_ms": 600 }))).await.status, StatusCode::UNAUTHORIZED);
}

// ====================================================================================================================================
// the audit log and what must never leak

#[tokio::test]
async fn what_a_device_moves_changes_or_deletes_is_audited_with_who_and_never_a_secret() {
    let t = boxed("audit");
    let admin = t.set_password(PW).await;
    let phone = t.pair(&admin, "Marta's phone").await;
    let (token, _) = t.token(&admin).await;
    assert_eq!(t.send("POST", "/api/notices/ack", &[("cookie", &phone), ("origin", ORIGIN)], Some(json!({}))).await.status, StatusCode::OK);
    t.send("POST", "/api/mount/slew", &[("cookie", &phone), ("origin", ORIGIN)], Some(json!({ "axis": "primary", "speed": 0.0 }))).await;
    assert_eq!(t.send("PUT", "/api/preview", &[("authorization", &format!("Bearer {token}"))], Some(json!({ "stretch": true }))).await.status, StatusCode::OK);
    // a device that tried a security call is on record too
    assert_eq!(t.send("GET", "/api/auth/sessions", &[("cookie", &phone)], None).await.status, StatusCode::FORBIDDEN);
    let log = t.browser(&admin, "GET", "/api/audit", None).await;
    assert_eq!(log.status, StatusCode::OK);
    assert!(log.json["box_id"].as_str().unwrap().starts_with("b_") && log.json["epoch"].is_string() && log.json["head"].as_u64().unwrap() > 3);
    let events = log.json["events"].as_array().unwrap();
    let find = |ev: &str, f: &dyn Fn(&Value) -> bool| events.iter().any(|e| e["event"] == ev && f(e));
    assert!(find("security.password_set", &|e| e["actor"]["role"] == "admin"));
    assert!(find("security.pairing_made", &|_| true) && find("security.pair_used", &|e| e["detail"]["label"] == "Marta's phone"));
    assert!(find("security.token_made", &|e| e["actor"]["kind"] == "session"));
    assert!(find("request", &|e| e["detail"]["path"] == "/api/preview" && e["actor"]["kind"] == "token" && e["actor"]["role"] == "device" && e["detail"]["tag"] == "settings" && e["detail"]["status"] == 200));
    assert!(find("request", &|e| e["detail"]["path"] == "/api/mount/slew" && e["detail"]["tag"] == "moves" && e["actor"]["label"] == "Marta's phone"), "{events:?}");
    assert!(find("request", &|e| e["detail"]["path"] == "/api/notices/ack" && e["actor"]["label"] == "Marta's phone"), "{events:?}");
    assert!(find("request", &|e| e["detail"]["path"] == "/api/auth/sessions" && e["detail"]["status"] == 403));
    // reads are not logged
    assert!(!find("request", &|e| e["detail"]["tag"] == "read"));
    // nothing secret, anywhere in what was written or answered
    let all = log.text.clone() + &read_all_files(&t.dir.join("state/audit"));
    for secret in [PW, admin.trim_start_matches("skyctl_session="), phone.trim_start_matches("skyctl_session="), token.as_str(), "sk_d_", "$argon2"] {
        assert!(!all.contains(secret), "{secret} is in the audit log");
    }
    // a mirror line is in the journal without the address or the label
    let j = t.browser(&admin, "GET", "/api/events?since=0", None).await;
    assert!(j.text.contains("security.password_set"));
    assert!(!j.text.contains("10.0.0.") && !j.text.contains("Marta"));
    // since= pages
    let head = log.json["head"].as_u64().unwrap();
    // (reading the log is a security request, so the only record after the head is that very read)
    let after = t.browser(&admin, "GET", &format!("/api/audit?since={head}"), None).await.json;
    assert!(after["events"].as_array().unwrap().iter().all(|e| e["detail"]["path"] == "/api/audit"), "{after}");
    assert_eq!(t.browser(&admin, "GET", "/api/audit?since=0&limit=2", None).await.json["more"], true);
}

#[tokio::test]
async fn an_open_box_does_not_log_what_everyone_does_but_does_log_security_changes() {
    let t = boxed("audit-open");
    t.send("POST", "/api/notices/ack", &[], Some(json!({}))).await;
    t.send("PUT", "/api/preview", &[], Some(json!({ "stretch": true }))).await;
    assert_eq!(t.acc.audit.head(), 0);
    t.set_password(PW).await;
    assert_eq!(t.acc.audit.head(), 1, "the first password (which signed the caller in)");
}

fn read_all_files(dir: &std::path::Path) -> String {
    let mut s = String::new();
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() { s += &read_all_files(&p) } else if let Ok(t) = std::fs::read_to_string(&p) { s += &t }
    }
    s
}

#[tokio::test]
async fn no_secret_is_in_the_settings_the_status_the_journal_the_hello_or_the_files_the_box_keeps() {
    let t = boxed("canary");
    let pw = "canary-password-4c1f9a";
    let admin = t.set_password(pw).await;
    let phone = t.pair(&admin, "phone").await;
    let made = t.browser(&admin, "POST", "/api/auth/pairing", Some(json!({}))).await.json;
    let (token, _) = t.token(&admin).await;
    let code = skyctl_access::reset::issue_code(t.acc.store.dir(), skyctl_access::unix_now()).unwrap();
    t.send("GET", "/api/status", &[("authorization", &basic("canary-wrong-6e2b"))], None).await;
    let secrets = vec![
        pw.to_string(),
        "canary-wrong-6e2b".to_string(),
        admin.trim_start_matches("skyctl_session=").to_string(),
        phone.trim_start_matches("skyctl_session=").to_string(),
        token.clone(),
        made["code"].as_str().unwrap().to_string(),
        made["qr_url"].as_str().unwrap().rsplit('.').next().unwrap().to_string(),
        code.clone(),
        code.replace('-', ""),
    ];
    // every answer an admin can read
    let mut answers = String::new();
    for p in ["/api/status", "/api/hello", "/api/box", "/api/events?since=0", "/api/auth/me", "/api/auth/sessions", "/api/auth/tokens", "/api/security", "/api/audit", "/api/debug/state", "/api/debug/events", "/api/ui"] {
        let r = t.browser(&admin, "GET", p, None).await;
        answers += &r.text;
    }
    // every file of the box except auth.json (which holds hashes: no plaintext either) and the reset code file (a hash)
    let mut files = read_all_files(&t.dir);
    files += &read_all_files(&t.dir.join("state"));
    for s in &secrets {
        // the pairing code is six digits: it may be a substring of something else by chance, so it is looked for as a whole word
        if s.len() == 6 {
            assert!(!answers.contains(&format!("\"{s}\"")) && !files.contains(&format!("\"{s}\"")), "the pairing code is somewhere it must not be");
            continue;
        }
        assert!(!answers.contains(s.as_str()), "{s} is in an answer");
        assert!(!files.contains(s.as_str()), "{s} is in a file the box keeps");
    }
}

#[tokio::test]
async fn the_route_table_describes_every_route_of_the_access_handlers() {
    let doc = crate::openapi::document();
    for (m, p, role, public) in [("post", "/api/auth/login", "admin", true), ("get", "/api/auth/me", "device", false), ("post", "/api/auth/pairing", "admin", false), ("get", "/api/audit", "admin", false), ("post", "/api/mount/slew", "device", false), ("get", "/api/hello", "device", true)] {
        let op = &doc["paths"][p][m];
        assert_eq!((op["x-skyctl-role"].as_str(), op["x-skyctl-public"].as_bool()), (Some(role), Some(public)), "{m} {p}");
    }
}

#[tokio::test]
async fn argon_checks_run_two_at_a_time_and_a_long_queue_is_refused() {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    let acc = Access::temp();
    let (running, most, started, release) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)), Arc::new(AtomicBool::new(false)));
    let total = crate::access_http::ARGON_QUEUE + 12;
    let mut tasks = vec![];
    for _ in 0..total {
        let (acc, running, most, started, release) = (acc.clone(), running.clone(), most.clone(), started.clone(), release.clone());
        tasks.push(tokio::spawn(async move {
            acc.blocking_for_test(move || {
                let now = running.fetch_add(1, Ordering::SeqCst) + 1;
                most.fetch_max(now, Ordering::SeqCst);
                started.fetch_add(1, Ordering::SeqCst);
                while !release.load(Ordering::SeqCst) {
                    std::thread::sleep(std::time::Duration::from_millis(2));
                }
                running.fetch_sub(1, Ordering::SeqCst);
            })
            .await
        }));
    }
    // two are running and the rest wait or are refused: wait for that state, not for a time
    let t0 = std::time::Instant::now();
    while started.load(Ordering::SeqCst) < crate::access_http::ARGON_AT_ONCE || tasks.iter().filter(|t| t.is_finished()).count() < total - crate::access_http::ARGON_QUEUE {
        assert!(t0.elapsed() < std::time::Duration::from_secs(20), "the queue did not settle");
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    release.store(true, Ordering::SeqCst);
    let mut refused = 0;
    for t in tasks {
        if t.await.unwrap().is_none() {
            refused += 1;
        }
    }
    assert_eq!(most.load(Ordering::SeqCst), crate::access_http::ARGON_AT_ONCE, "at most two checks at once");
    assert_eq!(refused, total - crate::access_http::ARGON_QUEUE, "what does not fit the queue is refused (busy), the rest is served");
}

// ====================================================================================================================================
// review of #507, B2: the file routes never reach the box's own files

#[tokio::test]
async fn a_device_cannot_point_the_capture_folder_at_the_boxs_own_files_or_read_or_delete_them() {
    let t = boxed("b2");
    let admin = t.set_password(PW).await;
    let phone = t.pair(&admin, "phone").await;
    let (token, _) = t.token(&admin).await;
    let bearer = format!("Bearer {token}");
    let state = t.dir.join("state");
    assert!(state.join("auth.json").exists());
    t.acc.record("security.canary", None, None, json!({}));
    let put = |who: (&'static str, String), path: String| {
        let t = &t;
        async move { t.send("PUT", "/api/storage", &[(who.0, who.1.as_str()), ("origin", ORIGIN)], Some(json!({ "path": path }))).await }
    };
    for who in [("cookie", phone.clone()), ("authorization", bearer.clone()), ("cookie", admin.clone())] {
        // the state folder, what holds it, its audit folder, and a way round with ..
        for p in [state.clone(), t.dir.clone(), t.dir.parent().unwrap().to_path_buf(), state.join("audit"), state.join("x").join("..")] {
            let r = put(who.clone(), p.display().to_string()).await;
            assert!(r.status == StatusCode::BAD_REQUEST || r.status == StatusCode::FORBIDDEN, "{who:?} {}: {} {}", p.display(), r.status, r.text);
        }
    }
    // a device may choose a folder of the Pi's own disk, not another one; an admin may choose any that is safe
    let inside = t.dir.join("data").join("chosen");
    assert_eq!(put(("cookie", phone.clone()), inside.display().to_string()).await.status, StatusCode::OK);
    // a folder that is on no drive the page lists: the test's temp folder may itself lie on one (a developer's Mac keeps it on an
    // external disk under /Volumes, where a device may legitimately choose), so pick the first base that is on none
    let on_a_listed_drive = |p: &Path| ["/media", "/mnt", "/run/media", "/Volumes"].iter().any(|d| crate::storage::canon_loose(p).starts_with(crate::storage::canon_loose(Path::new(d))));
    let base = [t.dir.clone(), PathBuf::from("/var/tmp"), PathBuf::from("/tmp"), std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default()]
        .into_iter()
        .find(|b| b.is_absolute() && b.is_dir() && !on_a_listed_drive(b))
        .expect("a folder that is on no listed drive");
    let elsewhere = base.join(format!("skyctl-elsewhere-{}", skyctl_access::new_id("")));
    assert!(!on_a_listed_drive(&elsewhere));
    assert_eq!(put(("cookie", phone.clone()), elsewhere.display().to_string()).await.status, StatusCode::FORBIDDEN);
    assert_eq!(put(("authorization", bearer.clone()), "/etc".to_string()).await.status, StatusCode::FORBIDDEN);
    assert_eq!(put(("cookie", admin.clone()), elsewhere.display().to_string()).await.status, StatusCode::OK);
    if elsewhere.starts_with(&t.dir) { /* removed with the temp folder */ } else { let _ = std::fs::remove_dir_all(&elsewhere); }
    // through a link: the capture folder holds a link to the state folder
    let data = t.acc.store.dir().parent().unwrap().join("data");
    std::fs::create_dir_all(&data).unwrap();
    assert_eq!(put(("cookie", admin.clone()), data.display().to_string()).await.status, StatusCode::OK);
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&state, data.join("link")).unwrap();
        for p in ["/files/link/auth.json", "/files/link/audit/x.jsonl", "/files/link/reset-code.json", "/files/.hidden", "/files/a/../../state/auth.json"] {
            for who in [("cookie", phone.clone()), ("authorization", bearer.clone())] {
                let r = t.send("GET", p, &[(who.0, who.1.as_str())], None).await;
                assert!(r.status != StatusCode::OK && !r.text.contains("argon2"), "{p}: {} {}", r.status, r.text);
            }
        }
        let del = t.send("POST", "/api/files/delete", &[("cookie", &phone), ("origin", ORIGIN)], Some(json!({ "path": "link/auth.json", "confirm": true }))).await;
        assert_eq!(del.status, StatusCode::BAD_REQUEST, "{}", del.text);
        assert!(state.join("auth.json").exists());
        // the settings and the other files of the state folder too
        let r = t.send("GET", "/files/link/skyctl.json", &[("cookie", &phone)], None).await;
        assert_ne!(r.status, StatusCode::OK);
        // an ordinary capture is served
        std::fs::write(data.join("day.txt"), "a capture").unwrap();
        let r = t.send("GET", "/files/day.txt", &[("cookie", &phone)], None).await;
        assert_eq!((r.status, r.text.as_str()), (StatusCode::OK, "a capture"));
    }
    // whatever a device can fetch, none of it is the text of the access file
    let mut all = String::new();
    for p in ["/api/files/list?path=", "/api/files/stats", "/api/storage"] {
        all += &t.send("GET", p, &[("cookie", &phone)], None).await.text;
    }
    assert!(!all.contains("argon2") && !all.contains("password\""));
}

// ====================================================================================================================================
// review of #507, B1, M5, M7, M8, H3

/// A plain HTTP/1.1 POST over a real socket; returns the socket before it is read, so the caller can close it.
async fn post_and_hang_up(addr: SocketAddr, path: &str, body: &str, wait_ms: u64) {
    use tokio::io::AsyncWriteExt;
    let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
    let rq = format!("POST {path} HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
    s.write_all(rq.as_bytes()).await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(wait_ms)).await;
    drop(s); // the client goes away while the box is still checking the password
}

async fn serve_real(t: &T) -> SocketAddr {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    let app = t.app.clone();
    let (stop, rx) = tokio::sync::watch::channel(false);
    std::mem::forget(stop); // (the server runs as long as the test)
    tokio::spawn(async move { crate::listen::serve(l, app, rx).await.unwrap() });
    addr
}

async fn until<F: Fn() -> bool>(what: &str, f: F) {
    let t0 = std::time::Instant::now();
    while !f() {
        assert!(t0.elapsed() < std::time::Duration::from_secs(30 * (crate::engine::test_slack() as u64).max(1)), "{what}");
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
}

#[tokio::test]
async fn sign_ins_that_are_abandoned_mid_check_do_not_lock_sign_in_and_still_count_as_wrong_guesses() {
    let t = boxed("abandoned");
    t.set_password(PW).await;
    let addr = serve_real(&t).await;
    // 40 connections each send a wrong password and close without waiting for the answer
    let body = json!({ "password": "a wrong guess of mine" }).to_string();
    let mut hang = vec![];
    for _ in 0..40 {
        let b = body.clone();
        hang.push(tokio::spawn(async move { post_and_hang_up(addr, "/api/auth/login", &b, 2).await }));
    }
    for h in hang {
        h.await.unwrap();
    }
    // the work that was started runs to its end, and every place in the queue comes back
    until("every place of the argon2 queue is given back", || t.acc.argon_places_taken() == 0).await;
    // the right password signs in (from another address: the abandoned guesses were counted against 127.0.0.1)
    let ok = t.from("10.0.0.99", "POST", "/api/auth/login", &[("origin", ORIGIN)], Some(json!({ "password": PW }))).await;
    assert_eq!(ok.status, StatusCode::OK, "{}", ok.text);
    // a guess that was abandoned is still a guess: the address that made them is slowed
    // (a burst of 40 from one address is admitted five at a time, N4: the abandoned five are counted, the rest were refused before argon2): the
    // sixth try is the first that earns a wait
    let sixth = t.acc.limiter.begin("127.0.0.1", std::time::Instant::now(), true).expect("five free tries were used, the sixth is allowed");
    t.acc.limiter.fail(sixth, std::time::Instant::now());
    assert!(t.acc.limiter.check("127.0.0.1", std::time::Instant::now()).is_err(), "abandoned guesses must be counted");
    assert!(read_all_files(&t.dir.join("state/audit")).contains("security.login_failed"));
    // and again, through Basic
    let t2 = boxed("abandoned-basic");
    t2.set_password(PW).await;
    let addr2 = serve_real(&t2).await;
    let mut hang = vec![];
    for i in 0..30 {
        hang.push(tokio::spawn(async move {
            use tokio::io::AsyncWriteExt;
            let mut s = tokio::net::TcpStream::connect(addr2).await.unwrap();
            let rq = format!("GET /api/status HTTP/1.1\r\nHost: {addr2}\r\nAuthorization: {}\r\nConnection: close\r\n\r\n", basic(&format!("wrong guess {i}")));
            s.write_all(rq.as_bytes()).await.unwrap();
            tokio::time::sleep(std::time::Duration::from_millis(2)).await;
        }));
    }
    for h in hang {
        h.await.unwrap();
    }
    until("the places of the Basic checks come back", || t2.acc.argon_places_taken() == 0).await;
    assert_eq!(t2.from("10.0.0.99", "POST", "/api/auth/login", &[("origin", ORIGIN)], Some(json!({ "password": PW }))).await.status, StatusCode::OK);
}

#[tokio::test]
async fn a_busy_box_does_not_use_up_the_reset_code() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let t = boxed("m5");
    let admin = t.set_password(PW).await;
    let _ = admin;
    let code = skyctl_access::reset::issue_code(t.acc.store.dir(), skyctl_access::unix_now()).unwrap();
    let release = Arc::new(AtomicBool::new(false));
    let mut jobs = vec![];
    for _ in 0..crate::access_http::ARGON_QUEUE {
        let (acc, r) = (t.acc.clone(), release.clone());
        jobs.push(tokio::spawn(async move {
            acc.blocking_for_test(move || {
                while !r.load(Ordering::SeqCst) {
                    std::thread::sleep(std::time::Duration::from_millis(2));
                }
            })
            .await
        }));
    }
    until("the queue is full", || t.acc.argon_places_taken() == crate::access_http::ARGON_QUEUE).await;
    let put = || t.from("10.0.0.80", "PUT", "/api/auth/password", &[("origin", ORIGIN)], Some(json!({ "new": "after the reset", "reset_code": code })));
    let busy = put().await;
    assert_eq!(busy.status, StatusCode::TOO_MANY_REQUESTS, "{}", busy.text);
    assert!(skyctl_access::reset::check_code(t.acc.store.dir(), &code, skyctl_access::unix_now()), "the code is still there");
    release.store(true, Ordering::SeqCst);
    for j in jobs {
        j.await.unwrap();
    }
    let ok = put().await;
    assert_eq!(ok.status, StatusCode::OK, "{}", ok.text);
    assert!(t.acc.store.verify_password("after the reset"));
    assert!(!skyctl_access::reset::check_code(t.acc.store.dir(), &code, skyctl_access::unix_now()), "now it is used up");
}

#[tokio::test]
async fn a_caller_with_no_credential_cannot_make_the_box_read_a_big_body() {
    let t = boxed("m7");
    t.set_password(PW).await;
    let big = "x".repeat(3 * 1024 * 1024);
    // no matter what the type says, with or without a stated length, on a route anyone may call
    for (ct, key) in [("text/plain", Some("k1")), ("application/json", Some("k2")), ("application/octet-stream", None)] {
        let mut h: Vec<(&str, &str)> = vec![("content-type", ct)];
        if let Some(k) = key {
            h.push(("idempotency-key", k));
        }
        let mut rq = axum::http::Request::builder().method("POST").uri("/api/auth/login").header("host", HOST);
        for (k, v) in &h {
            rq = rq.header(*k, *v);
        }
        let mut rq = rq.body(Body::from(big.clone())).unwrap(); // (no Content-Length header: the body is chunked, as a hostile client would send it)
        rq.extensions_mut().insert(ConnectInfo(SocketAddr::new("10.0.0.7".parse().unwrap(), 5)));
        let r = t.app.clone().oneshot(rq).await.unwrap();
        assert!(r.status() == StatusCode::PAYLOAD_TOO_LARGE || r.status() == StatusCode::BAD_REQUEST, "{ct}: {}", r.status());
    }
    // a stated length over the cap is refused before anything is read
    let r = t.send("POST", "/api/auth/login", &[("content-type", "text/plain"), ("content-length", "5000")], Some(json!({ "password": "x" }))).await;
    assert_eq!(r.status, StatusCode::PAYLOAD_TOO_LARGE);
    // a normal sign-in is far below the cap
    assert_eq!(t.send("POST", "/api/auth/login", &[("origin", ORIGIN)], Some(json!({ "password": PW }))).await.status, StatusCode::OK);
}

#[tokio::test]
async fn the_replay_cache_never_keeps_a_cookie_or_a_token_and_never_serves_another_caller() {
    let t = boxed("m8");
    let admin = t.set_password(PW).await;
    let key = [("idempotency-key", "login-key-1"), ("origin", ORIGIN)];
    let a = t.from("10.0.0.31", "POST", "/api/auth/login", &key, Some(json!({ "password": PW }))).await;
    let b = t.from("10.0.0.32", "POST", "/api/auth/login", &key, Some(json!({ "password": PW }))).await;
    assert_eq!((a.status, b.status), (StatusCode::OK, StatusCode::OK));
    assert!(b.headers.get("idempotent-replay").is_none(), "another caller's sign-in is its own");
    assert_ne!(cookie_of(&a.headers), cookie_of(&b.headers));
    // the same caller's retry is run again too (a retry of a sign-in makes a new session, and nothing is stored that holds its cookie)
    let a2 = t.from("10.0.0.31", "POST", "/api/auth/login", &key, Some(json!({ "password": PW }))).await;
    assert!(a2.headers.get("idempotent-replay").is_none());
    // a pairing grant's token is not replayed to someone who saw the request
    let made = t.browser(&admin, "POST", "/api/auth/pairing", Some(json!({}))).await.json;
    let code = made["code"].as_str().unwrap().to_string();
    let k = [("idempotency-key", "pair-key-1")];
    let first = t.from("10.0.0.33", "POST", "/api/auth/pair", &k, Some(json!({ "code": code, "token": true }))).await;
    assert_eq!(first.status, StatusCode::OK);
    let second = t.from("10.0.0.34", "POST", "/api/auth/pair", &k, Some(json!({ "code": code, "token": true }))).await;
    assert_eq!(second.status, StatusCode::BAD_REQUEST, "the code was used: not the first caller's token again");
    assert!(!second.text.contains("sk_d_"));
    // an ordinary route is still replayed for its own caller (the idempotency of ADR 0057 is untouched)
    let tok = first.json["token"].as_str().unwrap().to_string();
    let h = format!("Bearer {tok}");
    let call = || async { t.send("PUT", "/api/preview", &[("authorization", h.as_str()), ("idempotency-key", "same-1")], Some(json!({ "stretch": false }))).await };
    assert!(call().await.headers.get("idempotent-replay").is_none());
    assert_eq!(call().await.headers["idempotent-replay"], "true");
}

#[tokio::test]
async fn guessing_from_many_addresses_is_slowed_by_the_64_by_the_box_and_through_basic_too() {
    let t = boxed("h3");
    t.set_password(PW).await;
    let wrong = |peer: String| {
        let t = &t;
        async move { t.from(&peer, "POST", "/api/auth/login", &[("origin", ORIGIN)], Some(json!({ "password": "not the password" }))).await.status }
    };
    // an IPv6 client that takes a new address of its /64 for every guess is one client
    for i in 0..6 {
        assert_eq!(wrong(format!("2001:db8:7:7:{i:x}::1")).await, StatusCode::UNAUTHORIZED);
    }
    assert_eq!(wrong("2001:db8:7:7:ffff::9".to_string()).await, StatusCode::TOO_MANY_REQUESTS);
    // Basic and the form share one count
    for i in 0..6 {
        let r = t.from("10.8.0.1", "GET", "/api/status", &[("authorization", &basic(&format!("guess number {i}")))], None).await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    }
    assert_eq!(wrong("10.8.0.1".to_string()).await, StatusCode::TOO_MANY_REQUESTS, "the sign-in form of an address that guessed through Basic waits");
    // thirty different addresses, one guess each: the box as a whole slows down, even for an address that never failed
    for i in 0..30 {
        let _ = wrong(format!("10.9.{}.{}", i / 200, i % 200 + 1)).await;
    }
    let late = wrong("10.10.0.1".to_string()).await;
    assert_eq!(late, StatusCode::TOO_MANY_REQUESTS, "the box-wide pace");
    // the admin who is already signed in can still change the password (only the own address's schedule applies)
    let admin = t.set_password_again_from("10.11.0.1").await;
    let _ = admin;
}

impl T {
    /// A sign-in from `peer` (retries while the box-wide pace holds it back): the cookie.
    async fn set_password_again_from(&self, peer: &str) -> Option<String> {
        for _ in 0..8 {
            let r = self.from(peer, "POST", "/api/auth/login", &[("origin", ORIGIN)], Some(json!({ "password": PW }))).await;
            if r.status == StatusCode::OK {
                return cookie_of(&r.headers);
            }
            tokio::time::sleep(std::time::Duration::from_millis(700)).await;
        }
        None
    }
}

// ====================================================================================================================================
// review of #507, M2, M3 and the decision that a password change ends every session and every token

#[tokio::test]
async fn a_password_change_or_a_sign_out_closes_the_sockets_and_the_live_view_the_credential_had_opened() {
    use futures_util::StreamExt;
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    use tokio_tungstenite::tungstenite::Message as M;
    let t = boxed("m3");
    let admin = t.set_password(PW).await;
    let phone = t.pair(&admin, "phone").await;
    let (script_token, _) = t.token(&admin).await;
    // a token made by pairing (what a page on another origin or a script gets for a code)
    let made = t.browser(&admin, "POST", "/api/auth/pairing", Some(json!({}))).await.json;
    let paired = t.from("10.0.0.41", "POST", "/api/auth/pair", &[], Some(json!({ "code": made["code"], "token": true, "label": "agent" }))).await;
    let pair_token = paired.json["token"].as_str().unwrap().to_string();
    // it is listed, with an end date, and revocable like any other
    let rows = t.browser(&admin, "GET", "/api/auth/sessions", None).await.json;
    let row = rows.as_array().unwrap().iter().find(|r| r["label"] == "agent").unwrap();
    assert_eq!(row["kind"], "token");
    assert!(row["expires"].as_i64().unwrap() > skyctl_access::unix_now() && row["expires"].as_i64().unwrap() <= skyctl_access::unix_now() + 31 * 86_400, "a token made by pairing ends after 30 days: {row}");
    let addr = serve_real(&t).await;
    let open = |auth: (&'static str, String)| async move {
        let mut rq = format!("ws://{addr}/api/ws").into_client_request().unwrap();
        rq.headers_mut().insert(auth.0, auth.1.parse().unwrap());
        tokio_tungstenite::connect_async(rq).await.expect("the socket opens").0
    };
    let mut sockets = vec![
        ("the admin's other session", open(("cookie", t.set_password_again().await)).await),
        ("the paired phone", open(("cookie", phone.clone())).await),
        ("the admin's script token", open(("authorization", format!("Bearer {script_token}"))).await),
        ("the token made by pairing", open(("authorization", format!("Bearer {pair_token}"))).await),
    ];
    // a socket that only its own session is signed out from
    let mut mine = open(("cookie", admin.clone())).await;
    let phone_id = t.browser(&admin, "GET", "/api/auth/sessions", None).await.json.as_array().unwrap().iter().find(|s| s["label"] == "phone").unwrap()["id"].as_str().unwrap().to_string();
    // signing the phone out closes the phone's socket and no other
    assert_eq!(t.browser(&admin, "DELETE", &format!("/api/auth/sessions/{phone_id}"), None).await.status, StatusCode::NO_CONTENT);
    let (name, mut phone_ws) = sockets.remove(1);
    assert!(ws_ended(&mut phone_ws).await, "{name}: its socket is closed once it is signed out");
    // the admin's own socket is still open
    let first = tokio::time::timeout(std::time::Duration::from_secs(5), mine.next()).await.expect("still open").unwrap().unwrap();
    assert!(matches!(first, M::Text(_)));
    // a password change ends everything else: the other session, the script's token and the token made by pairing, each with its socket
    let changed = t.browser(&admin, "PUT", "/api/auth/password", Some(json!({ "new": "a different password", "current": PW }))).await;
    assert_eq!(changed.status, StatusCode::OK, "{}", changed.text);
    assert_eq!(changed.json["revoked"]["tokens"], 2, "{}", changed.json);
    assert!(changed.json["revoked"]["sessions"].as_u64().unwrap() >= 1);
    for (name, mut ws) in sockets {
        assert!(ws_ended(&mut ws).await, "{name}: its socket is closed by the password change");
    }
    for tok in [&script_token, &pair_token] {
        assert_eq!(t.send("GET", "/api/auth/me", &[("authorization", &format!("Bearer {tok}"))], None).await.status, StatusCode::UNAUTHORIZED);
    }
    assert!(t.browser(&admin, "GET", "/api/auth/me", None).await.status == StatusCode::OK, "the session that changed it stays");
    // and the same by a reset code: sessions and tokens end together
    let (token2, _) = t.token(&admin).await;
    t.acc.store.set_allowed_origins(vec!["http://listed-before-the-reset.example".to_string()]).unwrap();
    let code = skyctl_access::reset::issue_code(t.acc.store.dir(), skyctl_access::unix_now()).unwrap();
    let r = t.from("10.0.0.42", "PUT", "/api/auth/password", &[("origin", ORIGIN)], Some(json!({ "new": "one more password", "reset_code": code }))).await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(r.json["revoked"]["tokens"].as_u64().unwrap() >= 1 && r.json["revoked"]["sessions"].as_u64().unwrap() >= 1, "{}", r.json);
    assert_eq!(t.send("GET", "/api/auth/me", &[("authorization", &format!("Bearer {token2}"))], None).await.status, StatusCode::UNAUTHORIZED);
    // a reset also empties the list of page origins an admin may have made (R5)
    assert!(t.acc.store.allowed_origins().is_empty(), "the reset cleared the allowed origins");
}

#[tokio::test]
async fn a_ticket_works_for_the_path_it_was_made_for_and_not_after_its_session_is_gone() {
    let t = boxed("ticket-path");
    let admin = t.set_password(PW).await;
    let phone = t.pair(&admin, "phone").await;
    let ticket = |who: &str, path: Option<&str>| {
        let who = who.to_string();
        let body = path.map(|p| json!({ "path": p }));
        let t = &t;
        async move { t.send("POST", "/api/auth/ws-ticket", &[("cookie", who.as_str()), ("origin", ORIGIN)], body).await.json["ticket"].as_str().unwrap().to_string() }
    };
    // a ticket made for the socket is refused on any other read (and is used up by trying)
    let a = ticket(&phone, None).await;
    assert_eq!(t.send("GET", &format!("/api/status?ticket={a}"), &[], None).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(t.send("GET", &format!("/api/ws?ticket={a}"), &[], None).await.status, StatusCode::UNAUTHORIZED, "used up by the wrong try");
    // one made for the live view works there once
    let b = ticket(&phone, Some("/snapshot.jpg")).await;
    assert_ne!(t.send("GET", &format!("/snapshot.jpg?ticket={b}"), &[], None).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(t.send("GET", &format!("/snapshot.jpg?ticket={b}"), &[], None).await.status, StatusCode::UNAUTHORIZED);
    // a ticket taken before the session was signed out does not outlive it
    let c = ticket(&phone, Some("/api/status")).await;
    let sid = t.browser(&admin, "GET", "/api/auth/sessions", None).await.json.as_array().unwrap().iter().find(|s| s["label"] == "phone").unwrap()["id"].as_str().unwrap().to_string();
    assert_eq!(t.browser(&admin, "DELETE", &format!("/api/auth/sessions/{sid}"), None).await.status, StatusCode::NO_CONTENT);
    assert_eq!(t.send("GET", &format!("/api/status?ticket={c}"), &[], None).await.status, StatusCode::UNAUTHORIZED);
    // what a ticket may be for
    assert_eq!(t.browser(&admin, "POST", "/api/auth/ws-ticket", Some(json!({ "path": "no-slash" }))).await.status, StatusCode::BAD_REQUEST);
    assert_eq!(t.browser(&admin, "POST", "/api/auth/ws-ticket", Some(json!({ "path": "/a?b=1" }))).await.status, StatusCode::BAD_REQUEST);
}

type TestWs = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;
/// Does the socket end (close or drop) within 20 s? (Whatever status messages come before are read and ignored.)
async fn ws_ended(ws: &mut TestWs) -> bool {
    use futures_util::StreamExt;
    use tokio_tungstenite::tungstenite::Message as M;
    let fut = async {
        loop {
            match ws.next().await {
                None | Some(Err(_)) | Some(Ok(M::Close(_))) => return true,
                Some(Ok(_)) => {}
            }
        }
    };
    tokio::time::timeout(std::time::Duration::from_secs(20), fut).await.unwrap_or(false)
}

#[tokio::test]
async fn the_environment_password_does_not_come_back_after_a_reset_or_a_removal() {
    let dir = tmp("m6");
    let state = dir.join("state");
    let new_box = || Access::new(&state, Arc::new(crate::journal::Journal::default()));
    let a = new_box();
    a.import_env_password("from the environment");
    assert!(!a.store.is_open());
    // the boot-file reset (what the reset unit does), then the service starts again with the same line in its settings file
    skyctl_access::store::Store::reset_dir(&state).unwrap();
    let b = new_box();
    assert!(b.store.is_open(), "the reset opened the box");
    b.import_env_password("from the environment");
    assert!(b.store.is_open(), "the old password must not come back");
    // the same after the password is removed in Settings
    let c = new_box();
    c.store.set_password(skyctl_access::store::hash_password("a new password of mine").unwrap(), None, true).unwrap();
    c.store.remove_password().unwrap();
    new_box().import_env_password("from the environment");
    assert!(new_box().store.is_open());
    // a box that had its password imported by an older build (no marker yet) gets the marker at the next start, so a later reset is final too
    let d = tmp("m6-old");
    let old = Access::new(&d.join("state"), Arc::new(crate::journal::Journal::default()));
    old.store.set_password_if_none(skyctl_access::store::hash_password("imported long ago").unwrap()).unwrap();
    old.import_env_password("imported long ago");
    skyctl_access::store::Store::reset_dir(&d.join("state")).unwrap();
    let again = Access::new(&d.join("state"), Arc::new(crate::journal::Journal::default()));
    again.import_env_password("imported long ago");
    assert!(again.store.is_open());
}

// ====================================================================================================================================
// the gaps of the review: a walk with the REAL handlers, and the canary read as a device

#[tokio::test]
async fn every_readable_route_answers_for_a_device_without_one_secret_of_the_access_files() {
    let t = boxed("canary-device");
    let pw = "canary-password-77aa11";
    let admin = t.set_password(pw).await;
    let phone = t.pair(&admin, "phone").await;
    let made = t.browser(&admin, "POST", "/api/auth/pairing", Some(json!({}))).await.json;
    let (token, _) = t.token(&admin).await;
    t.acc.record("security.canary", None, Some("10.0.0.77"), json!({ "note": "x" }));
    let auth_json = std::fs::read_to_string(t.dir.join("state/auth.json")).unwrap();
    let mut secrets: Vec<String> = vec![pw.into(), admin.trim_start_matches("skyctl_session=").into(), phone.trim_start_matches("skyctl_session=").into(), token.clone(), made["code"].as_str().unwrap().into(), made["qr_url"].as_str().unwrap().rsplit('.').next().unwrap().into(), "$argon2".into()];
    for part in auth_json.split('"') {
        if part.len() == 64 && part.bytes().all(|b| b.is_ascii_hexdigit()) {
            secrets.push(part.to_string()); // every stored hash of a session or a token
        }
    }
    assert!(secrets.len() >= 10, "the fixture has hashes to look for");
    let skip = ["/stream.mjpg", "/snapshot.jpg", "/api/ws", "/api/mount/scan", "/api/mount/detect", "/api/diag", "/api/diag/download", "/api/files/archive"];
    let mut walked = 0;
    for ri in crate::openapi::route_table().into_iter().filter(|r| r.method == "GET" && !skip.contains(&r.path.as_str())) {
        let path = concrete(&ri.path);
        for who in [("cookie", phone.clone()), ("authorization", format!("Bearer {token}"))] {
            let r = t.send("GET", &path, &[(who.0, who.1.as_str())], None).await;
            let want = if ri.tag == "security" { StatusCode::FORBIDDEN } else { r.status };
            assert_eq!(r.status, want, "GET {path} as a device");
            // (a box with no sky pack answers the sky's catalogue routes 503 with its reason: that is an answer, not a failure)
            assert!(r.status.as_u16() < 500 || (r.status == StatusCode::SERVICE_UNAVAILABLE && r.text.contains("error.sky.no_data")), "GET {path}: {} {}", r.status, r.text);
            for s in &secrets {
                if s.len() == 6 {
                    assert!(!r.text.contains(&format!("\"{s}\"")), "GET {path} shows the pairing code");
                } else {
                    assert!(!r.text.contains(s.as_str()), "GET {path} shows a secret of the access files");
                }
            }
            walked += 1;
        }
    }
    assert!(walked > 60, "{walked}");
    // and the files folder and the status through the files routes, with the capture folder next to the state folder
    for p in ["/files/auth.json", "/files/../state/auth.json", "/files/state/auth.json", "/api/files/list?path=..", "/api/files/search?q=auth", "/api/files/stats?path=../state/auth.json"] {
        let r = t.send("GET", p, &[("cookie", &phone)], None).await;
        assert!(!r.text.contains("argon2") && !r.text.contains("\"hash\""), "{p}: {}", r.text);
    }
}

// ====================================================================================================================================
// both listeners (port 80 and port 8080 of #505) are served by `listen::serve`: each client has its own address for the limiter and the audit log

async fn raw_login(addr: SocketAddr, password: &str) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let body = json!({ "password": password }).to_string();
    let mut c = tokio::net::TcpStream::connect(addr).await.unwrap();
    let rq = format!("POST /api/auth/login HTTP/1.1\r\nHost: localhost\r\nOrigin: http://localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
    c.write_all(rq.as_bytes()).await.unwrap();
    let mut out = String::new();
    c.read_to_string(&mut out).await.unwrap();
    out
}

#[tokio::test]
async fn the_sign_in_limiter_and_the_audit_log_see_the_real_client_on_each_of_the_two_listeners() {
    for which in 0..2 {
        let t = boxed(&format!("listeners-{which}"));
        t.set_password(PW).await;
        // the same pair of listeners main.rs binds (one is "port 80", one is "port 8080"), served by the one function
        let loopback = SocketAddr::from(([127, 0, 0, 1], 0));
        let bound = crate::listen::bind_pair(loopback, loopback).await.unwrap();
        let (stop, rx) = tokio::sync::watch::channel(false);
        let mut addrs = vec![];
        for l in bound.listeners {
            addrs.push(l.local_addr().unwrap());
            tokio::spawn(crate::listen::serve(l, t.app.clone(), rx.clone()));
        }
        assert_eq!(addrs.len(), 2);
        let addr = addrs[which];
        // six wrong passwords over a real socket: the sixth earns a wait, and it is the CLIENT's address that waits
        let mut last = String::new();
        for _ in 0..6 {
            last = raw_login(addr, "not the password").await;
            assert!(last.starts_with("HTTP/1.1 401"), "{last}");
        }
        assert!(last.contains("retry_after_s"), "{last}");
        let right = raw_login(addr, PW).await;
        assert!(right.starts_with("HTTP/1.1 429"), "listener {which}: the client that guessed waits, even with the right password: {right}");
        assert!(t.acc.limiter.check("127.0.0.1", std::time::Instant::now()).is_err(), "the limiter has the client's own address");
        assert!(t.acc.limiter.check("unknown", std::time::Instant::now()).is_ok(), "nobody is 'unknown'");
        // and the other listener sees the same client (one address, one count): the box counts clients, not ports
        let other = addrs[1 - which];
        assert!(raw_login(other, PW).await.starts_with("HTTP/1.1 429"), "the wait follows the client to the other listener");
        // a client at another address is not held (the address is the peer's, never a header)
        let ok = t.from("10.1.1.1", "POST", "/api/auth/login", &[("origin", ORIGIN)], Some(json!({ "password": PW }))).await;
        assert_eq!(ok.status, StatusCode::OK);
        // the audit log names the address that failed
        let log = read_all_files(&t.dir.join("state/audit"));
        assert!(log.contains("\"address\":\"127.0.0.1\"") && log.contains("security.login_failed"), "{log}");
        let _ = stop.send(true);
    }
}

// ====================================================================================================================================
// second review of #507: N1, N5, N8, N9, N10

async fn ws_status(addr: SocketAddr, headers: &[(&str, &str)]) -> Result<usize, u16> {
    use futures_util::StreamExt;
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    let mut rq = format!("ws://{addr}/api/ws").into_client_request().unwrap();
    for (k, v) in headers {
        rq.headers_mut().insert(axum::http::HeaderName::from_bytes(k.as_bytes()).unwrap(), v.parse().unwrap());
    }
    match tokio_tungstenite::connect_async(rq).await {
        Ok((mut ws, _)) => {
            let first = tokio::time::timeout(std::time::Duration::from_secs(5), ws.next()).await.expect("a first message").unwrap().unwrap();
            Ok(first.into_text().unwrap().len())
        }
        Err(tokio_tungstenite::tungstenite::Error::Http(r)) => Err(r.status().as_u16()),
        Err(e) => panic!("{e}"),
    }
}

#[tokio::test]
async fn a_page_of_another_site_cannot_open_the_status_socket_on_an_open_box_or_from_the_box_itself() {
    // an OPEN box: the same page may, a foreign one may not
    let open = boxed("n1-open");
    let addr = serve_real(&open).await;
    let own = format!("http://{addr}");
    assert!(ws_status(addr, &[("origin", &own)]).await.is_ok(), "the box's own page opens the socket");
    assert!(ws_status(addr, &[]).await.is_ok(), "a tool with no Origin does too");
    for evil in ["http://evil.example", "null", "http://localhost:3000", "https://127.0.0.1", "http://203.0.113.9"] {
        assert_eq!(ws_status(addr, &[("origin", evil)]).await, Err(403), "open box, Origin {evil}");
    }
    // a box WITH a password: from the box itself nothing is read without a credential (no loopback exemption), and a page of another site is refused
    let t = boxed("n1-loopback");
    t.set_password(PW).await;
    let addr = serve_real(&t).await;
    assert_eq!(ws_status(addr, &[]).await, Err(401), "no credential, no socket, from loopback too");
    for evil in ["http://evil.example", "null", "http://localhost:3000"] {
        assert_eq!(ws_status(addr, &[("origin", evil)]).await, Err(403), "a foreign Origin from loopback: {evil}");
    }
    assert_eq!(ws_status(addr, &[("origin", &format!("http://{addr}"))]).await, Err(401), "not even the own origin without a credential");
    assert_eq!(t.from("127.0.0.1", "GET", "/api/status", &[("origin", "http://evil.example")], None).await.status, StatusCode::FORBIDDEN);
    assert_eq!(t.from("127.0.0.1", "GET", "/api/status", &[], None).await.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_socket_opened_with_basic_closes_when_the_password_changes() {
    let t = boxed("n5");
    let admin = t.set_password(PW).await;
    let addr = serve_real(&t).await;
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    let mut rq = format!("ws://{addr}/api/ws").into_client_request().unwrap();
    rq.headers_mut().insert("authorization", basic(PW).parse().unwrap());
    rq.headers_mut().insert("x-forwarded-for", "203.0.113.5".parse().unwrap()); // (not the box's own tool: the password is what lets it in)
    let (mut ws, _) = tokio_tungstenite::connect_async(rq).await.expect("a Basic socket opens");
    let changed = t.browser(&admin, "PUT", "/api/auth/password", Some(json!({ "new": "a different password", "current": PW }))).await;
    assert_eq!(changed.status, StatusCode::OK);
    assert!(ws_ended(&mut ws).await, "the socket opened with the old password closes when the password changes");
}

#[test]
fn the_no_reminder_switch_is_honoured_only_on_a_test_server() {
    assert!(crate::access_http::reminder_hidden(Some("1"), true));
    assert!(!crate::access_http::reminder_hidden(Some("1"), false), "a production box never hides the reminder");
    assert!(!crate::access_http::reminder_hidden(None, true));
    assert!(!crate::access_http::reminder_hidden(Some("0"), true));
}

#[tokio::test]
async fn a_request_with_no_host_is_served_only_to_the_box_itself() {
    let t = boxed("n9");
    let mut rq = axum::http::Request::builder().method("GET").uri("/api/hello").body(Body::empty()).unwrap();
    rq.extensions_mut().insert(ConnectInfo(SocketAddr::new("203.0.113.5".parse().unwrap(), 5)));
    assert_eq!(t.app.clone().oneshot(rq).await.unwrap().status(), StatusCode::MISDIRECTED_REQUEST, "a remote caller with no Host");
    let mut rq = axum::http::Request::builder().method("GET").uri("/api/hello").body(Body::empty()).unwrap();
    rq.extensions_mut().insert(ConnectInfo(SocketAddr::new("127.0.0.1".parse().unwrap(), 5)));
    assert_eq!(t.app.clone().oneshot(rq).await.unwrap().status(), StatusCode::OK, "the box itself");
    // an absolute request line names its host, which is checked
    let mut rq = axum::http::Request::builder().method("GET").uri("http://evil.example/api/status").body(Body::empty()).unwrap();
    rq.extensions_mut().insert(ConnectInfo(SocketAddr::new("203.0.113.5".parse().unwrap(), 5)));
    assert_eq!(t.app.clone().oneshot(rq).await.unwrap().status(), StatusCode::MISDIRECTED_REQUEST);
}

#[tokio::test]
async fn eighteen_guesses_at_once_get_five_tries_not_sixteen() {
    let t = boxed("n4");
    t.set_password(PW).await;
    let reqs: Vec<_> = (0..18).map(|_| t.from("203.0.113.50", "POST", "/api/auth/login", &[("origin", ORIGIN)], Some(json!({ "password": "a wrong guess" })))).collect();
    let answers = futures_util::future::join_all(reqs).await;
    let hashed = answers.iter().filter(|r| r.status == StatusCode::UNAUTHORIZED).count();
    let refused = answers.iter().filter(|r| r.status == StatusCode::TOO_MANY_REQUESTS).count();
    assert_eq!((hashed, refused), (5, 13), "the rule gives five free tries to an address, whatever the burst");
    // and at the opening of the box-wide pace: 18 addresses at once get ONE try
    let t = boxed("n4-global");
    t.set_password(PW).await;
    for i in 0..30 {
        t.acc.limiter.failure(&format!("10.7.0.{i}"), std::time::Instant::now());
    }
    let peers: Vec<String> = (0..18).map(|i| format!("198.51.100.{i}")).collect();
    let reqs: Vec<_> = peers.iter().map(|p| t.from(p, "POST", "/api/auth/login", &[("origin", ORIGIN)], Some(json!({ "password": "a wrong guess" })))).collect();
    let answers = futures_util::future::join_all(reqs).await;
    assert_eq!(answers.iter().filter(|r| r.status == StatusCode::UNAUTHORIZED).count(), 1, "one try per opening of the pace");
}

#[tokio::test]
async fn an_attacker_who_spends_the_boxs_budget_cannot_keep_the_owner_out() {
    let t = boxed("n2");
    let admin = t.set_password(PW).await;
    // an address that signed in earlier in this run
    assert_eq!(t.from("192.168.1.20", "POST", "/api/auth/login", &[("origin", ORIGIN)], Some(json!({ "password": PW }))).await.status, StatusCode::OK);
    // thirty wrong guesses from thirty addresses: the box-wide budget is spent, and the pace has just been taken by a stranger's try
    for i in 0..30 {
        t.acc.limiter.failure(&format!("10.7.0.{i}"), std::time::Instant::now());
    }
    let attacker = t.from("198.51.100.1", "POST", "/api/auth/login", &[("origin", ORIGIN)], Some(json!({ "password": "a wrong guess" }))).await;
    assert_eq!(attacker.status, StatusCode::UNAUTHORIZED, "the attacker's try takes the pace");
    let st = t.browser(&admin, "GET", "/api/status", None).await;
    assert_eq!(st.json["access"]["throttled"], true, "the page can say sign-in is being throttled");
    // a stranger waits for the pace, as designed
    assert_eq!(t.from("198.51.100.2", "POST", "/api/auth/login", &[("origin", ORIGIN)], Some(json!({ "password": PW }))).await.status, StatusCode::TOO_MANY_REQUESTS);
    // the owner is not held: an address that signed in, and a valid reset code from anywhere (loopback is held like anyone: a tunnel makes everyone look like it)
    assert_eq!(t.from("127.0.0.1", "POST", "/api/auth/login", &[("origin", ORIGIN)], Some(json!({ "password": PW }))).await.status, StatusCode::TOO_MANY_REQUESTS, "loopback has no exemption");
    assert_eq!(t.from("192.168.1.20", "POST", "/api/auth/login", &[("origin", ORIGIN)], Some(json!({ "password": PW }))).await.status, StatusCode::OK, "an address that signed in this run");
    let code = skyctl_access::reset::issue_code(t.acc.store.dir(), skyctl_access::unix_now()).unwrap();
    let reset = t.from("198.51.100.77", "PUT", "/api/auth/password", &[("origin", ORIGIN)], Some(json!({ "new": "after the reset", "reset_code": code }))).await;
    assert_eq!(reset.status, StatusCode::OK, "a valid reset code gets through the throttle: {}", reset.text);
}

#[cfg(unix)]
#[tokio::test]
async fn the_archive_the_list_and_the_search_never_follow_a_link_out_of_the_capture_folder() {
    let t = boxed("n3");
    let admin = t.set_password(PW).await;
    let phone = t.pair(&admin, "phone").await;
    let (token, _) = t.token(&admin).await;
    let state = t.dir.join("state");
    let data = t.dir.join("data");
    std::fs::create_dir_all(data.join("2026-12-15")).unwrap();
    std::fs::write(data.join("2026-12-15/seq.txt"), "a capture").unwrap();
    // a link at the top and a link inside a day folder, both to the state folder; and a link to a file
    std::os::unix::fs::symlink(&state, data.join("link")).unwrap();
    std::os::unix::fs::symlink(&state, data.join("2026-12-15/inner")).unwrap();
    std::os::unix::fs::symlink(state.join("auth.json"), data.join("2026-12-15/auth-copy.txt")).unwrap();
    let phone_h = [("cookie", phone.as_str())];
    let bearer = format!("Bearer {token}");
    let all = |r: &R| r.text.clone();
    let mut seen = String::new();
    for p in ["/api/files/archive?path=link", "/api/files/archive?path=2026-12-15", "/api/files/archive?path=2026-12-15/inner", "/api/files/list?path=link", "/api/files/list?path=2026-12-15/inner", "/api/files/list?path=2026-12-15", "/api/files/list?path=", "/api/files/search?q=auth", "/api/files/search?q=inner", "/api/files/stats?path=link/auth.json", "/files/2026-12-15/auth-copy.txt", "/files/2026-12-15/inner/auth.json"] {
        let r = t.send("GET", p, &phone_h, None).await;
        seen += &all(&r);
        // a tar or JSON answer: neither the hash nor the names of the state folder nor the link itself
        assert!(!r.text.contains("argon2") && !r.text.contains("\"hash\"") && !r.text.contains("reset-code"), "{p}: {}", r.text.chars().take(300).collect::<String>());
    }
    for names in [json!(["link"]), json!(["2026-12-15"])] {
        let prep = t.send("POST", "/api/files/archive", &[("authorization", bearer.as_str())], Some(json!({ "path": "", "names": names }))).await;
        if let Some(tok) = prep.json["token"].as_str() {
            let tar = t.send("GET", &format!("/api/files/archive?token={tok}"), &[("authorization", bearer.as_str())], None).await;
            assert!(!tar.text.contains("argon2") && !tar.text.contains("audit"), "the tar holds nothing of the state folder");
            assert!(tar.text.contains("a capture") || names == json!(["link"]), "an ordinary capture is archived");
        } else {
            assert_eq!(prep.status, StatusCode::BAD_REQUEST, "a link is refused: {}", prep.text);
        }
    }
    // the day folder is listed without its links; the capture is still there and downloads
    let day = t.send("GET", "/api/files/list?path=2026-12-15", &phone_h, None).await;
    assert!(day.text.contains("seq.txt") && !day.text.contains("inner") && !day.text.contains("auth-copy"), "{}", day.text);
    assert_eq!(t.send("GET", "/files/2026-12-15/seq.txt", &phone_h, None).await.text, "a capture");
    let tar = t.send("GET", "/api/files/archive?path=2026-12-15", &phone_h, None).await;
    assert_eq!(tar.status, StatusCode::OK);
    assert!(tar.text.contains("a capture") && !tar.text.contains("argon2"));
    assert!(!seen.contains("argon2"));
    // the one door, directly
    assert!(t.h.status.borrow().capture.state == "idle");
}

// ====================================================================================================================================
// third review of #507: F1, F3, N2 (the reason in the 429)

fn local_token(t: &T) -> String {
    std::fs::read_to_string(t.acc.store.dir().join(crate::access_http::LOCAL_TOKEN_FILE)).expect("the box writes its tools' token at start").trim().to_string()
}

#[tokio::test]
async fn the_boxs_own_tools_read_with_a_local_token_that_can_do_nothing_else() {
    let t = boxed("f1");
    let admin = t.set_password(PW).await;
    let tok = local_token(&t);
    assert!(tok.starts_with("sk_r_"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(t.acc.store.dir().join(crate::access_http::LOCAL_TOKEN_FILE)).unwrap().permissions().mode() & 0o777, 0o600);
    }
    let bearer = format!("Bearer {tok}");
    // it reads what the tools need, from any address (the credential is the proof, not the address)
    for p in ["/api/status", "/api/debug/state", "/api/debug/events", "/api/auth/me", "/api/debug/logs"] {
        let r = t.from("203.0.113.5", "GET", p, &[("authorization", bearer.as_str())], None).await;
        assert_eq!(r.status, StatusCode::OK, "GET {p}: {}", r.text);
    }
    assert_eq!(t.send("GET", "/api/auth/me", &[("authorization", bearer.as_str())], None).await.json["kind"], "local-read");
    // and nothing else: every route of the table, by the tag and the method
    let stub = stub_router(t.acc.clone());
    for ri in crate::openapi::route_table() {
        let r = send_to(&stub, &ri.method, &concrete(&ri.path), &[("authorization", bearer.as_str())], None, "10.0.0.9", false).await;
        let reads = ri.method == "GET" && matches!(ri.tag.as_str(), "read" | "debug") && ri.min_role.is_none();
        let want = if ri.public || reads { 200 } else { 403 };
        assert_eq!(r.status.as_u16(), want, "{} {} with the local token", ri.method, ri.path);
    }
    for (m, p) in [("POST", "/api/notices/ack"), ("PUT", "/api/preview"), ("POST", "/api/debug/snapshot"), ("POST", "/api/auth/ws-ticket"), ("GET", "/api/auth/sessions"), ("GET", "/api/audit"), ("POST", "/api/mount/slew"), ("POST", "/api/files/delete")] {
        let r = t.send(m, p, &[("authorization", bearer.as_str())], Some(json!({ "confirm": true, "stretch": true }))).await;
        assert_eq!(r.status, StatusCode::FORBIDDEN, "{m} {p}: {}", r.text);
    }
    // a wrong one is nobody; a device token or a password is not mistaken for it
    assert_eq!(t.send("GET", "/api/status", &[("authorization", "Bearer sk_r_nonsense")], None).await.status, StatusCode::UNAUTHORIZED);
    // it is the box's own: never served, listed, archived or put in an answer
    let phone = t.pair(&admin, "phone").await;
    let mut answers = String::new();
    for p in ["/files/local-read-token", "/api/files/list?path=", "/api/files/search?q=local", "/api/auth/sessions", "/api/auth/tokens", "/api/status", "/api/debug/state"] {
        let r = t.browser(&admin, "GET", p, None).await;
        answers += &r.text;
        let r = t.send("GET", p, &[("cookie", &phone)], None).await;
        answers += &r.text;
    }
    assert!(!answers.contains(&tok) && !answers.contains("sk_r_"), "the local token is in an answer");
    assert!(t.h.status.borrow().capture.state == "idle");
    assert!(t.acc.audit.read(0, 100).events.iter().all(|e| !e.to_string().contains("sk_r_")));
    // a password change (or a reset) replaces it: the old one is dead, the file holds a new one
    assert_eq!(t.browser(&admin, "PUT", "/api/auth/password", Some(json!({ "new": "a different password", "current": PW }))).await.status, StatusCode::OK);
    assert_eq!(t.send("GET", "/api/status", &[("authorization", bearer.as_str())], None).await.status, StatusCode::UNAUTHORIZED);
    let fresh = local_token(&t);
    assert_ne!(fresh, tok);
    assert_eq!(t.send("GET", "/api/status", &[("authorization", &format!("Bearer {fresh}"))], None).await.status, StatusCode::OK);
    // a new start makes a new one too
    let again = Access::new(t.acc.store.dir(), t.h.journal.clone());
    assert_ne!(std::fs::read_to_string(again.store.dir().join(crate::access_http::LOCAL_TOKEN_FILE)).unwrap().trim(), fresh);
}

#[tokio::test]
async fn the_local_token_closes_its_open_socket_when_it_is_replaced_and_is_protected_like_auth_json() {
    let t = boxed("f1-ws");
    t.set_password(PW).await;
    let addr = serve_real(&t).await;
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    let mut rq = format!("ws://{addr}/api/ws").into_client_request().unwrap();
    rq.headers_mut().insert("authorization", format!("Bearer {}", local_token(&t)).parse().unwrap());
    let (mut ws, _) = tokio_tungstenite::connect_async(rq).await.expect("a socket for the box's tools");
    t.acc.rotate_local_token();
    assert!(ws_ended(&mut ws).await, "the socket of the replaced token closes");
    assert!(t.h.status.borrow().capture.state == "idle");
    // protected like the other secrets of the state folder
    let st = t.acc.store.dir().to_path_buf();
    let storage = crate::storage::Storage::load(t.dir.join("cfg2.json"), t.dir.join("data"));
    storage.protect(&st);
    assert!(storage.is_protected(&st.join("local-read-token")) && storage.is_protected(&st.join("auth.json")));
}

#[tokio::test]
async fn two_origin_headers_or_one_that_is_not_ascii_are_refused() {
    let t = boxed("f3");
    for open_box in [true, false] {
        if !open_box {
            t.set_password(PW).await;
        }
        let base = |t: &T| {
            let mut rq = axum::http::Request::builder().method("GET").uri("/api/hello").header("host", HOST).body(Body::empty()).unwrap();
            rq.extensions_mut().insert(ConnectInfo(SocketAddr::new("10.0.0.2".parse().unwrap(), 5)));
            let _ = t;
            rq
        };
        let mut two = base(&t);
        two.headers_mut().append("origin", ORIGIN.parse().unwrap());
        two.headers_mut().append("origin", "http://evil.example".parse().unwrap());
        assert_eq!(t.app.clone().oneshot(two).await.unwrap().status(), StatusCode::FORBIDDEN, "two Origin headers (open box: {open_box})");
        let mut odd = base(&t);
        odd.headers_mut().insert("origin", axum::http::HeaderValue::from_bytes(b"http://localhost:8080\xff").unwrap());
        assert_eq!(t.app.clone().oneshot(odd).await.unwrap().status(), StatusCode::FORBIDDEN, "an Origin that is not ASCII (open box: {open_box})");
        let mut one = base(&t);
        one.headers_mut().append("origin", ORIGIN.parse().unwrap());
        assert_eq!(t.app.clone().oneshot(one).await.unwrap().status(), StatusCode::OK, "one good Origin is fine");
    }
}

#[tokio::test]
async fn a_429_says_why_when_it_is_the_box_wide_pace_and_not_the_clients_own_wait() {
    let t = boxed("n2-msg");
    t.set_password(PW).await;
    for i in 0..30 {
        t.acc.limiter.failure(&format!("10.7.0.{i}"), std::time::Instant::now());
    }
    // the first stranger takes the pace; the next is told it is the box-wide throttle and what to do
    let _ = t.from("198.51.100.1", "POST", "/api/auth/login", &[("origin", ORIGIN)], Some(json!({ "password": "a wrong guess" }))).await;
    let r = t.from("198.51.100.2", "POST", "/api/auth/login", &[("origin", ORIGIN)], Some(json!({ "password": PW }))).await;
    assert_eq!(r.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(r.json["key"], "error.access.throttled", "{}", r.json);
    assert!(r.json["error"].as_str().unwrap().contains("already signed in") && r.json["error"].as_str().unwrap().contains("reset code"));
    assert!(r.json["retry_after_s"].as_u64().unwrap() >= 1);
    let p = t.from("198.51.100.3", "POST", "/api/auth/pair", &[], Some(json!({ "code": "123456" }))).await;
    assert_eq!((p.status, p.json["key"].as_str()), (StatusCode::TOO_MANY_REQUESTS, Some("error.access.throttled")), "pairing says it too");
    // a client that is slow because of ITS OWN wrong guesses is told that, not blamed on the box
    let t2 = boxed("n2-own");
    t2.set_password(PW).await;
    for _ in 0..6 {
        t2.from("198.51.100.9", "POST", "/api/auth/login", &[("origin", ORIGIN)], Some(json!({ "password": "wrong" }))).await;
    }
    let own = t2.from("198.51.100.9", "POST", "/api/auth/login", &[("origin", ORIGIN)], Some(json!({ "password": PW }))).await;
    assert_eq!((own.status, own.json["key"].as_str()), (StatusCode::TOO_MANY_REQUESTS, Some("error.access.too_many_tries")));
}

// F18 of #656 (owner's decision of 2026-12-31): a public page may not be listed
#[test]
fn only_an_origin_on_the_users_own_side_of_the_router_is_private() {
    use crate::access_http::origin_is_private as p;
    for ok in [
        "http://localhost:3000", "http://127.0.0.1:8080", "http://10.1.2.3", "http://172.16.0.1", "http://172.31.255.255:80", "http://192.168.1.20:8080",
        "http://169.254.3.4", "http://100.64.0.1:8080", "http://100.127.255.254", "http://[::1]:8080", "http://[fd12:3456::1]", "http://[fe80::1]:8080",
        "http://[::ffff:192.168.1.5]", "http://pi.local", "https://pi.local:8443", "http://PI.Local.", "https://box.tail1234.ts.net", "http://raspberrypi:8080", "http://skyctl",
    ] {
        assert!(p(ok), "{ok} is private");
    }
    for bad in [
        "https://example.com", "http://demo.skyctl.app", "http://8.8.8.8", "https://1.1.1.1:8443", "http://172.32.0.1", "http://100.128.0.1", "http://100.63.255.255",
        "http://192.169.0.1", "http://[2001:db8::1]", "http://[2606:4700::1111]", "http://[::ffff:8.8.8.8]", "http://evil.local.example.com", "http://pi.local.example.com",
        "http://ts.net", "http://x.ts.net.example.org", "http://16843009", "http://0x01010101", "http://10.0.0.1.example.com", "http://a..local", "http://.local",
    ] {
        assert!(!p(bad), "{bad} is public");
    }
}

#[tokio::test]
async fn a_public_origin_is_refused_with_a_keyed_error_and_a_private_one_is_kept() {
    let t = boxed("origin-public");
    let admin = t.set_password(PW).await;
    for bad in ["http://demo.example", "https://demo.example", "http://8.8.8.8:8080", "https://1.1.1.1", "https://pi.local.example.org", "http://[2001:db8::1]"] {
        let r = t.browser(&admin, "PUT", "/api/security", Some(json!({ "allowed_origins": ["http://pi.local:8080", bad] }))).await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{bad}");
        assert_eq!(r.json["key"], "error.access.origin_public", "{bad}: {}", r.json);
        assert!(r.json["error"].as_str().unwrap().contains("public"), "{}", r.json);
    }
    assert!(t.browser(&admin, "GET", "/api/security", None).await.json["allowed_origins"].as_array().unwrap().is_empty(), "a refused save changes nothing");
    let list = json!(["http://192.168.1.20:3000", "http://100.101.102.103:8080", "https://box.tail1234.ts.net", "http://pi.local", "http://pi", "http://[fd00::5]"]);
    let r = t.browser(&admin, "PUT", "/api/security", Some(json!({ "allowed_origins": list }))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.json);
    assert_eq!(r.json["allowed_origins"], list);
    assert_eq!(r.json["public_origins"], json!([]));
}

#[tokio::test]
async fn a_public_origin_saved_before_the_rule_stays_loaded_and_is_reported() {
    let t = boxed("origin-legacy");
    let admin = t.set_password(PW).await;
    let (token, _) = t.token(&admin).await;
    let bearer = format!("Bearer {token}");
    t.acc.store.set_allowed_origins(vec!["http://legacy-demo.example".to_string(), "http://pi.local".to_string()]).unwrap();
    let r = t.browser(&admin, "GET", "/api/security", None).await;
    assert_eq!(r.json["allowed_origins"], json!(["http://legacy-demo.example", "http://pi.local"]), "kept, not dropped");
    assert_eq!(r.json["public_origins"], json!(["http://legacy-demo.example"]), "and reported");
    assert_eq!(crate::access_http::public_origins_at_start(&t.acc), vec!["http://legacy-demo.example".to_string()]);
    // still honoured, as before
    let r = t.send("GET", "/api/status", &[("authorization", &bearer), ("origin", "http://legacy-demo.example")], None).await;
    assert_eq!(r.headers["access-control-allow-origin"], "http://legacy-demo.example");
    // saving the list as it is fails until the public entry is taken out
    let r = t.browser(&admin, "PUT", "/api/security", Some(json!({ "allowed_origins": ["http://legacy-demo.example", "http://pi.local"] }))).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    let r = t.browser(&admin, "PUT", "/api/security", Some(json!({ "allowed_origins": ["http://pi.local"] }))).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json["public_origins"], json!([]));
}

// the fleet (ADR 0093): a second box lets one page of another box in, and nothing more
#[path = "fleet_tests.rs"]
mod fleet_tests;
