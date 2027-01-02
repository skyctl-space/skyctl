//! What a restart of the service does with the two switches it used to drop silently (a package install restarts it).
//!
//! **The session log stays on.** While the person has it on, `session_log_on` (with the seconds between its pictures) is in the settings file; the next
//! start opens a new log, also after a reboot. When the capture drive is not there yet it is tried again every few seconds. Switching it off, ejecting the
//! drive (which switches it off), a failed write and the size limit all forget it. The eclipse's own trace is not the person's and is not kept.
//!
//! **The cooler is only named.** When it was on before a restart on this boot and is not on now, one calm notice says so. Only that fact is kept
//! (`cooler_on_before_restart`, with the boot id), so a crash leaves it too; a reboot or a power cycle is a clean slate. Nothing here switches the cooler
//! on or sends it anything: its own restore is `cooler_restore.rs` (ADR 0040), and the notice waits for the camera so that a cooler put back is not named.
//!
//! **What else a restart puts back (#771, the owner's decision of 2026-12-31: keep everything).** The camera's binning and region and the Still mode, kept
//! per camera in `camera_controls` under `kept` and given back once, when the first camera after the start opens (the same camera, never another one).
//! "Power off when done", armed and waiting for a recording to finish by itself, is kept in `power_off_armed` and armed again, with a notice that says so;
//! it is never kept across a recording that was running (that recording was stopped or failed by the restart) and never longer than its 24 hours.
//! The tracker anchor is kept with the tracking record (`resume`, `plan.rs`) and goes through the same start as every resumed tracker.
use super::*;

const LOG_ON: &str = "session_log_on";
const COOLER: &str = "cooler_on_before_restart";
const POWER_OFF: &str = "power_off_armed";
/// The key, in a camera's entry of `camera_controls`, of what a restart puts back: `{binning, roi, still}`.
pub(super) const KEPT_KEY: &str = "kept";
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
    /// The first camera that opens gets its binning, region and Still mode back (once).
    camera: bool,
    /// "Power off when done" was armed before the restart: (Unix seconds it was armed, a recording was running then).
    power_off: Option<(u64, bool)>,
    /// What `power_off_armed` holds now, so that it is written when it changes and not every turn.
    power_record: Option<(u64, bool)>,
    /// "Power off when done" was kept across a recording that was running: it waits for that recording to be started again by itself (the sequence
    /// resume, `plan.rs`). It is dropped, with a notice, if that does not happen.
    pub(super) power_waiting_resume: bool,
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
    let power_off = cfg.get(POWER_OFF).and_then(|v| Some((v.get("armed_unix")?.as_u64()?, v.get("recording").and_then(|r| r.as_bool()).unwrap_or(false))));
    Pending { cooler, log, panicked, camera: true, power_off, power_record: power_off, power_waiting_resume: false }
}

