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
    /// How well the curve of the last sweep fitted: the points that were left out as outliers, the RMS of the rest (pixels) and the slope of the arms
    /// (pixels per step). `None` until a sweep has been fitted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fit: Option<FitSummary>,
    /// The first sweep missed the focus on one side and the run went one more sweep toward it.
    pub recentred: bool,
    /// The focuser's backlash (steps) the sweeps took up.
    pub backlash: u32,
    /// Positions whose pictures had no stars (after one more look) and were left out of the curve.
    #[serde(skip_serializing_if = "is_zero")]
    pub skipped: u32,
    pub started_unix: f64,
    pub ended_unix: Option<f64>,
}

#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct FitSummary {
    pub dropped: u32,
    pub rms_px: f64,
    pub slope_px_per_step: f64,
}

fn is_zero(n: &u32) -> bool { *n == 0 }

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

/// What the loop asks of the box. A test has its own.
pub trait Ops {
    /// The focuser's position now, and its largest.
    fn range(&self) -> (u32, u32);
    /// The focuser's backlash in steps (what it takes extra when the direction changes); 0 when it says none.
    fn backlash(&self) -> u32 { 0 }
    async fn move_to(&self, pos: u32) -> Result<(), String>;
    /// Take a picture and measure its stars: (hfr in pixels, stars).
    async fn measure(&self) -> Result<(f64, usize), String>;
    /// A sweep worked: the width (steps, end to end) that suits this setup, to be kept for the next plan's autofocus. A test that does not care ignores it.
    async fn learn_span(&self, _span: u32) {}
    fn stopped(&self) -> bool;
    fn progress(&self, f: &mut dyn FnMut(&mut StarFocusStatus));
}

use crate::focuscurve::{self, CurveError, Fit, Sample};

/// The error of a picture in which the stars' size could not be measured because there were none.
fn starless(e: &str) -> bool {
    crate::msg::lookup(e).is_some_and(|(k, _)| k == "night.focus_no_stars")
}

/// Puts the focuser back where the run began, approached from below as every position of a sweep is (the slack of the gears is taken up the same way). A move that fails
/// is not reported again: the run has already failed.
async fn put_back<O: Ops>(ops: &O, start: u32, backlash: u32, span: u32, max: u32) {
    let (below, to) = focuscurve::final_approach(start, backlash.max(span / 4), max);
    if ops.move_to(below).await.is_ok() { let _ = ops.move_to(to).await; }
}

