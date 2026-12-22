//! The Secure address's TLS listener (ADR 0085, slice H3): `https://<id>.<zone>` served by this same application, next to the plain http listeners, which it
//! never replaces and never redirects to.
//!
//! * **Only with a certificate that is good.** The listener is bound when [`SecureName::certificate`] has one and [`load`] accepts it: readable, its key matches
//!   its chain, valid now by the box's clock, and naming exactly the box's name. Anything else (none, ended, another name, a damaged file) and the port is
//!   closed: nothing is served on https, and the plain http address goes on as it was. A browser would block such a certificate anyway; the page simply does not
//!   offer the address (`https_port` is absent from the status).
//! * **Reloaded, not restarted.** A renewal puts a new certificate in use and raises the [`SecureName::subscribe`] counter; the next connection uses the new
//!   one, the ones open keep the old until they end. The certificate's end is also watched by the clock.
//! * **Port 443, else 8443.** The service unit's `CAP_NET_BIND_SERVICE` covers every port below 1024 (it is what port 80 uses, ADR 0063), so 443 is bound when
//!   it is free; when it is taken (another web server) or not allowed (a manual run), 8443. `SKYCTL_SECURE_BIND` names one address instead (`off` for none).
//!   The key is read from the store's file (0600, `store.rs`) and lives in this process only.
//! * **The same application, the same rules.** The request goes through the same router: the access layer (sign-in, roles, Host and Origin lists, CSRF), the
//!   Content-Security-Policy and `nosniff` (`webheaders.rs`). The listener marks its requests [`Https`] and [`Tls`]: the session cookie is then
//!   `__Host-skyctl_session` (`Secure`, `Path=/`, no `Domain`), a separate origin with its own sign-in. No HSTS is sent: the plain http address must stay usable
//!   when a certificate ends. HTTP/1.1 only (a WebSocket upgrade is a plain HTTP/1.1 one).

use super::store::CertFiles;
use super::SecureName;
use crate::access_http::{Access, Https, Tls};
use axum::body::Body;
use hyper::body::Incoming;
use hyper_util::rt::{TokioIo, TokioTimer};
use rustls::crypto::ring as ring_provider;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs1KeyDer, PrivatePkcs8KeyDer, PrivateSec1KeyDer};
use rustls::server::{ClientHello, ResolvesServerCert};
use rustls::sign::CertifiedKey;
use std::net::SocketAddr;
use std::sync::{Arc, RwLock};
use std::time::Duration;
use tokio::net::TcpListener;
use tower::ServiceExt;

pub const PORT_MAIN: u16 = 443;
pub const PORT_FALLBACK: u16 = 8443;
/// At most this many TLS connections at once (the box is a Pi; a flood of half-open handshakes must not take the plain listeners' share).
const MAX_CONNECTIONS: usize = 128;
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
const HEADER_TIMEOUT: Duration = Duration::from_secs(30);

/// Why a certificate in the store is not used.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Reject {
    Unreadable,
    KeyMismatch,
    WrongName,
    NotYetValid,
    Expired,
}

/// A certificate that passed [`load`].
pub struct Loaded {
    pub key: Arc<CertifiedKey>,
    pub not_after: i64,
}

/// Does a certificate's DNS name (`name` or `*.rest`) cover `host`?
pub fn name_covers(pattern: &str, host: &str) -> bool {
    let (p, h) = (pattern.trim_end_matches('.').to_ascii_lowercase(), host.trim_end_matches('.').to_ascii_lowercase());
    if let Some(rest) = p.strip_prefix("*.") {
        return h.split_once('.').is_some_and(|(first, tail)| !first.is_empty() && tail == rest);
    }
    p == h
}

