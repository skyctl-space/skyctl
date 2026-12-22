//! Headers on every answer that keep the page's own script the only script, and keep a browser from guessing a file's type (ADR 0070).
//!
//! The sky brings the first free text that other people wrote (imported names and notes) and a wasm module. Script on the box's origin can
//! `POST /api/mount/goto`, so the page gets a Content-Security-Policy that says: our own files, nothing from anywhere else, no inline
//! script. What the page truly loads was measured (`web/e2e/csp.spec.ts` fails on any violation in the console): its script and style
//! files, the live picture (`/stream.mjpg`, `/snapshot.jpg`), `data:` images made by the stylesheet and by the QR code, `blob:` pictures,
//! `fetch` and the WebSocket to the same host. The server is the only party that talks to the internet (imagery, packs), so no other host
//! is named in `connect-src` or `img-src`, and the policy then enforces that decision.

use axum::extract::Request;
use axum::http::{header, HeaderName, HeaderValue};
use axum::middleware::Next;
use axum::response::Response;

/// The policy of the page and of everything else the box serves.
///
/// `style-src` keeps `'unsafe-inline'` because the page's own components set inline `style` attributes (React writes them through the
/// style object, which a policy does not block, but SVG presentation attributes and the `style=` of server-made markup do); script is
/// what matters. `connect-src` names `https://*.skyctl.link:*` and nothing else besides the page's own host: the Secure address page (ADR 0085, H5) asks
/// `https://<id>.skyctl.link:<port>/api/hello` from the plain http page to see whether the phone can reach it (`/api/hello` answers any origin and
/// carries no secret); the names live in that one domain. `'self'` covers `ws:` and `wss:` to the same host in current browsers (CSP level 3).
pub const CSP: &str = "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; \
connect-src 'self' https://*.skyctl.link:*; font-src 'self'; media-src 'self' blob:; worker-src 'self' blob:; manifest-src 'self'; object-src 'none'; base-uri 'none'; \
form-action 'self'; frame-ancestors 'none'";

/// The API description page has one inline script and one inline style of its own (a static file of ours, `data/api-docs.html`); it
/// may run them and nothing else: no network but the box, no pictures, no frames.
pub const CSP_API_DOCS: &str = "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; connect-src 'self'; base-uri 'none'; \
form-action 'none'; frame-ancestors 'none'";

pub async fn layer(req: Request, next: Next) -> Response {
    let docs = req.uri().path() == "/api/docs";
    let mut res = next.run(req).await;
    let h = res.headers_mut();
    h.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(if docs { CSP_API_DOCS } else { CSP }));
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    // the page's links to other sites (the manual, a search) must not tell them the box's address
    h.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    h.insert(HeaderName::from_static("x-frame-options"), HeaderValue::from_static("DENY"));
    res
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::routing::get;
    use axum::Router;
    use tower::ServiceExt;

    async fn headers_of(path: &str) -> axum::http::HeaderMap {
        let app = Router::new().route("/", get(|| async { "x" })).route("/api/docs", get(|| async { "x" })).layer(axum::middleware::from_fn(layer));
        app.oneshot(Request::get(path).body(Body::empty()).unwrap()).await.unwrap().headers().clone()
    }

    #[tokio::test]
    async fn every_answer_carries_the_policy_and_nosniff() {
        let h = headers_of("/").await;
        let csp = h[header::CONTENT_SECURITY_POLICY].to_str().unwrap();
        assert!(csp.contains("script-src 'self' 'wasm-unsafe-eval';"));
        assert!(csp.contains("object-src 'none'") && csp.contains("base-uri 'none'") && csp.contains("frame-ancestors 'none'"));
        // the one host named is the Secure address's domain (ADR 0085, H5), for `connect-src` only
        assert!(csp.contains("connect-src 'self' https://*.skyctl.link:*;"));
        let rest = csp.replace("https://*.skyctl.link:*", "");
        assert!(!rest.contains("http:") && !rest.contains("https:") && !rest.contains('*'), "no other host may be named: the server is the only fetcher");
        assert_eq!(h[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
        assert_eq!(h[header::REFERRER_POLICY], "no-referrer");
    }

    #[tokio::test]
    async fn the_page_may_run_no_inline_script_but_the_docs_page_may_run_its_own() {
        let page = headers_of("/").await;
        let script = page[header::CONTENT_SECURITY_POLICY].to_str().unwrap().split("; ").find(|d| d.starts_with("script-src")).unwrap().to_string();
        assert!(!script.contains("unsafe-inline"));
        let docs = headers_of("/api/docs").await;
        assert!(docs[header::CONTENT_SECURITY_POLICY].to_str().unwrap().contains("default-src 'none'"));
    }
}
