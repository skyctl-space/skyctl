//! Solve, sync, re-centre on a catalogue object (the unguided night's step 2, `docs/project/deep-sky-unguided-gaps-2026-12-17.md`).
//!
//! A Go to lands some arcminutes off: the mount's model is not perfect. The loop is what a person does by hand: Go to the object, take a picture,
//! plate solve it, and when the solved centre is farther from where the mount thinks it points than the tolerance, tell the mount where it really is
//! (a sync) and Go to the object again, then solve again, until the offset is within the tolerance or the rounds are used up.
//!
//! It sits in the HTTP layer beside `night.rs` (the engine is frozen for features, ADR 0068) and uses only what the engine already offers: the
//! server's own Go to (`gotoapi::goto`, so the Sun guard, the ticket and the limits of ADR 0070 hold for every round: the loop never carries a
//! near-Sun override), `Expose`, `PlateSolve` and `SolveSync`. Nothing here talks to a device.

use crate::aim::{Aim, Offset};
use crate::api::{error_body, AppState};
use crate::engine::Command;
use crate::gotoapi::GotoBody;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const DEFAULT_TOLERANCE_ARCMIN: f64 = 2.0;
pub const TOLERANCE_RANGE: std::ops::RangeInclusive<f64> = 0.2..=60.0;
pub const DEFAULT_ROUNDS: u32 = 4;
pub const MAX_ROUNDS: u32 = 8;

const POLL: Duration = Duration::from_millis(200);
/// A Go to that has not ended after this long is given up on (the mount is stopped).
const GOTO_LIMIT: Duration = Duration::from_secs(20 * 60);
/// An exposure is waited for its length plus this.
const EXPOSE_SLACK: Duration = Duration::from_secs(60);
/// The solver is given 120 s by the engine; the loop waits a little longer than that.
const SOLVE_LIMIT: Duration = Duration::from_secs(150);

#[derive(Clone, Debug, Deserialize)]
pub struct RecentreRequest {
    /// `dso:`, `star:`, `user:` of the catalogue or the person's store (the server finds the position, ADR 0070 R1). A body is refused: it moves.
    pub object_id: String,
    /// Centre this many arcminutes east of the object (toward increasing right ascension), -600 to 600.
    pub offset_east_arcmin: Option<f64>,
    /// And this many north of it, -600 to 600.
    pub offset_north_arcmin: Option<f64>,
    /// A mosaic panel of the run's own (ADR 0092): never read from a request.
    #[serde(skip)]
    pub panel: Option<crate::mosaic::PanelPoint>,
    /// Moving the mount needs it, as a Go to does.
    #[serde(default)]
    pub confirm: bool,
    /// Arcminutes between the solved centre and where the mount points that count as centred. Default 2.
    pub tolerance_arcmin: Option<f64>,
    /// How many solves at most (the first one is right after the Go to). Default 4.
    pub max_rounds: Option<u32>,
    /// Seconds of each picture; left out, the camera's exposure as it is.
    pub exposure_s: Option<f64>,
    #[serde(default)]
    pub allow_unsynced_clock: bool,
}

impl RecentreRequest {
    fn aim(&self) -> Aim {
        Aim::new(&self.object_id, Offset { panel: self.panel, ..Offset::new(self.offset_east_arcmin, self.offset_north_arcmin) })
    }
}

/// What the page reads (`status.recentre`).
#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct RecentreStatus {
    /// "running", "done" (centred), "stopped" (by you) or "failed".
    pub phase: &'static str,
    /// What it is doing: "goto", "exposing", "solving" or "syncing" (while running).
    pub stage: &'static str,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_params: Option<serde_json::Map<String, serde_json::Value>>,
    pub object_id: String,
    pub round: u32,
    pub max_rounds: u32,
    pub tolerance_arcmin: f64,
    /// The offset of each solve so far, arcminutes: how far the picture's centre was from where the mount said.
    pub offsets_arcmin: Vec<f64>,
    pub started_unix: f64,
    pub ended_unix: Option<f64>,
}

fn unix_now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