/// Reads the files and accepts them only when the certificate can be served for `name` at `now` (Unix seconds).
pub fn load(files: &CertFiles, name: &str, now: i64) -> Result<Loaded, Reject> {
    let chain_pem = std::fs::read(&files.fullchain).map_err(|_| Reject::Unreadable)?;
    let key_pem = std::fs::read(&files.private_key).map_err(|_| Reject::Unreadable)?;
    let mut chain: Vec<CertificateDer<'static>> = Vec::new();
    for p in x509_parser::pem::Pem::iter_from_buffer(&chain_pem) {
        let p = p.map_err(|_| Reject::Unreadable)?;
        if p.label == "CERTIFICATE" {
            chain.push(CertificateDer::from(p.contents));
        }
    }
    let leaf = chain.first().ok_or(Reject::Unreadable)?;
    let (_, cert) = x509_parser::parse_x509_certificate(leaf).map_err(|_| Reject::Unreadable)?;
    let v = cert.validity();
    if v.not_before.timestamp() > now {
        return Err(Reject::NotYetValid);
    }
    if v.not_after.timestamp() <= now {
        return Err(Reject::Expired);
    }
    let covers = match cert.subject_alternative_name() {
        Ok(Some(san)) => san.value.general_names.iter().any(|g| matches!(g, x509_parser::extensions::GeneralName::DNSName(d) if name_covers(d, name))),
        _ => false,
    };
    if !covers {
        return Err(Reject::WrongName);
    }
    let not_after = v.not_after.timestamp();
    let mut key: Option<PrivateKeyDer<'static>> = None;
    for p in x509_parser::pem::Pem::iter_from_buffer(&key_pem) {
        let p = p.map_err(|_| Reject::Unreadable)?;
        key = match p.label.as_str() {
            "PRIVATE KEY" => Some(PrivatePkcs8KeyDer::from(p.contents).into()),
            "EC PRIVATE KEY" => Some(PrivateSec1KeyDer::from(p.contents).into()),
            "RSA PRIVATE KEY" => Some(PrivatePkcs1KeyDer::from(p.contents).into()),
            _ => continue,
        };
        break;
    }
    let signing = ring_provider::sign::any_supported_type(&key.ok_or(Reject::Unreadable)?).map_err(|_| Reject::Unreadable)?;
    let ck = CertifiedKey::new(chain, signing);
    ck.keys_match().map_err(|_| Reject::KeyMismatch)?;
    Ok(Loaded { key: Arc::new(ck), not_after })
}

/// The certificate the listener offers, swapped when a renewal arrives. It also refuses at handshake time once the certificate has ended.
pub struct Resolver {
    cur: RwLock<Option<Loaded>>,
    now: Arc<dyn Fn() -> i64 + Send + Sync>,
}

impl std::fmt::Debug for Resolver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Resolver")
    }
}

impl Resolver {
    pub fn new(now: Arc<dyn Fn() -> i64 + Send + Sync>) -> Arc<Resolver> {
        Arc::new(Resolver { cur: RwLock::new(None), now })
    }

    pub fn set(&self, l: Option<Loaded>) {
        if let Ok(mut g) = self.cur.write() {
            *g = l;
        }
    }

    pub fn not_after(&self) -> Option<i64> {
        self.cur.read().ok().and_then(|g| g.as_ref().map(|l| l.not_after))
    }
}

impl ResolvesServerCert for Resolver {
    fn resolve(&self, _hello: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        let g = self.cur.read().ok()?;
        g.as_ref().filter(|l| l.not_after > (self.now)()).map(|l| l.key.clone())
    }
}

pub fn acceptor(resolver: Arc<Resolver>) -> tokio_rustls::TlsAcceptor {
    let mut cfg = rustls::ServerConfig::builder_with_provider(Arc::new(ring_provider::default_provider()))
        .with_protocol_versions(&[&rustls::version::TLS13, &rustls::version::TLS12])
        .expect("ring supports TLS 1.2 and 1.3")
        .with_no_client_auth()
        .with_cert_resolver(resolver);
    cfg.alpn_protocols = vec![b"http/1.1".to_vec()];
    tokio_rustls::TlsAcceptor::from(Arc::new(cfg))
}

/// Where to listen: `SKYCTL_SECURE_BIND` (an address, or `off`), else 443 and then 8443 on every IPv4 interface.
pub fn candidates(spec: Option<&str>) -> Vec<SocketAddr> {
    match spec.map(str::trim).filter(|s| !s.is_empty()) {
        Some(s) if s.eq_ignore_ascii_case("off") || s.eq_ignore_ascii_case("none") => vec![],
        Some(s) => match s.parse() {
            Ok(a) => vec![a],
            Err(_) => {
                log::warn!("SKYCTL_SECURE_BIND is ignored: {s:?} is not an address and a port (such as 0.0.0.0:443) or `off`");
                candidates(None)
            }
        },
        None => vec![SocketAddr::from(([0, 0, 0, 0], PORT_MAIN)), SocketAddr::from(([0, 0, 0, 0], PORT_FALLBACK))],
    }
}

/// The first address that binds.
pub async fn bind_first(addrs: &[SocketAddr]) -> Option<TcpListener> {
    for a in addrs {
        match TcpListener::bind(a).await {
            Ok(l) => return Some(l),
            Err(e) => log::info!("secure address: cannot listen on {a}: {e}"),
        }
    }
    None
}

