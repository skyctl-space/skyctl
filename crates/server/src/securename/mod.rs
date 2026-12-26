//! The Secure address, the box's side (ADR 0085, the design in docs/project/secure-address.md, slice H2): a publicly trusted certificate for a name
//! `<id>.<zone>` that the project's relay points at the box's private address, so a phone opens `https://<name>` with nothing installed.
//!
//! What this module does, and does not:
//! * makes the box's keys here (the relay-signing key, the ACME account key, the certificate's key) and never lets one leave: they are in `store.rs`,
//!   0600, and in no status, answer, audit record, journal line or log (`tests.rs` looks);
//! * tells the relay the box's private IPv4 address (`relay.rs`, signed requests, `proto.rs`) and gets a wildcard certificate by DNS-01 (`acme.rs`);
//! * runs as a small state machine ([`State`]) in one task: nothing at all is sent anywhere until the person turned it on, it never blocks the start,
//!   a failure backs off (5 minutes, then three times longer each time, 6 hours at most, remembered over a restart), and a certificate is renewed when
//!   less than the larger of a third of its life and 14 days is left (so the 47-day certificates of 2029 are renewed at 31 days, not at the end);
//! * refuses to order or renew while the clock cannot be trusted (ADR 0023: no real-time clock on a Pi; a certificate order and a signed request carry a time);
//! * does NOT listen itself: the TLS listener is `tls.rs` (slice H3), next to the plain http listeners, which it never replaces. It reads the certificate
//!   through [`SecureName::certificate`] and [`SecureName::subscribe`] and reports the port it holds back through [`SecureName::set_https_port`].
//! * notices a new private address by looking again every `Config::poll` (60 s) and tells the relay when it changed; see `docs/project/secure-address.md`
//!   ("When the address changes") for what that means for a phone that already cached the old answer.
//!
//! The routes are in `routes.rs` (`GET`/`PUT /api/secure-address`, `POST /api/secure-address/issue` and `/forget`; every change is Admin only, tag
//! `security`, and audited).

pub mod acme;
pub mod dns;
pub mod proto;
pub mod relay;
pub mod routes;
pub mod store;
pub mod tls;
#[cfg(test)]
mod fakes;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tls_tests;

use crate::journal::Journal;
use serde::Serialize;
use serde_json::{json, Value};
use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use store::{CertFiles, Persisted, Store};

/// The relay's address (a working name until the relay is deployed: ADR 0085, open question O1). `SKYCTL_SECURE_RELAY_URL` replaces it (a test, a relay
/// run by hand); only an https address, or an http one on this machine, is ever used.
pub const DEFAULT_RELAY_URL: &str = "https://relay.skyctl.link";

/// The one zone the box's names live in. The default relay may name no other (`relay::valid_name`); the page's policy (`csp_origin`) and the helper's
/// own-names list (`wifi-helper`, `OWN_ZONE`, a crate of its own) pin it too. A relay named by `SKYCTL_SECURE_RELAY_URL` (a test, a relay run by hand)
/// may use its own zone.
pub const DEFAULT_ZONE: &str = "skyctl.link";

/// When to renew: the remaining life under which a new certificate is ordered. The larger of a third of the certificate's life and 14 days.
pub fn renew_before_secs(not_before: i64, not_after: i64) -> i64 {
    ((not_after - not_before) / 3).max(14 * 86400)
}

pub fn renewal_due(not_before: i64, not_after: i64, now: i64) -> bool {
    not_after - now < renew_before_secs(not_before, not_after)
}

/// How many propagation timeouts in a row are retried after the short fixed wait before the back-off ladder takes over.
pub const PROPAGATION_SHORT_RETRIES: u32 = 3;

/// The longest the box waits for a rate limit (Let's Encrypt's windows are a week at most), and the shortest.
pub const RATE_LIMIT_MAX_WAIT: i64 = 7 * 86_400;
pub const RATE_LIMIT_MIN_WAIT: i64 = 300;
const RATE_LIMITED_KEY: &str = "error.secure_address.acme_rate_limited";

/// Seconds to wait after the `failures`th failure in a row.
pub fn backoff_secs(failures: u32, base: i64) -> i64 {
    let n = failures.saturating_sub(1).min(6);
    (base * 3i64.pow(n)).min(6 * 3600)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Off,
    Registering,
    WaitingForClock,
    Ordering,
    Issued,
    Renewing,
    Error,
    /// Let's Encrypt's weekly limit was reached: the computer waits for it to reset (`retry_at`), it does not hammer.
    RateLimited,
}

/// What the person and the page see (`status.secure_address`; absent while it is off and was never turned on). No key, no token, no address, no challenge.
#[derive(Clone, Debug, PartialEq, Serialize, schemars::JsonSchema)]
pub struct SecureAddressStatus {
    pub enabled: bool,
    pub state: State,
    /// The name the relay gave the computer, once registered.
    pub name: Option<String>,
    /// When the certificate in use ends (UTC, RFC 3339); absent without one.
    pub expires: Option<String>,
    /// Let's Encrypt production (a certificate the browsers trust). False: staging, which no browser trusts.
    pub production: bool,
    /// The last failure (or what is waited for): a message key and its English text.
    pub last_error: Option<MsgRef>,
    /// The port the computer serves `https://<name>` on while it holds a valid certificate for the name (443, or 8443 when 443 is not free); absent when it does not
    /// listen (no certificate, an expired one, one that does not match the name, or no port could be bound).
    pub https_port: Option<u16>,
    /// While `state` is `rate_limited`: when the computer tries again by itself (UTC, RFC 3339), the authority's own time when it named one.
    pub retry_at: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, schemars::JsonSchema)]
