//! What a restart of the service does with the two switches it used to drop silently (a package install restarts it).
//!
//! **The session log stays on.** While the person has it on, `session_log_on` (with the seconds between its pictures) is in the settings file; the next
//! start opens a new log, also after a reboot. When the capture drive is not there yet it is tried again every few seconds. Switching it off, ejecting the
//! drive (which switches it off), a failed write and the size limit all forget it. The eclipse's own trace is not the person's and is not kept.
//!
//! **The cooler is only named.** When it was on before a restart on this boot and is not on now, one calm notice says so. Only that fact is kept
//! (`cooler_on_before_restart`, with the boot id), so a crash leaves it too; a reboot or a power cycle is a clean slate. Nothing here switches the cooler
//! on or sends it anything: its own restore is `cooler_restore.rs` (ADR 0040), and the notice waits for the camera so that a cooler put back is not named.
use super::*;

const LOG_ON: &str = "session_log_on";
const COOLER: &str = "cooler_on_before_restart";
/// How long the cooled camera is waited for (the time the start keeps trying to open the camera by itself) before the notice says it is not on.
const WAIT: Duration = Duration::from_secs(120);
/// How often a session log that could not be opened is tried again.
const RETRY: Duration = Duration::from_secs(5);

#[derive(Default)]
pub(super) struct Pending {
    /// Until when the cooled camera is waited for.
    cooler: Option<Instant>,
    /// The log to open again: its `frame_every_s`, and when to try next.
    log: Option<(Option<f64>, Instant)>,
    /// The engine thread panicked in the run before this one (`panic_guard.rs`): when (Unix seconds) and what it said, read once and taken off the file.
    pub(super) panicked: Option<(i64, String)>,
}

pub(super) fn load(file: &std::path::Path, boot: &str, now: Instant) -> Pending {
    let cfg = crate::config::read(file);
    let log = cfg.get(LOG_ON).map(|v| (v.get("frame_every_s").and_then(|f| f.as_f64()), now));
    let cooler = cfg.get(COOLER).and_then(|v| {
        if v.get("boot").and_then(|b| b.as_str()) == Some(boot) { return Some(now + WAIT); }
        let _ = crate::config::update(file, |m| { m.remove(COOLER); });
        None
    });
    let panicked = cfg.get(super::panic_guard::KEY).map(|v| (v.get("at_unix").and_then(|a| a.as_i64()).unwrap_or(0), v.get("message").and_then(|m| m.as_str()).unwrap_or("").to_string()));
    if panicked.is_some() { let _ = crate::config::update(file, |m| { m.remove(super::panic_guard::KEY); }); }
    Pending { cooler, log, panicked }
}

impl Engine {
    /// The person's switch of the session log, or `None` when it went off for any reason.
    pub(super) fn remember_session_log(&mut self, on: Option<Option<f64>>) {
        self.hk.after_restart.log = None; // decided now: nothing is left to restore
        let _ = crate::config::update(self.storage.config_file(), |m| match on {
            Some(frame_every_s) => { m.insert(LOG_ON.into(), json!({ "frame_every_s": frame_every_s })); }
            None => { m.remove(LOG_ON); }
        });
    }

    /// Keeps whether the person, or a run, has the cooler on.
    pub(super) fn remember_cooler_on(&mut self, on: bool) {
        let boot = cooler_restore::boot_id();
        let _ = crate::config::update(self.storage.config_file(), |m| {
            if on { m.insert(COOLER.into(), json!({ "boot": boot })); } else { m.remove(COOLER); }
        });
    }

    pub(super) fn step_after_restart(&mut self) {
        self.step_session_log_restore();
        self.step_cooler_notice();
        self.step_panic_notice();
    }

    fn step_session_log_restore(&mut self) {
        let Some((frame_every_s, at)) = self.hk.after_restart.log else { return };
        let now = self.now();
        if now < at { return; }
        if self.hk.slog.enabled() {
            // something else started a log first (an eclipse's trace): it is the person's from here on, so it is not stopped with the eclipse
            self.eclipse.trace_by_us = false;
            self.hk.after_restart.log = None;
            return;
        }
        // `ensure_ready` first: a drive that is not mounted yet must not get a folder made where it will be mounted
        match self.storage.ensure_ready().and_then(|dir| self.hk.slog.start(&dir.join("logs"), frame_every_s)) {
            Ok(()) => {
                self.hk.after_restart.log = None;
                self.event("session_log_restored", json!({}));
                self.publish();
            }
            Err(e) => {
                log::debug!("the session log cannot be opened again yet: {e}");
                self.hk.after_restart.log = Some((frame_every_s, now + RETRY));
            }
        }
    }

    /// Raises the notice, once, as soon as it is known that the cooler is off.
    fn step_cooler_notice(&mut self) {
        let Some(until) = self.hk.after_restart.cooler else { return };
        let camera = self.out.status.camera.as_ref().filter(|c| c.cooler.available);
        if camera.is_none() && self.now() < until { return; } // the camera may still open, and its cooler be put back
        let on = camera.is_some_and(|c| c.cooler.on);
        self.hk.after_restart.cooler = None;
        self.remember_cooler_on(on); // the record now says what is on, so the next restart does not repeat this
        if !on {
            self.notice_key("info", "notice.restart_left_cooler_off", &[]);
            self.publish();
        }
    }
}
