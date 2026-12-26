//! In-process stand-ins for the relay and for an ACME server (tests only, loopback, no real internet): enough of each to run the real clients against.
//!
//! The fake relay checks what the real one must: the signature, the time, a nonce used once, that a name belongs to its key, that an address is private.
//! The fake ACME server speaks RFC 8555 (directory, nonce, account, order, authorizations, challenge, finalize, certificate) and really checks the DNS-01
//! value against what the fake relay was given, then signs the CSR it receives with a throwaway certificate authority. It does not verify JWS signatures
//! (the client library is vetted; what is tested here is our use of it).

use super::proto;
use axum::body::{to_bytes, Body};
use axum::extract::State;
use axum::http::Request;
use axum::response::Response;
use axum::Router;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex};

pub const ZONE: &str = "box.test.example";

/// The box's world in a test: a clock the test moves, whether it may be believed, the address.
pub struct TestHost {
    pub now: AtomicI64,
    pub trusted: AtomicBool,
    pub ip: Mutex<Option<Ipv4Addr>>,
    /// What the hotspot's DNS was last told, and how many times it was told; `fail_names` makes the call fail.
    pub own_names: Mutex<Vec<String>>,
    pub own_names_calls: std::sync::atomic::AtomicUsize,
    pub fail_names: AtomicBool,
}

impl TestHost {
    pub fn new() -> Arc<TestHost> {
        Arc::new(TestHost { now: AtomicI64::new(chrono::Utc::now().timestamp()), trusted: AtomicBool::new(true), ip: Mutex::new(Some("192.168.1.20".parse().unwrap())), own_names: Mutex::new(Vec::new()), own_names_calls: Default::default(), fail_names: AtomicBool::new(false) })
    }
    pub fn advance_days(&self, d: i64) {
        self.now.fetch_add(d * 86400, Ordering::SeqCst);
    }
}

impl super::Host for TestHost {
    fn now(&self) -> i64 {
        self.now.load(Ordering::SeqCst)
    }
    fn clock_trusted(&self) -> bool {
        self.trusted.load(Ordering::SeqCst)
    }
    fn private_ipv4(&self) -> Option<Ipv4Addr> {
        *self.ip.lock().unwrap()
    }
    fn publish_own_names(&self, names: &[String]) -> Result<(), String> {
        self.own_names_calls.fetch_add(1, Ordering::SeqCst);
        if self.fail_names.load(Ordering::SeqCst) {
            return Err("helper_unavailable".into());
        }
        *self.own_names.lock().unwrap() = names.to_vec();
        Ok(())
    }
}

// ------------------------------------------------------------------------------------------------------------------------------ the relay

#[derive(Default)]
pub struct RelayBox {
    pub public_key: Vec<u8>,
    pub address: Option<String>,
    pub txt: Vec<String>,
}

#[derive(Default)]
pub struct RelayState {
    /// By id.
    pub boxes: HashMap<String, RelayBox>,
    pub seen: HashSet<String>,
    /// `METHOD path` of every call that was accepted or refused, in order.
    pub calls: Vec<String>,
    pub down: bool,
    /// The relay's clock is this many seconds ahead of the box's.
    pub skew: i64,
    /// Answer every signed call with this status and error code (a 429 rate limit).
    pub refuse: Option<(u16, String)>,
}

pub struct FakeRelay {
    pub state: Arc<Mutex<RelayState>>,
    pub host: Arc<TestHost>,
    pub url: String,
}

impl FakeRelay {
    /// The id of the only box registered.
    pub fn only_id(&self) -> String {
        self.state.lock().unwrap().boxes.keys().next().cloned().expect("a computer is registered")
    }
}

fn answer(status: u16, v: Value) -> Response {
    let mut r = Response::builder().status(status).header("content-type", "application/json").header("cache-control", "no-store");
    if status == 429 {
        r = r.header("retry-after", "3600");
    }
    r.body(Body::from(v.to_string())).unwrap()
}

/// 12 characters `[a-z2-7]` chosen at random, as the relay does.
fn random_id() -> String {
    const A: &[u8] = b"abcdefghijklmnopqrstuvwxyz234567";
    skyctl_access::random_bytes::<12>().iter().map(|b| A[(*b as usize) % 32] as char).collect()
}

