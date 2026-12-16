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
//! so a later restart never acts on an old one.
//!
//! QHY is left out: its library may start a cooler by itself and the app writes no cooler parameter until the person switches it on (ADR 0055).
use super::*;

const SAVED: &str = "cooler_saved";
const STOPPED: &str = "cooler_stopped";
/// The most that may have passed between the stop of the service and the camera opening again (the same window as `resume`, 15 minutes).
const WINDOW_S: u64 = 900;

/// The id of this boot of the computer (Linux), empty where there is none: two runs on the same boot have the same id, a reboot never does.
pub(super) fn boot_id() -> String {
    std::fs::read_to_string("/proc/sys/kernel/random/boot_id").map(|s| s.trim().to_string()).unwrap_or_default()
}

/// Whether the stop record says "the service stopped a moment ago on this boot".
pub(super) fn is_service_restart(stopped: Option<&Value>, now_unix: u64, boot: &str) -> bool {
    let Some(v) = stopped else { return false };
    let Some(at) = v.get("at").and_then(|a| a.as_u64()) else { return false };
    at <= now_unix && now_unix - at <= WINDOW_S && v.get("boot").and_then(|b| b.as_str()) == Some(boot)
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
        let _ = crate::config::set(self.storage.config_file(), STOPPED, json!({ "at": unix_now(), "boot": boot_id() }));
    }

    /// A cooled camera has just opened (status and cooler read): puts the cooler back if this is the first open after a restart of the service.
    pub(super) fn restore_cooler_after_restart(&mut self) {
        let Some(cam) = self.out.status.camera.as_ref() else { return };
        if !cam.cooler.available { return; } // no cooler: nothing to restore, and the stop record waits for a camera that has one
        let (key, driver, already_on) = (format!("{}/{}", cam.driver, cam.id), cam.driver.clone(), cam.cooler.on);
        let cfg = crate::config::read(self.storage.config_file());
        let stopped = cfg.get(STOPPED).cloned();
        if stopped.is_some() { let _ = crate::config::update(self.storage.config_file(), |m| { m.remove(STOPPED); }); } // used once
        let Some(saved) = cfg.get(SAVED).and_then(|v| v.get(&key)).cloned() else { return };
        if already_on { return; } // the camera kept it on itself: nothing to do, the record stays true
        let forget = |e: &Engine| { let _ = crate::config::update(e.storage.config_file(), |m| { if let Some(s) = m.get_mut(SAVED).and_then(|v| v.as_object_mut()) { s.remove(&key); } }); };
        if driver == "qhy" {
            log::info!("cooler of {key}: not restored, a QHY cooler is only ever switched on by the person (ADR 0055)");
            return forget(self);
        }
        if !is_service_restart(stopped.as_ref(), unix_now(), &boot_id()) {
            return forget(self); // a power-off, a reboot, a crash or a camera that came back late: the cooler stays off until the person switches it on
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
