//! A small in-memory Wi-Fi for the browser tests and for working on the page without a Pi (`SKYCTL_WIFI_SIM=1`). It follows the helper's rules in the
//! small: one change waits for Keep at a time and goes back by itself, a hotspot needs a country first and a name and a password, `reveal` shows the
//! password. It changes nothing on the machine. The names and the password it makes up are obviously not real.

use super::{Backend, HelperFail, HotspotRun, Last, Trial, Unavailable, WifiStatus};
use serde_json::{json, Value};
use skyctl_wifi_helper::model::{Plan, StartRule};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// A network name the simulator never joins: Keep says `not_up` until it is forced.
pub const SIM_UNREACHABLE: &str = "Sim Unreachable";
pub const SIM_PASSWORD: &str = "sim-not-a-real-password";

#[derive(Clone, Default)]
struct Cfg {
    mode: String,
    ssid: Option<String>,
    hotspot_ssid: Option<String>,
    hotspot_password: Option<String>,
}

struct Pending {
    id: String,
    deadline: Instant,
    summary: String,
    before: Cfg,
}

struct Inner {
    cfg: Cfg,
    country: Option<String>,
    trial: Option<Pending>,
    hotspot_until: Option<Option<Instant>>,
    last: Option<(String, String)>,
    n: u32,
    /// How long a change waits for Keep.
    window: Duration,
}

pub struct Sim {
    inner: Mutex<Inner>,
}

impl Default for Sim {
    fn default() -> Self {
        Sim::new()
    }
}

fn fail(code: &str, detail: &str) -> HelperFail {
    HelperFail::new(code, detail)
}

impl Sim {
    pub fn new() -> Sim {
        Sim::with_window(Duration::from_secs(300))
    }

    pub fn with_window(window: Duration) -> Sim {
        Sim {
            inner: Mutex::new(Inner { cfg: Cfg { mode: "client".into(), ..Default::default() }, country: None, trial: None, hotspot_until: None, last: None, n: 0, window }),
        }
    }
}

impl Inner {
    /// Time passes: a change that was not kept goes back.
    fn tick(&mut self) {
        if self.trial.as_ref().is_some_and(|t| Instant::now() >= t.deadline) {
            let t = self.trial.take().unwrap();
            self.cfg = t.before;
            self.last = Some(("reverted".into(), "timer".into()));
        }
        if let Some(Some(d)) = self.hotspot_until {
            if Instant::now() >= d {
                self.hotspot_until = None;
            }
        }
    }

    fn start_trial(&mut self, summary: &str) -> Value {
        self.n += 1;
        let id = format!("sim{}", self.n);
        self.trial = Some(Pending { id: id.clone(), deadline: Instant::now() + self.window, summary: summary.into(), before: self.cfg.clone() });
        json!({"id": id, "seconds_left": self.window.as_secs()})
    }

    fn secs(&self, d: Instant) -> u64 {
        d.saturating_duration_since(Instant::now()).as_secs()
    }
}

