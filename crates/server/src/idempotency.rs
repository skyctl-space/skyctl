//! Request ids and idempotency keys (ADR 0057).
//!
//! Every request that changes something (POST, PUT, DELETE) may carry a header `Idempotency-Key` (or `X-Request-Id`: the same thing). The
//! server remembers the answer of the last [`CAPACITY`] keys for [`WINDOW`]; a request that repeats a key gets the stored answer with the
//! header `Idempotent-Replay: true` and the command is NOT run again. This is what makes a retry after a timeout safe: a lost answer to
//! "Go to" or "Start recording" must never start a second Go to or a second recording. The same key with another method, path or body is a
//! mistake of the client and is refused (422). A request without the header runs exactly as it always did.
//!
//! The id of the request (the header, or one made here) is in the response header `X-Request-Id`, and in the journal events the request
//! causes: it is a task-local while the handler runs, [`crate::engine::Handle::call`] puts it in the engine's `Request`, and the engine thread
//! keeps it in `journal::set_current_request` while it handles that command, so every event raised in that time carries it as `request_id`.
//!
//! The first request of a key runs in a task of its own: a client that gives up (a timeout) does not cancel it, so the retry waits for the
//! same run and gets its answer instead of starting a second one.

use axum::body::{Body, Bytes};
use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::json;
use std::collections::{HashMap, VecDeque};

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::watch;

/// How many keys are remembered.
pub const CAPACITY: usize = 256;
/// How long a key is remembered.
pub const WINDOW: Duration = Duration::from_secs(600);
/// The longest key accepted (printable ASCII).
pub const MAX_KEY_LEN: usize = 128;
/// The biggest request body the middleware reads to fingerprint it, and the biggest answer it stores.
const MAX_REQUEST_BYTES: usize = 16 * 1024 * 1024;
const MAX_STORED_BYTES: usize = 2 * 1024 * 1024;

tokio::task_local! {
    /// The id of the request being handled; read by `Handle::call`.
    pub static REQUEST_ID: String;
}

struct Stored {
    status: StatusCode,
    headers: HeaderMap,
    body: Bytes,
}

impl Stored {
    fn response(&self, id: &str, replay: bool) -> Response {
        let mut r = Response::new(Body::from(self.body.clone()));
        *r.status_mut() = self.status;
        *r.headers_mut() = self.headers.clone();
        r.headers_mut().remove(axum::http::header::CONTENT_LENGTH);
        stamp(&mut r, id, replay);
        r
    }
}

struct Entry {
    fingerprint: String,
    at: Instant,
    rx: watch::Receiver<Option<Arc<Stored>>>,
}

#[derive(Default)]
struct Inner {
    map: HashMap<String, Entry>,
    order: VecDeque<String>,
}

/// The remembered keys. Cheap to clone.
#[derive(Clone, Default)]
pub struct Store {
    inner: Arc<Mutex<Inner>>,
    counter: Arc<std::sync::atomic::AtomicU64>,
}

enum Slot {
    Run(watch::Sender<Option<Arc<Stored>>>),
    Wait(watch::Receiver<Option<Arc<Stored>>>),
    Conflict,
}

impl Store {
    fn slot(&self, key: &str, fingerprint: String) -> Slot {
        let Ok(mut g) = self.inner.lock() else { return Slot::Conflict };
        let now = Instant::now();
        // forget what is old (the order list is in time order)
        while let Some(k) = g.order.front().cloned() {
            if g.map.get(&k).is_none_or(|e| now.duration_since(e.at) > WINDOW) {
                g.order.pop_front();
                g.map.remove(&k);
            } else {
                break;
            }
        }
        if let Some(e) = g.map.get(key) {
            return if e.fingerprint == fingerprint { Slot::Wait(e.rx.clone()) } else { Slot::Conflict };
        }
        // room for one more
        while g.order.len() >= CAPACITY {
            if let Some(k) = g.order.pop_front() {
                g.map.remove(&k);
            }
        }
        let (tx, rx) = watch::channel(None);
        g.map.insert(key.to_string(), Entry { fingerprint, at: now, rx });
        g.order.push_back(key.to_string());
        Slot::Run(tx)
    }

    fn forget(&self, key: &str) {
        if let Ok(mut g) = self.inner.lock() {
            g.map.remove(key);
            g.order.retain(|k| k != key);
        }
    }

    /// An id for a request that came without one: the clock and a counter. Not a secret.
    fn make_id(&self) -> String {
        let n = self.counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        format!("srv-{:x}-{:x}", chrono::Utc::now().timestamp_millis(), n)
    }
}

fn stamp(r: &mut Response, id: &str, replay: bool) {
    if let Ok(v) = HeaderValue::from_str(id) {
        r.headers_mut().insert(HeaderName::from_static("x-request-id"), v);
    }
    if replay {
        r.headers_mut().insert(HeaderName::from_static("idempotent-replay"), HeaderValue::from_static("true"));
    }
}