type Say = (String, Option<String>, Option<serde_json::Map<String, serde_json::Value>>);
fn say(key: &str, params: &[(&str, String)]) -> Say {
    (crate::msg::keyed(key, params), Some(key.to_string()), Some(crate::msg::params_object(params)))
}
fn plain(e: String) -> Say {
    let key = crate::msg::lookup(&e);
    (e, key.as_ref().map(|k| k.0.clone()), key.map(|k| k.1))
}

/// The four things the loop asks of the box. The real one talks to the engine; a test has its own, so the rule (tolerance, rounds, stop) is tested
/// without a mount.
pub trait Ops {
    /// Go to the object and wait until the mount is there.
    async fn goto(&self) -> Result<(), String>;
    /// Take a picture, solve it and give the offset in arcminutes.
    async fn look(&self) -> Result<f64, String>;
    /// Tell the mount where the last solve says it points.
    async fn sync(&self) -> Result<(), String>;
    fn stopped(&self) -> bool;
    fn progress(&self, f: &mut dyn FnMut(&mut RecentreStatus));
}

/// The loop. Ends the status in `done`, `stopped` or `failed`.
pub async fn run_loop<O: Ops>(ops: &O, tolerance: f64, max_rounds: u32) {
    let end = |phase: &'static str, m: Say| ops.progress(&mut |s| {
        s.phase = phase;
        s.stage = "";
        s.ended_unix = Some(unix_now());
        (s.message, s.message_key, s.message_params) = m.clone();
    });
    let stage = |name: &'static str, round: u32| ops.progress(&mut |s| { s.stage = name; s.round = round; });
    stage("goto", 0);
    if let Err(e) = ops.goto().await { return end(if ops.stopped() { "stopped" } else { "failed" }, if ops.stopped() { say("night.recentre_stopped", &[]) } else { plain(e) }); }
    for round in 1..=max_rounds {
        if ops.stopped() { return end("stopped", say("night.recentre_stopped", &[])); }
        stage("exposing", round);
        let offset = match ops.look().await {
            Ok(o) => o,
            Err(e) => return end(if ops.stopped() { "stopped" } else { "failed" }, if ops.stopped() { say("night.recentre_stopped", &[]) } else { plain(e) }),
        };
        ops.progress(&mut |s| s.offsets_arcmin.push((offset * 100.0).round() / 100.0));
        if offset <= tolerance {
            return end("done", say("night.recentre_done", &[("offset", format!("{offset:.1}")), ("rounds", round.to_string())]));
        }
        if round == max_rounds {
            return end("failed", say("night.recentre_not_centred", &[("offset", format!("{offset:.1}")), ("rounds", round.to_string()), ("tolerance", format!("{tolerance:.1}"))]));
        }
        if ops.stopped() { return end("stopped", say("night.recentre_stopped", &[])); }
        stage("syncing", round);
        if let Err(e) = ops.sync().await { return end("failed", plain(e)); }
        stage("goto", round);
        if let Err(e) = ops.goto().await { return end(if ops.stopped() { "stopped" } else { "failed" }, if ops.stopped() { say("night.recentre_stopped", &[]) } else { plain(e) }); }
    }
}

/// The server's own Go to an object by id, and the wait until the mount is there (the Sun guard and the limits of ADR 0070 hold; a refusal is the error).
/// `stop` is asked while waiting. On a stop or a timeout the caller stops the mount.
pub(crate) async fn goto_and_wait(st: &AppState, aim: &Aim, allow_unsynced_clock: bool, stop: &(dyn Fn() -> bool + Sync)) -> Result<(), String> {
    let body = GotoBody { object_id: Some(aim.object_id.clone()), offset_east_arcmin: Some(aim.offset.east_arcmin), offset_north_arcmin: Some(aim.offset.north_arcmin), panel: aim.offset.panel, confirm: true, allow_unsynced_clock, ..Default::default() };
    let r = crate::gotoapi::goto(State(st.clone()), Some(Json(body))).await;
    if r.status() != StatusCode::OK {
        let bytes = axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap_or_default();
        let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap_or_default();
        return Err(v["error"].as_str().unwrap_or("the Go to was refused").to_string());
    }
    // the Go to is in the engine's hands once it answers; wait for it to start (a short one may be over before we look) and to end
    let t0 = Instant::now();
    let mut saw = false;
    loop {
        if stop() { return Err(crate::msg::keyed("night.recentre_stopped", &[])); }
        let s = st.engine.status_now();
        saw |= s.goto.is_some();
        if s.goto.is_none() && (saw || t0.elapsed() > Duration::from_secs(3)) && s.mount.as_ref().is_none_or(|m| m.slewing != Some(true)) { return Ok(()); }
        if t0.elapsed() > GOTO_LIMIT { return Err(crate::msg::keyed("night.recentre_timeout", &[("what", "goto".to_string())])); }
        tokio::time::sleep(POLL).await;
    }
}

