//! Who may call what: the HTTP side of `skyctl-access` (ADRs 0064 to 0067).
//!
//! **The middleware** ([`layer`]) sits OUTSIDE the idempotency layer, so the role is checked before any stored answer is replayed (and the
//! stored answers are keyed by principal). For every request it
//!
//! 1. refuses a `Host` that is not one of the box's names (DNS rebinding);
//! 2. answers a CORS preflight only for an origin an admin listed;
//! 3. finds the route in `api-routes.json` (tag, public) and who is calling: the box is OPEN (everyone is an admin) until a password exists;
//!    after that a bearer token, the session cookie, a one-use WebSocket ticket or (one more release) HTTP Basic;
//! 4. refuses a state-changing request, or any request with a cookie or Basic, whose `Origin` is not one of the box's own (CSRF), `Origin: null` included;
//! 5. checks the role: the tag gives the lowest role (`skyctl_access::roles::min_role`); `public` routes, the page and its assets need none;
//! 6. after the answer, writes the audit record of a `moves`, `destructive`, `settings` or `security` request made by a session or token.
//!
//! **No loopback exemption.** A request from 127.0.0.1 is judged like any other: with a password the box's own tools sign in (`skyctl-diag` and
//! `skyctl-check` send Basic with the password of `/etc/default/skyctl`), because a reverse proxy or a tunnel on the same machine (Caddy,
//! `tailscale serve`, cloudflared) makes ALL remote traffic come from loopback, and an exemption for it would be one for the whole network.
//! An open box (no password) is open to everyone, loopback included.
//!
//! The handlers below are the routes under `/api/auth/*`, `/api/security` and `/api/audit`.

use crate::api::{error_body, AppState};
use crate::openapi::RouteInfo;
use crate::remote::{Listener, LocalAddr};
use axum::extract::rejection::JsonRejection;
use axum::extract::{ConnectInfo, Extension, Path, Query, Request, State};
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use skyctl_access::audit::{Actor, Audit};
use skyctl_access::pairing::{Pairing, Tickets};
use skyctl_access::ratelimit::Limiter;
use skyctl_access::roles::{min_role, Role};
use skyctl_access::store::{check_policy, IdKind, Identity, Policy, SessionKind, State as AuthState, Store};
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const COOKIE: &str = "skyctl_session";
/// Argon2 checks that run at once (each takes 19 MiB and a core for 50 to 250 ms).
pub const ARGON_AT_ONCE: usize = 2;
/// Checks waiting for their turn; one more is refused ("busy"), so guesses cannot queue without end.
pub const ARGON_QUEUE: usize = 16;
pub const JSON_BODY_LIMIT: u64 = 1024 * 1024;
/// What a caller with no credential may send (sign-in, a pairing code, the first password): a few KiB.
pub const ANON_BODY_LIMIT: u64 = 4096;
const BASIC_OK_FOR: Duration = Duration::from_secs(600);
const BASIC_WRONG_FOR: Duration = Duration::from_secs(60);
pub const MAX_LABEL_CHARS: usize = 40;
/// The file in the state folder (0600, the service's account) that holds the read-only token for the box's own tools (review 3 of #507, F1).
pub const LOCAL_TOKEN_FILE: &str = "local-read-token";
/// Written in the state folder when `SKYCTL_PASSWORD` has been imported: from then on the variable is never imported again.
pub const ENV_IMPORTED_MARKER: &str = "env-password-imported";
/// A token that a pairing gives (`token: true`) ends after this many days, like a paired session that is not used (review of #507, M2).
pub const PAIRED_TOKEN_DAYS: u32 = 30;

// ---------------------------------------------------------------------------------------------------------------------------------- types

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PKind {
    /// No credential (a public route, the page).
    Anonymous,
    /// The box has no password: everyone is an admin.
    Open,
    Session,
    Token,
    Basic,
    /// A tailnet login that the table of `tailscale_identities` maps to a role (ADR 0069).
    Tailnet,
    /// The read-only token the box writes at each start for its own tools (`<state>/local-read-token`): `read` and `debug` routes, GET only.
    LocalRead,
}

/// Who is calling, as the middleware decided. Put in the request's extensions.
#[derive(Clone, Debug)]
pub struct Principal {
    pub kind: PKind,
    pub role: Option<Role>,
    pub id: Option<String>,
    pub label: String,
    /// The credential is one a browser sends by itself (a cookie, Basic): the `Origin` rules apply.
    pub ambient: bool,
}

impl Principal {
    pub fn anonymous() -> Principal {
        Principal { kind: PKind::Anonymous, role: None, id: None, label: String::new(), ambient: false }
    }
    pub fn open() -> Principal {
        Principal { kind: PKind::Open, role: Some(Role::Admin), id: None, label: "open computer".into(), ambient: false }
    }
    fn from_identity(i: &Identity, ambient: bool) -> Principal {
        let kind = match i.kind {
            IdKind::Session => PKind::Session,
            IdKind::Token => PKind::Token,
        };
        Principal { kind, role: Some(i.role), id: Some(i.id.clone()), label: i.label.clone(), ambient }
    }
    pub fn is_admin(&self) -> bool {
        self.role == Some(Role::Admin)
    }
    /// What the idempotency cache and the audit know this caller by (never a secret).
    pub fn key(&self) -> String {
        format!("{:?}:{}", self.kind, self.id.as_deref().unwrap_or(""))
    }
    pub fn kind_str(&self) -> &'static str {
        match self.kind {
            PKind::Anonymous => "anonymous",
            PKind::Open => "open",
            PKind::Session => "session",
            PKind::Token => "token",
            PKind::Basic => "basic",
            PKind::Tailnet => "tailnet",
            PKind::LocalRead => "local-read",
        }
    }
    pub(crate) fn actor(&self) -> Option<Actor> {
        let role = self.role?;
        Some(Actor { kind: self.kind_str().to_string(), id: self.id.clone(), label: self.label.clone(), role: role.as_str().to_string() })
    }
}

/// How the request arrived (put in the extensions): the peer's address (for the rate limits and the audit), whether the connection is HTTPS (a
/// listener that terminates TLS, or the tailnet's, inserts [`Https`]; the plain listener never does) and the `Host` the caller used.
#[derive(Clone, Debug)]
pub struct Conn {
    pub address: String,
    pub secure: bool,
    /// The connection came in on the Secure address's own TLS listener (`securename::tls`): its session cookie is `__Host-` prefixed (ADR 0085, mitigation a).
    pub host_cookie: bool,
    pub host: String,
}

/// Inserted into a request's extensions by a listener whose connections are HTTPS.
#[derive(Clone, Copy, Debug)]
pub struct Https;

/// Inserted by the Secure address's TLS listener only (together with [`Https`]): the box ended the TLS itself, on the project's name. The session cookie there
/// is `__Host-skyctl_session` (`Secure`, `Path=/`, no `Domain`), so a page on a sibling name can neither plant nor replace it.
#[derive(Clone, Copy, Debug)]
pub struct Tls;

#[derive(Clone, serde::Serialize, PartialEq, Debug, schemars::JsonSchema)]
pub struct AccessStatus {
    /// `open`: no password, everyone is an admin; `password`: sign-in is needed.
    pub mode: String,
    /// Nobody is signed in yet and the page shows its reminder (the chip `No password · Set one`, the gear's dot): true while the computer is open.
    pub reminder: bool,
    /// `mode == "open"`, for a page that wants a plain boolean.
    pub open: bool,
    /// `auth.json` cannot be read: nobody can sign in until the password is reset at the computer (`skyctl-server --reset-password`).
    pub locked: bool,
    /// Sign-in is being throttled: many wrong guesses from many addresses spent the computer's budget, so it lets one try through every 5 seconds (a device that
    /// already signed in during this run and the reset code are not held; loopback is). A signed-in device shows a notice ("sign-in is being throttled");
    /// a person who is locked out is told why in the 429 of `login` and `pair` (`error.access.throttled`).
    pub throttled: bool,
    /// `SKYCTL_PASSWORD` is still set in the computer's settings although the password was imported: delete the line from `/etc/default/skyctl`.
    pub env_password_left: bool,
    /// How many OTHER status sockets (`/api/ws`) are open now: other screens or tools watching this computer. Only on the status a socket is sent; absent
    /// from `GET /api/status`. Two tabs of one browser count as two.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub watching: Option<u32>,
}

#[derive(Clone, serde::Serialize, PartialEq, Debug, schemars::JsonSchema)]
pub struct PairingStatus {
    /// The newest pairing grant (`p_...`; the id is not a secret, the QR secret and the code never appear).
    pub id: String,
    /// `waiting`, `used` (a device paired: "Phone connected"), `expired` or `burned`.
    pub state: String,
}

struct CompiledRoute {
    info: RouteInfo,
    segments: Vec<String>,
    literals: usize,
}

/// What the route table says about a request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resolved {
    pub tag: Option<String>,
    pub public: bool,
    /// The route asks for more than its tag does (`"min_role": "admin"` in `api-routes.json`).
    pub min_role: Option<Role>,
    /// Which right of another box's key reaches it (`remote` in `api-routes.json`).
    pub remote: Option<String>,
    /// A page or an asset of the web app (served to anyone; carries no data).
    pub page: bool,
}

pub struct Access {
    pub store: Store,
    pub limiter: Limiter,
    pub pairing: Pairing,
    pub tickets: Tickets<Principal>,
    pub audit: Audit,
    pub journal: Arc<crate::journal::Journal>,
    /// What the box knows of Tailscale (ADR 0069).
    pub remote: Arc<crate::remote::Remote>,
    gate: Arc<tokio::sync::Semaphore>,
    waiting: Arc<AtomicUsize>,
    routes: Vec<CompiledRoute>,
    extra_hosts: Vec<String>,
    /// The name of the Secure address while its TLS listener holds a valid certificate (`securename::tls`): a `Host` the box answers to.
    secure_host: std::sync::RwLock<Option<String>>,
    /// When each key of another box's page last started or resumed a night.
    starts: std::sync::Mutex<std::collections::HashMap<String, Instant>>,
    /// The write allowance of each key of another box's page (a bucket: [`REMOTE_WRITE_BURST`], refilled one a second).
    writes: std::sync::Mutex<std::collections::HashMap<String, (f64, Instant)>>,
    /// The last Start or Resume from another box's page (memory only: the journal and the audit log keep it).
    remote_run: std::sync::Mutex<Option<RemoteRun>>,
    basic_seen: Mutex<HashMap<String, (bool, Instant)>>,
    env_password_set: AtomicBool,
    /// Raised by every password set, change, removal and reset: a socket opened with HTTP Basic is alive only while it is the value it was checked at.
    password_gen: AtomicU64,
    /// SHA-256 of the current local read-only token (see [`LOCAL_TOKEN_FILE`]); memory only, new at every start and at every password change.
    local_read: Mutex<String>,
    /// `SKYCTL_TEST_NO_REMINDER=1` (the browser tests' default server only): an open box says `reminder: false`, so the chip and the gear's dot stay away.
    no_reminder: bool,
}

fn compile(r: RouteInfo) -> CompiledRoute {
    let segments: Vec<String> = r.path.split('/').map(str::to_string).collect();
    let literals = segments.iter().filter(|s| !s.starts_with(':') && !s.starts_with('*')).count();
    CompiledRoute { info: r, segments, literals }
}

fn segments_match(pattern: &[String], path: &[&str]) -> bool {
    for (i, p) in pattern.iter().enumerate() {
        if p.starts_with('*') {
            return path.len() > i && !path[i..].iter().all(|s| s.is_empty());
        }
        let Some(seg) = path.get(i) else { return false };
        if p.starts_with(':') {
            if seg.is_empty() {
                return false;
            }
        } else if p != seg {
            return false;
        }
    }
    pattern.len() == path.len()
}

pub fn is_api_path(path: &str) -> bool {
    path == "/api" || path.starts_with("/api/") || path.starts_with("/files/") || path == "/stream.mjpg" || path == "/snapshot.jpg" || path == "/guide.jpg"
}

impl Access {
    pub fn new(state_dir: &std::path::Path, journal: Arc<crate::journal::Journal>) -> Arc<Access> {
        Access::with_remote(state_dir, journal, crate::remote::Remote::from_env())
    }

    pub fn with_remote(state_dir: &std::path::Path, journal: Arc<crate::journal::Journal>, remote: Arc<crate::remote::Remote>) -> Arc<Access> {
        Access::with_hosts(state_dir, journal, remote, &std::env::var("SKYCTL_ALLOWED_HOSTS").unwrap_or_default())
    }

