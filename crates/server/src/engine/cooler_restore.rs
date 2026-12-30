//! The cooler comes back after a restart of the service (ADR 0040, addendum of 2026-12-15).
//!
//! What is kept, in the settings file: `cooler_saved`, per camera (`driver/id`, as `camera_controls`), the target of a cooler the person switched on;
//! the entry is written when the person switches it on or changes the target and removed when the person switches it off (a person's off always
//! wins, and it is immediate). And `cooler_stopped`, written when the engine shuts down: the time and the boot id of the computer.
//!
//! When a cooled camera opens with its cooler off, the cooler is switched on again, once, at the saved target and with the same request the person's own
//! switch sends (no ramp), only if the service stopped less than 15 minutes ago on the same boot of the computer. The boot id is what tells a restart of
//! the service (a package install, a manual restart) from a power-off or a reboot, which is a clean slate: the sensor is warm, the person is not at the
//! camera, and nothing is switched on by itself. A crash leaves no stop record, so nothing is restored then either. A record that is not used is dropped,
//! so a later restart never acts on an old one. Every restore that is not done says why (the event `cooler_restore_skipped`, with `reason`), and the stop
//! says that a cooler was kept (`cooler_stop_recorded`), so a cooler found off after an upgrade can be explained from the events alone.
//!
//! QHY is left out: its library may start a cooler by itself and the app writes no cooler parameter until the person switches it on (ADR 0055).
use super::*;

const SAVED: &str = "cooler_saved";
const STOPPED: &str = "cooler_stopped";
/// The most that may have passed between the stop of the service and the camera opening again (the same window as `resume`, 15 minutes).
const WINDOW_S: u64 = 900;

/// The id of this boot of the computer (Linux), empty where there is none: two runs on the same boot have the same id, a reboot never does.
pub(crate) fn boot_id() -> String {
    #[cfg(any(windows, target_os = "macos"))]
    return crate::platform::boot::boot_id();
    #[cfg(not(any(windows, target_os = "macos")))]
    std::fs::read_to_string("/proc/sys/kernel/random/boot_id").map(|s| s.trim().to_string()).unwrap_or_default()
}

/// Writes the clean-stop record (the time and this boot) and returns the time. Called by `main` as soon as the stop signal comes, before anything
/// that can block, and again by the engine's own `shutdown()`: a stop that hangs later and is killed still counts as a restart of the service.
pub fn record_service_stop(config_file: &std::path::Path) -> u64 {
    let at = unix_now();
    let _ = crate::config::set(config_file, STOPPED, json!({ "at": at, "boot": boot_id() }));
    at
}

/// Whether the stop record says "the service stopped a moment ago on this boot".
pub(super) fn is_service_restart(stopped: Option<&Value>, now_unix: u64, boot: &str) -> bool {
    not_a_restart(stopped, now_unix, boot).is_none()
}

/// Why the stop record does not say "the service stopped a moment ago on this boot" (`None` when it does): the reason the skip event names.
pub(super) fn not_a_restart(stopped: Option<&Value>, now_unix: u64, boot: &str) -> Option<&'static str> {
    let Some(v) = stopped else { return Some("no_stop_record") }; // a crash, a kill at the end of TimeoutStopSec, or a record an earlier open used
    let Some(at) = v.get("at").and_then(|a| a.as_u64()) else { return Some("no_stop_record") };
    if v.get("boot").and_then(|b| b.as_str()) != Some(boot) { return Some("another_boot"); }
    if at > now_unix { return Some("stop_record_from_the_future"); }
    if now_unix - at > WINDOW_S { return Some("stopped_too_long_ago"); }
    None
}

impl Engine {
    /// After the person's own cooler change went through: keeps the cooler's target when it is on, forgets the camera when it is off.
    pub(super) fn remember_cooler(&mut self) {
        let Some(cam) = self.out.status.camera.as_ref() else { return };
        if cam.driver == "qhy" || !cam.cooler.available { return; }
        let key = format!("{}/{}", cam.driver, cam.id);
        let (on, target) = (cam.cooler.on, cam.cooler.target_c);
        let _ = crate::config::update(self.storage.config_file(), |m| {
            let mut saved = m.get(SAVED).and_then(|v| v.as_object().cloned()).unwrap_or_default();
            if on { saved.insert(key, json!({ "target_c": target })); } else { saved.remove(&key); }
            m.insert(SAVED.into(), Value::Object(saved));
        });
    }