/// What the mount's own geometry says a Go to to the aim would do to the pier side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TurnCheck {
    /// The telescope would end on the other side of the pier.
    Turns,
    /// The Go to would keep the side it is on.
    Stays,
    /// The driver does not say (it cannot, or nothing was read yet), or the Go to would be refused: the flip is then tried as it always was.
    Unknown,
}

/// The server's own Go to to the aim, asked as a check only (`check_only`: nothing moves and nothing is sent to the mount): does the driver say it would turn the
/// telescope over? The Sun guard, the limits and the clock rule are those of the real Go to, so a Go to that would be refused says `Unknown` and the flip meets the refusal itself.
pub(crate) async fn would_turn_over(st: &AppState, aim: &Aim, allow_unsynced_clock: bool) -> TurnCheck {
    let body = GotoBody { object_id: Some(aim.object_id.clone()), offset_east_arcmin: Some(aim.offset.east_arcmin), offset_north_arcmin: Some(aim.offset.north_arcmin), panel: aim.offset.panel, check_only: true, allow_unsynced_clock, ..Default::default() };
    let r = crate::gotoapi::goto(State(st.clone()), Some(Json(body))).await;
    if r.status() != StatusCode::OK { return TurnCheck::Unknown }
    let bytes = axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap_or_default();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap_or_default();
    // the recording that runs between two frames is the one reason a check refuses that is not the flip's: the flip pauses it first
    if v["would"] == "refuse" && v["reason_key"] != "error.a_capture_is_running" { return TurnCheck::Unknown }
    match v["flip"].as_bool() { Some(true) => TurnCheck::Turns, Some(false) => TurnCheck::Stays, None => TurnCheck::Unknown }
}

/// Is this the error of a Go to that did not end in time (a mount that did not do what it was told), not a refusal?
pub(crate) fn goto_timed_out(e: &str) -> bool {
    crate::msg::lookup(e).is_some_and(|k| k.0 == "night.recentre_timeout")
}

/// The loop for the night's own use (after a meridian flip): the same as `POST /api/night/recentre`, run to its end here. `Ok` when centred; the reason
/// when it was not (the picture could not be taken, the solve failed, the offset stayed over the tolerance).
pub(crate) async fn run_for(st: &AppState, aim: &Aim, allow_unsynced_clock: bool, exposure_s: f64) -> Result<(), String> {
    run_within(st, aim, allow_unsynced_clock, exposure_s, DEFAULT_TOLERANCE_ARCMIN).await
}

/// `run_for` with its own tolerance (the drift check of a plan run).
pub(crate) async fn run_within(st: &AppState, aim: &Aim, allow_unsynced_clock: bool, exposure_s: f64, tolerance: f64) -> Result<(), String> {
    let night = st.opts.night.clone();
    {
        let mut g = night.recentre.lock().unwrap_or_else(|e| e.into_inner());
        if g.as_ref().is_some_and(|s| s.phase == "running") {
            return Err(crate::msg::keyed("error.night.recentre_running", &[]));
        }
        if !st.engine.status_now().camera.as_ref().is_some_and(|c| c.manual_exposure) {
            return Err(crate::msg::keyed("error.night.recentre_still", &[]));
        }
        let (message, message_key, message_params) = say("night.recentre_starting", &[]);
        night.recentre_stop.store(false, Ordering::Relaxed);
        *g = Some(RecentreStatus { phase: "running", stage: "goto", message, message_key, message_params, object_id: aim.object_id.clone(), round: 0, max_rounds: DEFAULT_ROUNDS, tolerance_arcmin: tolerance, offsets_arcmin: vec![], started_unix: unix_now(), ended_unix: None });
    }
    let real = Real { st: st.clone(), seconds: Some(exposure_s), req: RecentreRequest { object_id: aim.object_id.clone(), offset_east_arcmin: Some(aim.offset.east_arcmin), offset_north_arcmin: Some(aim.offset.north_arcmin), panel: aim.offset.panel, confirm: true, tolerance_arcmin: None, max_rounds: None, exposure_s: Some(exposure_s), allow_unsynced_clock } };
    run_loop(&real, tolerance, DEFAULT_ROUNDS).await;
    let s = night.recentre.lock().unwrap_or_else(|e| e.into_inner()).clone();
    match s {
        Some(s) if s.phase == "done" => Ok(()),
        Some(s) => Err(s.message),
        None => Err("no answer".into()),
    }
}

