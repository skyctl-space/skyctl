//! What the Windows and macOS apps (ADR 0094) do not have, refused at the door: one table of the routes that change something the
//! system does itself (the computer's name, clock, network, power) or that is not built there, each answered with a keyed reason before its handler
//! runs. So no handler ever reaches D-Bus, systemd or the Linux helpers there. The page greys the same controls (`web/src/platform.ts`).
//!
//! The layer sits inside the access layer (who may call is decided first). It is on when [`crate::api::Options::desktop`] names a system, which it
//! does by default on a Windows or macOS build and nowhere else; the tests turn it on to run on every system.

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use serde_json::Value;

/// When a route is refused.
enum When {
    Always,
    /// Only for a request that asks for the missing thing: the rest of what the route does works on Windows.
    Asks(fn(&Value) -> bool),
}

struct Route {
    method: &'static str,
    /// As in `api-routes.json`: a segment that begins with `:` matches anything.
    path: &'static str,
    /// The message on Windows and on macOS.
    keys: [&'static str; 2],
    status: u16,
    when: When,
}

const fn always(method: &'static str, path: &'static str, keys: [&'static str; 2]) -> Route {
    Route { method, path, keys, status: 501, when: When::Always }
}
/// The Wi-Fi routes answer 503 ("not available on this box"), as they do on a Linux box without the helper.
const fn wifi(path: &'static str) -> Route {
    Route { method: "POST", path, keys: ["error.wifi.windows", "error.wifi.macos"], status: 503, when: When::Always }
}
const fn asks(method: &'static str, path: &'static str, keys: [&'static str; 2], f: fn(&Value) -> bool) -> Route {
    Route { method, path, keys, status: 501, when: When::Asks(f) }
}

fn enables(v: &Value) -> bool {
    v["enabled"] == true
}
fn enables_a_stop_or_a_power_off(v: &Value) -> bool {
    v["low_battery_stop"] == true || v["low_battery_poweroff"] == true || v["undervoltage_stop_s"].as_f64().is_some_and(|s| s > 0.0)
}
fn starts(v: &Value) -> bool {
    v["action"] == "start"
}

const ROUTES: &[Route] = &[
    always("PUT", "/api/box/hostname", ["error.windows.hostname", "error.macos.hostname"]),
    always("PUT", "/api/box/timezone", ["error.windows.clock", "error.macos.clock"]),
    always("PUT", "/api/box/clock", ["error.windows.clock", "error.macos.clock"]),
    always("PUT", "/api/remote/identities", ["error.windows.remote", "error.macos.remote"]),
    always("POST", "/api/remote/tailscale/:action", ["error.windows.remote", "error.macos.remote"]),
    always("PUT", "/api/secure-address", ["error.windows.secure", "error.macos.secure"]),
    always("POST", "/api/secure-address/issue", ["error.windows.secure", "error.macos.secure"]),
    always("POST", "/api/secure-address/forget", ["error.windows.secure", "error.macos.secure"]),
    always("PUT", "/api/power/outputs/:id", ["error.windows.power_outputs", "error.macos.power_outputs"]),
    always("PUT", "/api/power/outputs/:id/config", ["error.windows.power_outputs", "error.macos.power_outputs"]),
    wifi("/api/wifi/scan"),
    wifi("/api/wifi/plan"),
    wifi("/api/wifi/apply"),
    wifi("/api/wifi/confirm"),
    wifi("/api/wifi/revert"),
    wifi("/api/wifi/hotspot/on"),
    wifi("/api/wifi/hotspot/off"),
    wifi("/api/wifi/hotspot/extend"),
    wifi("/api/wifi/password"),
    wifi("/api/wifi/reveal"),
    wifi("/api/wifi/country"),
    wifi("/api/wifi/unblock"),
    wifi("/api/wifi/adopt"),
    asks("PUT", "/api/power-off-when-done", ["error.windows.power_off", "error.macos.power_off"], enables),
    asks("PUT", "/api/power", ["error.windows.battery", "error.macos.battery"], enables_a_stop_or_a_power_off),
    asks("PUT", "/api/capture/direct-io", ["error.windows.direct_io", "error.macos.direct_io"], enables),
    asks("POST", "/api/solver/download", ["error.the_solver_is_not_on_windows", "error.the_solver_is_not_on_macos"], starts),
];

/// The most of a body that is read to decide (the bodies of these routes are a few fields).
const MAX_BODY: usize = 64 * 1024;

fn matches(template: &str, path: &str) -> bool {
    let (mut t, mut p) = (template.split('/'), path.split('/'));
    loop {
        match (t.next(), p.next()) {
            (None, None) => return true,
            (Some(a), Some(b)) if a == b || (a.starts_with(':') && !b.is_empty()) => {}
            _ => return false,
        }
    }
}

fn route(method: &Method, path: &str) -> Option<&'static Route> {
    ROUTES.iter().find(|r| r.method == method.as_str() && matches(r.path, path))
}

impl Route {
    fn key(&self, system: &str) -> &'static str { self.keys[usize::from(system == "macos")] }
}

fn refusal(r: &Route, system: &str) -> Response {
    crate::access_http::deny(StatusCode::from_u16(r.status).unwrap_or(StatusCode::NOT_IMPLEMENTED), r.key(system), &[])
}

pub async fn layer(State(on): State<Option<&'static str>>, req: Request, next: Next) -> Response {
    let Some((r, system)) = on.and_then(|s| Some((route(req.method(), req.uri().path())?, s))) else { return next.run(req).await };
    match r.when {
        When::Always => refusal(r, system),
        When::Asks(asks) => {
            let (parts, body) = req.into_parts();
            let Ok(bytes) = axum::body::to_bytes(body, MAX_BODY).await else { return StatusCode::PAYLOAD_TOO_LARGE.into_response() };
            if serde_json::from_slice::<Value>(&bytes).is_ok_and(|v| asks(&v)) {
                return refusal(r, system);
            }
            next.run(Request::from_parts(parts, Body::from(bytes))).await
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tower::ServiceExt;

    /// The body that asks for the missing thing, for the routes that look.
    fn asking(path: &str) -> &'static str {
        match path {
            "/api/power-off-when-done" | "/api/capture/direct-io" => r#"{"enabled":true}"#,
            "/api/power" => r#"{"low_battery_poweroff":true}"#,
            "/api/solver/download" => r#"{"action":"start"}"#,
            _ => "{}",
        }
    }

    fn app(windows: bool, name: &str) -> (axum::Router, std::path::PathBuf, std::sync::Arc<std::thread::JoinHandle<()>>) {
        let (app, dir, t, _) = app_with_reach(windows, name);
        (app, dir, t)
    }

    type App = (axum::Router, std::path::PathBuf, std::sync::Arc<std::thread::JoinHandle<()>>, std::sync::Arc<crate::wifi::winnet::Reach>);

    fn app_with_reach(windows: bool, name: &str) -> App {
        let dir = std::env::temp_dir().join(format!("skyctl-unsupported-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let storage = std::sync::Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (h, t) = crate::engine::spawn(storage.clone(), Default::default(), Default::default());
        let opts = crate::api::Options { windows, macos: false, ..Default::default() };
        let reach = opts.reach.clone();
        let app = crate::api::router(crate::api::AppState { engine: h, storage, stretch: Default::default(), demand: Default::default(), access: crate::access_http::Access::temp(), opts }, dir.clone());
        (app, dir, std::sync::Arc::new(t), reach)
    }

    async fn call(app: &axum::Router, method: &str, path: &str, body: &str) -> (u16, Value) {
        let req = axum::http::Request::builder().method(method).uri(path).header("content-type", "application/json").body(Body::from(body.to_string())).unwrap();
        let r = app.clone().oneshot(req).await.unwrap();
        let status = r.status().as_u16();
        let bytes = axum::body::to_bytes(r.into_body(), 1_000_000).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }

    #[tokio::test]
    async fn every_route_that_windows_does_not_have_says_so_and_why() {
        assert_eq!(crate::api::Options::default().windows, cfg!(windows), "on by itself on Windows and nowhere else");
        let (app, dir, _t) = app(true, "refused");
        let routes: Value = serde_json::from_str(include_str!("../data/api-routes.json")).unwrap();
        let routes = routes.as_array().or_else(|| routes["routes"].as_array()).unwrap();
        let catalog: Value = serde_json::from_str(include_str!("../data/messages.en.json")).unwrap();
        for r in ROUTES {
            let listed = routes.iter().any(|x| x["method"] == r.method && x["path"] == r.path);
            assert!(listed, "{} {} is not a route", r.method, r.path);
            let path = r.path.replace(":action", "install");
            let (status, v) = call(&app, r.method, &path, asking(r.path)).await;
            assert_eq!((status, v["key"].as_str()), (r.status, Some(r.key("windows"))), "{} {path}: {v}", r.method);
            assert_eq!(v["error"], catalog[r.key("windows")], "{} {path}", r.method);
            assert!(catalog[r.key("macos")].as_str().is_some_and(|t| !t.contains("Windows")), "{} {path}: the Mac's words", r.method);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A route that changes the box's name, clock, network or power and is added later must be decided about here.
    #[test]
    fn every_box_network_and_power_route_is_in_the_table() {
        let routes: Value = serde_json::from_str(include_str!("../data/api-routes.json")).unwrap();
        let routes = routes.as_array().or_else(|| routes["routes"].as_array()).unwrap();
        for x in routes {
            let (method, path) = (x["method"].as_str().unwrap(), x["path"].as_str().unwrap());
            let of_the_system = ["/api/box/", "/api/wifi/", "/api/remote/", "/api/secure-address", "/api/power"].iter().any(|p| path.starts_with(p));
            if method != "GET" && of_the_system {
                assert!(ROUTES.iter().any(|r| r.method == method && r.path == path), "{method} {path}: say in unsupported.rs what Windows does with it");
            }
        }
    }

    #[tokio::test]
    async fn what_works_on_windows_is_let_through_with_its_body() {
        let (app, dir, _t) = app(true, "through");
        let (status, v) = call(&app, "PUT", "/api/power", r#"{"keep_awake":"never"}"#).await;
        assert_eq!(status, 200, "{v}");
        let (status, v) = call(&app, "PUT", "/api/capture/direct-io", r#"{"enabled":false}"#).await;
        assert_eq!(status, 200, "{v}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn the_network_can_still_be_read_and_the_status_says_when_a_phone_cannot_get_in() {
        let (app, dir, _t, reach) = app_with_reach(true, "network");
        let (status, v) = call(&app, "GET", "/api/network", "").await;
        assert_eq!((status, v["available"].as_bool()), (200, Some(true)), "{v}");
        assert!(v["interfaces"].is_array() && v["phone_urls"].is_array() && v["phone_blocked"].is_null(), "{v}");
        let (_, v) = call(&app, "GET", "/api/status", "").await;
        assert!(v.get("phone_blocked").is_none(), "nothing to say");
        reach.set(Some(crate::wifi::winnet::PhoneBlocked { reason: "public", network: "Sim Home".into() }));
        let (_, v) = call(&app, "GET", "/api/status", "").await;
        assert_eq!(v["phone_blocked"]["reason"], "public");
        let (_, v) = call(&app, "GET", "/api/network", "").await;
        assert_eq!(v["phone_blocked"]["network"], "Sim Home");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn a_mac_refuses_the_same_routes_with_its_own_words() {
        let dir = std::env::temp_dir().join(format!("skyctl-unsupported-mac-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let storage = std::sync::Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (h, _t) = crate::engine::spawn(storage.clone(), Default::default(), Default::default());
        let opts = crate::api::Options { windows: false, macos: true, ..Default::default() };
        let app = crate::api::router(crate::api::AppState { engine: h, storage, stretch: Default::default(), demand: Default::default(), access: crate::access_http::Access::temp(), opts }, dir.clone());
        let (status, v) = call(&app, "PUT", "/api/box/hostname", r#"{"hostname":"a"}"#).await;
        assert_eq!((status, v["key"].as_str()), (501, Some("error.macos.hostname")), "{v}");
        let (_, v) = call(&app, "GET", "/api/hello", "").await;
        assert_eq!(v["platform"], "macos");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn off_windows_nothing_is_refused_here() {
        let (app, dir, _t) = app(false, "off");
        let (_, v) = call(&app, "PUT", "/api/box/hostname", r#"{"hostname":"Not A Name"}"#).await;
        assert_eq!(v["key"], "error.hostname_is_a_dns_label", "the handler answered");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
