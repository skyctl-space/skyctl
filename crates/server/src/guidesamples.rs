//! The star guider's recent samples (deep sky, slice D1 of `docs/project/deep-sky/visual/build-plan.md`): one per guide frame measured while guiding, the
//! numbers the guide log has, in arcseconds, kept in memory for the guiding graph. `GET /api/guide/samples?since=<seq>`.
//!
//! The engine only pushes into the ring (a lock held for one push, never across a device call); the route reads it without the engine thread. Bounded
//! by age and by count. Nothing is written to disk (the guide log is the record) and it starts empty after a restart.

use crate::api::AppState;
use axum::extract::{Query, State};
use axum::Json;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;

/// How far back the ring goes.
pub const KEEP_MS: i64 = 30 * 60 * 1000;
/// The most samples kept, whatever the exposure (30 minutes of 0.5 s frames).
pub const CAP: usize = 3600;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Sample {
    /// 1, 2, 3...: the position since the server started (ask `since` the last one seen).
    pub seq: u64,
    /// Unix milliseconds (UTC) at which the frame was measured.
    pub t: i64,
    /// The error on the two guider axes, arcseconds. Null when the star was not found, or the guide camera has no focal length or pixel size.
    pub ra: Option<f64>,
    pub dec: Option<f64>,
    /// The guide star's signal to noise; null when it was not found.
    pub snr: Option<f64>,
    /// A dither was settling on this frame (its error is the move, not the guiding).
    pub dither: bool,
}

#[derive(Default)]
pub struct GuideSamples {
    ring: Mutex<(u64, VecDeque<Sample>)>,
}

impl GuideSamples {
    pub fn push(&self, t: i64, ra: Option<f64>, dec: Option<f64>, snr: Option<f64>, dither: bool) {
        let round = |v: Option<f64>| v.filter(|v| v.is_finite()).map(|v| (v * 1000.0).round() / 1000.0);
        let mut r = self.ring.lock().unwrap_or_else(|e| e.into_inner());
        r.0 += 1;
        let seq = r.0;
        r.1.push_back(Sample { seq, t, ra: round(ra), dec: round(dec), snr: round(snr), dither });
        while r.1.len() > CAP || r.1.front().is_some_and(|s| t - s.t > KEEP_MS) { r.1.pop_front(); }
    }

    /// The samples after `since`, not older than 30 minutes at `now`, and the last `seq` given out.
    pub fn since(&self, since: u64, now: i64) -> (Vec<Sample>, u64) {
        let r = self.ring.lock().unwrap_or_else(|e| e.into_inner());
        (r.1.iter().filter(|s| s.seq > since && now - s.t <= KEEP_MS).copied().collect(), r.0)
    }
}

/// `GET /api/guide/samples?since=<seq>&epoch=<id>` (tag `read`). An `epoch` that is not this run of the server's answers from the start of the ring.
pub async fn get(State(st): State<AppState>, Query(q): Query<HashMap<String, String>>) -> Json<Value> {
    let epoch = st.engine.journal.epoch().to_string();
    let changed = q.get("epoch").is_some_and(|e| *e != epoch);
    let since = if changed { 0 } else { q.get("since").and_then(|v| v.parse().ok()).unwrap_or(0) };
    let (samples, head) = st.engine.guide_samples.since(since, chrono::Utc::now().timestamp_millis());
    Json(json!({ "epoch": epoch, "head": head, "samples": samples }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sample_is_read_once_by_its_position_and_rounded() {
        let g = GuideSamples::default();
        g.push(1_000, Some(0.12345), Some(-0.5), Some(20.0), false);
        g.push(2_000, None, None, None, true);
        let (all, head) = g.since(0, 2_000);
        assert_eq!((all.len(), head, all[0].ra, all[1].dither), (2, 2, Some(0.123), true));
        assert_eq!(g.since(1, 2_000).0.len(), 1);
        assert!(g.since(2, 2_000).0.is_empty());
    }

    #[test]
    fn the_ring_is_bounded_by_age_and_by_count() {
        let g = GuideSamples::default();
        g.push(0, Some(1.0), Some(1.0), None, false);
        g.push(KEEP_MS + 1, Some(1.0), Some(1.0), None, false);
        assert_eq!(g.since(0, KEEP_MS + 1).0.len(), 1, "older than 30 minutes is dropped");
        assert!(g.since(0, 3 * KEEP_MS).0.is_empty(), "and never answered, also when nothing is pushed any more");
        for i in 0..CAP as i64 + 10 { g.push(KEEP_MS + 2 + i, None, None, None, false); }
        assert_eq!(g.since(0, KEEP_MS + 2 + CAP as i64 + 10).0.len(), CAP);
    }
}