impl Backend for Sim {
    fn name(&self) -> &'static str {
        "sim"
    }

    fn unavailable(&self) -> Option<Unavailable> {
        None
    }

    fn call(&self, verb: &str, body: Value) -> Result<Value, HelperFail> {
        let mut s = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        s.tick();
        let minutes = body["minutes"].as_u64();
        match verb {
            "status" => {
                let trial = s.trial.as_ref().map(|t| json!({"id": t.id, "seconds_left": s.secs(t.deadline), "summary": t.summary}));
                let hotspot = s.hotspot_until.map(|d| json!({"on": true, "iface": "ap0", "rescue": false, "seconds_left": d.map(|d| s.secs(d))}));
                Ok(json!({
                    "ok": true,
                    "radio": {"iface": "wlan0", "phy": "phy0", "builtin": true},
                    "other_radios": [],
                    "dual": {"available": false, "why_not": "this is the simulator"},
                    "country": s.country,
                    "client_channel": null,
                    "config": {"mode": s.cfg.mode, "client": s.cfg.ssid.as_ref().map(|x| json!({"ssid": x})), "hotspot": s.cfg.hotspot_ssid.as_ref().map(|x| json!({"ssid": x}))},
                    "trial": trial,
                    "hotspot": hotspot,
                    "adoptable": [],
                }))
            }
            "plan" | "apply" => {
                let plan: Plan = serde_json::from_value(body["plan"].clone()).map_err(|_| fail("invalid", "the plan does not match the schema"))?;
                plan.validate().map_err(|e| HelperFail { code: e.code.into(), detail: e.detail, field: e.field })?;
                let mode = serde_json::to_value(plan.mode).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default();
                if mode == "client" && plan.network.is_none() && s.cfg.ssid.is_none() {
                    return Err(fail("would_lock_out", "this would leave no way to reach the computer"));
                }
                let mut find_me = Vec::new();
                if let Some(n) = &plan.network {
                    find_me.push(json!({"kind": "network", "ssid": n.ssid, "address": null}));
                }
                if let Some(h) = &plan.hotspot {
                    find_me.push(json!({"kind": "hotspot", "ssid": h.ssid, "address": "10.42.0.1"}));
                }
                if verb == "plan" {
                    return Ok(json!({"ok": true, "find_me": find_me, "confirm_minutes": plan.confirm_minutes.unwrap_or(5)}));
                }
                if s.trial.is_some() {
                    return Err(fail("trial_pending", "keep or go back first"));
                }
                if plan.hotspot.is_some() && s.country.is_none() {
                    return Err(fail("country_unset", "set the country first"));
                }
                let before = s.cfg.clone();
                let mut cfg = before.clone();
                cfg.mode = mode;
                if let Some(n) = &plan.network {
                    cfg.ssid = Some(n.ssid.clone());
                }
                if let Some(h) = &plan.hotspot {
                    cfg.hotspot_ssid = Some(h.ssid.clone());
                    cfg.hotspot_password = Some(h.password.clone().unwrap_or_else(|| SIM_PASSWORD.to_string()));
                }
                let changed = cfg.mode != before.mode || cfg.ssid != before.ssid || cfg.hotspot_ssid != before.hotspot_ssid || plan.hotspot.as_ref().is_some_and(|h| h.password.is_some());
                if !changed {
                    return Ok(json!({"ok": true, "changed": false, "trial": null, "find_me": find_me}));
                }
                let trial = s.start_trial(&format!("mode {}", cfg.mode));
                s.cfg = cfg;
                if plan.hotspot.as_ref().is_some_and(|h| h.start_rule != Some(StartRule::Manual)) || s.cfg.mode == "hotspot" || s.cfg.mode == "both" {
                    s.hotspot_until = Some(plan.hotspot_minutes.map(|m| Instant::now() + Duration::from_secs(m as u64 * 60)));
                }
                Ok(json!({"ok": true, "changed": true, "trial": trial, "find_me": find_me}))
            }
            "confirm" => {
                let Some(t) = s.trial.take() else { return Err(fail("no_trial", "there is no change waiting to be kept")) };
                if body["trial_id"].as_str().is_some_and(|id| id != t.id) {
                    s.trial = Some(t);
                    return Err(fail("no_trial", "that change is not the one waiting"));
                }
                // the simulator's one network that never comes up, so the page's Keep anyway can be tried
                if s.cfg.ssid.as_deref() == Some(SIM_UNREACHABLE) && body["force"].as_bool() != Some(true) {
                    s.trial = Some(t);
                    return Err(fail("not_up", "the network is not up yet"));
                }
                s.last = Some(("kept".into(), "person".into()));
                Ok(json!({"ok": true, "kept": true}))
            }
            "revert" => {
                let reverted = s.trial.take().map(|t| s.cfg = t.before).is_some();
                if reverted {
                    s.last = Some(("reverted".into(), "person".into()));
                }
                Ok(json!({"ok": true, "reverted": reverted, "by": "person"}))
            }
            "scan" => Ok(json!({"ok": true, "networks": [
                {"ssid": "Sim Home", "signal": 80, "security": "WPA2", "channel": 6, "freq": "2437 MHz"},
                {"ssid": "Sim Neighbour", "signal": 40, "security": "WPA2", "channel": 11, "freq": "2462 MHz"},
                {"ssid": "Sim Open", "signal": 25, "security": "", "channel": 1, "freq": "2412 MHz"}]})),
            "hotspot-on" => {
                if s.cfg.hotspot_ssid.is_none() {
                    return Err(fail("no_hotspot", "there is no hotspot yet: make one first"));
                }
                if s.hotspot_until.is_some() {
                    return Ok(json!({"ok": true, "already": true}));
                }
                s.hotspot_until = Some(minutes.map(|m| Instant::now() + Duration::from_secs(m * 60)));
                Ok(json!({"ok": true, "trial": null}))
            }
            "hotspot-off" => Ok(json!({"ok": true, "was_on": s.hotspot_until.take().is_some()})),
            "hotspot-extend" => match s.hotspot_until {
                None => Err(fail("no_hotspot", "the hotspot is not on")),
                Some(None) => Err(fail("no_duration", "the hotspot runs until it is turned off")),
                Some(Some(d)) => {
                    let nd = d + Duration::from_secs(minutes.unwrap_or(30) * 60);
                    s.hotspot_until = Some(Some(nd));
                    Ok(json!({"ok": true, "seconds_left": s.secs(nd)}))
                }
            },
            "password" => {
                if s.cfg.hotspot_ssid.is_none() {
                    return Err(fail("no_hotspot", "there is no hotspot yet"));
                }
                match body["password"].as_str() {
                    Some(p) => {
                        s.cfg.hotspot_password = Some(p.to_string());
                        Ok(json!({"ok": true, "trial": null}))
                    }
                    None => {
                        s.cfg.hotspot_password = Some(SIM_PASSWORD.to_string());
                        Ok(json!({"ok": true, "password": SIM_PASSWORD, "trial": null}))
                    }
                }
            }
            "reveal" => match (&s.cfg.hotspot_ssid, &s.cfg.hotspot_password) {
                (Some(ssid), Some(p)) => Ok(json!({"ok": true, "ssid": ssid, "password": p, "qr": format!("WIFI:T:WPA;S:{ssid};P:{p};;")})),
                _ => Err(fail("no_hotspot", "there is no hotspot yet")),
            },
            "country" => {
                let c = body["country"].as_str().ok_or_else(|| fail("invalid", "which country"))?.to_string();
                s.country = Some(c.clone());
                Ok(json!({"ok": true, "country": c}))
            }
            "unblock" => Ok(json!({"ok": true})),
            "own-names" => Ok(json!({"ok": true, "changed": false, "names": body["names"]})),
            "adopt" => Err(fail("not_editable", "that is not a hotspot profile this helper can adopt")),
            _ => Err(fail("not_a_verb", "not a verb of this helper")),
        }
    }

    fn view(&self) -> Option<WifiStatus> {
        let mut s = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        s.tick();
        Some(WifiStatus {
            mode: s.cfg.mode.clone(),
            ssid: s.cfg.ssid.clone(),
            hotspot_ssid: s.cfg.hotspot_ssid.clone(),
            hotspot_waiting: None,
            hotspot: s.hotspot_until.map(|d| HotspotRun { rescue: false, seconds_left: d.map(|d| s.secs(d)), channel: None, rechannelled: 0 }),
            trial: s.trial.as_ref().map(|t| Trial { id: t.id.clone(), seconds_left: s.secs(t.deadline), summary: t.summary.clone() }),
            last: s.last.clone().map(|(kind, by)| Last { kind, by }),
        })
    }
}