/// The fake follows `relay/PROTOCOL.md`: the headers, the canonical string, the 300 s window, one use of a nonce, the exact keys of a body, the content type.
async fn relay_handler(State((st, host)): State<(Arc<Mutex<RelayState>>, Arc<TestHost>)>, req: Request<Body>) -> Response {
    let method = req.method().as_str().to_string();
    let path = req.uri().path().to_string();
    let (id, ts, nonce, sig, ctype) = {
        let h = |n: &str| req.headers().get(n).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
        (h(proto::H_ID), h(proto::H_TIME), h(proto::H_NONCE), h(proto::H_SIG), h("content-type"))
    };
    let body = to_bytes(req.into_body(), 1 << 20).await.unwrap().to_vec();
    let mut s = st.lock().unwrap();
    s.calls.push(format!("{method} {path}"));
    if s.down {
        return answer(503, json!({ "error": "try_again" }));
    }
    if body.len() > 1024 {
        return answer(413, json!({ "error": "too_large" }));
    }
    if method != "DELETE" && ctype != "application/json" {
        return answer(415, json!({ "error": "bad_content_type" }));
    }
    let Ok(ts_n) = ts.parse::<i64>() else { return answer(401, json!({ "error": "unauthorized" })) };
    if (ts_n - (host.now.load(Ordering::SeqCst) + s.skew)).abs() > 300 {
        return answer(401, json!({ "error": "clock_skew" }));
    }
    if proto::b64_decode(&nonce).is_none_or(|n| !(16..=32).contains(&n.len())) {
        return answer(401, json!({ "error": "unauthorized" }));
    }
    let canon = proto::canonical(&method, &path, ts_n, &nonce, &id, &body);
    let json_body: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    let keys = |v: &Value| -> Vec<String> { v.as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default() };
    // who signs: the key being registered, or the box named by the id
    let pk: Vec<u8> = if method == "POST" && path == "/v1/register" {
        if id != "-" || keys(&json_body) != ["box_pubkey"] {
            return answer(400, json!({ "error": "bad_request" }));
        }
        match json_body["box_pubkey"].as_str().and_then(proto::b64_decode).filter(|k| k.len() == 32) {
            Some(k) => k,
            None => return answer(400, json!({ "error": "bad_request" })),
        }
    } else {
        match s.boxes.get(&id) {
            Some(b) => b.public_key.clone(),
            None => return answer(401, json!({ "error": "unauthorized" })),
        }
    };
    if !proto::verify(&pk, &canon, &sig) {
        return answer(401, json!({ "error": "unauthorized" }));
    }
    if !s.seen.insert(nonce) {
        return answer(401, json!({ "error": "replay" }));
    }
    if let Some((c, e)) = s.refuse.clone() {
        return answer(c, json!({ "error": e }));
    }
    match (method.as_str(), path.as_str()) {
        ("POST", "/v1/register") => {
            if let Some((bid, _)) = s.boxes.iter().find(|(_, b)| b.public_key == pk) {
                return answer(200, json!({ "id": bid, "name": format!("{bid}.{ZONE}") }));
            }
            let bid = random_id();
            s.boxes.insert(bid.clone(), RelayBox { public_key: pk, ..Default::default() });
            answer(201, json!({ "id": bid, "name": format!("{bid}.{ZONE}") }))
        }
        ("PUT", "/v1/address") => {
            if keys(&json_body) != ["ip"] {
                return answer(400, json!({ "error": "bad_request" }));
            }
            let ok = json_body["ip"].as_str().and_then(|a| a.parse::<Ipv4Addr>().ok()).filter(|a| a.is_private() || (a.octets()[0] == 100 && (64..128).contains(&a.octets()[1])));
            let Some(ip) = ok else { return answer(422, json!({ "error": "ip_not_allowed" })) };
            s.boxes.get_mut(&id).unwrap().address = Some(ip.to_string());
            answer(200, json!({ "name": format!("{id}.{ZONE}"), "ttl": 120 }))
        }
        ("PUT", "/v1/challenge") => {
            if keys(&json_body) != ["token"] {
                return answer(400, json!({ "error": "bad_request" }));
            }
            let Some(t) = json_body["token"].as_str().filter(|t| proto::token_ok(t)) else { return answer(422, json!({ "error": "bad_token" })) };
            let b = s.boxes.get_mut(&id).unwrap();
            b.txt.push(t.to_string());
            if b.txt.len() > 2 {
                b.txt.remove(0);
            }
            answer(200, json!({ "name": format!("_acme-challenge.{id}.{ZONE}"), "ttl": 60, "expires_in": 600 }))
        }
        ("DELETE", "/v1/challenge") => {
            s.boxes.get_mut(&id).unwrap().txt.clear();
            answer(200, json!({ "ok": true }))
        }
        ("DELETE", "/v1/box") => {
            s.boxes.remove(&id);
            answer(200, json!({ "ok": true }))
        }
        _ => answer(404, json!({ "error": "not_found" })),
    }
}