    /// The engine is shutting down: says when and on which boot, for the next start.
    pub(super) fn mark_service_stopped(&mut self) {
        // ADR 0099: a warm-up ends where it is (the camera keeps the last step's target), and a cooler left on is written down, so a later report can say what the camera was left doing
        if self.cam.warmup.is_some() { self.stop_warmup("service_stop"); }
        if let Some(c) = self.out.status.camera.as_ref().filter(|c| c.cooler.available && c.cooler.on) {
            log::info!("the service stops with the cooler of {}/{} on ({:?} C, {:?} % power)", c.driver, c.id, c.temperature_c, c.cooler.power_pct);
            self.event("cooler_left_on_at_stop", json!({ "camera": format!("{}/{}", c.driver, c.id), "driver": c.driver, "temp_c": c.temperature_c, "power_pct": c.cooler.power_pct }));
        }
        let at = record_service_stop(self.storage.config_file());
        // said only when a cooler is kept: the next start's event can then be read against it (a stop with no such line was not a clean one)
        let saved: Vec<String> = crate::config::read(self.storage.config_file()).get(SAVED).and_then(|v| v.as_object()).map(|m| m.keys().cloned().collect()).unwrap_or_default();
        if !saved.is_empty() {
            log::info!("the service stops with a cooler kept for {saved:?}: it is put back if the camera opens within 15 minutes on this boot");
            self.event("cooler_stop_recorded", json!({ "at": at, "saved": saved }));
        }
    }

    /// A restore that is not done, with the reason, in the log and the events (the box of 2026-12-22 lost its cooler on an upgrade with nothing said).
    /// Said only when a cooler was kept for some camera: a box that never had one on says nothing.
    fn cooler_restore_skipped(&self, key: &str, reason: &str, extra: Value) {
        log::info!("cooler of {key}: not switched back on after the start ({reason}, {extra})");
        let mut d = json!({ "camera": key, "reason": reason });
        if let (Some(o), Some(x)) = (d.as_object_mut(), extra.as_object()) { o.extend(x.clone()); }
        self.event("cooler_restore_skipped", d);
    }

    /// A cooled camera has just opened (status and cooler read): puts the cooler back if this is the first open after a restart of the service.
    pub(super) fn restore_cooler_after_restart(&mut self) {
        let Some(cam) = self.out.status.camera.as_ref() else { return };
        let (key, driver, available, already_on) = (format!("{}/{}", cam.driver, cam.id), cam.driver.clone(), cam.cooler.available, cam.cooler.on);
        let cfg = crate::config::read(self.storage.config_file());
        let stopped = cfg.get(STOPPED).cloned();
        let kept: Vec<String> = cfg.get(SAVED).and_then(|v| v.as_object()).map(|m| m.keys().cloned().collect()).unwrap_or_default();
        if !available {
            // no cooler: nothing to restore, and the stop record waits for a camera that has one (said when a cooler is kept for another camera and the
            // record is still there: the camera that opened may not be the one that was cooled)
            if stopped.is_some() && !kept.is_empty() { self.cooler_restore_skipped(&key, "camera_has_no_cooler", json!({ "kept_for": kept })); }
            return;
        }
        if stopped.is_some() { let _ = crate::config::update(self.storage.config_file(), |m| { m.remove(STOPPED); }); } // used once
        let Some(saved) = cfg.get(SAVED).and_then(|v| v.get(&key)).cloned() else {
            // a cooler kept for another camera (another id after a re-plug, say) is left for that camera; nothing is switched on here
            if !kept.is_empty() { self.cooler_restore_skipped(&key, "nothing_kept_for_this_camera", json!({ "kept_for": kept, "stop_record": stopped.is_some() })); }
            return;
        };
        if already_on { // the camera kept it on itself: nothing to do, the record stays true
            if stopped.is_some() { self.cooler_restore_skipped(&key, "already_on", json!({})); }
            return;
        }
        let forget = |e: &Engine| { let _ = crate::config::update(e.storage.config_file(), |m| { if let Some(s) = m.get_mut(SAVED).and_then(|v| v.as_object_mut()) { s.remove(&key); } }); };
        if driver == "qhy" {
            log::info!("cooler of {key}: not restored, a QHY cooler is only ever switched on by the person (ADR 0055)");
            self.cooler_restore_skipped(&key, "qhy", json!({}));
            return forget(self);
        }
        let now = unix_now();
        if let Some(reason) = not_a_restart(stopped.as_ref(), now, &boot_id()) {
            // a power-off, a reboot, a crash or a camera that came back late: the cooler stays off until the person switches it on
            let at = stopped.as_ref().and_then(|v| v.get("at")).and_then(|a| a.as_u64());
            self.cooler_restore_skipped(&key, reason, json!({ "stopped_s_ago": at.map(|a| now as i64 - a as i64) }));
            return forget(self);
        }
        let target = saved.get("target_c").and_then(|t| t.as_f64());
        let req = skyctl_core::CoolerRequest { on: Some(true), target_c: target, fan: None, heater: None };
        match self.handle(Command::SetCooler { req }) {
            Ok(_) => {
                let t = self.out.status.camera.as_ref().and_then(|c| c.cooler.target_c).or(target).map_or_else(|| "?".to_string(), |t| format!("{t:.0}"));
                log::info!("cooler of {key}: switched back on at {t} C after the restart of the service");
                self.event("cooler_restored", json!({ "camera": key, "target_c": target }));
                self.notice_key("info", "notice.the_cooler_was_switched_back_on_at", &[("target", t)]);
            }
            Err(e) => {
                log::warn!("cooler of {key}: could not be switched back on after the restart: {e}");
                self.event("cooler_restore_failed", json!({ "camera": key, "error": e.to_string() }));
            }
        }
    }
}