fn error(status: StatusCode, text: &str) -> Response {
    (status, Json(json!({ "error": text }))).into_response()
}

/// The key a client sent, if any: `Idempotency-Key`, else `X-Request-Id`. `Err` when it is not 1 to 128 printable ASCII characters.
fn client_key(h: &HeaderMap) -> Result<Option<String>, ()> {
    let Some(v) = h.get("idempotency-key").or_else(|| h.get("x-request-id")) else { return Ok(None) };
    let s = v.to_str().map_err(|_| ())?;
    if s.is_empty() || s.len() > MAX_KEY_LEN || !s.bytes().all(|b| (0x21..0x7f).contains(&b)) {
        return Err(());
    }
    Ok(Some(s.to_string()))
}

/// What a request is, as SHA-256 (not a hash a caller can search for a clash of).
fn fingerprint(method: &Method, target: &str, body: &[u8]) -> String {
    let mut all = Vec::with_capacity(body.len() + target.len() + 16);
    all.extend_from_slice(method.as_str().as_bytes());
    all.push(0);
    all.extend_from_slice(target.as_bytes());
    all.push(0);
    all.extend_from_slice(body);
    skyctl_access::sha_hex_bytes(&all)
}

/// The middleware (see the module text).
pub async fn layer(State(store): State<Store>, req: Request, next: Next) -> Response {
    // an answer that holds a session cookie or a token is never kept for a replay (review of #507, M8): sign-in, pairing and the rest of /api/auth
    let secret_path = req.uri().path().starts_with("/api/auth/") || matches!(req.uri().path(), "/api/wifi/reveal" | "/api/wifi/password" | "/api/notify");
    let changes = matches!(*req.method(), Method::POST | Method::PUT | Method::DELETE) && !secret_path;
    let Ok(key) = client_key(req.headers()) else {
        return error(StatusCode::BAD_REQUEST, "Idempotency-Key and X-Request-Id are 1 to 128 printable characters without spaces");
    };
    let id = key.clone().unwrap_or_else(|| store.make_id());
    // the stored answers are kept per caller: another principal's replay of the same key is a new request, never answered from the cache (ADR 0064)
    // (a caller with no credential is told apart by the address it comes from)
    let key = key.map(|k| match (req.extensions().get::<crate::access_http::Principal>(), req.extensions().get::<crate::access_http::Conn>()) {
        (Some(p), Some(c)) if p.kind == crate::access_http::PKind::Anonymous => format!("{}|{}|{k}", p.key(), c.address),
        (Some(p), _) => format!("{}|{k}", p.key()),
        _ => k,
    });
    let Some(key) = key.filter(|_| changes) else {
        // no key, or a read: runs as it always did, with an id for the journal and the answer
        let mut res = REQUEST_ID.scope(id.clone(), next.run(req)).await;
        stamp(&mut res, &id, false);
        return res;
    };
    let (parts, body) = req.into_parts();
    let Ok(bytes) = axum::body::to_bytes(body, MAX_REQUEST_BYTES).await else {
        return error(StatusCode::PAYLOAD_TOO_LARGE, "the request is too big");
    };
    let target = parts.uri.path_and_query().map_or(parts.uri.path().to_string(), |p| p.as_str().to_string());
    let fp = fingerprint(&parts.method, &target, &bytes);
    let (mut rx, replay) = match store.slot(&key, fp) {
        Slot::Conflict => return error(StatusCode::UNPROCESSABLE_ENTITY, "this Idempotency-Key was already used for a different request"),
        Slot::Wait(rx) => (rx, true),
        Slot::Run(tx) => {
            let rx = tx.subscribe();
            let req = Request::from_parts(parts, Body::from(bytes));
            let (id2, store2, key2) = (id.clone(), store.clone(), key.clone());
            // its own task: a client that gives up does not cancel the command, and the retry gets this run's answer
            tokio::spawn(async move {
                let res = REQUEST_ID.scope(id2, next.run(req)).await;
                let (p, b) = res.into_parts();
                match axum::body::to_bytes(b, MAX_STORED_BYTES).await {
                    Ok(body) => {
                        let _ = tx.send(Some(Arc::new(Stored { status: p.status, headers: p.headers, body })));
                    }
                    Err(_) => store2.forget(&key2), // too big to keep: the sender drops and the waiter answers 500
                }
            });
            (rx, false)
        }
    };
    let waited = rx.wait_for(|v| v.is_some()).await.map(|v| v.as_ref().map(|s| s.response(&id, replay)));
    match waited {
        Ok(Some(r)) => r,
        _ => {
            store.forget(&key);
            error(StatusCode::INTERNAL_SERVER_ERROR, "the request ended without an answer")
        }
    }
}

#[cfg(test)]
impl Store {
    pub fn slot_for_test(&self, key: &str) -> bool { matches!(self.slot(key, "1".to_string()), Slot::Run(_)) }
    pub fn len_for_test(&self) -> usize { self.inner.lock().unwrap().map.len() }
}
