//! Which ports the server listens on (ADR 0063, P6.S1.8).
//!
//! By default port 80 AND port 8080, the same application, no redirect. `SKYCTL_BIND` (or `--bind`) wins: then only that address is bound and
//! a failure is an error, as before. Without it, 8080 must bind (the box is useless without it); 80 may fail (taken by another web server, or
//! the process has no `CAP_NET_BIND_SERVICE` on a manual run): the box then serves on 8080 alone and says `port_fallback` once. A box never
//! fails to start because of port 80.

use std::net::SocketAddr;
use tokio::net::TcpListener;

pub const PORT_MAIN: u16 = 80;
pub const PORT_LEGACY: u16 = 8080;

/// What was bound, and what was given up.
pub struct Bound {
    pub listeners: Vec<TcpListener>,
    /// Why port 80 is not held, when it is not (the text of the log line `port_fallback`).
    pub fallback: Option<String>,
}

impl Bound {
    /// The ports held, in the order they were asked for.
    pub fn ports(&self) -> Vec<u16> {
        self.listeners.iter().filter_map(|l| l.local_addr().ok()).map(|a| a.port()).collect()
    }

    /// The port a person types: 80 when held, else the first one.
    pub fn visible_port(&self) -> u16 {
        let p = self.ports();
        if p.contains(&PORT_MAIN) { PORT_MAIN } else { p.first().copied().unwrap_or(PORT_LEGACY) }
    }
}

/// The two default addresses (all IPv4 interfaces, as the single address was).
pub fn default_addrs() -> (SocketAddr, SocketAddr) {
    (SocketAddr::from(([0, 0, 0, 0], PORT_LEGACY)), SocketAddr::from(([0, 0, 0, 0], PORT_MAIN)))
}

/// Binds what `explicit` names, or the two defaults.
pub async fn bind(explicit: Option<&str>) -> std::io::Result<Bound> {
    match explicit.map(str::trim).filter(|s| !s.is_empty()) {
        Some(addr) => Ok(Bound { listeners: vec![TcpListener::bind(addr).await?], fallback: None }),
        None => {
            let (legacy, main) = default_addrs();
            bind_pair(legacy, main).await
        }
    }
}

/// `legacy` must bind; `main` may fail and is then reported in `fallback`.
pub async fn bind_pair(legacy: SocketAddr, main: SocketAddr) -> std::io::Result<Bound> {
    let l = TcpListener::bind(legacy).await?;
    match TcpListener::bind(main).await {
        Ok(m) => Ok(Bound { listeners: vec![m, l], fallback: None }),
        Err(e) => {
            let why = match e.kind() {
                std::io::ErrorKind::AddrInUse => "the port is taken by another program".to_string(),
                std::io::ErrorKind::PermissionDenied => "this process may not bind a port below 1024 (the service unit gives it CAP_NET_BIND_SERVICE)".to_string(),
                _ => e.to_string(),
            };
            Ok(Bound { listeners: vec![l], fallback: Some(format!("port_fallback: cannot listen on {main}: {why}; serving on {legacy} only")) })
        }
    }
}

/// What a connection is: who is on the other end and which of the box's own addresses they reached.
#[derive(Clone, Copy, Debug)]
pub struct Link {
    pub peer: SocketAddr,
    pub local: SocketAddr,
}

impl axum::extract::connect_info::Connected<axum::serve::IncomingStream<'_>> for Link {
    fn connect_info(s: axum::serve::IncomingStream<'_>) -> Self {
        let peer = s.remote_addr();
        Link { peer, local: s.local_addr().unwrap_or(peer) }
    }
}

/// Puts what the rest of the server reads into the request: the peer's address (`ConnectInfo<SocketAddr>`, as before) and the local one.
async fn describe(axum::extract::ConnectInfo(link): axum::extract::ConnectInfo<Link>, mut req: axum::extract::Request, next: axum::middleware::Next) -> axum::response::Response {
    req.extensions_mut().insert(axum::extract::ConnectInfo(link.peer));
    req.extensions_mut().insert(crate::remote::LocalAddr(link.local));
    next.run(req).await
}

/// Serves `app` on one listener. EVERY listener goes through here, so they are built the same way: with the peer's address in the request
/// extensions (`ConnectInfo<SocketAddr>`), which the sign-in limiter and the audit log read, and the address the connection arrived at
/// (`LocalAddr`), which tells a tailnet peer from a LAN one. Without them all clients would share one entry.
pub async fn serve(l: TcpListener, app: axum::Router, mut stop: tokio::sync::watch::Receiver<bool>) -> std::io::Result<()> {
    let app = app.layer(axum::middleware::from_fn(describe));
    axum::serve(l, app.into_make_service_with_connect_info::<Link>())
        .with_graceful_shutdown(async move {
            let _ = stop.wait_for(|s| *s).await;
        })
        .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn two_clients_on_each_listener_are_seen_at_their_own_addresses() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let app = axum::Router::new().route("/who", axum::routing::get(|axum::extract::ConnectInfo(a): axum::extract::ConnectInfo<SocketAddr>| async move { a.to_string() }));
        let b = bind_pair(loopback(), loopback()).await.unwrap();
        let (_tx, rx) = tokio::sync::watch::channel(false);
        let mut ports = vec![];
        for l in b.listeners {
            ports.push(l.local_addr().unwrap());
            tokio::spawn(serve(l, app.clone(), rx.clone()));
        }
        for server in ports {
            let mut seen = vec![];
            for _ in 0..2 {
                let mut c = tokio::net::TcpStream::connect(server).await.unwrap();
                let mine = c.local_addr().unwrap().to_string();
                c.write_all(b"GET /who HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n").await.unwrap();
                let mut out = String::new();
                c.read_to_string(&mut out).await.unwrap();
                assert!(out.ends_with(&mine), "{server}: the handler saw {out:?}, the client is {mine}");
                seen.push(mine);
            }
            assert_ne!(seen[0], seen[1], "two clients are two addresses");
        }
    }

    fn loopback() -> SocketAddr {
        SocketAddr::from(([127, 0, 0, 1], 0))
    }

    #[tokio::test]
    async fn both_ports_are_held_when_both_are_free() {
        let b = bind_pair(loopback(), loopback()).await.unwrap();
        assert_eq!(b.listeners.len(), 2);
        assert!(b.fallback.is_none());
    }

    #[tokio::test]
    async fn a_taken_main_port_is_a_fallback_not_a_failure() {
        let taken = TcpListener::bind(loopback()).await.unwrap();
        let b = bind_pair(loopback(), taken.local_addr().unwrap()).await.unwrap();
        assert_eq!(b.listeners.len(), 1);
        let why = b.fallback.clone().expect("a line for the log");
        assert!(why.starts_with("port_fallback:") && why.contains("taken"), "{why}");
        assert_ne!(b.visible_port(), PORT_MAIN);
    }

    #[tokio::test]
    async fn the_legacy_port_taken_is_an_error() {
        let taken = TcpListener::bind(loopback()).await.unwrap();
        assert!(bind_pair(taken.local_addr().unwrap(), loopback()).await.is_err());
    }

    #[tokio::test]
    async fn an_explicit_address_is_the_only_one_bound() {
        let b = bind(Some("127.0.0.1:0")).await.unwrap();
        assert_eq!(b.listeners.len(), 1);
        assert!(b.fallback.is_none());
        assert!(bind(Some("127.0.0.1:notaport")).await.is_err());
    }
}
