//! Headers on every answer that keep the page's own script the only script, and keep a browser from guessing a file's type (ADR 0070).
//!
//! The sky brings the first free text that other people wrote (imported names and notes) and a wasm module. Script on the box's origin can
//! `POST /api/mount/goto`, so the page gets a Content-Security-Policy that says: our own files, nothing from anywhere else, no inline
//! script. What the page truly loads was measured (`web/e2e/csp.spec.ts` fails on any violation in the console): its script and style
//! files, the live picture (`/stream.mjpg`, `/snapshot.jpg`), `data:` images made by the stylesheet and by the QR code, `blob:` pictures,
//! `fetch` and the WebSocket to the same host. The server is the only party that talks to the internet (imagery, packs), so no other host
//! is named in `connect-src` or `img-src`, and the policy then enforces that decision.

use axum::extract::{Request, State};
use crate::securename::SecureName;
use axum::http::{header, HeaderName, HeaderValue};
use axum::middleware::Next;
use axum::response::Response;

/// The policy of the page and of everything else the box serves.
///
/// `style-src` keeps `'unsafe-inline'` because the page's own components set inline `style` attributes (React writes them through the
/// style object, which a policy does not block, but SVG presentation attributes and the `style=` of server-made markup do); script is
/// what matters. `connect-src` is `'self'` and, only while the box has a Secure address, that one name (ADR 0085, H5; [`csp_for`]): the Secure
/// address page asks `https://<id>.skyctl.link:<port>/api/hello` from the plain http page to see whether the phone can reach it (`/api/hello`
/// answers any origin and carries no secret). No wildcard, and no other box's name. `'self'` covers `ws:` and `wss:` to the same host in current
/// browsers (CSP level 3).
const CSP_BEFORE: &str = "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; connect-src 'self'";
const CSP_AFTER: &str = "; font-src 'self'; media-src 'self' blob:; worker-src 'self' blob:; manifest-src 'self'; object-src 'none'; base-uri 'none'; \
form-action 'self'; frame-ancestors 'none'";

/// The other boxes this answer's page may connect to (ADR 0093), put on the answer by the access layer for a signed-in caller with the fleet on.
#[derive(Clone)]
pub struct Peers(pub Vec<String>);

/// [`csp_for`] with the other boxes' origins in `connect-src`, each by name. Anything that is not exactly a [`crate::fleet::peer_origin`] is left
/// out, so a damaged file can never write a wildcard or a second directive.
pub fn csp_with(secure: Option<&str>, peers: &[String]) -> String {
    let named: Vec<&str> = peers.iter().filter(|p| crate::fleet::peer_origin(p).as_deref() == Some(p.as_str())).map(String::as_str).collect();
    // each box's status socket too: not every browser lets an `http:` source cover `ws:`
    let sockets: Vec<String> = named.iter().filter_map(|p| p.strip_prefix("http").map(|rest| format!("ws{rest}"))).collect();
    let all: Vec<&str> = secure.into_iter().chain(named).chain(sockets.iter().map(String::as_str)).collect();
    csp_for(Some(all.join(" ").as_str()).filter(|a| !a.is_empty()))
}

/// The policy for a box whose Secure address is `origin` (`https://<name>[:<port>]`, from [`SecureName::csp_origin`]), or without one.
pub fn csp_for(origin: Option<&str>) -> String {
    match origin {
        Some(o) => format!("{CSP_BEFORE} {o}{CSP_AFTER}"),
        None => format!("{CSP_BEFORE}{CSP_AFTER}"),
    }
}

/// The API description page has one inline script and one inline style of its own (a static file of ours, `data/api-docs.html`); it
/// may run them and nothing else: no network but the box, no pictures, no frames.
pub const CSP_API_DOCS: &str = "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; connect-src 'self'; base-uri 'none'; \
form-action 'none'; frame-ancestors 'none'";

