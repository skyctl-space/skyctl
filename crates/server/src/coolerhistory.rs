//! The cooler's history (deep sky, slice D4 of `docs/project/deep-sky/visual/build-plan.md`): sensor temperature, cooler power and target, one sample a
//! minute since the cooler was switched on, at most the last 8 hours. `GET /api/camera/cooler/history`.
//!
//! The samples are taken from the published status by a task of the HTTP side: the engine and the camera are not asked for anything, so a capture and
//! the USB bus see no difference. In memory only; it starts empty after a restart.

use crate::api::AppState;
use crate::status::Status;
use axum::extract::State;
use axum::Json;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

/// One sample a minute, 8 hours.
pub const CAP: usize = 8 * 60;
const EVERY_MS: i64 = 60_000;
/// How often the status is looked at: a switch on or off is seen within this.
const LOOK: std::time::Duration = std::time::Duration::from_secs(5);

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Sample {
    /// Unix milliseconds (UTC).
    pub t: i64,
    pub temp_c: Option<f64>,
    pub power_pct: Option<f64>,
    pub target_c: Option<f64>,
}

#[derive(Default)]
struct Inner {
    /// `driver/id` of the camera the samples are of.
    camera: Option<String>,
    on: bool,
    on_since: Option<i64>,
    samples: VecDeque<Sample>,
}

#[derive(Default)]
pub struct CoolerHistory {
    inner: Mutex<Inner>,
}

impl CoolerHistory {
    /// One look at the status at `now`. A camera that closed keeps its history (a USB drop is not the end of the night); another camera, or the
    /// cooler switched on again, starts a new one. Nothing is added while the cooler is off or the status is old (a stalled engine).
    pub fn note(&self, s: &Status, now: i64) {
        let Some(cam) = s.camera.as_ref() else { return };
        if s.engine_stalled_s.is_some() { return; }
        let key = format!("{}/{}", cam.driver, cam.id);
        let mut h = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if h.camera.as_deref() != Some(key.as_str()) { *h = Inner { camera: Some(key), ..Default::default() }; }
        let c = &cam.cooler;
        if !(c.available && c.on) { h.on = false; return; }
        if !h.on {
            h.on = true;
            h.on_since = Some(now);
            h.samples.clear();
        }
        if h.samples.back().is_some_and(|l| now - l.t < EVERY_MS) { return; }
        h.samples.push_back(Sample { t: now, temp_c: cam.temperature_c.or(c.temp_c), power_pct: c.power_pct, target_c: c.target_c });
        while h.samples.len() > CAP { h.samples.pop_front(); }
    }

    pub fn view(&self) -> Value {
        let h = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        json!({ "on": h.on, "on_since_unix_ms": h.on_since, "samples": h.samples })
    }
}

/// The task that looks at the status. It ends with the engine.
pub fn spawn(engine: crate::engine::Handle, history: Arc<CoolerHistory>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        loop {
            if engine.status.has_changed().is_err() { return; }
            history.note(&engine.status_now(), chrono::Utc::now().timestamp_millis());
            tokio::time::sleep(LOOK).await;
        }
    })
}

/// `GET /api/camera/cooler/history` (tag `read`).
pub async fn get(State(st): State<AppState>) -> Json<Value> {
    Json(st.opts.cooler_history.view())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::status::CameraStatus;

    fn status(id: &str, on: bool, temp: f64) -> Status {
        let mut c = CameraStatus { driver: "sim".into(), id: id.into(), temperature_c: Some(temp), ..Default::default() };
        c.cooler.available = true;
        c.cooler.on = on;
        c.cooler.target_c = Some(-10.0);
        c.cooler.power_pct = Some(40.0);
        Status { camera: Some(c), ..Default::default() }
    }

    fn len(h: &CoolerHistory) -> usize { h.view()["samples"].as_array().unwrap().len() }

    #[test]
    fn one_sample_a_minute_while_the_cooler_is_on_and_a_new_history_when_it_is_switched_on_again() {
        let h = CoolerHistory::default();
        h.note(&status("a", false, 20.0), 0);
        assert_eq!(len(&h), 0, "off: nothing");
        h.note(&status("a", true, 19.0), 1_000);
        h.note(&status("a", true, 18.0), 30_000);
        h.note(&status("a", true, 15.0), 61_000);
        assert_eq!(len(&h), 2);
        h.note(&status("a", false, 15.0), 200_000);
        assert_eq!((len(&h), h.view()["on"].as_bool()), (2, Some(false)), "switched off: kept, not added to");
        h.note(&Status::default(), 300_000);
        assert_eq!(len(&h), 2, "a camera that closed keeps its history");
        h.note(&status("a", true, 14.0), 400_000);
        assert_eq!((len(&h), h.view()["on_since_unix_ms"].as_i64()), (1, Some(400_000)));
        h.note(&status("b", false, 14.0), 500_000);
        assert_eq!(len(&h), 0, "another camera");
    }

    #[test]
    fn eight_hours_are_kept() {
        let h = CoolerHistory::default();
        for i in 0..(CAP as i64 + 30) { h.note(&status("a", true, -10.0), i * 60_000); }
        assert_eq!(len(&h), CAP);
    }

    #[test]
    fn a_stalled_engine_adds_nothing() {
        let h = CoolerHistory::default();
        let mut s = status("a", true, 1.0);
        s.engine_stalled_s = Some(9.0);
        h.note(&s, 0);
        assert_eq!(len(&h), 0);
    }
}
