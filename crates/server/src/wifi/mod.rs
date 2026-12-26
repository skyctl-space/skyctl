//! The box's Wi-Fi, asked of the root helper (ADR 0081, the design in docs/project/wifi-hotspot-and-client.md).
//!
//! The app never changes the network itself. [`helper::Real`] writes one request file for the helper (`/run/skyctl-wifi/request.json`, a tmpfs folder that
//! belongs to the service account), starts `skyctl-wifi@<verb>.service` (the polkit rule of the package lets the account start the app's verbs and nothing
//! else) and reads the answer file. A box without the helper (a Mac, a computer installed without the package) gets [`Unavailable`]: every route answers
//! "not available here" with a reason, and nothing is faked. [`sim::Sim`] is a small in-memory stand-in for the browser tests (`SKYCTL_WIFI_SIM=1`).
//!
//! The rules this module keeps (the routes are in `routes.rs`):
//! - the helper cannot tell who is calling: every change is Admin only (tag `security`, checked by the access layer) and audited here;
//! - changes are refused while a recording runs, except Keep, Go back, Turn off and Extend;
//! - a password goes into the request file and nowhere else: never in a log, a journal event, an audit record, a status or an answer, except the hotspot
//!   password once when the helper made it, and on an explicit, audited Admin `reveal` (both answered `no-store` and never kept for an idempotent replay);
//! - the request file is removed after every call, whatever happened.

pub mod helper;
pub mod netinfo;
pub mod read;
pub mod routes;
pub mod winnet;
pub mod sim;
#[cfg(all(test, unix))] // the fake `systemctl` is a shell script
mod tests;

use serde::Serialize;
use serde_json::Value;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// What the helper refused or what went wrong asking it: `code` is the helper's (or ours: `helper_unavailable`, `no_answer`, `timed_out`), `detail` is plain
/// English written by the helper from what it decided (never a value it was given), `field` names the input at fault.
#[derive(Clone, Debug, PartialEq)]
pub struct HelperFail {
    pub code: String,
    pub detail: String,
    pub field: Option<String>,
}

impl HelperFail {
    pub fn new(code: &str, detail: impl Into<String>) -> Self {
        HelperFail { code: code.to_string(), detail: detail.into(), field: None }
    }
}

/// Why Wi-Fi control is not offered on this box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unavailable {
    /// The helper is not installed (a computer that does not run the package, or a Mac).
    NoHelper,
    /// The helper is there but its request folder is not (the package's `tmpfiles.d` line did not run).
    NoRunDir,
}

impl Unavailable {
    pub fn key(self) -> &'static str {
        match self {
            // Windows has its own settings for the network; there is nothing to install there
            Unavailable::NoHelper if cfg!(windows) => "error.wifi.windows",
            Unavailable::NoHelper if cfg!(target_os = "macos") => "error.wifi.macos",
            Unavailable::NoHelper => "error.wifi.no_helper",
            Unavailable::NoRunDir => "error.wifi.no_run_dir",
        }
    }
}

/// Where the computer's Wi-Fi is, for the status (`status.wifi`) and for the status bar: read from the helper's own state files, never from a command.
/// Absent from the status on a computer where Wi-Fi control is not available.
#[derive(Clone, Debug, PartialEq, Serialize, schemars::JsonSchema)]
pub struct WifiStatus {
    /// What the person chose: `client`, `hotspot`, `both` or `off`.
    pub mode: String,
    /// The base station the computer is set to join (its saved name), if any.
    pub ssid: Option<String>,
    /// The name of the hotspot that is made, if any.
    pub hotspot_ssid: Option<String>,
    /// The hotspot while it runs.
    pub hotspot: Option<HotspotRun>,
    /// A dual-mode hotspot that is off for now and comes back by itself (the network is where it cannot be).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hotspot_waiting: Option<HotspotWaiting>,
    /// A change waiting for Keep: it goes back by itself when the seconds run out (or at a reboot).
    pub trial: Option<Trial>,
    /// How the last change ended.
    pub last: Option<Last>,
}

#[derive(Clone, Debug, PartialEq, Serialize, schemars::JsonSchema)]
pub struct HotspotRun {
    /// It is the rescue hotspot (no connection was up after boot), not one the person asked for.
    pub rescue: bool,
    /// Seconds until it turns itself off; `null` when it runs until turned off.
    pub seconds_left: Option<u64>,
    /// Dual mode: the channel it is on (the network's).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channel: Option<u32>,
    /// How many times it was moved to another channel since it started.
    #[serde(skip_serializing_if = "never")]
    pub rechannelled: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, schemars::JsonSchema)]
