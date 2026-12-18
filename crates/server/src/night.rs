//! The unguided deep-sky night, the parts that run beside the engine: a plan with several filters in turn.
//!
//! The engine owns the hardware and does one thing at a time; a plan is a list of those things. This runner sits in the HTTP layer (never in
//! `engine/`, which is frozen for features, ADR 0068): it sends the engine's own commands, one step after the other, and reads the status to know
//! a step has ended. So every rule of a recording (the wheel is read back before the first frame, a folder per burst, the buffer, the resume
//! after a camera drop) is the engine's, not copied here. What this adds is the order, the count and the exposure of each step.
//!
//! A plan survives nothing: if the server restarts, the engine resumes the step that was cut off (ADR 0032) and the steps after it are not
//! started; the page says so (`state` `interrupted` is not kept: the plan is simply gone). This is written down in the hardware checklist.

use crate::api::{error_body, AppState};
use crate::engine::{Command, Handle};
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::json;
use skyctl_core::{clean_text, TextLimit};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const MAX_STEPS: usize = 12;
pub const MAX_ROUNDS: u32 = 100;
pub const MAX_FRAMES: u32 = 100_000;
pub const MAX_EXPOSURE_S: f64 = 3600.0;

/// How a runner looks at the engine: every this often.
const POLL: Duration = Duration::from_millis(250);

/// One step of a plan: `frames` frames through `filter` (the wheel's slot name; none: whatever is in the beam), at `exposure_s` when given.
#[derive(Clone, Debug, Deserialize, Serialize, schemars::JsonSchema)]
pub struct PlanStep {
    pub filter: Option<String>,
    pub frames: u32,
    /// Seconds. Left out: the camera's exposure as it is.
    pub exposure_s: Option<f64>,
    /// The camera's gain. Left out: as it is.
    pub gain: Option<f64>,
}

#[derive(Clone, Debug, Deserialize, Serialize, schemars::JsonSchema)]
pub struct PlanRequest {
    /// The first part of every folder name; each step adds its filter.
    pub name: Option<String>,
    pub steps: Vec<PlanStep>,
    /// How many times the whole list is taken (L R G B, L R G B ...): clouds then cost every filter a little instead of the last one everything. Default 1.
    pub rounds: Option<u32>,
    /// `fits` (the default of a night), `ser` or `png`.
    pub format: Option<String>,
    pub on_full: Option<String>,
    /// Send the mount home after the last frame.
    #[serde(default)]
    pub home_when_done: bool,
    /// End the plan when the Sun is higher than this many degrees (dawn): -12 is the end of astronomical-to-nautical twilight, -6 civil. Needs the site.
    pub end_when_sun_above_deg: Option<f64>,
    /// End the plan when the mount points lower than this many degrees above the horizon (the target sank into the trees or the haze). Needs a mount that reads its position and the site.
    pub end_when_below_deg: Option<f64>,
    /// What to do with the mount after the plan ends by itself (done, dawn or low): `none` (default), `home` or `park`. Never after Stop or a failure.
    pub then: Option<String>,
}

/// What the page reads (`status.filter_plan`).
#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct PlanStatus {
    /// "running", "done", "stopped" (by you), "ended" (by its own limit: dawn or the target too low) or "failed".
    pub phase: &'static str,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_params: Option<serde_json::Map<String, serde_json::Value>>,
    /// The step being taken (1 to `steps_total`) and how many there are (steps times rounds).
    pub step: u32,
    pub steps_total: u32,
    pub round: u32,
    pub rounds: u32,
    pub filter: Option<String>,
    /// Frames of the whole plan: taken, and in all.
    pub frames_done: u32,
    pub frames_total: u32,
    pub started_unix: f64,
    pub ended_unix: Option<f64>,
}