pub struct MsgRef {
    pub key: String,
    pub text: String,
}

fn msg_ref(key: &str) -> MsgRef {
    MsgRef { key: key.to_string(), text: crate::msg::render(key, &[]) }
}

/// What the box says about itself that the state machine needs. Blocking calls: the machine runs them on the blocking pool.
pub trait Host: Send + Sync + 'static {
    /// Unix seconds.
    fn now(&self) -> i64;
    /// May the time be believed (ADR 0023): a time server set it, or it is a clock that kept running.
    fn clock_trusted(&self) -> bool;
    /// The private IPv4 address of the interface the person reaches the box on (not the hotspot's, whose names the box's own DNS answers).
    fn private_ipv4(&self) -> Option<Ipv4Addr>;
    /// Tells the hotspot's DNS which of the box's own names to answer (ADR 0085, H4): the box's name while the Secure address is on, none otherwise.
    /// Blocking. The default does nothing (a box with no Wi-Fi helper, the tests).
    fn publish_own_names(&self, _names: &[String]) -> Result<(), String> {
        Ok(())
    }
}

/// The real box: its clock, and its addresses from the same read as `GET /api/network` (no MAC address is read).
pub struct SystemHost {
    pub wifi: Arc<crate::wifi::Wifi>,
}

impl Host for SystemHost {
    fn now(&self) -> i64 {
        chrono::Utc::now().timestamp()
    }

    fn clock_trusted(&self) -> bool {
        crate::runrec::boot_now().ntp_synced
    }

    fn private_ipv4(&self) -> Option<Ipv4Addr> {
        let net = self.wifi.network().or_else(|| if cfg!(target_os = "linux") { Some(crate::wifi::netinfo::collect(&crate::wifi::netinfo::System::new())) } else { None })?;
        pick_private_ipv4(&net)
    }

    fn publish_own_names(&self, names: &[String]) -> Result<(), String> {
        // an absent helper (no hotspot on this box) is not a failure worth retrying
        if self.wifi.unavailable().is_some() {
            return Ok(());
        }
        self.wifi.call("own-names", json!({ "names": names })).map(|_| ()).map_err(|f| f.code)
    }
}

pub fn is_private_v4(a: Ipv4Addr) -> bool {
    a.is_private()
}

/// The address to publish from a `GET /api/network` answer: an interface that is up and is not the hotspot, the one of the default route first, then
/// Ethernet before Wi-Fi; only 10/8, 172.16/12 and 192.168/16 (a tailnet's 100.64/10 or a link-local address is not a home network).
pub fn pick_private_ipv4(net: &Value) -> Option<Ipv4Addr> {
    let default_if = net.pointer("/default_route/interface").and_then(Value::as_str);
    let mut best: Option<(u8, Ipv4Addr)> = None;
    for i in net.get("interfaces")?.as_array()? {
        let kind = i.get("kind").and_then(Value::as_str).unwrap_or("");
        if i.get("up").and_then(Value::as_bool) != Some(true) || kind == "hotspot" || kind == "virtual" {
            continue;
        }
        let name = i.get("name").and_then(Value::as_str).unwrap_or("");
        for a in i.get("addresses").and_then(Value::as_array).into_iter().flatten() {
            let Some(ip) = a.get("address").and_then(Value::as_str).and_then(|s| s.parse::<Ipv4Addr>().ok()).filter(|ip| is_private_v4(*ip)) else { continue };
            let rank = if Some(name) == default_if { 0 } else if kind == "ethernet" { 1 } else if kind == "wifi" { 2 } else { 3 };
            if best.is_none_or(|(r, _)| rank < r) {
                best = Some((rank, ip));
            }
        }
    }
    best.map(|(_, ip)| ip)
}

#[derive(Clone)]
pub struct Config {
    pub relay_url: String,
    /// A directory address of an ACME server in place of Let's Encrypt's (`SKYCTL_SECURE_ACME_URL`; the tests, Pebble).
    pub acme_url: Option<String>,
    /// How often a healthy box looks at its address and its certificate.
    pub poll: Duration,
    /// How long to wait for a clock that cannot be trusted yet.
    pub clock_wait: Duration,
    /// The first back-off after a failure, in seconds.
    pub backoff_base: i64,
    /// The address is told again after this many seconds even if it did not change (a relay that forgot it).
    pub resend_after: i64,
    /// Where the published challenge values are looked up before the order is marked ready (the tests give a fake resolver).
    pub dns: Arc<dyn dns::DnsProbe>,
    pub dns_waits: dns::Waits,
    /// The wait after a propagation timeout, in seconds (not the back-off ladder: nothing was refused).
    pub propagation_retry: i64,
}

impl Default for Config {
    fn default() -> Self {
        Config { relay_url: DEFAULT_RELAY_URL.to_string(), acme_url: None, poll: Duration::from_secs(60), clock_wait: Duration::from_secs(30), backoff_base: 300, resend_after: 12 * 3600, dns: Arc::new(dns::DohProbe), dns_waits: dns::Waits::default(), propagation_retry: 120 }
    }
}