/// One picture and a plate solve where the mount says it points, nothing moved and nothing synced: the offset in arcminutes between the solve and the
/// mount's own position (the proof of `unattended.rs`: a mount whose position the solve contradicts is never moved by itself).
pub(crate) async fn prove_position(st: &AppState, exposure_s: f64) -> Result<f64, String> {
    let real = Real { st: st.clone(), req: RecentreRequest { object_id: String::new(), offset_east_arcmin: None, offset_north_arcmin: None, panel: None, confirm: false, tolerance_arcmin: None, max_rounds: None, exposure_s: Some(exposure_s), allow_unsynced_clock: false }, seconds: Some(exposure_s) };
    real.look().await
}

/// The real one: the server's Go to and the engine's commands.
struct Real {
    st: AppState,
    req: RecentreRequest,
    seconds: Option<f64>,
}

impl Real {
    /// A best-effort command on the way out (stop the slew, cancel the solve).
    fn later(&self, c: Command) {
        let e = self.st.engine.clone();
        tokio::spawn(async move { let _ = e.call(c).await; });
    }

    fn stopped_flag(&self) -> bool { self.st.opts.night.recentre_stop.load(Ordering::Relaxed) }

    async fn until(&self, limit: Duration, what: &str, mut ready: impl FnMut(&crate::status::Status) -> bool) -> Result<(), String> {
        let t0 = Instant::now();
        loop {
            if self.stopped_flag() { return Err(crate::msg::keyed("night.recentre_stopped", &[])); }
            if ready(&self.st.engine.status_now()) { return Ok(()); }
            if t0.elapsed() > limit { return Err(crate::msg::keyed("night.recentre_timeout", &[("what", what.to_string())])); }
            tokio::time::sleep(POLL).await;
        }
    }
}

impl Ops for Real {
    async fn goto(&self) -> Result<(), String> {
        goto_and_wait(&self.st, &self.req.aim(), self.req.allow_unsynced_clock, &|| self.stopped_flag()).await
            .inspect_err(|_| self.later(Command::MountStop))
    }

    async fn look(&self) -> Result<f64, String> {
        if let Some(s) = self.seconds {
            self.st.engine.call(Command::SetControl { id: skyctl_core::camera::CTRL_EXPOSURE_US.into(), value: (s * 1e6).round() }).await?;
        }
        self.st.engine.call(Command::Expose).await?;
        let len = self.seconds.or_else(|| self.st.engine.status_now().camera.and_then(|c| c.controls.iter().find(|x| x.id == skyctl_core::camera::CTRL_EXPOSURE_US).map(|x| x.value / 1e6))).unwrap_or(10.0);
        let t0 = Instant::now();
        let mut saw = false;
        self.until(Duration::from_secs_f64(len) + EXPOSE_SLACK, "exposure", |s| {
            let exposing = s.camera.as_ref().is_some_and(|c| c.exposing);
            saw |= exposing;
            !exposing && (saw || t0.elapsed() > Duration::from_secs(5)) && s.camera.as_ref().is_some_and(|c| c.picture_ready)
        })
        .await?;
        let started = unix_now() - 1.0;
        self.st.engine.call(Command::PlateSolve { blind: false }).await?;
        let mut out: Option<Result<f64, String>> = None;
        self.until(SOLVE_LIMIT, "solve", |s| match s.solve.as_ref() {
            Some(v) if v.at_unix >= started && v.phase != "solving" => {
                out = Some(match (v.phase, v.offset_arcmin) {
                    ("solved", Some(o)) => Ok(o),
                    ("solved", None) => Err(crate::msg::keyed("night.recentre_no_position", &[])),
                    _ => Err(v.message.clone()),
                });
                true
            }
            _ => false,
        })
        .await
        .inspect_err(|_| self.later(Command::SolveCancel))?;
        out.unwrap_or_else(|| Err("no answer".into()))
    }

