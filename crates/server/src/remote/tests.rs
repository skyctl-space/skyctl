//! The tests of the remote listener and the tailnet identity (ADR 0069): the real router and middleware, a fake `tailscale` command on a made-up
//! PATH (a shell script that prints files, so a test switches Tailscale's state by writing a file), made-up logins and addresses, no network.

use super::tailscale::tests::*;
use super::tailscale::Tailscale;
use super::*;
use crate::access_http::Access;
use crate::api::{router, AppState, Options};
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::Router;
use serde_json::Value;
use std::path::PathBuf;
use tower::ServiceExt;

const LAN_HOST: &str = "localhost:8080";
const LAN_ORIGIN: &str = "http://localhost:8080";
const TS_HOST: &str = "skyctl-ab12.tail-example.ts.net";
const TS_ORIGIN: &str = "https://skyctl-ab12.tail-example.ts.net";
const BOX_TAILNET_IP: &str = "100.101.102.103";
const ALICE_PHONE: &str = "100.100.0.7";
const PW: &str = "correct horse battery";

const FAKE: &str = r#"#!/bin/sh
d="$(dirname "$0")"
case "$1" in
  status) [ -f "$d/status.fail" ] && { echo "failed to connect to local tailscaled" >&2; exit 1; }; cat "$d/status.json" ;;
  serve) if [ -f "$d/serve.json" ]; then cat "$d/serve.json"; else echo '{}'; fi ;;
  whois) f="$d/whois-$3.json"; if [ -f "$f" ]; then cat "$f"; else echo "no match for IP:port $3" >&2; exit 1; fi ;;
  *) echo "the fake tailscale does not do $1" >&2; exit 2 ;;
