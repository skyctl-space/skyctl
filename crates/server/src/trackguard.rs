//! A run that waits for a person, or that an error ended by itself, is not left tracking for ever (error-handling.md, question 6, owner 2026-12-21):
//! past the plan's flip limit tracking is switched off, the same stop the recovery prologue sends for a run that waits after a power cut (`runcheck.rs`)
//! and the executor sends for a wait for a start time (`planrun.rs`, `guard_tracking`). Nothing moves; a mount that is not tracking, not connected or
//! parked is left alone; a new run or a Resume owns the mount again and ends the guard.
//!
//! Which outcomes: the policy classes that exist today end a plan run as `failed` (a Go to that timed out, a flip that did not turn over, a camera that
//! did not come back, an unconfirmed stop, a position that cannot be trusted, a plan that cannot go on) and the mount-fault ones then WAIT for a
//! person. The classes that do not exist yet (`wait` from an error, an automatic `abort`) are not invented here.

use crate::api::AppState;
use crate::engine::Command;
use serde_json::json;
use std::time::Duration;

/// How often the guard looks.
pub const LOOK_S: u64 = 5;

/// Whether the mount must be stopped now: it tracks, and it is `limit_min` minutes or more past the meridian.
pub fn past_the_limit(st: &crate::status::Status, limit_min: f64) -> bool {
    limit_min.is_finite()
        && st.mount.as_ref().is_some_and(|m| m.tracking && m.park != Some(skyctl_core::ParkState::Parked))
        && crate::night::minutes_to_meridian(st).is_some_and(|m| m <= -limit_min)
}

/// Watches until the limit (then tracking off, once), or until something else owns the mount. `waiting_run`: the run that waits for Resume (its journal
/// gets a line); `None`: the run ended and nothing is journaled.
pub async fn guard(st: AppState, limit_min: f64, waiting_run: Option<String>) {
    let night = st.opts.night.clone();
    let store = night.runs.lock().unwrap_or_else(|e| e.into_inner()).clone().map(|d| crate::runstore::RunStore::in_state_dir(&d.state_dir));
    loop {
        tokio::time::sleep(Duration::from_secs(LOOK_S)).await;
        // a new run, a night plan, or a Resume: the mount is theirs now
        if night.plan_status().is_some_and(|p| p.phase == "running") {
            return;
        }
        if let (Some(id), Some(s)) = (&waiting_run, &store) {
            if !crate::runcheck::still_waiting(s, id) {
                return;
            }
        }
        let status = st.engine.status_now();
        if !status.mount.as_ref().is_some_and(|m| m.tracking) {
            return; // not tracking (switched off by somebody, parked, not connected): nothing to stop
        }
        if past_the_limit(&status, limit_min) {
            let r = st.engine.call(Command::MountTracking { enabled: Some(false), rate: None }).await;
            if let (Some(id), Some(s)) = (&waiting_run, &store) {
                crate::runcheck::line(s, id, "tracking_off_at_flip_limit", json!({"ok": r.is_ok(), "why": "wait"}), crate::runstore::Sync::Now);
            }
            return;
        }
    }
}

/// Starts the guard in the background when a run ended as an error or waits, and the mount still tracks.
pub fn after_failure(st: &AppState, limit_min: f64, waiting_run: Option<String>) {
    if !limit_min.is_finite() || !st.engine.status_now().mount.as_ref().is_some_and(|m| m.tracking) {
        return;
    }
    crate::bgtasks::spawn(&st.opts.night, guard(st.clone(), limit_min, waiting_run));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_tracking_mount_with_a_limit_can_be_past_it() {
        let s = crate::status::Status::default();
        assert!(!past_the_limit(&s, 15.0), "no mount");
        assert!(!past_the_limit(&s, f64::NAN), "no limit");
    }
}
