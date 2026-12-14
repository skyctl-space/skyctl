//! Optional access control.
//!
//! Password: if `RUSTFLARE_PASSWORD` is set every request needs HTTP Basic credentials with that password (any
//! user name). The browser caches them, and the live-view image and WebSocket reuse them. The server speaks plain
//! HTTP only (ADR 0016, addendum 2026-12-14), so the password is not encrypted on the way.

use axum::body::Body;
use axum::extract::Request;
use axum::http::{header, HeaderValue, StatusCode};
use axum::middleware::Next;
use axum::response::Response;
use base64::Engine as _;
use std::sync::Arc;

/// Constant-time comparison, so response timing does not reveal how much of a guess was right.
pub fn same(a: &[u8], b: &[u8]) -> bool {
    let mut d = (a.len() ^ b.len()) as u8;
    for i in 0..a.len().max(b.len()) {
        d |= a.get(i).copied().unwrap_or(0) ^ b.get(i).copied().unwrap_or(0xff);
    }
    d == 0
}

/// Does this `Authorization` header carry the password (HTTP Basic, user name ignored)?
pub fn basic_ok(header_value: Option<&str>, password: &str) -> bool {
    let Some(v) = header_value.and_then(|v| v.strip_prefix("Basic ")) else { return false };
    let Ok(raw) = base64::engine::general_purpose::STANDARD.decode(v.trim()) else { return false };
    let Some(pos) = raw.iter().position(|b| *b == b':') else { return false };
    same(&raw[pos + 1..], password.as_bytes())
}

/// Middleware: demand the password (when one is configured). 
pub async fn require_password(axum::extract::State(pw): axum::extract::State<Arc<String>>, req: Request, next: Next) -> Response {
    if pw.is_empty() {
        return next.run(req).await;
    }
    let ok = basic_ok(req.headers().get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()), &pw);
    if ok {
        return next.run(req).await;
    }
    Response::builder()
        .status(StatusCode::UNAUTHORIZED)
        .header(header::WWW_AUTHENTICATE, HeaderValue::from_static("Basic realm=\"RustFlare\", charset=\"UTF-8\""))
        .body(Body::from("password required"))
        .unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn basic(user: &str, pw: &str) -> String {
        format!("Basic {}", base64::engine::general_purpose::STANDARD.encode(format!("{user}:{pw}")))
    }

    #[test]
    fn password_check() {
        assert!(basic_ok(Some(&basic("anyone", "s3cret")), "s3cret"));
        assert!(basic_ok(Some(&basic("", "a:b")), "a:b"), "colons in the password are fine");
        assert!(!basic_ok(Some(&basic("x", "s3cre")), "s3cret"));
        assert!(!basic_ok(Some(&basic("x", "s3cret!")), "s3cret"));
        assert!(!basic_ok(Some("Bearer abc"), "s3cret"));
        assert!(!basic_ok(Some("Basic !!!"), "s3cret"));
        assert!(!basic_ok(None, "s3cret"));
    }

    #[test]
    fn constant_time_compare_is_correct() {
        assert!(same(b"abc", b"abc") && !same(b"abc", b"abd") && !same(b"abc", b"ab") && !same(b"", b"a"));
    }
}
