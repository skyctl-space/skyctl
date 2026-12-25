//! What the box's Wi-Fi is doing, read from the helper's two state files (`/var/lib/skyctl-wifi/state.json` and `config.json`, 0644, no secret in
//! either) without starting anything. The helper keeps its deadlines on the monotonic clock under a boot id (never the wall clock): a deadline is
//! read against the same clock, and one made under another boot is no deadline (the boot unit restores the last known good at every start).

use super::{HotspotRun, HotspotWaiting, Last, Trial, WifiStatus};
use skyctl_core::text::{clean_text, TextLimit};
use skyctl_wifi_helper::model::Mode;
use skyctl_wifi_helper::state::{load_config, load_state, Waiting};
use skyctl_wifi_helper::sys::Paths;

/// The monotonic clock and the boot id, as the helper reads them.
#[derive(Clone, Debug, PartialEq)]
pub struct Now {
    pub boot_id: String,
    pub mono_ms: u64,
}

impl Now {
    pub fn system() -> Now {
        #[cfg(unix)]
        let mono_ms = {
            let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
            // CLOCK_MONOTONIC, the clock the helper's deadlines are on
            unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) };
            ts.tv_sec as u64 * 1000 + ts.tv_nsec as u64 / 1_000_000
        };
        // (there is no helper on Windows, so no deadline to compare with)
        #[cfg(not(unix))]
        let mono_ms = 0;
        Now {
            boot_id: std::fs::read_to_string("/proc/sys/kernel/random/boot_id").map(|s| s.trim().to_string()).unwrap_or_else(|_| "unknown".into()),
            mono_ms,
        }
    }
}

const SSID: TextLimit = TextLimit { chars: 32, bytes: 128 };

fn mode_word(m: Mode) -> &'static str {
    match m {
        Mode::Client => "client",
        Mode::Hotspot => "hotspot",
        Mode::Both => "both",
        Mode::Off => "off",
    }
}

fn waiting_word(w: Waiting) -> &'static str {
    match w {
        Waiting::Channel => "channel",
        Waiting::Failed => "failed",
        Waiting::Client => "client",
        Waiting::Restore => "restore",
    }
}

fn left(deadline_ms: u64, now: &Now) -> u64 {
    deadline_ms.saturating_sub(now.mono_ms) / 1000
}

/// The status field from the files under `paths`. A box where the helper has never run reads the helper's defaults (a client, nothing made yet).
pub fn read_status(paths: &Paths, now: &Now) -> WifiStatus {
    let cfg = load_config(paths);
    let st = load_state(paths);
    let trial = st.trial.filter(|t| t.boot_id == now.boot_id).map(|t| Trial { seconds_left: left(t.deadline_ms, now), id: t.id, summary: clean_text(&t.summary, TextLimit::NOTE) });
    let hotspot = st
        .hotspot
        .filter(|h| h.boot_id == now.boot_id)
        .map(|h| HotspotRun { rescue: h.rescue, seconds_left: h.deadline_ms.map(|d| left(d, now)), channel: h.channel, rechannelled: h.rechannelled });
    let hotspot_waiting = st.suspended.filter(|s| s.boot_id == now.boot_id).map(|s| HotspotWaiting { reason: waiting_word(s.reason).to_string(), channel: s.channel });
    WifiStatus {
        mode: mode_word(cfg.mode).to_string(),
        ssid: cfg.client.map(|c| clean_text(&c.ssid, SSID)).filter(|s| !s.is_empty()),
        hotspot_ssid: cfg.hotspot.map(|h| clean_text(&h.ssid, SSID)).filter(|s| !s.is_empty()),
        hotspot,
        hotspot_waiting,
        trial,
        last: st.last.map(|l| Last { kind: clean_text(&l.kind, TextLimit::LABEL), by: clean_text(&l.by, TextLimit::LABEL) }),
    }
}

/// Removes what the person must never get from the helper's `status` answer and cleans the texts that came from the air: the radio's MAC address is
/// left out, the networks' names are made safe text (ADR 0070).
pub fn clean_answer(verb: &str, mut v: serde_json::Value) -> serde_json::Value {
    strip_keys(&mut v, &["mac"]);
    if verb == "scan" {
        if let Some(nets) = v.get_mut("networks").and_then(|n| n.as_array_mut()) {
            for n in nets {
                if let Some(s) = n.get("ssid").and_then(|s| s.as_str()).map(|s| clean_text(s, SSID)) {
                    n["ssid"] = serde_json::Value::String(s);
                }
            }
        }
    }
    v
}

pub fn strip_keys(v: &mut serde_json::Value, keys: &[&str]) {
    match v {
        serde_json::Value::Object(o) => {
            o.retain(|k, _| !keys.contains(&k.as_str()));
            o.values_mut().for_each(|x| strip_keys(x, keys));
        }
        serde_json::Value::Array(a) => a.iter_mut().for_each(|x| strip_keys(x, keys)),
        _ => {}
    }
}