    /// `extra` is the owner's list of host names (`SKYCTL_ALLOWED_HOSTS`, comma separated). A test passes it here: the process's environment is shared by tests that run at once.
    pub fn with_hosts(state_dir: &std::path::Path, journal: Arc<crate::journal::Journal>, remote: Arc<crate::remote::Remote>, extra: &str) -> Arc<Access> {
        let acc = Arc::new(Access {
            store: Store::open(state_dir),
            limiter: Limiter::default(),
            pairing: Pairing::default(),
            tickets: Tickets::default(),
            audit: Audit::open(&crate::access_cli::audit_dir(state_dir)),
            journal,
            remote,
            gate: Arc::new(tokio::sync::Semaphore::new(ARGON_AT_ONCE)),
            waiting: Arc::new(AtomicUsize::new(0)),
            routes: crate::openapi::route_table().into_iter().map(compile).collect(),
            extra_hosts: extra.split(',').map(|h| h.trim().trim_end_matches('.').to_ascii_lowercase()).filter(|h| !h.is_empty()).collect(),
            secure_host: std::sync::RwLock::new(None),
            starts: Default::default(),
            writes: Default::default(),
            remote_run: Default::default(),
            basic_seen: Mutex::new(HashMap::new()),
            env_password_set: AtomicBool::new(false),
            password_gen: AtomicU64::new(0),
            local_read: Mutex::new(String::new()),
            // only on a test server (SKYCTL_TEST_ROUTES=1): a production box never hides its "no password" reminder (review 2 of #507, N8)
            no_reminder: reminder_hidden(std::env::var("SKYCTL_TEST_NO_REMINDER").ok().as_deref(), crate::api::Options::from_env().test_routes),
        });
        // a new read-only token for the box's own tools at every start
        acc.rotate_local_token();
        acc
    }

    /// A box with its own folder and its own journal, with no password (the tests).
    #[cfg(test)]
    pub fn temp() -> Arc<Access> {
        let d = std::env::temp_dir().join(format!("skyctl-access-http-{}-{}", std::process::id(), skyctl_access::new_id("")));
        std::fs::create_dir_all(&d).unwrap();
        Access::new(&d, Arc::new(crate::journal::Journal::default()))
    }

    /// What the table says about a request: the route's tag and whether it is public, or a page, or nothing known.
    pub fn resolve(&self, method: &Method, path: &str) -> Resolved {
        let m = if method == Method::HEAD { "GET" } else { method.as_str() };
        let parts: Vec<&str> = path.split('/').collect();
        let best = self.routes.iter().filter(|r| r.info.method == m && segments_match(&r.segments, &parts)).max_by_key(|r| r.literals);
        match best {
            Some(r) => Resolved { tag: Some(r.info.tag.clone()), public: r.info.public, min_role: r.info.min_role.as_deref().and_then(Role::parse), remote: r.info.remote.clone(), page: false },
            None => Resolved { tag: None, public: false, min_role: None, remote: None, page: (m == "GET") && !is_api_path(path) },
        }
    }

    /// Is the credential behind this principal still good? A socket or a live view that was opened with it is closed when it is not: the session was
    /// signed out, the token revoked, the password changed (everything ended) or, for an open box, a password was set since.
    pub fn principal_alive(&self, p: &Principal) -> bool {
        let now = skyctl_access::unix_now();
        match (p.kind, p.id.as_deref()) {
            (PKind::Session, Some(id)) => self.store.session_alive(id, now),
            (PKind::Token, Some(id)) => self.store.token_alive(id, now),
            (PKind::Open, _) => self.store.is_open(),
            (PKind::Basic, Some(id)) => !self.store.is_open() && id == format!("basic@{}", self.password_gen.load(Ordering::SeqCst)),
            (PKind::Basic, None) => !self.store.is_open(),
            // a login that was taken out of the table, or whose role changed, or a password that was removed: gone
            (PKind::Tailnet, Some(id)) => !self.store.is_open() && id.strip_prefix("tn:").and_then(|l| self.store.tailscale_role(l)) == p.role,
            (PKind::LocalRead, Some(id)) => id == self.local_read_id(),
            _ => true,
        }
    }

    pub fn auth_word(&self) -> &'static str {
        if self.store.is_open() { "open" } else { "password" }
    }

    pub fn state(&self) -> AuthState {
        self.store.state()
    }

    /// `status.access`.
    pub fn status(&self) -> AccessStatus {
        let st = self.store.state();
        let open = st == AuthState::Open;
        AccessStatus {
            mode: if open { "open" } else { "password" }.to_string(),
            reminder: open && !self.no_reminder,
            open,
            locked: matches!(st, AuthState::Locked(_)),
            throttled: self.limiter.throttled(Instant::now()),
            env_password_left: !open && self.env_password_set.load(Ordering::Relaxed),
            watching: None,
        }
    }

    pub fn pairing_status(&self) -> Option<PairingStatus> {
        self.pairing.latest(Instant::now()).map(|(id, s)| PairingStatus { id, state: s.as_str().to_string() })
    }

    /// Imports `SKYCTL_PASSWORD` once (ADR 0064): hashed into `auth.json` when the box has no password; afterwards the variable is ignored. "Once"
    /// is kept by a marker file in the state folder, written at the first import (or at the first start that finds a password already there): a
    /// reset or a removed password leaves the box open, and the old line of the settings file must not bring the old password back (review of
    /// #507, M6). The password policy is NOT applied here: a weak password that already protected the box is better than an open box.
    pub fn import_env_password(&self, pw: &str) {
        if pw.is_empty() {
            return;
        }
        self.env_password_set.store(true, Ordering::Relaxed);
        let marker = self.store.dir().join(ENV_IMPORTED_MARKER);
        if self.store.state() != AuthState::Open {
            if !marker.exists() {
                let _ = skyctl_access::store::write_private(&marker, b"SKYCTL_PASSWORD has been dealt with: it is never imported again\n");
            }
            return;
        }
        if marker.exists() {
            log::info!("SKYCTL_PASSWORD is set but was imported before (and the computer was reset or its password removed since): it is ignored");
            return;
        }
        if check_policy(pw).is_err() {
            log::warn!("the password in SKYCTL_PASSWORD is shorter or more common than a password set in Settings may be: change it in Settings, Security");
        }
        match skyctl_access::store::hash_password(pw).and_then(|phc| self.store.set_password_if_none(phc).map_err(|e| e.to_string())) {
            Ok(true) => {
                let _ = skyctl_access::store::write_private(&marker, b"SKYCTL_PASSWORD has been imported: it is never imported again\n");
                self.record("security.password_imported", None, None, json!({ "from": "SKYCTL_PASSWORD" }));
                log::warn!("SKYCTL_PASSWORD was imported into the computer's password file; delete the line from the settings file (the variable is ignored from now on)");
            }
            Ok(false) => {}
            Err(e) => log::error!("SKYCTL_PASSWORD could not be imported: {e}"),
        }
    }

    /// Writes an audit record (finished before the caller answers) and, for `security.*`, a one-line mirror in the journal (no address, no
    /// label: what the status bar and the fleet view may see).
    pub fn record(&self, event: &str, actor: Option<&Actor>, address: Option<&str>, detail: Value) {
        if self.audit.append(event, actor, address, detail) == 0 {
            log::error!("the audit log could not be written ({event})");
        }
        if event.starts_with("security.") {
            self.journal.append(json!({ "t": chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true), "event": event, "detail": {} }));
        }
    }

    // ------------------------------------------------------------------ hosts and origins

    fn host_names(&self) -> Vec<String> {
        let live = std::fs::read_to_string("/proc/sys/kernel/hostname").ok().map(|t| t.trim().to_ascii_lowercase()).filter(|t| !t.is_empty());
        let mut v: Vec<String> = live.into_iter().collect();
        if let Some(h) = crate::boxinfo::hostname() {
            v.push(h.to_ascii_lowercase());
        }
        v
    }

    /// Is this host (no port) one of the box's names, an IP literal, `localhost`, the hotspot, or one an admin added with `SKYCTL_ALLOWED_HOSTS`?
    /// The Secure address's name, once its TLS listener serves it (`None`: it does not any more). Exactly that name, never a pattern.
    pub fn set_secure_host(&self, name: Option<&str>) {
        if let Ok(mut g) = self.secure_host.write() {
            *g = name.map(|n| n.trim().trim_end_matches('.').to_ascii_lowercase()).filter(|n| !n.is_empty());
        }
    }

    /// `tls`: the request came in on the Secure address's TLS listener. The secure name is a Host only there: on a plain listener it would put the
    /// plain session cookie on a name whose sibling boxes can plant cookies of the same name (review 2026-12-22, F9).
    pub fn host_allowed(&self, host: &str, tls: bool) -> bool {
        let h = host.trim().trim_end_matches('.').to_ascii_lowercase();
        if h.is_empty() {
            return false;
        }
        // the box's names on the tailnet (MagicDNS), as `tailscale status` last said
        if h.parse::<IpAddr>().is_ok() || h == "localhost" || self.extra_hosts.contains(&h) || (tls && self.secure_host.read().ok().and_then(|g| g.clone()).is_some_and(|n| n == h)) || self.remote.host_names().contains(&h) {
            return true;
        }
        let base = h.strip_suffix(".local").unwrap_or(&h);
        self.host_names().iter().any(|n| {
            // a host name that already ends in .local (some systems say so) is its own base
            let n = n.strip_suffix(".local").unwrap_or(n.as_str());
            base == n || base.strip_prefix(n).and_then(|r| r.strip_prefix('-')).is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
        })
    }

    /// May a page at this `Origin` call the box? Only the box's OWN origin, the one of this very request (`host` is the `Host` header it came with and
    /// `secure` whether the connection is HTTPS: the scheme and the `host[:port]` must both be the same), or an origin an admin listed. Not every
    /// name and address the box answers to: a page from another port of this computer, from another device by its address or from `localhost` is
    /// another site (review of #507, H1).
    ///
    /// A listed origin is for cross-origin API clients that use TOKENS (and tickets): it is NOT accepted for a caller that came with a cookie or
    /// cached Basic credentials (`ambient`), which only the box's own origin may use (review 2 of #507, N10).
    pub fn origin_allowed(&self, origin: &str, host: Option<&str>, secure: bool, ambient: bool) -> bool {
        let o = origin.trim().trim_end_matches('/').to_ascii_lowercase();
        if !ambient && self.store.allowed_origins().iter().any(|a| a.eq_ignore_ascii_case(&o)) {
            return true;
        }
        let scheme = if secure { "https" } else { "http" };
        let Some(rest) = o.strip_prefix(&format!("{scheme}://")) else { return false };
        if rest.is_empty() || rest.contains(['/', '@', ' ']) {
            return false;
        }
        host.is_some_and(|h| default_port_off(rest, scheme) == default_port_off(&h.trim().to_ascii_lowercase(), scheme))
    }

    /// The origin is exactly one an admin listed (cross-origin pages that may call the box with a token).
    fn origin_listed(&self, origin: &str) -> bool {
        let o = origin.trim().trim_end_matches('/');
        self.store.allowed_origins().iter().any(|a| a.eq_ignore_ascii_case(o))
    }

    // ------------------------------------------------------------------ the fleet (ADR 0093): pages of other boxes

    /// Is this caller a key that was made for another box's page?
    pub fn is_bound(&self, who: &Principal) -> bool {
        who.kind == PKind::Token && who.id.as_deref().is_some_and(|id| self.store.token_binding(id).is_some())
    }

    pub(crate) fn take_start_slot(&self, id: &str, now: Instant) -> Result<Option<Instant>, Duration> {
        let mut g = self.starts.lock().unwrap_or_else(|p| p.into_inner());
        let before = g.get(id).copied();
        if let Some(wait) = before.and_then(|t| REMOTE_START_EVERY.checked_sub(now.saturating_duration_since(t))).filter(|w| !w.is_zero()) {
            return Err(wait);
        }
        g.insert(id.to_string(), now);
        Ok(before)
    }

    /// One write by a key of another box's page: a bucket of [`REMOTE_WRITE_BURST`] that fills one a second. `Err` says how long until the next.
    pub(crate) fn take_write(&self, id: &str, now: Instant) -> Result<(), Duration> {
        let mut g = self.writes.lock().unwrap_or_else(|p| p.into_inner());
        let (have, at) = g.get(id).copied().unwrap_or((REMOTE_WRITE_BURST, now));
        let have = (have + now.saturating_duration_since(at).as_secs_f64() * REMOTE_WRITE_PER_S).min(REMOTE_WRITE_BURST);
        if have < 1.0 {
            g.insert(id.to_string(), (have, now));
            return Err(Duration::from_secs_f64((1.0 - have) / REMOTE_WRITE_PER_S));
        }
        // keys that ended are not kept: the table never holds more than the keys that wrote lately
        if g.len() > 256 {
            g.retain(|_, (n, t)| *n + now.saturating_duration_since(*t).as_secs_f64() * REMOTE_WRITE_PER_S < REMOTE_WRITE_BURST);
        }
        g.insert(id.to_string(), (have - 1.0, now));
        Ok(())
    }

    pub(crate) fn give_back_start_slot(&self, id: &str, before: Option<Instant>) {
        let mut g = self.starts.lock().unwrap_or_else(|p| p.into_inner());
        match before {
            Some(t) => g.insert(id.to_string(), t),
            None => g.remove(id),
        };
    }

    /// Writes down what another box's page did to this box's night: the audit log, the journal, and for a Start or Resume this box's own screen.
    fn note_remote_act(&self, act: Act, path: &str, origin: &str, who: &Principal, address: &str) {
        let detail = json!({ "action": act.as_str(), "origin": origin });
        self.record("remote.run", who.actor().as_ref(), Some(address), detail.clone());
        self.journal.append(json!({ "t": chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true), "event": "remote_run", "action": act.as_str(), "origin": origin }));
        if matches!(act, Act::Start | Act::Resume) {
            let run_id = path.strip_prefix("/api/run/").and_then(|p| p.split_once('/')).map(|p| p.0.to_string());
            *self.remote_run.lock().unwrap_or_else(|p| p.into_inner()) = Some(RemoteRun { origin: origin.to_string(), action: act.as_str(), at_unix: skyctl_access::unix_now(), run_id });
        }
    }

    /// Writes down a plan or edit that another box's page made on this box: the audit log and the journal.
    fn note_remote_write(&self, what: &str, origin: &str, who: &Principal, address: &str) {
        let detail = json!({ "action": what, "origin": origin });
        self.record("remote.write", who.actor().as_ref(), Some(address), detail.clone());
        self.journal.append(json!({ "t": chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true), "event": "remote_write", "action": what, "origin": origin }));
    }

    /// `status.remote_run`: while the run that another box's page started (or resumed) goes on.
    pub fn stamp_remote_run(&self, s: &mut crate::status::Status) {
        let last = self.remote_run.lock().unwrap_or_else(|p| p.into_inner()).clone();
        s.remote_run = last.filter(|r| {
            s.plan_run.as_ref().is_some_and(|p| {
                p.ended_unix.is_none() && match &r.run_id {
                    Some(id) => p.run_id.as_deref() == Some(id),
                    None => p.started_unix >= (r.at_unix - 5) as f64,
                }
            })
        });
    }

    /// A key that was made for this origin is alive (so the origin may ask, and be answered).
    fn origin_has_key(&self, origin: &str) -> bool {
        self.store.origin_has_token(origin.trim().trim_end_matches('/'), skyctl_access::unix_now())
    }

    /// May a page that holds a key for its origin be let ask for this? Only for what one of those keys reaches.
    fn origin_may_ask(&self, origin: &str, method: &str, path: &str) -> bool {
        let rights = self.store.origin_rights(origin.trim().trim_end_matches('/'), skyctl_access::unix_now());
        Method::from_bytes(method.as_bytes()).is_ok_and(|m| {
            let resolved = self.resolve(&m, path);
            rights.iter().any(|r| key_may(r, method, &resolved))
        })
    }

    /// The other box's page that is asking to pair, if this request is that: the route is `POST` (or the preflight of)
    /// `/api/auth/pair`, the `Origin` is not the box's own, and it is one an admin listed or one that looks like a box on the local network.
    fn pairing_page(&self, path: &str, origin: Option<&str>, host: Option<&str>, secure: bool) -> Option<String> {
        if path != "/api/auth/pair" {
            return None;
        }
        let o = origin?;
        if self.origin_allowed(o, host, secure, true) {
            return None; // the box's own page
        }
        let asked = o.trim().trim_end_matches('/');
        // an admin who listed an origin in Security has already said yes to it
        if self.origin_listed(asked) {
            return Some(asked.to_ascii_lowercase());
        }
        let o = crate::fleet::peer_origin(o).filter(|p| p.eq_ignore_ascii_case(asked))?;
        crate::fleet::may_pair_from(&o, &self.remote.host_names()).then_some(o)
    }

    // ------------------------------------------------------------------ argon2 off the async threads, two at a time

    /// Runs `f` (an argon2 hash or check) off the async threads, two at a time, with a queue of [`ARGON_QUEUE`]; `None` when the queue is full.
    /// The place in the queue and the permit are owned by the WORK: a request that is dropped (a client that closed the connection) frees its place
    /// if it was still waiting, and once the work runs the place and the permit are released when the work ends, not when someone is there to see it.
    async fn blocking<T: Send + 'static>(self: &Arc<Self>, f: impl FnOnce(&Access) -> T + Send + 'static) -> Option<T> {
        if self.waiting.fetch_add(1, Ordering::SeqCst) >= ARGON_QUEUE {
            self.waiting.fetch_sub(1, Ordering::SeqCst);
            return None;
        }
        let place = Place(self.waiting.clone());
        let permit = self.gate.clone().acquire_owned().await.ok()?;
        let me = self.clone();
        tokio::task::spawn_blocking(move || {
            let out = f(&*me);
            drop(permit);
            drop(place);
            out
        })
        .await
        .ok()
    }

    /// The number of argon2 checks waiting or running (tests).
    #[cfg(test)]
    pub fn argon_places_taken(&self) -> usize {
        self.waiting.load(Ordering::SeqCst)
    }

    #[cfg(test)]
    pub async fn blocking_for_test(self: &Arc<Self>, f: impl FnOnce() + Send + 'static) -> Option<()> {
        self.blocking(move |_| f()).await
    }

    pub async fn verify(self: &Arc<Self>, pw: &str) -> Option<bool> {
        let pw = pw.to_string();
        self.blocking(move |a| a.store.verify_password(&pw)).await
    }

    pub async fn hash(self: &Arc<Self>, pw: &str) -> Option<Result<String, String>> {
        let pw = pw.to_string();
        self.blocking(move |_| skyctl_access::store::hash_password(&pw)).await
    }

    /// A password was set, changed, removed or reset: what Basic had proved is forgotten (the cache first, THEN the generation, so that no request can
    /// land between the two with the old password and the new generation, review 3 of #507, F4), and the box's own read-only token is replaced.
    fn forget_basic(&self) {
        if let Ok(mut m) = self.basic_seen.lock() {
            m.clear();
        }
        self.password_gen.fetch_add(1, Ordering::SeqCst);
        self.rotate_local_token();
    }

    /// Makes a new read-only token for the box's own tools and writes it to `<state>/local-read-token` (0600, the service's account). Valid for `read` and
    /// `debug` routes, GET only, never for anything that changes anything; new at every start and at every password change or reset. The network
    /// cannot have it: only an account that can read the state folder (root, the service) does.
    pub fn rotate_local_token(&self) {
        let secret = format!("sk_r_{}", skyctl_access::new_secret());
        if let Err(e) = skyctl_access::store::write_private(&self.store.dir().join(LOCAL_TOKEN_FILE), secret.as_bytes()) {
            log::warn!("the local read-only token could not be written: {e}");
        }
        if let Ok(mut h) = self.local_read.lock() {
            *h = skyctl_access::sha_hex(&secret);
        }
    }

    fn local_read_id(&self) -> String {
        self.local_read.lock().map(|h| h.chars().take(12).collect()).unwrap_or_default()
    }

    fn is_local_read(&self, token: &str) -> bool {
        let h = skyctl_access::sha_hex(token);
        self.local_read.lock().is_ok_and(|cur| !cur.is_empty() && skyctl_access::ct_eq(cur.as_bytes(), h.as_bytes()))
    }
}

