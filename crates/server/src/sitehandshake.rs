//! The location hop (ADR 0062, setup track S1.4): how the box learns the phone's position without the position passing through anything that keeps it.
//!
//! The box's page is plain HTTP, so it cannot ask the browser for the position. It opens a static page of the project (a secure context) that asks the
//! phone and navigates back to the box with the position in the URL fragment and a nonce. The box makes the nonce here (`POST /api/site/handshake`)
//! and checks it once on the way back (`POST /api/site/handshake/check`). Nothing is applied by this module: after the person taps `Use`, the page calls
//! the existing `PUT /api/site`, so its validation exists once.
//!
//! The nonces are in memory only (lost at restart on purpose), single use, valid 10 minutes, and at most [`MAX_OUTSTANDING`] at a time.
//! The return addresses offered are checked by [`return_url_ok`], the same rule the static page applies to the URL it is given
//! (`site/location/index.html`, with a Node test of hostile URLs).

use crate::api::{error_body, AppState};
use axum::extract::State;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::json;
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How long a nonce is good for.
pub const TTL: Duration = Duration::from_secs(600);
/// Nonces kept at once: a prober cannot grow the memory; the oldest goes first.
pub const MAX_OUTSTANDING: usize = 16;

/// The nonces. The clock is passed in, so a test can make ten minutes pass.
#[derive(Default)]
pub struct Nonces {
    live: HashMap<String, Instant>,
}

impl Nonces {
    pub fn issue(&mut self, now: Instant, nonce: String) {
        self.live.retain(|_, at| now.saturating_duration_since(*at) < TTL);
        while self.live.len() >= MAX_OUTSTANDING {
            let oldest = self.live.iter().min_by_key(|(_, at)| **at).map(|(k, _)| k.clone());
            match oldest {
                Some(k) => self.live.remove(&k),
                None => break,
            };
        }
        self.live.insert(nonce, now);
    }

    /// True once for a nonce that was issued here less than ten minutes ago; the nonce is gone afterwards, valid or not.
    pub fn consume(&mut self, now: Instant, nonce: &str) -> bool {
        match self.live.remove(nonce) {
            Some(at) => now.saturating_duration_since(at) < TTL,
            None => false,
        }
    }
}

static NONCES: Mutex<Option<Nonces>> = Mutex::new(None);

fn with_nonces<R>(f: impl FnOnce(&mut Nonces) -> R) -> R {
    let mut g = NONCES.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(Nonces::default))
}

/// 128 random bits as 32 hexadecimal characters, from the system's random source.
fn random_nonce() -> Option<String> {
    let mut b = [0u8; 16];
    #[cfg(not(windows))]
    std::io::Read::read_exact(&mut std::fs::File::open("/dev/urandom").ok()?, &mut b).ok()?;
    #[cfg(windows)]
    ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut b).ok()?;
    Some(b.iter().map(|x| format!("{x:02x}")).collect())
}

fn private_v4(a: Ipv4Addr) -> bool {
    let o = a.octets();
    a.is_loopback() || o[0] == 10 || (o[0] == 172 && (16..=31).contains(&o[1])) || (o[0] == 192 && o[1] == 168) || (o[0] == 169 && o[1] == 254) || (o[0] == 100 && (64..=127).contains(&o[1]))
}

fn private_v6(a: Ipv6Addr) -> bool {
    let s = a.segments()[0];
    a.is_loopback() || (s & 0xfe00) == 0xfc00 || (s & 0xffc0) == 0xfe80
}

/// A `.local` name or `localhost`: letters, digits, hyphens and dots only, no empty label.
fn local_name(h: &str) -> bool {
    let h = h.to_ascii_lowercase();
    let ok_chars = h.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.');
    let labels_ok = h.split('.').all(|l| !l.is_empty() && l.len() <= 63 && !l.starts_with('-') && !l.ends_with('-'));
    (h == "localhost" || (h.ends_with(".local") && h.len() > ".local".len())) && ok_chars && labels_ok
}

