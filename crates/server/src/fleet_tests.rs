//! The security tests of the fleet (ADR 0093): what a box lets another box's page do, and above all what it refuses. A child of `access_tests.rs`
//! (it uses its box, its caller and its password).

use super::*;
use std::collections::BTreeSet;
use std::time::Duration;

/// The origin of the other box's page (the home box), and the address this box is called by.
const HOME: &str = "http://garden-pi.local:8080";
const OTHER: &str = "http://dome-nuc.local:8080";

fn fleet_box(name: &str) -> T {
    let dir = tmp(name);
    let storage = Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
    let (h, _t) = crate::engine::spawn(storage.clone(), Default::default(), Default::default());
    storage.protect(&dir.join("state"));
    let acc = Access::new(&dir.join("state"), h.journal.clone());
    let app = router(AppState { engine: h.clone(), storage, stretch: Default::default(), demand: Default::default(), opts: Default::default(), access: acc.clone() }, dir.clone());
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

/// No environment variable, no flag (ADR 0093, addendum of 2026-12-31): a box that was just made, with nothing set, has the fleet.
#[tokio::test]
async fn a_fresh_box_answers_the_fleet_routes_with_nothing_set() {
    let t = boxed("fleet-fresh");
    let admin = t.set_password(PW).await;
    for (m, p) in [("GET", "/api/glance"), ("GET", "/api/fleet/peers"), ("GET", "/api/boxes/nearby")] {
        assert_eq!(t.browser(&admin, m, p, None).await.status, StatusCode::OK, "{p}");
    }
    let r = t.browser(&admin, "POST", "/api/fleet/peers", Some(json!({ "origin": OTHER }))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let page = t.browser(&admin, "GET", "/", None).await;
    assert!(page.headers["content-security-policy"].to_str().unwrap().contains("dome-nuc"), "the policy names a peer for a signed-in caller");
    // another box's page pairs with a code, and its key is bound to that page
    let key = pair_from(&t, &admin, HOME).await;
    assert_eq!(t.send("GET", "/api/glance", &[("origin", HOME), ("authorization", &bearer(&key))], None).await.status, StatusCode::OK);
    assert_eq!(allowed(&preflight(&t, "/api/auth/pair", HOME).await), Some(HOME));
    // and `/api/hello` and the status say so for older pages
    let hello = t.send("GET", "/api/hello", &[], None).await.json;
    assert_eq!(hello["fleet"], json!(true));
    assert_eq!(t.send("GET", "/api/status", &[("cookie", &admin), ("origin", ORIGIN)], None).await.json["fleet"], json!(true));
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
    assert_eq!(r.json["peers"], json!([{ "origin": OTHER, "box_id": "", "name": "", "scope_id": "", "added_from": super::ORIGIN }]), "{}", r.text);
    let page = t.browser(&admin, "GET", "/", None).await;
    assert!(csp(&page).contains(&format!("connect-src 'self' {OTHER} ws://dome-nuc.local:8080;")), "{}", csp(&page));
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
    // what the computer is for, and whether its mount is parked, for the one line a solar computer gets; no alert is without its time
    assert!(r.json["mode"].is_string() && r.json["parked"].is_boolean(), "{}", r.text);
    assert!(r.json["alerts"].as_array().unwrap().iter().all(|a| a["at_unix"].is_i64()), "{}", r.text);
}

/// The key of another box's page only watches (owner's decision 2026-12-23): whatever its role, with or without an Origin.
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
        assert_eq!((allowed(&pre), pre.headers["access-control-allow-methods"].to_str().unwrap()), (Some(HOME), "GET"), "{p}");
        assert_eq!(allowed(&preflight_for(&t, "POST", p, HOME).await), None, "{p}");
        let r = t.send("GET", p, &[("origin", HOME), ("authorization", &b)], None).await;
        assert!(r.status != StatusCode::FORBIDDEN && r.status != StatusCode::UNAUTHORIZED, "{p}: {} {}", r.status, r.text);
    }
    assert_eq!(allowed(&preflight_for(&t, "DELETE", "/api/fleet/key", HOME).await), Some(HOME));
}