/// Built for each answer from the live Secure address (a short lock and one small string), so the header follows the state at once.
pub async fn layer(State(secure): State<SecureName>, req: Request, next: Next) -> Response {
    let docs = req.uri().path() == "/api/docs";
    let mut res = next.run(req).await;
    let peers = res.extensions_mut().remove::<Peers>().map(|p| p.0).unwrap_or_default();
    let h = res.headers_mut();
    let csp = if docs { HeaderValue::from_static(CSP_API_DOCS) } else { HeaderValue::from_str(&csp_with(secure.csp_origin().as_deref(), &peers)).unwrap_or_else(|_| HeaderValue::from_str(&csp_for(None)).unwrap()) };
    h.insert(header::CONTENT_SECURITY_POLICY, csp);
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

    async fn headers_with(secure: SecureName, path: &str) -> axum::http::HeaderMap {
        let app = Router::new().route("/", get(|| async { "x" })).route("/api/docs", get(|| async { "x" })).layer(axum::middleware::from_fn_with_state(secure, layer));
        app.oneshot(Request::get(path).body(Body::empty()).unwrap()).await.unwrap().headers().clone()
    }

    async fn headers_of(path: &str) -> axum::http::HeaderMap {
        headers_with(SecureName::default(), path).await
    }

    #[tokio::test]
    async fn every_answer_carries_the_policy_and_nosniff() {
        let h = headers_of("/").await;
        let csp = h[header::CONTENT_SECURITY_POLICY].to_str().unwrap();
        assert!(csp.contains("script-src 'self' 'wasm-unsafe-eval';"));
        assert!(csp.contains("object-src 'none'") && csp.contains("base-uri 'none'") && csp.contains("frame-ancestors 'none'"));
        // no Secure address: no other host at all, and no wildcard anywhere
        assert!(csp.contains("connect-src 'self'; font-src"));
        assert!(!csp.contains("skyctl.link") && !csp.contains("http:") && !csp.contains("https:") && !csp.contains('*'), "no other host may be named: the server is the only fetcher");
        assert_eq!(h[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
        assert_eq!(h[header::REFERRER_POLICY], "no-referrer");
    }

    #[test]
    fn peers_are_named_one_by_one_and_nothing_else_gets_in() {
        let peers = vec!["http://garden-pi.local:8080".to_string(), "*".to_string(), "http://x.local; script-src *".to_string(), "https://evil.example.com".to_string()];
        let csp = csp_with(None, &peers);
        assert!(csp.contains("connect-src 'self' http://garden-pi.local:8080 ws://garden-pi.local:8080; font-src"), "{csp}");
        assert!(!csp.contains('*') && !csp.contains("evil"));
        assert_eq!(csp_with(None, &[]), csp_for(None));
        assert!(csp_with(Some("https://ab12.skyctl.link:8443"), &peers[..1]).contains("connect-src 'self' https://ab12.skyctl.link:8443 http://garden-pi.local:8080 ws://garden-pi.local:8080;"));
    }

    #[test]
    fn the_policy_names_the_boxs_own_address_exactly() {
        let csp = csp_for(Some("https://ab12.skyctl.link:8443"));
        assert!(csp.contains("connect-src 'self' https://ab12.skyctl.link:8443; font-src"));
        assert!(!csp.contains('*'));
        assert!(!csp.contains("other99.skyctl.link"));
        assert!(csp_for(None).split("; ").all(|d| !d.contains("skyctl.link")));
    }

    #[tokio::test]
    async fn a_name_from_the_state_appears_in_the_header_and_an_other_box_does_not() {
        let secure = SecureName::default();
        secure.set_test_name(Some("ab12.skyctl.link"), Some(8443));
        let h = headers_with(secure.clone(), "/").await;
        let csp = h[header::CONTENT_SECURITY_POLICY].to_str().unwrap();
        assert!(csp.contains("connect-src 'self' https://ab12.skyctl.link:8443;"), "{csp}");
        assert!(!csp.contains("other99") && !csp.contains('*'));
        // the docs page never gets it
        let d = headers_with(secure.clone(), "/api/docs").await;
        assert!(!d[header::CONTENT_SECURITY_POLICY].to_str().unwrap().contains("skyctl.link"));
        // the state changes: the header follows with no restart
        secure.set_test_name(None, None);
        let h = headers_with(secure, "/").await;
        assert!(!h[header::CONTENT_SECURITY_POLICY].to_str().unwrap().contains("skyctl.link"));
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