/// A place in the argon2 queue: given back when this is dropped.
struct Place(Arc<AtomicUsize>);
impl Drop for Place {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Runs a handler's work to its end even when the client has gone: a closed connection must not skip the count of a wrong guess.
async fn detached(f: impl std::future::Future<Output = Response> + Send + 'static) -> Response {
    match tokio::spawn(f).await {
        Ok(r) => r,
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

/// May an open box leave out its "no password" reminder? Only when the test switch is set AND this is a test server (`SKYCTL_TEST_ROUTES=1`).
pub fn reminder_hidden(switch: Option<&str>, test_server: bool) -> bool {
    switch == Some("1") && test_server
}

/// `host:80` is `host` on http and `host:443` is `host` on https: the same origin either way.
fn default_port_off(authority: &str, scheme: &str) -> String {
    let default = if scheme == "https" { ":443" } else { ":80" };
    authority.strip_suffix(default).unwrap_or(authority).to_string()
}

/// `host`, `host:port`, `[::1]` or `[::1]:8080` to the host alone.
pub fn split_host(authority: &str) -> String {
    let a = authority.trim();
    if let Some(rest) = a.strip_prefix('[') {
        return rest.split(']').next().unwrap_or("").to_string();
    }
    match a.rsplit_once(':') {
        Some((h, p)) if p.bytes().all(|b| b.is_ascii_digit()) && !h.contains(':') => h.to_string(),
        _ => a.to_string(),
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------- responses

/// 429: the wait, and WHY. When the wait is the box-wide pace (many wrong guesses from many addresses, not this client's own), the message says so and
/// points the owner to a device that is signed in or to the reset code (review 3 of #507, N2).
fn too_many_for(acc: &Access, address: &str, wait: Duration) -> Response {
    let throttled = acc.limiter.throttled(Instant::now()) && acc.limiter.own_wait(address, Instant::now()).is_none();
    too_many(wait, throttled)
}

fn too_many(wait: Duration, throttled: bool) -> Response {
    let secs = (wait.as_secs() + u64::from(wait.subsec_nanos() > 0)).max(1);
    let seconds = secs.to_string();
    let text = crate::msg::keyed(if throttled { "error.access.throttled" } else { "error.access.too_many_tries" }, &[("seconds", seconds)]);
    let mut body = error_body(&text);
    body["retry_after_s"] = json!(secs);
    let mut r = (StatusCode::TOO_MANY_REQUESTS, Json(body)).into_response();
    if let Ok(v) = HeaderValue::from_str(&secs.to_string()) {
        r.headers_mut().insert(header::RETRY_AFTER, v);
    }
    r
}

pub(crate) fn bad_body(e: JsonRejection) -> Response {
    (StatusCode::BAD_REQUEST, Json(json!({ "error": e.body_text() }))).into_response()
}

pub(crate) fn no_store(mut r: Response) -> Response {
    r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

/// The `Set-Cookie` of a session: `HttpOnly`, `SameSite=Lax`, `Path=/`, `Secure` only on HTTPS, 30 days with `remember`, else a browser-session cookie.
pub fn session_cookie(secret: &str, remember: bool, secure: bool, host_cookie: bool) -> String {
    let mut c = format!("{}={secret}; HttpOnly; SameSite=Lax; Path=/", cookie_name(host_cookie));
    if remember {
        c.push_str(&format!("; Max-Age={}", skyctl_access::store::TTL_REMEMBER));
    }
    if secure || host_cookie {
        c.push_str("; Secure");
    }
    c
}

/// `__Host-skyctl_session` on the Secure address's listener, `skyctl_session` everywhere else. A `__Host-` cookie must be `Secure`, have `Path=/` and no `Domain`.
pub fn cookie_name(host_cookie: bool) -> String {
    if host_cookie { format!("__Host-{COOKIE}") } else { COOKIE.to_string() }
}

fn cleared_cookie(secure: bool, host_cookie: bool) -> String {
    format!("{}=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0{}", cookie_name(host_cookie), if secure || host_cookie { "; Secure" } else { "" })
}

fn with_cookie(mut r: Response, cookie: &str) -> Response {
    if let Ok(v) = HeaderValue::from_str(cookie) {
        r.headers_mut().append(header::SET_COOKIE, v);
    }
    r
}

/// The session secret of the cookie this connection's listener uses: on the Secure address ONLY the `__Host-` one (a plain-named cookie there could have been
/// planted by a sibling name), elsewhere only the plain one.
fn cookie_secret(h: &HeaderMap, host_cookie: bool) -> Option<String> {
    let name = cookie_name(host_cookie);
    for v in h.get_all(header::COOKIE) {
        for part in v.to_str().unwrap_or("").split(';') {
            if let Some(s) = part.trim().strip_prefix(&format!("{name}=")) {
                if !s.is_empty() {
                    return Some(s.to_string());
                }
            }
        }
    }
    None
}

fn query_param(uri: &axum::http::Uri, name: &str) -> Option<String> {
    uri.query()?.split('&').find_map(|kv| kv.strip_prefix(name).and_then(|r| r.strip_prefix('=')).map(str::to_string))
}

fn peer(req: &Request) -> Option<SocketAddr> {
    req.extensions().get::<ConnectInfo<SocketAddr>>().map(|c| c.0)
}

// ---------------------------------------------------------------------------------------------------------------------------------- the middleware

/// May a key that was made for another box's page, with these rights, call this route (ADR 0093)? Such a key is judged by the route's `remote`
/// in `api-routes.json` and not by its role: a route that names none, a method that is not the route's own, or rights this build does not know,
/// are refused. `watch`: look, and end itself; nothing moves, nothing is set, and nothing that carries the site is read.
pub fn key_may(rights: &str, method: &str, resolved: &Resolved) -> bool {
    use skyctl_access::store::{RIGHTS_MANAGE, RIGHTS_WATCH};
    method != "HEAD" && matches!((rights, resolved.remote.as_deref()), (RIGHTS_WATCH, Some("watch")) | (RIGHTS_MANAGE, Some("watch" | "manage")))
}

enum Auth {
    Who(Principal),
    Limited(Duration),
    Busy,
}

/// Which listener a request came in on and where it arrived (for the tailnet identity).
struct Net {
    listener: Listener,
    peer: Option<IpAddr>,
    local: Option<IpAddr>,
}

impl Access {
    /// A tailnet login that the table maps to a role, or None. On the remote listener the login is the header Tailscale set; on the LAN listener
    /// the header is ignored and the peer must be a tailnet device that `tailscale whois` names, at the box's own tailnet address (ADR 0069).
    async fn tailnet_principal(self: &Arc<Self>, h: &HeaderMap, net: &Net) -> Option<Principal> {
        let login = match net.listener {
            Listener::Remote => crate::remote::header_login(h)?,
            Listener::Lan => self.remote.lan_login(net.peer?, net.local?).await?,
        };
        let role = self.store.tailscale_role(&login)?;
        Some(Principal { kind: PKind::Tailnet, role: Some(role), id: Some(format!("tn:{login}")), label: login, ambient: true })
    }
}

async fn authenticate(acc: &Arc<Access>, method: &Method, uri: &axum::http::Uri, h: &HeaderMap, conn: &Conn, resolved: &Resolved, net: &Net) -> Auth {
    match acc.store.state() {
        // the remote listener never treats the box as open: the layer answers 503 before this, except for `GET /api/hello`
        AuthState::Open if net.listener == Listener::Remote => return Auth::Who(Principal::anonymous()),
        AuthState::Open => return Auth::Who(Principal::open()),
        AuthState::Locked(_) => return Auth::Who(Principal::anonymous()),
        AuthState::Password => {}
    }
    let now = skyctl_access::unix_now();
    let auth = h.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok());
    if let Some(t) = auth.and_then(|a| a.strip_prefix("Bearer ")) {
        if t.trim().starts_with("sk_r_") {
            if acc.is_local_read(t.trim()) {
                return Auth::Who(Principal { kind: PKind::LocalRead, role: Some(Role::Device), id: Some(acc.local_read_id()), label: "this computer's tools (read only)".into(), ambient: false });
            }
        } else if let Some(i) = acc.store.token_by_secret(t.trim(), now) {
            return Auth::Who(Principal::from_identity(&i, false));
        }
    }
    // another box's page opening its status socket (ADR 0093): a browser adds this box's cookie to it where the two share a site, and the ticket
    // is what that page came with. The cookie stays this box's own page's.
    if *method == Method::GET && h.get(header::ORIGIN).and_then(|v| v.to_str().ok()).is_some_and(|o| !acc.origin_allowed(o, Some(&conn.host), conn.secure, true)) {
        if let Some(mut p) = query_param(uri, "ticket").and_then(|t| acc.tickets.redeem(&t, uri.path(), Instant::now())) {
            if acc.principal_alive(&p) && acc.is_bound(&p) {
                p.ambient = false;
                return Auth::Who(p);
            }
        }
    }
    if let Some(c) = cookie_secret(h, conn.host_cookie) {
        if let Some(i) = acc.store.session_by_secret(&c, &conn.address, now) {
            return Auth::Who(Principal::from_identity(&i, true));
        }
    }
    if *method == Method::GET {
        if let Some(t) = query_param(uri, "ticket") {
            // for this path only, and only while the session or token that asked for it is still there
            if let Some(mut p) = acc.tickets.redeem(&t, uri.path(), Instant::now()) {
                if acc.principal_alive(&p) {
                    p.ambient = false;
                    return Auth::Who(p);
                }
            }
        }
    }
    // a tailnet login the table knows (the header on the remote listener, `whois` on the LAN one)
    if !resolved.public {
        if let Some(p) = acc.tailnet_principal(h, net).await {
            return Auth::Who(p);
        }
    }
    // HTTP Basic: the old way in, accepted for one more release and never asked for. The password is the admin's.
    if !resolved.public {
        if let Some(pw) = crate::security::basic_password(auth) {
            let key = skyctl_access::sha_hex(auth.unwrap_or(""));
            let (acc2, addr) = (acc.clone(), conn.address.clone());
            // in a task of its own: a connection that closes meanwhile must not skip the count of a wrong guess
            match tokio::spawn(async move { acc2.basic_check(key, pw, addr).await }).await {
                Ok(Ok(true)) => return Auth::Who(Principal { kind: PKind::Basic, role: Some(Role::Admin), id: Some(format!("basic@{}", acc.password_gen.load(Ordering::SeqCst))), label: "password (Basic)".into(), ambient: true }),
                Ok(Ok(false)) | Err(_) => {}
                Ok(Err(Auth::Limited(w))) => return Auth::Limited(w),
                Ok(Err(_)) => return Auth::Busy,
            }
        }
    }
    Auth::Who(Principal::anonymous())
}

impl Access {
    /// Is this Basic header the password? A wrong header is remembered for a minute (a browser that keeps sending a stale password costs one
    /// guess a minute, not one a request); a right one for ten. Guesses count on the same limiter as the sign-in form.
    async fn basic_check(self: &Arc<Self>, key: String, pw: String, address: String) -> Result<bool, Auth> {
        let seen = self.basic_seen.lock().ok().and_then(|m| m.get(&key).copied());
        if let Some((ok, until)) = seen {
            if until > Instant::now() {
                return Ok(ok);
            }
        }
        let tr = match self.limiter.begin(&address, Instant::now(), true) {
            Ok(t) => t,
            Err(wait) => return Err(Auth::Limited(wait)),
        };
        let Some(ok) = self.verify(&pw).await else {
            self.limiter.release(tr);
            return Err(Auth::Busy);
        };
        if ok {
            self.limiter.succeed(tr);
        } else {
            let f = self.limiter.fail(tr, Instant::now());
            self.record_failure("basic", &address, f);
        }
        if let Ok(mut m) = self.basic_seen.lock() {
            if m.len() > 256 {
                m.clear();
            }
            m.insert(key, (ok, Instant::now() + if ok { BASIC_OK_FOR } else { BASIC_WRONG_FOR }));
        }
        Ok(ok)
    }

    /// A wrong password: the audit record (counted, so a flood is a few lines), and for a block or the alarm one more.
    fn record_failure(&self, via: &str, address: &str, f: skyctl_access::ratelimit::Failed) {
        self.record("security.login_failed", None, Some(address), json!({ "via": via, "count": f.count, "window_s": skyctl_access::ratelimit::WINDOW.as_secs() }));
        if f.blocked {
            self.record("security.address_blocked", None, Some(address), json!({ "minutes": skyctl_access::ratelimit::BLOCK_FOR.as_secs() / 60 }));
        }
        if f.alarm {
            self.record("security.many_failed_logins", None, None, json!({ "failures": skyctl_access::ratelimit::ALARM_AFTER, "window_s": skyctl_access::ratelimit::ALARM_WINDOW.as_secs() }));
        }
    }
}

/// The shortest time between two Starts or Resumes by one key of another box's page.
pub const REMOTE_START_EVERY: Duration = Duration::from_secs(30);

/// A key of another box's page may write (make, save or delete a plan, add a target, change or undo a live edit, keep a frame) in a burst of this
/// many, then one a second: a page gone wrong or a hostile one cannot fill the disk with plans or rewrite a running night in a loop.
pub const REMOTE_WRITE_BURST: f64 = 10.0;
/// How fast the allowance fills again.
pub const REMOTE_WRITE_PER_S: f64 = 1.0;

/// The writes of a Manage key that are limited, by name: every route in `api-routes.json` with `"remote": "manage"` that is not a read must be here
/// or in [`UNLIMITED_MANAGE`] (a test walks them), so a new write is a visible decision.
pub fn limited_write(method: &str, path: &str) -> Option<&'static str> {
    let rest = path.strip_prefix("/api/")?;
    let parts: Vec<&str> = rest.split('/').collect();
    Some(match (method, parts.as_slice()) {
        ("POST", ["plans"]) => "plan_create",
        ("POST", ["plans", "import"]) => "plan_import",
        ("PUT", ["plans", "active"]) => "plan_active",
        ("PUT", ["plans", _]) => "plan_save",
        ("DELETE", ["plans", _]) => "plan_delete",
        ("POST", ["plans", _, "targets"]) => "target_add",
        ("POST", ["sky", "user-objects", "copy"]) => "object_copy",
        ("POST", ["run", _, "edit"]) => "run_edit",
        ("POST", ["run", _, "undo"]) => "run_undo",
        ("POST", ["run", _, "frames", "keep"]) => "frame_keep",
        _ => return None,
    })
}

/// Manage routes that change something and are NOT limited here, and why: Start and Resume have their own one-in-30-s slot; Pause, Wait, Skip, End,
/// Stop motion and Abort make things safe and are never held back; the socket ticket and the key's own end write nothing of the box's.
pub const UNLIMITED_MANAGE: [&str; 9] = [
    "POST /api/run", "POST /api/run/:id/resume", "POST /api/run/:id/pause", "POST /api/run/:id/wait", "POST /api/run/:id/skip", "POST /api/run/:id/end",
    "POST /api/mount/stop", "POST /api/night/plan/stop", "POST /api/auth/ws-ticket",
];

/// What another box's page did to this box's night.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Act {
    Start,
    Resume,
    Pause,
    Wait,
    Skip,
    End,
    Edit,
    Undo,
    Stop,
    Abort,
}

impl Act {
    fn as_str(self) -> &'static str {
        match self {
            Act::Start => "start",
            Act::Resume => "resume",
            Act::Pause => "pause",
            Act::Wait => "wait",
            Act::Skip => "skip",
            Act::End => "end",
            Act::Edit => "edit",
            Act::Undo => "undo",
            Act::Stop => "stop_motion",
            Act::Abort => "abort",
        }
    }
}

fn remote_act(path: &str) -> Option<Act> {
    if path == "/api/night/plan/stop" {
        return Some(Act::Abort);
    }
    if path == "/api/run" {
        return Some(Act::Start);
    }
    if path == "/api/mount/stop" {
        return Some(Act::Stop);
    }
    let (_, what) = path.strip_prefix("/api/run/")?.split_once('/')?;
    Some(match what {
        "resume" => Act::Resume,
        "pause" => Act::Pause,
        "wait" => Act::Wait,
        "skip" => Act::Skip,
        "end" => Act::End,
        "edit" => Act::Edit,
        "undo" => Act::Undo,
        _ => return None,
    })
}

/// The last Start or Resume that came from another computer's page, for this computer's own screen (`status.remote_run`).
#[derive(Clone, Debug, serde::Serialize, schemars::JsonSchema)]
pub struct RemoteRun {
    /// The page's address (`http://garden-pi.local:8080`).
    pub origin: String,
    /// `start` or `resume`.
    pub action: &'static str,
    pub at_unix: i64,
    /// The run that was resumed; a Start has none here (it is the run that began then).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
}

/// A JSON answer without what [`crate::remoteview::scrub`] takes out. Anything else (a picture) is left as it is.
async fn scrubbed(res: Response) -> Response {
    if !res.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).is_some_and(|t| t.starts_with("application/json")) {
        return res;
    }
    let (mut parts, body) = res.into_parts();
    let bytes = axum::body::to_bytes(body, 32 * 1024 * 1024).await.ok();
    let Some(mut v) = bytes.and_then(|b| serde_json::from_slice::<Value>(&b).ok()) else {
        // never pass on what could not be looked at
        return deny(StatusCode::INTERNAL_SERVER_ERROR, "error.fleet.watch_only", &[]);
    };
    crate::remoteview::scrub(&mut v);
    parts.headers.remove(header::CONTENT_LENGTH);
    Response::from_parts(parts, axum::body::Body::from(v.to_string()))
}

/// Put on a request that came with a key made for another box's page. Some of what such a caller sends is not taken: a plan's "switch the box off
/// at the end" stays as this box's own page set it, and a run it had a hand in leaves the box on (ADR 0093, addendum "the box stays on").
#[derive(Clone, Copy)]
pub struct BoundKey;

/// Put on a pairing request that came from another box's page: the origin the new key will be bound to.
#[derive(Clone)]
pub struct PeerPage(pub String);

/// The decision of the table for a caller: allowed, "sign in" (401) or "not for your role" (403).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Decision {
    Allow,
    SignIn,
    Forbidden,
}