    async fn sync(&self) -> Result<(), String> {
        // the mount may still say it slews for a moment after the Go to ended: ask again for a few seconds
        let t0 = Instant::now();
        loop {
            match self.st.engine.call(Command::SolveSync { goto: None, allow_unsynced_clock: self.req.allow_unsynced_clock }).await {
                Ok(_) => return Ok(()),
                Err(e) if crate::msg::lookup(&e).is_some_and(|k| k.0 == "error.the_mount_is_moving_sync_when") && t0.elapsed() < Duration::from_secs(15) && !self.stopped_flag() => tokio::time::sleep(Duration::from_millis(500)).await,
                Err(e) => return Err(e),
            }
        }
    }

    fn stopped(&self) -> bool { self.stopped_flag() }

    fn progress(&self, f: &mut dyn FnMut(&mut RecentreStatus)) {
        if let Some(s) = self.st.opts.night.recentre.lock().unwrap_or_else(|e| e.into_inner()).as_mut() { f(s) }
    }
}

fn refuse(status: StatusCode, e: String) -> Response {
    (status, Json(error_body(&e))).into_response()
}

/// `POST /api/night/recentre`: starts the loop in the background and answers at once. It MOVES the mount (a Go to, then a sync and a Go to again): `confirm` is required.
pub async fn start(State(st): State<AppState>, Json(req): Json<RecentreRequest>) -> Response {
    if !req.confirm {
        return refuse(StatusCode::BAD_REQUEST, crate::msg::keyed("error.goto.needs_confirm", &[]));
    }
    if req.object_id.starts_with("body:") || !req.object_id.contains(':') {
        return refuse(StatusCode::BAD_REQUEST, crate::msg::keyed("error.night.recentre_object", &[]));
    }
    if !req.aim().offset.is_valid() {
        return refuse(StatusCode::BAD_REQUEST, crate::msg::keyed("error.goto.bad_offset", &[]));
    }
    let tolerance = req.tolerance_arcmin.unwrap_or(DEFAULT_TOLERANCE_ARCMIN);
    let rounds = req.max_rounds.unwrap_or(DEFAULT_ROUNDS);
    if !TOLERANCE_RANGE.contains(&tolerance) || rounds == 0 || rounds > MAX_ROUNDS || req.exposure_s.is_some_and(|e| !e.is_finite() || e <= 0.0 || e > crate::night::MAX_EXPOSURE_S) {
        return refuse(StatusCode::BAD_REQUEST, crate::msg::keyed("error.night.recentre_numbers", &[("max", MAX_ROUNDS.to_string())]));
    }
    let night = st.opts.night.clone();
    {
        let mut g = night.recentre.lock().unwrap_or_else(|e| e.into_inner());
        if g.as_ref().is_some_and(|s| s.phase == "running") {
            return refuse(StatusCode::CONFLICT, crate::msg::keyed("error.night.recentre_running", &[]));
        }
        let s0 = st.engine.status_now();
        if s0.capture.state != "idle" || s0.filter_plan.as_ref().is_some_and(|p| p.phase == "running") {
            return refuse(StatusCode::CONFLICT, crate::msg::keyed("error.a_recording_is_running", &[]));
        }
        if !s0.camera.as_ref().is_some_and(|c| c.manual_exposure) {
            return refuse(StatusCode::BAD_REQUEST, crate::msg::keyed("error.night.recentre_still", &[]));
        }
        let (message, message_key, message_params) = say("night.recentre_starting", &[]);
        night.recentre_stop.store(false, Ordering::Relaxed);
        *g = Some(RecentreStatus { phase: "running", stage: "goto", message, message_key, message_params, object_id: req.object_id.clone(), round: 0, max_rounds: rounds, tolerance_arcmin: tolerance, offsets_arcmin: vec![], started_unix: unix_now(), ended_unix: None });
    }
    let real = Arc::new(Real { st: st.clone(), seconds: req.exposure_s, req });
    tokio::spawn(async move { run_loop(&*real, tolerance, rounds).await });
    Json(json!({ "tolerance_arcmin": tolerance, "max_rounds": rounds })).into_response()
}

