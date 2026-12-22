//! The TLS listener of the Secure address against real TLS handshakes. The certificates are made here for a fake name by a fake authority; no relay, no
//! Let's Encrypt, no internet. What only a Pi and a phone can show (port 443 under the service unit, Safari's trust of the real chain) is in the pull request.

use super::fakes::TestHost;
use super::store::{Settings, Store};
use super::tls::*;
use super::*;
use crate::access_http::{Access, Https, Tls};
use crate::remote::Listener;
use rustls::pki_types::{CertificateDer, ServerName};
use std::path::PathBuf;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const NAME: &str = "ab12cd34ef56.box.test.example";

struct Pki {
    ca: rcgen::CertifiedIssuer<'static, rcgen::KeyPair>,
}

impl Pki {
    fn new() -> Pki {
        let mut p = rcgen::CertificateParams::new(Vec::<String>::new()).unwrap();
        p.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
        p.distinguished_name.push(rcgen::DnType::CommonName, "Fake test authority");
        Pki { ca: rcgen::CertifiedIssuer::self_signed(p, rcgen::KeyPair::generate().unwrap()).unwrap() }
    }

    fn root(&self) -> CertificateDer<'static> {
        AsRef::<rcgen::Certificate>::as_ref(&self.ca).der().clone()
    }

    /// `(chain pem, key pem)` of a leaf for `names`, valid from `nb` to `na` (Unix seconds).
    fn leaf(&self, names: &[&str], nb: i64, na: i64) -> (String, String) {
        let mut p = rcgen::CertificateParams::new(names.iter().map(|s| s.to_string()).collect::<Vec<_>>()).unwrap();
        p.not_before = time::OffsetDateTime::from_unix_timestamp(nb).unwrap();
        p.not_after = time::OffsetDateTime::from_unix_timestamp(na).unwrap();
        let kp = rcgen::KeyPair::generate().unwrap();
        let cert = p.signed_by(&kp, &self.ca).unwrap();
        (format!("{}{}", cert.pem(), AsRef::<rcgen::Certificate>::as_ref(&self.ca).pem()), kp.serialize_pem())
    }
}

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("skyctl-tls-{name}-{}-{}", std::process::id(), skyctl_access::new_id("")));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

struct Box_ {
    dir: PathBuf,
    host: Arc<TestHost>,
    pki: Pki,
}

impl Box_ {
    fn new(name: &str) -> Box_ {
        Box_ { dir: tmp(name), host: TestHost::new(), pki: Pki::new() }
    }

    fn now(&self) -> i64 {
        use super::Host;
        self.host.now()
    }

    /// The store of a registered box with this certificate in use, turned on.
    fn install(&self, names: &[&str], nb: i64, na: i64) {
        let store = Store::open(&self.dir).unwrap();
        let (chain, key) = self.pki.leaf(names, nb, na);
        store.install(false, &chain, &key, names.iter().map(|s| s.to_string()).collect(), nb, na, self.now()).unwrap();
        let mut p = store.persisted();
        p.id = Some("ab12cd34ef56".into());
        p.name = Some(NAME.into());
        store.set_persisted(&p).unwrap();
        store.set_settings(&Settings { enabled: true, ..Default::default() }).unwrap();
    }

    fn secure(&self) -> SecureName {
        SecureName::open(&self.dir, self.host.clone(), None, Config::default())
    }
}