esac
"#;

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("skyctl-remote-{name}-{}-{}", std::process::id(), skyctl_access::new_id("")));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A folder with a fake `tailscale` in it (when `installed`), and the files it prints.
fn fake_dir(name: &str, installed: bool) -> PathBuf {
    let d = tmp(name);
    if installed {
        let bin = d.join("tailscale");
        std::fs::write(&bin, FAKE).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    d
}

fn put(d: &std::path::Path, file: &str, text: &str) {
    std::fs::write(d.join(file), text).unwrap();
}

struct T {
    lan: Router,
    remote: Router,
    acc: Arc<Access>,
    ts: PathBuf,
}

fn boxed(name: &str, installed: bool) -> T {
    let dir = tmp(name);
    let ts = fake_dir(&format!("{name}-ts"), installed);
    let storage = Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
    let (h, _t) = crate::engine::spawn(storage.clone(), Default::default(), Default::default());
    storage.protect(&dir.join("state"));
    let remote = Remote::new(Tailscale::new(Some(ts.clone().into_os_string())));
    let acc = Access::with_remote(&dir.join("state"), h.journal.clone(), remote);
    let lan = router(AppState { engine: h.clone(), storage, stretch: Default::default(), demand: Default::default(), opts: Options { test_routes: true, ..Default::default() }, access: acc.clone() }, dir.clone());
    let remote = lan.clone().layer(axum::middleware::from_fn(mark_remote));
    T { lan, remote, acc, ts }
}

struct R {
    status: StatusCode,
    headers: HeaderMap,
    json: Value,
    text: String,
}

async fn send(app: &Router, method: &str, path: &str, headers: &[(&str, &str)], body: Option<Value>, peer: &str, local: &str) -> R {
    let mut rq = axum::http::Request::builder().method(method).uri(path);
    for (k, v) in headers {
        rq = rq.header(*k, *v);
    }
    let body = match body {
        Some(b) => {
            rq = rq.header("content-type", "application/json");
            Body::from(b.to_string())
        }
        None => Body::empty(),
    };
    let mut rq = rq.body(body).unwrap();
    rq.extensions_mut().insert(ConnectInfo(SocketAddr::new(peer.parse().unwrap(), 50000)));
    rq.extensions_mut().insert(LocalAddr(SocketAddr::new(local.parse().unwrap(), 8080)));
    let r = app.clone().oneshot(rq).await.unwrap();
    let (status, headers) = (r.status(), r.headers().clone());
    let bytes = axum::body::to_bytes(r.into_body(), 10_000_000).await.unwrap();
    let text = String::from_utf8_lossy(&bytes).to_string();
    R { status, headers, json: serde_json::from_str(&text).unwrap_or(Value::Null), text }
}

impl T {
    /// A call on the LAN listener from a LAN address.
    async fn lan(&self, method: &str, path: &str, headers: &[(&str, &str)], body: Option<Value>) -> R {
        let mut h = vec![("host", LAN_HOST)];
        h.extend_from_slice(headers);
        send(&self.lan, method, path, &h, body, "10.0.0.2", "192.168.1.10").await
    }
    /// A call on the LAN listener from a tailnet peer to the box's tailnet address.
    async fn lan_from_tailnet(&self, peer: &str, local: &str, path: &str, headers: &[(&str, &str)]) -> R {
        let mut h = vec![("host", LAN_HOST)];
        h.extend_from_slice(headers);
        send(&self.lan, "GET", path, &h, None, peer, local).await
    }
    /// A call on the remote listener, as `tailscale serve` makes it (from loopback, with the MagicDNS name as the Host).
    async fn remote(&self, method: &str, path: &str, headers: &[(&str, &str)], body: Option<Value>) -> R {
        let mut h = vec![("host", TS_HOST)];
        h.extend_from_slice(headers);
        send(&self.remote, method, path, &h, body, "127.0.0.1", "127.0.0.1").await
    }
    async fn set_password(&self) -> String {
        let r = self.lan("PUT", "/api/auth/password", &[("origin", LAN_ORIGIN)], Some(json!({ "new": PW, "remember": true }))).await;
        assert_eq!(r.status, StatusCode::OK, "{}", r.text);
        r.headers.get_all("set-cookie").iter().filter_map(|v| v.to_str().ok()).find(|c| c.starts_with("skyctl_session=")).unwrap().split(';').next().unwrap().to_string()
    }
    async fn map(&self, admin_cookie: &str, table: Value) -> R {
        self.lan("PUT", "/api/remote/identities", &[("cookie", admin_cookie), ("origin", LAN_ORIGIN)], Some(json!({ "identities": table }))).await
    }
    /// Tailscale running, the box's names read.
    async fn running(&self) {
        put(&self.ts, "status.json", RUNNING);
        put(&self.ts, "whois-100.100.0.7.json", WHOIS_ALICE);
        put(&self.ts, "whois-100.100.0.8.json", WHOIS_TAGGED);
        self.acc.remote.refresh().await;
        self.acc.remote.forget_who();
    }
}

fn is_remote_error(r: &R, key_text: &str) -> bool {
    r.json["error"].as_str().is_some_and(|e| e.contains(key_text))
}

// ====================================================================================================================================
// the listener

#[test]
fn the_remote_bind_is_loopback_only() {
    assert_eq!(parse_bind("").unwrap(), Some("127.0.0.1:8081".parse().unwrap()));
    assert_eq!(parse_bind("127.0.0.1:9000").unwrap(), Some("127.0.0.1:9000".parse().unwrap()));
    assert_eq!(parse_bind("[::1]:9000").unwrap(), Some("[::1]:9000".parse().unwrap()));
    assert_eq!(parse_bind("off").unwrap(), None);
    for no in ["0.0.0.0:8081", "192.168.1.5:8081", "[::]:8081", "100.101.102.103:8081", "localhost:8081", "8081", "nonsense"] {
        assert!(parse_bind(no).is_err(), "{no} must be refused");
    }
}

#[tokio::test]
async fn the_remote_listener_binds_loopback_and_needs_a_password_then_a_credential() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let t = boxed("socket", false);
    let l = tokio::net::TcpListener::bind(parse_bind("127.0.0.1:0").unwrap().unwrap()).await.unwrap();
    let addr = l.local_addr().unwrap();
    assert!(addr.ip().is_loopback());
    let (_stop_tx, stop_rx) = tokio::sync::watch::channel(false);
    tokio::spawn(crate::listen::serve(l, t.lan.clone().layer(axum::middleware::from_fn(mark_remote)), stop_rx));
    let get = |path: &'static str| async move {
        let mut c = tokio::net::TcpStream::connect(addr).await.unwrap();
        c.write_all(format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n").as_bytes()).await.unwrap();
        let mut out = String::new();
        c.read_to_string(&mut out).await.unwrap();
        out
    };
    // no password: 503 for everything but hello
    assert!(get("/api/status").await.starts_with("HTTP/1.1 503"), "no password");
    assert!(get("/api/hello").await.starts_with("HTTP/1.1 200"));
    t.set_password().await;
    // a password: no credential, no data (over a real socket, so the address the server sees is real)
    assert!(get("/api/status").await.starts_with("HTTP/1.1 401"), "a password and no credential");
    assert!(get("/api/mount/ports").await.starts_with("HTTP/1.1 401"));
    assert!(get("/api/hello").await.starts_with("HTTP/1.1 200"));
}

