//! Mount faults the server can see from the status (error-handling.md, question 3: "a mount that did not do what it was told gets only stops until
//! a person has looked"). The engine raises a notice for each of them; this reads the notices and the mount's link, never the hardware, and never sends a
//! command (it only raises `Night::mount_fault`, and for a fault that makes more moves unsafe it asks the run to stop, so the executor ends it as `failed`
//! with the fault and runs its End area with stops only).
//!
//! | what the status shows                                                 | fault              | the run                          |
//! |-----------------------------------------------------------------------|--------------------|----------------------------------|
//! | notice `notice.the_mount_still_reports_moving_after` (stop unconfirmed) | `stop_unconfirmed` | ends as failed, then waits       |
//! | notice `notice.the_mount_came_back_but_it_may` (position untrusted)    | `position_untrusted` | ends as failed, then waits     |
//! | the mount's link down for `LINK_DOWN_S` after it was up                | `link_lost`        | goes on (frames keep coming), the marker is raised so that an End that comes later sends only stops |
//!
//! A Go to that timed out and a flip that did not turn over raise the marker where they happen (`planrun.rs`, `night.rs`).

use crate::engine::Handle;
use crate::night::Night;
use crate::status::Status;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

/// How long the mount's link may be down before it is a fault (a mount that reconnects in a moment is not).
pub const LINK_DOWN_S: f64 = 10.0;

/// A fault the status shows, and whether the run must stop for it.
#[derive(Debug, PartialEq)]
pub struct Seen {
    pub why: &'static str,
    pub stops_the_run: bool,
}

/// The newest notice id: notices up to it are history for a run that begins now.
pub fn baseline(st: &Status) -> u64 {
    st.notices.iter().map(|n| n.id).max().unwrap_or(0)
}

/// What the status says, for notices newer than `since` and a link that has been down for `link_down_s` (0 when it is up or was never there).
pub fn seen(st: &Status, since: u64, link_down_s: f64) -> Option<Seen> {
    for n in st.notices.iter().filter(|n| n.id > since) {
        match n.key.as_deref() {
            Some("notice.the_mount_still_reports_moving_after") => return Some(Seen { why: "stop_unconfirmed", stops_the_run: true }),
            Some("notice.the_mount_came_back_but_it_may") => return Some(Seen { why: "position_untrusted", stops_the_run: true }),
            _ => {}
        }
    }
    (link_down_s >= LINK_DOWN_S).then_some(Seen { why: "link_lost", stops_the_run: false })
}

/// Whether the mount's link is up in this status (None: no mount at all).
pub fn link_up(st: &Status) -> Option<bool> {
    st.mount.as_ref().map(|m| m.link_up)
}

/// The watcher: looks once a second until it is aborted. Returns the handle the caller aborts when the run is over.
pub fn spawn(engine: Handle, night: Arc<Night>) -> tokio::task::AbortHandle {
    let since = baseline(&engine.status_now());
    let h = tokio::spawn(async move {
        let mut down_since: Option<std::time::Instant> = None;
        let had_mount = engine.status_now().mount.is_some();
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            let st = engine.status_now();
            // a link that was up and is not now (the engine drops the mount when reads fail): counted from the first second it was seen down
            let down = had_mount && link_up(&st) != Some(true);
            down_since = if down { down_since.or(Some(std::time::Instant::now())) } else { None };
            let down_s = down_since.map(|t| t.elapsed().as_secs_f64()).unwrap_or(0.0);
            if let Some(s) = seen(&st, since, down_s) {
                crate::night::raise_mount_fault(&night, s.why);
                if s.stops_the_run && !night.stop.load(Ordering::Relaxed) {
                    night.stop.store(true, Ordering::Relaxed);
                }
            }
        }
    });
    h.abort_handle()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn st_with(notices: &[(u64, &str)]) -> Status {
        let mut s = Status::default();
        for (id, k) in notices {
            s.notices.push(crate::status::Notice { id: *id, level: "warning", text: String::new(), key: Some(k.to_string()), params: None, at: String::new(), acked: false });
        }
        s
    }

    #[test]
    fn the_notices_of_the_engine_are_the_faults_and_old_ones_are_history() {
        let s = st_with(&[(3, "notice.the_mount_still_reports_moving_after")]);
        assert_eq!(seen(&s, 3, 0.0), None, "a notice from before the run");
        assert_eq!(seen(&s, 2, 0.0), Some(Seen { why: "stop_unconfirmed", stops_the_run: true }));
        let s = st_with(&[(5, "notice.camera_stalled"), (6, "notice.the_mount_came_back_but_it_may")]);
        assert_eq!(seen(&s, 0, 0.0), Some(Seen { why: "position_untrusted", stops_the_run: true }));
        assert_eq!(baseline(&s), 6);
    }

    #[test]
    fn a_link_that_stays_down_raises_the_marker_but_does_not_stop_the_run() {
        let s = st_with(&[]);
        assert_eq!(seen(&s, 0, LINK_DOWN_S - 1.0), None);
        assert_eq!(seen(&s, 0, LINK_DOWN_S), Some(Seen { why: "link_lost", stops_the_run: false }));
    }
}