/// How long "power off when done" stays armed (`POWER_OFF_ARMED_FOR`), in seconds, for a record that is read back.
fn armed_for_s() -> u64 { POWER_OFF_ARMED_FOR.as_secs() }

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

    /// Writes what a restart needs to arm "power off when done" again, when it changes: only while it is armed and waiting (a power-off that is already
    /// counting down, or waiting for the mount or the stacking, is not carried over a restart), with whether a recording is running (a restart then stops it).
    pub(super) fn sync_power_off_record(&mut self) {
        if self.hk.after_restart.power_off.is_some() { return; } // the record of the run before is still to be read
        let want = self.power.off.as_ref().filter(|p| p.phase == PowerOffPhase::Armed).map(|p| (p.armed_unix, !matches!(self.capture.job, Job::Idle) || self.flip.resume_after_flip.is_some() || self.hk.after_restart.power_waiting_resume || self.power.waiting_drop_resume));
        if want == self.hk.after_restart.power_record { return; }
        self.hk.after_restart.power_record = want;
        let _ = crate::config::update(self.storage.config_file(), |m| match want {
            Some((armed_unix, recording)) => { m.insert(POWER_OFF.into(), json!({ "armed_unix": armed_unix, "recording": recording })); }
            None => { m.remove(POWER_OFF); }
        });
    }

    /// Arms "power off when done" again after a restart, when it was armed and is still wanted; says so (a computer that switches itself off must not be a
    /// surprise). **A recording or sequence that was running** keeps it armed only when it is really started again by itself (auto-resume on, a plan
    /// that passed its checks, the computer still able to power off): the arm then waits for that run (`step_power_off_resume_watch`) and the computer
    /// powers off only if the RESUMED run finishes normally (a stop or a failure disarms it, as always). Its 24 hours count from the first arm.
    fn step_power_off_restore(&mut self) {
        let Some((armed_unix, recording)) = self.hk.after_restart.power_off.take() else { return };
        let age = unix_now().saturating_sub(armed_unix);
        let drop_it = |e: &mut Self| { e.hk.after_restart.power_record = None; let _ = crate::config::update(e.storage.config_file(), |m| { m.remove(POWER_OFF); }); };
        if age > armed_for_s() { drop_it(self); return; }
        if recording {
            // the plan is read now (the resume path reads it on its first turn and finds it done), to know whether anything will start again
            if !self.plan.checked {
                self.plan.checked = true;
                self.load_plan_at_start();
            }
            if self.plan.seq_pending.is_none() {
                drop_it(self);
                self.event("power_off_not_kept", json!({ "why": "the recording is not started again by itself" }));
                self.notice_key("warning", "notice.restart_power_off_not_kept", &[]);
                self.publish();
                return;
            }
        }
        if !power_off_available() {
            drop_it(self);
            self.event("power_off_not_kept", json!({ "why": "not allowed to power off" }));
            self.notice_key("warning", "notice.restart_power_off_unavailable", &[]);
            self.publish();
            return;
        }
        let now = self.now();
        let armed_at = now.checked_sub(Duration::from_secs(age)).unwrap_or(now);
        self.power.off = Some(PowerOff { armed_at, armed_unix, phase: PowerOffPhase::Armed, since: now, countdown_until: None });
        self.hk.after_restart.power_waiting_resume = recording;
        self.event("power_off_armed", json!({ "by": "restart", "waiting_for_resume": recording }));
        self.notice_key("warning", if recording { "notice.restart_power_off_armed_for_resume" } else { "notice.restart_power_off_still_armed" }, &[]);
        self.step_power_off();
        self.publish();
    }

    /// While the kept "power off when done" waits for the run to start again: the arm is dropped, with a notice that says why, when the run is not going
    /// to start (the person cancelled it, auto-resume went off, the plan was refused or gave up) or the computer can no longer power itself off. Once a
    /// run is going, the arm is an ordinary one: stopped or failed disarms it, and only a normal finish switches the computer off.
    fn step_power_off_resume_watch(&mut self) {
        if !self.hk.after_restart.power_waiting_resume { return; }
        if self.power.off.is_none() { self.hk.after_restart.power_waiting_resume = false; return; } // the person switched it off
        if !matches!(self.capture.job, Job::Idle) {
            self.hk.after_restart.power_waiting_resume = false; // the resumed run is going: the usual rules from here
            self.sync_power_off_record();
            self.event("power_off_kept_for_resumed_run", json!({}));
            return;
        }
        let why = if self.plan.seq_pending.is_none() { Some(("notice.restart_power_off_not_kept", "the recording was not started again")) }
            else if !power_off_available() { Some(("notice.restart_power_off_unavailable", "not allowed to power off")) }
            else { None };
        let Some((key, why)) = why else { return };
        self.hk.after_restart.power_waiting_resume = false;
        self.power_off_disarm(None);
        self.event("power_off_not_kept", json!({ "why": why }));
        self.notice_key("warning", key, &[]);
        self.publish();
    }

    /// While the arms kept across a camera drop wait for the sequence to start again by itself: once it runs, they are an ordinary arm (a stop or a
    /// failure disarms, a normal finish switches off, the 24 hours count from the first arm). When it is not going to start (the camera did not come
    /// back within the window, the person cancelled or stopped, the plan was refused or gave up) they are dropped, by the usual path and notice.
    fn step_power_off_drop_watch(&mut self) {
        if !self.power.waiting_drop_resume { return; }
        if self.power.off.is_none() && self.power.cooler_off_armed.is_none() { self.power.waiting_drop_resume = false; return; } // the person switched them off
        if !matches!(self.capture.job, Job::Idle) {
            self.power.waiting_drop_resume = false;
            self.sync_power_off_record();
            self.event("power_off_kept_for_resumed_run", json!({ "after": "camera_drop" }));
            return;
        }
        if self.plan.seq_pending.is_some() { return; }
        self.power.waiting_drop_resume = false;
        self.run_ended_unfinished(false);
        self.event("power_off_not_kept", json!({ "why": "the recording was not started again after the camera dropped" }));
        self.publish();
    }

    /// What a camera keeps for a restart, from what it is now: the binning when it is not 1, the region when it is not the whole sensor, and Still mode.
    pub(super) fn remember_camera_state(&mut self) {
        let Some(cs) = self.out.status.camera.as_ref() else { return };
        let key = format!("{}/{}", cs.driver, cs.id);
        let mut kept = serde_json::Map::new();
        if let Some(b) = self.cam.camera.binning().filter(|b| *b > 1) { kept.insert("binning".into(), json!(b)); }
        if let (Some(r), Some((sw, sh))) = (self.cam.camera.roi(), self.cam.camera.sensor_size()) {
            if (r.x, r.y, r.width, r.height) != (0, 0, sw, sh) { kept.insert("roi".into(), json!({ "x": r.x, "y": r.y, "width": r.width, "height": r.height })); }
        }
        if self.cam.manual_exposure { kept.insert("still".into(), json!(true)); }
        let entry = self.cam.controls.entry(key).or_insert_with(|| json!({}));
        let Some(o) = entry.as_object_mut() else { return };
        if kept.is_empty() { o.remove(KEPT_KEY); } else { o.insert(KEPT_KEY.into(), Value::Object(kept)); }
        self.cam.controls_dirty = Some(self.now()); // written a moment later with the control values
    }

    /// The first camera opened after the start gets its binning, region and Still mode back, by the same commands a person's press would send (so each
    /// keeps its own checks: the camera idle, no tracker over a changed frame). One that is refused is said once and left.
    pub(super) fn restore_camera_after_restart(&mut self) {
        if !std::mem::take(&mut self.hk.after_restart.camera) { return; }
        let Some(cs) = self.out.status.camera.as_ref() else { return };
        let key = format!("{}/{}", cs.driver, cs.id);
        let Some(kept) = self.cam.controls.get(&key).and_then(|v| v.get(KEPT_KEY)).cloned() else { return };
        let mut binning_ok = true;
        if let Some(b) = kept.get("binning").and_then(|b| b.as_u64()).map(|b| b as u32) {
            let modes = self.out.status.camera.as_ref().map(|c| c.binning_modes.clone()).unwrap_or_default();
            if !modes.contains(&b) || self.handle(Command::SetBinning { bin: b }).is_err() { binning_ok = false; self.event("restart_not_restored", json!({ "what": "binning", "binning": b })); }
        }
        if let (true, Some(r)) = (binning_ok, kept.get("roi")) {
            let g = |k: &str| r.get(k).and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            let region = skyctl_core::Roi { x: g("x"), y: g("y"), width: g("width"), height: g("height") };
            if self.handle(Command::SetRoi { fraction: None, region: Some(region) }).is_err() { self.event("restart_not_restored", json!({ "what": "roi" })); }
        }
        if kept.get("still").and_then(|v| v.as_bool()) == Some(true) && self.handle(Command::SetManualExposure { enabled: true }).is_err() {
            self.event("restart_not_restored", json!({ "what": "still" }));
        }
        self.remember_camera_state(); // what could not be put back is not kept for the next restart either
        self.publish();
    }

    pub(super) fn step_after_restart(&mut self) {
        self.step_power_off_restore();
        self.step_power_off_resume_watch();
        self.step_power_off_drop_watch();
        self.sync_power_off_record();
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