pub fn decide(resolved: &Resolved, who: &Principal) -> Decision {
    if resolved.public || resolved.page {
        return Decision::Allow;
    }
    // a route the table does not know is an API route the router will 404 or 405: it still needs a caller
    let need = resolved.tag.as_deref().map_or(Some(Role::Device), min_role).map(|n| n.max(resolved.min_role.unwrap_or(n)));
    match (who.role, need) {
        (None, _) => Decision::SignIn,
        (Some(_), None) => Decision::Forbidden, // a tag with no role: nobody
        (Some(r), Some(n)) => {
            if r.allows(n) { Decision::Allow } else { Decision::Forbidden }
        }
    }
}

fn cors_headers(r: &mut Response, origin: &str) {
    if let Ok(v) = HeaderValue::from_str(origin) {
        r.headers_mut().insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, v);
        r.headers_mut().append(header::VARY, HeaderValue::from_static("Origin"));
    }
}

pub async fn layer(State(acc): State<Arc<Access>>, mut req: Request, next: Next) -> Response {
    let headers = req.headers().clone();
    let method = req.method().clone();
    let uri = req.uri().clone();
    let path = uri.path().to_string();
    let host_header = headers.get(header::HOST).and_then(|v| v.to_str().ok()).map(str::to_string);
    let origin = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()).map(str::to_string);
    // two Origin headers, or one that is not visible ASCII, are not what a browser sends: refused (review 3 of #507, F3)
    let bad_origin = headers.get_all(header::ORIGIN).iter().count() > 1 || headers.get_all(header::ORIGIN).iter().any(|v| v.to_str().is_err());
    let listener = req.extensions().get::<Listener>().copied().unwrap_or(Listener::Lan);
    let net = Net { listener, peer: peer(&req).map(|p| p.ip()), local: req.extensions().get::<LocalAddr>().map(|l| l.0.ip()) };
    // behind `tailscale serve` every connection comes from loopback: the tailnet address of the device is the one the rate limits and the log use
    let seen = if listener == Listener::Remote { crate::remote::forwarded_peer(&headers, net.peer) } else { net.peer };
    let address = seen.map_or_else(|| "unknown".to_string(), |p| p.to_string());
    let conn = Conn { address, secure: req.extensions().get::<Https>().is_some(), host_cookie: req.extensions().get::<Tls>().is_some(), host: host_header.clone().unwrap_or_default() };

    // 1. DNS rebinding: a page on another name that points at the box must not reach it. The name is the Host header, or the authority of an
    // absolute request line; with neither, only a caller on the box itself (or an in-process test with no socket) is let through
    // (review 2 of #507, N9)
    let named = host_header.clone().or_else(|| uri.authority().map(|a| a.to_string()));
    match &named {
        Some(h) => {
            if !acc.host_allowed(&split_host(h), conn.host_cookie) {
                return deny(StatusCode::MISDIRECTED_REQUEST, "error.access.host_not_allowed", &[("host", h.clone())]);
            }
        }
        None => {
            let remote = peer(&req).is_some_and(|p| !p.ip().is_loopback());
            if remote {
                return deny(StatusCode::MISDIRECTED_REQUEST, "error.access.host_not_allowed", &[("host", String::new())]);
            }
        }
    }
    if bad_origin {
        return deny(StatusCode::FORBIDDEN, "error.access.origin_not_allowed", &[]);
    }
    // 2. CORS: only a page an admin listed gets an answer a browser will read; with the fleet on (ADR 0093), also a page that holds a key made
    // for its origin, and, for the pairing route alone, a page of another box that is about to ask for one
    let pairing_page = acc.pairing_page(&path, origin.as_deref(), named.as_deref(), conn.secure);
    if method == Method::OPTIONS {
        // a page that only holds a fleet key is let ask for what that key may do, and nothing else
        let asked = headers.get(header::ACCESS_CONTROL_REQUEST_METHOD).and_then(|v| v.to_str().ok()).unwrap_or("");
        let answer = origin.as_deref().and_then(|o| {
            if pairing_page.is_some() {
                Some((o, "POST"))
            } else if acc.origin_listed(o) {
                Some((o, "GET, POST, PUT, DELETE, OPTIONS"))
            } else {
                // a page that holds a key is answered for the one method it asked about
                acc.origin_may_ask(o, asked, &path).then_some((o, match asked {
                    "GET" => "GET",
                    "POST" => "POST",
                    "PUT" => "PUT",
                    "DELETE" => "DELETE",
                    _ => "",
                }))
            }
        });
        if let Some((o, methods)) = answer {
            let mut r = Response::new(axum::body::Body::empty());
            *r.status_mut() = StatusCode::NO_CONTENT;
            cors_headers(&mut r, o);
            r.headers_mut().insert(header::ACCESS_CONTROL_ALLOW_METHODS, HeaderValue::from_static(methods));
            r.headers_mut().insert(header::ACCESS_CONTROL_ALLOW_HEADERS, HeaderValue::from_static("authorization, content-type, if-match, idempotency-key, x-request-id"));
            r.headers_mut().insert(header::ACCESS_CONTROL_MAX_AGE, HeaderValue::from_static("600"));
            return r;
        }
    }
    let is_json = headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).is_some_and(|c| c.starts_with("application/json"));
    let content_length = headers.get(header::CONTENT_LENGTH).and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<u64>().ok());
    if is_json && content_length.is_some_and(|n| n > JSON_BODY_LIMIT) {
        return deny(StatusCode::PAYLOAD_TOO_LARGE, "error.access.body_too_big", &[]);
    }

    // 2b. the remote listener serves nobody while the box has no password (an open box is open to the LAN, never to the tailnet)
    if listener == Listener::Remote && acc.store.is_open() && path != "/api/hello" {
        return deny(StatusCode::SERVICE_UNAVAILABLE, "error.remote.needs_password", &[]);
    }

    // 3. who, and what the route needs
    let resolved = acc.resolve(&method, &path);
    // the simulators' hooks are never served to the tailnet, whatever SKYCTL_TEST_ROUTES says
    if listener == Listener::Remote && resolved.tag.as_deref() == Some("test") {
        return deny(StatusCode::NOT_FOUND, "error.access.not_found", &[]);
    }
    let who = match authenticate(&acc, &method, &uri, &headers, &conn, &resolved, &net).await {
        Auth::Who(p) => p,
        Auth::Limited(wait) => return too_many_for(&acc, &conn.address, wait),
        Auth::Busy => return deny(StatusCode::TOO_MANY_REQUESTS, "error.access.busy", &[]),
    };

    // 4. CSRF: a browser attaches a cookie or cached Basic credentials to whatever page asks; the Origin says which page asked
    let unsafe_method = !matches!(method, Method::GET | Method::HEAD | Method::OPTIONS);
    // a bearer token is never sent by a browser on its own, so it needs no Origin. Every other caller: a state-changing request, a reader that
    // came with a cookie or cached Basic credentials, and ANY request that is not public or a page and carries an Origin (an open box, the box's
    // own tools: a page of another site that opens a WebSocket reads every message), must come from the box's own origin
    let must = who.kind != PKind::Token && !resolved.public && !resolved.page;
    // another box's page asking to pair carries no credential: the 6-digit code is the secret (ADR 0093). Never with a cookie.
    let pairing_call = pairing_page.is_some() && method == Method::POST && !who.ambient;
    if who.kind != PKind::Token && !pairing_call && (unsafe_method || who.ambient || (must && origin.is_some())) {
        let refused = match origin.as_deref() {
            Some(o) => !acc.origin_allowed(o, named.as_deref(), conn.secure, who.ambient),
            None => unsafe_method && who.ambient && matches!(who.kind, PKind::Session | PKind::Tailnet),
        };
        if refused {
            return deny(StatusCode::FORBIDDEN, "error.access.origin_not_allowed", &[]);
        }
    }

    // a key made for one box's page is not for another page (ADR 0093). A script sends no Origin and is not judged. Read before the handler runs:
    // the answer to a key that ends itself is still for its page.
    let binding = who.id.as_deref().filter(|_| who.kind == PKind::Token).and_then(|id| acc.store.token_binding(id));
    let bound = binding.as_ref().map(|b| b.origin.as_str());
    if let (Some(o), Some(bound)) = (origin.as_deref(), bound) {
        if !bound.eq_ignore_ascii_case(o) && !acc.origin_allowed(o, named.as_deref(), conn.secure, false) {
            return deny(StatusCode::FORBIDDEN, "error.access.origin_not_allowed", &[]);
        }
    }
    if binding.is_some() {
        req.extensions_mut().insert(BoundKey);
    }
    // and such a key does only what its rights reach: with or without an Origin
    if binding.as_ref().is_some_and(|b| !key_may(&b.rights, method.as_str(), &resolved)) {
        let why = if binding.as_ref().is_some_and(|b| b.rights == skyctl_access::store::RIGHTS_MANAGE) { "error.fleet.own_page" } else { "error.fleet.watch_only" };
        let mut r = deny(StatusCode::FORBIDDEN, why, &[]);
        if let Some(o) = origin.as_deref() {
            cors_headers(&mut r, o);
        }
        return r;
    }

    // 4b. the Secure address is a public name: any page of any site can ask a browser for `https://<id>.skyctl.link/...` with no Origin (an image, a
    // plain GET). A browser says which kind of site is asking in `Sec-Fetch-Site`; what is neither public nor a page is refused to another site and to
    // a sibling name (`cross-site`, `same-site`). Same-origin, a typed address (`none`) and every client that sends no such header (tools, tokens) are
    // as before (review 2026-12-22, F10).
    if conn.host_cookie && who.kind != PKind::Token && !resolved.public && !resolved.page && matches!(headers.get("sec-fetch-site").and_then(|v| v.to_str().ok()), Some("cross-site" | "same-site")) {
        return deny(StatusCode::FORBIDDEN, "error.access.origin_not_allowed", &[]);
    }

    // 5. the role
    match decide(&resolved, &who) {
        Decision::Allow => {}
        Decision::SignIn => {
            return match acc.store.state() {
                AuthState::Locked(_) => deny(StatusCode::UNAUTHORIZED, locked_key(), &[]),
                _ => deny(StatusCode::UNAUTHORIZED, "error.access.sign_in_required", &[]),
            };
        }
        Decision::Forbidden => {
            if let Some(a) = who.actor() {
                acc.record("request", Some(&a), Some(&conn.address), json!({ "method": method.as_str(), "path": path, "tag": resolved.tag, "status": 403 }));
            }
            return deny(StatusCode::FORBIDDEN, "error.access.admin_only", &[]);
        }
    }

    // the box's own read-only token reads and nothing else: GET (or HEAD) of a route tagged read or debug, whatever its role says
    if who.kind == PKind::LocalRead && !resolved.public && !resolved.page && !(matches!(method, Method::GET | Method::HEAD) && matches!(resolved.tag.as_deref(), Some("read") | Some("debug"))) {
        return deny(StatusCode::FORBIDDEN, "error.access.local_read_only", &[]);
    }

    // bodies are small where nobody has signed in (a few KiB: a password, a code) and where JSON is read (1 MB), whatever they say about their
    // length: the idempotency layer would otherwise read up to 16 MiB for any caller (review of #507, M7)
    let cap = if who.role.is_none() { Some(ANON_BODY_LIMIT) } else if is_json { Some(JSON_BODY_LIMIT) } else { None };
    if let Some(n) = cap {
        if content_length.is_some_and(|l| l > n) {
            return deny(StatusCode::PAYLOAD_TOO_LARGE, "error.access.body_too_big", &[]);
        }
        let (parts, body) = req.into_parts();
        req = Request::from_parts(parts, axum::body::Body::new(http_body_util::Limited::new(body, n as usize)));
    }
    // another box's page may start or resume a night at most once in [`REMOTE_START_EVERY`] per key: a page gone wrong cannot flap the mount
    let act = binding.as_ref().filter(|_| method == Method::POST).and_then(|_| remote_act(&path));
    let slot = match (act, who.id.as_deref()) {
        (Some(Act::Start | Act::Resume), Some(id)) => match acc.take_start_slot(id, Instant::now()) {
            Ok(slot) => Some(slot),
            Err(wait) => {
                let mut r = deny(StatusCode::TOO_MANY_REQUESTS, "error.fleet.start_too_soon", &[("seconds", wait.as_secs().max(1).to_string())]);
                if let Some(o) = origin.as_deref() {
                    cors_headers(&mut r, o);
                }
                return r;
            }
        },
        _ => None,
    };

    // and every write it makes is limited per key, audited and journalled (ADR 0093, addendum of 2026-12-31)
    let write = binding.as_ref().and_then(|_| limited_write(method.as_str(), &path));
    if let (Some(_), Some(id)) = (write, who.id.as_deref()) {
        if let Err(wait) = acc.take_write(id, Instant::now()) {
            let secs = wait.as_secs_f64().ceil().max(1.0) as u64;
            let mut r = deny(StatusCode::TOO_MANY_REQUESTS, "error.fleet.writes_too_fast", &[("seconds", secs.to_string())]);
            r.headers_mut().insert(header::RETRY_AFTER, HeaderValue::from(secs));
            if let Some(o) = origin.as_deref() {
                cors_headers(&mut r, o);
            }
            return r;
        }
    }

    req.extensions_mut().insert(who.clone());
    req.extensions_mut().insert(conn.clone());
    if pairing_call {
        req.extensions_mut().insert(PeerPage(pairing_page.clone().unwrap_or_default()));
    }
    let mut res = next.run(req).await;
    if let (Some(act), Some(bound)) = (act, bound) {
        if res.status().is_success() {
            acc.note_remote_act(act, &path, bound, &who, &conn.address);
        } else if let (Some(slot), Some(id)) = (slot, who.id.as_deref()) {
            // a refused Start (the box asks first, or cannot) does not use up the slot
            acc.give_back_start_slot(id, slot);
        }
    }
    if let (Some(what), Some(bound)) = (write, bound) {
        if res.status().is_success() {
            acc.note_remote_write(what, bound, &who, &conn.address);
        }
    }
    // and whatever a bound key is answered, the site, the paths and the serial numbers are not in it
    if binding.is_some() {
        res = scrubbed(res).await;
        res.headers_mut().append(header::ACCESS_CONTROL_EXPOSE_HEADERS, HeaderValue::from_static("etag"));
    }
    if let Some(o) = origin.as_deref().filter(|o| acc.origin_listed(o) || pairing_page.is_some() || bound.is_some_and(|b| b.eq_ignore_ascii_case(o))) {
        cors_headers(&mut res, o);
    }
    // the page names the other boxes in its policy only for somebody who is signed in (or on an open box): their names are not for a stranger
    if who.role.is_some() {
        let peers: Vec<String> = acc.store.fleet_peers().into_iter().map(|p| p.origin).collect();
        if !peers.is_empty() {
            res.extensions_mut().insert(crate::webheaders::Peers(peers));
        }
    }

    // 6. the audit: what a session or token moved, deleted, set or changed (an open box has no one to name, except for security changes)
    if let Some(tag) = resolved.tag.as_deref().filter(|t| matches!(*t, "moves" | "destructive" | "settings" | "security")) {
        if !resolved.public && !(who.kind == PKind::Open && tag != "security") {
            let rid = res.headers().get("x-request-id").and_then(|v| v.to_str().ok()).map(str::to_string);
            let a = who.actor().or_else(|| Principal::open().actor());
            acc.record("request", a.as_ref(), Some(&conn.address), json!({ "method": method.as_str(), "path": path, "tag": tag, "request_id": rid, "status": res.status().as_u16() }));
        }
    }
    res
}