/// What the person's connection looks like to the rest of the server: the same as `listen::serve` makes it, plus the TLS marks.
async fn connection(tcp: tokio::net::TcpStream, acceptor: tokio_rustls::TlsAcceptor, app: axum::Router) {
    let (Ok(peer), Ok(local)) = (tcp.peer_addr(), tcp.local_addr()) else { return };
    let Ok(Ok(stream)) = tokio::time::timeout(HANDSHAKE_TIMEOUT, acceptor.accept(tcp)).await else { return };
    let svc = hyper::service::service_fn(move |req: hyper::Request<Incoming>| {
        let app = app.clone();
        async move {
            let mut req = req.map(Body::new);
            let ext = req.extensions_mut();
            ext.insert(axum::extract::ConnectInfo(peer));
            ext.insert(crate::remote::LocalAddr(local));
            ext.insert(Https);
            ext.insert(Tls);
            Ok::<_, std::convert::Infallible>(app.oneshot(req).await.unwrap_or_else(|never| match never {}))
        }
    });
    let _ = hyper::server::conn::http1::Builder::new().timer(TokioTimer::new()).header_read_timeout(HEADER_TIMEOUT).serve_connection(TokioIo::new(stream), svc).with_upgrades().await;
}

/// The certificate to serve right now, or why none.
fn current(secure: &SecureName) -> Option<Loaded> {
    let files = secure.certificate()?;
    let name = secure.name()?;
    match load(&files, &name, secure.now()) {
        Ok(l) => Some(l),
        Err(r) => {
            log::warn!("secure address: the certificate is not used for https: {r:?}");
            None
        }
    }
}

/// The listener's whole life: waits for a good certificate, binds, serves, reloads on renewal, and lets go of the port when the certificate stops being good.
/// Ends when `stop` is raised. Never touches the plain http listeners.
pub async fn run(secure: SecureName, access: Arc<Access>, app: axum::Router, bind_spec: Option<String>, mut stop: tokio::sync::watch::Receiver<bool>) {
    let addrs = candidates(bind_spec.as_deref());
    if addrs.is_empty() {
        log::info!("secure address: the https listener is off (SKYCTL_SECURE_BIND)");
        return;
    }
    let mut changed = secure.subscribe();
    let clock = secure.clone();
    let resolver = Resolver::new(Arc::new(move || clock.now()));
    let acceptor = acceptor(resolver.clone());
    let permits = Arc::new(tokio::sync::Semaphore::new(MAX_CONNECTIONS));
    loop {
        // 1. wait for a certificate worth serving
        let Some(first) = current(&secure) else {
            tokio::select! {
                _ = stop.wait_for(|s| *s) => return,
                _ = changed.changed() => {}
                _ = tokio::time::sleep(Duration::from_secs(30)) => {}
            }
            continue;
        };
        let Some(listener) = bind_first(&addrs).await else {
            log::warn!("secure address: no port could be bound for https; the plain http address is unaffected");
            tokio::select! {
                _ = stop.wait_for(|s| *s) => return,
                _ = tokio::time::sleep(Duration::from_secs(60)) => {}
            }
            continue;
        };
        let port = listener.local_addr().map(|a| a.port()).ok();
        resolver.set(Some(first));
        access.set_secure_host(secure.name().as_deref());
        secure.set_https_port(port);
        log::info!("SkyCtl listening on https://{} (the Secure address)", listener.local_addr().map(|a| a.to_string()).unwrap_or_default());
        // 2. serve until the certificate stops being good
        loop {
            let wait = resolver.not_after().map(|na| (na - secure.now() + 1).clamp(1, 300) as u64).unwrap_or(30);
            tokio::select! {
                _ = stop.wait_for(|s| *s) => {
                    secure.set_https_port(None);
                    return;
                }
                _ = changed.changed() => {}
                _ = tokio::time::sleep(Duration::from_secs(wait)) => {}
                r = listener.accept() => {
                    if let Ok((tcp, _)) = r {
                        if let Ok(permit) = permits.clone().try_acquire_owned() {
                            let (a, app) = (acceptor.clone(), app.clone());
                            tokio::spawn(async move {
                                connection(tcp, a, app).await;
                                drop(permit);
                            });
                        }
                    }
                    continue;
                }
            }
            match current(&secure) {
                Some(l) => resolver.set(Some(l)),
                None => break,
            }
        }
        resolver.set(None);
        access.set_secure_host(None);
        secure.set_https_port(None);
        log::info!("secure address: no certificate worth serving any more; the https port is closed");
    }
}