impl Config {
    pub fn from_env() -> Config {
        let mut c = Config::default();
        if let Ok(u) = std::env::var("SKYCTL_SECURE_RELAY_URL") {
            if relay::url_allowed(&u) {
                c.relay_url = u;
            } else {
                log::warn!("SKYCTL_SECURE_RELAY_URL is ignored: a relay address must be https");
            }
        }
        if let Ok(u) = std::env::var("SKYCTL_SECURE_ACME_URL") {
            if relay::url_allowed(&u) {
                c.acme_url = Some(u);
            } else {
                log::warn!("SKYCTL_SECURE_ACME_URL is ignored: an ACME address must be https");
            }
        }
        c
    }
}

struct Live {
    state: State,
    name: Option<String>,
    cert: Option<CertFiles>,
    last_error: Option<MsgRef>,
    last_forced: i64,
    /// When the next try is due while rate limited (Unix seconds).
    retry_at: Option<i64>,
}

struct Inner {
    store: Option<Store>,
    host: Arc<dyn Host>,
    journal: Option<Arc<Journal>>,
    cfg: Config,
    live: Mutex<Live>,
    /// One step, one forget at a time.
    busy: tokio::sync::Mutex<()>,
    wake: tokio::sync::Notify,
    force: AtomicBool,
    cert_tx: tokio::sync::watch::Sender<u64>,
    /// The port the TLS listener holds right now (`tls.rs` sets it).
    https_port: Mutex<Option<u16>>,
    /// The names the hotspot's DNS was last told (none at the start: a box that never had the Secure address sends nothing).
    own_names_sent: Mutex<Vec<String>>,
}

/// The handle every part of the server holds. The default has no folder: it is off, answers "not available here" and never does anything.
#[derive(Clone)]
pub struct SecureName {
    inner: Arc<Inner>,
}

impl Default for SecureName {
    fn default() -> Self {
        SecureName::build(None, Arc::new(NoHost), None, Config::default())
    }
}

struct NoHost;

impl Host for NoHost {
    fn now(&self) -> i64 {
        chrono::Utc::now().timestamp()
    }
    fn clock_trusted(&self) -> bool {
        false
    }
    fn private_ipv4(&self) -> Option<Ipv4Addr> {
        None
    }
}