// ---------------------------------------------------------------------------------------------------------------------------------- handlers

fn me_body(p: &Principal) -> Value {
    json!({ "role": p.role.map(Role::as_str), "kind": p.kind_str(), "label": p.label, "id": p.id })
}

fn clean_label(raw: &str, default: &str) -> Result<String, ()> {
    let t = raw.trim();
    if t.is_empty() {
        return Ok(default.to_string());
    }
    if t.chars().count() > MAX_LABEL_CHARS || t.chars().any(|c| c.is_control()) {
        return Err(());
    }
    Ok(t.to_string())
}

fn policy_error(p: Policy) -> Response {
    match p {
        Policy::TooShort => deny(StatusCode::BAD_REQUEST, "error.access.password_short", &[("min", skyctl_access::store::MIN_PASSWORD_CHARS.to_string())]),
        Policy::Common => deny(StatusCode::BAD_REQUEST, "error.access.password_common", &[]),
        Policy::TooLong => deny(StatusCode::BAD_REQUEST, "error.access.password_long", &[]),
    }
}

fn save_failed(e: std::io::Error) -> Response {
    deny(StatusCode::INTERNAL_SERVER_ERROR, "error.access.save_failed", &[("e", e.to_string())])
}

fn locked_response() -> Response {
    deny(StatusCode::SERVICE_UNAVAILABLE, locked_key(), &[])
}

