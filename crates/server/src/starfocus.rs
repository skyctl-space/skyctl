//! Autofocus on stars (the unguided night's step 3): the focuser is stepped through a sweep, a picture is taken at each position, the half-flux radius
//! of its stars ([`crate::starhfr`]) is measured, and the focuser goes to the minimum of the curve.
//!
//! The engine's own autofocus ([`crates/server/src/engine/focus.rs`]) scores surface texture for the Sun and the Moon and needs a fast stream; on stars
//! it means nothing. This one sits beside the engine (frozen for features, ADR 0068) and uses only commands the engine already has: `FocuserMove`,
//! `Expose`, `SaveLastExposure` (the picture is read back from the FITS file it writes on the capture drive: a dozen small files, kept as the record of the run).

use crate::api::{error_body, AppState};
use crate::engine::Command;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

const POLL: Duration = Duration::from_millis(200);
const SETTLE: Duration = Duration::from_millis(1000);
const MOVE_LIMIT: Duration = Duration::from_secs(120);
const EXPOSE_SLACK: Duration = Duration::from_secs(60);

#[derive(Clone, Debug, Deserialize)]
pub struct FocusRequest {
    /// Focuser steps over which the sweep goes (the whole width): left out, a tenth of the focuser's range, at least 200.
    pub span: Option<u32>,
    /// Positions in the sweep (odd, 5 to 15). Default 7.
    pub points: Option<u32>,
    /// Seconds of each picture; left out, the camera's exposure as it is.
    pub exposure_s: Option<f64>,
    /// After the first sweep finds the minimum, sweep again over a quarter of the span around it (the "finer pass") and go to the finer minimum.
    /// Default true; it is skipped when the quarter would be under 50 steps. A finer pass that fails leaves the first pass's result.
    pub then_finer: Option<bool>,
}

#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct StarFocusStatus {
    /// "running", "done", "stopped" or "failed".
    pub phase: &'static str,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_params: Option<serde_json::Map<String, serde_json::Value>>,
    /// One per position measured: `[position, hfr in pixels, stars]`.
    pub points: Vec<[f64; 3]>,
    pub planned: u32,
    /// Which sweep the points belong to (1, or 2 for the finer pass) and how many sweeps this run has.
    pub pass: u32,
    pub passes: u32,
    /// Where it went, and the radius the curve says is there (pixels).
    pub best: Option<u32>,
    pub best_hfr_px: Option<f64>,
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
    let k = crate::msg::lookup(&e);
    (e, k.as_ref().map(|k| k.0.clone()), k.map(|k| k.1))
}

/// The positions of a sweep: `points` of them over `span`, centred on `start`, rising (so every one is approached from below), kept inside `0..=max`.
pub fn positions(start: u32, span: u32, points: u32, max: u32) -> Vec<u32> {
    let n = points.max(2);
    let lo = (start as i64 - span as i64 / 2).clamp(0, max as i64);
    let hi = (lo + span as i64).clamp(0, max as i64);
    let lo = (hi - span as i64).clamp(0, max as i64);
    (0..n).map(|i| (lo + (hi - lo) * i as i64 / (n as i64 - 1)) as u32).collect()
}

#[derive(Debug, PartialEq)]
pub enum FitError {
    TooFew,
    /// The smallest radius is at an end of the sweep: the focus is outside it.
    AtAnEnd,
    /// The points do not bend like a focus curve.
    Flat,
}