async fn until(what: &str, mut f: impl FnMut() -> bool) {
    let end = std::time::Instant::now() + Duration::from_secs(10);
    while !f() {
        assert!(std::time::Instant::now() < end, "waited for: {what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn app() -> axum::Router {
    use axum::extract::{ConnectInfo, Extension};
    axum::Router::new()
        .route(
            "/who",
            axum::routing::get(|ConnectInfo(a): ConnectInfo<std::net::SocketAddr>, https: Option<Extension<Https>>, tls: Option<Extension<Tls>>| async move {
                format!("https={} tls={} peer={}", https.is_some(), tls.is_some(), a.ip())
            }),
        )
        .layer(axum::middleware::from_fn_with_state(SecureName::default(), crate::webheaders::layer))
}

struct Running {
    secure: SecureName,
    access: Arc<Access>,
    stop: tokio::sync::watch::Sender<bool>,
    task: tokio::task::JoinHandle<()>,
}

fn start(b: &Box_) -> Running {
    let secure = b.secure();
    let access = Access::new(&b.dir, Arc::new(Journal::default()));
    let (stop, rx) = tokio::sync::watch::channel(false);
    let task = tokio::spawn(run(secure.clone(), access.clone(), app(), Some("127.0.0.1:0".into()), rx));
    Running { secure, access, stop, task }
}

impl Running {
    async fn stop(self) {
        let _ = self.stop.send(true);
        self.task.await.unwrap();
    }
}

fn connector(root: CertificateDer<'static>) -> tokio_rustls::TlsConnector {
    let mut roots = rustls::RootCertStore::empty();
    roots.add(root).unwrap();
    let cfg = rustls::ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_root_certificates(roots)
        .with_no_client_auth();
    tokio_rustls::TlsConnector::from(Arc::new(cfg))
}

/// One request over a real handshake: the whole answer and the DER of the leaf the server showed.
async fn get(port: u16, server_name: &str, root: CertificateDer<'static>, path: &str) -> std::io::Result<(String, Vec<u8>)> {
    let tcp = tokio::net::TcpStream::connect(("127.0.0.1", port)).await?;
    let mut s = connector(root).connect(ServerName::try_from(server_name.to_string()).unwrap(), tcp).await?;
    let leaf = s.get_ref().1.peer_certificates().unwrap()[0].as_ref().to_vec();
    s.write_all(format!("GET {path} HTTP/1.1\r\nHost: {NAME}\r\nConnection: close\r\n\r\n").as_bytes()).await?;
    let mut out = String::new();
    let _ = s.read_to_string(&mut out).await;
    Ok((out, leaf))
}

#[test]
fn a_certificates_names_are_matched_exactly_or_by_one_wildcard_label() {
    assert!(name_covers(NAME, NAME) && name_covers(&NAME.to_uppercase(), NAME));
    assert!(name_covers("*.box.test.example", "ab12.box.test.example"));
    assert!(!name_covers("*.box.test.example", "box.test.example"), "a wildcard needs a label");
    assert!(!name_covers("*.box.test.example", "a.b.box.test.example"), "and covers one only");
    assert!(!name_covers("other.box.test.example", NAME));
}

#[test]
fn only_a_valid_certificate_for_the_boxs_name_with_its_own_key_is_accepted() {
    let b = Box_::new("load");
    let now = b.now();
    let day = 86400;
    b.install(&[NAME, &format!("*.{NAME}")], now - day, now + 60 * day);
    let files = Store::open(&b.dir).unwrap().current(false).unwrap();
    assert!(load(&files, NAME, now).is_ok());
    assert_eq!(load(&files, "ffffffffffff.box.test.example", now).err(), Some(Reject::WrongName), "another box's name");
    assert_eq!(load(&files, NAME, now + 61 * day).err(), Some(Reject::Expired));
    assert_eq!(load(&files, NAME, now - 2 * day).err(), Some(Reject::NotYetValid));
    // a chain with another certificate's key
    let (chain, _) = b.pki.leaf(&[NAME], now - day, now + day);
    let (_, other_key) = b.pki.leaf(&[NAME], now - day, now + day);
    std::fs::write(&files.fullchain, chain).unwrap();
    std::fs::write(&files.private_key, other_key).unwrap();
    assert_eq!(load(&files, NAME, now).err(), Some(Reject::KeyMismatch));
    std::fs::write(&files.private_key, "not a key").unwrap();
    assert_eq!(load(&files, NAME, now).err(), Some(Reject::Unreadable));
}

#[test]
fn the_default_places_are_443_then_8443_and_the_environment_can_name_one_or_none() {
    assert_eq!(candidates(None).iter().map(|a| a.port()).collect::<Vec<_>>(), vec![443, 8443]);
    assert_eq!(candidates(Some("127.0.0.1:9443")), vec!["127.0.0.1:9443".parse().unwrap()]);
    assert!(candidates(Some("off")).is_empty());
    assert_eq!(candidates(Some("nonsense")).len(), 2, "an unreadable value is ignored, not obeyed");
}

#[tokio::test]
async fn a_taken_port_falls_back_to_the_next_one() {
    let taken = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let busy = taken.local_addr().unwrap();
    let free = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let ok = free.local_addr().unwrap();
    drop(free);
    let l = bind_first(&[busy, ok]).await.expect("the second one is free");
    assert_eq!(l.local_addr().unwrap(), ok);
    assert!(bind_first(&[busy]).await.is_none());
}

#[tokio::test]
async fn a_real_handshake_serves_the_same_app_with_the_same_headers_and_the_tls_marks() {
    let b = Box_::new("serve");
    let now = b.now();
    b.install(&[NAME, &format!("*.{NAME}")], now - 3600, now + 60 * 86400);
    let r = start(&b);
    until("the listener", || r.secure.https_port().is_some()).await;
    let port = r.secure.https_port().unwrap();
    let (answer, _) = get(port, NAME, b.pki.root(), "/who").await.unwrap();
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    assert!(answer.contains("https=true tls=true peer=127.0.0.1"), "{answer}");
    let lower = answer.to_lowercase();
    assert!(lower.contains("content-security-policy: default-src 'self'") && lower.contains("x-content-type-options: nosniff"), "{answer}");
    assert!(!lower.contains("strict-transport-security"), "no HSTS: the plain address must stay usable");
    assert!(r.access.host_allowed(NAME, true) && !r.access.host_allowed(NAME, false), "the name is a Host the box answers to while it serves it, on the TLS listener only");
    assert!(!r.access.host_allowed("ffffffffffff.box.test.example", true));
    // the status says so
    let v = r.secure.view();
    assert_eq!(v["https"], json!({ "listening": true, "port": port }));
    assert_eq!(r.secure.status().unwrap().https_port, Some(port));
    assert!(r.secure.status().unwrap().expires.is_some());
    // a name the certificate does not cover is refused by the client, as a browser would
    assert!(get(port, "other.box.test.example", b.pki.root(), "/who").await.is_err());
    // a client that does not trust the authority is refused too
    assert!(get(port, NAME, Pki::new().root(), "/who").await.is_err());
    r.stop().await;
}

#[tokio::test]
async fn a_renewed_certificate_is_used_by_the_next_connection_without_a_restart() {
    let b = Box_::new("reload");
    let now = b.now();
    b.install(&[NAME], now - 3600, now + 30 * 86400);
    let r = start(&b);
    until("the listener", || r.secure.https_port().is_some()).await;
    let port = r.secure.https_port().unwrap();
    let (_, first) = get(port, NAME, b.pki.root(), "/who").await.unwrap();
    b.install(&[NAME], now - 60, now + 90 * 86400);
    // the state machine does this after an order; turning it on again is the same signal
    r.secure.set(Some(true), None).unwrap();
    let mut second = first.clone();
    for _ in 0..100 {
        second = get(port, NAME, b.pki.root(), "/who").await.unwrap().1;
        if second != first {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_ne!(first, second, "a new certificate was shown");
    assert_eq!(r.secure.https_port(), Some(port), "the same port: no restart");
    r.stop().await;
}

#[tokio::test]
async fn nothing_is_served_without_a_good_certificate_and_the_port_is_closed_when_it_ends_or_is_turned_off() {
    // none at all
    let none = Box_::new("none");
    let r = start(&none);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(r.secure.https_port(), None);
    assert!(r.secure.view()["https"]["listening"] == json!(false));
    r.stop().await;
    // a certificate for another name is never used
    let wrong = Box_::new("wrong");
    let now = wrong.now();
    wrong.install(&["ffffffffffff.box.test.example"], now - 3600, now + 30 * 86400);
    let r = start(&wrong);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(r.secure.https_port(), None, "the name does not match");
    r.stop().await;
    // an expired one is not used, and a running listener lets go of its port when its certificate ends
    let b = Box_::new("ends");
    let now = b.now();
    b.install(&[NAME], now - 3600, now + 10 * 86400);
    let r = start(&b);
    until("the listener", || r.secure.https_port().is_some()).await;
    assert!(r.access.host_allowed(NAME, true));
    b.host.advance_days(11);
    r.secure.set(Some(true), None).unwrap();
    until("the port is closed", || r.secure.https_port().is_none()).await;
    assert!(!r.access.host_allowed(NAME, true), "not a Host any more");
    r.stop().await;
    // turned off: closed, and back when turned on again
    let b = Box_::new("off");
    let now = b.now();
    b.install(&[NAME], now - 3600, now + 30 * 86400);
    let r = start(&b);
    until("the listener", || r.secure.https_port().is_some()).await;
    r.secure.set(Some(false), None).unwrap();
    until("closed", || r.secure.https_port().is_none()).await;
    r.secure.set(Some(true), None).unwrap();
    until("open again", || r.secure.https_port().is_some()).await;
    r.stop().await;
}

#[tokio::test]
async fn a_certificate_that_ended_is_refused_at_the_handshake_even_before_the_listener_notices() {
    let b = Box_::new("handshake-ended");
    let now = b.now();
    b.install(&[NAME], now - 3600, now + 86400);
    let files = Store::open(&b.dir).unwrap().current(false).unwrap();
    let loaded = load(&files, NAME, now).unwrap();
    let clock = Arc::new(std::sync::atomic::AtomicI64::new(now));
    let c2 = clock.clone();
    let resolver = Resolver::new(Arc::new(move || c2.load(std::sync::atomic::Ordering::SeqCst)));
    resolver.set(Some(loaded));
    let acceptor = acceptor(resolver);
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    let a2 = acceptor.clone();
    tokio::spawn(async move {
        loop {
            if let Ok((tcp, _)) = l.accept().await {
                let a = a2.clone();
                tokio::spawn(async move {
                    let _ = a.accept(tcp).await;
                });
            }
        }
    });
    let tcp = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    assert!(connector(b.pki.root()).connect(ServerName::try_from(NAME.to_string()).unwrap(), tcp).await.is_ok());
    clock.store(now + 2 * 86400, std::sync::atomic::Ordering::SeqCst);
    let tcp = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    assert!(connector(b.pki.root()).connect(ServerName::try_from(NAME.to_string()).unwrap(), tcp).await.is_err(), "no certificate is offered once it ended");
}

#[test]
fn the_session_cookie_of_the_secure_address_is_host_prefixed_and_only_that_one_is_read_there() {
    use crate::access_http::{cookie_name, session_cookie};
    let c = session_cookie("sk_s_abc", true, true, true);
    assert!(c.starts_with("__Host-skyctl_session=sk_s_abc;") && c.contains("; Secure") && c.contains("; Path=/") && !c.to_lowercase().contains("domain"), "{c}");
    assert!(c.contains("HttpOnly") && c.contains("SameSite=Lax"));
    assert_eq!(cookie_name(false), "skyctl_session");
    let plain = session_cookie("sk_s_abc", false, false, false);
    assert!(plain.starts_with("skyctl_session=") && !plain.contains("Secure"), "{plain}");
    // even a prefixed cookie asked for without the secure flag is made Secure: a browser ignores a __Host- cookie without it
    assert!(session_cookie("x", false, false, true).contains("; Secure"));
}

/// One request over a real handshake with these extra header lines (`Name: value`), and the status line plus the body.
async fn get_with(port: u16, root: CertificateDer<'static>, host: &str, path: &str, extra: &[&str]) -> String {
    let tcp = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let mut s = connector(root).connect(ServerName::try_from(NAME.to_string()).unwrap(), tcp).await.unwrap();
    let more: String = extra.iter().map(|h| format!("{h}\r\n")).collect();
    s.write_all(format!("GET {path} HTTP/1.1\r\nHost: {host}\r\n{more}Connection: close\r\n\r\n").as_bytes()).await.unwrap();
    let mut out = String::new();
    let _ = s.read_to_string(&mut out).await;
    out
}

async fn plain_get(addr: std::net::SocketAddr, host: &str, path: &str) -> String {
    let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
    s.write_all(format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n").as_bytes()).await.unwrap();
    let mut out = String::new();
    let _ = s.read_to_string(&mut out).await;
    out
}

/// The real access layer in front of a few real routes (an open box: nobody to sign in).
#[tokio::test]
async fn the_secure_name_is_a_host_on_the_tls_listener_only_and_a_cross_site_request_reaches_nothing_private() {
    let b = Box_::new("access");
    let now = b.now();
    b.install(&[NAME, &format!("*.{NAME}")], now - 3600, now + 60 * 86400);
    let secure = b.secure();
    let access = Access::new(&b.dir, Arc::new(Journal::default()));
    let app = axum::Router::new()
        .route("/api/hello", axum::routing::get(|| async { "hello" }))
        .route("/snapshot.jpg", axum::routing::get(|| async { "picture" }))
        .layer(axum::middleware::from_fn_with_state(access.clone(), crate::access_http::layer));
    let (stop, rx) = tokio::sync::watch::channel(false);
    let task = tokio::spawn(run(secure.clone(), access.clone(), app.clone(), Some("127.0.0.1:0".into()), rx));
    until("the listener", || secure.https_port().is_some()).await;
    let port = secure.https_port().unwrap();
    let root = b.pki.root();

    // on the TLS listener: the name is a Host, a same-origin or header-less request is served
    let ok = get_with(port, root.clone(), NAME, "/snapshot.jpg", &[]).await;
    assert!(ok.starts_with("HTTP/1.1 200"), "{ok}");
    let same = get_with(port, root.clone(), NAME, "/snapshot.jpg", &["Sec-Fetch-Site: same-origin"]).await;
    assert!(same.starts_with("HTTP/1.1 200"), "{same}");
    let typed = get_with(port, root.clone(), NAME, "/snapshot.jpg", &["Sec-Fetch-Site: none"]).await;
    assert!(typed.starts_with("HTTP/1.1 200"), "{typed}");
    // a plain image or script from a page of another site, or of a sibling name: refused
    for site in ["cross-site", "same-site"] {
        let r = get_with(port, root.clone(), NAME, "/snapshot.jpg", &[&format!("Sec-Fetch-Site: {site}")]).await;
        assert!(r.starts_with("HTTP/1.1 403"), "{site}: {r}");
    }
    // the reachability check of the plain page: a cors fetch of the public /api/hello from another origin still works
    let reach = get_with(port, root.clone(), NAME, "/api/hello", &["Sec-Fetch-Site: cross-site", "Sec-Fetch-Mode: cors", "Origin: http://192.168.1.20:8080"]).await;
    assert!(reach.starts_with("HTTP/1.1 200") && reach.contains("hello"), "{reach}");
    let dest = get_with(port, root.clone(), NAME, "/api/hello", &["Sec-Fetch-Site: cross-site", "Sec-Fetch-Dest: image"]).await;
    assert!(dest.starts_with("HTTP/1.1 200"), "a public answer is public: {dest}");

    // on a plain listener (no Tls mark) the same name is not a Host
    let plain = {
        let svc = app.clone().layer(axum::Extension(Listener::Lan));
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        tokio::spawn(async move { let _ = axum::serve(l, svc.into_make_service_with_connect_info::<std::net::SocketAddr>()).await; });
        addr
    };
    let r = plain_get(plain, NAME, "/api/hello").await;
    assert!(r.starts_with("HTTP/1.1 421"), "the secure name over plain http: {r}");
    let r = plain_get(plain, "127.0.0.1", "/api/hello").await;
    assert!(r.starts_with("HTTP/1.1 200"), "{r}");

    let _ = stop.send(true);
    task.await.unwrap();
}
