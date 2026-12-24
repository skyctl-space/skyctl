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
            Unavailable::NoHelper => "error.wifi.no_helper",
            Unavailable::NoRunDir => "error.wifi.no_run_dir",
        }
    }
}

/// Where the box's Wi-Fi is, for the status (`status.wifi`) and for the status bar: read from the helper's own state files, never from a command.
/// Absent from the status on a box where Wi-Fi control is not available.
#[derive(Clone, Debug, PartialEq, Serialize, schemars::JsonSchema)]
pub struct WifiStatus {
    /// What the person chose: `client`, `hotspot`, `both` or `off`.
    pub mode: String,
    /// The base station the box is set to join (its saved name), if any.
    pub ssid: Option<String>,
    /// The name of the hotspot that is made, if any.
    pub hotspot_ssid: Option<String>,
    /// The hotspot while it runs.
    pub hotspot: Option<HotspotRun>,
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
        Err(HelperFail::new("helper_unavailable", "this box has no Wi-Fi helper"))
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

/// Puts the Wi-Fi into a status (the HTTP side's, like the access state).
pub fn stamp(s: &mut crate::status::Status, w: &Wifi) {
    s.wifi = w.status_view();
}