/// A refusal of a route: the status, the key.
#[derive(Debug, PartialEq)]
pub struct Refuse(pub u16, pub &'static str);

impl SecureName {
    fn build(store: Option<Store>, host: Arc<dyn Host>, journal: Option<Arc<Journal>>, cfg: Config) -> SecureName {
        let (enabled, name, cert, error_key) = match &store {
            Some(s) => {
                let st = s.settings();
                let p = s.persisted();
                (st.enabled, p.name, s.current(st.production), p.last_error_key)
            }
            None => (false, None, None, None),
        };
        let now = host.now();
        let cert = cert.filter(|c| c.not_after > now);
        let limited = error_key.as_deref() == Some(RATE_LIMITED_KEY);
        let retry_at = if limited { store.as_ref().and_then(|s| s.persisted().next_attempt) } else { None };
        let state = if !enabled { State::Off } else if cert.is_some() && error_key.is_none() { State::Issued } else if limited { State::RateLimited } else if error_key.is_some() { State::Error } else { State::Registering };
        let live = Live { state, name, cert, last_error: error_key.map(|k| msg_ref(&k)), last_forced: 0, retry_at };
        SecureName { inner: Arc::new(Inner { store, host, journal, cfg, live: Mutex::new(live), busy: tokio::sync::Mutex::new(()), wake: tokio::sync::Notify::new(), force: AtomicBool::new(false), cert_tx: tokio::sync::watch::channel(0).0, https_port: Mutex::new(None), own_names_sent: Mutex::new(Vec::new()) }) }
    }

    /// The real one: its folder is `<state dir>/secure-address/`. Reads the files and nothing else; no network until [`SecureName::spawn`] finds it turned on.
    pub fn open(state_dir: &std::path::Path, host: Arc<dyn Host>, journal: Option<Arc<Journal>>, cfg: Config) -> SecureName {
        match Store::open(state_dir) {
            Ok(s) => SecureName::build(Some(s), host, journal, cfg),
            Err(e) => {
                log::warn!("secure address: its folder cannot be made ({e}): it is not available");
                SecureName::build(None, host, journal, cfg)
            }
        }
    }

    pub fn available(&self) -> bool {
        self.inner.store.is_some()
    }

    fn settings(&self) -> store::Settings {
        self.inner.store.as_ref().map(Store::settings).unwrap_or_default()
    }

    /// `status.secure_address`: absent while it is off and nothing was ever made.
    pub fn status(&self) -> Option<SecureAddressStatus> {
        let s = self.settings();
        let l = self.inner.live.lock().ok()?;
        if !s.enabled && l.name.is_none() && l.cert.is_none() {
            return None;
        }
        Some(SecureAddressStatus {
            enabled: s.enabled,
            state: l.state,
            name: l.name.clone(),
            expires: l.cert.as_ref().and_then(|c| chrono::DateTime::from_timestamp(c.not_after, 0)).map(|d| d.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)),
            production: s.production,
            last_error: l.last_error.clone(),
            https_port: self.https_port(),
            retry_at: if l.state == State::RateLimited { l.retry_at.and_then(|t| chrono::DateTime::from_timestamp(t, 0)).map(|d| d.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)) } else { None },
        })
    }

    /// The port of the TLS listener while it serves (`None`: it does not).
    pub fn https_port(&self) -> Option<u16> {
        self.inner.https_port.lock().ok().and_then(|g| *g)
    }

    pub fn set_https_port(&self, port: Option<u16>) {
        if let Ok(mut g) = self.inner.https_port.lock() {
            *g = port;
        }
    }

    /// The name the relay gave the box (`<id>.<zone>`), once registered.
    pub fn name(&self) -> Option<String> {
        self.name_now()
    }

    /// The one origin the page's policy may fetch (`connect-src`, `webheaders.rs`): this box's own `https://<id>.skyctl.link[:<port>]`, and only
    /// while the feature is on (registered, ordering, issued or renewing) and the TLS listener's port is known. Nothing otherwise; a name that is
    /// not a plain host name in `skyctl.link` is never put in a header.
    pub fn csp_origin(&self) -> Option<String> {
        let port = self.https_port()?;
        let l = self.inner.live.lock().ok()?;
        if matches!(l.state, State::Off | State::Registering | State::WaitingForClock) {
            return None;
        }
        let name = l.name.as_deref()?;
        let ok = name.strip_suffix(DEFAULT_ZONE).is_some_and(|b| b.len() > 1 && b.ends_with('.')) && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'.');
        if !ok {
            return None;
        }
        Some(if port == 443 { format!("https://{name}") } else { format!("https://{name}:{port}") })
    }

    /// For a test of another module: a name and a port as if registered and issued.
    #[cfg(test)]
    pub fn set_test_name(&self, name: Option<&str>, port: Option<u16>) {
        if let Ok(mut l) = self.inner.live.lock() {
            l.name = name.map(String::from);
            l.state = if name.is_some() { State::Issued } else { State::Off };
        }
        self.set_https_port(port);
    }

    /// Unix seconds by the box's clock (the one that decides whether a certificate has ended).
    pub fn now(&self) -> i64 {
        self.inner.host.now()
    }

    /// The certificate in use (its files), for the TLS listener of slice H3. `None` without one, or when it has ended.
    pub fn certificate(&self) -> Option<CertFiles> {
        let s = self.settings();
        if !s.enabled {
            return None;
        }
        self.inner.live.lock().ok()?.cert.clone().filter(|c| c.not_after > self.inner.host.now())
    }

    /// A receiver that changes whenever a new certificate was put in use: the listener reloads it then.
    pub fn subscribe(&self) -> tokio::sync::watch::Receiver<u64> {
        self.inner.cert_tx.subscribe()
    }

    /// The answer of `GET /api/secure-address`: the status and what an Admin may also see (the names it would use, how renewal is decided).
    pub fn view(&self) -> Value {
        let s = self.settings();
        let st = self.status();
        let l = self.inner.live.lock().ok();
        let cert = l.as_ref().and_then(|l| l.cert.clone());
        json!({
            "available": self.available(),
            "enabled": s.enabled,
            "production": s.production,
            "state": st.as_ref().map_or(State::Off, |x| x.state),
            "name": st.as_ref().and_then(|x| x.name.clone()),
            "names": cert.as_ref().map(|c| c.names.clone()).unwrap_or_default(),
            "expires": st.as_ref().and_then(|x| x.expires.clone()),
            "renew_before_days": cert.as_ref().map(|c| renew_before_secs(c.not_before, c.not_after) / 86400),
            "https": { "listening": self.https_port().is_some(), "port": self.https_port() },
            "retry_at": st.as_ref().and_then(|x| x.retry_at.clone()),
            "last_error": st.and_then(|x| x.last_error),
            "relay": self.inner.cfg.relay_url,
        })
    }

    pub fn set(&self, enabled: Option<bool>, production: Option<bool>) -> Result<store::Settings, Refuse> {
        let store = self.inner.store.as_ref().ok_or(Refuse(503, "error.secure_address.not_here"))?;
        let mut s = store.settings();
        if let Some(e) = enabled {
            s.enabled = e;
        }
        if let Some(p) = production {
            s.production = p;
        }
        store.set_settings(&s).map_err(|_| Refuse(500, "error.secure_address.store_failed"))?;
        if enabled == Some(true) || production.is_some() {
            // turning it on, or changing the environment, is a new start: an old failure's waiting time does not apply
            let mut p = store.persisted();
            p.failures = 0;
            p.next_attempt = None;
            p.last_error_key = None;
            let _ = store.set_persisted(&p);
        }
        // the certificate in use is the one of the chosen environment
        if let Ok(mut l) = self.inner.live.lock() {
            let now = self.inner.host.now();
            l.cert = store.current(s.production).filter(|c| c.not_after > now);
            l.state = if !s.enabled { State::Off } else if l.cert.is_some() { State::Issued } else { State::Registering };
            if !s.enabled {
                l.last_error = None;
            }
        }
        self.inner.cert_tx.send_modify(|g| *g += 1);
        self.inner.wake.notify_one();
        Ok(s)
    }

    /// "Issue now": the next step orders a certificate at once, whatever the back-off and whatever is in use. At most one every ten minutes.
    pub fn issue_now(&self) -> Result<(), Refuse> {
        if self.inner.store.is_none() {
            return Err(Refuse(503, "error.secure_address.not_here"));
        }
        if !self.settings().enabled {
            return Err(Refuse(409, "error.secure_address.off"));
        }
        let now = self.inner.host.now();
        let mut l = self.inner.live.lock().map_err(|_| Refuse(500, "error.secure_address.store_failed"))?;
        // a rate limit is not asked again before its time: the authority counts every try
        if l.state == State::RateLimited && l.retry_at.is_some_and(|t| t > now) {
            return Err(Refuse(409, "error.secure_address.rate_limit_wait"));
        }
        if now - l.last_forced < 600 {
            return Err(Refuse(409, "error.secure_address.too_soon"));
        }
        l.last_forced = now;
        drop(l);
        self.inner.force.store(true, Ordering::SeqCst);
        self.inner.wake.notify_one();
        Ok(())
    }

    /// Forget: turns it off, tells the relay to forget the box (best effort, 10 s), removes every key, account and certificate. Settings stay (off).
    /// Answers whether the relay was told.
    pub async fn forget(&self) -> Result<bool, Refuse> {
        let store = self.inner.store.as_ref().ok_or(Refuse(503, "error.secure_address.not_here"))?;
        let _g = self.inner.busy.lock().await;
        let mut s = store.settings();
        let was_on = s.enabled;
        s.enabled = false;
        store.set_settings(&s).map_err(|_| Refuse(500, "error.secure_address.store_failed"))?;
        let mut told = false;
        let p = store.persisted();
        if p.id.is_some() && (was_on || p.challenge_pending) {
            // only a box that was registered and can be believed about the time tells the relay; the clock is not asked for the sake of this alone
            if let (Ok(key), Ok(relay)) = (store.relay_key(), relay::Relay::new(&self.inner.cfg.relay_url)) {
                if self.host_trusted().await {
                    let now = self.inner.host.now();
                    told = relay.forget(&key, p.id.as_deref().unwrap_or(""), now).await.is_ok();
                }
            }
        }
        store.forget().map_err(|_| Refuse(500, "error.secure_address.store_failed"))?;
        if let Ok(mut l) = self.inner.live.lock() {
            *l = Live { state: State::Off, name: None, cert: None, last_error: None, last_forced: 0, retry_at: None };
        }
        self.inner.cert_tx.send_modify(|g| *g += 1);
        self.journal("secure_address_forgotten", json!({ "relay_told": told }));
        drop(_g);
        self.sync_own_names().await;
        Ok(told)
    }

    /// The names the hotspot's DNS should answer now: the box's own name while the Secure address is on and registered, none otherwise.
    fn wanted_own_names(&self) -> Vec<String> {
        if !self.settings().enabled {
            return Vec::new();
        }
        self.name_now().into_iter().collect()
    }

    /// Tells the hotspot's DNS (through the Wi-Fi helper) when the wanted names changed. A failure is logged and tried again on the next pass.
    pub(crate) async fn sync_own_names(&self) {
        let wanted = self.wanted_own_names();
        if self.inner.own_names_sent.lock().map(|g| *g == wanted).unwrap_or(true) {
            return;
        }
        let host = self.inner.host.clone();
        let w = wanted.clone();
        match tokio::task::spawn_blocking(move || host.publish_own_names(&w)).await {
            Ok(Ok(())) => {
                if let Ok(mut g) = self.inner.own_names_sent.lock() {
                    *g = wanted;
                }
            }
            Ok(Err(code)) => log::warn!("secure address: the hotspot's DNS was not told the box's name ({code}); it is tried again later"),
            Err(_) => {}
        }
    }

    async fn host_trusted(&self) -> bool {
        let h = self.inner.host.clone();
        tokio::task::spawn_blocking(move || h.clock_trusted()).await.unwrap_or(false)
    }

    fn journal(&self, event: &str, detail: Value) {
        if let Some(j) = &self.inner.journal {
            j.append(json!({ "t": chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true), "event": event, "detail": detail }));
        }
    }

    fn set_state(&self, state: State, error: Option<&str>) {
        let changed = {
            let Ok(mut l) = self.inner.live.lock() else { return };
            let new_err = error.map(msg_ref);
            let changed = l.state != state || l.last_error.as_ref().map(|e| &e.key) != new_err.as_ref().map(|e| &e.key);
            l.state = state;
            l.last_error = new_err;
            if state != State::RateLimited {
                l.retry_at = None;
            }
            changed
        };
        if changed {
            let event = if state == State::Error { "secure_address_failed" } else { "secure_address_state" };
            self.journal(event, json!({ "state": state, "reason": error }));
        }
    }

    fn name_now(&self) -> Option<String> {
        self.inner.live.lock().ok().and_then(|l| l.name.clone())
    }

    /// The task that does the work. Waits (with no network use) while it is off. Never ends.
    pub fn spawn(&self) -> tokio::task::JoinHandle<()> {
        let me = self.clone();
        tokio::spawn(async move {
            loop {
                let wait = me.step().await;
                me.sync_own_names().await;
                tokio::select! {
                    _ = tokio::time::sleep(wait) => {}
                    _ = me.inner.wake.notified() => {}
                }
            }
        })
    }

    /// A failure of the relay: its `Retry-After` is a floor for the wait, and a refusal the protocol says not to retry waits the longest time.
    fn fail_relay(&self, p: &mut Persisted, e: &relay::RelayError, now: i64) -> Duration {
        let (key, code) = (e.key(), e.code());
        // the relay does not know this box any more (its record was removed, or it cleaned up a box it had not heard from): the id, the name and the
        // address are forgotten and the next step registers again with the same key. The name may change, so the certificate is ordered again. This is
        // the ordinary back-off ladder, never the six hours of a refusal that cannot change.
        if e.unknown_box() && p.id.is_some() {
            log::warn!("secure address: the relay does not know this box any more; registering again");
            p.id = None;
            p.name = None;
            p.address = None;
            p.address_sent_at = None;
            p.challenge_pending = false;
            if let Ok(mut l) = self.inner.live.lock() {
                l.name = None;
            }
            self.journal("secure_address_reregistering", json!({}));
            return self.fail_with(p, key, &code, now, None, false);
        }
        self.fail_with(p, key, &code, now, e.retry_after().map(|s| s as i64), e.permanent())
    }

    fn fail(&self, p: &mut Persisted, key: &str, code: &str, now: i64) -> Duration {
        self.fail_with(p, key, code, now, None, false)
    }

    /// A failure that is not the authority's refusal (the values were not yet in public DNS): a short fixed wait, and the back-off ladder is not
    /// climbed, for the first `PROPAGATION_SHORT_RETRIES` in a row. A network that never lets the values through (DNS-over-HTTPS blocked) would
    /// otherwise make the relay do a full order every few minutes for ever; after those it waits as any other failure does.
    fn fail_fixed(&self, p: &mut Persisted, key: &str, code: &str, now: i64, wait: i64) -> Duration {
        p.propagation_failures += 1;
        if p.propagation_failures > PROPAGATION_SHORT_RETRIES {
            return self.fail_with(p, key, code, now, None, false);
        }
        p.next_attempt = Some(now + wait);
        p.last_error_key = Some(key.to_string());
        if let Some(s) = &self.inner.store {
            let _ = s.set_persisted(p);
        }
        log::warn!("secure address: {key} ({code}); the next try is in {wait} s");
        self.set_state(State::Error, Some(key));
        self.journal("secure_address_failed", json!({ "reason": key, "code": code, "retry_in_s": wait }));
        Duration::from_secs(wait.max(1) as u64)
    }

    /// The authority's rate limit: the box waits for the time it named (or the next rung of the ladder when it named none), at least five minutes and at
    /// most a week, and does not climb the propagation counter. The wait is kept over a restart; "Try again now" is refused until it is over.
    fn fail_rate_limited(&self, p: &mut Persisted, retry_at: Option<i64>, now: i64) -> Duration {
        let wait = match retry_at {
            Some(t) => (t - now).clamp(RATE_LIMIT_MIN_WAIT.min(self.inner.cfg.backoff_base), RATE_LIMIT_MAX_WAIT),
            None => {
                p.failures += 1;
                backoff_secs(p.failures, self.inner.cfg.backoff_base)
            }
        };
        p.next_attempt = Some(now + wait);
        p.last_error_key = Some(RATE_LIMITED_KEY.to_string());
        if let Some(s) = &self.inner.store {
            let _ = s.set_persisted(p);
        }
        if let Ok(mut l) = self.inner.live.lock() {
            l.retry_at = Some(now + wait);
        }
        let when = chrono::DateTime::from_timestamp(now + wait, 0).map(|d| d.format("%Y-%m-%d %H:%M UTC").to_string()).unwrap_or_default();
        log::warn!("{}", crate::msg::keyed("notice.secure_address_rate_limited", &[("when", when.clone())]));
        self.set_state(State::RateLimited, Some(RATE_LIMITED_KEY));
        self.journal("secure_address_failed", json!({ "reason": RATE_LIMITED_KEY, "code": "rate_limited", "retry_in_s": wait, "server_named_time": retry_at.is_some() }));
        Duration::from_secs(wait.clamp(1, 3600) as u64)
    }

    fn fail_with(&self, p: &mut Persisted, key: &str, code: &str, now: i64, floor: Option<i64>, permanent: bool) -> Duration {
        p.failures += 1;
        let mut wait = backoff_secs(p.failures, self.inner.cfg.backoff_base);
        if permanent {
            wait = 6 * 3600;
        }
        if let Some(f) = floor {
            wait = wait.max(f.min(6 * 3600));
        }
        p.next_attempt = Some(now + wait);
        p.last_error_key = Some(key.to_string());
        if let Some(s) = &self.inner.store {
            let _ = s.set_persisted(p);
        }
        let has_cert = self.inner.live.lock().ok().is_some_and(|l| l.cert.is_some());
        log::warn!("secure address: {key} ({code}); the next try is in {wait} s");
        self.set_state(State::Error, Some(key));
        self.journal("secure_address_failed", json!({ "reason": key, "code": code, "retry_in_s": wait, "certificate_in_use": has_cert }));
        Duration::from_secs(wait.max(1) as u64)
    }

    /// One pass: what is due now, and how long to wait for the next one. Public to the module's tests.
    pub(crate) async fn step(&self) -> Duration {
        let Some(store) = self.inner.store.as_ref() else { return Duration::from_secs(3600) };
        let _g = self.inner.busy.lock().await;
        let settings = store.settings();
        if !settings.enabled {
            if let Ok(mut l) = self.inner.live.lock() {
                l.state = State::Off;
            }
            return Duration::from_secs(3600);
        }
        let cfg = &self.inner.cfg;
        let host = self.inner.host.clone();
        let now = host.now();
        let mut p = store.persisted();
        let forced = self.inner.force.swap(false, Ordering::SeqCst);

        // 0. in the field (the box's own hotspot, no internet): no time server and no home address, but a certificate for the name that is not due. Nothing
        //    needs sending, so it is not a fault: the listener serves, the hotspot's DNS answers the name, and the page offers the address
        let holds = |p: &Persisted| -> bool {
            let Some(name) = p.name.as_deref() else { return false };
            store.current(settings.production).is_some_and(|c| c.not_after > now && c.names.iter().any(|n| n == name) && !renewal_due(c.not_before, c.not_after, now))
        };
        // 1. the clock: a signed request and a certificate order both carry a time
        if !self.host_trusted().await {
            if !forced && holds(&p) {
                self.set_state(State::Issued, None);
                return cfg.clock_wait;
            }
            self.set_state(State::WaitingForClock, Some("error.secure_address.clock"));
            return cfg.clock_wait;
        }
        // 1b. a failure's back-off holds over a restart: no storm of tries (a person's "Issue now" or turning it on again skips it)
        if !forced {
            if let Some(next) = p.next_attempt.filter(|n| *n > now) {
                return Duration::from_secs((next - now).clamp(1, 3600) as u64);
            }
        }
        let key = match store.relay_key() {
            Ok(k) => k,
            Err(e) => {
                log::error!("secure address: {e}");
                return self.fail(&mut p, "error.secure_address.store_failed", "key", now);
            }
        };
        let relay = match relay::Relay::new(&cfg.relay_url) {
            Ok(r) => r,
            Err(e) => {
                log::error!("secure address: {e}");
                return self.fail(&mut p, "error.secure_address.relay_unreachable", "relay_url", now);
            }
        };
        // 2. a challenge a stop cut short is removed first
        if p.challenge_pending && p.id.is_some() {
            match relay.clear_challenge(&key, p.id.as_deref().unwrap_or(""), now).await {
                Ok(()) => {
                    p.challenge_pending = false;
                    let _ = store.set_persisted(&p);
                }
                Err(e) => return self.fail_relay(&mut p, &e, now),
            }
        }
        // 3. registered
        if p.name.is_none() || p.id.is_none() {
            self.set_state(State::Registering, None);
            match relay.register(&key, now).await {
                Ok(r) => {
                    p.id = Some(r.id.clone());
                    p.name = Some(r.name.clone());
                    let _ = store.set_persisted(&p);
                    if let Ok(mut l) = self.inner.live.lock() {
                        l.name = Some(r.name);
                    }
                }
                Err(e) => return self.fail_relay(&mut p, &e, now),
            }
        }
        let name = p.name.clone().unwrap_or_default();
        let id = p.id.clone().unwrap_or_default();
        // 4. the address
        let h2 = host.clone();
        let ip = tokio::task::spawn_blocking(move || h2.private_ipv4()).await.ok().flatten();
        let Some(ip) = ip else {
            if !forced && holds(&p) {
                self.set_state(State::Issued, None);
                return cfg.poll;
            }
            return self.fail(&mut p, "error.secure_address.no_private_address", "no_address", now);
        };
        let ip_text = ip.to_string();
        if p.address.as_deref() != Some(ip_text.as_str()) || p.address_sent_at.is_none_or(|t| now - t >= cfg.resend_after) {
            match relay.put_address(&key, &id, now, ip).await {
                Ok(()) => {
                    p.address = Some(ip_text);
                    p.address_sent_at = Some(now);
                    let _ = store.set_persisted(&p);
                }
                Err(e) => return self.fail_relay(&mut p, &e, now),
            }
        }
        // 5. the certificate
        // a certificate for another name (the relay gave this box a new one after it lost it) is not this box's: it is ordered again
        let cert = store.current(settings.production).filter(|c| c.not_after > now && c.names.iter().any(|n| *n == name));
        if let Ok(mut l) = self.inner.live.lock() {
            l.cert = cert.clone();
        }
        let due = match &cert {
            None => true,
            Some(c) => renewal_due(c.not_before, c.not_after, now),
        };
        if !(due || forced) {
            if p.failures != 0 || p.last_error_key.is_some() || p.next_attempt.is_some() {
                p.failures = 0;
                p.propagation_failures = 0;
                p.next_attempt = None;
                p.last_error_key = None;
                let _ = store.set_persisted(&p);
            }
            self.set_state(State::Issued, None);
            return cfg.poll;
        }
        self.set_state(if cert.is_some() { State::Renewing } else { State::Ordering }, None);
        let directory = acme::directory_url(settings.production, cfg.acme_url.as_deref());
        let clock = host.clone();
        let now_fn = move || clock.now();
        let pend = Mutex::new(p.clone());
        let marker = |on: bool| {
            if let Ok(mut q) = pend.lock() {
                q.challenge_pending = on;
                let _ = store.set_persisted(&q);
            }
        };
        let result = acme::issue(store, settings.production, &directory, &name, &relay, &key, &id, &now_fn, &marker, cfg.dns.as_ref(), cfg.dns_waits).await;
        p = pend.into_inner().unwrap_or(p);
        match result {
            Ok(issued) => match parse_validity(&issued.chain_pem) {
                Some((nb, na)) => match store.install(settings.production, &issued.chain_pem, &issued.key_pem, issued.names, nb, na, now) {
                    Ok(files) => {
                        p.failures = 0;
                        p.propagation_failures = 0;
                        p.next_attempt = None;
                        p.last_error_key = None;
                        let _ = store.set_persisted(&p);
                        if let Ok(mut l) = self.inner.live.lock() {
                            l.cert = Some(files.clone());
                        }
                        self.inner.cert_tx.send_modify(|g| *g += 1);
                        self.set_state(State::Issued, None);
                        self.journal("secure_address_issued", json!({ "production": settings.production, "not_after": na, "renewal": cert.is_some() }));
                        cfg.poll
                    }
                    Err(e) => {
                        log::error!("secure address: the certificate could not be saved: {e}");
                        self.fail(&mut p, "error.secure_address.store_failed", "install", now)
                    }
                },
                None => self.fail(&mut p, "error.secure_address.acme_failed", "unreadable_certificate", now),
            },
            Err(e) => {
                if let acme::AcmeFail::Acme(t) | acme::AcmeFail::Store(t) = &e {
                    log::warn!("secure address: the order failed: {}", t.chars().take(300).collect::<String>());
                }
                if let acme::AcmeFail::Relay(r) = &e {
                    return self.fail_relay(&mut p, r, now);
                }
                if let acme::AcmeFail::RateLimited { retry_at } = &e {
                    return self.fail_rate_limited(&mut p, *retry_at, now);
                }
                if matches!(e, acme::AcmeFail::Propagation) {
                    return self.fail_fixed(&mut p, e.key(), "dns_propagation", now, cfg.propagation_retry);
                }
                let code = if matches!(e, acme::AcmeFail::Store(_)) { "store" } else { "acme" };
                self.fail(&mut p, e.key(), code, now)
            }
        }
    }
}

