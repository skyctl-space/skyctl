//! Remote access through Tailscale, and only Tailscale (ADR 0069, the setup track's slice 3).
//!
//! * The **remote listener** is a second listener on loopback (`127.0.0.1:8081`, `SKYCTL_REMOTE_BIND`) that `tailscale serve` forwards the tailnet's
//!   HTTPS to. It is the same application behind the same middleware, with three differences ([`Listener::Remote`]): its connections count as HTTPS
//!   (`Secure` cookies; Tailscale ended the TLS), it never treats the box as open (while no password exists it answers 503
//!   `error.remote.needs_password` to everything but `GET /api/hello`), and `Tailscale-User-Login` is believed there: Tailscale sets it, after
//!   stripping whatever the client sent, and nothing but Tailscale can connect to a loopback port from outside the box.
//! * On the **LAN listener** that header means nothing at all. A tailnet peer who reaches the box's own tailnet address on 8080 or 80 is recognised
//!   only when the destination is one of the box's own tailnet addresses AND `tailscale whois` names the peer ([`Remote::lan_login`]); an address in
//!   100.64.0.0/10 proves nothing by itself (carrier-grade NAT uses the same range).
//! * A login becomes a caller only through the table in `auth.json` (`tailscale_identities`, `PUT /api/remote/identities`); an unmapped login, and a
//!   device that carries tags (it has no user), get nothing. A password reset empties the table.
//!
//! Nothing here changes Tailscale: install, sign-in and `serve` are the install helper's (S3.3). This module only reads (`tailscale status`,
//! `serve status`, `whois`).

pub mod helper;
pub mod tailscale;

use crate::access_http::{bad_body, deny, no_store, Conn, Principal};
use crate::api::AppState;
use axum::extract::rejection::JsonRejection;
use axum::extract::{Extension, Request, State};
use axum::http::{HeaderMap, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::json;
use skyctl_access::roles::Role;
use std::collections::{BTreeMap, HashMap};
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tailscale::{in_tailnet_range, parse_serve, parse_status, parse_whois, unmap, RunError, State as TsState, Tailnet, Tailscale};

/// Where the remote listener is, unless `SKYCTL_REMOTE_BIND` says otherwise.
pub const DEFAULT_BIND: &str = "127.0.0.1:8081";
/// The most logins the table holds.
pub const MAX_IDENTITIES: usize = 50;
/// How often the box looks at Tailscale in the background (names and addresses for the Host list and the LAN rule).
pub const WATCH_EVERY: Duration = Duration::from_secs(30);
const STATUS_FRESH: Duration = Duration::from_secs(30);
const WHO_KNOWN_FOR: Duration = Duration::from_secs(60);
const WHO_UNKNOWN_FOR: Duration = Duration::from_secs(15);
const WHO_CAP: usize = 256;

/// Which listener a request came in on (a request extension, put there by the listener).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Listener {
    /// The ports people use (80 and 8080, or `SKYCTL_BIND`).
    Lan,
    /// The loopback listener `tailscale serve` targets.
    Remote,
}

/// The address a connection arrived at on this box (a request extension, put there by `listen::serve`).
#[derive(Clone, Copy, Debug)]
pub struct LocalAddr(pub SocketAddr);

/// Layer of the remote listener: marks its requests ([`Listener::Remote`], and HTTPS because Tailscale ended the TLS).
pub async fn mark_remote(mut req: Request, next: Next) -> Response {
    req.extensions_mut().insert(Listener::Remote);
    req.extensions_mut().insert(crate::access_http::Https);
    next.run(req).await
}