pub struct HotspotWaiting {
    /// `channel` (no hotspot is allowed there), `failed` (the radio would not start it), `client` (the network was lost: the radio is left to it).
    pub reason: String,
    pub channel: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, schemars::JsonSchema)]
pub struct Trial {
    pub id: String,
    pub seconds_left: u64,
    pub summary: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, schemars::JsonSchema)]
pub struct Last {
    /// `kept` or `reverted`.
    pub kind: String,
    /// `person`, `timer`, `boot`.
    pub by: String,
}

/// A way to reach the helper (or to pretend, or to say there is none).
pub trait Backend: Send + Sync {
    fn name(&self) -> &'static str;
    /// `None` when Wi-Fi control can be used now.
    fn unavailable(&self) -> Option<Unavailable>;
    /// Runs one verb with the fields of its request (an object, without `v` and `verb`) and returns the helper's answer (`ok: true`).
    /// Blocking: the routes call it from a blocking task.
    fn call(&self, verb: &str, body: Value) -> Result<Value, HelperFail>;
    /// The status field, read without asking the helper.
    fn view(&self) -> Option<WifiStatus>;
}

/// No helper here.
pub struct Absent(pub Unavailable);

impl Backend for Absent {
    fn name(&self) -> &'static str {
        "none"
    }
    fn unavailable(&self) -> Option<Unavailable> {
        Some(self.0)
    }
    fn call(&self, _verb: &str, _body: Value) -> Result<Value, HelperFail> {
        Err(HelperFail::new("helper_unavailable", "this computer has no Wi-Fi helper"))
    }
    fn view(&self) -> Option<WifiStatus> {
        None
    }
}

const VIEW_FRESH: Duration = Duration::from_millis(1000);
const READ_FRESH: Duration = Duration::from_secs(3);

pub struct Wifi {
    backend: Box<dyn Backend>,
    view: Mutex<Option<(Instant, Option<WifiStatus>)>>,
    read: Mutex<Option<(Instant, Value)>>,
    net: Mutex<Option<(Instant, Value)>>,
}

impl Default for Wifi {
    /// Nothing is read from the machine: no helper (what the tests and a plain `Options::default()` have).
    fn default() -> Self {
        Wifi::new(Box::new(Absent(Unavailable::NoHelper)))
    }
}

impl Wifi {
    pub fn new(backend: Box<dyn Backend>) -> Wifi {
        Wifi { backend, view: Mutex::new(None), read: Mutex::new(None), net: Mutex::new(None) }
    }

    /// The backend of this machine: the simulator when `SKYCTL_WIFI_SIM=1`, the helper when it is installed, else "not available here".
    pub fn from_env() -> Wifi {
        if std::env::var("SKYCTL_WIFI_SIM").is_ok_and(|v| v == "1" || v.eq_ignore_ascii_case("true")) {
            return Wifi::new(Box::new(sim::Sim::new()));
        }
        Wifi::new(helper::Real::detect())
    }

    pub fn backend_name(&self) -> &'static str {
        self.backend.name()
    }

    pub fn unavailable(&self) -> Option<Unavailable> {
        self.backend.unavailable()
    }

    pub fn call(&self, verb: &str, body: Value) -> Result<Value, HelperFail> {
        let r = self.backend.call(verb, body);
        self.invalidate();
        r
    }

    /// The status field, kept for a second (the status is sent to every client every second).
    pub fn status_view(&self) -> Option<WifiStatus> {
        if self.backend.unavailable().is_some() {
            return None;
        }
        if let Ok(g) = self.view.lock() {
            if let Some((at, v)) = g.as_ref() {
                if at.elapsed() < VIEW_FRESH {
                    return v.clone();
                }
            }
        }
        let v = self.backend.view();
        if let Ok(mut g) = self.view.lock() {
            *g = Some((Instant::now(), v.clone()));
        }
        v
    }

    /// The helper's own `status` answer, kept for three seconds (each one starts a root unit).
    pub fn read_cached(&self, fetch: impl FnOnce() -> Result<Value, HelperFail>) -> Result<Value, HelperFail> {
        if let Ok(g) = self.read.lock() {
            if let Some((at, v)) = g.as_ref() {
                if at.elapsed() < READ_FRESH {
                    return Ok(v.clone());
                }
            }
        }
        let v = fetch()?;
        if let Ok(mut g) = self.read.lock() {
            *g = Some((Instant::now(), v.clone()));
        }
        Ok(v)
    }

    /// The other network interfaces (`GET /api/network`), kept for two seconds: the simulator's fixed set, the machine's own facts when the helper is
    /// installed, `None` where this box cannot say (no helper, or not Linux).
    pub fn network(&self) -> Option<Value> {
        let sim = self.backend.name() == "sim";
        if !sim && self.backend.unavailable().is_some() {
            return None;
        }
        if let Ok(g) = self.net.lock() {
            if let Some((at, v)) = g.as_ref() {
                if at.elapsed() < Duration::from_secs(2) {
                    return Some(v.clone());
                }
            }
        }
        let v = if sim {
            netinfo::sim_answer()
        } else {
            let sys = netinfo::System::new();
            if !netinfo::supported(&sys) {
                return None;
            }
            netinfo::collect(&sys)
        };
        if let Ok(mut g) = self.net.lock() {
            *g = Some((Instant::now(), v.clone()));
        }
        Some(v)
    }

    fn invalidate(&self) {
        if let Ok(mut g) = self.view.lock() {
            *g = None;
        }
        if let Ok(mut g) = self.read.lock() {
            *g = None;
        }
    }
}