/// The return address rule (ADR 0062, 4): `http:`, no user-info, the path `/` and nothing after it, a host that is a `.local` name, `localhost`, or a private,
/// link-local, tailnet or loopback address; a port is allowed (the box answers on 8080 too). Anything else is refused.
pub fn return_url_ok(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("http://") else { return false };
    let Some(authority) = rest.strip_suffix('/') else { return false };
    if authority.is_empty() || authority.contains(['@', '/', '?', '#', '\\', ' ', '%']) {
        return false;
    }
    let (host, port) = if let Some(v6) = authority.strip_prefix('[') {
        let Some((h, after)) = v6.split_once(']') else { return false };
        (h, after.strip_prefix(':'))
    } else {
        match authority.rsplit_once(':') {
            Some((h, p)) => (h, Some(p)),
            None => (authority, None),
        }
    };
    if let Some(p) = port {
        if p.is_empty() || p.len() > 5 || !p.chars().all(|c| c.is_ascii_digit()) || p.parse::<u32>().map_or(true, |n| n == 0 || n > 65535) {
            return false;
        }
    }
    if authority.starts_with('[') {
        return host.parse::<Ipv6Addr>().is_ok_and(private_v6);
    }
    match host.parse::<IpAddr>() {
        Ok(IpAddr::V4(a)) => private_v4(a),
        Ok(IpAddr::V6(_)) => false,
        Err(_) => local_name(host),
    }
}

fn hostname() -> Option<String> {
    let from_files = ["/proc/sys/kernel/hostname", "/etc/hostname"].iter().find_map(|p| std::fs::read_to_string(p).ok());
    let text = from_files.or_else(|| std::process::Command::new("hostname").output().ok().filter(|o| o.status.success()).and_then(|o| String::from_utf8(o.stdout).ok()));
    text.map(|t| t.trim().to_string()).filter(|t| !t.is_empty())
}

/// The address this box uses to reach the local network (nothing is sent: a UDP socket is only connected to learn the route).
pub(crate) fn local_ip() -> Option<Ipv4Addr> {
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:9").ok()?;
    match s.local_addr().ok()?.ip() {
        IpAddr::V4(a) if !a.is_unspecified() => Some(a),
        _ => None,
    }
}

fn url_for(host: &str, port: Option<u16>) -> String {
    match port {
        Some(p) if p != 80 => format!("http://{host}:{p}/"),
        _ => format!("http://{host}/"),
    }
}

/// The addresses the static page may send the person back to: the one this request came in on, the box's `.local` name and its address on the
/// network, in that order, each only if it passes the rule, none twice.
pub fn return_urls(host_header: Option<&str>, hostname: Option<&str>, ip: Option<Ipv4Addr>, port: u16) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |u: String| {
        if return_url_ok(&u) && !out.contains(&u) {
            out.push(u);
        }
    };
    if let Some(h) = host_header {
        add(format!("http://{}/", h.trim()));
    }
    if let Some(h) = hostname.map(|h| h.trim().trim_end_matches(".local").to_ascii_lowercase()).filter(|h| !h.is_empty()) {
        add(url_for(&format!("{h}.local"), Some(port)));
    }
    if let Some(ip) = ip {
        add(url_for(&ip.to_string(), Some(port)));
    }
    out
}

/// The port of the `Host` header, else the one the server listens on.
fn port_of(host_header: Option<&str>, default: u16) -> u16 {
    host_header
        .and_then(|h| if h.starts_with('[') { h.rsplit_once("]:").map(|x| x.1) } else { h.rsplit_once(':').map(|x| x.1) })
        .and_then(|p| p.parse().ok())
        .unwrap_or(default)
}

fn refusal(status: StatusCode, key: &'static str) -> Response {
    (status, Json(error_body(&crate::msg::keyed(key, &[])))).into_response()
}

/// `POST /api/site/handshake`: `{nonce, expires_in: 600, return_urls: [..]}`. The answer is never cached.
pub async fn handshake(headers: HeaderMap) -> Response {
    let Some(nonce) = random_nonce() else { return refusal(StatusCode::INTERNAL_SERVER_ERROR, "error.site.handshake_unavailable") };
    with_nonces(|n| n.issue(Instant::now(), nonce.clone()));
    let host = headers.get(header::HOST).and_then(|v| v.to_str().ok());
    let port = port_of(host, 8080);
    // Windows and macOS: a phone is sent back to the computer's number, never to a `.local` name or to the app window's own `localhost`
    let urls = if cfg!(any(windows, target_os = "macos")) {
        return_urls(host.filter(|h| !crate::boxinfo::is_loopback_host(h)), None, local_ip(), port)
    } else {
        return_urls(host, hostname().as_deref(), local_ip(), port)
    };
    ([(header::CACHE_CONTROL, "no-store")], Json(json!({ "nonce": nonce, "expires_in": TTL.as_secs(), "return_urls": urls }))).into_response()
}