async fn serve(app: Router) -> String {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move {
        let _ = axum::serve(l, app).await;
    });
    url
}

pub async fn fake_relay(host: Arc<TestHost>) -> FakeRelay {
    let state = Arc::new(Mutex::new(RelayState::default()));
    let url = serve(Router::new().fallback(relay_handler).with_state((state.clone(), host.clone()))).await;
    FakeRelay { state, host, url }
}

// ------------------------------------------------------------------------------------------------------------------------------ ACME

pub struct Order {
    pub names: Vec<String>,
    pub authz: Vec<usize>,
    pub finalized: bool,
    pub cert: Option<String>,
}

pub struct Authz {
    pub name: String,
    pub wildcard: bool,
    pub token: String,
    pub status: &'static str,
}

pub struct AcmeState {
    pub thumbprint: Option<String>,
    pub orders: Vec<Order>,
    pub authz: Vec<Authz>,
    pub nonce: u64,
    pub accounts_created: u32,
    pub lifetime_days: i64,
    /// Answer a new order with this problem (a rate limit).
    pub reject_orders: Option<(u16, String)>,
    /// The text after "retry after " in the rate-limit problem's detail (the way Let's Encrypt names the time), and the same as a `Retry-After` header in seconds.
    pub reject_retry: Option<(String, u64)>,
    /// Never find the DNS-01 value (the authority's resolver does not see the record).
    pub break_validation: bool,
    pub calls: Vec<String>,
}

pub struct FakeAcme {
    pub state: Arc<Mutex<AcmeState>>,
    pub url: String,
}

struct AcmeCtx {
    st: Arc<Mutex<AcmeState>>,
    relay: Arc<Mutex<RelayState>>,
    host: Arc<TestHost>,
    ca: rcgen::CertifiedIssuer<'static, rcgen::KeyPair>,
    base: Mutex<String>,
}

fn jws(body: &[u8]) -> (Value, Vec<u8>) {
    let j: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let b = |k: &str| proto::b64_decode(j[k].as_str().unwrap_or("")).unwrap_or_default();
    (serde_json::from_slice(&b("protected")).unwrap_or(Value::Null), b("payload"))
}

fn thumbprint(jwk: &Value) -> String {
    let c = format!("{{\"crv\":{},\"kty\":{},\"x\":{},\"y\":{}}}", jwk["crv"], jwk["kty"], jwk["x"], jwk["y"]);
    proto::b64_encode(&ring::digest::digest(&ring::digest::SHA256, c.as_bytes()).as_ref().to_vec())
}

fn acme_json(status: u16, extra: &[(&str, String)], nonce: u64, v: Value) -> Response {
    let mut r = Response::builder().status(status).header("content-type", "application/json").header("replay-nonce", format!("n{nonce}"));
    for (k, val) in extra {
        r = r.header(*k, val.as_str());
    }
    r.body(Body::from(v.to_string())).unwrap()
}

