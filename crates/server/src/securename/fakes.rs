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
}

impl TestHost {
    pub fn new() -> Arc<TestHost> {
        Arc::new(TestHost { now: AtomicI64::new(chrono::Utc::now().timestamp()), trusted: AtomicBool::new(true), ip: Mutex::new(Some("192.168.1.20".parse().unwrap())) })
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
    pub boxes: HashMap<String, RelayBox>,
    pub seen: HashSet<String>,
    /// `METHOD path` of every call that was accepted or refused, in order.
    pub calls: Vec<String>,
    pub down: bool,
    /// Answer every signed call with this status and error code (a 429 rate limit).
    pub refuse: Option<(u16, String)>,
}

pub struct FakeRelay {
    pub state: Arc<Mutex<RelayState>>,
    pub host: Arc<TestHost>,
    pub url: String,
}

fn answer(status: u16, v: Value) -> Response {
    Response::builder().status(status).header("content-type", "application/json").body(Body::from(v.to_string())).unwrap()
}

async fn relay_handler(State((st, host)): State<(Arc<Mutex<RelayState>>, Arc<TestHost>)>, req: Request<Body>) -> Response {
    let method = req.method().as_str().to_string();
    let path = req.uri().path().to_string();
    let (box_id, ts, nonce, sig) = {
        let h = |n: &str| req.headers().get(n).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
        (h(proto::H_BOX), h(proto::H_TIME), h(proto::H_NONCE), h(proto::H_SIG))
    };
    let body = to_bytes(req.into_body(), 1 << 20).await.unwrap().to_vec();
    let mut s = st.lock().unwrap();
    s.calls.push(format!("{method} {path}"));
    if s.down {
        return answer(503, json!({ "error": "down" }));
    }
    if let Some((c, e)) = s.refuse.clone() {
        return answer(c, json!({ "error": e }));
    }
    let Ok(ts_n) = ts.parse::<i64>() else { return answer(400, json!({ "error": "bad_time" })) };
    if (ts_n - host.now.load(Ordering::SeqCst)).abs() > 60 {
        return answer(400, json!({ "error": "bad_time" }));
    }
    if !s.seen.insert(nonce.clone()) {
        return answer(400, json!({ "error": "replay" }));
    }
    let canon = proto::canonical(&method, &path, &box_id, ts_n, &nonce, &body);
    let json_body: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    if method == "POST" && path == "/v1/register" {
        let Some(pk) = json_body["public_key"].as_str().and_then(proto::b64_decode) else { return answer(400, json!({ "error": "bad_key" })) };
        if proto::box_id(&pk) != box_id || !proto::verify(&pk, &canon, &sig) {
            return answer(401, json!({ "error": "bad_signature" }));
        }
        let e = s.boxes.entry(box_id.clone()).or_default();
        if !e.public_key.is_empty() && e.public_key != pk {
            return answer(409, json!({ "error": "name_taken" }));
        }
        e.public_key = pk;
        return answer(200, json!({ "name": format!("{box_id}.{ZONE}") }));
    }
    let Some(rest) = path.strip_prefix("/v1/boxes/") else { return answer(404, json!({ "error": "not_found" })) };
    let (id, what) = rest.split_once('/').unwrap_or((rest, ""));
    let Some(b) = s.boxes.get_mut(id) else { return answer(404, json!({ "error": "unknown_box" })) };
    if id != box_id || !proto::verify(&b.public_key, &canon, &sig) {
        return answer(401, json!({ "error": "bad_signature" }));
    }
    match (method.as_str(), what) {
        ("PUT", "address") => {
            let Some(ip) = json_body["ipv4"].as_str().and_then(|a| a.parse::<Ipv4Addr>().ok()).filter(|a| a.is_private()) else { return answer(400, json!({ "error": "not_private" })) };
            b.address = Some(ip.to_string());
            answer(200, json!({}))
        }
        ("PUT", "challenge") => {
            b.txt = json_body["txt"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default();
            answer(200, json!({}))
        }
        ("DELETE", "challenge") => {
            b.txt.clear();
            answer(200, json!({}))
        }
        ("DELETE", "") => {
            s.boxes.remove(id);
            answer(200, json!({}))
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
                return problem(c, &t, "too many certificates already issued");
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
    let state = Arc::new(Mutex::new(AcmeState { thumbprint: None, orders: vec![], authz: vec![], nonce: 0, accounts_created: 0, lifetime_days: 90, reject_orders: None, break_validation: false, calls: vec![] }));
    let cx = Arc::new(AcmeCtx { st: state.clone(), relay: relay.state.clone(), host: relay.host.clone(), ca, base: Mutex::new(String::new()) });
    let url = serve(Router::new().fallback(acme_handler).with_state(cx.clone())).await;
    *cx.base.lock().unwrap() = url.clone();
    FakeAcme { state, url: format!("{url}/dir") }
}