/// What a key reaches is written in `api-routes.json`: a watch key is walked over every route the box has, and only the four of the owner's
/// decision answer it. Rights this build does not know reach nothing.
#[tokio::test]
async fn a_watch_key_reaches_exactly_the_routes_marked_for_it() {
    use crate::access_http::key_may;
    let t = fleet_box("fleet-walk");
    let admin = t.set_password(PW).await;
    let key = pair_from(&t, &admin, HOME).await;
    let watch: Vec<String> = crate::openapi::route_table().iter().filter(|r| r.remote.as_deref() == Some("watch")).map(|r| format!("{} {}", r.method, r.path)).collect();
    let want = ["GET /api/hello", "GET /api/glance", "GET /snapshot.jpg", "DELETE /api/fleet/key"];
    assert_eq!(watch.iter().map(String::as_str).collect::<BTreeSet<_>>(), want.into_iter().collect::<BTreeSet<_>>());
    for r in crate::openapi::route_table() {
        let path: Vec<&str> = r.path.split('/').map(|p| if p.starts_with(':') || p.starts_with('*') { "x" } else { p }).collect();
        let (path, m) = (path.join("/"), axum::http::Method::from_bytes(r.method.as_bytes()).unwrap());
        let resolved = t.acc.resolve(&m, &path);
        let is_watch = r.remote.as_deref() == Some("watch");
        assert_eq!(key_may("watch", &r.method, &resolved), is_watch, "{} {}", r.method, r.path);
        for other in ["link", "", "WATCH", "Manage"] {
            assert!(!key_may(other, &r.method, &resolved), "{other} {} {}", r.method, r.path);
        }
        if !is_watch {
            let res = t.send(&r.method, &path, &[("authorization", &bearer(&key))], Some(json!({}))).await;
            assert_eq!(res.status, StatusCode::FORBIDDEN, "{} {}: {}", r.method, path, res.text);
        }
    }
    let dir = tmp("fleet-rights");
    let store = skyctl_access::store::Store::open(&dir.join("state"));
    let (_, bound) = store.create_token_for_origin("All scopes: garden", Some(30), Some(HOME), None, 1000).unwrap();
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
    let (key, _) = store.create_token_for_origin("All scopes: garden", days, Some(HOME), None, t0).unwrap();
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
async fn hello_always_says_the_fleet_is_there() {
    let hello = boxed("fleet-hello").send("GET", "/api/hello", &[], None).await.json;
    assert_eq!(hello["fleet"], json!(true));
    assert!(hello.get("scope").is_some(), "{hello}");
}

/// The box proves it holds a key before the page sends it (ADR 0093, addendum of 2026-12-31).
#[tokio::test]
async fn the_box_proves_it_holds_a_key_without_being_given_it() {
    use skyctl_access::{fleet_kid, fleet_proof, sha_hex};
    let t = fleet_box("fleet-proof");
    let admin = t.set_password(PW).await;
    let key = pair_from(&t, &admin, HOME).await;
    let hello = t.send("GET", "/api/hello", &[], None).await.json;
    let id = hello["box_id"].as_str().unwrap().to_string();
    let (hash, nonce) = (sha_hex(&key), "AbCdEfGh01234567-_");
    let ask = |kid: String, n: String| {
        let t = &t;
        async move { t.send("GET", &format!("/api/fleet/proof?kid={kid}&n={n}"), &[("origin", HOME)], None).await }
    };
    // what the page computes from its key equals what the box answers, and the answer carries no key
    let r = ask(fleet_kid(&hash), nonce.into()).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json["proof"], json!(fleet_proof(&hash, &id, HOME, nonce)));
    assert_eq!(allowed(&r), Some("*"), "any page may ask, like hello");
    assert!(!r.text.contains(&key) && !r.text.contains(&hash), "{}", r.text);
    // a fresh challenge gives another answer: a recorded one proves nothing about the next
    let other = ask(fleet_kid(&hash), "ZyXwVu98765432109876".into()).await;
    assert_ne!(other.json["proof"], r.json["proof"]);
    // a proof made for another box id or another page does not match
    assert_ne!(r.json["proof"], json!(fleet_proof(&hash, "another-box", HOME, nonce)));
    assert_ne!(r.json["proof"], json!(fleet_proof(&hash, &id, OTHER, nonce)));
    // an unknown key, a wrong shape and a stranger's guess are the same 404, whoever asks
    for (kid, n) in [("0000000000000000".to_string(), nonce.to_string()), (fleet_kid(&hash), "short".to_string()), (fleet_kid(&hash), "has space in it not ok".to_string()), ("zz".to_string(), nonce.to_string()), (fleet_kid(&hash).to_uppercase(), nonce.to_string())] {
        let r = ask(kid, n.replace(' ', "%20")).await;
        assert_eq!(r.status, StatusCode::NOT_FOUND, "{}", r.text);
        assert!(r.json.get("proof").is_none());
    }
    assert_eq!(t.send("GET", "/api/fleet/proof", &[], None).await.status, StatusCode::NOT_FOUND);
    // the key itself does not open this route: a bound key reaches only what it is marked for
    let with_key = t.send("GET", &format!("/api/fleet/proof?kid={}&n={nonce}", fleet_kid(&hash)), &[("authorization", &bearer(&key)), ("origin", HOME)], None).await;
    assert_eq!(with_key.status, StatusCode::FORBIDDEN);
    // a key that ended is not proved
    let tokens = t.browser(&admin, "GET", "/api/auth/tokens", None).await.json;
    let tid = tokens[0]["id"].as_str().unwrap().to_string();
    assert_eq!(t.browser(&admin, "DELETE", &format!("/api/auth/tokens/{tid}"), None).await.status, StatusCode::NO_CONTENT);
    assert_eq!(ask(fleet_kid(&hash), nonce.into()).await.status, StatusCode::NOT_FOUND);
    // and a script's token (not made for a page) has no proof either
    let (script, _) = t.acc.store.create_token("script", Some(30), skyctl_access::unix_now()).unwrap();
    assert_eq!(ask(fleet_kid(&sha_hex(&script)), nonce.into()).await.status, StatusCode::NOT_FOUND);
}