/// `POST /api/night/recentre/stop`: ends the loop (and stops the Go to or the solve it is waiting for).
pub async fn stop(State(st): State<AppState>) -> Response {
    let night = st.opts.night.clone();
    if !night.recentre.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|s| s.phase == "running") {
        return refuse(StatusCode::CONFLICT, crate::msg::keyed("error.night.recentre_not_running", &[]));
    }
    night.recentre_stop.store(true, Ordering::Relaxed);
    Json(json!({})).into_response()
}

/// `GET /api/night/recentre`: the same object as `status.recentre`.
pub async fn get(State(st): State<AppState>) -> Json<serde_json::Value> {
    Json(serde_json::to_value(st.opts.night.recentre.lock().unwrap_or_else(|e| e.into_inner()).clone()).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use skyctl_tracking as _;

    /// A box that answers from a list: the offsets of the solves, and a Go to that may fail.
    struct Fake {
        offsets: Mutex<Vec<f64>>,
        log: Mutex<Vec<&'static str>>,
        status: Mutex<RecentreStatus>,
        stop_after_looks: Option<usize>,
        fail_sync: bool,
    }
    impl Fake {
        fn new(offsets: &[f64]) -> Fake {
            let st = RecentreStatus { phase: "running", stage: "goto", message: String::new(), message_key: None, message_params: None, object_id: "dso:M 31".into(), round: 0, max_rounds: 4, tolerance_arcmin: 2.0, offsets_arcmin: vec![], started_unix: 0.0, ended_unix: None };
            Fake { offsets: Mutex::new(offsets.to_vec()), log: Default::default(), status: Mutex::new(st), stop_after_looks: None, fail_sync: false }
        }
        fn log(&self) -> Vec<&'static str> { self.log.lock().unwrap().clone() }
    }
    impl Ops for Fake {
        async fn goto(&self) -> Result<(), String> { self.log.lock().unwrap().push("goto"); Ok(()) }
        async fn look(&self) -> Result<f64, String> {
            self.log.lock().unwrap().push("look");
            let mut o = self.offsets.lock().unwrap();
            if o.is_empty() { Err("the solve failed".into()) } else { Ok(o.remove(0)) }
        }
        async fn sync(&self) -> Result<(), String> { self.log.lock().unwrap().push("sync"); if self.fail_sync { Err("sync refused".into()) } else { Ok(()) } }
        fn stopped(&self) -> bool { self.stop_after_looks.is_some_and(|n| self.log().iter().filter(|l| **l == "look").count() >= n) }
        fn progress(&self, f: &mut dyn FnMut(&mut RecentreStatus)) { f(&mut self.status.lock().unwrap()) }
    }

    #[tokio::test]
    async fn a_miss_is_synced_and_gone_to_again_until_it_is_within_the_tolerance() {
        let f = Fake::new(&[11.0, 3.5, 0.8]);
        run_loop(&f, 2.0, 4).await;
        assert_eq!(f.log(), ["goto", "look", "sync", "goto", "look", "sync", "goto", "look"]);
        let s = f.status.lock().unwrap().clone();
        assert_eq!((s.phase, s.offsets_arcmin), ("done", vec![11.0, 3.5, 0.8]));
        assert!(s.message.contains("0.8"), "{}", s.message);
    }

    #[tokio::test]
    async fn already_centred_after_the_first_go_to_syncs_nothing() {
        let f = Fake::new(&[1.2]);
        run_loop(&f, 2.0, 4).await;
        assert_eq!(f.log(), ["goto", "look"]);
        assert_eq!(f.status.lock().unwrap().phase, "done");
    }

    #[tokio::test]
    async fn the_rounds_are_used_up_and_the_last_offset_is_said_without_a_last_sync() {
        let f = Fake::new(&[30.0, 20.0, 10.0]);
        run_loop(&f, 2.0, 3).await;
        assert_eq!(f.log().iter().filter(|l| **l == "look").count(), 3);
        assert_eq!(f.log().last(), Some(&"look"));
        let s = f.status.lock().unwrap().clone();
        assert_eq!(s.phase, "failed");
        assert!(s.message.contains("10.0") && s.message.contains('3'), "{}", s.message);
    }

    #[tokio::test]
    async fn a_failed_solve_or_sync_ends_it_with_the_reason() {
        let f = Fake::new(&[]);
        run_loop(&f, 2.0, 4).await;
        let s = f.status.lock().unwrap().clone();
        assert_eq!((s.phase, s.message.as_str()), ("failed", "the solve failed"));
        let mut f = Fake::new(&[9.0]);
        f.fail_sync = true;
        run_loop(&f, 2.0, 4).await;
        assert_eq!(f.status.lock().unwrap().message, "sync refused");
    }

    #[tokio::test]
    async fn stop_ends_it_before_the_mount_is_synced_again() {
        let mut f = Fake::new(&[9.0, 9.0]);
        f.stop_after_looks = Some(1);
        run_loop(&f, 2.0, 4).await;
        assert!(!f.log().contains(&"sync"), "{:?}", f.log());
        assert_eq!(f.status.lock().unwrap().phase, "stopped");
    }

    // ---- the real thing, on the simulators (an engine, a mount, a camera, the sky pack)

    use tower::ServiceExt;

    async fn rig(name: &str) -> (axum::Router, crate::engine::Handle, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("skyctl-recentre-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        skyctl_sky::testpack::write_test_pack(&dir.join("pack")).unwrap();
        let storage = Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (h, _t) = crate::engine::spawn(storage.clone(), Default::default(), Default::default());
        let sky = Arc::new(crate::skyapi::Sky::with_pool(vec![dir.join("pack")], crate::skyapi::SkyPool::new(2, 8)).with_store(crate::skystore::SkyStore::memory().unlimited()));
        let opts = crate::api::Options { sky, ..Default::default() };
        let app = crate::api::router(AppState { engine: h.clone(), storage, stretch: Default::default(), demand: Default::default(), access: crate::access_http::Access::temp(), opts }, dir.clone());
        // a place where M 31 never sets, a mount, a camera in Still mode, and a clock nobody doubts
        h.call(Command::SetSite { latitude: 60.0, longitude: 10.0 }).await.unwrap();
        h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
        h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
        h.call(Command::SetProfile { id: "other".into() }).await.unwrap();
        let t0 = Instant::now();
        while h.status_now().camera.is_none_or(|c| c.width == 0) || !h.status_now().solver.ready { assert!(t0.elapsed().as_secs() < 30, "no picture or no solver: {:?}", h.status_now().solver.reason); tokio::time::sleep(Duration::from_millis(100)).await; }
        h.call(Command::SetManualExposure { enabled: true }).await.unwrap();
        (app, h, dir)
    }

    async fn post(app: &axum::Router, path: &str, body: serde_json::Value) -> (StatusCode, serde_json::Value) {
        let req = axum::http::Request::builder().method("POST").uri(path).header("content-type", "application/json").body(axum::body::Body::from(body.to_string())).unwrap();
        let r = app.clone().oneshot(req).await.unwrap();
        let st = r.status();
        let b = axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap();
        (st, serde_json::from_slice(&b).unwrap_or_default())
    }

    async fn get_state(app: &axum::Router) -> serde_json::Value {
        let req = axum::http::Request::builder().uri("/api/night/recentre").body(axum::body::Body::empty()).unwrap();
        let b = axum::body::to_bytes(app.clone().oneshot(req).await.unwrap().into_body(), 1 << 20).await.unwrap();
        serde_json::from_slice(&b).unwrap_or_default()
    }

    async fn finished(app: &axum::Router, secs: u64) -> serde_json::Value {
        let t0 = Instant::now();
        loop {
            let v = get_state(app).await;
            if v["phase"] != "running" { return v }
            assert!(t0.elapsed().as_secs() < secs, "still running: {v}");
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn the_loop_goes_to_an_object_solves_and_ends_centred_on_the_simulators() {
        let _g = crate::eclipse_tests::SOLVE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        crate::platesolve::set_sim_sky(None);
        let (app, h, dir) = rig("centred").await;
        // refused without the confirmation, for a body, and with silly numbers
        assert_eq!(post(&app, "/api/night/recentre", json!({ "object_id": "dso:M 31" })).await.0, StatusCode::BAD_REQUEST);
        assert_eq!(post(&app, "/api/night/recentre", json!({ "object_id": "body:Moon", "confirm": true })).await.0, StatusCode::BAD_REQUEST);
        assert_eq!(post(&app, "/api/night/recentre", json!({ "object_id": "dso:M 31", "confirm": true, "max_rounds": 99 })).await.0, StatusCode::BAD_REQUEST);
        let (s, v) = post(&app, "/api/night/recentre", json!({ "object_id": "dso:M 31", "confirm": true, "exposure_s": 1.0, "allow_unsynced_clock": true })).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        // a second one while it runs is a conflict
        let (s, _) = post(&app, "/api/night/recentre", json!({ "object_id": "dso:M 31", "confirm": true, "allow_unsynced_clock": true })).await;
        assert_eq!(s, StatusCode::CONFLICT);
        let last = finished(&app, 180).await;
        assert_eq!(last["phase"], "done", "{last}");
        assert!(last["offsets_arcmin"][0].as_f64().unwrap() <= 2.0, "{last}");
        // the mount really went there: M 31 is at 0.7 h
        let p = h.status_now().mount.unwrap().pointing.unwrap();
        assert!((p.ra_hours - 0.71).abs() < 0.1 && (p.dec_deg - 41.3).abs() < 1.0, "the mount is at {} h {} deg", p.ra_hours, p.dec_deg);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_picture_that_points_off_is_synced_and_the_object_gone_to_again() {
        let _g = crate::eclipse_tests::SOLVE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        crate::platesolve::set_sim_sky(None);
        let (app, h, dir) = rig("off").await;
        let (s, v) = post(&app, "/api/night/recentre", json!({ "object_id": "dso:M 31", "confirm": true, "exposure_s": 1.0, "allow_unsynced_clock": true, "tolerance_arcmin": 2.0 })).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        // the first picture really points 0.15 degrees (9 arcminutes) east of where the mount says; after the sync the sky is the mount's own again
        let mut bent = false;
        let last = loop {
            let v = get_state(&app).await;
            if v["phase"] != "running" { break v }
            if !bent && v["stage"] == "exposing" && v["round"] == 1 {
                let p = h.status_now().mount.unwrap().pointing.unwrap();
                crate::platesolve::set_sim_sky(Some((p.ra_hours + 0.15 / 15.0, p.dec_deg)));
                bent = true;
            } else if bent && v["stage"] == "goto" && v["round"] == 1 {
                crate::platesolve::set_sim_sky(None);
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        };
        crate::platesolve::set_sim_sky(None);
        assert_eq!(last["phase"], "done", "{last}");
        let offs: Vec<f64> = last["offsets_arcmin"].as_array().unwrap().iter().map(|o| o.as_f64().unwrap()).collect();
        assert!(offs.len() == 2 && offs[0] > 5.0 && offs[1] <= 2.0, "{offs:?}");
        let ev = h.journal.since(0, 5000).events;
        assert!(ev.iter().any(|e| e["event"] == "mount_sync" && e["detail"]["source"] == "plate_solve"), "the mount was synced to the solution");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn stop_ends_the_loop_and_a_second_stop_is_refused() {
        let _g = crate::eclipse_tests::SOLVE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        crate::platesolve::set_sim_sky(None);
        crate::platesolve::set_sim_delay_ms(5000);
        let (app, _h, dir) = rig("stop").await;
        assert_eq!(post(&app, "/api/night/recentre/stop", json!({})).await.0, StatusCode::CONFLICT);
        let (s, v) = post(&app, "/api/night/recentre", json!({ "object_id": "dso:M 31", "confirm": true, "exposure_s": 1.0, "allow_unsynced_clock": true })).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        assert_eq!(post(&app, "/api/night/recentre/stop", json!({})).await.0, StatusCode::OK);
        let last = finished(&app, 60).await;
        crate::platesolve::set_sim_delay_ms(0);
        assert_eq!(last["phase"], "stopped", "{last}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