/// Where the minimum is: a parabola through the lowest point and the two on each side, its vertex. `points` are `(position, hfr)`, rising.
pub fn fit(points: &[(f64, f64)]) -> Result<(f64, f64), FitError> {
    if points.len() < 5 { return Err(FitError::TooFew) }
    let (bi, _) = points.iter().enumerate().min_by(|a, b| a.1 .1.partial_cmp(&b.1 .1).unwrap_or(std::cmp::Ordering::Equal)).unwrap();
    if bi == 0 || bi == points.len() - 1 { return Err(FitError::AtAnEnd) }
    let lo = bi.saturating_sub(2);
    let hi = (bi + 2).min(points.len() - 1);
    let win = &points[lo..=hi];
    // least squares y = a x^2 + b x + c, x centred on the lowest point for the numbers' sake
    let x0 = points[bi].0;
    let (mut s0, mut s1, mut s2, mut s3, mut s4, mut t0, mut t1, mut t2) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for (x, y) in win {
        let x = (x - x0) / 1000.0;
        s0 += 1.0; s1 += x; s2 += x * x; s3 += x.powi(3); s4 += x.powi(4);
        t0 += y; t1 += x * y; t2 += x * x * y;
    }
    // solve [s4 s3 s2; s3 s2 s1; s2 s1 s0] [a b c] = [t2 t1 t0]
    let m = [[s4, s3, s2, t2], [s3, s2, s1, t1], [s2, s1, s0, t0]];
    let det3 = |m: [[f64; 3]; 3]| m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0]) + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
    let col = |k: usize| [[if k == 0 { m[0][3] } else { m[0][0] }, if k == 1 { m[0][3] } else { m[0][1] }, if k == 2 { m[0][3] } else { m[0][2] }], [if k == 0 { m[1][3] } else { m[1][0] }, if k == 1 { m[1][3] } else { m[1][1] }, if k == 2 { m[1][3] } else { m[1][2] }], [if k == 0 { m[2][3] } else { m[2][0] }, if k == 1 { m[2][3] } else { m[2][1] }, if k == 2 { m[2][3] } else { m[2][2] }]];
    let d = det3([[m[0][0], m[0][1], m[0][2]], [m[1][0], m[1][1], m[1][2]], [m[2][0], m[2][1], m[2][2]]]);
    if d.abs() < 1e-12 { return Err(FitError::Flat) }
    let (a, b, c) = (det3(col(0)) / d, det3(col(1)) / d, det3(col(2)) / d);
    if a <= 0.0 { return Err(FitError::Flat) }
    let xv = -b / (2.0 * a);
    let (xmin, xmax) = ((win[0].0 - x0) / 1000.0, (win[win.len() - 1].0 - x0) / 1000.0);
    if xv < xmin || xv > xmax { return Err(FitError::AtAnEnd) }
    Ok((x0 + xv * 1000.0, a * xv * xv + b * xv + c))
}

/// What the loop asks of the box. A test has its own.
pub trait Ops {
    /// The focuser's position now, and its largest.
    fn range(&self) -> (u32, u32);
    async fn move_to(&self, pos: u32) -> Result<(), String>;
    /// Take a picture and measure its stars: (hfr in pixels, stars).
    async fn measure(&self) -> Result<(f64, usize), String>;
    fn stopped(&self) -> bool;
    fn progress(&self, f: &mut dyn FnMut(&mut StarFocusStatus));
}

/// One sweep: `points` positions over `span` centred on `centre`, each approached from below, and the minimum of the curve (not yet moved to).
async fn sweep<O: Ops>(ops: &O, centre: u32, span: u32, points: u32, max: u32) -> Result<(f64, f64), Result<FitError, String>> {
    let plan = positions(centre, span, points, max);
    ops.progress(&mut |s| { s.planned = plan.len() as u32; s.points.clear(); });
    // a first move below the sweep, so the first position too is reached from below (the slack of the gears is taken up the same way every time)
    let lead = plan[0].saturating_sub(span / 4 + 50);
    ops.move_to(lead).await.map_err(Err)?;
    for p in &plan {
        if ops.stopped() { return Err(Err(crate::msg::keyed("night.focus_stopped", &[]))) }
        ops.move_to(*p).await.map_err(Err)?;
        let (h, n) = ops.measure().await.map_err(Err)?;
        ops.progress(&mut |s| s.points.push([*p as f64, (h * 100.0).round() / 100.0, n as f64]));
    }
    let mut pts: Vec<(f64, f64)> = Vec::new();
    ops.progress(&mut |s| pts = s.points.iter().map(|p| (p[0], p[1])).collect());
    fit(&pts).map_err(Ok)
}