/// The home box remembers the boxes that were added (address, id, name), never a key, so that any browser can show them.
#[tokio::test]
async fn the_home_box_remembers_which_boxes_were_added() {
    let t = fleet_box("fleet-list");
    let admin = t.set_password(PW).await;
    t.browser(&admin, "POST", "/api/fleet/peers", Some(json!({ "origin": OTHER }))).await;
    let r = t.browser(&admin, "POST", "/api/fleet/peers", Some(json!({ "origin": OTHER, "box_id": "b_abc", "name": "dome\u{202e} nuc", "scope_id": "s_one" }))).await;
    assert_eq!(r.json["peers"], json!([{ "origin": OTHER, "box_id": "b_abc", "name": "dome nuc", "scope_id": "s_one", "added_from": super::ORIGIN }]), "{}", r.text);
    // the address of the page that added it is kept beside it: where this browser's keys are (a request of another origin is refused before this)
    // the same box at a new address replaces the old entry, and a bad id is not kept
    let r = t.browser(&admin, "POST", "/api/fleet/peers", Some(json!({ "origin": "http://192.168.1.9:8080", "box_id": "b_abc", "name": "dome-nuc" }))).await;
    assert_eq!(r.json["peers"].as_array().unwrap().len(), 1, "{}", r.text);
    let r = t.browser(&admin, "POST", "/api/fleet/peers", Some(json!({ "origin": "http://192.168.1.10:8080", "box_id": "<script>" }))).await;
    assert_eq!(r.json["peers"][1]["box_id"], json!(""), "{}", r.text);
    assert!(!r.text.contains("sk_"));
    let device = t.pair(&admin, "phone").await;
    assert_eq!(t.browser(&device, "GET", "/api/fleet/peers", None).await.json["peers"].as_array().unwrap().len(), 2, "a paired phone sees the list");
}

// ------------------------------------------------------------------ Manage (ADR 0093, addendum)

/// Every route a Manage key reaches, beyond what a watch key does. A route added here is a route another box's page can call on this one: that is
/// a security decision, which is why the list is written twice.
const MANAGE_ROUTES: [&str; 42] = [
    "GET /api/ws", "POST /api/auth/ws-ticket",
    "GET /api/plans", "POST /api/plans", "GET /api/plans/:id", "PUT /api/plans/:id", "DELETE /api/plans/:id", "PUT /api/plans/active",
    "POST /api/plans/:id/targets", "GET /api/plans/:id/check", "GET /api/plans/:id/progress", "GET /api/plans/:id/export", "POST /api/plans/import",
    "GET /api/sky/objects", "GET /api/sky/objects/:id", "GET /api/sky/visibility", "GET /api/sky/setup", "GET /api/sky/framing",
    "GET /api/sky/month", "GET /api/sky/night", "GET /api/sky/tonight", "GET /api/sky/events", "GET /api/sky/moon", "GET /api/sky/darkness", "GET /api/sky/lists", "GET /api/sky/lists/:uuid",
    "GET /api/horizon", "POST /api/sky/user-objects/copy",
    "POST /api/run", "POST /api/run/:id/resume", "POST /api/run/:id/wait", "POST /api/run/:id/pause", "POST /api/run/:id/skip",
    "POST /api/run/:id/end", "POST /api/run/:id/edit", "POST /api/run/:id/undo", "GET /api/run/:id/frames", "POST /api/run/:id/frames/keep",
    "GET /api/run/:id/frames/:n/thumb.jpg", "POST /api/mount/stop", "POST /api/night/plan/stop", "DELETE /api/fleet/key",
];

/// A code for another box's page, as the admin of this box makes it.
async fn page_code(t: &T, admin: &str, rights: &str) -> R {
    t.browser(admin, "POST", "/api/auth/pairing", Some(json!({ "label": "other box", "page_rights": rights }))).await
}

async fn manage_key(t: &T, admin: &str, origin: &str) -> String {
    let code = page_code(t, admin, "manage").await.json["code"].as_str().unwrap().to_string();
    let r = t.send("POST", "/api/auth/pair", &[("origin", origin)], Some(json!({ "code": code, "label": "home", "token": true }))).await;
    assert_eq!((r.status, r.json["rights"].as_str()), (StatusCode::OK, Some("manage")), "{}", r.text);
    r.json["token"].as_str().unwrap().to_string()
}

fn path_of(route: &str) -> String {
    route.split('/').map(|p| if p.starts_with(':') || p.starts_with('*') { "x" } else { p }).collect::<Vec<_>>().join("/")
}

