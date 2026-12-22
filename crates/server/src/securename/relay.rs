//! The client of the project's DNS relay (ADR 0085, `relay/PROTOCOL.md`): register the box, tell it the box's private address, publish and clear the
//! DNS-01 challenge values, forget the box. Every call after the registration is signed with the box's key (`proto.rs`).
//!
//! * HTTPS to the relay with the platform trust store; plain `http://` only for a loopback address (the tests and a relay run on this machine).
//! * One attempt per call, a 10 s limit for the whole of it (connecting included), an answer of at most 64 KiB. Retrying is the state machine's job, with a
//!   back-off: this client never loops.
//! * The relay's answer is an `{"error": "<code>"}` the caller turns into a key; an answer that is not that is "unreachable" (a captive portal, a proxy).
//! * The wire format is `relay/PROTOCOL.md`; `proto.rs` is tested against its vectors.

use super::proto;
use bytes::Bytes;
use http_body_util::{BodyExt, Full, Limited};
use hyper_util::client::legacy::Client;
use hyper_util::rt::TokioExecutor;
use ring::signature::Ed25519KeyPair;
use serde_json::{json, Value};
use std::net::Ipv4Addr;
use std::time::Duration;

pub const TIMEOUT: Duration = Duration::from_secs(10);
const MAX_ANSWER: usize = 64 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub enum RelayError {
    /// No answer: no internet, a DNS failure, a timeout, a proxy that is not the relay, a 5xx.
    Unreachable(String),
    /// The relay answered and said no: its status, its error code (`rate_limited`, `ip_not_allowed`, `clock_skew`, ...) and its `Retry-After` in seconds.
    Refused { status: u16, code: String, retry_after: Option<u64> },
}