pub async fn run_loop<O: Ops>(ops: &O, req: &FocusRequest) {
    let end = |phase: &'static str, m: Say| ops.progress(&mut |s| { s.phase = phase; s.ended_unix = Some(unix_now()); (s.message, s.message_key, s.message_params) = m.clone(); });
    let stop = || end("stopped", say("night.focus_stopped", &[]));
    let fail = |e: String| if ops.stopped() { stop() } else { end("failed", plain(e)) };
    let (start, max) = ops.range();
    let span = req.span.unwrap_or((max / 10).max(200)).max(50);
    let points = req.points.unwrap_or(7);
    // the finer pass is a quarter of the first span (a sweep of 800 steps, then 200), and only when that still leaves room to tell positions apart
    let finer_span = span / 4;
    let finer = req.then_finer.unwrap_or(true) && finer_span >= 50;
    ops.progress(&mut |s| { s.pass = 1; s.passes = if finer { 2 } else { 1 }; });
    let (mut best, mut hfr) = match sweep(ops, start, span, points, max).await {
        Ok(r) => r,
        Err(Ok(FitError::AtAnEnd)) => { let _ = ops.move_to(start).await; return end("failed", say("night.focus_at_an_end", &[])) }
        Err(Ok(FitError::Flat)) => { let _ = ops.move_to(start).await; return end("failed", say("night.focus_flat", &[])) }
        Err(Ok(FitError::TooFew)) => return end("failed", say("night.focus_too_few", &[])),
        Err(Err(e)) => return fail(e),
    };
    let mut done_key = "night.focus_done";
    let mut last_span = span;
    if finer {
        let first = best.round().clamp(0.0, max as f64) as u32;
        ops.progress(&mut |s| { s.pass = 2; (s.message, s.message_key, s.message_params) = say("night.focus_pass_two", &[("pos", first.to_string())]); });
        match sweep(ops, first, finer_span, points, max).await {
            Ok((b, h)) => { best = b; hfr = h; last_span = finer_span }
            // a finer pass that fails (a stopped run excepted) keeps what the first one found: it was a good result, the second was a refinement
            Err(Err(e)) if ops.stopped() => return fail(e),
            Err(_) => done_key = "night.focus_done_first_kept",
        }
    }
    let best = best.round().clamp(0.0, max as f64) as u32;
    // the last move is upward too: below, then up to it
    let back = last_span / 4 + 50;
    if let Err(e) = ops.move_to(best.saturating_sub(back)).await { return end("failed", plain(e)) }
    if let Err(e) = ops.move_to(best).await { return end("failed", plain(e)) }
    ops.progress(&mut |s| { s.best = Some(best); s.best_hfr_px = Some((hfr * 100.0).round() / 100.0) });
    end("done", say(done_key, &[("pos", best.to_string()), ("hfr", format!("{hfr:.2}"))]));
}

struct Real { st: AppState, seconds: Option<f64> }

impl Real {
    fn flag(&self) -> bool { self.st.opts.night.focus_stop.load(Ordering::Relaxed) }
    async fn until(&self, limit: Duration, what: &str, mut ready: impl FnMut(&crate::status::Status) -> bool) -> Result<(), String> {
        let t0 = Instant::now();
        loop {
            if self.flag() { return Err(crate::msg::keyed("night.focus_stopped", &[])) }
            if ready(&self.st.engine.status_now()) { return Ok(()) }
            if t0.elapsed() > limit { return Err(crate::msg::keyed("night.recentre_timeout", &[("what", what.to_string())])) }
            tokio::time::sleep(POLL).await;
        }
    }
}

