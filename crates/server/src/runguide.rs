//! The guiding of a plan run (guiding-sources.md, G8): start after the centre, stop before the meridian flip, start again after it, stop with the run.
//! It sends only the engine's own star guider commands (ADR 0083): calibrate (when there is no calibration for this side of the pier), start, stop.
//! A run never fails because guiding did: two calibrations are tried, then the run goes on unguided and says so (error-handling.md, guide_calibration_failed).

use crate::engine::{Command, Handle};
use crate::night::{say, Night, POLL};
use crate::status::Status;
use serde_json::json;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

const CALIBRATE_LIMIT: Duration = Duration::from_secs(600);
const START_LIMIT: Duration = Duration::from_secs(60);
const CALIBRATION_ATTEMPTS: u32 = 2;

/// Whether a run guides at all: the plan says so, there is a guide camera and a mount, and the profile is not one the tracker holds (Sun, Moon, planet).
pub fn wanted(st: &Status, plan_says: bool) -> bool {
    plan_says && st.guide_camera.is_some() && st.mount.is_some() && !matches!(st.profile, "sun_white" | "sun_ha" | "moon" | "planet")
}

fn state(st: &Status) -> &'static str {
    st.guide.as_ref().map_or("idle", |g| g.state)
}

/// The guider is doing something of its own (selecting, guiding, lost, waiting for its camera, calibrating).
pub fn active(st: &Status) -> bool {
    st.guide.as_ref().is_some_and(|g| g.state != "idle")
}

/// Frames taken now are not guided, for a run that wanted guiding.
pub fn unguided(st: &Status) -> bool {
    st.guide.as_ref().map_or(true, |g| g.state != "guiding")
}

/// The engine refused to start the guider because the calibration is for the other side of the pier (ADR 0037): it judges the side as a restore does, by where the
/// mount was last sent and not by an hour-angle window of its own, so no stretch of the night is skipped.
fn other_side_refusal(e: &str) -> bool {
    crate::msg::lookup(e).is_some_and(|(k, _)| k == "error.guide.calibration_other_side")
}

async fn until(night: &Night, limit: Duration, stopped: &(dyn Fn() -> bool + Sync), engine: &Handle, f: impl Fn(&Status) -> bool) -> bool {
    let t0 = Instant::now();
    loop {
        if stopped() || night.stop.load(Ordering::Relaxed) {
            return false;
        }
        if f(&engine.status_now()) {
            return true;
        }
        if t0.elapsed() > limit {
            return false;
        }
        tokio::time::sleep(POLL).await;
    }
}

fn tell(night: &Night, key: &str, params: &[(&str, String)]) {
    let m = say(key, params);
    night.set(|p| (p.message, p.message_key, p.message_params) = m);
}

/// Starts guiding, calibrating first when there is no calibration for this side (`recalibrate`: the old one is measured again; after a flip that was seen to turn the mount over the calibration is turned over instead, `Command::StarGuideFlipped`). Returns
/// whether the guider guides. A request to stop or to hold (`stopped`) ends the wait and the guider.
pub async fn start(engine: &Handle, night: &Night, recalibrate: bool, stopped: &(dyn Fn() -> bool + Sync)) -> bool {
    let st = engine.status_now();
    if st.guide_camera.is_none() {
        return false;
    }
    night.guide_down.store(false, Ordering::Relaxed);
    if !recalibrate && matches!(state(&st), "guiding" | "selecting" | "lost" | "waiting_camera") {
        return true;
    }
    if active(&st) {
        let _ = engine.call(Command::StarGuideStop).await;
    }
    let st = engine.status_now();
    // a loaded calibration is tried first: the engine refuses one of the other side (a manual Start is checked the same way), and then it is measured again
    let mut need = recalibrate || !st.guide.as_ref().is_some_and(|g| g.calibrated);
    let mut started = None;
    if !need {
        night.guided_by_run.store(true, Ordering::Relaxed);
        match engine.call(Command::StarGuideStart { source: None }).await {
            Ok(_) => started = Some(Ok(())),
            Err(e) if other_side_refusal(&e) => {
                crate::nightrun::note(night, "guiding_calibration_other_side", json!({}));
                need = true;
            }
            Err(e) => started = Some(Err(e)),
        }
    }
    if need {
        let mut ok = false;
        for attempt in 1..=CALIBRATION_ATTEMPTS {
            if stopped() || night.stop.load(Ordering::Relaxed) {
                return false;
            }
            tell(night, "run.guide_calibrating", &[("attempt", attempt.to_string())]);
            let before = engine.status_now().guide.and_then(|g| g.calibration).and_then(|c| c.at_unix);
            night.guided_by_run.store(true, Ordering::Relaxed);
            if let Err(e) = engine.call(Command::StarGuideCalibrate).await {
                crate::nightrun::note(night, "guiding_calibration_refused", json!({"why": e, "attempt": attempt}));
                tokio::time::sleep(POLL * 4).await;
                continue;
            }
            // the call starts it: wait for it to end (a stop ends it at once)
            tokio::time::sleep(POLL * 2).await;
            if !until(night, CALIBRATE_LIMIT, stopped, engine, |s| state(s) != "calibrating").await {
                let _ = engine.call(Command::StarGuideStop).await;
                return false;
            }
            let now = engine.status_now().guide;
            let after = now.as_ref().and_then(|g| g.calibration.as_ref()).and_then(|c| c.at_unix);
            if now.is_some_and(|g| g.calibrated) && (before.is_none() || after != before) {
                ok = true;
                break;
            }
            crate::nightrun::note(night, "guiding_calibration_failed", json!({"attempt": attempt}));
        }
        if !ok {
            crate::nightrun::note(night, "guiding_failed", json!({"why": "calibration"}));
            night.guide_down.store(true, Ordering::Relaxed);
            tell(night, "run.guide_failed", &[]);
            return false;
        }
        crate::nightrun::note(night, "guiding_calibrated", json!({}));
    }
    night.guided_by_run.store(true, Ordering::Relaxed);
    let began = match started.take() { Some(r) => r, None => engine.call(Command::StarGuideStart { source: None }).await.map(|_| ()) };
    if let Err(e) = began {
        crate::nightrun::note(night, "guiding_failed", json!({"why": e}));
        night.guide_down.store(true, Ordering::Relaxed);
        tell(night, "run.guide_failed", &[]);
        return false;
    }
    tell(night, "run.guide_starting", &[]);
    let up = until(night, START_LIMIT, stopped, engine, |s| matches!(state(s), "guiding" | "idle")).await && state(&engine.status_now()) == "guiding";
    if up {
        crate::nightrun::note(night, "guiding_started", json!({}));
    } else if stopped() || night.stop.load(Ordering::Relaxed) {
        let _ = engine.call(Command::StarGuideStop).await;
    } else {
        crate::nightrun::note(night, "guiding_failed", json!({"why": "no_stars"}));
        night.guide_down.store(true, Ordering::Relaxed);
        tell(night, "run.guide_failed", &[]);
    }
    up
}

/// Stops the guider (a stop, never a move). `why` is journalled. Nothing when it does not run.
pub async fn stop(engine: &Handle, night: &Night, why: &str) {
    if active(&engine.status_now()) {
        let r = engine.call(Command::StarGuideStop).await;
        crate::nightrun::note(night, "guiding_stopped", json!({"why": why, "ok": r.is_ok()}));
    }
}
