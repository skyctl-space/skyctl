//! A camera stuck inside its driver, seen from a plan run (error-handling.md, question 10, owner 2026-12-21): the box does NOT restart its engine
//! (ADR 0052 stands); after `STALL_WAIT_S` seconds of `status.camera.stalled_s` the run goes to `wait`. The engine says the stall once (event and notice
//! `notice.camera_stalled`, `engine/inbox.rs`) and keeps `stalled_s` rising; this reads that number and nothing else, sends nothing to a device, and asks
//! the run to stop so that the executor ends it as a wait (nothing is moved, the cooler is left as it is, tracking goes off at the flip limit).
//! A camera that stays stuck for twice the exposure plus ten seconds is failed by the engine itself; with exposures longer than about a minute this
//! wait comes first.

use crate::engine::Handle;
use crate::night::Night;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

/// How long the camera may be stalled before the run waits.
pub const STALL_WAIT_S: f64 = 120.0;

/// Whether the status says the camera has been stalled long enough.
pub fn must_wait(st: &crate::status::Status) -> Option<f64> {
    st.camera.as_ref().and_then(|c| c.stalled_s).filter(|s| *s >= STALL_WAIT_S)
}

/// Looks once a second until the camera has been stalled for `STALL_WAIT_S`; then it records why and asks the run to stop. The caller aborts the handle
/// when the run is over.
pub fn spawn(engine: Handle, night: Arc<Night>) -> tokio::task::AbortHandle {
    let h = tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            if let Some(s) = must_wait(&engine.status_now()) {
                *night.camera_wait.lock().unwrap_or_else(|e| e.into_inner()) = Some(s.round() as u32);
                crate::nightrun::note(&night, "camera_stalled_wait", serde_json::json!({"stalled_s": s}));
                night.stop.store(true, Ordering::Relaxed);
                return;
            }
        }
    });
    h.abort_handle()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stall_is_waited_for_two_minutes() {
        let mut s = crate::status::Status::default();
        assert_eq!(must_wait(&s), None, "no camera");
        let mut c = crate::status::CameraStatus::default();
        c.stalled_s = Some(STALL_WAIT_S - 1.0);
        s.camera = Some(c.clone());
        assert_eq!(must_wait(&s), None);
        c.stalled_s = Some(STALL_WAIT_S);
        s.camera = Some(c);
        assert_eq!(must_wait(&s), Some(STALL_WAIT_S));
    }
}