/// The address to bind the remote listener to: `None` when it is turned off (`off`). Only a loopback address is accepted: this listener trusts
/// what Tailscale puts in a header, and a listener that anyone on the network can reach must never do that.
pub fn parse_bind(spec: &str) -> Result<Option<SocketAddr>, String> {
    let s = spec.trim();
    if s.eq_ignore_ascii_case("off") || s.eq_ignore_ascii_case("none") {
        return Ok(None);
    }
    let s = if s.is_empty() { DEFAULT_BIND } else { s };
    let a: SocketAddr = s.parse().map_err(|_| format!("SKYCTL_REMOTE_BIND must be a loopback address and a port such as {DEFAULT_BIND} (or `off`), not {s:?}"))?;
    if !a.ip().is_loopback() {
        return Err(format!("SKYCTL_REMOTE_BIND must be a loopback address (127.0.0.1 or ::1): {a} could be reached from the network"));
    }
    Ok(Some(a))
}

/// The tailnet address of the caller on the remote listener: the last `X-Forwarded-For` entry (Tailscale appends the peer it saw) when it is an
/// address of the tailnet's range, else the connection's own. The rate limits and the audit log use it, so the tailnet's devices are not all
/// "127.0.0.1".
pub fn forwarded_peer(h: &HeaderMap, peer: Option<IpAddr>) -> Option<IpAddr> {
    let last = h.get_all("x-forwarded-for").iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(',')).map(str::trim).filter(|s| !s.is_empty()).next_back();
    match last.and_then(|s| s.parse::<IpAddr>().ok()).map(unmap) {
        Some(ip) if in_tailnet_range(ip) => Some(ip),
        _ => peer,
    }
}

/// The login Tailscale says made a request that came through `tailscale serve` (the header `Tailscale-User-Login`). Exactly one value, and a login a
/// person could have; anything else is no login.
pub fn header_login(h: &HeaderMap) -> Option<String> {
    let mut all = h.get_all("tailscale-user-login").iter();
    let first = all.next()?;
    if all.next().is_some() {
        return None;
    }
    tailscale::plausible_login(first.to_str().ok()?)
}

#[derive(Clone)]
struct Snapshot {
    tailnet: Tailnet,
    /// `None`: not read yet, or `tailscale serve status` could not be read.
    serving: Option<bool>,
    funnel: Option<bool>,
    error: Option<String>,
    at: Option<Instant>,
}

impl Snapshot {
    fn empty() -> Snapshot {
        Snapshot { tailnet: Tailnet::not_installed(), serving: None, funnel: None, error: None, at: None }
    }
}

pub struct Remote {
    ts: Tailscale,
    snap: Mutex<Snapshot>,
    who: Mutex<HashMap<IpAddr, (Instant, Option<String>)>>,
    /// Where the remote listener is bound (or `None`).
    bind: Mutex<Option<SocketAddr>>,
}

impl Remote {
    pub fn new(ts: Tailscale) -> Arc<Remote> {
        Arc::new(Remote { ts, snap: Mutex::new(Snapshot::empty()), who: Mutex::new(HashMap::new()), bind: Mutex::new(None) })
    }

    pub fn from_env() -> Arc<Remote> {
        Remote::new(Tailscale::from_env())
    }

    pub fn set_bind(&self, a: Option<SocketAddr>) {
        if let Ok(mut b) = self.bind.lock() {
            *b = a;
        }
    }

    fn bind(&self) -> Option<SocketAddr> {
        self.bind.lock().ok().and_then(|b| *b)
    }

    fn snapshot(&self) -> Snapshot {
        self.snap.lock().map(|s| s.clone()).unwrap_or_else(|_| Snapshot::empty())
    }

    /// The names the box answers to on the tailnet, as last seen (for the `Host` allow list).
    pub fn host_names(&self) -> Vec<String> {
        self.snapshot().tailnet.host_names()
    }

    /// The box's own tailnet addresses, as last seen.
    pub fn own_ips(&self) -> Vec<IpAddr> {
        self.snapshot().tailnet.ips.iter().filter_map(|s| s.parse().ok()).collect()
    }