/// `(not_before, not_after)` of the first certificate of a PEM chain (Unix seconds).
pub fn parse_validity(chain_pem: &str) -> Option<(i64, i64)> {
    let (_, pem) = x509_parser::pem::parse_x509_pem(chain_pem.as_bytes()).ok()?;
    let cert = pem.parse_x509().ok()?;
    let v = cert.validity();
    Some((v.not_before.timestamp(), v.not_after.timestamp()))
}

/// Puts `status.secure_address` on a status (set by the HTTP side, like `status.wifi`).
pub fn stamp(s: &mut crate::status::Status, n: &SecureName) {
    s.secure_address = n.status();
}

#[cfg(test)]
mod unit {
    use super::*;

    #[test]
    fn renewal_is_due_at_two_thirds_of_a_90_day_life_and_at_14_days_for_the_short_ones() {
        let day = 86400;
        // 90 days: renew with fewer than 30 days left
        assert!(!renewal_due(0, 90 * day, 59 * day));
        assert!(renewal_due(0, 90 * day, 61 * day));
        // 47 days: a third is 15.7 days, still more than 14
        assert_eq!(renew_before_secs(0, 47 * day) / day, 15);
        // 20 days: a third is under 14, so 14 days are kept in hand
        assert_eq!(renew_before_secs(0, 20 * day), 14 * day);
        assert!(renewal_due(0, 20 * day, 7 * day));
    }