async fn acme_handler(State(cx): State<Arc<AcmeCtx>>, req: Request<Body>) -> Response {
    let method = req.method().as_str().to_string();
    let path = req.uri().path().to_string();
    let body = to_bytes(req.into_body(), 1 << 20).await.unwrap().to_vec();
    let base = cx.base.lock().unwrap().clone();
    let mut s = cx.st.lock().unwrap();
    s.calls.push(format!("{method} {path}"));
    s.nonce += 1;
    let nonce = s.nonce;
    if path == "/dir" {
        return acme_json(200, &[], nonce, json!({ "newNonce": format!("{base}/nonce"), "newAccount": format!("{base}/acct"), "newOrder": format!("{base}/order"), "revokeCert": format!("{base}/revoke"), "keyChange": format!("{base}/keychange") }));
    }
    if path == "/nonce" {
        return acme_json(if method == "HEAD" { 200 } else { 204 }, &[], nonce, Value::Null);
    }
    let (protected, payload) = jws(&body);
    let pj: Value = serde_json::from_slice(&payload).unwrap_or(Value::Null);
    let problem = |s: u16, t: &str, d: &str| acme_json(s, &[("content-type", "application/problem+json".to_string())], nonce, json!({ "type": format!("urn:ietf:params:acme:error:{t}"), "detail": d, "status": s }));
    match path.as_str() {
        "/acct" => {
            s.accounts_created += 1;
            s.thumbprint = Some(thumbprint(&protected["jwk"]));
            acme_json(201, &[("location", format!("{base}/acct/1"))], nonce, json!({ "status": "valid" }))
        }
        "/order" => {
            if let Some((c, t)) = s.reject_orders.clone() {
                let detail = match s.reject_retry.clone() {
                    Some((when, _)) => format!("too many certificates (50) already issued for \"skyctl.link\" in the last 168h0m0s, retry after {when}: see https://letsencrypt.org/docs/rate-limits/"),
                    None => "too many certificates already issued".to_string(),
                };
                return problem(c, &t, &detail);
            }
            let names: Vec<String> = pj["identifiers"].as_array().unwrap().iter().map(|i| i["value"].as_str().unwrap().to_string()).collect();
            let mut ids = Vec::new();
            for n in &names {
                let (name, wildcard) = match n.strip_prefix("*.") { Some(b) => (b.to_string(), true), None => (n.clone(), false) };
                let token = format!("tok{}", s.authz.len());
                s.authz.push(Authz { name, wildcard, token, status: "pending" });
                ids.push(s.authz.len() - 1);
            }
            s.orders.push(Order { names, authz: ids, finalized: false, cert: None });
            let n = s.orders.len() - 1;
            let v = order_json(&s, n, &base);
            acme_json(201, &[("location", format!("{base}/order/{n}"))], nonce, v)
        }
        p if p.starts_with("/order/") => {
            let n: usize = p[7..].parse().unwrap();
            let v = order_json(&s, n, &base);
            acme_json(200, &[("location", format!("{base}/order/{n}"))], nonce, v)
        }
        p if p.starts_with("/authz/") => {
            let n: usize = p[7..].parse().unwrap();
            let a = &s.authz[n];
            let mut v = json!({ "status": a.status, "identifier": { "type": "dns", "value": a.name }, "challenges": [ { "type": "dns-01", "url": format!("{base}/chall/{n}"), "token": a.token, "status": if a.status == "valid" { "valid" } else { "pending" } } ] });
            if a.wildcard {
                v["wildcard"] = json!(true);
            }
            acme_json(200, &[], nonce, v)
        }
        p if p.starts_with("/chall/") => {
            let n: usize = p[7..].parse().unwrap();
            let thumb = s.thumbprint.clone().unwrap_or_default();
            let key_auth = format!("{}.{thumb}", s.authz[n].token);
            let want = proto::b64_encode(ring::digest::digest(&ring::digest::SHA256, key_auth.as_bytes()).as_ref());
            let id = s.authz[n].name.split('.').next().unwrap_or("").to_string();
            let ok = !s.break_validation && cx.relay.lock().unwrap().boxes.get(&id).is_some_and(|b| b.txt.contains(&want));
            s.authz[n].status = if ok { "valid" } else { "invalid" };
            acme_json(200, &[], nonce, json!({ "type": "dns-01", "url": format!("{base}/chall/{n}"), "token": s.authz[n].token, "status": if ok { "valid" } else { "invalid" } }))
        }
        p if p.starts_with("/finalize/") => {
            let n: usize = p[10..].parse().unwrap();
            if s.orders[n].authz.iter().any(|a| s.authz[*a].status != "valid") {
                return problem(403, "orderNotReady", "not ready");
            }
            let der = proto::b64_decode(pj["csr"].as_str().unwrap_or("")).unwrap();
            let mut csr = rcgen::CertificateSigningRequestParams::from_der(&der.into()).unwrap();
            let now = cx.host.now.load(Ordering::SeqCst);
            csr.params.not_before = time::OffsetDateTime::from_unix_timestamp(now - 60).unwrap();
            csr.params.not_after = time::OffsetDateTime::from_unix_timestamp(now + s.lifetime_days * 86400).unwrap();
            let cert = csr.signed_by(&cx.ca).unwrap();
            let chain = format!("{}{}", cert.pem(), AsRef::<rcgen::Certificate>::as_ref(&cx.ca).pem());
            s.orders[n].finalized = true;
            s.orders[n].cert = Some(chain);
            let v = order_json(&s, n, &base);
            acme_json(200, &[("location", format!("{base}/order/{n}"))], nonce, v)
        }
        p if p.starts_with("/cert/") => {
            let n: usize = p[6..].parse().unwrap();
            let pem = s.orders[n].cert.clone().unwrap_or_default();
            Response::builder().status(200).header("content-type", "application/pem-certificate-chain").header("replay-nonce", format!("n{nonce}")).body(Body::from(pem)).unwrap()
        }
        _ => problem(404, "malformed", "no such resource"),
    }
}