#[tokio::test]
async fn while_there_is_no_password_the_remote_listener_answers_503_to_everything_but_hello() {
    let t = boxed("nopw", true);
    t.running().await;
    for (m, p) in [("GET", "/api/status"), ("GET", "/api/auth/me"), ("POST", "/api/mount/slew"), ("GET", "/"), ("GET", "/api/remote"), ("GET", "/api/openapi.json"), ("PUT", "/api/auth/password"), ("POST", "/api/auth/login")] {
        let r = t.remote(m, p, &[], None).await;
        assert_eq!(r.status, StatusCode::SERVICE_UNAVAILABLE, "{m} {p}: {}", r.text);
        assert!(is_remote_error(&r, "password"), "{m} {p}: {}", r.text);
    }
    let r = t.remote("GET", "/api/hello", &[], None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    // the same requests on the LAN listener are the open box they always were
    assert_eq!(t.lan("GET", "/api/status", &[], None).await.status, StatusCode::OK);
    // even a mapped login cannot be in the table without a password, and a header does not open the remote listener
    let r = t.remote("GET", "/api/status", &[("tailscale-user-login", "alice@example.test")], None).await;
    assert_eq!(r.status, StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn the_remote_listener_asks_for_a_credential_and_its_cookies_are_secure() {
    let t = boxed("auth", true);
    t.running().await;
    t.set_password().await;
    let r = t.remote("GET", "/api/status", &[], None).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{}", r.text);
    // signing in with the password works there, and the cookie is Secure (the connection is HTTPS: Tailscale ended the TLS)
    let r = t.remote("POST", "/api/auth/login", &[("origin", TS_ORIGIN)], Some(json!({ "password": PW }))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let c = r.headers.get_all("set-cookie").iter().filter_map(|v| v.to_str().ok()).find(|c| c.starts_with("skyctl_session=")).unwrap().to_string();
    assert!(c.contains("; Secure") && c.contains("HttpOnly"), "{c}");
    let cookie = c.split(';').next().unwrap();
    let me = t.remote("GET", "/api/auth/me", &[("cookie", cookie)], None).await;
    assert_eq!(me.json["role"], "admin", "{}", me.text);
    // the same cookie on the LAN listener's cookie is not Secure
    let lan = t.lan("POST", "/api/auth/login", &[("origin", LAN_ORIGIN)], Some(json!({ "password": PW }))).await;
    let c2 = lan.headers.get_all("set-cookie").iter().filter_map(|v| v.to_str().ok()).find(|c| c.starts_with("skyctl_session=")).unwrap().to_string();
    assert!(!c2.contains("Secure"), "{c2}");
}

// ====================================================================================================================================
// the identity

#[tokio::test]
async fn a_mapped_login_on_the_remote_listener_gets_exactly_its_role() {
    let t = boxed("mapped", true);
    t.running().await;
    let admin = t.set_password().await;
    assert_eq!(t.map(&admin, json!({ "alice@example.test": "admin", "bob@example.test": "device" })).await.status, StatusCode::OK);
    let alice = [("tailscale-user-login", "alice@example.test")];
    let bob = [("tailscale-user-login", "Bob@Example.test")];
    let me = t.remote("GET", "/api/auth/me", &alice, None).await;
    assert_eq!((me.json["role"].as_str(), me.json["kind"].as_str(), me.json["label"].as_str()), (Some("admin"), Some("tailnet"), Some("alice@example.test")), "{}", me.text);
    let me = t.remote("GET", "/api/auth/me", &bob, None).await;
    assert_eq!(me.json["role"], "device", "the compare ignores case: {}", me.text);
    // the simulators' hooks exist on this box (SKYCTL_TEST_ROUTES) and are still not served to the tailnet
    let r = t.remote("POST", "/api/debug/sim-box-setup", &[("tailscale-user-login", "alice@example.test"), ("origin", TS_ORIGIN)], Some(json!({}))).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND, "{}", r.text);
    // a device may read the status but not the remote page, and not the table
    assert_eq!(t.remote("GET", "/api/status", &bob, None).await.status, StatusCode::OK);
    assert_eq!(t.remote("GET", "/api/remote", &bob, None).await.status, StatusCode::FORBIDDEN);
    assert_eq!(t.remote("GET", "/api/remote", &alice, None).await.status, StatusCode::OK);
    let put = t.remote("PUT", "/api/remote/identities", &[("tailscale-user-login", "Bob@Example.test"), ("origin", TS_ORIGIN)], Some(json!({ "identities": {} }))).await;
    assert_eq!(put.status, StatusCode::FORBIDDEN, "{}", put.text);
}

#[tokio::test]
async fn an_unmapped_login_a_missing_header_and_a_doubled_header_get_nothing() {
    let t = boxed("unmapped", true);
    t.running().await;
    let admin = t.set_password().await;
    assert_eq!(t.map(&admin, json!({ "alice@example.test": "admin" })).await.status, StatusCode::OK);
    // someone on the tailnet who is not in the table
    let r = t.remote("GET", "/api/status", &[("tailscale-user-login", "mallory@example.test")], None).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{}", r.text);
    // a tagged device: Tailscale sends no login; or the placeholder, which is never a person
    assert_eq!(t.remote("GET", "/api/status", &[], None).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(t.remote("GET", "/api/status", &[("tailscale-user-login", "tagged-devices")], None).await.status, StatusCode::UNAUTHORIZED);
    // two logins in one request are not what Tailscale sends
    let h = [("tailscale-user-login", "alice@example.test"), ("tailscale-user-login", "mallory@example.test")];
    assert_eq!(t.remote("GET", "/api/status", &h, None).await.status, StatusCode::UNAUTHORIZED);
    // nothing, not even an invalid-login error: the mapping of a login that looks like another is not a guess
    assert_eq!(t.remote("GET", "/api/status", &[("tailscale-user-login", "alice@example.test.evil")], None).await.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_forged_login_header_on_the_lan_listener_is_ignored() {
    let t = boxed("forged", true);
    t.running().await;
    let admin = t.set_password().await;
    assert_eq!(t.map(&admin, json!({ "alice@example.test": "admin" })).await.status, StatusCode::OK);
    let forged = [("tailscale-user-login", "alice@example.test"), ("tailscale-user-name", "Alice")];
    // from the LAN
    let r = t.lan("GET", "/api/status", &forged, None).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{}", r.text);
    let r = t.lan("PUT", "/api/remote/identities", &[("tailscale-user-login", "alice@example.test"), ("origin", LAN_ORIGIN)], Some(json!({ "identities": { "eve@example.test": "admin" } }))).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{}", r.text);
    // from the loopback address, on the LAN listener (a process on the box, or a tunnel that is not `tailscale serve`)
    let r = send(&t.lan, "GET", "/api/status", &[("host", LAN_HOST), forged[0]], None, "127.0.0.1", "127.0.0.1").await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{}", r.text);
    // from a tailnet address: the header still means nothing, only whois does (and Alice's phone is not Mallory's)
    let r = t.lan_from_tailnet("100.100.0.99", BOX_TAILNET_IP, "/api/status", &forged).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{}", r.text);
}

#[tokio::test]
async fn a_peer_that_whois_names_is_recognised_on_the_lan_listener_only_at_the_boxs_own_tailnet_address() {
    let t = boxed("whois", true);
    t.running().await;
    let admin = t.set_password().await;
    assert_eq!(t.map(&admin, json!({ "alice@example.test": "admin" })).await.status, StatusCode::OK);
    // Alice's phone, at the box's tailnet address: whois names her, the table maps her
    let r = t.lan_from_tailnet(ALICE_PHONE, BOX_TAILNET_IP, "/api/auth/me", &[]).await;
    assert_eq!((r.status, r.json["role"].as_str(), r.json["kind"].as_str()), (StatusCode::OK, Some("admin"), Some("tailnet")), "{}", r.text);
    // the same peer at a LAN address of the box (it cannot, but the rule does not rely on that): no
    let r = t.lan_from_tailnet(ALICE_PHONE, "192.168.1.10", "/api/status", &[]).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{}", r.text);
    // an address of the tailnet range that is not the box's own
    let r = t.lan_from_tailnet(ALICE_PHONE, "100.64.0.50", "/api/status", &[]).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{}", r.text);
    // an address in 100.64.0.0/10 that whois does not know (carrier-grade NAT): nothing
    let r = t.lan_from_tailnet("100.100.0.99", BOX_TAILNET_IP, "/api/status", &[]).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{}", r.text);
    let r = t.lan_from_tailnet("100.100.0.99", "192.168.1.10", "/api/status", &[]).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{}", r.text);
    // a tagged device has no user
    let r = t.lan_from_tailnet("100.100.0.8", BOX_TAILNET_IP, "/api/status", &[]).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{}", r.text);
    // a known person who is not in the table
    t.map(&admin, json!({})).await;
    t.acc.remote.forget_who();
    let r = t.lan_from_tailnet(ALICE_PHONE, BOX_TAILNET_IP, "/api/status", &[]).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{}", r.text);
}

#[tokio::test]
async fn without_tailscale_no_tailnet_peer_is_recognised() {
    let t = boxed("nots", false);
    let admin = t.set_password().await;
    assert_eq!(t.map(&admin, json!({ "alice@example.test": "admin" })).await.status, StatusCode::OK);
    let r = t.lan_from_tailnet(ALICE_PHONE, BOX_TAILNET_IP, "/api/status", &[]).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{}", r.text);
}

#[tokio::test]
async fn a_login_through_the_tailnet_still_obeys_the_origin_rule_for_changes() {
    let t = boxed("origin", true);
    let admin = t.set_password().await;
    assert_eq!(t.map(&admin, json!({ "alice@example.test": "admin" })).await.status, StatusCode::OK);
    // the box has not read its MagicDNS name yet: the Host is refused (DNS rebinding)
    let alice = [("tailscale-user-login", "alice@example.test")];
    assert_eq!(t.remote("GET", "/api/remote", &alice, None).await.status, StatusCode::MISDIRECTED_REQUEST);
    t.running().await;
    assert_eq!(t.remote("GET", "/api/remote", &alice, None).await.status, StatusCode::OK);
    let body = json!({ "identities": { "alice@example.test": "admin", "carol@example.test": "device" } });
    // a page of another site in the tailnet user's browser (the identity header rides along): refused
    let h = [("tailscale-user-login", "alice@example.test"), ("origin", "https://evil.example")];
    assert_eq!(t.remote("PUT", "/api/remote/identities", &h, Some(body.clone())).await.status, StatusCode::FORBIDDEN);
    let h = [("tailscale-user-login", "alice@example.test"), ("origin", "null")];
    assert_eq!(t.remote("PUT", "/api/remote/identities", &h, Some(body.clone())).await.status, StatusCode::FORBIDDEN);
    // a change with no Origin at all is not what a page sends: refused as well (a script uses a token)
    assert_eq!(t.remote("PUT", "/api/remote/identities", &alice, Some(body.clone())).await.status, StatusCode::FORBIDDEN);
    // the page itself
    let h = [("tailscale-user-login", "alice@example.test"), ("origin", TS_ORIGIN)];
    assert_eq!(t.remote("PUT", "/api/remote/identities", &h, Some(body)).await.status, StatusCode::OK);
    // other MagicDNS names are not the box's
    let r = send(&t.remote, "GET", "/api/status", &[("host", "other.tail-example.ts.net"), alice[0]], None, "127.0.0.1", "127.0.0.1").await;
    assert_eq!(r.status, StatusCode::MISDIRECTED_REQUEST);
}

#[tokio::test]
async fn the_table_is_checked_when_it_is_set() {
    let t = boxed("table", false);
    // an open box takes no table
    let r = t.lan("PUT", "/api/remote/identities", &[("origin", LAN_ORIGIN)], Some(json!({ "identities": {} }))).await;
    assert_eq!(r.status, StatusCode::CONFLICT, "{}", r.text);
    let admin = t.set_password().await;
    for (login, role) in [("alice", "admin"), ("tagged-devices", "admin"), ("a b@example.test", "admin"), ("", "admin"), ("alice@example.test", "root"), ("alice@example.test", "controller"), ("alice@example.test", "")] {
        let r = t.map(&admin, json!({ login: role })).await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{login:?} {role:?}: {}", r.text);
    }
    let many: serde_json::Map<String, Value> = (0..=MAX_IDENTITIES).map(|i| (format!("u{i}@example.test"), json!("device"))).collect();
    assert_eq!(t.map(&admin, Value::Object(many)).await.status, StatusCode::BAD_REQUEST);
    assert!(t.acc.store.tailscale_identities().is_empty(), "a refused table changes nothing");
    let r = t.map(&admin, json!({ "Alice@Example.test": "admin", "bob@github": "device" })).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json["identities"]["alice@example.test"], "admin");
    assert_eq!(t.acc.store.tailscale_role("ALICE@example.test"), Some(Role::Admin));
    // the audit log says that it changed and how many, and never which logins
    let log = serde_json::to_string(&t.acc.audit.read(0, 100).events).unwrap();
    assert!(log.contains("tailnet_identities_changed"), "{log}");
    assert!(!log.contains("alice@example.test") && !log.contains("bob@github"), "{log}");
    // the table is in auth.json (0600) and survives a restart
    let again = skyctl_access::store::Store::open(t.acc.store.dir());
    assert_eq!(again.tailscale_role("bob@github"), Some(Role::Device));
}

#[tokio::test]
async fn a_role_taken_away_ends_what_the_login_had_open() {
    let t = boxed("alive", true);
    t.running().await;
    let admin = t.set_password().await;
    t.map(&admin, json!({ "alice@example.test": "admin" })).await;
    let who = crate::access_http::Principal { kind: crate::access_http::PKind::Tailnet, role: Some(Role::Admin), id: Some("tn:alice@example.test".into()), label: "alice@example.test".into(), ambient: true };
    assert!(t.acc.principal_alive(&who));
    t.map(&admin, json!({ "alice@example.test": "device" })).await;
    assert!(!t.acc.principal_alive(&who), "the role changed");
    t.map(&admin, json!({})).await;
    assert!(!t.acc.principal_alive(&who), "the login is gone");
}

// ====================================================================================================================================
// the reset

#[tokio::test]
async fn a_password_reset_clears_the_mappings() {
    // 1. the password is removed (what the boot-file reset does too)
    let t = boxed("reset-remove", false);
    let admin = t.set_password().await;
    t.map(&admin, json!({ "alice@example.test": "admin" })).await;
    let r = t.lan("DELETE", "/api/auth/password", &[("cookie", &admin), ("origin", LAN_ORIGIN)], Some(json!({ "current": PW }))).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "{}", r.text);
    assert!(t.acc.store.tailscale_identities().is_empty());
    t.set_password().await;
    assert!(t.acc.store.tailscale_identities().is_empty(), "a new password does not bring the table back");

    // 2. the reset code of `sudo skyctl-server --reset-password`
    let t = boxed("reset-code", true);
    let admin = t.set_password().await;
    t.map(&admin, json!({ "alice@example.test": "admin" })).await;
    let code = skyctl_access::reset::issue_code(t.acc.store.dir(), skyctl_access::unix_now()).unwrap();
    let r = t.lan("PUT", "/api/auth/password", &[("origin", LAN_ORIGIN)], Some(json!({ "new": "another long password", "reset_code": code }))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert!(t.acc.store.tailscale_identities().is_empty(), "the code reset ended the mappings");
    // and a mapped login no longer gets in
    t.running().await;
    assert_eq!(t.remote("GET", "/api/status", &[("tailscale-user-login", "alice@example.test")], None).await.status, StatusCode::UNAUTHORIZED);

    // 3. an ordinary change of the password by an admin keeps the table (nothing was lost, nobody was locked out)
    let t = boxed("reset-change", false);
    let admin = t.set_password().await;
    t.map(&admin, json!({ "alice@example.test": "admin" })).await;
    let r = t.lan("PUT", "/api/auth/password", &[("cookie", &admin), ("origin", LAN_ORIGIN)], Some(json!({ "new": "a second long password", "current": PW }))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(t.acc.store.tailscale_role("alice@example.test"), Some(Role::Admin));
}

// ====================================================================================================================================
// what `GET /api/remote` says, for each state of the fake tailscale

async fn remote_page(t: &T, admin: &str) -> Value {
    let r = t.lan("GET", "/api/remote", &[("cookie", admin)], None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    r.json
}

#[tokio::test]
async fn the_remote_page_reads_every_state_of_tailscale() {
    // not installed
    let t = boxed("page-none", false);
    let admin = t.set_password().await;
    let v = remote_page(&t, &admin).await;
    assert_eq!(v["tailscale"]["state"], "not_installed");
    assert_eq!(v["tailscale"]["serving"], Value::Null);
    assert_eq!(v["password_set"], true);
    assert_eq!(v["listener"]["bound"], false, "this test never bound the listener");
    assert!(v["identities"].as_object().unwrap().is_empty());

    // installed
    let t = boxed("page-states", true);
    let admin = t.set_password().await;
    // needs login: the link is offered
    put(&t.ts, "status.json", NEEDS_LOGIN);
    let v = remote_page(&t, &admin).await;
    assert_eq!(v["tailscale"]["state"], "needs_login");
    assert_eq!(v["tailscale"]["auth_url"], "https://login.example.test/a/abc123");
    assert_eq!(v["tailscale"]["serving"], false);
    // stopped
    put(&t.ts, "status.json", STOPPED);
    assert_eq!(remote_page(&t, &admin).await["tailscale"]["state"], "stopped");
    // running, HTTPS on, served, no funnel
    put(&t.ts, "status.json", RUNNING);
    put(&t.ts, "serve.json", SERVE_ON);
    let v = remote_page(&t, &admin).await;
    let ts = &v["tailscale"];
    assert_eq!(ts["state"], "running");
    assert_eq!(ts["dns_name"], TS_HOST);
    assert_eq!(ts["https"], true);
    assert_eq!(ts["serving"], true);
    assert_eq!(ts["funnel"], false);
    assert_eq!(ts["key_expiry"], "2027-06-01T10:00:00Z");
    assert_eq!(ts["login"], "alice@example.test");
    assert_eq!(ts["ips"][0], BOX_TAILNET_IP);
    // a funnel that somebody turned on is reported, never hidden
    put(&t.ts, "serve.json", SERVE_FUNNEL);
    assert_eq!(remote_page(&t, &admin).await["tailscale"]["funnel"], true);
    // no certificates: HTTPS off
    put(&t.ts, "status.json", NO_CERTS);
    put(&t.ts, "serve.json", "{}");
    let v = remote_page(&t, &admin).await;
    assert_eq!(v["tailscale"]["https"], false);
    assert_eq!(v["tailscale"]["serving"], false);
    assert_eq!(v["tailscale"]["key_expiry"], Value::Null);
    // the daemon does not answer: unknown, with the reason, never "running"
    put(&t.ts, "status.fail", "");
    let v = remote_page(&t, &admin).await;
    assert_eq!(v["tailscale"]["state"], "unknown");
    assert!(v["tailscale"]["error"].as_str().unwrap().contains("tailscaled"), "{v}");
    // the box's names for the Host list follow what was last read
    std::fs::remove_file(t.ts.join("status.fail")).unwrap();
    put(&t.ts, "status.json", RUNNING);
    remote_page(&t, &admin).await;
    assert!(t.acc.host_allowed(TS_HOST, false) && t.acc.host_allowed("SKYCTL-AB12.tail-example.ts.net.", false));
    assert!(!t.acc.host_allowed("evil.tail-example.ts.net", false));
}

#[tokio::test]
async fn only_an_admin_reads_the_remote_page() {
    let t = boxed("page-role", false);
    let admin = t.set_password().await;
    let r = t.lan("POST", "/api/auth/pairing", &[("cookie", &admin), ("origin", LAN_ORIGIN)], Some(json!({ "label": "phone" }))).await;
    let code = r.json["code"].as_str().unwrap().to_string();
    let c = send(&t.lan, "POST", "/api/auth/pair", &[("host", LAN_HOST), ("origin", LAN_ORIGIN)], Some(json!({ "code": code })), "10.0.0.7", "192.168.1.10").await;
    assert_eq!(c.status, StatusCode::OK, "{}", c.text);
    let device = c.headers.get_all("set-cookie").iter().filter_map(|v| v.to_str().ok()).find(|c| c.starts_with("skyctl_session=")).unwrap().split(';').next().unwrap().to_string();
    assert_eq!(t.lan("GET", "/api/remote", &[("cookie", &device)], None).await.status, StatusCode::FORBIDDEN);
    assert_eq!(t.lan("GET", "/api/remote", &[], None).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(t.lan("GET", "/api/remote", &[("cookie", &admin)], None).await.status, StatusCode::OK);
}

// ====================================================================================================================================
// small pieces

#[test]
fn the_address_behind_the_proxy_is_the_tailnet_peer_when_it_is_one() {
    let mut h = HeaderMap::new();
    let lo: Option<IpAddr> = Some("127.0.0.1".parse().unwrap());
    assert_eq!(forwarded_peer(&h, lo), lo);
    h.insert("x-forwarded-for", "100.100.0.7".parse().unwrap());
    assert_eq!(forwarded_peer(&h, lo), Some("100.100.0.7".parse().unwrap()));
    // an earlier entry is the client's own claim; the last one is what Tailscale saw
    h.insert("x-forwarded-for", "1.2.3.4, 100.100.0.7".parse().unwrap());
    assert_eq!(forwarded_peer(&h, lo), Some("100.100.0.7".parse().unwrap()));
    // an address outside the tailnet's range is not believed
    h.insert("x-forwarded-for", "100.100.0.7, 8.8.8.8".parse().unwrap());
    assert_eq!(forwarded_peer(&h, lo), lo);
    h.insert("x-forwarded-for", "nonsense".parse().unwrap());
    assert_eq!(forwarded_peer(&h, lo), lo);
}

#[test]
fn the_login_header_is_one_plausible_login() {
    let mut h = HeaderMap::new();
    assert_eq!(header_login(&h), None);
    h.insert("tailscale-user-login", "Alice@Example.test".parse().unwrap());
    assert_eq!(header_login(&h).as_deref(), Some("alice@example.test"));
    h.append("tailscale-user-login", "bob@example.test".parse().unwrap());
    assert_eq!(header_login(&h), None, "two values");
    h.clear();
    h.insert("tailscale-user-login", "tagged-devices".parse().unwrap());
    assert_eq!(header_login(&h), None);
}

#[test]
fn the_fake_tailscale_is_found_on_the_path_it_is_given_and_a_missing_one_is_not_installed() {
    let d = fake_dir("fakebin", true);
    put(&d, "status.json", RUNNING);
    let ts = Tailscale::new(Some(d.clone().into_os_string()));
    assert!(ts.installed());
    let t = tailscale::parse_status(&ts.status_json().unwrap()).unwrap();
    assert_eq!(t.state, TsState::Running);
    assert!(matches!(ts.whois_json("100.100.0.7".parse().unwrap()), Err(tailscale::RunError::Failed(Some(1), _))), "no file for that address: the command fails");
    assert!(!Tailscale::new(Some(fake_dir("nobin", false).into_os_string())).installed());
}

#[test]
fn the_table_is_in_the_store_and_the_boot_file_reset_empties_it() {
    let d = tmp("store-reset");
    let s = skyctl_access::store::Store::open(&d);
    s.set_password(skyctl_access::store::hash_password("a long enough password").unwrap(), None, false).unwrap();
    s.set_tailscale_identities([("Alice@Example.test".to_string(), Role::Admin)].into()).unwrap();
    assert_eq!(skyctl_access::store::Store::open(&d).tailscale_role("alice@example.test"), Some(Role::Admin));
    skyctl_access::store::Store::reset_dir(&d).unwrap();
    let after = skyctl_access::store::Store::open(&d);
    assert!(after.tailscale_identities().is_empty() && after.is_open());
    // the file holds no password hash after the reset and nothing of the table
    let text = std::fs::read_to_string(d.join("auth.json")).unwrap();
    assert!(!text.contains("alice@example.test"), "{text}");
}