impl Ops for Real {
    fn range(&self) -> (u32, u32) {
        let f = self.st.engine.status_now().focuser;
        f.map_or((0, 0), |f| (f.position, f.max_step))
    }
    async fn move_to(&self, pos: u32) -> Result<(), String> {
        self.st.engine.call(Command::FocuserMove { to: Some(pos), by: None }).await?;
        let t0 = Instant::now();
        let mut saw = false;
        self.until(MOVE_LIMIT, "focuser", |s| {
            let f = s.focuser.as_ref();
            saw |= f.is_some_and(|f| f.moving);
            f.is_some_and(|f| !f.moving && f.position == pos) && (saw || t0.elapsed() > Duration::from_millis(600))
        }).await.inspect_err(|_| { let e = self.st.engine.clone(); tokio::spawn(async move { let _ = e.call(Command::FocuserHalt).await; }); })?;
        tokio::time::sleep(SETTLE).await;
        Ok(())
    }
    async fn measure(&self) -> Result<(f64, usize), String> {
        if let Some(s) = self.seconds {
            self.st.engine.call(Command::SetControl { id: skyctl_core::camera::CTRL_EXPOSURE_US.into(), value: (s * 1e6).round() }).await?;
        }
        self.st.engine.call(Command::Expose).await?;
        let len = self.seconds.or_else(|| self.st.engine.status_now().camera.and_then(|c| c.controls.iter().find(|x| x.id == skyctl_core::camera::CTRL_EXPOSURE_US).map(|x| x.value / 1e6))).unwrap_or(5.0);
        let t0 = Instant::now();
        let mut saw = false;
        self.until(Duration::from_secs_f64(len) + EXPOSE_SLACK, "exposure", |s| {
            let e = s.camera.as_ref().is_some_and(|c| c.exposing);
            saw |= e;
            !e && (saw || t0.elapsed() > Duration::from_secs(5)) && s.camera.as_ref().is_some_and(|c| c.picture_ready)
        }).await?;
        let bayer = self.st.engine.status_now().camera.is_some_and(|c| c.bayer.is_some());
        let r = self.st.engine.call(Command::SaveLastExposure { format: Some("fits".into()) }).await?;
        let rel = r["file"].as_str().ok_or_else(|| crate::msg::keyed("night.focus_no_file", &[]))?.to_string();
        let path = self.st.storage.dir().join(&rel);
        let out = tokio::task::spawn_blocking(move || {
            let (w, h, px) = skyctl_stack::fits::read(&path)?;
            let (px, w, h) = if bayer { crate::starhfr::bin2(&px, w, h) } else { (px, w, h) };
            Ok::<_, String>(crate::starhfr::hfr(&px, w, h, None).map(|r| (r.hfr_px * if bayer { 2.0 } else { 1.0 }, r.stars)))
        }).await.map_err(|e| e.to_string())??;
        out.ok_or_else(|| crate::msg::keyed("night.focus_no_stars", &[]))
    }
    fn stopped(&self) -> bool { self.flag() }
    fn progress(&self, f: &mut dyn FnMut(&mut StarFocusStatus)) {
        if let Some(s) = self.st.opts.night.focus.lock().unwrap_or_else(|e| e.into_inner()).as_mut() { f(s) }
    }
}

/// The autofocus of a night plan (`nightnodes::autofocus`): the caller is between frames. Sets the same status as the route, runs the sweep and returns
/// how it ended; `None` when the plan was stopped before it began. The plan's Stop reaches it through `focus_stop` (`night::stop`).
pub(crate) async fn run_for_plan(st: &AppState, req: &FocusRequest) -> Option<StarFocusStatus> {
    let night = st.opts.night.clone();
    if night.stop.load(Ordering::Relaxed) { return None }
    {
        let mut g = night.focus.lock().unwrap_or_else(|e| e.into_inner());
        let (message, message_key, message_params) = say("night.focus_starting", &[]);
        night.focus_stop.store(false, Ordering::Relaxed);
        *g = Some(StarFocusStatus { phase: "running", message, message_key, message_params, points: vec![], planned: 0, pass: 1, passes: 1, best: None, best_hfr_px: None, started_unix: unix_now(), ended_unix: None });
    }
    let real = Real { st: st.clone(), seconds: req.exposure_s };
    run_loop(&real, req).await;
    let done = night.focus.lock().unwrap_or_else(|e| e.into_inner()).clone();
    done
}

fn refuse(status: StatusCode, e: String) -> Response { (status, Json(error_body(&e))).into_response() }

