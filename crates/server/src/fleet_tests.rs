//! The security tests of the fleet (ADR 0093): what a box lets another box's page do, and above all what it refuses. A child of `access_tests.rs`
//! (it uses its box, its caller and its password).

use super::*;

/// The origin of the other box's page (the home box), and the address this box is called by.
const HOME: &str = "http://garden-pi.local:8080";
const OTHER: &str = "http://dome-nuc.local:8080";

fn fleet_box(name: &str) -> T {
    let dir = tmp(name);
    let storage = Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
    let (h, _t) = crate::engine::spawn(storage.clone(), Default::default(), Default::default());
    storage.protect(&dir.join("state"));
    let acc = Access::new(&dir.join("state"), h.journal.clone());
    let app = router(AppState { engine: h.clone(), storage, stretch: Default::default(), demand: Default::default(), opts: Options { fleet: true, ..Default::default() }, access: acc.clone() }, dir.clone());
    T { app, acc, h, dir }
}

async fn code(t: &T, admin: &str) -> String {
    let r = t.browser(admin, "POST", "/api/auth/pairing", Some(json!({ "label": "other box" }))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    r.json["code"].as_str().unwrap().to_string()
}

async fn preflight(t: &T, path: &str, origin: &str) -> R {
    let method = if path.contains("/auth/") { "POST" } else { "GET" };
    preflight_for(t, method, path, origin).await
}

async fn preflight_for(t: &T, method: &str, path: &str, origin: &str) -> R {
    t.send("OPTIONS", path, &[("origin", origin), ("access-control-request-method", method)], None).await
}

fn allowed(r: &R) -> Option<&str> {
    assert!(r.headers.get("access-control-allow-credentials").is_none(), "cookies never cross origins");
    r.headers.get("access-control-allow-origin").and_then(|v| v.to_str().ok())
}

/// Pairs from `origin`'s page: the key.
async fn pair_from(t: &T, admin: &str, origin: &str) -> String {
    let code = code(t, admin).await;
    let r = t.send("POST", "/api/auth/pair", &[("origin", origin)], Some(json!({ "code": code, "label": "home", "token": true }))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(allowed(&r), Some(origin));
    assert!(r.headers.get("set-cookie").is_none());
    r.json["token"].as_str().unwrap().to_string()
}

fn bearer(token: &str) -> String {
    format!("Bearer {token}")
}

#[tokio::test]
async fn with_the_fleet_off_a_box_is_as_it_was() {
    let t = boxed("fleet-off");
    let admin = t.set_password(PW).await;
    // no preflight, no pairing from another page, even with a good code
    assert_eq!(allowed(&preflight(&t, "/api/auth/pair", HOME).await), None);
    let c = code(&t, &admin).await;
    let r = t.send("POST", "/api/auth/pair", &[("origin", HOME)], Some(json!({ "code": c, "token": true }))).await;
    assert_eq!((r.status, allowed(&r)), (StatusCode::FORBIDDEN, None), "{}", r.text);
    // the routes are not there
    for (m, p) in [("GET", "/api/glance"), ("GET", "/api/fleet/peers"), ("GET", "/api/boxes/nearby")] {
        assert_eq!(t.browser(&admin, m, p, None).await.status, StatusCode::NOT_FOUND, "{p}");
    }
    assert_eq!(t.browser(&admin, "POST", "/api/fleet/peers", Some(json!({ "origin": OTHER }))).await.status, StatusCode::NOT_FOUND);
    // a list left in the file from a run with the fleet on is not used: no header names it
    t.acc.store.set_fleet_peers(vec![skyctl_access::store::FleetPeer { origin: OTHER.to_string(), ..Default::default() }]).unwrap();
    let page = t.browser(&admin, "GET", "/", None).await;
    assert!(!page.headers["content-security-policy"].to_str().unwrap().contains("dome-nuc"));
    // a key bound to an origin is not an allowed origin
    let (key, _) = t.acc.store.create_token_for_origin("home", Some(30), Some(HOME), skyctl_access::unix_now()).unwrap();
    let r = t.send("GET", "/api/status", &[("origin", HOME), ("authorization", &bearer(&key))], None).await;
    assert_eq!(allowed(&r), None);
    assert_eq!(allowed(&preflight(&t, "/api/status", HOME).await), None);
    assert!(t.send("GET", "/api/status", &[("cookie", &admin), ("origin", ORIGIN)], None).await.json.get("fleet").is_none());
}

#[tokio::test]
async fn a_code_typed_on_another_boxs_page_gives_a_key_for_that_page_only_until_it_is_revoked() {
    let t = fleet_box("fleet-pair");
    let admin = t.set_password(PW).await;
    // before pairing, only the pairing route answers the other page
    let pre = preflight(&t, "/api/auth/pair", HOME).await;
    assert_eq!((pre.status, allowed(&pre)), (StatusCode::NO_CONTENT, Some(HOME)));
    for p in ["/api/status", "/api/glance", "/api/mount/goto", "/api/auth/password", "/api/auth/pairing", "/api/auth/pair/", "/api/auth/pairX"] {
        assert_eq!(allowed(&preflight(&t, p, HOME).await), None, "{p}");
    }
    let key = pair_from(&t, &admin, HOME).await;
    // the page may now ask with its key, and is answered
    assert_eq!(allowed(&preflight(&t, "/api/glance", HOME).await), Some(HOME));
    let r = t.send("GET", "/api/glance", &[("origin", HOME), ("authorization", &bearer(&key))], None).await;
    assert_eq!((r.status, allowed(&r)), (StatusCode::OK, Some(HOME)), "{}", r.text);
    assert!(r.json["box_id"].as_str().unwrap().starts_with("b_"));
    // no other page: not by preflight, and not with the key in hand
    assert_eq!(allowed(&preflight(&t, "/api/glance", OTHER).await), None);
    let r = t.send("GET", "/api/glance", &[("origin", OTHER), ("authorization", &bearer(&key))], None).await;
    assert_eq!((r.status, allowed(&r)), (StatusCode::FORBIDDEN, None));
    // the origin alone is worth nothing: no key, and nothing a browser sends by itself
    let r = t.send("GET", "/api/glance", &[("origin", HOME)], None).await;
    assert!(r.status == StatusCode::FORBIDDEN || r.status == StatusCode::UNAUTHORIZED, "{}", r.status);
    assert_eq!(allowed(&r), None);
    let r = t.send("POST", "/api/capture/stop", &[("origin", HOME), ("cookie", &admin)], None).await;
    assert_eq!((r.status, allowed(&r)), (StatusCode::FORBIDDEN, None), "the admin's cookie stays the box's own page's");
    let r = t.send("GET", "/api/status", &[("origin", HOME), ("authorization", &basic(PW))], None).await;
    assert_eq!((r.status, allowed(&r)), (StatusCode::FORBIDDEN, None));
    // the key is a device's: it names no other box and opens no security route
    for (m, p) in [("GET", "/api/security"), ("POST", "/api/fleet/peers"), ("POST", "/api/auth/pairing"), ("GET", "/api/auth/sessions")] {
        let r = t.send(m, p, &[("origin", HOME), ("authorization", &bearer(&key))], Some(json!({ "origin": OTHER }))).await;
        assert_eq!(r.status, StatusCode::FORBIDDEN, "{m} {p}: {}", r.text);
    }
    // revoked: the page is a stranger again
    let id = t.browser(&admin, "GET", "/api/auth/tokens", None).await.json[0]["id"].as_str().unwrap().to_string();
    assert_eq!(t.browser(&admin, "DELETE", &format!("/api/auth/tokens/{id}"), None).await.status, StatusCode::NO_CONTENT);
    assert_eq!(allowed(&preflight(&t, "/api/glance", HOME).await), None);
    let r = t.send("GET", "/api/glance", &[("origin", HOME), ("authorization", &bearer(&key))], None).await;
    assert_eq!(allowed(&r), None);
    assert_ne!(r.status, StatusCode::OK);
}

#[tokio::test]
async fn a_key_ends_with_a_password_change_and_can_end_itself_but_nothing_else() {
    let t = fleet_box("fleet-end");
    let admin = t.set_password(PW).await;
    let key = pair_from(&t, &admin, HOME).await;
    let r = t.browser(&admin, "PUT", "/api/auth/password", Some(json!({ "new": "another long password", "current": PW }))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(allowed(&preflight(&t, "/api/glance", HOME).await), None);
    assert_ne!(t.send("GET", "/api/glance", &[("authorization", &bearer(&key))], None).await.status, StatusCode::OK);

    // a script's token is not a fleet key
    let (script, _) = t.token(&admin).await;
    assert_eq!(t.send("DELETE", "/api/fleet/key", &[("authorization", &bearer(&script))], None).await.status, StatusCode::BAD_REQUEST);
    assert_eq!(t.browser(&admin, "DELETE", "/api/fleet/key", None).await.status, StatusCode::BAD_REQUEST);
    let key = pair_from(&t, &admin, HOME).await;
    let again = pair_from(&t, &admin, HOME).await;
    assert_ne!(t.send("GET", "/api/glance", &[("authorization", &bearer(&key))], None).await.status, StatusCode::OK, "pairing again replaces the key of that page");
    let r = t.send("DELETE", "/api/fleet/key", &[("origin", HOME), ("authorization", &bearer(&again))], None).await;
    assert_eq!((r.status, allowed(&r)), (StatusCode::NO_CONTENT, Some(HOME)), "{}", r.text);
    assert_eq!(allowed(&preflight(&t, "/api/glance", HOME).await), None);
}

#[tokio::test]
async fn pairing_from_another_page_refuses_strangers_cookies_and_guesses() {
    let t = fleet_box("fleet-refuse");
    let admin = t.set_password(PW).await;
    let c = code(&t, &admin).await;
    // a public web site, an opaque origin, an IPv6 literal, a name that only looks local
    for bad in ["https://example.com", "null", "http://8.8.8.8", "http://evil.local.example.com", "http://[::1]:8080", "https://anyone.other-net.ts.net"] {
        assert_eq!(allowed(&preflight(&t, "/api/auth/pair", bad).await), None, "{bad}");
        let r = t.send("POST", "/api/auth/pair", &[("origin", bad)], Some(json!({ "code": c, "token": true }))).await;
        assert_eq!((r.status, allowed(&r)), (StatusCode::FORBIDDEN, None), "{bad}: {}", r.text);
    }
    // a cookie is never asked for across origins
    let r = t.send("POST", "/api/auth/pair", &[("origin", HOME)], Some(json!({ "code": c }))).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN, "{}", r.text);
    assert!(r.headers.get("set-cookie").is_none());
    // and a request that carries the box's cookie from another page is refused outright
    let r = t.send("POST", "/api/auth/pair", &[("origin", HOME), ("cookie", &admin)], Some(json!({ "code": c, "token": true }))).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN, "{}", r.text);
    // none of that used the code up
    let r = t.send("POST", "/api/auth/pair", &[("origin", HOME)], Some(json!({ "code": c, "token": true }))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    // wrong codes are counted and limited as on the box's own page
    let _ = code(&t, &admin).await;
    let mut last = StatusCode::OK;
    for _ in 0..40 {
        last = t.from("10.0.0.66", "POST", "/api/auth/pair", &[("origin", HOME)], Some(json!({ "code": "000000", "token": true }))).await.status;
        if last == StatusCode::TOO_MANY_REQUESTS {
            break;
        }
    }
    assert_eq!(last, StatusCode::TOO_MANY_REQUESTS);
    // the Host check stays: a page that names this box by a name it does not have gets nothing
    let r = t.send("OPTIONS", "/api/auth/pair", &[("origin", HOME), ("host", "attacker.example.com")], None).await;
    assert_eq!((r.status, allowed(&r)), (StatusCode::MISDIRECTED_REQUEST, None));
}

#[tokio::test]
async fn an_open_box_pairs_nobody() {
    let t = fleet_box("fleet-open");
    let r = t.send("POST", "/api/auth/pair", &[("origin", HOME)], Some(json!({ "code": "123456", "token": true }))).await;
    assert_eq!(r.status, StatusCode::CONFLICT, "{}", r.text);
}

#[tokio::test]
async fn the_policy_names_each_peer_for_a_signed_in_page_and_nobody_else() {
    let t = fleet_box("fleet-csp");
    let admin = t.set_password(PW).await;
    let csp = |r: &R| r.headers["content-security-policy"].to_str().unwrap().to_string();
    for bad in ["*", "http://*", "https://example.com", "http://x.local; script-src *", "http://8.8.8.8", "ws://x.local"] {
        let r = t.browser(&admin, "POST", "/api/fleet/peers", Some(json!({ "origin": bad }))).await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{bad}: {}", r.text);
    }
    // nobody signed out, no device, and no page of another site may change the list
    assert_eq!(t.send("POST", "/api/fleet/peers", &[("origin", ORIGIN)], Some(json!({ "origin": OTHER }))).await.status, StatusCode::UNAUTHORIZED);
    let device = t.pair(&admin, "phone").await;
    assert_eq!(t.browser(&device, "POST", "/api/fleet/peers", Some(json!({ "origin": OTHER }))).await.status, StatusCode::FORBIDDEN);
    assert_eq!(t.send("POST", "/api/fleet/peers", &[("origin", OTHER), ("cookie", &admin)], Some(json!({ "origin": OTHER }))).await.status, StatusCode::FORBIDDEN);
    let r = t.browser(&admin, "POST", "/api/fleet/peers", Some(json!({ "origin": "HTTP://Dome-NUC.local:8080/" }))).await;
    assert_eq!(r.json["peers"], json!([{ "origin": OTHER, "box_id": "", "name": "", "scope_id": "" }]), "{}", r.text);
    let page = t.browser(&admin, "GET", "/", None).await;
    assert!(csp(&page).contains(&format!("connect-src 'self' {OTHER};")), "{}", csp(&page));
    assert!(!csp(&page).contains('*'));
    // only connect-src: pictures of another box come by fetch
    assert!(csp(&page).contains("img-src 'self' data: blob:;"));
    assert!(!csp(&t.send("GET", "/", &[], None).await).contains("dome-nuc"), "a stranger is not told the other boxes");
    assert_eq!(t.browser(&admin, "DELETE", "/api/fleet/peers", Some(json!({ "origin": OTHER }))).await.json["peers"], json!([]));
    assert!(!csp(&t.browser(&admin, "GET", "/", None).await).contains("dome-nuc"));
}

#[tokio::test]
async fn the_glance_carries_nothing_private() {
    let t = fleet_box("fleet-glance");
    let r = t.send("GET", "/api/glance", &[], None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let dir = t.dir.to_string_lossy().to_string();
    for word in ["latitude", "longitude", "serial", "path", "mount_point", dir.as_str()] {
        assert!(!r.text.contains(word), "{word}: {}", r.text);
    }
    assert_eq!(r.json["state"], "idle");
}

/// The key of another box's page only watches (owner's decision 2026-12-23): whatever its role, with or without an Origin, fleet on or off.
#[tokio::test]
async fn a_fleet_key_only_watches() {
    let t = fleet_box("fleet-watch");
    let admin = t.set_password(PW).await;
    let key = pair_from(&t, &admin, HOME).await;
    let b = bearer(&key);
    for (m, p) in [("POST", "/api/focuser/move"), ("POST", "/api/mount/park"), ("POST", "/api/mount/goto"), ("POST", "/api/capture/stop"), ("PUT", "/api/box"), ("GET", "/api/status"), ("GET", "/api/box"), ("GET", "/api/debug/state"), ("GET", "/api/ws"), ("GET", "/api/fleet/peers"), ("POST", "/api/glance"), ("DELETE", "/api/fleet/peers"), ("GET", "/")] {
        for origin in [Some(HOME), None] {
            let mut h = vec![("authorization", b.as_str())];
            h.extend(origin.map(|o| ("origin", o)));
            let r = t.send(m, p, &h, Some(json!({ "steps": 100, "name": "x", "origin": OTHER }))).await;
            assert_eq!(r.status, StatusCode::FORBIDDEN, "{m} {p} {origin:?}: {} {}", r.status, r.text);
            assert_eq!(allowed(&r), origin, "{m} {p}: the page may read the refusal");
        }
        assert_eq!(allowed(&preflight_for(&t, m, p, HOME).await), None, "preflight {m} {p}");
    }
    for p in ["/api/hello", "/api/glance", "/snapshot.jpg"] {
        let pre = preflight_for(&t, "GET", p, HOME).await;
        assert_eq!((allowed(&pre), pre.headers["access-control-allow-methods"].to_str().unwrap()), (Some(HOME), "GET, DELETE"), "{p}");
        assert_eq!(allowed(&preflight_for(&t, "POST", p, HOME).await), None, "{p}");
        let r = t.send("GET", p, &[("origin", HOME), ("authorization", &b)], None).await;
        assert!(r.status != StatusCode::FORBIDDEN && r.status != StatusCode::UNAUTHORIZED, "{p}: {} {}", r.status, r.text);
    }
    assert_eq!(allowed(&preflight_for(&t, "DELETE", "/api/fleet/key", HOME).await), Some(HOME));
    // the same key on a box whose fleet was switched off again (the same access file)
    t.acc.set_fleet(false);
    assert_eq!(t.send("POST", "/api/mount/park", &[("authorization", &b)], Some(json!({}))).await.status, StatusCode::FORBIDDEN);
    assert_eq!(allowed(&preflight_for(&t, "GET", "/api/glance", HOME).await), None);
}

/// What a key reaches is written in `api-routes.json`: a watch key is walked over every route the box has, and only the four of the owner's
/// decision answer it. Rights this build does not know reach nothing.
#[tokio::test]
async fn a_watch_key_reaches_exactly_the_routes_marked_for_it() {
    use crate::access_http::key_may;
    let t = fleet_box("fleet-walk");
    let admin = t.set_password(PW).await;
    let key = pair_from(&t, &admin, HOME).await;
    let marked: std::collections::BTreeSet<String> = crate::openapi::route_table().iter().filter(|r| r.remote.is_some()).map(|r| format!("{} {} {}", r.method, r.path, r.remote.as_deref().unwrap())).collect();
    let want = ["GET /api/hello watch", "GET /api/glance watch", "GET /snapshot.jpg watch", "DELETE /api/fleet/key watch"].map(String::from).into_iter().collect();
    assert_eq!(marked, want);
    for r in crate::openapi::route_table() {
        let path: Vec<&str> = r.path.split('/').map(|p| if p.starts_with(':') || p.starts_with('*') { "x" } else { p }).collect();
        let (path, m) = (path.join("/"), axum::http::Method::from_bytes(r.method.as_bytes()).unwrap());
        let resolved = t.acc.resolve(&m, &path);
        assert_eq!(key_may("watch", &r.method, &resolved), r.remote.is_some(), "{} {}", r.method, r.path);
        for other in ["manage", "link", "", "WATCH"] {
            assert!(!key_may(other, &r.method, &resolved), "{other} {} {}", r.method, r.path);
        }
        if r.remote.is_none() {
            let res = t.send(&r.method, &path, &[("authorization", &bearer(&key))], Some(json!({}))).await;
            assert_eq!(res.status, StatusCode::FORBIDDEN, "{} {}: {}", r.method, path, res.text);
        }
    }
    let dir = tmp("fleet-rights");
    let store = skyctl_access::store::Store::open(&dir.join("state"));
    let (_, bound) = store.create_token_for_origin("All scopes: garden", Some(30), Some(HOME), 1000).unwrap();
    let (_, script) = store.create_token("script", Some(30), 1000).unwrap();
    assert_eq!(store.token_binding(&bound.id).map(|b| b.rights), Some("watch".to_string()));
    assert_eq!(store.token_binding(&script.id), None);
}

/// The glance speaks of scopes and heads (ADR 0093), and the scope's id stays.
#[tokio::test]
async fn hello_and_the_glance_name_the_scope_and_its_heads() {
    let t = fleet_box("fleet-scope");
    let hello = t.send("GET", "/api/hello", &[], None).await.json;
    let glance = t.send("GET", "/api/glance", &[], None).await.json;
    let id = hello["scope"]["id"].as_str().unwrap().to_string();
    assert!(id.starts_with("s_"), "{hello}");
    assert_eq!((&glance["scope"]["id"], &glance["scope"]["role"]), (&json!(id), &json!("standalone")));
    assert_eq!(glance["heads"].as_array().unwrap().len(), 1);
    assert_eq!(glance["heads"][0]["id"], json!(format!("{}/main", glance["box_id"].as_str().unwrap())));
    assert!(glance["events"]["seq"].is_u64() && glance["events"]["epoch"].is_string(), "{glance}");
    for gone in ["camera", "capture", "last_frame_unix", "head", "epoch"] {
        assert!(glance.get(gone).is_none(), "{gone}");
    }
    assert_eq!(crate::boxinfo::scope_id(&t.dir.join("cfg.json")), id);
    assert_eq!(crate::config::read(&t.dir.join("cfg.json"))["scope_id"], json!(id));
}

/// A key bound to a page ends after 30 days unused, not on day 30; a script's token keeps its date.
#[test]
fn a_fleet_key_in_use_lives_on_and_an_unused_one_ends() {
    let dir = tmp("fleet-slide");
    let open = || skyctl_access::store::Store::open(&dir.join("state"));
    let store = open();
    let day = 86_400;
    let t0 = skyctl_access::unix_now();
    let days = Some(crate::access_http::PAIRED_TOKEN_DAYS);
    let (key, _) = store.create_token_for_origin("All scopes: garden", days, Some(HOME), t0).unwrap();
    let (script, _) = store.create_token("script", days, t0).unwrap();
    for d in 0..=90 {
        assert!(store.token_by_secret(&key, t0 + d * day).is_some(), "day {d}");
    }
    assert!(store.token_by_secret(&script, t0 + 31 * day).is_none());
    // saved, not only in memory
    assert!(open().token_by_secret(&key, t0 + 119 * day).is_some());
    assert!(open().token_by_secret(&key, t0 + 160 * day).is_none(), "not used for more than 30 days");
}

#[tokio::test]
async fn hello_says_the_fleet_is_on_only_when_it_is() {
    assert_eq!(fleet_box("fleet-hello").send("GET", "/api/hello", &[], None).await.json["fleet"], json!(true));
    let off = boxed("fleet-hello-off").send("GET", "/api/hello", &[], None).await.json;
    assert!(off.get("fleet").is_none() && off.get("scope").is_none(), "{off}");
}

/// The home box remembers the boxes that were added (address, id, name), never a key, so that any browser can show them.
#[tokio::test]
async fn the_home_box_remembers_which_boxes_were_added() {
    let t = fleet_box("fleet-list");
    let admin = t.set_password(PW).await;
    t.browser(&admin, "POST", "/api/fleet/peers", Some(json!({ "origin": OTHER }))).await;
    let r = t.browser(&admin, "POST", "/api/fleet/peers", Some(json!({ "origin": OTHER, "box_id": "b_abc", "name": "dome\u{202e} nuc", "scope_id": "s_one" }))).await;
    assert_eq!(r.json["peers"], json!([{ "origin": OTHER, "box_id": "b_abc", "name": "dome nuc", "scope_id": "s_one" }]), "{}", r.text);
    // the same box at a new address replaces the old entry, and a bad id is not kept
    let r = t.browser(&admin, "POST", "/api/fleet/peers", Some(json!({ "origin": "http://192.168.1.9:8080", "box_id": "b_abc", "name": "dome-nuc" }))).await;
    assert_eq!(r.json["peers"].as_array().unwrap().len(), 1, "{}", r.text);
    let r = t.browser(&admin, "POST", "/api/fleet/peers", Some(json!({ "origin": "http://192.168.1.10:8080", "box_id": "<script>" }))).await;
    assert_eq!(r.json["peers"][1]["box_id"], json!(""), "{}", r.text);
    assert!(!r.text.contains("sk_"));
    let device = t.pair(&admin, "phone").await;
    assert_eq!(t.browser(&device, "GET", "/api/fleet/peers", None).await.json["peers"].as_array().unwrap().len(), 2, "a paired phone sees the list");
}