#[tokio::test]
async fn a_manage_key_reaches_exactly_the_listed_routes() {
    let t = fleet_box("fleet-manage-walk");
    let admin = t.set_password(PW).await;
    let key = manage_key(&t, &admin, HOME).await;
    let marked: BTreeSet<String> = crate::openapi::route_table().iter().filter(|r| r.remote.as_deref() == Some("manage")).map(|r| format!("{} {}", r.method, r.path)).collect();
    // DELETE /api/fleet/key is marked `watch`
    let want: BTreeSet<String> = MANAGE_ROUTES.iter().filter(|r| **r != "DELETE /api/fleet/key").map(|r| r.to_string()).collect();
    assert_eq!(marked, want);
    for r in crate::openapi::route_table() {
        if r.remote.is_some() {
            continue;
        }
        let path = path_of(&r.path);
        for origin in [Some(HOME), None] {
            let auth = bearer(&key);
            let mut h = vec![("authorization", auth.as_str())];
            h.extend(origin.map(|o| ("origin", o)));
            let res = t.send(&r.method, &path, &h, Some(json!({ "steps": 100, "name": "x" }))).await;
            assert_eq!(res.status, StatusCode::FORBIDDEN, "{} {} {origin:?}: {}", r.method, r.path, res.text);
        }
        // and its page's preflight is not answered (the pairing route answers every page that may try a code)
        if path == "/api/auth/pair" {
            continue;
        }
        assert_eq!(allowed(&preflight_for(&t, &r.method, &path, HOME).await), None, "preflight {} {}", r.method, r.path);
    }
    // nothing that moves the mount or a device by hand, and nothing about security, the box or files, can be in the list
    for r in crate::openapi::route_table().iter().filter(|r| r.remote.is_some()) {
        if r.tag == "moves" {
            assert!(r.path == "/api/run" || r.path.starts_with("/api/run/"), "{} moves the mount", r.path);
            assert!(!r.path.ends_with("/autofocus"), "autofocus is by hand");
        }
        assert!(r.path == "/api/fleet/key" || r.path == "/api/auth/ws-ticket" || r.tag != "security" && r.tag != "destructive" && r.tag != "debug" && r.tag != "test", "{} {}", r.path, r.tag);
    }
}

#[tokio::test]
async fn manage_is_given_only_by_this_boxs_admin_and_only_to_a_page() {
    let t = fleet_box("fleet-manage-pair");
    let admin = t.set_password(PW).await;
    for bad in ["admin", "link", "", "Manage"] {
        assert_eq!(page_code(&t, &admin, bad).await.status, StatusCode::BAD_REQUEST, "{bad}");
    }
    // a code for a page, typed without that page's Origin, signs nothing in (it would give a device, which may do far more)
    for body in [json!({ "label": "x", "token": true }), json!({ "label": "x" })] {
        let code = page_code(&t, &admin, "manage").await.json["code"].clone();
        let mut b = body.clone();
        b["code"] = code;
        let r = t.send("POST", "/api/auth/pair", &[("origin", ORIGIN)], Some(b.clone())).await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{}", r.text);
        assert!(r.json.get("token").is_none() && r.headers.get("set-cookie").is_none());
    }
    // an ordinary code on another box's page stays watch only, whatever the page asks for
    let code = code(&t, &admin).await;
    let r = t.send("POST", "/api/auth/pair", &[("origin", HOME)], Some(json!({ "code": code, "token": true, "rights": "manage", "page_rights": "manage" }))).await;
    assert_eq!((r.status, r.json["rights"].as_str()), (StatusCode::OK, Some("watch")), "{}", r.text);
    // a watch key cannot raise itself: making a code is security, and it has nothing but its four routes
    let watch = bearer(r.json["token"].as_str().unwrap());
    let r = t.send("POST", "/api/auth/pairing", &[("authorization", &watch), ("origin", HOME)], Some(json!({ "page_rights": "manage" }))).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    assert_eq!(t.send("GET", "/api/plans", &[("authorization", &watch), ("origin", HOME)], None).await.status, StatusCode::FORBIDDEN);
    assert_eq!(allowed(&preflight_for(&t, "POST", "/api/run", HOME).await), None, "a watch key's page is not let ask");
    // the list names what each may do
    let list = t.browser(&admin, "GET", "/api/auth/tokens", None).await.json;
    assert!(list.as_array().unwrap().iter().any(|k| k["rights"] == json!("watch")), "{list}");
}