#[derive(Deserialize)]
pub struct LoginBody {
    password: String,
    #[serde(default)]
    remember: bool,
    #[serde(default)]
    label: String,
}

/// `POST /api/auth/login {password, remember, label?}`.
pub async fn login(State(st): State<AppState>, Extension(conn): Extension<Conn>, body: Result<Json<LoginBody>, JsonRejection>) -> Response {
    detached(async move {
    let Json(b) = match body {
        Ok(j) => j,
        Err(e) => return bad_body(e),
    };
    let acc = st.access;
    match acc.store.state() {
        AuthState::Open => return deny(StatusCode::CONFLICT, "error.access.no_password", &[]),
        AuthState::Locked(_) => return locked_response(),
        AuthState::Password => {}
    }
    let Ok(label) = clean_label(&b.label, "Browser") else { return deny(StatusCode::BAD_REQUEST, "error.access.label_invalid", &[("max", MAX_LABEL_CHARS.to_string())]) };
    let tr = match acc.limiter.begin(&conn.address, Instant::now(), true) {
        Ok(t) => t,
        Err(wait) => return too_many_for(&acc, &conn.address, wait),
    };
    let Some(ok) = acc.verify(&b.password).await else {
        acc.limiter.release(tr);
        return deny(StatusCode::TOO_MANY_REQUESTS, "error.access.busy", &[]);
    };
    if !ok {
        let f = acc.limiter.fail(tr, Instant::now());
        acc.record_failure("login", &conn.address, f);
        let wait = acc.limiter.check(&conn.address, Instant::now()).err().map_or(0, |d| d.as_secs().max(1));
        let text = crate::msg::keyed("error.access.wrong_password", &[]);
        let mut body = error_body(&text);
        body["retry_after_s"] = json!(wait);
        return (StatusCode::UNAUTHORIZED, Json(body)).into_response();
    }
    acc.limiter.succeed(tr);
    signed_in(&acc, &conn, &label, b.remember, "security.login", json!({ "remember": b.remember }), None)
    })
    .await
}

/// A new admin session: the cookie, the record and the answer.
fn signed_in(acc: &Arc<Access>, conn: &Conn, label: &str, remember: bool, event: &str, detail: Value, revoked: Option<skyctl_access::store::Revoked>) -> Response {
    match acc.store.create_session(SessionKind::Login, label, Role::Admin, remember, &conn.address, skyctl_access::unix_now()) {
        Ok((secret, info)) => {
            let who = Principal { kind: PKind::Session, role: Some(Role::Admin), id: Some(info.id.clone()), label: info.label.clone(), ambient: true };
            acc.record(event, who.actor().as_ref(), Some(&conn.address), detail);
            let expires = skyctl_access::unix_now() + if remember { skyctl_access::store::TTL_REMEMBER } else { skyctl_access::store::TTL_BROWSER };
            let mut body = json!({ "role": "admin", "kind": "session", "expires": expires, "id": info.id });
            if let Some(r) = revoked {
                body["revoked"] = json!(r); // what the password change or reset ended: {sessions, tokens}
            }
            no_store(with_cookie(Json(body).into_response(), &session_cookie(&secret, remember, conn.secure, conn.host_cookie)))
        }
        Err(e) => save_failed(e),
    }
}

/// `POST /api/auth/logout`: ends the session the cookie names (any role) and clears the cookie.
pub async fn logout(State(st): State<AppState>, Extension(conn): Extension<Conn>, Extension(who): Extension<Principal>) -> Response {
    let acc = st.access;
    if let (PKind::Session, Some(id)) = (who.kind, &who.id) {
        let _ = acc.store.revoke_session(id);
        acc.record("security.logout", who.actor().as_ref(), Some(&conn.address), json!({}));
    }
    no_store(with_cookie(StatusCode::NO_CONTENT.into_response(), &cleared_cookie(conn.secure, conn.host_cookie)))
}

/// `GET /api/auth/me`.
pub async fn me(Extension(who): Extension<Principal>) -> Response {
    no_store(Json(me_body(&who)).into_response())
}

#[derive(Deserialize)]
pub struct PasswordBody {
    new: String,
    #[serde(default)]
    current: Option<String>,
    #[serde(default)]
    reset_code: Option<String>,
    #[serde(default)]
    remember: bool,
}

/// `PUT /api/auth/password {new, current?, reset_code?}`: the first password of an open box (and it signs you in), a change by an admin who
/// gives the current one (the session that made it stays, every other ends: 204), or a new password with a valid reset code (every session and
/// token ends, the caller is signed in). A sign-in answers like `POST /api/auth/login`.
pub async fn put_password(State(st): State<AppState>, Extension(conn): Extension<Conn>, Extension(who): Extension<Principal>, body: Result<Json<PasswordBody>, JsonRejection>) -> Response {
    detached(async move {
    let Json(b) = match body {
        Ok(j) => j,
        Err(e) => return bad_body(e),
    };
    let acc = st.access;
    if let Err(p) = check_policy(&b.new) {
        return policy_error(p);
    }
    let state = acc.store.state();
    let now_i = Instant::now();
    let keep: Option<String>;
    let event: &str;
    let mut reset_try: Option<skyctl_access::ratelimit::Try> = None;
    if let Some(code) = b.reset_code.as_deref() {
        // a lost password: the code printed at the box. It has 60 bits and its own per-address schedule: the box-wide pace never holds the owner
        // from it (review 2 of #507, N2)
        let tr = match acc.limiter.begin(&conn.address, now_i, false) {
            Ok(t) => t,
            Err(wait) => return too_many_for(&acc, &conn.address, wait),
        };
        // looked at here, used up only after the new password is hashed and saved: a busy box must not eat the owner's code (review of #507, M5)
        if !skyctl_access::reset::check_code(acc.store.dir(), code, skyctl_access::unix_now()) {
            let f = acc.limiter.fail(tr, now_i);
            acc.record_failure("reset_code", &conn.address, f);
            return deny(StatusCode::UNAUTHORIZED, "error.access.reset_code_wrong", &[]);
        }
        reset_try = Some(tr);
        keep = None;
        event = "security.reset_by_code";
    } else if state == AuthState::Open {
        keep = None;
        event = "security.password_set";
    } else if matches!(state, AuthState::Locked(_)) {
        return locked_response();
    } else {
        // a change: an admin who knows the current password
        if !who.is_admin() {
            return deny(if who.role.is_some() { StatusCode::FORBIDDEN } else { StatusCode::UNAUTHORIZED }, if who.role.is_some() { "error.access.admin_only" } else { "error.access.sign_in_required" }, &[]);
        }
        let Some(current) = b.current.as_deref() else { return deny(StatusCode::BAD_REQUEST, "error.access.current_needed", &[]) };
        let tr = match acc.limiter.begin(&conn.address, now_i, false) {
            Ok(t) => t,
            Err(wait) => return too_many_for(&acc, &conn.address, wait),
        };
        let Some(ok) = acc.verify(current).await else {
            acc.limiter.release(tr);
            return deny(StatusCode::TOO_MANY_REQUESTS, "error.access.busy", &[]);
        };
        if !ok {
            let f = acc.limiter.fail(tr, now_i);
            acc.record_failure("password_change", &conn.address, f);
            return deny(StatusCode::UNAUTHORIZED, "error.access.wrong_password", &[]);
        }
        acc.limiter.succeed(tr);
        keep = who.id.clone().filter(|_| who.kind == PKind::Session);
        event = "security.password_changed";
    }
    let Some(hashed) = acc.hash(&b.new).await else {
        if let Some(tr) = reset_try.take() {
            acc.limiter.release(tr);
        }
        return deny(StatusCode::TOO_MANY_REQUESTS, "error.access.busy", &[]);
    };
    let phc = match hashed {
        Ok(p) => p,
        Err(e) => {
            if let Some(tr) = reset_try.take() {
                acc.limiter.release(tr);
            }
            return deny(StatusCode::INTERNAL_SERVER_ERROR, "error.access.save_failed", &[("e", e)]);
        }
    };
    if let Some(tr) = reset_try.take() {
        // now the code is used up (a second request with it at the same instant loses here)
        if !skyctl_access::reset::redeem_code(acc.store.dir(), b.reset_code.as_deref().unwrap_or(""), skyctl_access::unix_now()) {
            acc.limiter.fail(tr, Instant::now());
            return deny(StatusCode::UNAUTHORIZED, "error.access.reset_code_wrong", &[]);
        }
        acc.limiter.succeed(tr);
        let _ = acc.store.clear_allowed_origins();
        let _ = acc.store.set_fleet_peers(vec![]);
        let _ = acc.store.clear_tailscale_identities();
    }
    let result = if event == "security.password_set" {
        match acc.store.set_password_if_none(phc) {
            Ok(true) => Ok(skyctl_access::store::Revoked::default()),
            Ok(false) => return deny(StatusCode::CONFLICT, "error.access.password_exists", &[]),
            Err(e) => Err(e),
        }
    } else {
        acc.store.set_password(phc, keep.as_deref(), true)
    };
    let revoked = match result {
        Ok(r) => r,
        Err(e) => return save_failed(e),
    };
    acc.forget_basic();
    // whoever set it is signed in (the first password, or a reset); a change keeps the session that made it
    let detail = json!({ "sessions_revoked": revoked.sessions, "tokens_revoked": revoked.tokens });
    if keep.is_some() || who.kind == PKind::Basic {
        acc.record(event, who.actor().as_ref(), Some(&conn.address), detail);
        return no_store(Json(json!({ "role": "admin", "kind": who.kind_str(), "revoked": revoked })).into_response());
    }
    signed_in(&acc, &conn, "Browser", b.remember, event, detail, Some(revoked))
    })
    .await
}