    #[test]
    fn the_backoff_grows_threefold_and_stops_at_six_hours() {
        assert_eq!(backoff_secs(1, 300), 300);
        assert_eq!(backoff_secs(2, 300), 900);
        assert_eq!(backoff_secs(3, 300), 2700);
        assert_eq!(backoff_secs(4, 300), 8100);
        assert_eq!(backoff_secs(5, 300), 6 * 3600);
        assert_eq!(backoff_secs(50, 300), 6 * 3600);
    }

    #[test]
    fn the_address_is_a_private_one_of_an_interface_that_is_not_the_hotspot() {
        let net = json!({
            "default_route": { "interface": "wlan0" },
            "interfaces": [
                { "name": "ap0", "kind": "hotspot", "up": true, "addresses": [ { "address": "192.168.4.1" } ] },
                { "name": "eth0", "kind": "ethernet", "up": true, "addresses": [ { "address": "169.254.3.3" }, { "address": "10.1.2.3" } ] },
                { "name": "wlan0", "kind": "wifi", "up": true, "addresses": [ { "address": "100.64.1.1" }, { "address": "192.168.1.9" } ] },
                { "name": "wlan1", "kind": "wifi", "up": false, "addresses": [ { "address": "192.168.7.7" } ] }
            ]
        });
        assert_eq!(pick_private_ipv4(&net), Some("192.168.1.9".parse().unwrap()), "the default route's interface first");
        let mut n2 = net.clone();
        n2["default_route"] = Value::Null;
        assert_eq!(pick_private_ipv4(&n2), Some("10.1.2.3".parse().unwrap()), "then Ethernet");
        assert_eq!(pick_private_ipv4(&json!({ "interfaces": [ { "name": "x", "kind": "wifi", "up": true, "addresses": [ { "address": "8.8.8.8" } ] } ] })), None);
    }
}