#[derive(Deserialize)]
pub struct CheckBody {
    nonce: String,
}

/// `POST /api/site/handshake/check {nonce}`: `{ok: true}` once for a live nonce, else `{ok: false}`; an unknown or expired one is a 200, so a prober learns nothing.
pub async fn check(_st: State<AppState>, body: Result<Json<CheckBody>, axum::extract::rejection::JsonRejection>) -> Response {
    let ok = match body {
        Ok(Json(b)) => b.nonce.len() <= 64 && with_nonces(|n| n.consume(Instant::now(), &b.nonce)),
        Err(_) => false,
    };
    ([(header::CACHE_CONTROL, "no-store")], Json(json!({ "ok": ok }))).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_nonce_works_once_and_only_within_ten_minutes() {
        let t0 = Instant::now();
        let mut n = Nonces::default();
        n.issue(t0, "a".into());
        n.issue(t0, "b".into());
        assert!(n.consume(t0 + Duration::from_secs(599), "a"));
        assert!(!n.consume(t0 + Duration::from_secs(600), "a"), "single use");
        assert!(!n.consume(t0 + Duration::from_secs(600), "b"), "ten minutes is over");
        assert!(!n.consume(t0, "never issued"));
        assert!(n.live.is_empty(), "a consumed or expired nonce is gone");
    }

    #[test]
    fn the_store_is_bounded_and_drops_the_oldest_first() {
        let t0 = Instant::now();
        let mut n = Nonces::default();
        for i in 0..(MAX_OUTSTANDING + 5) {
            n.issue(t0 + Duration::from_millis(i as u64), format!("n{i}"));
        }
        assert_eq!(n.live.len(), MAX_OUTSTANDING);
        assert!(!n.consume(t0, "n0"), "the oldest was dropped");
        assert!(n.consume(t0, &format!("n{}", MAX_OUTSTANDING + 4)));
    }

    #[test]
    fn expired_nonces_make_room_before_live_ones_are_dropped() {
        let t0 = Instant::now();
        let mut n = Nonces::default();
        for i in 0..MAX_OUTSTANDING {
            n.issue(t0, format!("old{i}"));
        }
        n.issue(t0 + TTL + Duration::from_secs(1), "fresh".into());
        assert_eq!(n.live.len(), 1);
    }

    #[test]
    fn a_nonce_is_32_hex_characters_and_never_repeats() {
        let (a, b) = (random_nonce().unwrap(), random_nonce().unwrap());
        assert_eq!(a.len(), 32);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, b);
    }

    #[test]
    fn the_return_rule_accepts_private_and_local_addresses() {
        for ok in [
            "http://garden-scope.local/",
            "http://garden-scope.local:8080/",
            "http://192.168.1.50/",
            "http://192.168.1.50:8080/",
            "http://10.0.0.7/",
            "http://172.16.0.1/",
            "http://172.31.255.254/",
            "http://169.254.3.4/",
            "http://100.64.0.9/",
            "http://100.127.1.1/",
            "http://localhost:8080/",
            "http://127.0.0.1:8080/",
            "http://[fe80::1]/",
            "http://[fd12:3456::1]:8080/",
            "http://[::1]/",
        ] {
            assert!(return_url_ok(ok), "{ok}");
        }
    }

    #[test]
    fn the_return_rule_refuses_the_hostile_ones() {
        for bad in [
            "http://192.168.1.50@evil.example/",
            "http://evil.example@192.168.1.50/",
            "http://user:pw@box.local/",
            "http://evil.example/.local",
            "http://evil.example/",
            "http://box.local.evil.example/",
            "http://evil.local.example/",
            "https://box.local/",
            "javascript:alert(1)",
            "file:///etc/passwd",
            "//box.local/",
            "box.local",
            "http://box.local",
            "http://box.local/x",
            "http://box.local/?q=1",
            "http://box.local/#x",
            "http://box.local\\@evil.example/",
            "http://8.8.8.8/",
            "http://172.32.0.1/",
            "http://172.15.0.1/",
            "http://100.128.0.1/",
            "http://192.169.1.1/",
            "http://169.253.1.1/",
            "http://[2001:db8::1]/",
            "http://[fec0::1]/",
            "http://.local/",
            "http://-a.local/",
            "http://a..local/",
            "http://box.local:0/",
            "http://box.local:99999/",
            "http://box.local:/",
            "http://box.local:80a/",
            "http://192.168.1.50%2f@evil.example/",
            "http://0xc0a80132/",
            "http://3232235826/",
            "",
        ] {
            assert!(!return_url_ok(bad), "{bad}");
        }
    }

    #[test]
    fn the_offered_addresses_are_the_request_host_the_name_and_the_ip_each_once() {
        let u = return_urls(Some("garden.local:8080"), Some("garden"), Some(Ipv4Addr::new(192, 168, 1, 50)), 8080);
        assert_eq!(u, ["http://garden.local:8080/", "http://192.168.1.50:8080/"]);
        let u = return_urls(Some("evil.example"), Some("Garden.local\n"), None, 80);
        assert_eq!(u, ["http://garden.local/"], "a public Host header is not offered");
        assert!(return_urls(None, None, None, 80).is_empty());
        let u = return_urls(Some("100.101.102.103"), None, Some(Ipv4Addr::new(8, 8, 8, 8)), 80);
        assert_eq!(u, ["http://100.101.102.103/"], "a public address of the box is not offered");
    }

    #[test]
    fn the_port_comes_from_the_host_header_else_the_listening_port() {
        assert_eq!(port_of(Some("a.local:9000"), 8080), 9000);
        assert_eq!(port_of(Some("a.local"), 8080), 8080);
        assert_eq!(port_of(Some("[fe80::1]:81"), 8080), 81);
        assert_eq!(port_of(Some("[fe80::1]"), 8080), 8080);
        assert_eq!(port_of(None, 8080), 8080);
    }

    #[tokio::test]
    async fn the_routes_issue_check_once_and_say_nothing_to_a_prober() {
        use axum::body::Body;
        use std::sync::Arc;
        use tower::ServiceExt;
        let dir = std::env::temp_dir().join(format!("sk-handshake-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let storage = Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (h, _t) = crate::engine::spawn(storage.clone(), Default::default(), Default::default());
        let app = crate::api::router(AppState { engine: h, storage, stretch: Default::default(), demand: Default::default(), access: crate::access_http::Access::temp(), opts: Default::default() }, dir.clone());
        let post = |path: &str, body: String| {
            let app = app.clone();
            let rq = axum::http::Request::post(path.to_string()).header("content-type", "application/json").header("host", "localhost:8080").body(Body::from(body)).unwrap();
            async move {
                let r = app.oneshot(rq).await.unwrap();
                let st = r.status();
                (st, serde_json::from_slice::<serde_json::Value>(&axum::body::to_bytes(r.into_body(), 100_000).await.unwrap()).unwrap_or_default())
            }
        };
        let (st, v) = post("/api/site/handshake", String::new()).await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(v["expires_in"], 600);
        // Windows and macOS never offer the app window's own `localhost` (a phone cannot open it): the computer's number, if it has one
        if cfg!(any(windows, target_os = "macos")) {
            assert_eq!(v["return_urls"].get(0).and_then(|u| u.as_str()).map(str::to_string), local_ip().map(|ip| format!("http://{ip}:8080/")));
        } else {
            assert_eq!(v["return_urls"][0], "http://localhost:8080/");
        }
        let nonce = v["nonce"].as_str().unwrap().to_string();
        let (_, v) = post("/api/site/handshake/check", json!({ "nonce": "0".repeat(32) }).to_string()).await;
        assert_eq!(v["ok"], false);
        let (_, v) = post("/api/site/handshake/check", json!({ "nonce": nonce }).to_string()).await;
        assert_eq!(v["ok"], true);
        let (st, v) = post("/api/site/handshake/check", json!({ "nonce": nonce }).to_string()).await;
        assert_eq!((st, v["ok"].clone()), (StatusCode::OK, json!(false)), "single use");
        let (st, v) = post("/api/site/handshake/check", "not json".into()).await;
        assert_eq!((st, v["ok"].clone()), (StatusCode::OK, json!(false)));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