/// The runner's shared state: what the status shows, and the Stop.
#[derive(Default)]
pub struct Night {
    plan: Mutex<Option<PlanStatus>>,
    stop: AtomicBool,
    /// The re-centre loop (`recentre.rs`): what the status shows, and its Stop.
    pub(crate) recentre: Mutex<Option<crate::recentre::RecentreStatus>>,
    pub(crate) recentre_stop: AtomicBool,
    /// The autofocus on stars (`starfocus.rs`).
    pub(crate) focus: Mutex<Option<crate::starfocus::StarFocusStatus>>,
    pub(crate) focus_stop: AtomicBool,
}

impl Night {
    pub fn plan_status(&self) -> Option<PlanStatus> {
        self.plan.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    fn set(&self, f: impl FnOnce(&mut PlanStatus)) {
        if let Some(p) = self.plan.lock().unwrap_or_else(|e| e.into_inner()).as_mut() { f(p) }
    }
    fn running(&self) -> bool {
        self.plan_status().is_some_and(|p| p.phase == "running")
    }
}

/// Puts what the runners say into a status (the HTTP side's, like the access state).
pub fn stamp(s: &mut crate::status::Status, n: &Night) {
    s.filter_plan = n.plan_status();
    s.recentre = n.recentre.lock().unwrap_or_else(|e| e.into_inner()).clone();
    s.star_focus = n.focus.lock().unwrap_or_else(|e| e.into_inner()).clone();
}

fn unix_now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

fn say(key: &str, params: &[(&str, String)]) -> (String, Option<String>, Option<serde_json::Map<String, serde_json::Value>>) {
    (crate::msg::keyed(key, params), Some(key.to_string()), Some(crate::msg::params_object(params)))
}

/// Why a plan must end now, when it must: dawn or a target too low.
#[derive(Debug, PartialEq)]
pub enum EndWhy {
    Dawn { sun_deg: f64 },
    Low { alt_deg: f64 },
}

/// The night's own limits against the sky as the status says it. A reading that is missing never ends a plan (the start refuses a plan whose limits
/// cannot be read; a mount that stops answering for a moment must not end a night).
pub fn must_end(req: &PlanRequest, sun_alt: Option<f64>, target_alt: Option<f64>) -> Option<EndWhy> {
    if let (Some(limit), Some(sun)) = (req.end_when_sun_above_deg, sun_alt) {
        if sun > limit { return Some(EndWhy::Dawn { sun_deg: sun }); }
    }
    if let (Some(limit), Some(alt)) = (req.end_when_below_deg, target_alt) {
        if alt < limit { return Some(EndWhy::Low { alt_deg: alt }); }
    }
    None
}

fn sky_now(st: &crate::status::Status) -> (Option<f64>, Option<f64>) {
    (st.sky_sun.as_ref().map(|s| s.altitude_deg), st.mount.as_ref().and_then(|m| m.pointing.as_ref()).and_then(|p| p.altitude_deg))
}

/// What the mount is sent to when a plan ends by itself.
async fn after(engine: &Handle, then: Option<&str>) {
    let _ = match then {
        Some("home") => engine.call(Command::MountHome { switched_on_at_home: false }).await,
        Some("park") => engine.call(Command::MountPark).await,
        _ => return,
    };
}

/// The plan as it will run: checked, cleaned and flattened (rounds times steps).
#[derive(Debug)]
pub struct Flat {
    pub name: String,
    pub list: Vec<PlanStep>,
    pub rounds: u32,
    pub per_round: usize,
}

pub fn check(req: &PlanRequest) -> Result<Flat, String> {
    if req.steps.is_empty() || req.steps.len() > MAX_STEPS {
        return Err(crate::msg::keyed("error.night.plan_steps", &[("max", MAX_STEPS.to_string())]));
    }
    let rounds = req.rounds.unwrap_or(1);
    if rounds == 0 || rounds > MAX_ROUNDS {
        return Err(crate::msg::keyed("error.night.plan_rounds", &[("max", MAX_ROUNDS.to_string())]));
    }
    let mut steps = Vec::new();
    for s in &req.steps {
        if s.frames == 0 || s.frames > MAX_FRAMES {
            return Err(crate::msg::keyed("error.night.plan_frames", &[("max", MAX_FRAMES.to_string())]));
        }
        if s.exposure_s.is_some_and(|e| !e.is_finite() || e <= 0.0 || e > MAX_EXPOSURE_S) || s.gain.is_some_and(|g| !g.is_finite() || g < 0.0) {
            return Err(crate::msg::keyed("error.night.plan_exposure", &[("max", MAX_EXPOSURE_S.to_string())]));
        }
        let filter = s.filter.as_deref().map(|f| clean_text(f, TextLimit::NAME)).filter(|f| !f.is_empty());
        steps.push(PlanStep { filter, frames: s.frames, exposure_s: s.exposure_s, gain: s.gain });
    }
    if !matches!(req.format.as_deref(), None | Some("fits") | Some("ser") | Some("png")) {
        return Err(crate::msg::keyed("error.night.plan_format", &[]));
    }
    if req.end_when_sun_above_deg.is_some_and(|d| !(-30.0..=0.0).contains(&d)) || req.end_when_below_deg.is_some_and(|d| !(0.0..=80.0).contains(&d)) {
        return Err(crate::msg::keyed("error.night.plan_limits", &[]));
    }
    if !matches!(req.then.as_deref(), None | Some("none") | Some("home") | Some("park")) {
        return Err(crate::msg::keyed("error.night.plan_then", &[]));
    }
    let name = req.name.as_deref().map(|n| clean_text(n, TextLimit::NAME)).filter(|n| !n.is_empty()).unwrap_or_default();
    let per_round = steps.len();
    let list = (0..rounds).flat_map(|_| steps.clone()).collect();
    Ok(Flat { name, list, rounds, per_round })
}

/// The folder name of a step: the plan's name and the filter, so "M31_Ha" and "M31_OIII" sit side by side.
pub fn step_name(name: &str, filter: Option<&str>) -> Option<String> {
    let f = filter.map(|f| f.chars().map(|c| if c.is_alphanumeric() || c == '-' { c } else { '_' }).collect::<String>());
    match (name.is_empty(), f) {
        (true, None) => None,
        (true, Some(f)) => Some(f),
        (false, None) => Some(name.to_string()),
        (false, Some(f)) => Some(format!("{name}_{f}")),
    }
}

async fn wait(stop: &AtomicBool, d: Duration) -> bool {
    tokio::time::sleep(d).await;
    stop.load(Ordering::Relaxed)
}

/// Runs the plan to its end. Ends in `done`, `stopped` or `failed`; never panics the server.
pub async fn run(engine: Handle, night: Arc<Night>, req: PlanRequest, flat: Flat) {
    let total: u32 = flat.list.iter().map(|s| s.frames).sum();
    let steps_total = flat.list.len() as u32;
    let mut before = 0u32;
    let last_index = flat.list.len() - 1;
    for (i, step) in flat.list.iter().enumerate() {
        if night.stop.load(Ordering::Relaxed) { return end(&night, "stopped", before, say("night.plan_stopped", &[])); }
        let (sun, alt) = sky_now(&engine.status_now());
        if let Some(why) = must_end(&req, sun, alt) { return early(&engine, &night, &req, before, why).await; }
        let round = (i / flat.per_round) as u32 + 1;
        night.set(|p| {
            p.step = i as u32 + 1;
            p.round = round;
            p.filter = step.filter.clone();
            let (m, k, par) = say("night.plan_step", &[("step", (i + 1).to_string()), ("steps", steps_total.to_string()), ("filter", step.filter.clone().unwrap_or_default()), ("frames", step.frames.to_string())]);
            (p.message, p.message_key, p.message_params) = (m, k, par);
        });
        if let Some(e) = step.exposure_s {
            if let Err(e) = engine.call(Command::SetControl { id: skyctl_core::camera::CTRL_EXPOSURE_US.into(), value: (e * 1e6).round() }).await {
                return end(&night, "failed", before, (e.clone(), crate::msg::lookup(&e).map(|k| k.0), None));
            }
        }
        if let Some(g) = step.gain {
            if let Err(e) = engine.call(Command::SetControl { id: "gain".into(), value: g }).await {
                return end(&night, "failed", before, (e.clone(), crate::msg::lookup(&e).map(|k| k.0), None));
            }
        }
        let last_file = engine.status_now().capture.last_file;
        let start = Command::CaptureBursts {
            name: step_name(&flat.name, step.filter.as_deref()),
            frames: Some(step.frames),
            seconds: None,
            interval_s: None,
            bursts: None,
            format: Some(req.format.clone().unwrap_or_else(|| "fits".into())),
            on_full: req.on_full.clone(),
            home_when_done: req.home_when_done && i == last_index,
            filter: step.filter.clone(),
        };
        if let Err(e) = engine.call(start).await {
            return end(&night, "failed", before, (e.clone(), crate::msg::lookup(&e).map(|k| k.0), None));
        }
        // the step runs until the engine's capture is idle again
        let began = Instant::now();
        let mut saw_active = false;
        let mut done_here = 0u32;
        loop {
            if wait(&night.stop, POLL).await {
                let _ = engine.call(Command::CaptureStop).await;
                // the stop takes a moment (the buffer is written out): wait for the engine to be idle before saying so
                let t = Instant::now();
                while engine.status_now().capture.state != "idle" && t.elapsed() < Duration::from_secs(60) { tokio::time::sleep(POLL).await; }
                return end(&night, "stopped", before + done_here, say("night.plan_stopped", &[]));
            }
            let st = engine.status_now();
            let (sun, alt) = sky_now(&st);
            if let Some(why) = must_end(&req, sun, alt) {
                let _ = engine.call(Command::CaptureStop).await;
                let t = Instant::now();
                while engine.status_now().capture.state != "idle" && t.elapsed() < Duration::from_secs(60) { tokio::time::sleep(POLL).await; }
                return early(&engine, &night, &req, before + done_here, why).await;
            }
            let c = &st.capture;
            if c.state != "idle" {
                saw_active = true;
                done_here = c.done.min(step.frames);
                let now_done = before + done_here;
                night.set(|p| p.frames_done = now_done);
                continue;
            }
            // idle: it ended, or it has not started yet (a one-frame step can end between two looks)
            let finished_a_file = c.last_file != last_file;
            if saw_active || finished_a_file || began.elapsed() > Duration::from_secs(10) {
                if let Some(why) = c.stopped_early.clone() {
                    return end(&night, "failed", before + done_here, (why, None, None));
                }
                if !saw_active && !finished_a_file {
                    return end(&night, "failed", before, say("night.plan_did_not_start", &[]));
                }
                // somebody pressed Stop on the recording itself: the plan does not carry on without them
                if saw_active && done_here < step.frames && c.last_file == last_file {
                    return end(&night, "stopped", before + done_here, say("night.plan_stopped", &[]));
                }
                break;
            }
        }
        before += step.frames;
        night.set(|p| p.frames_done = before);
    }
    end(&night, "done", total, say("night.plan_done", &[("frames", total.to_string())]));
    after(&engine, req.then.as_deref()).await;
}

/// The plan ends by itself because of its own limit (dawn, or the target too low): what was taken is kept, and the mount goes where `then` says.
async fn early(engine: &Handle, night: &Night, req: &PlanRequest, frames: u32, why: EndWhy) {
    let m = match why {
        EndWhy::Dawn { sun_deg } => say("night.plan_dawn", &[("sun", format!("{sun_deg:.1}"))]),
        EndWhy::Low { alt_deg } => say("night.plan_low", &[("alt", format!("{alt_deg:.1}"))]),
    };
    end(night, "ended", frames, m);
    after(engine, req.then.as_deref()).await;
}

fn end(night: &Night, phase: &'static str, frames_done: u32, msg: (String, Option<String>, Option<serde_json::Map<String, serde_json::Value>>)) {
    night.set(|p| {
        p.phase = phase;
        p.frames_done = frames_done;
        p.ended_unix = Some(unix_now());
        (p.message, p.message_key, p.message_params) = msg;
    });
}

fn refuse(status: StatusCode, e: String) -> Response {
    (status, Json(error_body(&e))).into_response()
}

/// `POST /api/night/plan`: checks the plan, starts it in the background and answers at once. Moves nothing by itself (it takes pictures; the wheel turns).
pub async fn start(State(st): State<AppState>, Json(req): Json<PlanRequest>) -> Response {
    let night = st.opts.night.clone();
    let flat = match check(&req) {
        Ok(f) => f,
        Err(e) => return refuse(StatusCode::BAD_REQUEST, e),
    };
    if night.running() {
        return refuse(StatusCode::CONFLICT, crate::msg::keyed("error.night.plan_running", &[]));
    }
    if st.engine.status_now().capture.state != "idle" {
        return refuse(StatusCode::CONFLICT, crate::msg::keyed("error.a_recording_is_running", &[]));
    }
    let (sun, alt) = sky_now(&st.engine.status_now());
    if req.end_when_sun_above_deg.is_some() && sun.is_none() {
        return refuse(StatusCode::BAD_REQUEST, crate::msg::keyed("error.night.plan_needs_site", &[]));
    }
    if req.end_when_below_deg.is_some() && alt.is_none() {
        return refuse(StatusCode::BAD_REQUEST, crate::msg::keyed("error.night.plan_needs_altitude", &[]));
    }
    if must_end(&req, sun, alt).is_some() {
        return refuse(StatusCode::BAD_REQUEST, crate::msg::keyed("error.night.plan_limit_met", &[]));
    }
    let frames_total: u32 = flat.list.iter().map(|s| s.frames).sum();
    let (message, message_key, message_params) = say("night.plan_starting", &[]);
    night.stop.store(false, Ordering::Relaxed);
    *night.plan.lock().unwrap_or_else(|e| e.into_inner()) = Some(PlanStatus { phase: "running", message, message_key, message_params, step: 0, steps_total: flat.list.len() as u32, round: 1, rounds: flat.rounds, filter: None, frames_done: 0, frames_total, started_unix: unix_now(), ended_unix: None });
    let out = json!({ "steps_total": flat.list.len(), "frames_total": frames_total, "rounds": flat.rounds });
    tokio::spawn(run(st.engine.clone(), night, req, flat));
    Json(out).into_response()
}

/// `POST /api/night/plan/stop`: ends the plan and the step it is in (the frames already taken are kept).
pub async fn stop(State(st): State<AppState>) -> Response {
    let night = st.opts.night.clone();
    if !night.running() {
        return refuse(StatusCode::CONFLICT, crate::msg::keyed("error.night.plan_not_running", &[]));
    }
    night.stop.store(true, Ordering::Relaxed);
    Json(json!({})).into_response()
}

/// `GET /api/night/plan`: the plan as the status carries it (`null` when none was started since the server started).
pub async fn get(State(st): State<AppState>) -> Json<serde_json::Value> {
    Json(serde_json::to_value(st.opts.night.plan_status()).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(steps: Vec<PlanStep>) -> PlanRequest {
        PlanRequest { name: Some("M 31".into()), steps, rounds: None, format: None, on_full: None, home_when_done: false, end_when_sun_above_deg: None, end_when_below_deg: None, then: None }
    }
    fn step(f: Option<&str>, n: u32) -> PlanStep {
        PlanStep { filter: f.map(String::from), frames: n, exposure_s: Some(30.0), gain: None }
    }

    #[test]
    fn a_plan_is_the_steps_taken_round_after_round() {
        let mut r = req(vec![step(Some("L"), 10), step(Some("R"), 5)]);
        r.rounds = Some(3);
        let f = check(&r).unwrap();
        assert_eq!(f.list.len(), 6);
        assert_eq!(f.per_round, 2);
        assert_eq!(f.list[2].filter.as_deref(), Some("L"));
        assert_eq!(f.list.iter().map(|s| s.frames).sum::<u32>(), 45);
    }

    #[test]
    fn a_bad_plan_is_refused_with_its_reason() {
        assert!(check(&req(vec![])).is_err());
        assert!(check(&req(vec![step(None, 0)])).is_err());
        assert!(check(&req(vec![step(None, MAX_FRAMES + 1)])).is_err());
        let mut s = step(None, 1);
        s.exposure_s = Some(f64::NAN);
        assert!(check(&req(vec![s])).is_err());
        let mut r = req(vec![step(None, 1)]);
        r.rounds = Some(0);
        assert!(check(&r).is_err());
        r.rounds = Some(1);
        r.format = Some("tiff".into());
        assert!(check(&r).is_err());
        assert!(check(&req((0..=MAX_STEPS).map(|_| step(None, 1)).collect())).is_err());
    }

    #[test]
    fn a_filter_name_is_cleaned_and_makes_a_safe_folder_name() {
        let f = check(&req(vec![step(Some("  Ha\u{0007} 7nm "), 1)])).unwrap();
        let name = f.list[0].filter.clone().unwrap();
        assert!(!name.contains('\u{7}'));
        assert_eq!(step_name("M31", Some("OIII")).as_deref(), Some("M31_OIII"));
        assert_eq!(step_name("", Some("Ha 7nm/x")).as_deref(), Some("Ha_7nm_x"));
        assert_eq!(step_name("M31", None).as_deref(), Some("M31"));
        assert_eq!(step_name("", None), None);
    }

    use std::path::{Path, PathBuf};

    fn engine(name: &str) -> (Handle, PathBuf) {
        let dir = std::env::temp_dir().join(format!("skyctl-night-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let storage = Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (h, _t) = crate::engine::spawn(storage, Default::default(), Default::default());
        (h, dir)
    }

    async fn ready(h: &Handle) {
        let t0 = Instant::now();
        loop {
            match h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim_cooled".into() }).await {
                Ok(_) => break,
                Err(e) if e.contains("still writing") && t0.elapsed().as_secs() < 20 => tokio::time::sleep(Duration::from_millis(100)).await,
                Err(e) => panic!("opening the camera: {e}"),
            }
        }
        h.call(Command::OpenFilterWheel { driver: "simulator".into(), id: "0".into() }).await.unwrap();
        h.call(Command::FilterWheelSettings { names: Some(vec!["L".into(), "Ha".into(), "OIII".into(), "SII".into(), "R".into()]), slots: None }).await.unwrap();
        while h.status_now().camera.map_or(0, |c| c.width) == 0 { assert!(t0.elapsed().as_secs() < 30, "no frame"); tokio::time::sleep(Duration::from_millis(100)).await; }
    }

    fn folders(dir: &Path) -> Vec<String> {
        let mut out = Vec::new();
        fn walk(p: &Path, out: &mut Vec<String>) {
            if let Ok(rd) = std::fs::read_dir(p) { for e in rd.flatten() { if e.path().is_dir() { out.push(e.file_name().to_string_lossy().into_owned()); walk(&e.path(), out); } } }
        }
        walk(&dir.join("data"), &mut out);
        out
    }

    async fn phase_is(n: &Night, want: &str, secs: u64) -> bool {
        let t0 = Instant::now();
        while t0.elapsed().as_secs() < secs { if n.plan_status().is_some_and(|p| p.phase == want) { return true; } tokio::time::sleep(Duration::from_millis(100)).await; }
        false
    }

    fn begin(n: &Night, flat: &Flat) {
        *n.plan.lock().unwrap() = Some(PlanStatus { phase: "running", message: String::new(), message_key: None, message_params: None, step: 0, steps_total: flat.list.len() as u32, round: 1, rounds: flat.rounds, filter: None, frames_done: 0, frames_total: 0, started_unix: 0.0, ended_unix: None });
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_plan_takes_each_filter_in_turn_into_its_own_folder() {
        let (h, dir) = engine("two");
        ready(&h).await;
        let mut r = req(vec![step(Some("L"), 3), step(Some("Ha"), 2)]);
        r.name = Some("M31".into());
        let flat = check(&r).unwrap();
        let n = Arc::new(Night::default());
        begin(&n, &flat);
        tokio::spawn(run(h.clone(), n.clone(), r, flat));
        let ok = phase_is(&n, "done", 120).await;
        let p = n.plan_status().unwrap();
        assert!(ok, "the plan did not finish: {p:?}");
        assert_eq!(p.frames_done, 5);
        let f = folders(&dir).join(" ");
        assert!(f.contains("M31_L") && f.contains("M31_Ha"), "folders: {f}");
        assert_eq!(h.status_now().filter_wheel.unwrap().position, Some(1));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn stop_ends_the_plan_and_the_step() {
        let (h, _dir) = engine("stop");
        ready(&h).await;
        let flat = check(&req(vec![step(Some("L"), 100_000)])).unwrap();
        let n = Arc::new(Night::default());
        begin(&n, &flat);
        tokio::spawn(run(h.clone(), n.clone(), req(vec![step(Some("L"), 100_000)]), flat));
        let t0 = Instant::now();
        while h.status_now().capture.state == "idle" { assert!(t0.elapsed().as_secs() < 30, "never started"); tokio::time::sleep(Duration::from_millis(100)).await; }
        n.stop.store(true, Ordering::Relaxed);
        assert!(phase_is(&n, "stopped", 90).await, "{:?}", n.plan_status());
        assert_eq!(h.status_now().capture.state, "idle");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_filter_the_wheel_does_not_have_fails_the_plan_with_the_engines_reason() {
        let (h, _dir) = engine("nofilter");
        ready(&h).await;
        let r = req(vec![step(Some("UVIR"), 2)]);
        let flat = check(&r).unwrap();
        let n = Arc::new(Night::default());
        begin(&n, &flat);
        tokio::spawn(run(h.clone(), n.clone(), r, flat));
        assert!(phase_is(&n, "failed", 30).await);
        assert!(n.plan_status().unwrap().message.contains("UVIR"));
    }

    #[test]
    fn the_limits_end_a_plan_only_when_they_are_read_and_crossed() {
        let mut r = req(vec![step(None, 1)]);
        r.end_when_sun_above_deg = Some(-12.0);
        r.end_when_below_deg = Some(30.0);
        assert_eq!(must_end(&r, Some(-20.0), Some(45.0)), None);
        assert_eq!(must_end(&r, Some(-11.0), Some(45.0)), Some(EndWhy::Dawn { sun_deg: -11.0 }));
        assert_eq!(must_end(&r, Some(-20.0), Some(29.0)), Some(EndWhy::Low { alt_deg: 29.0 }));
        // a reading that is missing does not end the night
        assert_eq!(must_end(&r, None, None), None);
        // no limit, no end
        assert_eq!(must_end(&req(vec![step(None, 1)]), Some(10.0), Some(-5.0)), None);
        r.end_when_sun_above_deg = Some(5.0);
        assert!(check(&r).is_err());
        r.end_when_sun_above_deg = Some(-12.0);
        r.then = Some("explode".into());
        assert!(check(&r).is_err());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_target_that_is_too_low_ends_the_plan_and_the_frames_taken_are_kept() {
        let (h, dir) = engine("low");
        ready(&h).await;
        h.call(Command::SetSite { latitude: 60.0, longitude: 10.0 }).await.unwrap();
        h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
        let t0 = Instant::now();
        while h.status_now().mount.and_then(|m| m.pointing).and_then(|p| p.altitude_deg).is_none() { assert!(t0.elapsed().as_secs() < 30, "the mount's altitude is never read"); tokio::time::sleep(Duration::from_millis(100)).await; }
        let mut r = req(vec![step(Some("L"), 100_000)]);
        r.end_when_below_deg = Some(80.0); // the simulated mount at home points near the pole of a latitude-60 site: below 80
        r.then = Some("home".into());
        let flat = check(&r).unwrap();
        let n = Arc::new(Night::default());
        begin(&n, &flat);
        tokio::spawn(run(h.clone(), n.clone(), r, flat));
        assert!(phase_is(&n, "ended", 90).await, "{:?}", n.plan_status());
        assert!(n.plan_status().unwrap().message.contains("sank"), "{:?}", n.plan_status());
        assert_eq!(h.status_now().capture.state, "idle");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