fn order_json(s: &AcmeState, n: usize, base: &str) -> Value {
    let o = &s.orders[n];
    let all_valid = o.authz.iter().all(|a| s.authz[*a].status == "valid");
    let status = if o.finalized { "valid" } else if all_valid { "ready" } else if o.authz.iter().any(|a| s.authz[*a].status == "invalid") { "invalid" } else { "pending" };
    let mut v = json!({
        "status": status,
        "identifiers": o.names.iter().map(|n| json!({ "type": "dns", "value": n })).collect::<Vec<_>>(),
        "authorizations": o.authz.iter().map(|a| format!("{base}/authz/{a}")).collect::<Vec<_>>(),
        "finalize": format!("{base}/finalize/{n}"),
    });
    if o.finalized {
        v["certificate"] = json!(format!("{base}/cert/{n}"));
    }
    v
}

pub async fn fake_acme(relay: &FakeRelay) -> FakeAcme {
    let mut ca_params = rcgen::CertificateParams::new(Vec::<String>::new()).unwrap();
    ca_params.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
    ca_params.distinguished_name.push(rcgen::DnType::CommonName, "Fake test authority");
    let ca = rcgen::CertifiedIssuer::self_signed(ca_params, rcgen::KeyPair::generate().unwrap()).unwrap();
    let state = Arc::new(Mutex::new(AcmeState { thumbprint: None, orders: vec![], authz: vec![], nonce: 0, accounts_created: 0, lifetime_days: 90, reject_orders: None, reject_retry: None, break_validation: false, calls: vec![] }));
    let cx = Arc::new(AcmeCtx { st: state.clone(), relay: relay.state.clone(), host: relay.host.clone(), ca, base: Mutex::new(String::new()) });
    let url = serve(Router::new().fallback(acme_handler).with_state(cx.clone())).await;
    *cx.base.lock().unwrap() = url.clone();
    FakeAcme { state, url: format!("{url}/dir") }
}

/// A public resolver for the tests: it shows what the fake relay holds, but only from its `after`-th look on (`u32::MAX`: never).
pub struct FakeDns {
    relay: Arc<Mutex<RelayState>>,
    pub polls: std::sync::atomic::AtomicU32,
    pub after: std::sync::atomic::AtomicU32,
}

impl FakeDns {
    pub fn new(relay: &FakeRelay) -> Arc<FakeDns> {
        Arc::new(FakeDns { relay: relay.state.clone(), polls: Default::default(), after: Default::default() })
    }
}

impl super::dns::DnsProbe for FakeDns {
    fn all_visible<'a>(&'a self, name: &'a str, want: &'a [String]) -> std::pin::Pin<Box<dyn std::future::Future<Output = bool> + Send + 'a>> {
        Box::pin(async move {
            let n = self.polls.fetch_add(1, Ordering::SeqCst) + 1;
            let id = name.strip_prefix("_acme-challenge.").and_then(|r| r.split('.').next()).unwrap_or("");
            let held = self.relay.lock().unwrap().boxes.get(id).map(|b| b.txt.clone()).unwrap_or_default();
            n > self.after.load(Ordering::SeqCst) && want.iter().all(|w| held.contains(w))
        })
    }
}