#[derive(Deserialize)]
pub struct CurrentBody {
    current: String,
}

/// `DELETE /api/auth/password {current}`: removes the password. The box is open again; every session and token ends.
pub async fn delete_password(State(st): State<AppState>, Extension(conn): Extension<Conn>, Extension(who): Extension<Principal>, body: Result<Json<CurrentBody>, JsonRejection>) -> Response {
    detached(async move {
    let Json(b) = match body {
        Ok(j) => j,
        Err(e) => return bad_body(e),
    };
    let acc = st.access;
    if acc.store.is_open() {
        return deny(StatusCode::CONFLICT, "error.access.no_password", &[]);
    }
    let tr = match acc.limiter.begin(&conn.address, Instant::now(), false) {
        Ok(t) => t,
        Err(wait) => return too_many_for(&acc, &conn.address, wait),
    };
    let Some(ok) = acc.verify(&b.current).await else {
        acc.limiter.release(tr);
        return deny(StatusCode::TOO_MANY_REQUESTS, "error.access.busy", &[]);
    };
    if !ok {
        let f = acc.limiter.fail(tr, Instant::now());
        acc.record_failure("password_remove", &conn.address, f);
        return deny(StatusCode::UNAUTHORIZED, "error.access.wrong_password", &[]);
    }
    acc.limiter.succeed(tr);
    match acc.store.remove_password() {
        Ok(r) => {
            acc.forget_basic();
            acc.record("security.password_removed", who.actor().as_ref(), Some(&conn.address), json!({ "sessions_revoked": r.sessions, "tokens_revoked": r.tokens }));
            no_store(with_cookie(StatusCode::NO_CONTENT.into_response(), &cleared_cookie(conn.secure, conn.host_cookie)))
        }
        Err(e) => save_failed(e),
    }
    })
    .await
}

#[derive(Deserialize, Default)]
pub struct TicketBody {
    #[serde(default)]
    path: Option<String>,
}

/// `POST /api/auth/ws-ticket`: a one-use ticket, 30 seconds, for `/api/ws?ticket=`.
pub async fn ws_ticket(State(st): State<AppState>, Extension(who): Extension<Principal>, body: Option<Json<TicketBody>>) -> Response {
    // for one path: the socket by default, or the live view (`{"path": "/stream.mjpg"}`); a ticket shown anywhere else is refused
    let path = body.and_then(|b| b.0.path).unwrap_or_else(|| "/api/ws".to_string());
    if !path.starts_with('/') || path.contains(['?', '#']) || path.len() > 200 {
        return deny(StatusCode::BAD_REQUEST, "error.access.ticket_path", &[]);
    }
    if path != "/api/ws" && st.access.is_bound(&who) {
        let manage = who.id.as_deref().and_then(|id| st.access.store.token_binding(id)).is_some_and(|b| b.rights == skyctl_access::store::RIGHTS_MANAGE);
        return deny(StatusCode::FORBIDDEN, if manage { "error.fleet.own_page" } else { "error.fleet.watch_only" }, &[]);
    }
    let t = st.access.tickets.issue(who, &path, Instant::now());
    no_store(Json(json!({ "ticket": t, "expires_in": skyctl_access::pairing::TICKET_LIFETIME.as_secs() })).into_response())
}

#[derive(Deserialize, Default)]
pub struct PairingBody {
    #[serde(default)]
    label: String,
    /// Only `device` (pairing never grants an admin).
    #[serde(default)]
    role: Option<String>,
    /// For another box's page (ADR 0093, only with the fleet on): what its key may do, `watch` or `manage`. A code made with this is good for such
    /// a page only.
    #[serde(default)]
    page_rights: Option<String>,
}

/// `POST /api/auth/pairing {label?}`: an admin makes a code and a QR secret (one grant, 5 minutes, once).
pub async fn pairing_create(State(st): State<AppState>, Extension(conn): Extension<Conn>, Extension(who): Extension<Principal>, body: Option<Json<PairingBody>>) -> Response {
    let b = body.map(|j| j.0).unwrap_or_default();
    let acc = st.access;
    if b.role.as_deref().is_some_and(|r| r != "device") {
        return deny(StatusCode::BAD_REQUEST, "error.access.role_not_grantable", &[]);
    }
    if acc.store.is_open() {
        return deny(StatusCode::CONFLICT, "error.access.password_first", &[]);
    }
    let Ok(label) = clean_label(&b.label, "Device") else { return deny(StatusCode::BAD_REQUEST, "error.access.label_invalid", &[("max", MAX_LABEL_CHARS.to_string())]) };
    let page_rights = b.page_rights.as_deref();
    if page_rights.is_some_and(|r| !matches!(r, skyctl_access::store::RIGHTS_WATCH | skyctl_access::store::RIGHTS_MANAGE)) {
        return deny(StatusCode::BAD_REQUEST, "error.access.role_not_grantable", &[]);
    }
    let made = match acc.pairing.make_for_page(&label, page_rights, Instant::now()) {
        Ok(m) => m,
        Err(_) => return deny(StatusCode::TOO_MANY_REQUESTS, "error.access.pairing_too_many", &[]),
    };
    acc.record("security.pairing_made", who.actor().as_ref(), Some(&conn.address), json!({ "pairing": made.id, "label": label, "page_rights": page_rights }));
    let host = if st.opts.desktop().is_some() && (conn.host.is_empty() || crate::boxinfo::is_loopback_host(&conn.host)) {
        // the Windows app's window is `localhost`, which a phone cannot open; its number, because a phone may not find a `.local` name
        crate::boxinfo::lan_host().unwrap_or_else(|| conn.host.clone())
    } else if conn.host.is_empty() {
        crate::boxinfo::hostname().map_or_else(|| "localhost".to_string(), |h| format!("{h}.local"))
    } else {
        conn.host.clone()
    };
    let scheme = if conn.secure { "https" } else { "http" };
    let expires = skyctl_access::unix_now() + made.expires_in.as_secs() as i64;
    no_store(Json(json!({ "id": made.id, "code": made.code, "qr_url": format!("{scheme}://{host}/#pair={}.{}", made.id, made.secret), "expires_at": expires, "expires_in": made.expires_in.as_secs(), "role": "device" })).into_response())
}

/// `GET /api/auth/pairing/:id`.
pub async fn pairing_get(State(st): State<AppState>, Path(id): Path<String>) -> Response {
    let acc = st.access;
    let Some((state, device)) = acc.pairing.state(&id, Instant::now()) else { return deny(StatusCode::NOT_FOUND, "error.access.not_found", &[]) };
    let dev = device.and_then(|d| acc.store.list_sessions(None, skyctl_access::unix_now()).into_iter().find(|s| s.id == d)).map(|s| json!({ "id": s.id, "label": s.label }));
    no_store(Json(json!({ "state": state.as_str(), "device": dev })).into_response())
}

/// `DELETE /api/auth/pairing/:id`.
pub async fn pairing_delete(State(st): State<AppState>, Extension(conn): Extension<Conn>, Extension(who): Extension<Principal>, Path(id): Path<String>) -> Response {
    let acc = st.access;
    if !acc.pairing.cancel(&id, Instant::now()) {
        return deny(StatusCode::NOT_FOUND, "error.access.not_found", &[]);
    }
    acc.record("security.pairing_cancelled", who.actor().as_ref(), Some(&conn.address), json!({ "pairing": id }));
    StatusCode::NO_CONTENT.into_response()
}

#[derive(Deserialize)]
pub struct PairBody {
    /// The 6 digits.
    #[serde(default)]
    code: Option<String>,
    /// `<id>.<secret>` from the QR code's fragment.
    #[serde(default)]
    secret: Option<String>,
    #[serde(default)]
    label: String,
    /// Give a token instead of a cookie (another page origin, a script).
    #[serde(default)]
    token: bool,
}

/// `POST /api/auth/pair {code | secret, label, token?}`: a device is paired. Public, rate limited.
pub async fn pair(State(st): State<AppState>, Extension(conn): Extension<Conn>, peer: Option<Extension<PeerPage>>, body: Result<Json<PairBody>, JsonRejection>) -> Response {
    let Json(b) = match body {
        Ok(j) => j,
        Err(e) => return bad_body(e),
    };
    let acc = st.access;
    let peer = peer.map(|p| p.0 .0);
    // another box's page gets a key, never a cookie (a cookie would be one this box's own origin trusts)
    if peer.is_some() && !b.token {
        return deny(StatusCode::FORBIDDEN, "error.access.origin_not_allowed", &[]);
    }
    if acc.store.is_open() {
        return deny(StatusCode::CONFLICT, "error.access.password_first", &[]);
    }
    if matches!(acc.store.state(), AuthState::Locked(_)) {
        return locked_response();
    }
    let Ok(label) = clean_label(&b.label, "") else { return deny(StatusCode::BAD_REQUEST, "error.access.label_invalid", &[("max", MAX_LABEL_CHARS.to_string())]) };
    let now = Instant::now();
    let tr = match acc.limiter.begin(&conn.address, now, true) {
        Ok(t) => t,
        Err(wait) => return too_many_for(&acc, &conn.address, wait),
    };
    let claimed = match (&b.code, &b.secret) {
        (Some(c), _) => acc.pairing.claim_code(c.trim(), now),
        (None, Some(s)) => match s.split_once('.') {
            Some((id, secret)) => acc.pairing.claim_secret(id, secret, now),
            None => Err(()),
        },
        (None, None) => {
            acc.limiter.release(tr);
            return deny(StatusCode::BAD_REQUEST, "error.access.pair_needs_code", &[]);
        }
    };
    let Ok(grant) = claimed else {
        let f = acc.limiter.fail(tr, now);
        acc.record("security.pair_failed", None, Some(&conn.address), json!({ "count": f.count }));
        if f.blocked {
            acc.record("security.address_blocked", None, Some(&conn.address), json!({ "minutes": skyctl_access::ratelimit::BLOCK_FOR.as_secs() / 60 }));
        }
        return deny(StatusCode::BAD_REQUEST, "error.access.pair_wrong", &[]);
    };
    acc.limiter.succeed(tr);
    // a code made for another box's page signs nothing else in: claimed without that page's Origin it would give a device, which may do far more
    if grant.page_rights.is_some() && peer.is_none() {
        acc.record("security.pair_failed", None, Some(&conn.address), json!({ "pairing": grant.id, "reason": "for_a_page" }));
        return deny(StatusCode::BAD_REQUEST, "error.access.pair_wrong", &[]);
    }
    let rights = grant.page_rights.clone().unwrap_or_else(|| skyctl_access::store::RIGHTS_WATCH.to_string());
    let name = if label.is_empty() { grant.label.clone() } else { label };
    let box_id = st.engine.journal.box_id().to_string();
    let now_i = skyctl_access::unix_now();
    if b.token {
        return match acc.store.create_token_for_origin(&name, Some(PAIRED_TOKEN_DAYS), peer.as_deref(), Some(&rights), now_i) {
            Ok((token, info)) => {
                acc.pairing.set_device(&grant.id, &info.id);
                acc.record("security.pair_used", None, Some(&conn.address), json!({ "pairing": grant.id, "token_id": info.id, "label": name, "origin": peer, "rights": info.rights }));
                let mut answer = json!({ "token": token, "role": "device", "box_id": box_id });
                // a key for another box's page says what it may do there
                if peer.is_some() {
                    answer["rights"] = json!(rights);
                }
                no_store(Json(answer).into_response())
            }
            Err(e) => save_failed(e),
        };
    }
    match acc.store.create_session(SessionKind::Pair, &name, Role::Device, true, &conn.address, now_i) {
        Ok((secret, info)) => {
            acc.pairing.set_device(&grant.id, &info.id);
            acc.record("security.pair_used", None, Some(&conn.address), json!({ "pairing": grant.id, "session_id": info.id, "label": name }));
            no_store(with_cookie(Json(json!({ "role": "device", "box_id": box_id })).into_response(), &session_cookie(&secret, true, conn.secure, conn.host_cookie)))
        }
        Err(e) => save_failed(e),
    }
}