    /// Looks at Tailscale now (blocking, a few hundred milliseconds): `status`, and `serve status` for a box that is signed in.
    pub fn refresh_blocking(&self) {
        let port = self.bind().map_or(8081, |a| a.port());
        let mut snap = Snapshot { at: Some(Instant::now()), ..Snapshot::empty() };
        match self.ts.status_json() {
            Err(RunError::NotInstalled) => {}
            Err(e) => {
                snap.tailnet = Tailnet::empty(TsState::Unknown);
                snap.error = Some(e.to_string());
            }
            Ok(text) => match parse_status(&text) {
                Ok(t) => snap.tailnet = t,
                Err(e) => {
                    snap.tailnet = Tailnet::empty(TsState::Unknown);
                    snap.error = Some(e);
                }
            },
        }
        if !matches!(snap.tailnet.state, TsState::NotInstalled | TsState::Unknown) {
            match self.ts.serve_status_json().map_err(|e| e.to_string()).and_then(|t| parse_serve(&t, port)) {
                Ok((serving, funnel)) => {
                    snap.serving = Some(serving);
                    snap.funnel = Some(funnel);
                }
                Err(e) => snap.error = Some(e),
            }
        }
        if let Ok(mut s) = self.snap.lock() {
            *s = snap;
        }
    }

    pub async fn refresh(self: &Arc<Self>) {
        let me = self.clone();
        let _ = tokio::task::spawn_blocking(move || me.refresh_blocking()).await;
    }

    async fn ensure_fresh(self: &Arc<Self>) {
        let stale = self.snapshot().at.is_none_or(|t| t.elapsed() > STATUS_FRESH);
        if stale {
            self.refresh().await;
        }
    }

    /// Keeps the names and addresses fresh while the box runs.
    pub fn watch(self: &Arc<Self>) {
        let me = self.clone();
        tokio::spawn(async move {
            loop {
                me.refresh().await;
                tokio::time::sleep(WATCH_EVERY).await;
            }
        });
    }

    /// What `tailscale whois` says of a tailnet address: the person's login, or `None` (a tagged device, an address it does not know, no
    /// Tailscale). Remembered for a minute (15 s when there was no answer).
    pub async fn whois(self: &Arc<Self>, ip: IpAddr) -> Option<String> {
        if let Some((at, login)) = self.who.lock().ok().and_then(|m| m.get(&ip).cloned()) {
            if at.elapsed() < if login.is_some() { WHO_KNOWN_FOR } else { WHO_UNKNOWN_FOR } {
                return login;
            }
        }
        let me = self.clone();
        let login = tokio::task::spawn_blocking(move || {
            let text = me.ts.whois_json(ip).ok()?;
            parse_whois(&text, ip).ok()?.login
        })
        .await
        .ok()
        .flatten();
        if let Ok(mut m) = self.who.lock() {
            if m.len() >= WHO_CAP {
                m.retain(|_, (at, _)| at.elapsed() < WHO_KNOWN_FOR);
                if m.len() >= WHO_CAP {
                    m.clear();
                }
            }
            m.insert(ip, (Instant::now(), login.clone()));
        }
        login
    }

    /// The login of a tailnet peer that reached the box's own tailnet address on the LAN listener: `peer` is in the tailnet's range, `local` (the
    /// address the connection arrived at) is one of the box's OWN tailnet addresses, and `whois` names the peer. Otherwise `None`.
    pub async fn lan_login(self: &Arc<Self>, peer: IpAddr, local: IpAddr) -> Option<String> {
        let (peer, local) = (unmap(peer), unmap(local));
        // cheap tests first: a LAN client, or a carrier-NAT one that reached a LAN address, never costs a process
        if !in_tailnet_range(peer) || !in_tailnet_range(local) || !self.ts.installed() {
            return None;
        }
        self.ensure_fresh().await;
        if !self.own_ips().contains(&local) {
            return None;
        }
        self.whois(peer).await
    }

    /// What `GET /api/remote` shows of Tailscale.
    pub async fn view(self: &Arc<Self>) -> TailscaleView {
        self.refresh().await;
        let s = self.snapshot();
        TailscaleView { tailnet: s.tailnet, serving: s.serving, funnel: s.funnel, error: s.error }
    }