#[tokio::test]
async fn a_manage_key_is_for_its_own_page_and_ends_when_revoked() {
    let t = fleet_box("fleet-manage-revoke");
    let admin = t.set_password(PW).await;
    let key = manage_key(&t, &admin, HOME).await;
    let auth = bearer(&key);
    for (m, p) in [("GET", "/api/plans"), ("POST", "/api/plans"), ("PUT", "/api/plans/x"), ("DELETE", "/api/plans/x"), ("POST", "/api/run"), ("GET", "/api/sky/setup")] {
        let pre = preflight_for(&t, m, p, HOME).await;
        assert_eq!((allowed(&pre), pre.headers.get("access-control-allow-methods").and_then(|v| v.to_str().ok())), (Some(HOME), Some(m)), "{m} {p}");
        assert!(pre.headers["access-control-allow-headers"].to_str().unwrap().contains("if-match"));
        assert_eq!(allowed(&preflight_for(&t, m, p, OTHER).await), None, "{m} {p}");
    }
    let r = t.send("POST", "/api/plans", &[("authorization", &auth), ("origin", HOME)], Some(json!({ "name": "From the other page" }))).await;
    assert!(r.status.is_success(), "{} {}", r.status, r.text);
    assert_eq!((allowed(&r), r.headers["access-control-expose-headers"].to_str().unwrap()), (Some(HOME), "etag"));
    // another page with the stolen key
    let r = t.send("GET", "/api/plans", &[("authorization", &auth), ("origin", OTHER)], None).await;
    assert_eq!((r.status, allowed(&r)), (StatusCode::FORBIDDEN, None));
    // a ticket is for the status socket only
    let r = t.send("POST", "/api/auth/ws-ticket", &[("authorization", &auth), ("origin", HOME)], Some(json!({ "path": "/stream.mjpg" }))).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN, "{}", r.text);
    let ticket = t.send("POST", "/api/auth/ws-ticket", &[("authorization", &auth), ("origin", HOME)], Some(json!({}))).await.json["ticket"].as_str().unwrap().to_string();
    // the ticket is the key: it opens nothing else either
    let r = t.send("GET", &format!("/api/status?ticket={ticket}"), &[("origin", HOME)], None).await;
    assert!(r.status == StatusCode::FORBIDDEN || r.status == StatusCode::UNAUTHORIZED, "{} {}", r.status, r.text);
    // revoked by this box's admin: at once
    let id = t.browser(&admin, "GET", "/api/auth/tokens", None).await.json[0]["id"].as_str().unwrap().to_string();
    assert_eq!(t.browser(&admin, "DELETE", &format!("/api/auth/tokens/{id}"), None).await.status, StatusCode::NO_CONTENT);
    for (m, p) in [("GET", "/api/plans"), ("POST", "/api/run"), ("POST", "/api/mount/stop")] {
        let r = t.send(m, p, &[("authorization", &auth), ("origin", HOME)], Some(json!({}))).await;
        assert!(!r.status.is_success(), "{m} {p}: {}", r.status);
        assert_eq!(allowed(&r), None);
        assert_eq!(allowed(&preflight_for(&t, m, p, HOME).await), None, "{m} {p}");
    }
}