/// One sweep: `points` positions over `span` centred on `centre`, each approached from below with the backlash taken up, and the curve's fit (the
/// focuser is not yet moved to the minimum).
async fn sweep<O: Ops>(ops: &O, centre: u32, span: u32, points: u32, max: u32) -> Result<Fit, Result<CurveError, String>> {
    let plan = focuscurve::plan_sweep(centre, span, points, max, ops.backlash());
    ops.progress(&mut |s| { s.planned = plan.positions.len() as u32; s.points.clear(); });
    // a first move below the sweep, so the first position too is reached from below (the slack of the gears is taken up the same way every time)
    ops.move_to(plan.lead_in).await.map_err(Err)?;
    for p in &plan.positions {
        if ops.stopped() { return Err(Err(crate::msg::keyed("night.focus_stopped", &[]))) }
        ops.move_to(*p).await.map_err(Err)?;
        // a picture with no stars (a cloud, the outer end of a long range, a dropped frame) is looked at once more and then left out: one blank frame must not
        // cost the whole sweep (error-handling.md, `autofocus_failed`); the curve needs only five points and two on each side
        let mut m = ops.measure().await;
        if matches!(&m, Err(e) if starless(e)) && !ops.stopped() { m = ops.measure().await; }
        match m {
            Ok((h, n)) => ops.progress(&mut |s| s.points.push([*p as f64, (h * 100.0).round() / 100.0, n as f64])),
            Err(e) if starless(&e) => ops.progress(&mut |s| s.skipped += 1),
            Err(e) => return Err(Err(e)),
        }
    }
    let mut samples: Vec<Sample> = Vec::new();
    ops.progress(&mut |s| samples = s.points.iter().map(|p| Sample { position: p[0], hfr: p[1], stars: p[2] as u32 }).collect());
    let fit = focuscurve::fit(&samples).map_err(Ok)?;
    ops.progress(&mut |s| s.fit = Some(FitSummary { dropped: fit.dropped.len() as u32, rms_px: (fit.rms * 1000.0).round() / 1000.0, slope_px_per_step: (fit.slope * 1e5).round() / 1e5 }));
    Ok(fit)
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
    let backlash = ops.backlash();
    ops.progress(&mut |s| { s.pass = 1; s.passes = if finer { 2 } else { 1 }; s.backlash = backlash; });
    // a sweep that has the focus outside it on one side is made once more, one half span toward it; a second miss is the end
    let mut centre = start;
    let mut first = sweep(ops, centre, span, points, max).await;
    if let Err(Ok(e)) = &first {
        if let Some(c) = focuscurve::recentre_after(e, centre, span, max).filter(|c| *c != centre) {
            centre = c;
            ops.progress(&mut |s| { s.recentred = true; (s.message, s.message_key, s.message_params) = say("night.focus_recentre", &[("pos", c.to_string())]); });
            first = sweep(ops, centre, span, points, max).await;
        }
    }
    // a sweep that failed puts the focuser back where the run began, whatever the reason (error-handling.md, `autofocus_failed`: "the focuser goes back where it was"); a Stop
    // of the person leaves it where it halted
    let first = match first {
        Ok(f) => f,
        Err(Ok(e)) => {
            put_back(ops, start, backlash, span, max).await;
            // not one picture showed a star: that is what the person has to hear (a lens cap, a cloud), not "too few positions"
            let mut measured = 0;
            ops.progress(&mut |s| measured = s.points.len());
            let key = match e { CurveError::OneSided { .. } => "night.focus_at_an_end", CurveError::Flat => "night.focus_flat", CurveError::TooFew if measured == 0 => "night.focus_no_stars", CurveError::TooFew => "night.focus_too_few" };
            return end("failed", say(key, &[]));
        }
        Err(Err(e)) => {
            if !ops.stopped() { put_back(ops, start, backlash, span, max).await; }
            return fail(e);
        }
    };
    // the sweep worked: the width that suits this setup is learned from the arms of its curve and kept for the plans' autofocus (a sweep that was refused learns nothing)
    if let Some(w) = focuscurve::sweep_span_for(&first) { ops.learn_span(w.clamp(50, max.max(50))).await; }
    // where it began, as the first sweep measured it (its centre is the start unless it was made again toward the focus): the new position has to be no worse
    let old_hfr = if centre == start {
        let mut taken: Vec<[f64; 3]> = vec![];
        ops.progress(&mut |s| taken = s.points.clone());
        // the sample nearest the start, if it is within half a step of the sweep (a sweep against the end of the range does not have the start in it)
        let half_step = f64::from(span.min(max)) / f64::from(points.max(2) - 1) / 2.0 + 1.0;
        taken.iter().enumerate().filter(|(i, _)| !first.dropped.contains(i)).map(|(_, p)| p)
            .min_by(|a, b| (a[0] - f64::from(start)).abs().total_cmp(&(b[0] - f64::from(start)).abs()))
            .filter(|p| (p[0] - f64::from(start)).abs() <= half_step).map(|p| p[1])
    } else { None };
    let (mut best, mut hfr) = (first.best, first.hfr_at_best);
    let mut done_key = "night.focus_done";
    let mut last_span = span;
    if finer {
        let near = best.round().clamp(0.0, max as f64) as u32;
        ops.progress(&mut |s| { s.pass = 2; (s.message, s.message_key, s.message_params) = say("night.focus_pass_two", &[("pos", near.to_string())]); });
        match sweep(ops, near, finer_span, points, max).await {
            Ok(f) => { best = f.best; hfr = f.hfr_at_best; last_span = finer_span }
            // a finer pass that fails (a stopped run excepted) keeps what the first one found: it was a good result, the second was a refinement
            Err(Err(e)) if ops.stopped() => return fail(e),
            Err(_) => done_key = "night.focus_done_first_kept",
        }
    }
    let best = best.round().clamp(0.0, max as f64) as u32;
    // the last move is upward too: below, then up to it
    let (below, to) = focuscurve::final_approach(best, backlash.max(last_span / 4), max);
    for p in [below, to] {
        if let Err(e) = ops.move_to(p).await {
            if !ops.stopped() { put_back(ops, start, backlash, span, max).await; }
            return fail(e);
        }
    }
    let margin = focuscurve::no_worse_margin(&first);
    // the new position is kept only if a picture taken there is no worse than the one taken where the run began (a picture that shows no stars there says nothing: the curve stands)
    if let Some(old) = old_hfr {
        let mut m = ops.measure().await;
        if matches!(&m, Err(e) if starless(e)) && !ops.stopped() { m = ops.measure().await; }
        if let Ok((now, _)) = m {
            // no worse means within the noise: the scatter of the sweep's own points around its curve, taken for two pictures (`focuscurve::no_worse_margin`)
            if now > old + margin {
                put_back(ops, start, backlash, span, max).await;
                ops.progress(&mut |s| { s.best = Some(start); s.best_hfr_px = Some((old * 100.0).round() / 100.0) });
                return end("done", say("night.focus_kept_old", &[("pos", to.to_string()), ("new", format!("{now:.2}")), ("old", format!("{old:.2}")), ("start", start.to_string())]));
            }
        }
    }
    ops.progress(&mut |s| { s.best = Some(to); s.best_hfr_px = Some((hfr * 100.0).round() / 100.0) });
    end("done", say(done_key, &[("pos", to.to_string()), ("hfr", format!("{hfr:.2}"))]));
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
    fn backlash(&self) -> u32 { self.st.engine.status_now().focuser.map_or(0, |f| f.backlash) }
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
    async fn learn_span(&self, span: u32) { let _ = self.st.engine.call(Command::StarFocusSpan { span }).await; }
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
        *g = Some(StarFocusStatus { phase: "running", message, message_key, message_params, points: vec![], planned: 0, pass: 1, passes: 1, best: None, best_hfr_px: None, fit: None, recentred: false, backlash: 0, skipped: 0, started_unix: unix_now(), ended_unix: None });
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
        *g = Some(StarFocusStatus { phase: "running", message, message_key, message_params, points: vec![], planned: 0, pass: 1, passes: 1, best: None, best_hfr_px: None, fit: None, recentred: false, backlash: 0, skipped: 0, started_unix: unix_now(), ended_unix: None });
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

    /// A frame of an 8-bit camera is saved as BITPIX 8: the measure reads it (it failed with "unsupported FITS data (BITPIX 8)").
    #[test]
    fn the_star_measure_reads_an_8_bit_frame() {
        let (w, h) = (400u32, 300u32);
        let mut px = vec![12u8; (w * h) as usize];
        for (i, (cx, cy)) in [(80.0, 80.0), (200.0, 90.0), (320.0, 100.0), (90.0, 210.0), (210.0, 220.0), (310.0, 200.0)].into_iter().enumerate() {
            for y in 0..h {
                for x in 0..w {
                    let d2 = (f64::from(x) - cx).powi(2) + (f64::from(y) - cy).powi(2);
                    let v = &mut px[(y * w + x) as usize];
                    *v = v.saturating_add(((150.0 + i as f64 * 10.0) * (-d2 / 18.0).exp()) as u8);
                }
            }
        }
        let frame = skyctl_core::Frame::new(w, h, skyctl_core::PixelFormat::Mono8, px);
        let path = std::env::temp_dir().join(format!("skyctl-focus8-{}.fits", std::process::id()));
        std::fs::write(&path, skyctl_capture::fits::encode(&frame, &Default::default())).unwrap();
        let read = skyctl_stack::fits::read(&path);
        let _ = std::fs::remove_file(&path);
        let (rw, rh, data) = read.unwrap();
        let found = crate::starhfr::hfr(&data, rw, rh, None).expect("stars");
        assert_eq!(found.stars, 6);
        assert!((found.hfr_px - 3.76).abs() < 0.6, "{}", found.hfr_px);
    }
    use std::sync::Mutex;

    struct Fake {
        best: f64,
        pos: Mutex<u32>,
        moves: Mutex<Vec<u32>>,
        status: Mutex<StarFocusStatus>,
        blind_after: Option<usize>,
        /// The pictures (by their number, from 1) that show no stars, and the number from which every picture measures this much worse.
        blank: Vec<usize>,
        worse_from: Option<(usize, f64)>,
        /// The pictures from this number on fail for another reason than having no stars.
        broken_from: Option<usize>,
        measured: Mutex<usize>,
        backlash: u32,
        /// Added to the radius of each picture, by its number from 1 (the seeing): the sweep's scatter.
        noise: Vec<f64>,
        /// The width the run asked to be kept.
        learned: Mutex<Option<u32>>,
    }
    impl Fake {
        fn new(best: f64) -> Fake {
            Fake { best, pos: Mutex::new(5000), moves: Default::default(), blind_after: None, blank: vec![], worse_from: None, broken_from: None, measured: Default::default(), backlash: 0, noise: vec![], learned: Default::default(), status: Mutex::new(StarFocusStatus { phase: "running", message: String::new(), message_key: None, message_params: None, points: vec![], planned: 0, pass: 1, passes: 1, best: None, best_hfr_px: None, fit: None, recentred: false, backlash: 0, skipped: 0, started_unix: 0.0, ended_unix: None }) }
        }
    }
    impl Ops for Fake {
        fn range(&self) -> (u32, u32) { (*self.pos.lock().unwrap(), 10_000) }
        fn backlash(&self) -> u32 { self.backlash }
        async fn move_to(&self, p: u32) -> Result<(), String> { self.moves.lock().unwrap().push(p); *self.pos.lock().unwrap() = p; Ok(()) }
        async fn measure(&self) -> Result<(f64, usize), String> {
            let mut n = self.measured.lock().unwrap();
            *n += 1;
            if self.blind_after.is_some_and(|b| *n > b) || self.blank.contains(&*n) { return Err(crate::msg::keyed("night.focus_no_stars", &[])) }
            if self.broken_from.is_some_and(|b| *n >= b) { return Err("the camera did not answer".into()) }
            let x = *self.pos.lock().unwrap() as f64;
            let worse = self.worse_from.filter(|(from, _)| *n >= *from).map_or(0.0, |(_, by)| by);
            Ok(((2.0f64 * 2.0 + (0.02 * (x - self.best)).powi(2)).sqrt() + worse + self.noise.get(*n - 1).copied().unwrap_or(0.0), 40))
        }
        async fn learn_span(&self, span: u32) { *self.learned.lock().unwrap() = Some(span); }
        fn stopped(&self) -> bool { false }
        fn progress(&self, f: &mut dyn FnMut(&mut StarFocusStatus)) { f(&mut self.status.lock().unwrap()) }
    }

    #[tokio::test]
    async fn a_first_sweep_that_misses_on_one_side_is_made_again_toward_the_focus() {
        // the focus is above the first sweep (4700..5300): one more sweep, centred a half span higher, finds it
        let f = Fake::new(5450.0);
        run_loop(&f, &FocusRequest { span: Some(600), points: Some(7), exposure_s: None, then_finer: Some(false) }).await;
        let s = f.status.lock().unwrap().clone();
        assert_eq!(s.phase, "done", "{}", s.message);
        assert!(s.recentred);
        assert!((s.best.unwrap() as f64 - 5450.0).abs() < 30.0, "{:?}", s.best);
        assert!(s.fit.is_some());
    }

    #[tokio::test]
    async fn the_backlash_is_taken_up_before_the_first_position_and_before_the_last_move() {
        let mut f = Fake::new(5120.0);
        f.backlash = 150;
        run_loop(&f, &FocusRequest { span: Some(600), points: Some(7), exposure_s: None, then_finer: Some(false) }).await;
        let s = f.status.lock().unwrap().clone();
        assert_eq!((s.phase, s.backlash), ("done", 150), "{}", s.message);
        let m = f.moves.lock().unwrap().clone();
        assert!(m[0] + 150 < m[1], "the lead-in is below the first position by more than the backlash: {m:?}");
        let (n, best) = (m.len(), s.best.unwrap());
        assert!(m[n - 2] + 150 <= best && m[n - 1] == best, "{m:?}");
    }

    #[tokio::test]
    async fn a_wild_frame_in_the_sweep_is_dropped_and_said() {
        struct Wild(Fake);
        impl Ops for Wild {
            fn range(&self) -> (u32, u32) { self.0.range() }
            async fn move_to(&self, p: u32) -> Result<(), String> { self.0.move_to(p).await }
            async fn measure(&self) -> Result<(f64, usize), String> {
                let (h, n) = self.0.measure().await?;
                // the fourth picture of the sweep has a cloud in it
                Ok(if *self.0.measured.lock().unwrap() == 4 { (h + 3.0, n) } else { (h, n) })
            }
            fn stopped(&self) -> bool { false }
            fn progress(&self, f: &mut dyn FnMut(&mut StarFocusStatus)) { self.0.progress(f) }
        }
        let f = Wild(Fake::new(5120.0));
        run_loop(&f, &FocusRequest { span: Some(600), points: Some(7), exposure_s: None, then_finer: Some(false) }).await;
        let s = f.0.status.lock().unwrap().clone();
        assert_eq!(s.phase, "done", "{}", s.message);
        assert_eq!(s.fit.unwrap().dropped, 1);
        assert!((s.best.unwrap() as f64 - 5120.0).abs() < 30.0, "{:?}", s.best);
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

    /// Gap 4 of the audit: one picture with no stars (after the one more look) is left out of the curve and the sweep goes on; the focuser is not left at a sweep point.
    #[tokio::test]
    async fn one_picture_without_stars_is_left_out_and_does_not_wreck_the_sweep() {
        // the third picture and its second look are both blank: the position is skipped, the other six make the curve
        let mut f = Fake::new(5120.0);
        f.blank = vec![3, 4];
        run_loop(&f, &FocusRequest { span: Some(600), points: Some(7), exposure_s: None, then_finer: Some(false) }).await;
        let s = f.status.lock().unwrap().clone();
        assert_eq!((s.phase, s.skipped, s.points.len()), ("done", 1, 6), "{}", s.message);
        assert!((s.best.unwrap() as f64 - 5120.0).abs() < 30.0, "{:?}", s.best);
        // a blank picture that the second look sees stars in costs nothing
        let mut f = Fake::new(5120.0);
        f.blank = vec![3];
        run_loop(&f, &FocusRequest { span: Some(600), points: Some(7), exposure_s: None, then_finer: Some(false) }).await;
        let s = f.status.lock().unwrap().clone();
        assert_eq!((s.phase, s.skipped, s.points.len()), ("done", 0, 7), "{}", s.message);
    }

    /// Gap 4: every way a sweep can fail puts the focuser back where the run began, approached from below (error-handling.md, `autofocus_failed`).
    #[tokio::test]
    async fn a_failed_sweep_puts_the_focuser_back_where_it_began_whatever_the_reason() {
        let req = FocusRequest { span: Some(600), points: Some(7), exposure_s: None, then_finer: None };
        // too few usable pictures: five of the seven were blank
        let mut f = Fake::new(5120.0);
        f.blank = (1..=12).collect();
        run_loop(&f, &req).await;
        let s = f.status.lock().unwrap().clone();
        assert_eq!((s.phase, s.message_key.as_deref()), ("failed", Some("night.focus_too_few")), "{}", s.message);
        assert_eq!(*f.pos.lock().unwrap(), 5000, "back at the start");
        let m = f.moves.lock().unwrap().clone();
        let n = m.len();
        assert!(m[n - 2] < m[n - 1], "the last move is upward: {m:?}");
        // not one picture showed a star: the person is told that, not that positions were too few
        let mut f = Fake::new(5120.0);
        f.blank = (1..=14).collect();
        run_loop(&f, &req).await;
        let s = f.status.lock().unwrap().clone();
        assert_eq!((s.phase, s.message_key.as_deref(), s.skipped), ("failed", Some("night.focus_no_stars"), 7), "{}", s.message);
        assert_eq!(*f.pos.lock().unwrap(), 5000, "back at the start");
        // a picture that fails for another reason than having no stars (the camera does not answer)
        let mut f = Fake::new(5120.0);
        f.broken_from = Some(4);
        run_loop(&f, &req).await;
        let s = f.status.lock().unwrap().clone();
        assert_eq!(s.phase, "failed", "{}", s.message);
        assert!(s.message.contains("did not answer"), "{}", s.message);
        assert_eq!(*f.pos.lock().unwrap(), 5000, "back at the start");
        // the picture taken on the way to the result fails: the result was good, the focuser stays on it
        // (no picture taken there says nothing against it)
        let mut f = Fake::new(5120.0);
        f.broken_from = Some(8);
        f.blank.clear();
        let r = FocusRequest { then_finer: Some(false), ..req.clone() };
        run_loop(&f, &r).await;
        let s = f.status.lock().unwrap().clone();
        assert_eq!(s.phase, "done", "{}", s.message);
    }

    /// Gap 5: the new position is kept only if it is no worse than where the run began.
    #[tokio::test]
    async fn a_result_that_measures_worse_than_the_start_is_not_kept() {
        let req = FocusRequest { span: Some(600), points: Some(7), exposure_s: None, then_finer: Some(false) };
        // the focus is at 5120 and the run began at 5000; the picture taken at 5120 afterwards (the eighth) is hazier than the one at 5000 was
        let mut f = Fake::new(5120.0);
        f.worse_from = Some((8, 1.5));
        run_loop(&f, &req).await;
        let s = f.status.lock().unwrap().clone();
        assert_eq!((s.phase, s.message_key.as_deref()), ("done", Some("night.focus_kept_old")), "{}", s.message);
        assert_eq!((s.best, *f.pos.lock().unwrap()), (Some(5000), 5000), "back where it began");
        // an honest result is kept
        let f = Fake::new(5120.0);
        run_loop(&f, &req).await;
        let s = f.status.lock().unwrap().clone();
        assert_eq!((s.phase, s.message_key.as_deref()), ("done", Some("night.focus_done")), "{}", s.message);
        assert!((s.best.unwrap() as f64 - 5120.0).abs() < 30.0);
    }

    /// Item 3 of the owner's decisions of 2027-01-01: a sweep that worked says the width that suits the setup (`focuscurve::sweep_span_for`: the arms reach three
    /// times the radius of the minimum at its ends), and one that failed says nothing.
    #[tokio::test]
    async fn a_sweep_that_worked_hands_on_the_width_that_suits_the_setup_and_a_failed_one_does_not() {
        let req = FocusRequest { span: Some(600), points: Some(7), exposure_s: None, then_finer: Some(false) };
        let f = Fake::new(5120.0);
        run_loop(&f, &req).await;
        // radius 2 at the minimum, 0.02 per step: the arms are at 6 (three times) at 2 * sqrt(8) * 2 / 0.02 = 566 steps end to end
        let learned = f.learned.lock().unwrap().expect("a width");
        assert!((i64::from(learned) - 566).abs() <= 6, "{learned}");
        let mut f = Fake::new(5120.0);
        f.blind_after = Some(0);
        run_loop(&f, &req).await;
        assert_eq!(f.status.lock().unwrap().phase, "failed");
        assert_eq!(*f.learned.lock().unwrap(), None, "a refused sweep learns nothing");
    }

    /// Item 3, the noise margin: a result within the scatter of the sweep's own points (`sqrt(2) * rms` of the fit) of where the run began is no worse; a result
    /// beyond it is.
    #[tokio::test]
    async fn a_result_within_the_scatter_of_the_sweep_is_no_worse_and_one_beyond_it_is() {
        let req = FocusRequest { span: Some(600), points: Some(7), exposure_s: None, then_finer: Some(false) };
        // the run began within ten steps of the focus, at 5000 (the fourth point of the sweep, which has no noise); the seeing moves the other points about
        let mk = || { let mut f = Fake::new(5010.0); f.noise = vec![0.15, -0.15, 0.15, 0.0, -0.15, 0.15, -0.15]; f };
        let f = mk();
        run_loop(&f, &req).await;
        let s = f.status.lock().unwrap().clone();
        assert_eq!(s.message_key.as_deref(), Some("night.focus_done"), "{}", s.message);
        let margin = std::f64::consts::SQRT_2 * s.fit.as_ref().unwrap().rms_px;
        assert!(margin > 0.1, "the sweep scatters: {margin}");
        // the picture taken at the result (the eighth) is a little hazier than where the run began, inside the margin: kept
        let mut f = mk();
        f.worse_from = Some((8, 0.0099 + 0.4 * margin));
        run_loop(&f, &req).await;
        let s = f.status.lock().unwrap().clone();
        assert_eq!(s.message_key.as_deref(), Some("night.focus_done"), "inside the scatter: {}", s.message);
        // well beyond the margin: the focuser goes back to where it began
        let mut f = mk();
        f.worse_from = Some((8, 0.0099 + 2.5 * margin));
        run_loop(&f, &req).await;
        let s = f.status.lock().unwrap().clone();
        assert_eq!(s.message_key.as_deref(), Some("night.focus_kept_old"), "beyond it: {}", s.message);
        assert_eq!(*f.pos.lock().unwrap(), 5000);
    }

    /// The engine keeps the learned width (clamped, and halfway to the old one each time) and shows it with the focuser's ranges.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn the_engine_keeps_the_learned_width_halfway_to_the_old_one_and_shows_it() {
        let dir = std::env::temp_dir().join(format!("skyctl-starspan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let storage = Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (h, _t) = crate::engine::spawn(storage, Default::default(), Default::default());
        let _focus = crate::seq_tests::FOCUS_TURN.lock().await;
        h.call(Command::OpenFocuser { driver: "simulator".into(), id: "sim_eaf".into() }).await.unwrap();
        let span = || h.status_now().focuser.map(|f| f.ranges).and_then(|r| r.star_span);
        assert_eq!(span(), None, "nothing learned yet");
        assert_eq!(h.call(Command::StarFocusSpan { span: 600 }).await.unwrap()["star_span"], 600);
        assert_eq!(h.call(Command::StarFocusSpan { span: 400 }).await.unwrap()["star_span"], 500, "halfway");
        assert_eq!(h.call(Command::StarFocusSpan { span: 1 }).await.unwrap()["star_span"], 275, "a reading of 1 is taken as 50: (500 + 50) / 2");
        let t0 = Instant::now();
        while span() != Some(275) { assert!(t0.elapsed().as_secs() < 10, "{:?}", span()); tokio::time::sleep(Duration::from_millis(50)).await; }
        let _ = std::fs::remove_dir_all(&dir);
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
        let _focus = crate::seq_tests::FOCUS_TURN.lock().await;
        h.call(Command::OpenFocuser { driver: "simulator".into(), id: "sim_eaf".into() }).await.unwrap();
        assert_eq!(call(&app, "POST", "/api/night/autofocus", json!({})).await.0, StatusCode::BAD_REQUEST, "Still mode first");
        h.call(Command::SetManualExposure { enabled: true }).await.unwrap();
        assert_eq!(call(&app, "POST", "/api/night/autofocus", json!({ "points": 6 })).await.0, StatusCode::BAD_REQUEST, "an even number of points");
        assert_eq!(call(&app, "POST", "/api/night/autofocus/stop", json!({})).await.0, StatusCode::CONFLICT);
        let began_at = h.status_now().focuser.unwrap().position;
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
        // the failed sweep put the focuser back where it began (error-handling.md, `autofocus_failed`), not at a sweep point
        let t1 = Instant::now();
        while h.status_now().focuser.is_some_and(|f| f.moving || f.position != began_at) { assert!(t1.elapsed().as_secs() < 60, "the focuser is at {:?}, it began at {began_at}", h.status_now().focuser.map(|f| f.position)); tokio::time::sleep(Duration::from_millis(200)).await; }
        fn has_fits(p: &std::path::Path) -> bool { std::fs::read_dir(p).map(|d| d.flatten().any(|e| if e.path().is_dir() { has_fits(&e.path()) } else { e.path().extension().is_some_and(|x| x == "fits") })).unwrap_or(false) }
        assert!(has_fits(&dir.join("data")), "the picture was saved as FITS");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Fault injection on the simulated star field: two pictures in a row have no stars (`SimSky::set_starless_frames`), which is the first position of the sweep
    /// and its second look. The position is left out and the focus is still found (it used to fail the whole sweep with "no stars" and leave the focuser at a sweep point).
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    #[ignore = "the simulated focuser's position is one process-wide value that every focuser test writes: run it alone (cargo test -p skyctl-server blank_pictures -- --ignored)"]
    async fn on_the_simulated_star_field_blank_pictures_are_left_out_and_the_focus_is_still_found() {
        let _turn = crate::engine::real_time_turn().await;
        let dir = std::env::temp_dir().join(format!("skyctl-starfocus-blank-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let storage = Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
        let sky = skyctl_core::sim::SimSky::default();
        let (h, _t) = crate::engine::spawn_with_sky(storage.clone(), Default::default(), Default::default(), sky.clone());
        let app = crate::api::router(AppState { engine: h.clone(), storage, stretch: Default::default(), demand: Default::default(), access: crate::access_http::Access::temp(), opts: Default::default() }, dir.clone());
        h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
        let limit = Duration::from_secs_f64(60.0 * crate::engine::test_slack());
        let t0 = Instant::now();
        while h.status_now().camera.is_none_or(|c| c.width == 0) { assert!(t0.elapsed() < limit); tokio::time::sleep(Duration::from_millis(100)).await; }
        let _focus = crate::seq_tests::FOCUS_TURN.lock().await;
        h.call(Command::OpenFocuser { driver: "simulator".into(), id: "sim_eaf".into() }).await.unwrap();
        h.call(Command::SetControl { id: "sim_scene".into(), value: 4.0 }).await.unwrap();
        h.call(Command::SetManualExposure { enabled: true }).await.unwrap();
        h.call(Command::SetControl { id: skyctl_core::camera::CTRL_EXPOSURE_US.into(), value: 200_000.0 }).await.unwrap();
        sky.set_starless_frames(2);
        let (s, v) = call(&app, "POST", "/api/night/autofocus", json!({ "exposure_s": 0.2, "span": 800, "points": 7, "then_finer": false })).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        let t0 = Instant::now();
        let last = loop {
            let (_, v) = call(&app, "GET", "/api/night/autofocus", json!({})).await;
            if v["phase"] != "running" { break v }
            assert!(t0.elapsed() < Duration::from_secs_f64(240.0 * crate::engine::test_slack()), "{v}");
            tokio::time::sleep(Duration::from_millis(250)).await;
        };
        assert_eq!(last["phase"], "done", "{last}");
        assert_eq!(last["skipped"], 1, "one position left out: {last}");
        let best = last["best"].as_f64().unwrap();
        assert!((best - skyctl_core::sim::SIM_BEST_FOCUS as f64).abs() < 60.0, "the focus is at {} and it went to {best}", skyctl_core::sim::SIM_BEST_FOCUS);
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
        let _focus = crate::seq_tests::FOCUS_TURN.lock().await;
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