    #[cfg(test)]
    pub fn forget_who(&self) {
        if let Ok(mut m) = self.who.lock() {
            m.clear();
        }
    }
}

/// `tailscale` as `GET /api/remote` reports it. `serving` and `funnel` are `null` when `tailscale serve status` could not be read (never a
/// false "off").
#[derive(Serialize, Clone, Debug)]
pub struct TailscaleView {
    #[serde(flatten)]
    pub tailnet: Tailnet,
    /// `tailscale serve` forwards to the remote listener.
    pub serving: Option<bool>,
    /// A funnel (the public internet) is on for this box: SkyCtl never turns it on, and the page warns when it finds one.
    pub funnel: Option<bool>,
    pub error: Option<String>,
}

// ---------------------------------------------------------------------------------------------------------------------------------- routes

/// `GET /api/remote`: `{tailscale, identities, listener, password_set, host_rename}`.
pub async fn get(State(st): State<AppState>) -> Response {
    let acc = &st.access;
    let view = acc.remote.view().await;
    let identities: BTreeMap<String, &'static str> = acc.store.tailscale_identities().into_iter().map(|(k, v)| (k, v.as_str())).collect();
    let bind = acc.remote.bind();
    no_store(Json(json!({
        "tailscale": view,
        "identities": identities,
        "listener": { "bind": bind.map(|a| a.to_string()), "bound": bind.is_some() },
        "password_set": !acc.store.is_open(),
        // may Settings, Box rename this computer's host name (a stock name or a conflict only)? The "HTTPS is off" advice depends on it (#734)
        "host_rename": crate::hostname::offered_now(),
    }))
    .into_response())
}

#[derive(Deserialize)]
pub struct IdentitiesBody {
    identities: BTreeMap<String, String>,
}

/// `PUT /api/remote/identities {identities: {login: role}}`: replaces the whole table.
pub async fn put_identities(State(st): State<AppState>, Extension(conn): Extension<Conn>, Extension(who): Extension<Principal>, body: Result<Json<IdentitiesBody>, JsonRejection>) -> Response {
    let Json(b) = match body {
        Ok(j) => j,
        Err(e) => return bad_body(e),
    };
    let acc = st.access;
    if acc.store.is_open() {
        return deny(StatusCode::CONFLICT, "error.access.password_first", &[]);
    }
    if b.identities.len() > MAX_IDENTITIES {
        return deny(StatusCode::BAD_REQUEST, "error.remote.too_many_identities", &[("max", MAX_IDENTITIES.to_string())]);
    }
    let mut table = BTreeMap::new();
    for (login, role) in &b.identities {
        let Some(l) = tailscale::plausible_login(login).filter(|l| l.contains('@')) else {
            return deny(StatusCode::BAD_REQUEST, "error.remote.login_invalid", &[("login", login.chars().take(80).collect())]);
        };
        let Some(r) = Role::parse(role) else {
            return deny(StatusCode::BAD_REQUEST, "error.remote.role_invalid", &[("role", role.chars().take(40).collect())]);
        };
        table.insert(l, r);
    }
    match acc.store.set_tailscale_identities(table.clone()) {
        Ok(()) => {
            // no login in the record: the audit log says WHO did it and how many logins there are, never which
            acc.record("security.tailnet_identities_changed", who.actor().as_ref(), Some(&conn.address), json!({ "count": table.len() }));
            let out: BTreeMap<String, &'static str> = table.into_iter().map(|(k, v)| (k, v.as_str())).collect();
            no_store(Json(json!({ "identities": out })).into_response())
        }
        Err(e) => deny(StatusCode::INTERNAL_SERVER_ERROR, "error.access.save_failed", &[("e", e.to_string())]),
    }
}

#[cfg(all(test, unix))] // the fake `tailscale` is a shell script
mod tests;