#[tokio::test]
async fn a_key_is_never_told_the_site() {
    let t = fleet_box("fleet-manage-site");
    let admin = t.set_password(PW).await;
    let key = manage_key(&t, &admin, HOME).await;
    t.h.call(crate::engine::Command::SetSite { latitude: SITE_LAT, longitude: SITE_LON }).await.unwrap();
    let h = t.h.clone();
    until("the site is in the status", || h.status.borrow().site.is_some()).await;
    let own = t.browser(&admin, "GET", "/api/sky/setup", None).await;
    assert!(own.json["site"].is_object() && own.json["lst_hours"].is_number(), "{}", own.text);
    let r = t.send("GET", "/api/sky/setup", &[("authorization", &bearer(&key)), ("origin", HOME)], None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json["site"], json!({}), "there is a site, and where is not said: {}", r.text);
    for gone in ["\"lst_hours\"", "\"lat_deg\""] {
        assert!(!r.text.contains(gone), "{gone}: {}", r.text);
    }
    no_site_in(&r.json, &r.text);
    let r = t.send("GET", "/api/sky/visibility?ra_hours=10&dec_deg=20", &[("authorization", &bearer(&key)), ("origin", HOME)], None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert!(!r.text.contains("lat_deg"), "{}", r.text);
    no_site_in(&r.json, &r.text);
}

/// The test site: four decimals, so no altitude or time in an answer can equal either value.
const SITE_LAT: f64 = 51.4837;
const SITE_LON: f64 = -0.1263;

/// Walks every key and every string and number leaf of `v`: no key names a place, and no leaf is exactly the site's latitude or longitude
/// (a number that only contains those digits is not a match, so the check does not depend on the date).
fn no_site_in(v: &serde_json::Value, text: &str) {
    const PLACE_KEYS: [&str; 9] = ["lat", "lon", "lng", "lat_deg", "lon_deg", "latitude", "longitude", "elevation", "altitude_m"];
    fn walk(v: &serde_json::Value, text: &str) {
        match v {
            serde_json::Value::Object(m) => {
                for (k, x) in m {
                    // `site` may be there only as the empty object ("there is a site, and where is not said")
                    assert!(k != "site" || x == &serde_json::json!({}), "key site holds something: {text}");
                    assert!(!PLACE_KEYS.contains(&k.to_ascii_lowercase().as_str()), "key {k}: {text}");
                    walk(x, text);
                }
            }
            serde_json::Value::Array(a) => a.iter().for_each(|x| walk(x, text)),
            serde_json::Value::Number(n) => {
                let f = n.as_f64().unwrap_or(0.0);
                assert!((f - SITE_LAT).abs() > 1e-9 && (f - SITE_LON).abs() > 1e-9, "a number equals the site: {f}: {text}");
            }
            serde_json::Value::String(s) => {
                let t = s.trim();
                assert!(t.parse::<f64>().map_or(true, |f| (f - SITE_LAT).abs() > 1e-9 && (f - SITE_LON).abs() > 1e-9), "a string equals the site: {s}: {text}");
            }
            _ => {}
        }
    }
    walk(v, text);
}

#[test]
fn a_start_from_another_page_is_let_through_once_in_30_s() {
    let acc = Access::temp();
    let t0 = std::time::Instant::now();
    let slot = acc.take_start_slot("t_1", t0).unwrap();
    assert_eq!(slot, None);
    assert_eq!(acc.take_start_slot("t_1", t0 + Duration::from_secs(10)), Err(Duration::from_secs(20)));
    // another key has its own
    assert!(acc.take_start_slot("t_2", t0).is_ok());
    // a refused Start gives the slot back
    acc.give_back_start_slot("t_1", slot);
    assert!(acc.take_start_slot("t_1", t0 + Duration::from_secs(1)).is_ok());
    assert!(acc.take_start_slot("t_1", t0 + Duration::from_secs(31)).is_ok());
}

/// Every write a Manage key makes is limited per key (ADR 0093, addendum of 2026-12-31): a burst of ten, then one a second.
#[test]
fn a_manage_keys_writes_come_in_a_burst_of_ten_and_then_one_a_second() {
    let acc = Access::temp();
    let t0 = std::time::Instant::now();
    for i in 0..10 {
        assert!(acc.take_write("t_1", t0).is_ok(), "write {i}");
    }
    let wait = acc.take_write("t_1", t0).unwrap_err();
    assert_eq!(wait, Duration::from_secs(1));
    // half a second later it is still half a second away, a second later there is one
    assert_eq!(acc.take_write("t_1", t0 + Duration::from_millis(500)).unwrap_err(), Duration::from_millis(500));
    assert!(acc.take_write("t_1", t0 + Duration::from_secs(1)).is_ok());
    assert!(acc.take_write("t_1", t0 + Duration::from_secs(1)).is_err());
    // another key has its own, and a long rest fills the bucket again but never above ten
    assert!(acc.take_write("t_2", t0).is_ok());
    for _ in 0..10 {
        assert!(acc.take_write("t_1", t0 + Duration::from_secs(600)).is_ok());
    }
    assert!(acc.take_write("t_1", t0 + Duration::from_secs(600)).is_err());
}

/// A route that a Manage key can write with is either limited or on the list of what is not and why: a new one is a visible decision.
#[test]
fn every_write_a_manage_key_can_make_is_limited_or_listed() {
    use crate::access_http::{limited_write, UNLIMITED_MANAGE};
    for r in crate::openapi::route_table().iter().filter(|r| r.remote.as_deref() == Some("manage")) {
        if r.method == "GET" {
            continue;
        }
        let route = format!("{} {}", r.method, r.path);
        let limited = limited_write(&r.method, &path_of(&r.path)).is_some();
        assert!(limited != UNLIMITED_MANAGE.contains(&route.as_str()), "{route}: limited ({limited}) or listed as not, never both or neither");
    }
    for r in UNLIMITED_MANAGE {
        assert!(MANAGE_ROUTES.contains(&r), "{r} is not a Manage route");
    }
}

/// A custom object goes along with a target added to another computer's night (issue 1368): cleaned like an import, one object however often it is asked,
/// a different place is a different object, the same limits, written down; and the horizon a Manage key reads has no place in it.
#[tokio::test]
async fn a_manage_key_copies_a_custom_object_along_and_reads_a_horizon_that_names_no_place() {
    let t = fleet_box("fleet-manage-copy");
    let admin = t.set_password(PW).await;
    let key = manage_key(&t, &admin, HOME).await;
    let auth = bearer(&key);
    let h = [("authorization", auth.as_str()), ("origin", HOME)];
    let id = "user:6f1c2a52-0e9d-4a6b-9a4d-5b0b6f1c2e01";
    let body = json!({ "id": id, "name": "Rim\u{202e}field\u{0}", "ra_deg": 10.5, "dec_deg": 42.0, "kind": "galaxy", "note": "a\u{0}note", "allow_near_sun": true });
    let r = t.send("POST", "/api/sky/user-objects/copy", &h, Some(body.clone())).await;
    assert_eq!(r.status, StatusCode::CREATED, "{}", r.text);
    assert_eq!((r.json["object"]["id"].as_str(), r.json["created"].as_bool(), r.json["dropped"].as_u64()), (Some(id), Some(true), Some(1)), "{}", r.text);
    let name = r.json["object"]["name"].as_str().unwrap();
    assert!(name.starts_with("Rim") && !name.contains('\u{202e}') && !name.contains('\u{0}'), "{name:?}");
    assert!(!r.json["object"]["note"].as_str().unwrap().contains('\u{0}'));
    assert_eq!(r.json["object"]["origin"], json!("import"));
    // asking again is the same object, and writes nothing
    let rev = r.json["rev"].clone();
    let again = t.send("POST", "/api/sky/user-objects/copy", &h, Some(body.clone())).await;
    assert_eq!((again.status, again.json["created"].as_bool(), again.json["rev"].clone()), (StatusCode::OK, Some(false), rev), "{}", again.text);
    // the same id at another place is another object
    let mut moved = body.clone();
    moved["ra_deg"] = json!(200.0);
    let other = t.send("POST", "/api/sky/user-objects/copy", &h, Some(moved)).await;
    assert_eq!((other.status, other.json["created"].as_bool()), (StatusCode::CREATED, Some(true)), "{}", other.text);
    assert_ne!(other.json["object"]["id"].as_str(), Some(id));
    // the limits of an object made here hold
    for bad in [json!({ "name": "x", "ra_deg": 400.0, "dec_deg": 0.0 }), json!({ "name": "  ", "ra_deg": 1.0, "dec_deg": 0.0 }), json!({ "name": "x", "ra_deg": 1.0, "dec_deg": 0.0, "kind": "starship" }), json!({ "id": "nonsense", "name": "x", "ra_deg": 1.0, "dec_deg": 0.0 })] {
        let r = t.send("POST", "/api/sky/user-objects/copy", &h, Some(bad.clone())).await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{bad}: {}", r.text);
    }
    let list = t.browser(&admin, "GET", "/api/sky/user-objects", None).await;
    assert_eq!(list.json["objects"].as_array().map(Vec::len), Some(2), "{}", list.text);
    // every copy that asked is written down
    let events = t.h.journal.since(0, 400).events;
    assert!(events.iter().filter(|e| e["event"] == "remote_write" && e["action"] == "object_copy").count() >= 3, "{events:?}");
    // the horizon: altitudes by azimuth only
    let put = t.browser(&admin, "PUT", "/api/horizon", Some(json!({ "points": [{ "az_deg": 0, "alt_deg": 10 }, { "az_deg": 180, "alt_deg": 25, "name": "roof" }] }))).await;
    assert!(put.status.is_success(), "{}", put.text);
    let r = t.send("GET", "/api/horizon", &h, None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json["points"].as_array().map(Vec::len), Some(2));
    let text = r.text.to_lowercase();
    assert!(!text.contains("lat") && !text.contains("lon"), "{text}");
    // and a Manage key still cannot reach the rest of the objects
    for (m, p) in [("GET", "/api/sky/user-objects"), ("PUT", "/api/sky/user-objects/6f1c2a52-0e9d-4a6b-9a4d-5b0b6f1c2e01"), ("DELETE", "/api/sky/user-objects/6f1c2a52-0e9d-4a6b-9a4d-5b0b6f1c2e01")] {
        assert_eq!(t.send(m, p, &h, Some(json!({}))).await.status, StatusCode::FORBIDDEN, "{m} {p}");
    }
}

#[tokio::test]
async fn a_page_that_writes_too_fast_is_told_when_to_try_again_and_every_write_is_written_down() {
    let t = fleet_box("fleet-manage-writes");
    let admin = t.set_password(PW).await;
    let key = manage_key(&t, &admin, HOME).await;
    let auth = bearer(&key);
    let mut told = 0;
    let mut refused = None;
    for i in 0..14 {
        let r = t.send("POST", "/api/plans", &[("authorization", &auth), ("origin", HOME)], Some(json!({ "name": format!("plan {i}"), "form": { "targets": [] } }))).await;
        if r.status == StatusCode::TOO_MANY_REQUESTS {
            refused = Some(r);
            break;
        }
        if r.status.is_success() {
            told += 1;
        }
    }
    let r = refused.expect("the eleventh write in a burst is refused");
    assert_eq!(told, 10, "the first ten were made");
    assert_eq!(r.json["key"], json!("error.fleet.writes_too_fast"), "{}", r.text);
    assert!(r.headers.get("retry-after").is_some(), "it says when to try again");
    assert_eq!(allowed(&r), Some(HOME), "the page may read the refusal");
    let events = t.h.journal.since(0, 400).events;
    assert_eq!(events.iter().filter(|e| e["event"] == "remote_write" && e["action"] == "plan_create").count(), 10, "{events:?}");
    // Stop motion, Pause and Abort are never held back by it
    for p in ["/api/mount/stop", "/api/night/plan/stop"] {
        let r = t.send("POST", p, &[("authorization", &auth), ("origin", HOME)], Some(json!({}))).await;
        assert_ne!(r.status, StatusCode::TOO_MANY_REQUESTS, "{p}");
    }
    // the box's own admin is not limited by it
    for _ in 0..12 {
        let r = t.browser(&admin, "POST", "/api/plans", Some(json!({ "name": "mine", "form": { "targets": [] } }))).await;
        assert_ne!(r.json["key"], json!("error.fleet.writes_too_fast"), "{}", r.text);
    }
}

#[tokio::test]
async fn what_another_page_did_is_written_down_and_a_refused_start_costs_nothing() {
    let t = fleet_box("fleet-manage-journal");
    let admin = t.set_password(PW).await;
    let key = manage_key(&t, &admin, HOME).await;
    for _ in 0..3 {
        let r = t.send("POST", "/api/run", &[("authorization", &bearer(&key)), ("origin", HOME)], Some(json!({ "plan_id": "none" }))).await;
        assert_eq!(r.status, StatusCode::NOT_FOUND, "{}", r.text);
    }
    let r = t.send("POST", "/api/mount/stop", &[("authorization", &bearer(&key)), ("origin", HOME)], Some(json!({}))).await;
    let events = t.h.journal.since(0, 200).events;
    let told: Vec<_> = events.iter().filter(|e| e["event"] == "remote_run").collect();
    assert_eq!(told.len(), usize::from(r.status.is_success()), "{} {}: {events:?}", r.status, r.text);
    if let Some(e) = told.first() {
        assert_eq!((e["action"].as_str(), e["origin"].as_str()), (Some("stop_motion"), Some(HOME)));
    }
}

/// Two boxes can share a site (one host, two ports; a proxy): the browser then adds the box's own cookie to the other page's status socket. The
/// ticket is what counts there, and the cookie alone still opens nothing from another page.
#[tokio::test]
async fn the_status_socket_of_another_page_goes_by_its_ticket_not_by_a_cookie() {
    let t = fleet_box("fleet-manage-cookie");
    let admin = t.set_password(PW).await;
    let key = manage_key(&t, &admin, HOME).await;
    let ticket = t.send("POST", "/api/auth/ws-ticket", &[("authorization", &bearer(&key)), ("origin", HOME)], Some(json!({}))).await.json["ticket"].as_str().unwrap().to_string();
    // not an upgrade request, so the socket itself answers that: what matters is that the access layer let it through
    let r = t.send("GET", &format!("/api/ws?ticket={ticket}"), &[("origin", HOME), ("cookie", &admin)], None).await;
    assert!(r.status != StatusCode::FORBIDDEN && r.status != StatusCode::UNAUTHORIZED, "{} {}", r.status, r.text);
    // used once, and the cookie does not stand in for it
    for path in [format!("/api/ws?ticket={ticket}"), "/api/ws".to_string()] {
        let r = t.send("GET", &path, &[("origin", HOME), ("cookie", &admin)], None).await;
        assert_eq!(r.status, StatusCode::FORBIDDEN, "{path}: {}", r.text);
    }
}

// ---- what a plan says about switching the box off is only the box's own page's to say

#[tokio::test]
async fn a_manage_key_can_neither_set_nor_change_switching_the_box_off() {
    let t = fleet_box("fleet-power-off-plan");
    let admin = t.set_password(PW).await;
    let key = bearer(&manage_key(&t, &admin, HOME).await);
    let auth = [("authorization", key.as_str()), ("origin", HOME)];
    // `false` is left out of the file
    let off = |v: &Value| json!(v["form"]["end"]["power_off"] == json!(true));
    let want = json!({ "end": { "then": "park", "power_off": true } });
    // created by the key: never set
    let r = t.send("POST", "/api/plans", &auth, Some(json!({ "name": "A", "form": want }))).await;
    assert_eq!((r.status, off(&r.json)), (StatusCode::CREATED, json!(false)), "{}", r.text);
    // imported by the key: never set
    let r = t.send("GET", &format!("/api/plans/{}/export", r.json["id"].as_str().unwrap()), &auth, None).await;
    let mut file = r.json.clone();
    file["form"]["end"]["power_off"] = json!(true);
    let r = t.send("POST", "/api/plans/import", &auth, Some(file)).await;
    assert!(r.status.is_success(), "{}", r.text);
    let made = t.browser(&admin, "GET", "/api/plans", None).await.json;
    for p in made["plans"].as_array().unwrap() {
        let v = t.browser(&admin, "GET", &format!("/api/plans/{}", p["id"].as_str().unwrap()), None).await.json;
        assert_ne!(off(&v), json!(true), "{v}");
    }
    // the box's own page sets it; the key's save and copy leave it, or leave it out
    let r = t.browser(&admin, "POST", "/api/plans", Some(json!({ "name": "B", "form": want }))).await;
    assert_eq!(off(&r.json), json!(true), "{}", r.text);
    let (id, rev) = (r.json["id"].as_str().unwrap().to_string(), r.json["rev"].as_u64().unwrap());
    let mut form = r.json["form"].clone();
    form["end"]["power_off"] = json!(false);
    let etag = format!("\"{rev}\"");
    let r = t.send("PUT", &format!("/api/plans/{id}"), &[("authorization", &key), ("origin", HOME), ("if-match", &etag)], Some(json!({ "name": "B", "form": form }))).await;
    assert_eq!((r.status, off(&r.json)), (StatusCode::OK, json!(true)), "{}", r.text);
    let r = t.send("POST", "/api/plans", &auth, Some(json!({ "name": "Copy", "from_plan": id }))).await;
    assert_eq!(off(&r.json), json!(false), "{}", r.text);
}

#[tokio::test]
async fn a_manage_key_that_asks_for_a_picture_ticket_is_told_where_that_is_done() {
    let t = fleet_box("fleet-ticket-words");
    let admin = t.set_password(PW).await;
    let key = bearer(&manage_key(&t, &admin, HOME).await);
    let r = t.send("POST", "/api/auth/ws-ticket", &[("authorization", &key), ("origin", HOME)], Some(json!({ "path": "/stream.mjpg" }))).await;
    assert_eq!((r.status, r.json["key"].as_str()), (StatusCode::FORBIDDEN, Some("error.fleet.own_page")), "{}", r.text);
}