/// `GET /api/auth/sessions`: every signed-in or paired session (`kind` `login` or `pair`) and every token (`kind` `token`), never a secret.
pub async fn sessions_list(State(st): State<AppState>, Extension(who): Extension<Principal>) -> Response {
    let now = skyctl_access::unix_now();
    let mut list: Vec<Value> = st.access.store.list_sessions(who.id.as_deref().filter(|_| who.kind == PKind::Session), now).into_iter().map(|s| json!(s)).collect();
    for t in st.access.store.list_tokens(now) {
        list.push(json!({ "id": t.id, "kind": "token", "label": t.label, "role": t.role, "created": t.created, "last_seen": t.last_used, "last_address": "", "current": false, "expires": t.expires }));
        if let (Some(origin), Some(entry)) = (t.origin, list.last_mut()) {
            entry["origin"] = json!(origin);
        }
    }
    no_store(Json(list).into_response())
}

/// `DELETE /api/auth/sessions/:id`: signs a device out, or revokes a token (an id that begins `t_`); not the session the caller is using.
pub async fn session_delete(State(st): State<AppState>, Extension(conn): Extension<Conn>, Extension(who): Extension<Principal>, Path(id): Path<String>) -> Response {
    if id.starts_with("t_") {
        return token_delete(State(st), Extension(conn), Extension(who), Path(id)).await;
    }
    let acc = st.access;
    if who.kind == PKind::Session && who.id.as_deref() == Some(id.as_str()) {
        return deny(StatusCode::BAD_REQUEST, "error.access.own_session", &[]);
    }
    match acc.store.revoke_session(&id) {
        Ok(true) => {
            acc.record("security.session_revoked", who.actor().as_ref(), Some(&conn.address), json!({ "session_id": id }));
            StatusCode::NO_CONTENT.into_response()
        }
        Ok(false) => deny(StatusCode::NOT_FOUND, "error.access.not_found", &[]),
        Err(e) => save_failed(e),
    }
}

#[derive(Deserialize)]
pub struct TokenBody {
    #[serde(default)]
    label: String,
    #[serde(default)]
    expires_days: Option<u32>,
    /// Only `device`: there is no admin token.
    #[serde(default)]
    role: Option<String>,
}

/// `POST /api/auth/tokens {label, expires_days?}`: a bearer token for a script or the MCP server, shown once. Role `device`.
pub async fn token_create(State(st): State<AppState>, Extension(conn): Extension<Conn>, Extension(who): Extension<Principal>, body: Result<Json<TokenBody>, JsonRejection>) -> Response {
    let Json(b) = match body {
        Ok(j) => j,
        Err(e) => return bad_body(e),
    };
    let acc = st.access;
    if b.role.as_deref().is_some_and(|r| r != "device") {
        return deny(StatusCode::BAD_REQUEST, "error.access.role_not_grantable", &[]);
    }
    if acc.store.is_open() {
        return deny(StatusCode::CONFLICT, "error.access.password_first", &[]);
    }
    let Ok(label) = clean_label(&b.label, "Script") else { return deny(StatusCode::BAD_REQUEST, "error.access.label_invalid", &[("max", MAX_LABEL_CHARS.to_string())]) };
    if b.expires_days.is_some_and(|d| d == 0 || d > 3650) {
        return deny(StatusCode::BAD_REQUEST, "error.access.expiry_invalid", &[]);
    }
    match acc.store.create_token(&label, b.expires_days, skyctl_access::unix_now()) {
        Ok((token, info)) => {
            acc.record("security.token_made", who.actor().as_ref(), Some(&conn.address), json!({ "token_id": info.id, "label": label, "expires_days": b.expires_days }));
            no_store(Json(json!({ "id": info.id, "token": token, "role": "device", "label": label })).into_response())
        }
        Err(e) => save_failed(e),
    }
}

/// `GET /api/auth/tokens`: the tokens (label, role, dates), never the secret.
pub async fn tokens_list(State(st): State<AppState>) -> Response {
    no_store(Json(st.access.store.list_tokens(skyctl_access::unix_now())).into_response())
}

/// `DELETE /api/auth/tokens/:id`.
pub async fn token_delete(State(st): State<AppState>, Extension(conn): Extension<Conn>, Extension(who): Extension<Principal>, Path(id): Path<String>) -> Response {
    let acc = st.access;
    match acc.store.revoke_token(&id) {
        Ok(true) => {
            acc.record("security.token_revoked", who.actor().as_ref(), Some(&conn.address), json!({ "token_id": id }));
            StatusCode::NO_CONTENT.into_response()
        }
        Ok(false) => deny(StatusCode::NOT_FOUND, "error.access.not_found", &[]),
        Err(e) => save_failed(e),
    }
}

#[derive(Deserialize)]
pub struct SecurityBody {
    #[serde(default)]
    allowed_origins: Vec<String>,
}

/// A page origin an admin may list: `http://name:port` or `https://...`, nothing else.
pub fn valid_origin(o: &str) -> Option<String> {
    let o = o.trim().trim_end_matches('/').to_ascii_lowercase();
    let rest = o.strip_prefix("http://").or_else(|| o.strip_prefix("https://"))?;
    if rest.is_empty() || rest.len() > 200 || rest.contains(['/', '?', '#', '@', ' ']) || o == "null" {
        return None;
    }
    Some(o)
}

/// The host of a page origin (`http://[fe80::1]:8080` gives `fe80::1`, `https://Box.local` gives `box.local`), without port, brackets or a final dot.
fn origin_host(o: &str) -> Option<String> {
    let o = o.trim().trim_end_matches('/').to_ascii_lowercase();
    let rest = o.strip_prefix("http://").or_else(|| o.strip_prefix("https://"))?;
    let host = if let Some(v6) = rest.strip_prefix('[') {
        v6.split(']').next()?.to_string()
    } else {
        rest.rsplit_once(':').map_or(rest, |(h, port)| if port.chars().all(|c| c.is_ascii_digit()) { h } else { rest }).to_string()
    };
    let host = host.trim_end_matches('.').to_string();
    (!host.is_empty()).then_some(host)
}

fn ipv4_is_private(a: std::net::Ipv4Addr) -> bool {
    let [b0, b1, ..] = a.octets();
    a.is_loopback() || a.is_private() || a.is_link_local() || (b0 == 100 && (64..128).contains(&b1))
}

/// Is this page origin on the user's own side of the router (F18 of #656: owner's decision of 2026-12-31)? Allowed: loopback, private ranges (RFC 1918,
/// link-local, CGNAT 100.64/10 for Tailscale, IPv6 unique-local and link-local), `.local`, `.ts.net` and a name of one label. Anything else, a public
/// IP or a name that resolves through the public DNS, is refused: a listed origin may call the whole API with a token, and a public site is somebody else's page.
pub fn origin_is_private(o: &str) -> bool {
    let Some(h) = origin_host(o) else { return false };
    if let Ok(a) = h.parse::<std::net::Ipv4Addr>() {
        return ipv4_is_private(a);
    }
    if let Ok(a) = h.parse::<std::net::Ipv6Addr>() {
        if let Some(v4) = a.to_ipv4_mapped() {
            return ipv4_is_private(v4);
        }
        let s = a.segments()[0];
        return a.is_loopback() || (s & 0xfe00) == 0xfc00 || (s & 0xffc0) == 0xfe80;
    }
    if h.contains(':') || h.contains('[') || h.contains(']') {
        return false;
    }
    if h.ends_with(".local") || h.ends_with(".ts.net") {
        return h.split('.').all(|l| !l.is_empty());
    }
    // one label: a name on the local network, unless a browser would read it as a number ("16843009" and "0x01010101" are 1.1.1.1)
    !h.contains('.') && !h.is_empty() && !h.chars().all(|c| c.is_ascii_digit()) && !h.starts_with("0x")
}

/// The listed origins that are not private: kept loaded and honoured (a box that had one must not lose a client silently), reported, never accepted again.
fn public_origins(list: &[String]) -> Vec<String> {
    list.iter().filter(|o| !origin_is_private(o)).cloned().collect()
}

/// `GET /api/security`: `{allowed_origins, public_origins}` (`public_origins` are the listed origins that a save would now refuse).
pub async fn security_get(State(st): State<AppState>) -> Response {
    let list = st.access.store.allowed_origins();
    no_store(Json(json!({ "public_origins": public_origins(&list), "allowed_origins": list })).into_response())
}

/// The listed origins of a box that is starting that are public, for the notice (none on a box that never listed one).
pub fn public_origins_at_start(acc: &Access) -> Vec<String> {
    public_origins(&acc.store.allowed_origins())
}

/// `PUT /api/security {allowed_origins}`.
pub async fn security_put(State(st): State<AppState>, Extension(conn): Extension<Conn>, Extension(who): Extension<Principal>, body: Result<Json<SecurityBody>, JsonRejection>) -> Response {
    let Json(b) = match body {
        Ok(j) => j,
        Err(e) => return bad_body(e),
    };
    let acc = st.access;
    if b.allowed_origins.len() > 20 {
        return deny(StatusCode::BAD_REQUEST, "error.access.origins_too_many", &[("max", "20".to_string())]);
    }
    let mut list = vec![];
    for o in &b.allowed_origins {
        match valid_origin(o) {
            Some(v) => {
                if !list.contains(&v) {
                    list.push(v);
                }
            }
            None => return deny(StatusCode::BAD_REQUEST, "error.access.origin_invalid", &[("origin", o.chars().take(80).collect())]),
        }
    }
    if let Some(p) = public_origins(&list).into_iter().next() {
        return deny(StatusCode::BAD_REQUEST, "error.access.origin_public", &[("origin", p.chars().take(80).collect())]);
    }
    match acc.store.set_allowed_origins(list.clone()) {
        Ok(()) => {
            acc.record("security.allowed_origins_changed", who.actor().as_ref(), Some(&conn.address), json!({ "count": list.len() }));
            no_store(Json(json!({ "public_origins": Vec::<String>::new(), "allowed_origins": list })).into_response())
        }
        Err(e) => save_failed(e),
    }
}

/// `GET /api/audit?since=&limit=`: the security log, in the journal's shape.
pub async fn audit_get(State(st): State<AppState>, Query(q): Query<HashMap<String, String>>) -> Response {
    let since = q.get("since").and_then(|v| v.parse().ok()).unwrap_or(0);
    let limit = q.get("limit").and_then(|v| v.parse().ok()).unwrap_or(skyctl_access::audit::DEFAULT_LIMIT);
    let page = st.access.audit.read(since, limit);
    no_store(Json(skyctl_access::audit::page_json(st.engine.journal.box_id(), &page)).into_response())
}

// (last in the file on purpose: the message-key test reads the text after a call that passes a variable key)
/// The message of a password file that cannot be read says how to reset it, which is not the same on Windows.
fn locked_key() -> &'static str { if cfg!(windows) { "error.access.locked_windows" } else if cfg!(all(target_os = "macos", not(test))) { "error.access.locked_macos" } else { "error.access.locked" } }

pub(crate) fn deny(status: StatusCode, key: &str, params: &[(&str, String)]) -> Response {
    let text = crate::msg::keyed(key, params);
    (status, Json(error_body(&text))).into_response()
}