impl RelayError {
    /// The message key the person is shown.
    pub fn key(&self) -> &'static str {
        match self {
            RelayError::Unreachable(_) => "error.secure_address.relay_unreachable",
            RelayError::Refused { code, .. } if code == "rate_limited" => "error.secure_address.relay_rate_limited",
            RelayError::Refused { code, .. } if code == "clock_skew" => "error.secure_address.clock",
            RelayError::Refused { .. } => "error.secure_address.relay_refused",
        }
    }

    /// A short word for the journal and the status (never a body the relay sent that could carry text of someone else's).
    pub fn code(&self) -> String {
        match self {
            RelayError::Unreachable(_) => "unreachable".into(),
            RelayError::Refused { status, code, .. } => format!("{status}:{}", code.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').take(40).collect::<String>()),
        }
    }

    /// PROTOCOL.md: "the box must not retry a 4xx except `rate_limited` and `clock_skew`" (a repeated nonce, `replay`, is a new request with a new nonce). A
    /// refusal that is not one of these waits the longest time there is; the person's own action (turn on, issue now) tries again at once.
    pub fn permanent(&self) -> bool {
        matches!(self, RelayError::Refused { status, code, .. } if (400..500).contains(status) && !matches!(code.as_str(), "rate_limited" | "clock_skew" | "replay"))
    }

    /// `401 unauthorized` on a signed call: the relay has no box with this id and this key (or it did not yet see it: the answer is the same for every
    /// kind of refusal of the signature, and a clock error says `clock_skew`, a repeated nonce `replay`).
    pub fn unknown_box(&self) -> bool {
        matches!(self, RelayError::Refused { status: 401, code, .. } if code == "unauthorized")
    }

    pub fn retry_after(&self) -> Option<u64> {
        match self {
            RelayError::Refused { retry_after, .. } => *retry_after,
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Registered {
    /// The id the relay chose (12 characters `[a-z2-7]`).
    pub id: String,
    /// `<id>.<zone>`: the name the relay answers for.
    pub name: String,
}

#[derive(Clone)]
pub struct Relay {
    base: String,
    /// The zone a name must be in: `ZONE` for the default relay, nothing fixed for one named by the environment (a test, a relay run by hand).
    zone: Option<&'static str>,
    https: Client<hyper_rustls::HttpsConnector<hyper_util::client::legacy::connect::HttpConnector>, Full<Bytes>>,
}

/// `https://...` always; `http://` only for a loopback host.
pub fn url_allowed(url: &str) -> bool {
    if url.starts_with("https://") {
        return url.len() > 8;
    }
    let Some(rest) = url.strip_prefix("http://") else { return false };
    let host = rest.split(['/', ':']).next().unwrap_or("");
    host == "localhost" || host == "127.0.0.1" || host == "[::1]"
}

impl Relay {
    pub fn new(base_url: &str) -> Result<Relay, String> {
        let base = base_url.trim_end_matches('/').to_string();
        if !url_allowed(&base) {
            return Err("the relay's address must be https (or http on this machine)".into());
        }
        #[allow(deprecated)]
        let provider = rustls::crypto::ring::default_provider();
        let connector = hyper_rustls::HttpsConnectorBuilder::new()
            .with_provider_and_platform_verifier(provider)
            .map_err(|e| format!("the system's certificate store could not be read: {e}"))?
            .https_or_http()
            .enable_http1()
            .build();
        let zone = (base == super::DEFAULT_RELAY_URL).then_some(super::DEFAULT_ZONE);
        Ok(Relay { base, zone, https: Client::builder(TokioExecutor::new()).build(connector) })
    }

    async fn send(&self, method: &str, path: &str, body: Vec<u8>, headers: Vec<(&'static str, String)>) -> Result<Value, RelayError> {
        let mut rb = hyper::Request::builder().method(method).uri(format!("{}{}", self.base, path)).header("user-agent", "skyctl-box");
        if method != "DELETE" {
            // PROTOCOL.md: `application/json` exactly, on every request that is not a DELETE
            rb = rb.header("content-type", "application/json");
        }
        for (k, v) in headers {
            rb = rb.header(k, v);
        }
        let req = rb.body(Full::new(Bytes::from(body))).map_err(|e| RelayError::Unreachable(e.to_string()))?;
        let fut = async {
            let rsp = self.https.request(req).await.map_err(|e| RelayError::Unreachable(e.to_string()))?;
            let status = rsp.status().as_u16();
            let retry_after = rsp.headers().get("retry-after").and_then(|v| v.to_str().ok()).and_then(|v| v.trim().parse::<u64>().ok());
            let bytes = Limited::new(rsp.into_body(), MAX_ANSWER).collect().await.map_err(|_| RelayError::Unreachable("the answer was too big or was cut".into()))?.to_bytes();
            Ok::<_, RelayError>((status, retry_after, bytes))
        };
        let (status, retry_after, bytes) = tokio::time::timeout(TIMEOUT, fut).await.map_err(|_| RelayError::Unreachable("timed out".into()))??;
        let v: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        if (200..300).contains(&status) {
            return Ok(v);
        }
        match (status, v.get("error").and_then(Value::as_str)) {
            (400..=499, Some(code)) => Err(RelayError::Refused { status, code: code.to_string(), retry_after }),
            _ => Err(RelayError::Unreachable(format!("status {status}"))),
        }
    }

    /// One signed call: `id` is the box's id, or `-` for the registration.
    async fn signed(&self, key: &Ed25519KeyPair, id: &str, now: i64, method: &str, path: &str, body: Value) -> Result<Value, RelayError> {
        let body = if body.is_null() { Vec::new() } else { serde_json::to_vec(&body).unwrap_or_default() };
        let nonce = proto::b64_encode(&skyctl_access::random_bytes::<16>());
        let canon = proto::canonical(method, path, now, &nonce, id, &body);
        let sig = proto::sign(key, &canon);
        self.send(method, path, body, vec![(proto::H_ID, id.to_string()), (proto::H_TIME, now.to_string()), (proto::H_NONCE, nonce), (proto::H_SIG, sig)]).await
    }

    /// `POST /v1/register` `{box_pubkey}`, signed with the key itself (proof that the box holds it). The relay chooses the id; registering the same key again
    /// is the same answer.
    pub async fn register(&self, key: &Ed25519KeyPair, now: i64) -> Result<Registered, RelayError> {
        let v = self.signed(key, "-", now, "POST", "/v1/register", json!({ "box_pubkey": proto::public_key_b64(key) })).await?;
        let (id, name) = (v.get("id").and_then(Value::as_str), v.get("name").and_then(Value::as_str));
        match (id, name) {
            (Some(id), Some(name)) if proto::id_ok(id) && valid_name(name, id, self.zone) => Ok(Registered { id: id.to_string(), name: name.to_string() }),
            _ => Err(RelayError::Unreachable("the relay's answer has no usable id and name".into())),
        }
    }

    /// `PUT /v1/address` `{ip}`: the box's private address (the relay refuses a public one).
    pub async fn put_address(&self, key: &Ed25519KeyPair, id: &str, now: i64, ip: Ipv4Addr) -> Result<(), RelayError> {
        self.signed(key, id, now, "PUT", "/v1/address", json!({ "ip": ip.to_string() })).await.map(|_| ())
    }

    /// `PUT /v1/challenge` `{token}`: one DNS-01 value of `_acme-challenge.<name>` (the name and its wildcard share one label: two calls, the relay keeps two).
    pub async fn set_challenge(&self, key: &Ed25519KeyPair, id: &str, now: i64, token: &str) -> Result<(), RelayError> {
        if !proto::token_ok(token) {
            return Err(RelayError::Unreachable("the challenge value is not 43 characters of base64url".into()));
        }
        self.signed(key, id, now, "PUT", "/v1/challenge", json!({ "token": token })).await.map(|_| ())
    }

    /// `DELETE /v1/challenge`.
    pub async fn clear_challenge(&self, key: &Ed25519KeyPair, id: &str, now: i64) -> Result<(), RelayError> {
        self.signed(key, id, now, "DELETE", "/v1/challenge", Value::Null).await.map(|_| ())
    }

    /// `DELETE /v1/box`: the relay forgets the box (its name, its address, its key; the id is never used again).
    pub async fn forget(&self, key: &Ed25519KeyPair, id: &str, now: i64) -> Result<(), RelayError> {
        self.signed(key, id, now, "DELETE", "/v1/box", Value::Null).await.map(|_| ())
    }
}

/// A name the relay may hand out: `<id>.<zone>` with the box's own id first and nothing odd in it.
fn valid_name(name: &str, id: &str, zone: Option<&str>) -> bool {
    zone.is_none_or(|z| name.strip_prefix(id).and_then(|r| r.strip_prefix('.')) == Some(z))
        && name.len() <= 253
        && name.strip_prefix(id).and_then(|r| r.strip_prefix('.')).is_some_and(|zone| zone.contains('.') && zone.split('.').all(|l| !l.is_empty() && l.len() <= 63 && l.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_https_or_a_loopback_http_address_is_a_relay() {
        assert!(url_allowed("https://relay.example"));
        assert!(url_allowed("http://127.0.0.1:8081"));
        assert!(url_allowed("http://localhost/x"));
        assert!(!url_allowed("http://relay.example"));
        assert!(!url_allowed("http://127.0.0.1.evil.example"));
        assert!(!url_allowed("ftp://x"));
        assert!(!url_allowed("https://"));
    }

    #[test]
    fn a_name_must_start_with_the_boxs_own_id() {
        assert!(valid_name("abcd.skyctl.link", "abcd", None));
        assert!(!valid_name("abce.skyctl.link", "abcd", None));
        assert!(!valid_name("abcd.", "abcd", None));
        assert!(!valid_name("abcd.box_x.example", "abcd", None));
        assert!(!valid_name("abcd.localhost", "abcd", None));
    }

    #[test]
    fn the_default_relay_may_name_only_its_own_zone() {
        let z = Some(super::super::DEFAULT_ZONE);
        assert!(valid_name("abcd.skyctl.link", "abcd", z));
        assert!(!valid_name("abcd.example.org", "abcd", z));
        assert!(!valid_name("abcd.box.skyctl.link", "abcd", z));
        assert!(!valid_name("abcd.skyctl.link.evil.example", "abcd", z));
        assert!(!valid_name("abcd.skyctl.links", "abcd", z));
        // the default address fixes the zone, one from the environment does not
        assert_eq!(Relay::new(super::super::DEFAULT_RELAY_URL).unwrap().zone, Some("skyctl.link"));
        assert_eq!(Relay::new("http://127.0.0.1:9").unwrap().zone, None);
        // a relay's 401 is "unknown box"; other refusals are not
        let e = |s, c: &str| RelayError::Refused { status: s, code: c.into(), retry_after: None };
        assert!(e(401, "unauthorized").unknown_box());
        assert!(!e(401, "clock_skew").unknown_box() && !e(401, "replay").unknown_box() && !e(422, "ip_not_allowed").unknown_box());
    }
}