/// `POST /api/night/autofocus`: sweeps the focuser, measures the stars at each position and goes to the minimum. MOVES the focuser. Answers at once.
pub async fn start(State(st): State<AppState>, body: Option<Json<FocusRequest>>) -> Response {
    let req = body.map(|b| b.0).unwrap_or(FocusRequest { span: None, points: None, exposure_s: None, then_finer: None });
    if req.points.is_some_and(|p| !(5..=15).contains(&p) || p % 2 == 0) || req.span.is_some_and(|s| !(50..=200_000).contains(&s)) || req.exposure_s.is_some_and(|e| !e.is_finite() || e <= 0.0 || e > crate::night::MAX_EXPOSURE_S) {
        return refuse(StatusCode::BAD_REQUEST, crate::msg::keyed("error.night.focus_numbers", &[]));
    }
    let s0 = st.engine.status_now();
    if s0.focuser.is_none() { return refuse(StatusCode::BAD_REQUEST, crate::msg::keyed("error.night.focus_no_focuser", &[])) }
    if !s0.camera.as_ref().is_some_and(|c| c.manual_exposure) { return refuse(StatusCode::BAD_REQUEST, crate::msg::keyed("error.night.recentre_still", &[])) }
    if s0.capture.state != "idle" || s0.filter_plan.as_ref().is_some_and(|p| p.phase == "running") { return refuse(StatusCode::CONFLICT, crate::msg::keyed("error.a_recording_is_running", &[])) }
    let night = st.opts.night.clone();
    {
        let mut g = night.focus.lock().unwrap_or_else(|e| e.into_inner());
        if g.as_ref().is_some_and(|s| s.phase == "running") { return refuse(StatusCode::CONFLICT, crate::msg::keyed("error.night.focus_running", &[])) }
        let (message, message_key, message_params) = say("night.focus_starting", &[]);
        night.focus_stop.store(false, Ordering::Relaxed);
        *g = Some(StarFocusStatus { phase: "running", message, message_key, message_params, points: vec![], planned: 0, pass: 1, passes: 1, best: None, best_hfr_px: None, started_unix: unix_now(), ended_unix: None });
    }
    let real = Arc::new(Real { st: st.clone(), seconds: req.exposure_s });
    tokio::spawn(async move { run_loop(&*real, &req).await });
    Json(json!({})).into_response()
}

/// `POST /api/night/autofocus/stop`: ends the sweep and halts the focuser where it is.
pub async fn stop(State(st): State<AppState>) -> Response {
    let night = st.opts.night.clone();
    if !night.focus.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|s| s.phase == "running") {
        return refuse(StatusCode::CONFLICT, crate::msg::keyed("error.night.focus_not_running", &[]));
    }
    night.focus_stop.store(true, Ordering::Relaxed);
    Json(json!({})).into_response()
}