fn never(moves: &u32) -> bool {
    *moves == 0
}

/// What a follower's change (dual mode) is, for the journal: the event and its detail.
fn follow_event(before: &WifiStatus, now: &WifiStatus) -> Option<(&'static str, Value)> {
    let channel = now.hotspot.as_ref().and_then(|h| h.channel);
    match (&before.hotspot, &before.hotspot_waiting, &now.hotspot, &now.hotspot_waiting) {
        (Some(a), _, Some(b), _) if b.rechannelled > a.rechannelled => Some(("wifi_ap_rechannelled", serde_json::json!({"from": a.channel, "channel": channel}))),
        (_, None, None, Some(w)) => Some(("wifi_ap_waiting", serde_json::json!({"reason": w.reason, "channel": w.channel}))),
        (None, Some(_), Some(_), None) => Some(("wifi_ap_resumed", serde_json::json!({"channel": channel}))),
        _ => None,
    }
}

/// Writes the hotspot's moves into the event journal (the helper is one-shot and root: it has only its state file and systemd's journal).
pub fn watch(wifi: std::sync::Arc<Wifi>, journal: std::sync::Arc<crate::journal::Journal>) {
    if wifi.unavailable().is_some() {
        return;
    }
    tokio::spawn(async move {
        let mut last: Option<WifiStatus> = None;
        let mut every = tokio::time::interval(Duration::from_secs(5));
        loop {
            every.tick().await;
            let now = wifi.status_view();
            if let (Some(a), Some(b)) = (&last, &now) {
                if let Some((event, detail)) = follow_event(a, b) {
                    journal.append(serde_json::json!({ "t": chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true), "event": event, "detail": detail }));
                }
            }
            last = now;
        }
    });
}

#[cfg(test)]
mod follow_tests {
    use super::*;

    #[test]
    fn a_move_a_wait_and_a_return_are_events() {
        let none = WifiStatus { mode: "both".into(), ssid: None, hotspot_ssid: None, hotspot: None, hotspot_waiting: None, trial: None, last: None };
        let on = |channel, rechannelled| WifiStatus { hotspot: Some(HotspotRun { rescue: false, seconds_left: None, channel: Some(channel), rechannelled }), ..none.clone() };
        let waits = WifiStatus { hotspot_waiting: Some(HotspotWaiting { reason: "channel".into(), channel: Some(60) }), ..none.clone() };
        let name = |a: &WifiStatus, b: &WifiStatus| follow_event(a, b).map(|e| e.0);
        assert_eq!(name(&on(11, 0), &on(157, 1)), Some("wifi_ap_rechannelled"));
        assert_eq!(name(&on(157, 1), &waits), Some("wifi_ap_waiting"));
        assert_eq!(name(&waits, &on(44, 0)), Some("wifi_ap_resumed"));
        assert_eq!(name(&on(44, 0), &on(44, 0)), None);
        assert_eq!(name(&on(44, 0), &none), None, "turned off by the person");
    }
}

/// Puts the Wi-Fi into a status (the HTTP side's, like the access state).
pub fn stamp(s: &mut crate::status::Status, w: &Wifi) {
    s.wifi = w.status_view();
}