pub async fn get(State(st): State<AppState>) -> Json<serde_json::Value> {
    Json(serde_json::to_value(st.opts.night.focus.lock().unwrap_or_else(|e| e.into_inner()).clone()).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[test]
    fn a_sweep_rises_stays_inside_the_range_and_keeps_its_width() {
        assert_eq!(positions(5000, 600, 7, 10_000), [4700, 4800, 4900, 5000, 5100, 5200, 5300]);
        assert_eq!(positions(100, 600, 7, 10_000), [0, 100, 200, 300, 400, 500, 600]);
        assert_eq!(positions(9900, 600, 7, 10_000), [9400, 9500, 9600, 9700, 9800, 9900, 10_000]);
    }

    fn vcurve(best: f64, floor: f64, slope: f64, at: &[f64]) -> Vec<(f64, f64)> {
        at.iter().map(|x| (*x, (floor * floor + (slope * (x - best)).powi(2)).sqrt())).collect()
    }

    #[test]
    fn the_minimum_of_a_focus_curve_is_found_between_the_positions() {
        let at: Vec<f64> = (0..7).map(|i| 4700.0 + 100.0 * i as f64).collect();
        let (best, hfr) = fit(&vcurve(5043.0, 2.1, 0.02, &at)).unwrap();
        assert!((best - 5043.0).abs() < 25.0, "{best}");
        assert!((hfr - 2.1).abs() < 0.2, "{hfr}");
    }

    #[test]
    fn a_sweep_that_misses_the_focus_or_is_flat_is_said_so() {
        let at: Vec<f64> = (0..7).map(|i| 4700.0 + 100.0 * i as f64).collect();
        assert_eq!(fit(&vcurve(6000.0, 2.0, 0.02, &at)), Err(FitError::AtAnEnd));
        assert_eq!(fit(&vcurve(3000.0, 2.0, 0.02, &at)), Err(FitError::AtAnEnd));
        assert_eq!(fit(&at.iter().map(|x| (*x, 3.0)).collect::<Vec<_>>()), Err(FitError::AtAnEnd), "a flat curve has no minimum inside the sweep");
        assert_eq!(fit(&[(1.0, 2.0), (2.0, 1.0)]), Err(FitError::TooFew));
    }

    struct Fake {
        best: f64,
        pos: Mutex<u32>,
        moves: Mutex<Vec<u32>>,
        status: Mutex<StarFocusStatus>,
        blind_after: Option<usize>,
        measured: Mutex<usize>,
    }
    impl Fake {
        fn new(best: f64) -> Fake {
            Fake { best, pos: Mutex::new(5000), moves: Default::default(), blind_after: None, measured: Default::default(), status: Mutex::new(StarFocusStatus { phase: "running", message: String::new(), message_key: None, message_params: None, points: vec![], planned: 0, pass: 1, passes: 1, best: None, best_hfr_px: None, started_unix: 0.0, ended_unix: None }) }
        }
    }
    impl Ops for Fake {
        fn range(&self) -> (u32, u32) { (*self.pos.lock().unwrap(), 10_000) }
        async fn move_to(&self, p: u32) -> Result<(), String> { self.moves.lock().unwrap().push(p); *self.pos.lock().unwrap() = p; Ok(()) }
        async fn measure(&self) -> Result<(f64, usize), String> {
            let mut n = self.measured.lock().unwrap();
            *n += 1;
            if self.blind_after.is_some_and(|b| *n > b) { return Err("no stars".into()) }
            let x = *self.pos.lock().unwrap() as f64;
            Ok(((2.0f64 * 2.0 + (0.02 * (x - self.best)).powi(2)).sqrt(), 40))
        }
        fn stopped(&self) -> bool { false }
        fn progress(&self, f: &mut dyn FnMut(&mut StarFocusStatus)) { f(&mut self.status.lock().unwrap()) }
    }

    #[tokio::test]
    async fn the_sweep_goes_up_through_the_positions_and_ends_on_the_minimum_from_below() {
        let f = Fake::new(5120.0);
        run_loop(&f, &FocusRequest { span: Some(600), points: Some(7), exposure_s: None, then_finer: Some(false) }).await;
        let s = f.status.lock().unwrap().clone();
        assert_eq!(s.phase, "done", "{}", s.message);
        assert_eq!(s.points.len(), 7);
        assert!((s.best.unwrap() as f64 - 5120.0).abs() < 30.0, "{:?}", s.best);
        let m = f.moves.lock().unwrap().clone();
        // below the sweep first, then up through it, then below the best and up to it
        assert!(m[0] < m[1] && m[1..8].windows(2).all(|w| w[0] < w[1]), "{m:?}");
        assert!(m[m.len() - 2] < m[m.len() - 1], "the last move is upward: {m:?}");
        assert_eq!(*m.last().unwrap(), s.best.unwrap());
    }

    #[tokio::test]
    async fn a_finer_pass_follows_the_first_around_its_minimum_and_stays_in_the_range() {
        let f = Fake::new(5123.0);
        run_loop(&f, &FocusRequest { span: Some(800), points: Some(7), exposure_s: None, then_finer: None }).await;
        let s = f.status.lock().unwrap().clone();
        assert_eq!((s.phase, s.pass, s.passes), ("done", 2, 2), "{}", s.message);
        // the points shown are the finer pass's: 7 positions over a quarter of the first span, centred on the first minimum
        assert_eq!(s.points.len(), 7);
        let (lo, hi) = (s.points[0][0], s.points[6][0]);
        assert!((hi - lo - 200.0).abs() < 1.0, "{lo}..{hi}");
        assert!((s.best.unwrap() as f64 - 5123.0).abs() < 8.0, "{:?}", s.best);
        assert!(f.moves.lock().unwrap().iter().all(|p| *p <= 10_000));
        // a span too small for a finer pass is one pass; so is the request that turns it off
        let f = Fake::new(5030.0);
        run_loop(&f, &FocusRequest { span: Some(150), points: Some(7), exposure_s: None, then_finer: None }).await;
        let s = f.status.lock().unwrap().clone();
        assert_eq!((s.passes, s.phase), (1, "done"));
    }

    #[tokio::test]
    async fn a_finer_pass_that_loses_the_stars_keeps_the_first_result() {
        let mut f = Fake::new(5123.0);
        f.blind_after = Some(7);
        run_loop(&f, &FocusRequest { span: Some(800), points: Some(7), exposure_s: None, then_finer: Some(true) }).await;
        let s = f.status.lock().unwrap().clone();
        assert_eq!(s.phase, "done", "{}", s.message);
        assert_eq!(s.message_key.as_deref(), Some("night.focus_done_first_kept"));
        assert!((s.best.unwrap() as f64 - 5123.0).abs() < 40.0, "{:?}", s.best);
    }

    #[tokio::test]
    async fn no_stars_or_a_focus_outside_the_sweep_ends_it_and_puts_the_focuser_back() {
        let mut f = Fake::new(5120.0);
        f.blind_after = Some(2);
        run_loop(&f, &FocusRequest { span: Some(600), points: Some(7), exposure_s: None, then_finer: None }).await;
        assert_eq!(f.status.lock().unwrap().phase, "failed");
        let f = Fake::new(8000.0);
        run_loop(&f, &FocusRequest { span: Some(600), points: Some(7), exposure_s: None, then_finer: None }).await;
        let s = f.status.lock().unwrap().clone();
        assert_eq!(s.phase, "failed");
        assert_eq!(*f.pos.lock().unwrap(), 5000, "it went back to where it started");
    }

    use tower::ServiceExt;

    async fn call(app: &axum::Router, method: &str, path: &str, body: serde_json::Value) -> (StatusCode, serde_json::Value) {
        let req = axum::http::Request::builder().method(method).uri(path).header("content-type", "application/json").body(axum::body::Body::from(body.to_string())).unwrap();
        let r = app.clone().oneshot(req).await.unwrap();
        let st = r.status();
        let b = axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap();
        (st, serde_json::from_slice(&b).unwrap_or_default())
    }

    /// The wiring on the simulators: the focuser moves, the camera exposes, the picture is saved as FITS and read back. The simulated sky has no stars, so
    /// the run ends where a real one would with a lens cap on: "no stars", with the reason said.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn on_the_simulators_the_sweep_moves_the_focuser_takes_a_picture_and_says_there_are_no_stars() {
        let dir = std::env::temp_dir().join(format!("skyctl-starfocus-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let storage = Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (h, _t) = crate::engine::spawn(storage.clone(), Default::default(), Default::default());
        let app = crate::api::router(AppState { engine: h.clone(), storage, stretch: Default::default(), demand: Default::default(), access: crate::access_http::Access::temp(), opts: Default::default() }, dir.clone());
        h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
        let t0 = Instant::now();
        while h.status_now().camera.is_none_or(|c| c.width == 0) { assert!(t0.elapsed().as_secs() < 30); tokio::time::sleep(Duration::from_millis(100)).await; }
        // no focuser, and not in Still mode: refused with the reason
        assert_eq!(call(&app, "POST", "/api/night/autofocus", json!({})).await.0, StatusCode::BAD_REQUEST);
        h.call(Command::OpenFocuser { driver: "simulator".into(), id: "sim_eaf".into() }).await.unwrap();
        assert_eq!(call(&app, "POST", "/api/night/autofocus", json!({})).await.0, StatusCode::BAD_REQUEST, "Still mode first");
        h.call(Command::SetManualExposure { enabled: true }).await.unwrap();
        assert_eq!(call(&app, "POST", "/api/night/autofocus", json!({ "points": 6 })).await.0, StatusCode::BAD_REQUEST, "an even number of points");
        assert_eq!(call(&app, "POST", "/api/night/autofocus/stop", json!({})).await.0, StatusCode::CONFLICT);
        let (s, v) = call(&app, "POST", "/api/night/autofocus", json!({ "exposure_s": 1.0, "span": 400, "points": 5 })).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        let t0 = Instant::now();
        let last = loop {
            let (_, v) = call(&app, "GET", "/api/night/autofocus", json!({})).await;
            if v["phase"] != "running" { break v }
            assert!(t0.elapsed().as_secs() < 120, "{v}");
            tokio::time::sleep(Duration::from_millis(250)).await;
        };
        assert_eq!(last["phase"], "failed", "{last}");
        assert!(last["message"].as_str().unwrap().contains("No stars"), "{last}");
        fn has_fits(p: &std::path::Path) -> bool { std::fs::read_dir(p).map(|d| d.flatten().any(|e| if e.path().is_dir() { has_fits(&e.path()) } else { e.path().extension().is_some_and(|x| x == "fits") })).unwrap_or(false) }
        assert!(has_fits(&dir.join("data")), "the picture was saved as FITS");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The whole chain on the simulators with a star field (Sim scene 4): the stars' size follows the simulated focuser (best at 4300), the sweep runs
    /// through the HTTP route, waits for a new picture at each position, and the finer pass lands within a few steps of the answer.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    #[ignore = "the simulated focuser's position is one process-wide value that every focuser test writes: run it alone (cargo test -p skyctl-server on_the_simulated_star_field -- --ignored); web/e2e/star-focus.spec.ts runs the same chain on its own server"]
    async fn on_the_simulated_star_field_the_sweep_and_its_finer_pass_find_the_focus() {
        let _turn = crate::engine::real_time_turn().await;
        let dir = std::env::temp_dir().join(format!("skyctl-starfocus-sim-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let storage = Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (h, _t) = crate::engine::spawn(storage.clone(), Default::default(), Default::default());
        let app = crate::api::router(AppState { engine: h.clone(), storage, stretch: Default::default(), demand: Default::default(), access: crate::access_http::Access::temp(), opts: Default::default() }, dir.clone());
        h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
        let t0 = Instant::now();
        let limit = Duration::from_secs_f64(60.0 * crate::engine::test_slack());
        while h.status_now().camera.is_none_or(|c| c.width == 0) { assert!(t0.elapsed() < limit); tokio::time::sleep(Duration::from_millis(100)).await; }
        h.call(Command::OpenFocuser { driver: "simulator".into(), id: "sim_eaf".into() }).await.unwrap();
        h.call(Command::SetControl { id: "sim_scene".into(), value: 4.0 }).await.unwrap();
        h.call(Command::SetManualExposure { enabled: true }).await.unwrap();
        h.call(Command::SetControl { id: skyctl_core::camera::CTRL_EXPOSURE_US.into(), value: 200_000.0 }).await.unwrap();
        // the star size of the picture on the screen, before any sweep (the focuser is at 4000, 300 steps from the best)
        h.call(Command::Expose).await.unwrap();
        let t0 = Instant::now();
        let size = loop {
            let (s, v) = call(&app, "GET", "/api/focus/star-size", json!({})).await;
            if s == StatusCode::OK && v["measured"] == true { break v }
            assert!(t0.elapsed() < limit, "{v}");
            tokio::time::sleep(Duration::from_millis(300)).await;
        };
        assert!(size["stars"].as_u64().unwrap() >= 20 && size["hfr_px"].as_f64().unwrap() > 3.0, "{size}");
        let (s, v) = call(&app, "POST", "/api/night/autofocus", json!({ "exposure_s": 0.2, "span": 800, "points": 7 })).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        let t0 = Instant::now();
        let last = loop {
            let (_, v) = call(&app, "GET", "/api/night/autofocus", json!({})).await;
            if v["phase"] != "running" { break v }
            assert!(t0.elapsed() < Duration::from_secs_f64(240.0 * crate::engine::test_slack()), "{v}");
            tokio::time::sleep(Duration::from_millis(250)).await;
        };
        assert_eq!(last["phase"], "done", "{last}");
        assert_eq!((last["pass"].as_u64(), last["passes"].as_u64()), (Some(2), Some(2)), "{last}");
        let best = last["best"].as_f64().unwrap();
        assert!((best - skyctl_core::sim::SIM_BEST_FOCUS as f64).abs() < 40.0, "the focus is at {} and it went to {best}", skyctl_core::sim::SIM_BEST_FOCUS);
        // and it is there: the stars measure about the in-focus size now
        let at = h.status_now().focuser.unwrap().position as f64;
        assert!((at - best).abs() < 1.5, "the focuser is at {at}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
