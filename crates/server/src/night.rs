//! The unguided deep-sky night, the parts that run beside the engine: a plan with several filters in turn.
//!
//! The engine owns the hardware and does one thing at a time; a plan is a list of those things. This runner sits in the HTTP layer (never in
//! `engine/`, which is frozen for features, ADR 0068): it sends the engine's own commands, one step after the other, and reads the status to know
//! a step has ended. So every rule of a recording (the wheel is read back before the first frame, a folder per burst, the buffer, the resume
//! after a camera drop) is the engine's, not copied here. What this adds is the order, the count and the exposure of each step.
//!
//! A plan survives nothing: if the server restarts, the step that was cut off is NOT taken again (the engine finds the plan's mark, `night.run`,
//! and drops the recording plan of the step instead of resuming it, ADR 0034 amendment) and the steps after it are not started; a notice says to
//! start the night plan again. The persistent run (design PR #834) replaces this.

use crate::api::{error_body, AppState};
use crate::engine::{Command, Handle};
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::json;
use skyctl_core::{clean_text, Axis, TextLimit};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const MAX_STEPS: usize = 12;
pub const MAX_ROUNDS: u32 = 100;
pub const MAX_FRAMES: u32 = 100_000;
pub const MAX_EXPOSURE_S: f64 = 3600.0;

/// How a runner looks at the engine: every this often.
pub(crate) const POLL: Duration = Duration::from_millis(250);

/// One step of a plan: `frames` frames through `filter` (the wheel's slot name; none: whatever is in the beam), at `exposure_s` when given.
#[derive(Clone, Debug, Deserialize, Serialize, schemars::JsonSchema)]
pub struct PlanStep {
    pub filter: Option<String>,
    pub frames: u32,
    /// Seconds. Left out: the camera's exposure as it is.
    pub exposure_s: Option<f64>,
    /// The camera's gain. Left out: as it is.
    pub gain: Option<f64>,
    /// The camera's offset (black level). Left out, or a camera without one: as it is.
    #[serde(default)]
    pub offset: Option<f64>,
    /// The camera's binning (1 to 8). Left out: as it is.
    #[serde(default)]
    pub bin: Option<u32>,
    /// Switched off: the step stays in the plan (and in its numbering) but is skipped, and the run state lists it in `skipped`. Default false.
    #[serde(default)]
    pub disabled: bool,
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
    /// What to do with the mount after the plan ends by itself (done, dawn, low or the chosen time): `none` (default), `home` or `park`. Never after Stop or a failure.
    pub then: Option<String>,
    /// End the plan at this time (Unix seconds, within the next 48 hours): the night's end by the clock, whatever the Sun and the target do.
    pub end_at_unix: Option<f64>,
    /// Switch the camera's cooler off after the plan ends by itself (done, dawn, low or time). Never after Stop or a failure. Default false.
    #[serde(default)]
    pub cooler_off: bool,
    /// Warm the camera up over this many minutes (5 to 30) after the mount is parked or home, instead of switching the cooler off at once
    /// (ADR 0099). Takes the place of `cooler_off`; the End waits for the warm-up to finish. Left out: none.
    #[serde(default)]
    pub warm_min: Option<u32>,
    /// The target (`dso:`, `star:` or `user:` id): the meridian flip goes to it again, and re-centres on it.
    pub object_id: Option<String>,
    /// The meridian flip for a night target: when the mount is this many minutes past its meridian (0 to 15), the plan pauses between frames, goes to the
    /// target again (the mount turns over), settles, re-centres and carries on. Needs `object_id`. Left out: no flip (a mount that is not turned over
    /// stops tracking or hits its limit: the person decides).
    pub flip_after_min: Option<f64>,
    /// Re-centre after the flip with a solve (default true; a solve that fails never stops the night, the Go to's aim is kept).
    pub flip_recentre: Option<bool>,
    /// Seconds to wait after the flip's Go to before the first picture (0 to 120, default 10).
    pub flip_settle_s: Option<f64>,
    /// The clock of the mount may be unsynced for the flip's Go to.
    #[serde(default)]
    pub allow_unsynced_clock: bool,
    /// Dither between frames: a small move of the mount between the groups of frames, never during a frame. Left out: none.
    pub dither: Option<DitherRequest>,
    /// Loop for a time: after the last step another round starts while this many seconds (60 to 172800) since the plan started have not passed; the round in
    /// progress is always finished. Instead of `rounds` (not both); the mount goes where `then` says, `home_when_done` is refused. Left out: `rounds`.
    pub loop_for_s: Option<f64>,
    /// Autofocus on stars after every N frames (between frames, never during one). Needs a focuser; left out: none.
    pub autofocus: Option<crate::nightnodes::AutofocusTrigger>,
    /// Bring the camera back after a download failure or a drop, and carry on with the frames that are left. Left out: the plan fails as before.
    pub reconnect_camera: Option<crate::nightnodes::ReconnectRequest>,
    /// Nodes before the first frame, one after the other (cover open, panel light). Needs the flat cover connected.
    #[serde(default)]
    pub start_nodes: Vec<crate::nightnodes::NodeAction>,
    /// Nodes after the plan is done or ended by itself (like `then`; never after Stop or a failure), before `then`.
    #[serde(default)]
    pub end_nodes: Vec<crate::nightnodes::NodeAction>,
    /// What only a plan run has (`runtriggers.rs`): never part of a request.
    #[serde(skip)]
    #[schemars(skip)]
    pub run: crate::runtriggers::RunRules,
}

impl PlanRequest {
    /// Where the run's Go to, flip and re-centring point: the object and the frame's offset from it.
    pub(crate) fn aim(&self) -> Option<crate::aim::Aim> {
        self.object_id.as_deref().map(|id| crate::aim::Aim::new(id, self.run.offset))
    }
}

/// A dither: after every `every_frames` frames the mount is nudged to a new place within `arcsec` of where the plan started.
#[derive(Clone, Debug, Deserialize, Serialize, schemars::JsonSchema)]
pub struct DitherRequest {
    /// Frames between two nudges (1 to 100, default 1).
    pub every_frames: Option<u32>,
    /// How far from the start the mount may wander, arcseconds of sky (1 to 60, default 10).
    pub arcsec: Option<f64>,
    /// Seconds to wait after a nudge before the next frame (0 to 120, default 5).
    pub settle_s: Option<f64>,
    /// The seed of the walk: the same seed, the same nudges (default 1).
    pub seed: Option<u64>,
    /// How the places are chosen: `walk` (the default: ADR 0077's seeded walk), `random` or `spiral` (PHD2's). The two of PHD2 are for the star guider; without it the walk is used.
    #[serde(default)]
    pub mode: Option<String>,
    /// Dither along right ascension only (the walk and PHD2's patterns; PHD2's also do it when Dec guiding is off).
    #[serde(default)]
    pub ra_only: Option<bool>,
}

/// One stage of the night's meridian flip, for the timeline.
#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct FlipStage {
    pub at_unix: f64,
    /// `pausing`, `going`, `settling`, `centring`, `not_centred`, `resuming` or `done`.
    pub stage: &'static str,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_params: Option<serde_json::Map<String, serde_json::Value>>,
}

/// The night's meridian flip (`status.filter_plan.flip`).
#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct NightFlip {
    /// `armed` (waiting for the meridian), `not_armed` (the mount was already past the flip point when the plan started: nothing is done), `running`, `done` or `failed`.
    pub phase: &'static str,
    pub stages: Vec<FlipStage>,
}

/// The dither so far (`status.filter_plan.dither`).
#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct DitherLog {
    /// Nudges made, and nudges that were skipped (guiding on, a Go to running, no tracking, a refused move).
    pub count: u32,
    pub skipped: u32,
    /// Where the mount has been moved to from where the plan started, arcseconds of sky (right ascension, declination), as commanded.
    pub offset_ra_arcsec: f64,
    pub offset_dec_arcsec: f64,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_params: Option<serde_json::Map<String, serde_json::Value>>,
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
    /// When the plan ends by the clock, if it was given one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ends_at_unix: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flip: Option<NightFlip>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dither: Option<DitherLog>,
    /// What the sequencer nodes report (all empty for a plan that uses none).
    #[serde(flatten)]
    pub nodes: crate::nightnodes::PlanNodes,
}

/// The runner's shared state: what the status shows, and the Stop.
#[derive(Default)]
pub struct Night {
    pub(crate) plan: Mutex<Option<PlanStatus>>,
    pub(crate) stop: AtomicBool,
    /// Another box's page started, resumed or cut short the run that goes on: its End leaves the box on (`runend::remote_hand`, ADR 0093).
    pub(crate) remote_hand: AtomicBool,
    /// The re-centre loop (`recentre.rs`): what the status shows, and its Stop.
    pub(crate) recentre: Mutex<Option<crate::recentre::RecentreStatus>>,
    pub(crate) recentre_stop: AtomicBool,
    /// The autofocus on stars (`starfocus.rs`).
    pub(crate) focus: Mutex<Option<crate::starfocus::StarFocusStatus>>,
    pub(crate) focus_stop: AtomicBool,
    /// Where the night plan's mark is written (`seqplan::night_mark`); set by the start route. None (a test, or a runner with no disk): no mark.
    pub(crate) mark: Mutex<Option<std::path::PathBuf>>,
    /// Where the run journals live (`nightrun.rs`); set at start by main. None: no journal.
    pub(crate) runs: Mutex<Option<crate::nightrun::RunsDirs>>,
    pub(crate) log: Mutex<Option<crate::runrec::RunLog>>,
    /// What the recovery prologue found after a restart (`runcheck.rs`); shown as `status.run_recovery`.
    pub(crate) recovery: Mutex<Option<crate::runcheck::RunRecovery>>,
    /// The run carried on by itself after a restart (`runcheck.rs`); shown as `status.run_carried_on` until the run ends or another starts.
    pub(crate) carried_on: Mutex<Option<crate::runcheck::CarriedOn>>,
    /// The last hand run (`handrun.rs`), shown as `status.hand_run`.
    pub(crate) hand_run: Mutex<Option<crate::handrun::HandRun>>,
    /// The live stack for observing now (`livestack.rs`), shown as `status.live_stack`.
    pub(crate) live_stack: crate::livestack::Shared,
    /// The plan's executor (`planrun.rs`) runs one target after the other through `run_plan`: while this is set `end` records how a target ended
    /// (`outcome`) and leaves the plan's phase `running`, so that a Stop or a second start never sees a gap between two targets.
    pub(crate) hold: AtomicBool,
    pub(crate) outcome: Mutex<Option<(&'static str, Say)>>,
    /// The journal's node id of each flat step of the target being taken (empty: `stepN`, the night runner's own).
    pub(crate) node_ids: Mutex<Vec<String>>,
    /// What the plan's executor says (`status.plan_run`).
    pub(crate) exec: Mutex<Option<crate::planrun::ExecStatus>>,
    /// Held by an edit of the running plan (`runedit.rs`) from its check to its write, and by the executor when it enters a target (`planrun.rs`), so
    /// that an edit never lands on a target that is being entered.
    pub(crate) edit_gate: Mutex<()>,
    /// The plan's revision the run holds and the revision an Undo would take back (`runedit.rs`); shown in `status.plan_run`.
    pub(crate) edit_info: Mutex<(u64, Option<u64>)>,
    /// Set when the mount did not do what it was told (a Go to that timed out, a flip that did not turn over): the night's End then sends only stops
    /// (error-handling.md, section 3 and question 7). Cleared when a plan starts and taken when its End runs.
    pub(crate) mount_fault: Mutex<Option<&'static str>>,
    /// Set while the mount's own geometry says a Go to to the target would NOT turn it over yet (`flip_geometry_watch`): the flip, though due by the clock, waits.
    /// Unset when the geometry says it would, when the driver cannot say, or when the wait is over.
    pub(crate) flip_wait: AtomicBool,
    /// Tests only: the minutes past the meridian after which the flip stops waiting for the geometry (`FLIP_WAIT_MAX_MIN` when `None`).
    pub(crate) flip_wait_cap_min: Mutex<Option<f64>>,
    /// The name of the target whose failure the plan answered with `wait` (`on_error.then`), until the run's end has used it.
    pub(crate) policy_wait: Mutex<Option<String>>,
    /// Set when the camera has been stuck in its driver long enough that the run waits (`stallwatch.rs`): the seconds it had been stalled. Cleared when a plan
    /// starts and taken when the run ends.
    pub(crate) camera_wait: Mutex<Option<u32>>,
    /// When the frames first became unguided (the guide stars lost, the guide camera gone), for `status.plan_run.unguided` (`runsignals.rs`).
    pub(crate) unguided_since: Mutex<Option<f64>>,
    /// The star count of every frame of the run's step folders, measured in the background (`star_watch`), for `status.plan_run.no_stars`.
    pub(crate) stars: std::sync::Arc<Mutex<StarWatch>>,
    /// The box's custom horizon (`limits.rs`): loaded at the start and replaced by `PUT /api/horizon`.
    horizon: Mutex<std::sync::Arc<crate::limits::Horizon>>,
    /// The running target's star-size alert: (rise in percent, frames in a row). None: off.
    pub(crate) hfr_rule: Mutex<Option<(f64, u32)>>,
    /// What the run remembers between frames (`runtriggers.rs`), and whether the guider runs because the run started it.
    pub(crate) memory: Mutex<crate::runtriggers::Memory>,
    pub(crate) guided_by_run: AtomicBool,
    /// The run wanted guiding and the guider is not guiding: it could not start, or stopped by itself (`runsignals`: the run bar says unguided).
    pub(crate) guide_down: AtomicBool,
    /// Seconds the plan run's clock is ahead of the box's: always 0 outside tests, which move it instead of sleeping.
    pub(crate) clock_ahead_s: Mutex<f64>,
    /// A pause of a recording waits for the frame being exposed (`POST /api/capture/pause`).
    pub(crate) pause_after_frame: AtomicBool,
    /// What a person asked of the live plan run: skip, end, pause (`runcontrol.rs`).
    pub(crate) control: Mutex<crate::runcontrol::Control>,
}

/// The star counts of the run's frames, one frame at a time on a thread of its own, never in the engine. The journal counts a step's frames only when the step
/// ends, so the files of the step's folders are read as they arrive.
#[derive(Default)]
pub(crate) struct StarWatch {
    run_id: String,
    /// Frame file -> (modified time in seconds, target, stars). A file that cannot be read yet is tried again at the next look.
    measured: std::collections::BTreeMap<std::path::PathBuf, (u64, String, u32, Option<f64>)>,
    /// Frames a hold has answered for.
    forgiven: std::collections::BTreeSet<std::path::PathBuf>,
    last_look: Option<std::time::Instant>,
    busy: bool,
    /// The alert is up: the journal says so once when it rises and once when it clears.
    up: bool,
    hfr_up: bool,
}

/// How often the step folders are looked at, and the frames measured by one look (a star measure of a big frame takes a second or two).
const STAR_LOOK_EVERY: std::time::Duration = std::time::Duration::from_secs(5);
const STAR_PER_LOOK: usize = 3;

fn frame_files(dir: &std::path::Path) -> Vec<(std::path::PathBuf, u64)> {
    let Ok(rd) = std::fs::read_dir(dir) else { return vec![] };
    rd.flatten()
        .filter(|e| e.path().extension().and_then(|x| x.to_str()).is_some_and(|x| x.eq_ignore_ascii_case("fits") || x.eq_ignore_ascii_case("fit")))
        .filter_map(|e| {
            let m = e.metadata().ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
            Some((e.path(), m))
        })
        .collect()
}

/// The oldest frames of the step folders not measured yet, measured (up to [`STAR_PER_LOOK`]).
type Measured = Vec<(std::path::PathBuf, (u64, String, u32, Option<f64>))>;
fn look(folders: &[(String, std::path::PathBuf)], known: &std::collections::BTreeSet<std::path::PathBuf>) -> Measured {
    let mut todo: Vec<(u64, std::path::PathBuf, String)> = folders.iter().flat_map(|(step, dir)| frame_files(dir).into_iter().map(move |(p, m)| (m, p, step.clone()))).filter(|f| !known.contains(&f.1)).collect();
    todo.sort();
    todo.into_iter().take(STAR_PER_LOOK).filter_map(|(m, p, step)| {
        let r = crate::imagehistory::measure_file(&p, "", "", "").ok()?;
        Some((p, (m, step, r.stars, r.hfr_px)))
    }).collect()
}

/// The run's frames as `(step, stars)` in the order they were taken, and a look at the folders when one is due.
fn star_watch(n: &Night, run_id: Option<&str>) -> (Option<crate::runsignals::RunNoStars>, Option<crate::runsignals::RunHfrRise>) {
    let Some(run_id) = run_id else { return (None, None) };
    let folders = n.log.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|l| l.step_folders()).unwrap_or_default();
    let mut w = n.stars.lock().unwrap_or_else(|e| e.into_inner());
    if w.run_id != run_id { *w = StarWatch { run_id: run_id.to_string(), ..Default::default() } }
    if !w.busy && !folders.is_empty() && w.last_look.map_or(true, |t| t.elapsed() >= STAR_LOOK_EVERY) {
        w.busy = true;
        w.last_look = Some(std::time::Instant::now());
        let (state, id) = (n.stars.clone(), run_id.to_string());
        std::thread::spawn(move || {
            let known: std::collections::BTreeSet<std::path::PathBuf> = state.lock().unwrap_or_else(|e| e.into_inner()).measured.keys().cloned().collect();
            let done = look(&folders, &known);
            let mut w = state.lock().unwrap_or_else(|e| e.into_inner());
            if w.run_id == id { w.measured.extend(done) }
            w.busy = false;
        });
    }
    let mut all: Vec<(&u64, &std::path::PathBuf, &(u64, String, u32, Option<f64>))> = w.measured.iter().filter(|(p, _)| !w.forgiven.contains(*p)).map(|(p, v)| (&v.0, p, v)).collect();
    all.sort_by_key(|v| (v.0, v.1));
    let counts: Vec<(String, u32)> = all.iter().map(|v| (v.2 .1.clone(), v.2 .2)).collect();
    let rule = *n.hfr_rule.lock().unwrap_or_else(|e| e.into_inner());
    let rise = rule.and_then(|(pct, frames)| {
        let sizes: Vec<(String, u32, Option<f64>)> = all.iter().map(|v| (v.2 .1.clone(), v.2 .2, v.2 .3)).collect();
        crate::runsignals::hfr_rise(&sizes, pct, frames)
    });
    (crate::runsignals::no_stars(&counts), rise)
}

impl Night {
    pub fn horizon(&self) -> std::sync::Arc<crate::limits::Horizon> {
        self.horizon.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    pub fn set_horizon(&self, h: crate::limits::Horizon) {
        *self.horizon.lock().unwrap_or_else(|e| e.into_inner()) = std::sync::Arc::new(h);
    }
    pub fn set_runs(&self, state_dir: std::path::PathBuf, data_dir: std::path::PathBuf) {
        *self.runs.lock().unwrap_or_else(|e| e.into_inner()) = Some(crate::nightrun::RunsDirs { state_dir, data_dir });
    }
    pub fn plan_status(&self) -> Option<PlanStatus> {
        self.plan.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    pub(crate) fn set(&self, f: impl FnOnce(&mut PlanStatus)) {
        if let Some(p) = self.plan.lock().unwrap_or_else(|e| e.into_inner()).as_mut() { f(p) }
    }
    fn running(&self) -> bool {
        self.plan_status().is_some_and(|p| p.phase == "running")
    }
    /// Test hook (`/api/debug/sim-reset`): forgets what finished runs left in the status (the browser tests share one server). What still runs stays.
    pub(crate) fn forget_results(&self) {
        fn drop_unless<T>(m: &Mutex<Option<T>>, running: impl Fn(&T) -> bool) {
            let mut g = m.lock().unwrap_or_else(|e| e.into_inner());
            if !g.as_ref().is_some_and(running) { *g = None; }
        }
        drop_unless(&self.focus, |f| f.phase == "running");
        drop_unless(&self.recentre, |r| r.phase == "running");
        drop_unless(&self.plan, |p| p.phase == "running");
        // a plan run that is over (the run bar would still say Ended to the next browser test)
        drop_unless(&self.exec, |e| !matches!(e.state, "done" | "ended" | "stopped" | "failed"));
    }
}

/// Puts what the runners say into a status (the HTTP side's, like the access state).
/// The frames without stars of a hold that has ended are not counted again: the hold saw the stars come back with its own pictures.
pub(crate) fn forgive_no_stars(n: &Night, earlier: u32) {
    let mut w = n.stars.lock().unwrap_or_else(|e| e.into_inner());
    let low: Vec<_> = w.measured.iter().filter(|(_, v)| u64::from(v.2) * 4 < u64::from(earlier)).map(|(p, _)| p.clone()).collect();
    for p in low {
        w.forgiven.insert(p);
    }
}

/// The stars lost in the step being taken now, when they are (and nothing else asks for the run's frames to be judged).
fn stars_lost(n: &Night, node: &str) -> Option<u32> {
    let run_id = n.log.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|l| l.run_id.clone());
    let a = star_watch(n, run_id.as_deref()).0?;
    let w = n.stars.lock().unwrap_or_else(|e| e.into_inner());
    let last = w.measured.iter().filter(|(p, _)| !w.forgiven.contains(*p)).max_by_key(|(p, v)| (v.0, (*p).clone()))?;
    (last.1 .1 == node).then_some(a.earlier_stars)
}

pub fn stamp(s: &mut crate::status::Status, n: &Night) {
    s.filter_plan = n.plan_status();
    s.recentre = n.recentre.lock().unwrap_or_else(|e| e.into_inner()).clone();
    s.star_focus = n.focus.lock().unwrap_or_else(|e| e.into_inner()).clone();
    s.run_recovery = n.recovery.lock().unwrap_or_else(|e| e.into_inner()).clone();
    s.run_carried_on = n.carried_on.lock().unwrap_or_else(|e| e.into_inner()).clone();
    s.hand_run = n.hand_run.lock().unwrap_or_else(|e| e.into_inner()).clone();
    s.live_stack = n.live_stack.status();
    s.plan_run = n.exec.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some(e) = s.plan_run.as_mut() {
        let (rev, undo) = *n.edit_info.lock().unwrap_or_else(|e| e.into_inner());
        (e.revision, e.undo_revision) = (rev, undo);
        if !matches!(e.state, "done" | "ended" | "stopped" | "failed") {
            let mut ids: std::collections::BTreeSet<String> = n.log.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|l| crate::runedit::begun_ids(&l.state)).unwrap_or_default();
            ids.extend(e.target_id.clone());
            e.locked_targets = ids.into_iter().collect();
        }
        e.pending = crate::runcontrol::pending(n, e.state, e.target_id.as_deref());
        let ended = matches!(e.state, "done" | "ended" | "stopped" | "failed");
        if !ended {
            e.frames = n.log.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|l| crate::runsignals::step_frames(&l.state.frames)).unwrap_or_default();
        }
        let i = crate::runsignals::Inputs {
            run_state: e.state,
            waiting_for: e.waiting_for,
            waiting_until_unix: e.waiting_until_unix,
            recording_paused: s.capture.paused,
            paused_reason: s.capture.paused_reason.as_deref(),
            guide_state: s.guide.as_ref().map(|g| g.state),
            guide_unguided: s.guide.as_ref().is_some_and(|g| g.unguided),
            guide_down: n.guide_down.load(Ordering::Relaxed),
            engine_stalled_s: s.engine_stalled_s,
            mount_fault: n.mount_fault.lock().unwrap_or_else(|e| e.into_inner()).is_some(),
            camera_stalled_s: *n.camera_wait.lock().unwrap_or_else(|e| e.into_inner()),
            now_unix: unix_now(),
            pause_until_unix: n.control.lock().unwrap_or_else(|e| e.into_inner()).until,
        };
        let sig = crate::runsignals::signals(&i, &mut n.unguided_since.lock().unwrap_or_else(|e| e.into_inner()));
        (e.unsafe_, e.unguided, e.paused_until) = (sig.unsafe_, sig.unguided, sig.paused_until);
        (e.no_stars, e.hfr_rise) = if ended { (None, None) } else { star_watch(n, e.run_id.as_deref()) };
        let up = e.no_stars.is_some();
        let mut w = n.stars.lock().unwrap_or_else(|e| e.into_inner());
        if w.hfr_up != e.hfr_rise.is_some() {
            w.hfr_up = e.hfr_rise.is_some();
            if let Some(l) = n.log.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                match &e.hfr_rise {
                    Some(a) => l.note("hfr_rise", serde_json::json!({"hfr_px": a.hfr_px, "best_px": a.best_px, "rise_pct": a.rise_pct, "frames": a.frames})),
                    None => l.note("hfr_normal", serde_json::json!({})),
                }
            }
        }
        if w.up != up {
            w.up = up;
            // the run's journal says it once when it rises and once when it clears (an observation: nothing in it moves a device)
            if let Some(l) = n.log.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                match &e.no_stars {
                    Some(a) => l.note("no_stars", serde_json::json!({"frames": a.frames, "earlier_stars": a.earlier_stars})),
                    None => l.note("stars_back", serde_json::json!({})),
                }
            }
        }
    }
}

pub(crate) fn unix_now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

pub(crate) fn say(key: &str, params: &[(&str, String)]) -> (String, Option<String>, Option<serde_json::Map<String, serde_json::Value>>) {
    (crate::msg::keyed(key, params), Some(key.to_string()), Some(crate::msg::params_object(params)))
}

/// Why a plan must end now, when it must: dawn, a target too low, or the chosen time.
#[derive(Debug, PartialEq)]
pub enum EndWhy {
    Moon { sep_deg: f64 },
    MoonBright { pct: f64, max_pct: f64 },
    MoonUp,
    High { alt_deg: f64, max_deg: f64 },
    Horizon { alt_deg: f64, az_deg: f64 },
    Dawn { sun_deg: f64 },
    Low { alt_deg: f64 },
    Time,
}

/// The night's own limits against the sky as the status says it. A reading that is missing never ends a plan (the start refuses a plan whose limits
/// cannot be read; a mount that stops answering for a moment must not end a night). The clock is always read.
pub fn must_end(req: &PlanRequest, sun_alt: Option<f64>, target_alt: Option<f64>, now_unix: f64) -> Option<EndWhy> {
    if req.end_at_unix.is_some_and(|t| now_unix >= t) { return Some(EndWhy::Time); }
    if let (Some(limit), Some(sun)) = (req.end_when_sun_above_deg, sun_alt) {
        if sun > limit { return Some(EndWhy::Dawn { sun_deg: sun }); }
    }
    if let (Some(limit), Some(alt)) = (req.end_when_below_deg, target_alt) {
        if alt < limit { return Some(EndWhy::Low { alt_deg: alt }); }
    }
    None
}

/// The meridian flip is due: it is armed and the mount is past the flip point (minutes to its meridian, negative past it).
pub fn flip_due(armed: bool, flip_after_min: Option<f64>, minutes_to_meridian: Option<f64>) -> bool {
    armed && matches!((flip_after_min, minutes_to_meridian), (Some(f), Some(m)) if m <= -f)
}

/// How long past its meridian (minutes) the runner waits for a mount that reports its pose to be able to turn over, before it tries the flip anyway (the flip then stops
/// the run as a mount fault if the mount did not turn over, gap 1 of the audit). A Sky-Watcher keeps its counterweight side up to about 5 degrees (20 minutes) past the
/// meridian; a mount that still would not turn at 45 minutes is not going to, and the person should look. The mount's own limits (an allowed hour angle, the Sun
/// guard) are those of the Go to: a Go to that would be refused ends the wait at once.
pub const FLIP_WAIT_MAX_MIN: f64 = 45.0;

/// How often the geometry is asked while the flip is due by the clock.
const FLIP_GEOMETRY_EVERY: Duration = Duration::from_secs(2);

/// Owner's decision of 2027-01-01 (4): on a mount that reports its pose (`Mount::pier_pose`: Sky-Watcher, the simulator), the flip waits until the mount's geometry says a Go to
/// to the target would turn it over (`recentre::would_turn_over`, the driver's own `goto_preview`), instead of trying at `flip_after_min` and stopping the run when the
/// Go to keeps the side. While it waits the frames go on. A mount with no pose, or a driver that cannot preview, flips at `flip_after_min` as it always did. The flag
/// starts set (the flip waits) and this task clears it; it is cleared for good when the task ends.
async fn flip_geometry_watch(engine: Handle, night: Arc<Night>, req: PlanRequest, st: AppState) {
    let Some(aim) = req.aim() else { night.flip_wait.store(false, Ordering::Relaxed); return };
    let cap = night.flip_wait_cap_min.lock().unwrap_or_else(|e| e.into_inner()).unwrap_or(FLIP_WAIT_MAX_MIN);
    let mut said = false;
    loop {
        let s = engine.status_now();
        let due = flip_due(true, req.flip_after_min, minutes_to_meridian(&s));
        if due {
            let past = minutes_to_meridian(&s).map_or(0.0, |m| -m);
            if s.mount.as_ref().and_then(|m| m.pier_pose).is_none() {
                break;
            }
            if past >= cap {
                crate::nightrun::note(&night, "flip_wait_over", json!({"minutes_past": past}));
                break;
            }
            match crate::recentre::would_turn_over(&st, &aim, req.allow_unsynced_clock).await {
                crate::recentre::TurnCheck::Stays => {
                    if !said {
                        said = true;
                        crate::nightrun::note(&night, "flip_waiting_for_turn", json!({"minutes_past": past}));
                        night.set(|p| { let (m, k, par) = say("night.flip_waiting_for_turn", &[("minutes", format!("{past:.0}"))]); (p.message, p.message_key, p.message_params) = (m, k, par); });
                    }
                }
                _ => break,
            }
        }
        tokio::time::sleep(FLIP_GEOMETRY_EVERY).await;
    }
    if said { crate::nightrun::note(&night, "flip_geometry_ready", json!({})); }
    night.flip_wait.store(false, Ordering::Relaxed);
}

/// Ends the geometry watch with the run.
struct FlipWatch(Option<tokio::task::AbortHandle>, Arc<Night>);
impl Drop for FlipWatch {
    fn drop(&mut self) {
        if let Some(h) = self.0.take() { h.abort(); }
        self.1.flip_wait.store(false, Ordering::Relaxed);
    }
}

/// The walk of the dither: a seeded stream of places inside a disc around where the plan started. A move is the step from the place the mount is at
/// to the next one, so the mount never wanders off (the same seed gives the same places).
#[derive(Debug)]
pub struct Dither {
    rng: u64,
    radius: f64,
    at: (f64, f64),
}

impl Dither {
    pub fn new(seed: u64, radius_arcsec: f64) -> Dither { Dither { rng: seed ^ 0x9E37_79B9_7F4A_7C15, radius: radius_arcsec, at: (0.0, 0.0) } }
    fn next_u64(&mut self) -> u64 {
        // splitmix64
        self.rng = self.rng.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.rng;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn unit(&mut self) -> f64 { (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64 }
    /// The move (right ascension, declination, arcseconds of sky) to the next place: inside the disc and at least a quarter of its radius from here.
    pub fn next_move(&mut self) -> (f64, f64) {
        for _ in 0..50 {
            let (x, y) = (self.unit() * 2.0 - 1.0, self.unit() * 2.0 - 1.0);
            if x * x + y * y > 1.0 { continue; }
            let to = (x * self.radius, y * self.radius);
            let d = (to.0 - self.at.0, to.1 - self.at.1);
            if d.0.hypot(d.1) >= self.radius * 0.25 { return d; }
        }
        (-self.at.0, -self.at.1)
    }
    /// What the mount really moved (a nudge is rounded to what the pad can do): the place it is at now.
    pub fn moved(&mut self, d: (f64, f64)) { self.at = (self.at.0 + d.0, self.at.1 + d.1); }
    /// The mount was sent somewhere (a flip's Go to): this is the new start.
    pub fn reset(&mut self) { self.at = (0.0, 0.0); }
    pub fn at(&self) -> (f64, f64) { self.at }
}

/// Arcseconds of sky a sidereal rate covers in a second.
const SIDEREAL_ARCSEC_S: f64 = 15.041;
/// The shortest pad move that is worth sending (the lease's own minimum is 0.2 s).
const NUDGE_MIN_S: f64 = 0.25;

/// The pad speed for a nudge: the smallest the mount offers at 2 times sidereal or more (a slower one would be lost in the tracking), else its slowest.
pub fn nudge_speed(speeds: &[f64]) -> f64 {
    let ok: Vec<f64> = speeds.iter().copied().filter(|s| s.is_finite() && *s > 0.0).collect();
    let min = |v: &mut dyn Iterator<Item = f64>| v.fold(f64::INFINITY, f64::min);
    let fast = min(&mut ok.iter().copied().filter(|s| *s >= 2.0));
    if fast.is_finite() { fast } else if ok.is_empty() { 2.0 } else { min(&mut ok.iter().copied()) }
}

pub(crate) fn sky_now(st: &crate::status::Status) -> (Option<f64>, Option<f64>) {
    (st.sky_sun.as_ref().map(|s| s.altitude_deg), st.mount.as_ref().and_then(|m| m.pointing.as_ref()).and_then(|p| p.altitude_deg))
}

/// What is done when a plan ends by itself: the cooler off when asked, then the mount where `then` says. (Powering the Pi off stays the engine's own rule
/// for a recording that finishes: it is armed in More > Power and acts when the last recording ends by itself; a plan that ends early at dawn, low or
/// by the clock does not trigger it, so the hardware checklist says to use the cooler and Home here and the power-off switch for the last frames.)
/// `then` left out (or `tracking_off`) switches tracking off and moves nothing (decided 2026-12-21, question 5); `none` leaves the mount as it is.
pub(crate) async fn after(engine: &Handle, night: &Night, req: &PlanRequest) {
    // a target of a plan run (`planrun.rs`): the run's own End area runs once, when the whole run is over, never at the end of each target
    if night.hold.load(Ordering::Relaxed) {
        return;
    }
    end_area(engine, night, req, End::Normal).await
}

/// Why the End area runs. After an error the End area runs too (question 7), except that after a mount fault the mount gets only stops.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum End {
    /// The run ended by itself (done, dawn, its end time).
    Normal,
    /// An error ended the night (a camera, a drive, a plan that cannot go on).
    Failed,
    /// The mount did not do what it was told: no park, no home, no second move; tracking off is a stop and is still sent.
    MountFault(&'static str),
}

/// A mount fault was seen: the End area will send only stops. The first reason is kept; the line is journalled.
pub(crate) fn raise_mount_fault(night: &Night, why: &'static str) {
    let mut g = night.mount_fault.lock().unwrap_or_else(|e| e.into_inner());
    if g.is_none() {
        *g = Some(why);
        drop(g);
        crate::nightrun::note(night, "mount_fault", serde_json::json!({"why": why}));
    }
}

pub(crate) fn take_mount_fault(night: &Night) -> Option<&'static str> {
    night.mount_fault.lock().unwrap_or_else(|e| e.into_inner()).take()
}

pub(crate) async fn end_area(engine: &Handle, night: &Night, req: &PlanRequest, why: End) {
    end_area_mount(engine, night, req, why).await;
    // the warm-up comes last, after the mount is parked or home (ADR 0099, ADR 0074): the box stays up until it is over, so a power-off after it is safe
    if let Some(m) = req.warm_min { warm_at_end(engine, night, m).await }
}

/// Start the ramp and wait for it to end (it ends by itself: power, time cap, or a person's Cancel). A camera that is gone or a cooler that is off says so in the journal.
async fn warm_at_end(engine: &Handle, night: &Night, minutes: u32) {
    let on = engine.status_now().camera.as_ref().is_some_and(|c| c.cooler.available && c.cooler.on);
    if !on {
        crate::nightrun::note(night, "warm_camera", serde_json::json!({"ok": false, "why": "cooler_not_on"}));
        return;
    }
    let r = engine.call(Command::WarmUp { minutes: Some(minutes), then: crate::engine::WarmThen::Stay, by: "plan" }).await;
    crate::nightrun::note(night, "warm_camera", serde_json::json!({"ok": r.is_ok(), "minutes": minutes}));
    if r.is_err() { return; }
    // the ramp is at most twice its length (the engine's own cap); wait a little longer than that, then leave it to the engine
    let t0 = std::time::Instant::now();
    let cap = std::time::Duration::from_secs(u64::from(minutes) * 120 + 120);
    while t0.elapsed() < cap {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        if engine.status_now().camera.as_ref().is_none_or(|c| c.cooler.warmup.is_none()) { break; }
    }
}

async fn end_area_mount(engine: &Handle, night: &Night, req: &PlanRequest, why: End) {
    let then = req.then.as_deref().unwrap_or("tracking_off");
    let fault = matches!(why, End::MountFault(_));
    // the decision first, on the disk: what this End will do and what it will not, and why
    let skipped: Vec<&str> = if fault && matches!(then, "home" | "park") { vec![then] } else { vec![] };
    crate::nightrun::note(night, "end_decision", serde_json::json!({
        "ending": match why { End::Normal => "normal", End::Failed => "failed", End::MountFault(_) => "mount_fault" },
        "then": then, "cooler_off": req.cooler_off, "skipped": skipped,
        "why": match why { End::MountFault(w) => Some(w), _ => None },
    }));
    // the end nodes first (a cover that closes), then the mount; one that fails is said and the rest still run
    if let Err(m) = crate::nightnodes::run_nodes(engine, night, &req.end_nodes, "end").await { let _ = m; }
    if req.cooler_off && engine.status_now().camera.as_ref().is_some_and(|c| c.cooler.available && c.cooler.on) {
        let r = engine.call(Command::SetCooler { req: skyctl_core::CoolerRequest { on: Some(false), target_c: None, fan: None, heater: None } }).await;
        crate::nightrun::note(night, "cooler_off", serde_json::json!({"ok": r.is_ok()}));
    }
    // after a mount fault the mount is not moved, whatever the plan says: tracking off is the one thing sent, and a person looks
    let kind = match then {
        "home" | "park" if fault => {
            crate::nightrun::note(night, "end_skipped", serde_json::json!({"step": then, "why": "mount_fault"}));
            "tracking_off"
        }
        "home" => "home",
        "park" => "park",
        "tracking_off" => "tracking_off",
        _ => return,
    };
    if kind == "tracking_off" {
        // a stop, never a move; a mount that is not there, or does not track, gets nothing
        if engine.status_now().mount.as_ref().is_some_and(|m| m.tracking && m.park != Some(skyctl_core::ParkState::Parked)) {
            let r = engine.call(Command::MountTracking { enabled: Some(false), rate: None }).await;
            crate::nightrun::note(night, "tracking_off", serde_json::json!({"ok": r.is_ok(), "why": "end"}));
        } else {
            crate::nightrun::note(night, "end_skipped", serde_json::json!({"step": "tracking_off", "why": "not_tracking"}));
        }
        return;
    }
    // the intent first: a cut in the middle of the park is found by the prologue (it leaves a park to finish and never stops or repeats it)
    let id = crate::nightrun::motion_intent(night, kind);
    let r = if kind == "home" { engine.call(Command::MountHome { switched_on_at_home: false }).await } else { engine.call(Command::MountPark).await };
    crate::nightrun::motion_done(night, id, kind, if r.is_ok() { "done" } else { "failed" });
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
        if s.offset.is_some_and(|g| !g.is_finite() || g < 0.0) || s.bin.is_some_and(|b| !(1..=8).contains(&b)) {
            return Err(crate::msg::keyed("error.night.plan_exposure", &[("max", MAX_EXPOSURE_S.to_string())]));
        }
        let filter = s.filter.as_deref().map(|f| clean_text(f, TextLimit::NAME)).filter(|f| !f.is_empty());
        steps.push(PlanStep { filter, frames: s.frames, exposure_s: s.exposure_s, gain: s.gain, offset: s.offset, bin: s.bin, disabled: s.disabled });
    }
    if !matches!(req.format.as_deref(), None | Some("fits") | Some("ser") | Some("png")) {
        return Err(crate::msg::keyed("error.night.plan_format", &[]));
    }
    if req.end_when_sun_above_deg.is_some_and(|d| !(-30.0..=0.0).contains(&d)) || req.end_when_below_deg.is_some_and(|d| !(0.0..=80.0).contains(&d)) {
        return Err(crate::msg::keyed("error.night.plan_limits", &[]));
    }
    if req.warm_min.is_some_and(|m| !(5..=30).contains(&m)) {
        return Err(crate::msg::keyed("error.night.plan_warm_min", &[]));
    }
    if !matches!(req.then.as_deref(), None | Some("none") | Some("tracking_off") | Some("home") | Some("park")) {
        return Err(crate::msg::keyed("error.night.plan_then", &[]));
    }
    let now = unix_now();
    if req.end_at_unix.is_some_and(|t| !t.is_finite() || t > now + 48.0 * 3600.0) {
        return Err(crate::msg::keyed("error.night.plan_end_time", &[]));
    }
    if let Some(f) = req.flip_after_min {
        if !f.is_finite() || !(0.0..=15.0).contains(&f) || req.flip_settle_s.is_some_and(|x| !x.is_finite() || !(0.0..=120.0).contains(&x)) {
            return Err(crate::msg::keyed("error.night.plan_flip_numbers", &[]));
        }
        if !req.object_id.as_deref().is_some_and(|id| ["dso:", "star:", "user:"].iter().any(|p| id.starts_with(p))) {
            return Err(crate::msg::keyed("error.night.plan_flip_object", &[]));
        }
    }
    if let Some(d) = &req.dither {
        if d.every_frames.is_some_and(|n| !(1..=100).contains(&n)) || d.arcsec.is_some_and(|a| !a.is_finite() || !(1.0..=60.0).contains(&a)) || d.settle_s.is_some_and(|x| !x.is_finite() || !(0.0..=120.0).contains(&x)) {
            return Err(crate::msg::keyed("error.night.plan_dither_numbers", &[]));
        }
        if d.mode.as_deref().is_some_and(|m| skyctl_tracking::stardither::DitherPattern::from_word(m).is_none()) {
            return Err(crate::msg::keyed("error.night.plan_dither_mode", &[]));
        }
    }
    crate::nightnodes::check(req)?;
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

pub(crate) type Say = (String, Option<String>, Option<serde_json::Map<String, serde_json::Value>>);

pub(crate) fn plain(e: String) -> Say {
    let key = crate::msg::lookup(&e);
    (e, key.as_ref().map(|k| k.0.clone()), key.map(|k| k.1))
}

pub(crate) async fn wait_idle(engine: &Handle) {
    let t = Instant::now();
    while engine.status_now().capture.state != "idle" && t.elapsed() < Duration::from_secs(60) { tokio::time::sleep(POLL).await; }
}

/// How one stretch of frames ended.
enum Took {
    /// All of them were taken.
    Done(u32),
    /// The meridian flip came due: the recording was stopped after this many frames.
    Flip(u32),
    /// The mount stopped tracking during the step (F14): the recording was stopped after this many frames, and the run waits for a person.
    TrackingLost(u32),
    Ended(EndWhy, u32),
    Stopped(u32),
    /// A person asked for a skip, an end or a pause: the frame in progress was finished and the recording stopped.
    Cut(u32),
    /// The run was unguided for longer than the plan accepts.
    Unguided(u32),
    /// The frames show no stars: the recording stopped to hold (the yardstick of stars with it).
    Cloud(u32, u32),
    Failed(u32, Say),
}

/// The star guider's rolling RMS in arcseconds, only while it is guiding (not calibrating, not lost): what a frame is stamped with.
pub fn guide_rms_now(s: &crate::status::Status) -> Option<f64> {
    s.guide.as_ref().filter(|g| g.state == "guiding").and_then(|g| g.rms_arcsec)
}

/// One recording of `frames` frames of a step, followed to its end. Looks at the stop, the limits and the meridian every quarter of a second.
#[allow(clippy::too_many_arguments)]
async fn take(engine: &Handle, night: &Night, req: &PlanRequest, flat: &Flat, step: &PlanStep, frames: u32, home_when_done: bool, flip_armed: bool) -> Took {
    // the run journal: the step begins; its frames are written as lines after they are whole on the drive (`runrec.rs`)
    let node = crate::nightrun::node_started(night, step.filter.as_deref());
    let before = engine.status_now().capture.last_file;
    let took = take_inner(engine, night, req, flat, step, frames, home_when_done, flip_armed, &node).await;
    let last = engine.status_now().capture.last_file;
    if last != before { crate::nightrun::seen(night, &node, &last); }
    let result = match &took { Took::Failed(..) | Took::TrackingLost(_) => "failed", Took::Stopped(_) => "stopped", _ => "done" };
    crate::nightrun::guide_rms(night, guide_rms_now(&engine.status_now()));
    crate::nightrun::node_ended(night, &node, step.filter.as_deref(), result);
    took
}

#[allow(clippy::too_many_arguments)]
async fn take_inner(engine: &Handle, night: &Night, req: &PlanRequest, flat: &Flat, step: &PlanStep, frames: u32, home_when_done: bool, flip_armed: bool, node: &str) -> Took {
    let last_file = engine.status_now().capture.last_file;
    // a mount that tracks when the step begins and is seen not tracking for `TRACKING_LOST_S` with no move of its own is a mount that stopped (F14)
    let tracked_at_start = engine.status_now().mount.as_ref().is_some_and(|m| m.tracking);
    let mut tracking_off_since: Option<Instant> = None;
    let start = Command::CaptureBursts {
        name: step_name(&flat.name, step.filter.as_deref()),
        frames: Some(frames),
        seconds: None,
        interval_s: None,
        bursts: None,
        format: Some(req.format.clone().unwrap_or_else(|| "fits".into())),
        on_full: req.on_full.clone(),
        home_when_done,
        until_stopped: false,
        filter: step.filter.clone(),
    };
    if let Err(e) = engine.call(start).await { return Took::Failed(0, plain(e)); }
    // the recording runs until the engine's capture is idle again
    let began = Instant::now();
    let mut saw_active = false;
    let mut done_here = 0u32;
    // the counts move with every saved frame, not only when the step ends
    let before = night.plan_status().map_or(0, |p| p.frames_done);
    let mut counted = Instant::now();
    // set when a skip, an end or a pause is asked: the frames done then, and until when the one in progress is waited for
    let mut cutting: Option<(u32, Instant)> = None;
    // the frames done when a sweep was asked for
    let mut asked_at: Option<u32> = None;
    // set when the run has been unguided too long: the frame in progress is finished, then it stops
    let mut adrift: Option<(u32, Instant)> = None;
    loop {
        if wait(&night.stop, POLL).await {
            let _ = engine.call(Command::CaptureStop).await;
            // the stop takes a moment (the buffer is written out): wait for the engine to be idle before saying so
            wait_idle(engine).await;
            return Took::Stopped(done_here);
        }
        let st = engine.status_now();
        let (sun, alt) = sky_now(&st);
        if let Some(why) = must_end(req, sun, alt, unix_now()).or_else(|| crate::runtriggers::limits_end(night, req, &st)) {
            let _ = engine.call(Command::CaptureStop).await;
            wait_idle(engine).await;
            return Took::Ended(why, done_here);
        }
        if crate::runtriggers::unguided_too_long(night, &req.run, &st) {
            let (from, until) = *adrift.get_or_insert_with(|| (done_here, Instant::now() + crate::runcontrol::frame_wait(step.exposure_s)));
            if saw_active && (done_here > from || Instant::now() > until) {
                let _ = engine.call(Command::CaptureStop).await;
                wait_idle(engine).await;
                return Took::Unguided(done_here.max(engine.status_now().capture.done).min(frames));
            }
        } else {
            adrift = None;
        }
        if req.run.cloud_hold && st.camera.as_ref().is_some_and(|c| c.manual_exposure) {
            if let Some(earlier) = stars_lost(night, node) {
                let _ = engine.call(Command::CaptureStop).await;
                wait_idle(engine).await;
                return Took::Cloud(engine.status_now().capture.done.max(done_here).min(frames), earlier);
            }
        }
        if crate::runcontrol::cut(night).is_none() {
            cutting = None;
        } else {
            let (from, until) = *cutting.get_or_insert_with(|| (done_here, Instant::now() + crate::runcontrol::frame_wait(step.exposure_s)));
            // the frame in progress is kept: stop once it is counted (or the camera does not answer any more)
            if saw_active && (done_here > from || Instant::now() > until) {
                let _ = engine.call(Command::CaptureStop).await;
                wait_idle(engine).await;
                return Took::Cut(done_here.max(engine.status_now().capture.done).min(frames));
            }
        }
        // *Autofocus after this frame*: the recording stops once the frame in progress is counted; the loop's top runs the sweep and goes on
        if !crate::runcontrol::autofocus_asked(night) {
            asked_at = None;
        } else {
            let from = *asked_at.get_or_insert(done_here);
            if saw_active && done_here > from && done_here < frames {
                let _ = engine.call(Command::CaptureStop).await;
                wait_idle(engine).await;
                return Took::Done(done_here.max(engine.status_now().capture.done).min(frames));
            }
        }
        if flip_due(flip_armed, req.flip_after_min, minutes_to_meridian(&st)) && !night.flip_wait.load(Ordering::Relaxed) {
            let _ = engine.call(Command::CaptureStop).await;
            wait_idle(engine).await;
            return Took::Flip(done_here);
        }
        let c = &st.capture;
        // a camera that went away (the engine closed it and aborted the recording): said to the plan, which brings it back when it was asked to
        if req.reconnect_camera.is_some() && crate::nightnodes::camera_gone(&st) {
            return Took::Failed(done_here, say("night.reconnect_camera_gone", &[]));
        }
        if c.state != "idle" {
            if tracked_at_start {
                let off = st.mount.as_ref().is_some_and(|m| !m.tracking && m.slewing != Some(true));
                if !off { tracking_off_since = None; }
                else if tracking_off_since.get_or_insert_with(Instant::now).elapsed() >= TRACKING_LOST_S {
                    let _ = engine.call(Command::CaptureStop).await;
                    wait_idle(engine).await;
                    return Took::TrackingLost(done_here.max(engine.status_now().capture.done).min(frames));
                } else if tracking_off_since.is_some_and(|t| t.elapsed() >= TRACKING_GAP_S) {
                    // off for longer than a guide pulse makes it read: the frame in progress is trailed even if tracking comes back (frame tags)
                    engine.frame_tags.raise_once(crate::frametags::TRACKING_GAP);
                }
            }
            crate::frametags::watch(engine, &st, req.run.guide);
            crate::nightrun::seen(night, node, &c.file);
            saw_active = true;
            done_here = c.done.min(frames);
            night.set(|p| p.frames_done = before + done_here);
            if counted.elapsed() >= Duration::from_secs(1) {
                counted = Instant::now();
                crate::nightrun::guide_rms(night, guide_rms_now(&st));
                crate::nightrun::frames_arrived(night, node, step.filter.as_deref());
            }
            // a guider that gave up in the middle of a step is said (the run goes on)
            if req.run.guide && night.guided_by_run.load(Ordering::Relaxed) && st.guide.as_ref().is_some_and(|g| g.state == "idle") {
                night.guide_down.store(true, Ordering::Relaxed);
            }
            continue;
        }
        // idle: it ended, or it has not started yet (a one-frame step can end between two looks)
        let finished_a_file = c.last_file != last_file;
        if saw_active || finished_a_file || began.elapsed() > Duration::from_secs(10) {
            if let Some(why) = c.stopped_early.clone() { return Took::Failed(done_here, (why, None, None)); }
            if !saw_active && !finished_a_file { return Took::Failed(done_here, say("night.plan_did_not_start", &[])); }
            // somebody pressed Stop on the recording itself: the plan does not carry on without them
            if saw_active && done_here < frames && c.last_file == last_file { return Took::Stopped(done_here); }
            return Took::Done(frames);
        }
    }
}

/// How long the mount is seen not tracking, with no move of its own, before a frame is given up (the AM3's guide pulses and the engine's own window make
/// `tracking` read false for a moment; the engine itself waits 6 s before it says the mount stopped).
const TRACKING_LOST_S: Duration = Duration::from_secs(8);
/// How long the mount is seen not tracking before the frame being taken is tagged `tracking_gap` (the tag is for a loss that recovers; a loss that does not ends the run at `TRACKING_LOST_S`).
const TRACKING_GAP_S: Duration = Duration::from_secs(2);

pub(crate) fn minutes_to_meridian(st: &crate::status::Status) -> Option<f64> {
    st.mount.as_ref().and_then(|m| m.pointing.as_ref()).and_then(|p| p.minutes_to_meridian)
}

/// The mount's own pad speeds, for the dither's nudge.
fn pad_speeds(st: &crate::status::Status) -> Vec<f64> {
    st.mount.as_ref().map(|m| m.slew_speeds.clone()).unwrap_or_default()
}

/// A nudge of the mount by `want` (right ascension, declination), arcseconds of sky, with the pad's move and its lease: the move is held for the time
/// the speed needs and released, each axis in turn, never during a recording (the runner calls this between frames only). Returns what was commanded.
async fn nudge(engine: &Handle, speed: f64, want: (f64, f64)) -> Result<(f64, f64), String> {
    let mut did = (0.0, 0.0);
    for (i, (axis, a)) in [(Axis::Primary, want.0), (Axis::Secondary, want.1)].into_iter().enumerate() {
        if a.abs() < 1.0 { continue; }
        let secs = (a.abs() / (speed * SIDEREAL_ARCSEC_S)).max(NUDGE_MIN_S);
        let lease = ((secs * 1000.0) as u64 + 800).clamp(200, 5000);
        let sign = a.signum();
        if let Err(e) = engine.call(Command::MountSlew { axis, speed: sign * speed, lease_ms: Some(lease), renew: false }).await {
            let _ = engine.call(Command::MountSlew { axis, speed: 0.0, lease_ms: None, renew: false }).await;
            return Err(e);
        }
        tokio::time::sleep(Duration::from_secs_f64(secs)).await;
        let released = engine.call(Command::MountSlew { axis, speed: 0.0, lease_ms: None, renew: false }).await;
        let moved = sign * secs * speed * SIDEREAL_ARCSEC_S;
        if i == 0 { did.0 = moved } else { did.1 = moved }
        released?;
    }
    Ok(did)
}

/// The profiles whose pictures the tracker holds on the Sun, the Moon or a planet: nothing may nudge the mount between their frames.
fn profile_forbids_dither(profile: &str) -> bool {
    matches!(profile, "sun_white" | "sun_ha" | "moon" | "planet")
}

/// What the runner needs of the box beyond the engine: the server's Go to and the re-centre loop (a plan started by a test may have none).
pub struct Reach {
    pub st: AppState,
}

struct Ctx<'a> {
    engine: &'a Handle,
    night: &'a Night,
    req: &'a PlanRequest,
    reach: Option<&'a Reach>,
}

fn flip_stage(night: &Night, stage: &'static str, m: Say) {
    crate::nightrun::note(night, "flip_stage", serde_json::json!({"stage": stage}));
    night.set(|p| {
        let (message, key, params) = m.clone();
        p.message = message.clone();
        p.message_key = key.clone();
        p.message_params = params.clone();
        if let Some(f) = p.flip.as_mut() {
            f.stages.push(FlipStage { at_unix: unix_now(), stage, message, message_key: key, message_params: params });
        }
    });
}

fn flip_phase(night: &Night, phase: &'static str) {
    night.set(|p| if let Some(f) = p.flip.as_mut() { f.phase = phase });
}

/// The meridian flip of a night target: the recording is already stopped (between frames, or the frame in progress was given up). Go to the same
/// target again (the mount turns over: the engine's Go to applies the pointing offset of the side it ends on), settle, re-centre by a solve, and
/// the caller carries on. The mount must have turned over: where its driver reports the pose of the telescope (`Mount::pier_pose`) it is compared before and after, and a
/// flip that left it as it was (a Sky-Watcher a few minutes past its meridian) fails with no second try (error-handling.md, question 3). The answer is whether the turn-over was
/// seen (`false`: the driver cannot tell). Nothing here sends a move except the server's own Go to (the Sun guard and the limits hold) and the solve's sync.
async fn night_flip(cx: &Ctx<'_>) -> Result<bool, Say> {
    let (Some(reach), Some(aim)) = (cx.reach, cx.req.aim()) else { return Err(say("night.flip_unavailable", &[])) };
    let stopped = || cx.night.stop.load(Ordering::Relaxed);
    flip_phase(cx.night, "running");
    flip_stage(cx.night, "pausing", say("night.flip_pausing", &[]));
    // a mount that is moving on its own (a hand controller, ASIAIR) is never interfered with (ADR 0030): wait for it to be still
    let t0 = Instant::now();
    while cx.engine.status_now().mount.as_ref().is_some_and(|m| m.slewing == Some(true)) {
        if stopped() { return Err(say("night.plan_stopped", &[])); }
        if t0.elapsed() > Duration::from_secs(60) { return Err(say("night.flip_mount_busy", &[])); }
        tokio::time::sleep(POLL).await;
    }
    let pose_before = cx.engine.status_now().mount.and_then(|m| m.pier_pose);
    flip_stage(cx.night, "going", say("night.flip_going", &[]));
    if let Err(e) = crate::recentre::goto_and_wait(&reach.st, &aim, cx.req.allow_unsynced_clock, &stopped).await {
        if stopped() { let _ = cx.engine.call(Command::MountStop).await; return Err(say("night.plan_stopped", &[])); }
        return Err(plain(e));
    }
    let settle = cx.req.flip_settle_s.unwrap_or(10.0);
    flip_stage(cx.night, "settling", say("night.flip_settling", &[("seconds", format!("{settle:.0}"))]));
    let t1 = Instant::now();
    while t1.elapsed().as_secs_f64() < settle {
        if stopped() { return Err(say("night.plan_stopped", &[])); }
        tokio::time::sleep(POLL).await;
    }
    let pose_after = cx.engine.status_now().mount.and_then(|m| m.pier_pose);
    let turned = match (pose_before, pose_after) {
        (Some(a), Some(b)) if a == b => {
            // the mount did not do what it was told: only stops from here (mount-fault rule), no second flip; the run waits for a person (ADR 0079's answers)
            crate::nightrun::note(cx.night, "flip_not_turned_over", json!({"pose": a}));
            flip_stage(cx.night, "not_turned_over", say("night.flip_not_turned_over", &[]));
            return Err(say("night.flip_not_turned_over", &[]));
        }
        (Some(_), Some(_)) => true,
        _ => {
            crate::nightrun::note(cx.night, "flip_turn_unverified", json!({"before": pose_before, "after": pose_after}));
            false
        }
    };
    // the Go to turns sidereal tracking on at the end of its slew; a mount that does not track would trail every frame that follows
    let st = cx.engine.status_now();
    if st.mount.as_ref().is_some_and(|m| !m.tracking) {
        return Err(say("night.flip_not_tracking", &[]));
    }
    if cx.req.flip_recentre.unwrap_or(true) {
        flip_stage(cx.night, "centring", say("night.flip_centring", &[]));
        let exposure = cx.req.steps.first().and_then(|s| s.exposure_s).unwrap_or(5.0).min(30.0);
        if let Err(e) = crate::recentre::run_for(&reach.st, &aim, cx.req.allow_unsynced_clock, exposure).await {
            if stopped() { return Err(say("night.plan_stopped", &[])); }
            // the night goes on at the Go to's aim: a solve that failed (no stars, no index) must not cost the rest of it
            flip_stage(cx.night, "not_centred", say("night.flip_not_centred", &[("why", e)]));
            crate::frametags::set_level(cx.engine, cx.night, crate::frametags::POINTING_UNVERIFIED, true);
        } else {
            crate::frametags::set_level(cx.engine, cx.night, crate::frametags::POINTING_UNVERIFIED, false);
        }
    }
    flip_phase(cx.night, "done");
    flip_stage(cx.night, "resuming", say("night.flip_resuming", &[]));
    Ok(turned)
}

/// One dither through the star guider, then the wait for it to settle (by measurement: the engine judges it on the guide frames, this only watches the status).
/// Skips, with the reason, when the guider refuses (the stars are lost, the last dither still settles); never fails the plan.
async fn dither_through_guider(cx: &Ctx<'_>, skipped_total: &mut u32, count: &mut u32) {
    let req = cx.req.dither.as_ref();
    let (arcsec, seed, settle_s) = (req.and_then(|r| r.arcsec).unwrap_or(10.0), req.and_then(|r| r.seed).unwrap_or(1), req.and_then(|r| r.settle_s));
    let r = cx.engine.call(Command::StarGuideDither { arcsec, seed, tolerance_px: None, settle_s, timeout_s: None, restart_walk: false, pattern: req.and_then(|r| r.mode.as_deref()).and_then(skyctl_tracking::stardither::DitherPattern::from_word), ra_only: req.and_then(|r| r.ra_only).unwrap_or(false) }).await;
    let log = |count: u32, skipped: u32, at: (f64, f64), m: (String, Option<String>, Option<serde_json::Map<String, serde_json::Value>>)| {
        cx.night.set(|p| p.dither = Some(DitherLog { count, skipped, offset_ra_arcsec: at.0, offset_dec_arcsec: at.1, message: m.0.clone(), message_key: m.1.clone(), message_params: m.2.clone() }));
    };
    match r {
        Ok(_) => {
            *count += 1;
            // the settle: judged by the guider on its frames; a time-out never stops the run
            let limit = Instant::now() + Duration::from_secs_f64(settle_s.unwrap_or(10.0) + 75.0);
            let settling = |e: &Handle| e.status_now().guide.and_then(|g| g.dither).is_some_and(|d| d.settling);
            while settling(cx.engine) && Instant::now() < limit && !cx.night.stop.load(Ordering::Relaxed) { tokio::time::sleep(POLL).await; }
            let at = cx.engine.status_now().guide.and_then(|g| g.dither).map(|d| (d.at_ra_arcsec.unwrap_or(0.0), d.at_dec_arcsec.unwrap_or(0.0))).unwrap_or((0.0, 0.0));
            let m = say("night.dither_done", &[("n", count.to_string()), ("ra", format!("{:.1}", at.0)), ("dec", format!("{:.1}", at.1))]);
            log(*count, *skipped_total, at, m);
        }
        Err(w) => {
            *skipped_total += 1;
            let m = say("night.dither_skipped", &[("why", w)]);
            log(*count, *skipped_total, (0.0, 0.0), m);
        }
    }
}

/// One nudge between frames, with its settle time. Skips (and says why) when the mount is not free or the profile forbids it; never fails the plan.
async fn dither_once(cx: &Ctx<'_>, d: &mut Dither, skipped_total: &mut u32, count: &mut u32) {
    let st = cx.engine.status_now();
    let req = cx.req.dither.as_ref();
    let settle = req.and_then(|r| r.settle_s).unwrap_or(5.0);
    // with the star guider running the dither goes through it (ADR 0083, G7; ADR 0077 item 5 as amended): no pad move, the guider moves its lock
    // position and the settle is by measurement
    if st.guide.as_ref().is_some_and(|g| g.state == "guiding" || g.state == "lost") {
        return dither_through_guider(cx, skipped_total, count).await;
    }
    let why: Option<String> = if profile_forbids_dither(st.profile) { Some(crate::msg::keyed("night.dither_why_profile", &[])) }
        else if st.mount.is_none() { Some(crate::msg::keyed("night.dither_why_no_mount", &[])) }
        else if st.mount.as_ref().is_some_and(|m| m.slewing == Some(true) || st.goto.is_some()) { Some(crate::msg::keyed("night.dither_why_moving", &[])) }
        else if st.mount.as_ref().is_some_and(|m| !m.tracking) { Some(crate::msg::keyed("night.dither_why_not_tracking", &[])) }
        else { None };
    let result = match why {
        Some(w) => Err(w),
        None => {
            let mid = crate::nightrun::motion_intent(cx.night, "pad");
            let r = nudge(cx.engine, nudge_speed(&pad_speeds(&st)), d.next_move()).await;
            crate::nightrun::motion_done(cx.night, mid, "pad", if r.is_ok() { "done" } else { "failed" });
            r
        }
    };
    match result {
        Ok(moved) => {
            d.moved(moved);
            *count += 1;
            let at = d.at();
            let m = say("night.dither_done", &[("n", count.to_string()), ("ra", format!("{:.1}", at.0)), ("dec", format!("{:.1}", at.1))]);
            let (ra, dec) = at;
            cx.night.set(|p| p.dither = Some(DitherLog { count: *count, skipped: *skipped_total, offset_ra_arcsec: ra, offset_dec_arcsec: dec, message: m.0.clone(), message_key: m.1.clone(), message_params: m.2.clone() }));
            // settle: the mount rings for a moment after a move, and a frame taken now would smear
            let t = Instant::now();
            while t.elapsed().as_secs_f64() < settle && !cx.night.stop.load(Ordering::Relaxed) { tokio::time::sleep(POLL).await; }
        }
        Err(w) => {
            *skipped_total += 1;
            let m = say("night.dither_skipped", &[("why", w)]);
            let (ra, dec) = d.at();
            let (c, sk) = (*count, *skipped_total);
            cx.night.set(|p| p.dither = Some(DitherLog { count: c, skipped: sk, offset_ra_arcsec: ra, offset_dec_arcsec: dec, message: m.0.clone(), message_key: m.1.clone(), message_params: m.2.clone() }));
        }
    }
}

/// Runs the plan to its end. Ends in `done`, `stopped`, `ended` or `failed`; never panics the server. `reach` is the box's Go to and re-centre (needed by the flip).
pub async fn run(engine: Handle, night: Arc<Night>, req: PlanRequest, flat: Flat, reach: Option<Reach>) {
    // the mark stays on disk if the app ends in the middle (no guard: a task cut off at shutdown must not remove it), so that the next start does
    // not take the step again from frame 1 with the old resume (ADR 0034, amendment)
    let mark = night.mark.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some(m) = &mark {
        let _ = skyctl_access::store::write_durable(m, &m.with_extension("run.tmp"), b"night\n");
    }
    crate::nightrun::begin(&night, &req, &flat, &engine.status_now());
    crate::frametags::clear(&engine);
    let _ = take_mount_fault(&night);
    *night.outcome.lock().unwrap_or_else(|e| e.into_inner()) = None;
    let watch = crate::mountwatch::spawn(engine.clone(), night.clone());
    run_plan(engine.clone(), night.clone(), req.clone(), flat, reach).await;
    watch.abort();
    finish_failed_night(&engine, &night, &req).await;
    crate::frametags::clear(&engine);
    crate::nightrun::finish(&night);
    if let Some(m) = &mark { let _ = std::fs::remove_file(m); }
}

pub(crate) async fn run_plan(engine: Handle, night: Arc<Night>, req: PlanRequest, flat: Flat, reach: Option<Reach>) {
    let total: u32 = flat.list.iter().filter(|s| !s.disabled).map(|s| s.frames).sum();
    let steps_total = flat.list.len() as u32;
    let mut before = 0u32;
    let cx = Ctx { engine: &engine, night: &night, req: &req, reach: reach.as_ref() };
    // the flip is armed only when the mount is before the flip point when the plan starts: past it, which side of the pier the mount is on cannot be told
    // (the same sky position reads the same either way, ADR 0037), and a flip now could turn a mount that is already turned back again
    let mut flip_armed = false;
    if let Some(f) = req.flip_after_min {
        flip_armed = minutes_to_meridian(&engine.status_now()).is_some_and(|m| m > -f);
        let phase = if flip_armed { "armed" } else { "not_armed" };
        night.set(|p| p.flip = Some(NightFlip { phase, stages: vec![] }));
        if !flip_armed { night.set(|p| { let (m, k, par) = say("night.flip_not_armed", &[]); (p.message, p.message_key, p.message_params) = (m, k, par); }); }
    }
    // the flip waits for the mount's own geometry where the mount reports its pose (decision 4 of 2027-01-01)
    night.flip_wait.store(false, Ordering::Relaxed);
    let _flip_watch = FlipWatch(
        match (&reach, flip_armed, engine.status_now().mount.as_ref().is_some_and(|m| m.pier_pose.is_some())) {
            (Some(r), true, true) if req.aim().is_some() => {
                night.flip_wait.store(true, Ordering::Relaxed);
                Some(tokio::spawn(flip_geometry_watch(engine.clone(), night.clone(), req.clone(), r.st.clone())).abort_handle())
            }
            _ => None,
        },
        night.clone(),
    );
    let mut dither = req.dither.as_ref().map(|d| Dither::new(d.seed.unwrap_or(1), d.arcsec.unwrap_or(10.0)));
    let every = req.dither.as_ref().and_then(|d| d.every_frames).unwrap_or(1);
    let (mut nudges, mut skipped) = (0u32, 0u32);
    let started = unix_now();
    let loop_end = req.loop_for_s.map(|s| started + s);
    let last_enabled = flat.list.iter().rposition(|s| !s.disabled).unwrap_or(0);
    let round_frames: u32 = flat.list.iter().filter(|s| !s.disabled).map(|s| s.frames).sum();
    night.set(|p| p.nodes.loop_ends_at_unix = loop_end);
    // the nodes before the first frame (cover open, panel light)
    if let Err(m) = crate::nightnodes::run_nodes(&engine, &night, &req.start_nodes, "start").await {
        let phase = if night.stop.load(Ordering::Relaxed) { "stopped" } else { "failed" };
        return end(&night, phase, 0, m);
    }
    let (mut since_focus, mut drops_in_a_row) = (0u32, 0u32);
    let mut pass = 0usize;
    loop {
    for (i0, step) in flat.list.iter().enumerate() {
        let i = pass * flat.list.len() + i0;
        if night.stop.load(Ordering::Relaxed) { return end(&night, "stopped", before, say("night.plan_stopped", &[])); }
        if step.disabled {
            night.set(|p| {
                if !p.nodes.skipped.contains(&(i as u32 + 1)) { p.nodes.skipped.push(i as u32 + 1); }
                let (m, k, par) = say("night.plan_step_skipped", &[("step", (i + 1).to_string()), ("steps", steps_total.to_string())]);
                (p.message, p.message_key, p.message_params) = (m, k, par);
            });
            continue;
        }
        let (sun, alt) = sky_now(&engine.status_now());
        if let Some(why) = must_end(&req, sun, alt, unix_now()).or_else(|| crate::runtriggers::limits_end(&night, &req, &engine.status_now())) { return early(&engine, &night, &req, before, why).await; }
        let round = (i / flat.per_round) as u32 + 1;
        night.set(|p| {
            p.step = i as u32 + 1;
            p.round = round;
            p.filter = step.filter.clone();
            let (m, k, par) = say("night.plan_step", &[("step", (i + 1).to_string()), ("steps", steps_total.to_string()), ("filter", step.filter.clone().unwrap_or_default()), ("frames", step.frames.to_string())]);
            (p.message, p.message_key, p.message_params) = (m, k, par);
        });
        let apply_controls = || async {
            if let Some(e) = step.exposure_s {
                engine.call(Command::SetControl { id: skyctl_core::camera::CTRL_EXPOSURE_US.into(), value: (e * 1e6).round() }).await?;
            }
            if let Some(g) = step.gain {
                engine.call(Command::SetControl { id: "gain".into(), value: g }).await?;
            }
            let camera = engine.status_now().camera;
            if let Some(o) = step.offset.filter(|_| camera.as_ref().is_some_and(|c| c.controls.iter().any(|x| x.id == "offset"))) {
                engine.call(Command::SetControl { id: "offset".into(), value: o }).await?;
            }
            if let Some(b) = step.bin.filter(|b| camera.as_ref().is_some_and(|c| c.binning != *b && (c.binning_modes.len() > 1 || *b > 1))) {
                engine.call(Command::SetBinning { bin: b }).await?;
            }
            Ok::<(), String>(())
        };
        if let Err(e) = apply_controls().await { return end(&night, "failed", before, plain(e)); }
        crate::runtriggers::step_begins(&night, &engine.status_now());
        let mut left = step.frames;
        let mut since_nudge = 0u32;
        while left > 0 {
            // what a person asked for, between frames
            match crate::runcontrol::cut(&night) {
                Some(crate::runcontrol::Cut::Pause) => {
                    match crate::runcontrol::hold_step(&night, reach.as_ref().map(|r| &r.st), &engine, &req).await {
                        crate::runcontrol::Held::Go => {
                            // a Go to on the way back stopped the guider
                            if req.run.guide { crate::runguide::start(&engine, &night, false, &|| night.stop.load(Ordering::Relaxed)).await; }
                        }
                        crate::runcontrol::Held::Stopped => return end(&night, "stopped", before, say("night.plan_stopped", &[])),
                        crate::runcontrol::Held::Over(why) => return early(&engine, &night, &req, before, why).await,
                        crate::runcontrol::Held::Failed(m) => return end(&night, "failed", before, m),
                    }
                    if let Err(e) = apply_controls().await { return end(&night, "failed", before, plain(e)); }
                    if crate::runcontrol::cut(&night).is_some() { continue; }
                }
                Some(c) => return end(&night, c.phase(), before, c.say()),
                None => {}
            }
            // a flip that is already due is done before a frame is started that it would cut in two
            if flip_due(flip_armed, req.flip_after_min, minutes_to_meridian(&engine.status_now())) && !night.flip_wait.load(Ordering::Relaxed) {
                // guiding is stopped before the flip and started again after it, on a new calibration (the pier side changes)
                let guiding = req.run.guide || crate::runguide::active(&engine.status_now());
                if guiding { crate::runguide::stop(&engine, &night, "flip").await; }
                let mid = crate::nightrun::motion_intent(&night, "flip");
                let flipped = night_flip(&cx).await;
                crate::nightrun::motion_done(&night, mid, "flip", match &flipped { Ok(_) => "done", Err(_) if night.stop.load(Ordering::Relaxed) => "stopped", Err(_) => "failed" });
                match flipped {
                    Ok(turned) => {
                        flip_armed = false;
                        if let Some(d) = dither.as_mut() { d.reset() }
                        crate::runtriggers::centred(&night);
                        if let Some(r) = reach.as_ref().filter(|_| req.run.af_after_flip) {
                            if !crate::runtriggers::focus_after_flip(&engine, &r.st, &night, step.filter.as_deref(), step.exposure_s).await {
                                return end(&night, "stopped", before, say("night.plan_stopped", &[]));
                            }
                            since_focus = 0;
                        }
                        // the calibration turns over with the mount (guiding-sources.md 5.2) when the turn-over was seen; when it could not be checked, it is measured again
                        if turned && guiding { let _ = engine.call(Command::StarGuideFlipped).await; }
                        if guiding && crate::runcontrol::cut(&night).is_none() { crate::runguide::start(&engine, &night, !turned, &|| night.stop.load(Ordering::Relaxed) || crate::runcontrol::cut(&night).is_some()).await; }
                        crate::runtriggers::guided_again(&night);
                        if crate::runcontrol::cut(&night).is_some() { continue; }
                    }
                    Err(m) if night.stop.load(Ordering::Relaxed) => return end(&night, "stopped", before, m),
                    Err(m) => { flip_phase(&night, "failed"); raise_mount_fault(&night, "flip_failed"); return end(&night, "failed", before, m); }
                }
            }
            // the autofocus trigger: between frames only, never after the last one (this point is the top of a stretch that still has frames to take)
            if let Some(r) = reach.as_ref().filter(|_| crate::runtriggers::drift_due(&night, &req.run)) {
                if crate::runtriggers::drift_check(&r.st, &night, &req, step.exposure_s.unwrap_or(5.0)).await {
                    if let Some(d) = dither.as_mut() { d.reset() }
                    if req.run.guide { crate::runguide::start(&engine, &night, false, &|| night.stop.load(Ordering::Relaxed) || crate::runcontrol::cut(&night).is_some()).await; }
                }
                if let Err(e) = apply_controls().await { return end(&night, "failed", before, plain(e)); }
                if crate::runcontrol::cut(&night).is_some() || night.stop.load(Ordering::Relaxed) { continue; }
            }
            let new_filter = step.filter.is_some() && night.memory.lock().unwrap_or_else(|e| e.into_inner()).focus_filter.as_ref() != step.filter.as_ref();
            if let Some(r) = reach.as_ref().filter(|r| new_filter && crate::runtriggers::offsets_on(&r.st)) {
                if let Some(f) = step.filter.as_deref() {
                    if let Err(m) = crate::nightnodes::select_filter(&engine, &night, f).await {
                        let phase = if night.stop.load(Ordering::Relaxed) { "stopped" } else { "failed" };
                        return end(&night, phase, before, m);
                    }
                    // a move that did not end is said and the night goes on: the focus is checked by the triggers
                    if let Err(e) = crate::runtriggers::apply_offset(&r.st, &night, Some(f)).await { crate::nightrun::note(&night, "focus_offset_failed", serde_json::json!({"why": e})); }
                }
            }
            // a sweep a person asked for (*Autofocus after this frame*) needs no trigger of the plan
            let asked = reach.is_some() && crate::runcontrol::take_autofocus(&night);
            let trigger = req.autofocus.clone().or_else(|| asked.then(crate::nightnodes::AutofocusTrigger::once));
            if let (Some(a), Some(r)) = (trigger.as_ref(), reach.as_ref()) {
                let due = { let m = night.memory.lock().unwrap_or_else(|e| e.into_inner()); crate::runtriggers::focus_due(a, &m, since_focus, step.filter.as_deref(), engine.status_now().focuser.and_then(|f| f.temperature_c)) };
                let due = if asked { Some("asked") } else { due };
                if due.is_some() {
                    since_focus = 0;
                    if let Some(f) = step.filter.as_deref() {
                        if let Err(m) = crate::nightnodes::select_filter(&engine, &night, f).await {
                            let phase = if night.stop.load(Ordering::Relaxed) { "stopped" } else { "failed" };
                            return end(&night, phase, before, m);
                        }
                    }
                    let exposure_before = crate::nightnodes::snapshot(&engine.status_now()).exposure_us;
                    let mut a = a.clone();
                    if a.exposure_s.is_none() && due != Some("frames") {
                        a.exposure_s = step.exposure_s.map(|e| e.min(crate::runtriggers::SWEEP_EXPOSURE_CAP_S));
                    }
                    let a = &a;
                    let mid = crate::nightrun::motion_intent(&night, "focuser");
                    let r = crate::nightnodes::autofocus(&r.st, &night, a).await;
                    crate::nightrun::motion_done(&night, mid, "focuser", match &r { crate::nightnodes::Focused::Done => "done", crate::nightnodes::Focused::Stopped => "stopped", _ => "failed" });
                    if a.exposure_s.is_some() {
                        // the sweep's own exposure must not leak into the frames
                        if let Some(us) = exposure_before { let _ = engine.call(Command::SetControl { id: skyctl_core::camera::CTRL_EXPOSURE_US.into(), value: us }).await; }
                    }
                    // a sweep a person's request halted is not a Stop of the run
                    if matches!(r, crate::nightnodes::Focused::Stopped) && !night.stop.load(Ordering::Relaxed) && crate::runcontrol::cut(&night).is_some() { continue; }
                    if matches!(r, crate::nightnodes::Focused::Stopped) || night.stop.load(Ordering::Relaxed) {
                        return end(&night, "stopped", before, say("night.plan_stopped", &[]));
                    }
                }
            }
            let mut chunk = if dither.is_some() { every.saturating_sub(since_nudge).max(1).min(left) } else { left };
            if let Some(a) = req.autofocus.as_ref().filter(|a| a.every_frames > 0) { chunk = chunk.min(a.every_frames.saturating_sub(since_focus).max(1)); }
            chunk = chunk.min(crate::runtriggers::frames_before_timer(&night, req.autofocus.as_ref(), &req.run, step.exposure_s));
            let final_chunk = !req.loop_for_s.is_some() && i0 == last_enabled && chunk == left;
            let snap = req.reconnect_camera.as_ref().map(|_| crate::nightnodes::snapshot(&engine.status_now()));
            match take(&engine, &night, &req, &flat, step, chunk, req.home_when_done && final_chunk, flip_armed).await {
                Took::Done(n) => {
                    crate::runtriggers::frames_taken(&night, step.filter.as_deref());
                    left -= n.min(left);
                    before += n;
                    drops_in_a_row = 0;
                    since_focus += n;
                    since_nudge += n;
                    night.set(|p| p.frames_done = before);
                    // a nudge between groups of frames, never after the last one
                    if let Some(d) = dither.as_mut() {
                        if since_nudge >= every || left == 0 {
                            since_nudge = 0;
                            if crate::runcontrol::cut(&night).is_none() && (i0 != last_enabled || left > 0 || req.loop_for_s.is_some()) { dither_once(&cx, d, &mut skipped, &mut nudges).await; }
                        }
                    }
                }
                Took::Flip(n) => {
                    left -= n.min(left);
                    before += n;
                    since_focus += n;
                    since_nudge = 0;
                    night.set(|p| p.frames_done = before);
                    // the loop's top does the flip (it is due), and the rest of the step goes on after it
                }
                Took::Cut(n) => {
                    // the loop's top does what was asked; a paused step goes on from here
                    left -= n.min(left);
                    before += n;
                    since_focus += n;
                    night.set(|p| p.frames_done = before);
                }
                Took::Unguided(n) => {
                    before += n;
                    night.set(|p| p.frames_done = before);
                    return end(&night, "unguided", before, say("run.unguided_limit", &[("minutes", format!("{:.0}", req.run.unguided_after_s.unwrap_or(0.0) / 60.0))]));
                }
                Took::Cloud(n, earlier) => {
                    left -= n.min(left);
                    before += n;
                    since_focus += n;
                    night.set(|p| p.frames_done = before);
                    match crate::runtriggers::hold_for_stars(&engine, &night, reach.as_ref().map(|r| &r.st), &req, earlier).await {
                        crate::runtriggers::Cloud::Clear | crate::runtriggers::Cloud::Asked => {}
                        crate::runtriggers::Cloud::Stopped => return end(&night, "stopped", before, say("night.plan_stopped", &[])),
                        crate::runtriggers::Cloud::Over(why) => return early(&engine, &night, &req, before, why).await,
                    }
                    if let Err(e) = apply_controls().await { return end(&night, "failed", before, plain(e)); }
                }
                Took::TrackingLost(n) => {
                    // decided (error-handling.md, `tracking_off`): the box does not switch tracking on by itself and sends no second move; the frame in progress is given up
                    // and the run waits for a person. Frames finished in the seconds before may be trailed: raw data is kept, and the journal says from when
                    before += n;
                    night.set(|p| p.frames_done = before);
                    raise_mount_fault(&night, "tracking_lost");
                    crate::nightrun::note(&night, "tracking_lost", serde_json::json!({"frames_done": before, "maybe_trailed_s": TRACKING_LOST_S.as_secs() + 6}));
                    return end(&night, "failed", before, say("night.tracking_lost", &[]));
                }
                Took::Ended(why, n) => return early(&engine, &night, &req, before + n, why).await,
                Took::Stopped(n) => return end(&night, "stopped", before + n, say("night.plan_stopped", &[])),
                Took::Failed(n, m) => {
                    // a camera that went away: bring it back and take the frames that are left (nothing is sent to the mount)
                    let drop = req.reconnect_camera.is_some() && !night.stop.load(Ordering::Relaxed) && {
                        let mut gone = crate::nightnodes::camera_gone(&engine.status_now());
                        if !gone { tokio::time::sleep(Duration::from_secs(2)).await; gone = crate::nightnodes::camera_gone(&engine.status_now()); }
                        gone
                    };
                    let (Some(rc), Some(snap), true) = (req.reconnect_camera.as_ref(), snap.as_ref(), drop) else { return end(&night, "failed", before + n, m) };
                    drops_in_a_row += 1;
                    if drops_in_a_row > rc.attempts.unwrap_or(3) {
                        let g = say("night.reconnect_gave_up", &[("attempts", rc.attempts.unwrap_or(3).to_string())]);
                        crate::nightnodes::reconnect_failed(&night, &g);
                        return end(&night, "failed", before + n, g);
                    }
                    left -= n.min(left);
                    before += n;
                    since_focus += n;
                    night.set(|p| p.frames_done = before);
                    if let Err(g) = crate::nightnodes::recover(&engine, &night, snap, rc, drops_in_a_row).await {
                        if night.stop.load(Ordering::Relaxed) { return end(&night, "stopped", before, g); }
                        crate::nightnodes::reconnect_failed(&night, &g);
                        let f = say("night.reconnect_failed", &[("why", g.0)]);
                        return end(&night, "failed", before, f);
                    }
                    if let Err(e) = apply_controls().await { return end(&night, "failed", before, plain(e)); }
                }
            }
        }
    }
    pass += 1;
    // a loop for a time: another round while the time has not passed (the round in progress was finished)
    match loop_end {
        Some(t) if unix_now() < t => {
            let (round, minutes) = (pass as u32 + 1, ((t - unix_now()) / 60.0).ceil());
            night.set(|p| {
                p.rounds = round;
                p.steps_total = (flat.list.len() * (pass + 1)) as u32;
                p.frames_total = round_frames * round;
                let (m, k, par) = say("night.plan_loop_again", &[("round", round.to_string()), ("minutes", format!("{minutes:.0}"))]);
                (p.message, p.message_key, p.message_params) = (m, k, par);
            });
        }
        _ => break,
    }
    }
    let total = if req.loop_for_s.is_some() { before } else { total };
    end(&night, "done", total, say("night.plan_done", &[("frames", total.to_string())]));
    after(&engine, &night, &req).await;
}

/// The plan ends by itself because of its own limit (dawn, the target too low or the chosen time): what was taken is kept, and the mount goes where `then` says.
async fn early(engine: &Handle, night: &Night, req: &PlanRequest, frames: u32, why: EndWhy) {
    let m = match why {
        EndWhy::Dawn { sun_deg } => say("night.plan_dawn", &[("sun", format!("{sun_deg:.1}"))]),
        EndWhy::Low { alt_deg } => say("night.plan_low", &[("alt", format!("{alt_deg:.1}"))]),
        EndWhy::Time => say("night.plan_time", &[]),
        EndWhy::Moon { sep_deg } => say("night.plan_moon", &[("sep", format!("{sep_deg:.0}"))]),
        EndWhy::MoonBright { pct, max_pct } => say("night.plan_moon_bright", &[("pct", format!("{pct:.0}")), ("max", format!("{max_pct:.0}"))]),
        EndWhy::MoonUp => say("night.plan_moon_up", &[]),
        EndWhy::High { alt_deg, max_deg } => say("night.plan_high", &[("alt", format!("{alt_deg:.1}")), ("max", format!("{max_deg:.0}"))]),
        EndWhy::Horizon { alt_deg, az_deg } => say("night.plan_horizon", &[("alt", format!("{alt_deg:.1}")), ("az", format!("{az_deg:.0}"))]),
    };
    end(night, "ended", frames, m);
    after(engine, night, req).await;
}

/// The form's runner (`POST /api/night/plan`) after an error, like the plan runner (`planrun.rs`, error-handling.md question 7): the End area runs (cover,
/// cooler, park or home) with only stops for the mount after a mount fault, never after a Stop by the person; THEN the plan's phase says `failed`. A fault
/// that asked the run to stop (`mountwatch.rs`) is an error, not a Stop.
async fn finish_failed_night(engine: &Handle, night: &Night, req: &PlanRequest) {
    let fault = take_mount_fault(night);
    let stopped_by_fault = fault.is_some() && night.plan_status().is_some_and(|p| p.phase == "stopped");
    let outcome = night.outcome.lock().unwrap_or_else(|e| e.into_inner()).take();
    let msg = match (outcome, stopped_by_fault) {
        (Some(("failed", m)), _) => m,
        (_, true) => say("run.end_mount_fault", &[("why", fault.unwrap_or("mount_fault").to_string())]),
        _ => return,
    };
    end_area(engine, night, req, match fault { Some(w) => End::MountFault(w), None => End::Failed }).await;
    let msg = if fault.is_some() { say("run.end_mount_fault", &[("why", fault.unwrap_or("mount_fault").to_string())]) } else { msg };
    night.set(|p| {
        p.phase = "failed";
        p.ended_unix = Some(unix_now());
        (p.message, p.message_key, p.message_params) = msg;
    });
}

fn end(night: &Night, phase: &'static str, frames_done: u32, msg: (String, Option<String>, Option<serde_json::Map<String, serde_json::Value>>)) {
    // an error that ends the form's runner: the phase is set after the End area has run (`finish_failed_night`)
    if night.hold.load(Ordering::Relaxed) || phase == "failed" {
        // a target of a plan run: say how it ended, and leave the phase to the executor
        *night.outcome.lock().unwrap_or_else(|e| e.into_inner()) = Some((phase, msg.clone()));
        night.set(|p| { p.frames_done = frames_done; (p.message, p.message_key, p.message_params) = msg; });
        return;
    }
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
    if must_end(&req, sun, alt, unix_now()).is_some() {
        return refuse(StatusCode::BAD_REQUEST, crate::msg::keyed("error.night.plan_limit_met", &[]));
    }
    let now_status = st.engine.status_now();
    if req.flip_after_min.is_some() && !now_status.mount.as_ref().is_some_and(|m| m.pointing.as_ref().is_some_and(|p| p.minutes_to_meridian.is_some())) {
        return refuse(StatusCode::BAD_REQUEST, crate::msg::keyed("error.night.plan_flip_needs_mount", &[]));
    }
    if req.dither.is_some() {
        if now_status.mount.is_none() {
            return refuse(StatusCode::BAD_REQUEST, crate::msg::keyed("error.night.plan_dither_needs_mount", &[]));
        }
        if profile_forbids_dither(now_status.profile) {
            return refuse(StatusCode::BAD_REQUEST, crate::msg::keyed("error.night.plan_dither_profile", &[]));
        }
    }
    if let Err(e) = crate::nightnodes::refuse_for(&req, &now_status) {
        return refuse(StatusCode::BAD_REQUEST, e);
    }
    let frames_total: u32 = flat.list.iter().filter(|s| !s.disabled).map(|s| s.frames).sum();
    let (message, message_key, message_params) = say("night.plan_starting", &[]);
    night.stop.store(false, Ordering::Relaxed);
    *night.carried_on.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *night.mark.lock().unwrap_or_else(|e| e.into_inner()) = Some(crate::seqplan::night_mark(st.storage.config_file()));
    *night.plan.lock().unwrap_or_else(|e| e.into_inner()) = Some(PlanStatus { phase: "running", message, message_key, message_params, step: 0, steps_total: flat.list.len() as u32, round: 1, rounds: flat.rounds, filter: None, frames_done: 0, frames_total, started_unix: unix_now(), ended_unix: None, ends_at_unix: req.end_at_unix, flip: None, dither: None, nodes: Default::default() });
    let out = json!({ "steps_total": flat.list.len(), "frames_total": frames_total, "rounds": flat.rounds });
    crate::bgtasks::spawn(&st.opts.night, run(st.engine.clone(), night, req, flat, Some(Reach { st: st.clone() })));
    Json(out).into_response()
}

/// `POST /api/night/plan/stop`: ends the plan and the step it is in (the frames already taken are kept).
pub async fn stop(State(st): State<AppState>) -> Response {
    let night = st.opts.night.clone();
    if !night.running() {
        return refuse(StatusCode::CONFLICT, crate::msg::keyed("error.night.plan_not_running", &[]));
    }
    night.stop.store(true, Ordering::Relaxed);
    // a re-centre the plan started after a flip ends with it
    night.recentre_stop.store(true, Ordering::Relaxed);
    // an autofocus the plan started between frames ends with it
    night.focus_stop.store(true, Ordering::Relaxed);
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
        PlanRequest { name: Some("M 31".into()), steps, rounds: None, format: None, on_full: None, home_when_done: false, end_when_sun_above_deg: None, end_when_below_deg: None, then: None, end_at_unix: None, cooler_off: false, warm_min: None, object_id: None, flip_after_min: None, flip_recentre: None, flip_settle_s: None, allow_unsynced_clock: false, dither: None, loop_for_s: None, autofocus: None, reconnect_camera: None, start_nodes: vec![], end_nodes: vec![], run: Default::default() }
    }
    fn step(f: Option<&str>, n: u32) -> PlanStep {
        PlanStep { filter: f.map(String::from), frames: n, exposure_s: Some(30.0), gain: None, offset: None, bin: None, disabled: false }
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
        *n.plan.lock().unwrap() = Some(PlanStatus { phase: "running", message: String::new(), message_key: None, message_params: None, step: 0, steps_total: flat.list.len() as u32, round: 1, rounds: flat.rounds, filter: None, frames_done: 0, frames_total: 0, started_unix: 0.0, ended_unix: None, ends_at_unix: None, flip: None, dither: None, nodes: Default::default() });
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
        tokio::spawn(run(h.clone(), n.clone(), r, flat, None));
        let ok = phase_is(&n, "done", 120).await;
        let p = n.plan_status().unwrap();
        assert!(ok, "the plan did not finish: {p:?}");
        assert_eq!(p.frames_done, 5);
        let f = folders(&dir).join(" ");
        assert!(f.contains("M31_L") && f.contains("M31_Ha"), "folders: {f}");
        assert_eq!(h.status_now().filter_wheel.unwrap().position, Some(1));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_plan_with_a_run_folder_journals_its_steps_and_counts_each_frame_once() {
        let (h, dir) = engine("journal");
        ready(&h).await;
        let mut r = req(vec![step(Some("L"), 3), step(Some("Ha"), 2)]);
        r.name = Some("M31".into());
        let flat = check(&r).unwrap();
        let n = Arc::new(Night::default());
        n.set_runs(dir.join("state"), dir.join("data"));
        begin(&n, &flat);
        tokio::spawn(run(h.clone(), n.clone(), r, flat, None));
        assert!(phase_is(&n, "done", 120).await);
        // the journal is closed after the plan's last word; wait for `active` to go
        let store = crate::runstore::RunStore::in_state_dir(&dir.join("state"));
        let t0 = Instant::now();
        while dir.join("state/runs/active").exists() { assert!(t0.elapsed().as_secs() < 30, "the run never ended"); tokio::time::sleep(Duration::from_millis(50)).await; }
        let id = std::fs::read_dir(dir.join("state/runs")).unwrap().flatten().find(|e| e.path().is_dir()).unwrap().file_name().to_string_lossy().into_owned();
        let j = crate::runstore::read_journal(&store.journal_path(&id)).unwrap();
        let kinds: Vec<&str> = j.entries.iter().map(|e| e.k.as_str()).collect();
        assert_eq!(kinds.first(), Some(&"run_started"));
        assert_eq!(kinds.last(), Some(&"ended"));
        assert_eq!(kinds.iter().filter(|k| **k == "node_started").count(), 2);
        assert_eq!(kinds.iter().filter(|k| **k == "node_ended").count(), 2);
        let st = crate::runstore::replay(&id, &j.entries);
        assert_eq!(st.frame_files.len(), 5, "every frame of the plan is counted once: {kinds:?}");
        assert_eq!(st.frames_total(), 5);
        assert_eq!(st.frames.values().map(|m| m.len()).sum::<usize>(), 2, "per node and filter");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn stop_ends_the_plan_and_the_step() {
        let (h, _dir) = engine("stop");
        ready(&h).await;
        let flat = check(&req(vec![step(Some("L"), 100_000)])).unwrap();
        let n = Arc::new(Night::default());
        begin(&n, &flat);
        tokio::spawn(run(h.clone(), n.clone(), req(vec![step(Some("L"), 100_000)]), flat, None));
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
        tokio::spawn(run(h.clone(), n.clone(), r, flat, None));
        assert!(phase_is(&n, "failed", 30).await);
        assert!(n.plan_status().unwrap().message.contains("UVIR"));
    }

    #[test]
    fn the_limits_end_a_plan_only_when_they_are_read_and_crossed() {
        let mut r = req(vec![step(None, 1)]);
        r.end_when_sun_above_deg = Some(-12.0);
        r.end_when_below_deg = Some(30.0);
        assert_eq!(must_end(&r, Some(-20.0), Some(45.0), 0.0), None);
        assert_eq!(must_end(&r, Some(-11.0), Some(45.0), 0.0), Some(EndWhy::Dawn { sun_deg: -11.0 }));
        assert_eq!(must_end(&r, Some(-20.0), Some(29.0), 0.0), Some(EndWhy::Low { alt_deg: 29.0 }));
        // a reading that is missing does not end the night
        assert_eq!(must_end(&r, None, None, 0.0), None);
        // no limit, no end
        assert_eq!(must_end(&req(vec![step(None, 1)]), Some(10.0), Some(-5.0), 0.0), None);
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
        tokio::spawn(run(h.clone(), n.clone(), r, flat, None));
        assert!(phase_is(&n, "ended", 90).await, "{:?}", n.plan_status());
        assert!(n.plan_status().unwrap().message.contains("sank"), "{:?}", n.plan_status());
        assert_eq!(h.status_now().capture.state, "idle");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---- the night's safety and the dither

    #[test]
    fn the_chosen_time_ends_a_plan_and_a_bad_one_is_refused() {
        let mut r = req(vec![step(None, 1)]);
        assert_eq!(must_end(&r, None, None, 1e12), None, "no end time, no end");
        r.end_at_unix = Some(1000.0);
        assert_eq!(must_end(&r, None, None, 999.0), None);
        assert_eq!(must_end(&r, None, None, 1000.0), Some(EndWhy::Time));
        r.end_at_unix = Some(unix_now() + 3.0 * 3600.0);
        assert!(check(&r).is_ok());
        r.end_at_unix = Some(unix_now() + 72.0 * 3600.0);
        assert!(check(&r).is_err(), "more than 48 hours ahead is refused");
        r.end_at_unix = Some(f64::NAN);
        assert!(check(&r).is_err());
    }

    #[test]
    fn the_flip_is_due_only_when_armed_and_past_its_point() {
        assert!(!flip_due(false, Some(2.0), Some(-30.0)), "not armed");
        assert!(!flip_due(true, None, Some(-30.0)), "not asked for");
        assert!(!flip_due(true, Some(2.0), None), "a mount that does not say never flips");
        assert!(!flip_due(true, Some(2.0), Some(1.0)), "before the meridian");
        assert!(!flip_due(true, Some(2.0), Some(-1.9)), "not yet past the point");
        assert!(flip_due(true, Some(2.0), Some(-2.0)));
        assert!(flip_due(true, Some(0.0), Some(0.0)));
    }

    #[test]
    fn a_flip_and_a_dither_are_checked_before_they_start() {
        let mut r = req(vec![step(None, 1)]);
        r.flip_after_min = Some(2.0);
        assert!(check(&r).is_err(), "a flip needs the target to go to again");
        r.object_id = Some("body:Moon".into());
        assert!(check(&r).is_err(), "a body is not a night target");
        r.object_id = Some("dso:M 31".into());
        assert!(check(&r).is_ok());
        r.flip_after_min = Some(40.0);
        assert!(check(&r).is_err());
        r.flip_after_min = None;
        r.dither = Some(DitherRequest { every_frames: Some(0), arcsec: None, settle_s: None, seed: None, mode: None, ra_only: None });
        assert!(check(&r).is_err());
        r.dither = Some(DitherRequest { every_frames: Some(2), arcsec: Some(500.0), settle_s: None, seed: None, mode: None, ra_only: None });
        assert!(check(&r).is_err());
        r.dither = Some(DitherRequest { every_frames: Some(2), arcsec: Some(12.0), settle_s: Some(3.0), seed: Some(7), mode: None, ra_only: None });
        assert!(check(&r).is_ok());
        for p in ["sun_white", "sun_ha", "moon", "planet"] { assert!(profile_forbids_dither(p), "{p}"); }
        assert!(!profile_forbids_dither("other") && !profile_forbids_dither("deep_sky"));
    }

    #[test]
    fn the_dither_walk_is_repeatable_bounded_and_never_a_standstill() {
        let walk = |seed: u64| {
            let mut d = Dither::new(seed, 10.0);
            let mut v = Vec::new();
            for _ in 0..200 {
                let m = d.next_move();
                assert!(m.0.hypot(m.1) >= 2.5 - 1e-9, "a move of {m:?} is not worth a nudge");
                d.moved(m);
                let at = d.at();
                assert!(at.0.hypot(at.1) <= 10.0 + 1e-9, "wandered off to {at:?}");
                v.push(at);
            }
            v
        };
        assert_eq!(walk(5), walk(5), "the same seed, the same places");
        assert_ne!(walk(5), walk(6));
        let mut d = Dither::new(1, 10.0);
        let m = d.next_move();
        d.moved(m);
        d.reset();
        assert_eq!(d.at(), (0.0, 0.0));
        // the pad speed: the slowest that is at least 2 times sidereal, else the slowest there is, else 2
        assert_eq!(nudge_speed(&[0.25, 0.5, 1.0, 2.0, 4.0, 8.0]), 2.0);
        assert_eq!(nudge_speed(&[1.0, 16.0, 64.0]), 16.0);
        assert_eq!(nudge_speed(&[0.5, 1.0]), 0.5);
        assert_eq!(nudge_speed(&[]), 2.0);
    }

    /// Waits until `cond` holds of the status (a deadline scaled to the machine).
    async fn status_until(h: &Handle, what: &str, cond: impl Fn(&crate::status::Status) -> bool) {
        let t0 = Instant::now();
        while !cond(&h.status_now()) { assert!(t0.elapsed().as_secs() < 90, "waited for {what}"); tokio::time::sleep(Duration::from_millis(100)).await; }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_live_views_flat_follows_the_filter_wheel_and_stops_when_none_fits() {
        let (h, dir) = engine("flatfollow");
        ready(&h).await;
        h.call(Command::SetControl { id: "sim_scene".into(), value: 1.0 }).await.unwrap(); // the simulator's flat field
        h.call(Command::SetControl { id: "exposure_us".into(), value: 300.0 }).await.unwrap();
        // a flat for each of two filters (L, then R)
        let mut names: Vec<String> = Vec::new();
        for (slot, filter) in [(0u32, "L"), (4u32, "R")] {
            h.call(Command::FilterWheelSelect { slot: Some(slot), name: None }).await.unwrap();
            status_until(&h, "the wheel", |s| s.filter_wheel.as_ref().is_some_and(|w| w.position == Some(slot))).await;
            h.call(Command::CaptureFlats { name: Some(filter.to_lowercase()), frames: 3, level: Some(0.5) }).await.unwrap();
            status_until(&h, "the flats", |s| s.capture.state == "idle" && s.flats.available && s.flats.name.as_deref().is_some_and(|n| !names.contains(&n.to_string()))).await;
            names.push(h.status_now().flats.name.unwrap());
        }
        // back to L: the L flat is the live one again
        h.call(Command::FilterWheelSelect { slot: Some(0), name: None }).await.unwrap();
        status_until(&h, "the L flat", |s| s.flats.name.as_deref() == Some(names[0].as_str()) && s.flats.applied).await;
        // a filter with no flat: not applied, and the status bar says why
        h.call(Command::FilterWheelSelect { slot: Some(1), name: None }).await.unwrap();
        status_until(&h, "the flat to stop", |s| s.filter_wheel.as_ref().is_some_and(|w| w.position == Some(1)) && !s.flats.applied).await;
        let st = h.status_now();
        assert!(st.notices.iter().any(|n| n.key.as_deref() == Some("notice.flat_stopped_for_filter")), "{:?}", st.notices.iter().map(|n| n.text.clone()).collect::<Vec<_>>());
        assert!(st.flats.available && st.flats.differs.contains(&"filter"), "the line says what differs: {:?}", st.flats.differs);
        // a filter that has one switches it on again
        h.call(Command::FilterWheelSelect { slot: Some(4), name: None }).await.unwrap();
        status_until(&h, "the R flat", |s| s.flats.name.as_deref() == Some(names[1].as_str()) && s.flats.applied).await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_cooler_target_outside_the_range_is_brought_into_it_and_said() {
        let (h, dir) = engine("coolclamp");
        ready(&h).await;
        let r = h.call(Command::SetCooler { req: skyctl_core::CoolerRequest { on: Some(true), target_c: Some(-100.0), fan: None, heater: None } }).await.unwrap();
        let lo = h.status_now().camera.unwrap().cooler.target_min_c.unwrap();
        assert_eq!(r["target_clamped"]["asked_c"], -100.0);
        assert_eq!(r["target_clamped"]["applied_c"], lo);
        let st = h.status_now();
        assert_eq!(st.camera.unwrap().cooler.target_c, Some(lo), "the camera got the limit, not -100");
        assert!(st.notices.iter().any(|n| n.key.as_deref() == Some("notice.cooler_target_limited")), "{:?}", st.notices.iter().map(|n| n.text.clone()).collect::<Vec<_>>());
        // a target inside the range is answered with nothing to say
        let r = h.call(Command::SetCooler { req: skyctl_core::CoolerRequest { on: None, target_c: Some(lo + 5.0), fan: None, heater: None } }).await.unwrap();
        assert!(r.get("target_clamped").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_plan_ends_at_its_time_keeps_its_frames_and_switches_the_cooler_off() {
        let (h, dir) = engine("time");
        ready(&h).await;
        h.call(Command::SetCooler { req: skyctl_core::CoolerRequest { on: Some(true), target_c: Some(-10.0), fan: None, heater: None } }).await.unwrap();
        let mut r = req(vec![step(Some("L"), 100_000)]);
        r.end_at_unix = Some(unix_now() + 6.0);
        r.cooler_off = true;
        let flat = check(&r).unwrap();
        let n = Arc::new(Night::default());
        begin(&n, &flat);
        tokio::spawn(run(h.clone(), n.clone(), r, flat, None));
        assert!(phase_is(&n, "ended", 60).await, "{:?}", n.plan_status());
        let p = n.plan_status().unwrap();
        assert!(p.message.contains("time you chose"), "{p:?}");
        assert!(p.frames_done > 0, "the frames taken are kept: {p:?}");
        assert_eq!(h.status_now().capture.state, "idle");
        let t0 = Instant::now();
        while h.status_now().camera.is_some_and(|c| c.cooler.on) { assert!(t0.elapsed().as_secs() < 20, "the cooler is still on"); tokio::time::sleep(Duration::from_millis(100)).await; }
        let _ = std::fs::remove_dir_all(&dir);
    }

    async fn tracking_mount(h: &Handle) {
        h.call(Command::SetProfile { id: "other".into() }).await.unwrap();
        h.call(Command::SetSite { latitude: 60.0, longitude: 10.0 }).await.unwrap();
        h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
        let t0 = Instant::now();
        while h.status_now().mount.and_then(|m| m.pointing).is_none() { assert!(t0.elapsed().as_secs() < 30, "the mount's position is never read"); tokio::time::sleep(Duration::from_millis(100)).await; }
        h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap();
    }

    async fn until_mount(h: &Handle, what: &str, f: impl Fn(&crate::status::Status) -> bool) {
        let t0 = Instant::now();
        while !f(&h.status_now()) { assert!(t0.elapsed().as_secs() < 60, "{what}"); tokio::time::sleep(Duration::from_millis(100)).await; }
    }

    /// A tracking mount, the cooler on, and a plan request that parks and switches the cooler off.
    async fn end_rig(name: &str, then: Option<&str>) -> (Handle, PathBuf, Arc<Night>, PlanRequest) {
        let (h, dir) = engine(name);
        ready(&h).await;
        tracking_mount(&h).await;
        h.call(Command::SetCooler { req: skyctl_core::CoolerRequest { on: Some(true), target_c: Some(-5.0), fan: None, heater: None } }).await.unwrap();
        until_mount(&h, "the cooler never came on", |s| s.camera.as_ref().is_some_and(|c| c.cooler.on)).await;
        let mut r = req(vec![step(Some("L"), 1)]);
        r.then = then.map(String::from);
        r.cooler_off = true;
        let n = Arc::new(Night::default());
        n.set_runs(dir.join("state"), dir.join("data"));
        (h, dir, n, r)
    }

    /// ADR 0099: a plan that says "warm the camera" parks first, then ramps the target and waits for the cooler to be switched off by the ramp (simulated cooled camera).
    #[tokio::test(flavor = "multi_thread")]
    async fn a_plan_that_warms_the_camera_parks_first_and_ends_with_the_cooler_off() {
        let (h, dir, n, mut r) = end_rig("end-warm", Some("park")).await;
        r.cooler_off = false;
        r.warm_min = Some(5);
        end_area(&h, &n, &r, End::Normal).await;
        until_mount(&h, "never parked", |s| s.mount.as_ref().and_then(|m| m.park) == Some(skyctl_core::ParkState::Parked)).await;
        let s = h.status_now();
        let c = s.camera.as_ref().unwrap();
        assert!(!c.cooler.on && c.cooler.warmup.is_none(), "the ramp switched the cooler off and is over");
        assert!(c.cooler.warmup_last.as_ref().is_some_and(|w| w.ended_by == "done"), "ended by the ramp itself");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_error_that_ends_the_night_runs_the_end_area_park_and_cooler_included() {
        let (h, dir, n, r) = end_rig("end-failed", Some("park")).await;
        end_area(&h, &n, &r, End::Failed).await;
        until_mount(&h, "never parked", |s| s.mount.as_ref().and_then(|m| m.park) == Some(skyctl_core::ParkState::Parked)).await;
        until_mount(&h, "the cooler is still on", |s| s.camera.as_ref().is_some_and(|c| !c.cooler.on)).await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The form's runner after an error, like the plan runner: the End area runs (the cooler goes off, the mount is parked), THEN the phase says failed;
    /// after a Stop by the person it does not run; after a mount fault the mount is not parked.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_forms_runner_runs_the_end_area_after_an_error_but_not_after_a_stop() {
        for case in ["error", "mount_fault", "stop"] {
            let (h, dir, n, mut r) = end_rig(&format!("form-end-{case}"), Some("park")).await;
            r.steps = vec![step(Some(if case == "stop" { "L" } else { "UVIR" }), if case == "stop" { 100_000 } else { 2 })];
            let flat = check(&r).unwrap();
            begin(&n, &flat);
            if case == "mount_fault" {
                // the fault is raised while the run starts: `run` clears an old marker, so it is raised from the filter failure's place by a second task
                let n2 = n.clone();
                tokio::spawn(async move { for _ in 0..300 { raise_mount_fault(&n2, "flip_failed"); tokio::time::sleep(Duration::from_millis(20)).await; } });
            }
            tokio::spawn(run(h.clone(), n.clone(), r, flat, None));
            if case == "stop" {
                let t0 = Instant::now();
                while h.status_now().capture.state == "idle" { assert!(t0.elapsed().as_secs() < 30, "never started"); tokio::time::sleep(Duration::from_millis(100)).await; }
                n.stop.store(true, Ordering::Relaxed);
                assert!(phase_is(&n, "stopped", 90).await, "{:?}", n.plan_status());
                tokio::time::sleep(Duration::from_millis(500)).await;
                assert!(h.status_now().camera.unwrap().cooler.on && h.status_now().mount.unwrap().tracking, "a Stop by the person runs no End");
            } else {
                assert!(phase_is(&n, "failed", 60).await, "{case}: {:?}", n.plan_status());
                until_mount(&h, "the cooler is still on", |s| s.camera.as_ref().is_some_and(|c| !c.cooler.on)).await;
                let parked = h.status_now().mount.and_then(|m| m.park) == Some(skyctl_core::ParkState::Parked);
                if case == "error" {
                    until_mount(&h, "never parked", |s| s.mount.as_ref().and_then(|m| m.park) == Some(skyctl_core::ParkState::Parked)).await;
                } else {
                    tokio::time::sleep(Duration::from_millis(500)).await;
                    assert!(!parked && !h.status_now().mount.unwrap().tracking, "after a mount fault: tracking off and no park");
                }
            }
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn after_a_mount_fault_the_end_area_sends_only_stops_and_says_what_it_did_not_do() {
        let (h, dir, n, r) = end_rig("end-fault", Some("park")).await;
        raise_mount_fault(&n, "flip_failed");
        assert_eq!(take_mount_fault(&n), Some("flip_failed"));
        end_area(&h, &n, &r, End::MountFault("flip_failed")).await;
        // tracking is off (a stop), the cooler is off (no mount needed), and the mount is NOT parked and was never sent a park
        until_mount(&h, "tracking is still on", |s| s.mount.as_ref().is_some_and(|m| !m.tracking)).await;
        until_mount(&h, "the cooler is still on", |s| s.camera.as_ref().is_some_and(|c| !c.cooler.on)).await;
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert_ne!(h.status_now().mount.unwrap().park, Some(skyctl_core::ParkState::Parked));
        assert!(take_mount_fault(&n).is_none(), "taken once");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_plan_that_says_nothing_about_the_mount_switches_tracking_off_and_moves_nothing() {
        let (h, dir, n, mut r) = end_rig("end-default", None).await;
        r.cooler_off = false;
        let before = h.status_now().mount.unwrap().pointing.map(|p| (p.ra_hours, p.dec_deg));
        after(&h, &n, &r).await;
        until_mount(&h, "tracking is still on", |s| s.mount.as_ref().is_some_and(|m| !m.tracking)).await;
        let m = h.status_now().mount.unwrap();
        assert_ne!(m.park, Some(skyctl_core::ParkState::Parked));
        assert!(m.slewing != Some(true));
        let (a, b) = (before.unwrap(), m.pointing.map(|p| (p.ra_hours, p.dec_deg)).unwrap());
        assert!((a.0 - b.0).abs() < 0.05 && (a.1 - b.1).abs() < 0.5, "nothing moved: {a:?} {b:?}");
        // already off: nothing is sent, and the line says why
        after(&h, &n, &r).await;
        assert!(h.status_now().camera.unwrap().cooler.on, "cooler_off was not asked for");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_explicit_none_leaves_the_mount_tracking() {
        let (h, dir, n, r) = end_rig("end-none", Some("none")).await;
        after(&h, &n, &r).await;
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert!(h.status_now().mount.unwrap().tracking);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_dither_nudges_the_mount_between_frames_and_never_after_the_last() {
        // the simulated mount reports the same position whatever the pad does: the sky it shares with the camera is what moves, so that is measured
        let dir = std::env::temp_dir().join(format!("skyctl-night-dither-sky-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let storage = Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
        let sky = skyctl_core::sim::SimSky::new();
        let (h, _t) = crate::engine::spawn_with_sky(storage, Default::default(), Default::default(), sky.clone());
        ready(&h).await;
        tracking_mount(&h).await;
        let (o0, t0) = (sky.offset(), Instant::now());
        let mut r = req(vec![step(Some("L"), 3)]);
        r.dither = Some(DitherRequest { every_frames: Some(1), arcsec: Some(30.0), settle_s: Some(0.0), seed: Some(3), mode: None, ra_only: None });
        let flat = check(&r).unwrap();
        let n = Arc::new(Night::default());
        begin(&n, &flat);
        tokio::spawn(run(h.clone(), n.clone(), r, flat, None));
        assert!(phase_is(&n, "done", 120).await, "{:?}", n.plan_status());
        let p = n.plan_status().unwrap();
        assert_eq!(p.frames_done, 3);
        let d = p.dither.expect("the dither is reported");
        assert_eq!((d.count, d.skipped), (2, 0), "a nudge after frames 1 and 2, none after the last: {d:?}");
        let at = d.offset_ra_arcsec.hypot(d.offset_dec_arcsec);
        assert!(at <= 30.0 + 8.0, "{d:?}");
        // the image moved by what was commanded (a nudge's arcseconds are the same number of pixels in the simulator), over the tracking drift
        let (o1, dt) = (sky.offset(), t0.elapsed().as_secs_f64());
        let drift = skyctl_core::sim::TRACKING_DRIFT;
        let (mx, my) = (o1.x - o0.x - drift.x * dt, o1.y - o0.y - drift.y * dt);
        let moved = mx.hypot(my);
        assert!((moved - at).abs() < 0.25 * at + 4.0, "the image moved {moved} px, the dither says {at} arcseconds ({d:?})");
        // nothing is held: both axes were released
        assert!(h.status_now().mount.unwrap().slewing != Some(true));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_dither_and_the_park_are_journalled_as_intent_then_done() {
        let dir = std::env::temp_dir().join(format!("skyctl-night-motion-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let storage = Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (h, _t) = crate::engine::spawn(storage, Default::default(), Default::default());
        ready(&h).await;
        tracking_mount(&h).await;
        let mut r = req(vec![step(Some("L"), 3)]);
        r.dither = Some(DitherRequest { every_frames: Some(1), arcsec: Some(20.0), settle_s: Some(0.0), seed: Some(3), mode: None, ra_only: None });
        r.then = Some("park".into());
        r.cooler_off = true;
        let flat = check(&r).unwrap();
        let n = Arc::new(Night::default());
        n.set_runs(dir.join("state"), dir.join("data"));
        begin(&n, &flat);
        tokio::spawn(run(h.clone(), n.clone(), r, flat, None));
        assert!(phase_is(&n, "done", 120).await, "{:?}", n.plan_status());
        let t0 = Instant::now();
        while dir.join("state/runs/active").exists() { assert!(t0.elapsed().as_secs() < 30, "the run never ended"); tokio::time::sleep(Duration::from_millis(50)).await; }
        let store = crate::runstore::RunStore::in_state_dir(&dir.join("state"));
        let id = std::fs::read_dir(dir.join("state/runs")).unwrap().flatten().find(|e| e.path().is_dir()).unwrap().file_name().to_string_lossy().into_owned();
        let j = crate::runstore::read_journal(&store.journal_path(&id)).unwrap();
        let moves: Vec<(String, String)> = j.entries.iter().filter(|e| e.k == "motion_intent" || e.k == "motion_done").map(|e| (e.k.clone(), e.text("kind").unwrap_or("").to_string())).collect();
        let want: Vec<(String, String)> = ["pad", "pad", "park"].iter().flat_map(|k| [("motion_intent".to_string(), k.to_string()), ("motion_done".to_string(), k.to_string())]).collect();
        assert_eq!(moves, want, "an intent before and a done after each of the two nudges and the park");
        // every intent has its done: nothing is left open, so a recovery stops nothing
        assert!(crate::runcheck::RunFacts::from_entries(&j.entries).open_motions.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_dither_is_skipped_with_its_reason_when_the_mount_does_not_track() {
        let (h, dir) = engine("dither-off");
        ready(&h).await;
        tracking_mount(&h).await;
        h.call(Command::MountTracking { enabled: Some(false), rate: None }).await.unwrap();
        let mut r = req(vec![step(Some("L"), 2)]);
        r.dither = Some(DitherRequest { every_frames: Some(1), arcsec: Some(10.0), settle_s: Some(0.0), seed: None, mode: None, ra_only: None });
        let flat = check(&r).unwrap();
        let n = Arc::new(Night::default());
        begin(&n, &flat);
        tokio::spawn(run(h.clone(), n.clone(), r, flat, None));
        assert!(phase_is(&n, "done", 120).await, "{:?}", n.plan_status());
        let d = n.plan_status().unwrap().dither.expect("reported");
        assert_eq!((d.count, d.skipped), (0, 1), "{d:?}");
        assert!(d.message.contains("not tracking"), "{d:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---- the meridian flip of a night target, through the server's own routes

    use tower::ServiceExt;

    async fn rig(name: &str) -> (axum::Router, Handle, PathBuf) { rig_sky(name, skyctl_core::sim::SimSky::default()).await }

    /// `rig` with the simulated sky the test chose (a hook of the simulated mount is kept per sky).
    async fn rig_sky(name: &str, sim: skyctl_core::sim::SimSky) -> (axum::Router, Handle, PathBuf) {
        let dir = std::env::temp_dir().join(format!("skyctl-night-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        skyctl_sky::testpack::write_test_pack(&dir.join("pack")).unwrap();
        let storage = Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (h, _t) = crate::engine::spawn_with_sky(storage.clone(), Default::default(), Default::default(), sim);
        let sky = Arc::new(crate::skyapi::Sky::with_pool(vec![dir.join("pack")], crate::skyapi::SkyPool::new(2, 8)).with_store(crate::skystore::SkyStore::memory().unlimited()));
        let opts = crate::api::Options { sky, night: Arc::new(Night::default()), ..Default::default() };
        let app = crate::api::router(AppState { engine: h.clone(), storage, stretch: Default::default(), demand: Default::default(), access: crate::access_http::Access::temp(), opts }, dir.clone());
        ready(&h).await;
        tracking_mount(&h).await;
        (app, h, dir)
    }

    /// A rig with the simulator camera `sim0`, the one the star-field sweep of `starfocus.rs` is tested with (the cooled simulator's picture does not give the sweep enough positions).
    async fn rig_star_field(name: &str, sim: skyctl_core::sim::SimSky) -> (axum::Router, Handle, PathBuf) {
        let dir = std::env::temp_dir().join(format!("skyctl-night-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let storage = Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (h, _t) = crate::engine::spawn_with_sky(storage.clone(), Default::default(), Default::default(), sim);
        let app = crate::api::router(AppState { engine: h.clone(), storage, stretch: Default::default(), demand: Default::default(), access: crate::access_http::Access::temp(), opts: Default::default() }, dir.clone());
        h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
        let t0 = Instant::now();
        while h.status_now().camera.is_none_or(|c| c.width == 0) { assert!(t0.elapsed().as_secs_f64() < 60.0 * crate::engine::test_slack(), "no frame"); tokio::time::sleep(Duration::from_millis(100)).await; }
        (app, h, dir)
    }

    /// What a runner needs of the box beyond the engine, with the test sky pack `rig` wrote.
    fn app_state(h: &Handle, dir: &Path, night: &Arc<Night>) -> AppState {
        let sky = Arc::new(crate::skyapi::Sky::with_pool(vec![dir.join("pack")], crate::skyapi::SkyPool::new(2, 8)).with_store(crate::skystore::SkyStore::memory().unlimited()));
        AppState { engine: h.clone(), storage: Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data"))), stretch: Default::default(), demand: Default::default(), access: crate::access_http::Access::temp(), opts: crate::api::Options { sky, night: night.clone(), ..Default::default() } }
    }

    async fn call(app: &axum::Router, method: &str, path: &str, body: serde_json::Value) -> (StatusCode, serde_json::Value) {
        let req = axum::http::Request::builder().method(method).uri(path).header("content-type", "application/json").body(axum::body::Body::from(body.to_string())).unwrap();
        let r = app.clone().oneshot(req).await.unwrap();
        let st = r.status();
        let b = axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap();
        (st, serde_json::from_slice(&b).unwrap_or_default())
    }

    /// Goes to M 31 and then moves the site so that the mount stands `minutes_past` minutes past its meridian (negative: before it).
    async fn goto_m31(app: &axum::Router, h: &Handle) {
        let (s, v) = call(app, "POST", "/api/mount/goto", json!({ "object_id": "dso:M 31", "confirm": true, "allow_unsynced_clock": true })).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        let t0 = Instant::now();
        loop {
            let st = h.status_now();
            if st.goto.is_none() && st.mount.as_ref().is_some_and(|m| m.slewing != Some(true)) && t0.elapsed().as_secs() > 2 { break }
            assert!(t0.elapsed().as_secs() < 120, "the Go to never ended");
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        tokio::time::sleep(Duration::from_millis(1500)).await;
    }

    async fn at_the_meridian(app: &axum::Router, h: &Handle, minutes_past: f64) {
        goto_m31(app, h).await;
        let p = h.status_now().mount.unwrap().pointing.unwrap();
        let dlon = (minutes_past / 60.0 - p.hour_angle_h.unwrap()) * 15.0;
        // the hour angle is anything in +-12 h, so the longitude it needs can leave -180..180 at some hours of the day: wrapped, it is the same place
        let longitude = (h.status_now().site.map_or(10.0, |s| s.longitude) + dlon + 540.0).rem_euclid(360.0) - 180.0;
        h.call(Command::SetSite { latitude: 60.0, longitude }).await.unwrap();
        let t1 = Instant::now();
        loop {
            let m = minutes_to_meridian(&h.status_now()).unwrap();
            if (m + minutes_past).abs() < 0.3 { break }
            assert!(t1.elapsed().as_secs() < 30, "the mount says {m} minutes to its meridian, wanted {}", -minutes_past);
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        // the Go to of the first place was sent from another site: a mount sent here again knows which side of the pier it is on (`Mount::pier_pose`)
        goto_m31(app, h).await;
    }

    async fn plan_state(app: &axum::Router) -> serde_json::Value { call(app, "GET", "/api/night/plan", json!({})).await.1 }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn the_plan_flips_a_night_target_between_frames_and_carries_on() {
        let (app, h, dir) = rig("flip").await;
        at_the_meridian(&app, &h, -0.5).await; // half a minute before its meridian
        let goto_events = || h.journal.since(0, 5000).events.iter().filter(|e| e["event"] == "goto").count();
        let before = goto_events();
        let (s, v) = call(&app, "POST", "/api/night/plan", json!({
            "name": "M31", "format": "fits", "steps": [{ "frames": 40, "exposure_s": 1.0 }],
            "object_id": "dso:M 31", "flip_after_min": 0.0, "flip_recentre": false, "flip_settle_s": 1.0, "allow_unsynced_clock": true, "then": "none",
        })).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        let t0 = Instant::now();
        let last = loop {
            let v = plan_state(&app).await;
            if v["phase"] != "running" { break v }
            assert!(t0.elapsed().as_secs() < 240, "still running: {v}");
            tokio::time::sleep(Duration::from_millis(250)).await;
        };
        assert_eq!(last["phase"], "done", "{last}");
        assert_eq!(last["frames_done"], 40, "no frame was lost or taken twice: {last}");
        let stages: Vec<String> = last["flip"]["stages"].as_array().unwrap().iter().map(|x| x["stage"].as_str().unwrap().to_string()).collect();
        assert_eq!(stages, ["pausing", "going", "settling", "resuming"], "{last}");
        assert_eq!(last["flip"]["phase"], "done");
        assert_eq!(goto_events() - before, 1, "one Go to to the same target for the flip");
        assert!(h.status_now().mount.unwrap().tracking, "the mount tracks after the flip");
        assert_eq!(h.status_now().mount.unwrap().pier_pose, Some(1), "the mount turned over: its pose changed from the first side's");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The hole of the runner's own 15-minute window: a calibration of the other side is refused by the engine whatever the hour angle, and the runner then
    /// measures a new one on this side before it starts. Slow: a calibration on the simulators.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    #[ignore = "slow: runs on main and nightly (ci.yml, Slow simulations, sequencer)"]
    async fn a_run_that_finds_a_calibration_of_the_other_side_measures_a_new_one_before_it_guides() {
        let _turn = crate::engine::real_time_turn().await;
        let (app, h, dir) = rig("other-side-start").await;
        h.call(Command::GuideCameraConnect { driver: "simulator-guide".into(), id: "simg0".into() }).await.unwrap();
        h.call(Command::GuideCameraSettings { exposure_s: Some(0.1), gain: None, binning: None, focal_mm: Some(480.0), pixel_um: Some(3.75) }).await.unwrap();
        until_mount(&h, "guide frames", |s| s.guide_camera.as_ref().is_some_and(|g| g.frames >= 3)).await;
        at_the_meridian(&app, &h, -10.0).await;
        let a = 20f64.to_radians();
        let rate = skyctl_core::sim::PX_PER_SIDEREAL * crate::simguidecam::GUIDE_PX_PER_MAIN_PX * 0.5;
        h.call(Command::TestStarCalibrationSide(skyctl_tracking::starguide::StarCalibration { ra_dir: skyctl_core::Vec2::new(a.cos(), a.sin()), dec_dir: skyctl_core::Vec2::new(-a.sin(), a.cos()), ra_rate: rate, dec_rate: rate, dec_deg: 0.0 }, "west")).await.unwrap();
        let n = Night::default();
        assert!(crate::runguide::start(&h, &n, false, &|| false).await, "guiding after a new calibration");
        let c = h.status_now().guide.and_then(|g| g.calibration).expect("a calibration");
        assert_eq!(c.side, Some("east"), "measured again, for the side the mount is on (ten minutes before its meridian)");
        assert!(!c.turned_over);
        let _ = h.call(Command::StarGuideStop).await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The plan's state when it is no longer running.
    async fn plan_ended(app: &axum::Router, secs: u64) -> serde_json::Value {
        let t0 = Instant::now();
        loop {
            let v = plan_state(app).await;
            if v["phase"] != "running" { return v }
            assert!(t0.elapsed().as_secs() < secs, "still running: {v}");
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    }

    /// Time passes: the mount stands `minutes_past` minutes past its meridian. The server's view moves with the site (its longitude), the simulated mount
    /// reads the sky's clock, which is moved by the same time (the mount's own place and clock stay as a Go to wrote them, as on the real mount).
    async fn let_time_pass_to(sim: &skyctl_core::sim::SimSky, h: &Handle, minutes_past: f64) {
        let p = h.status_now().mount.unwrap().pointing.unwrap();
        let passed = minutes_past - p.hour_angle_h.unwrap() * 60.0;
        let dlon = passed / 60.0 * 15.0;
        let longitude = (h.status_now().site.map_or(10.0, |s| s.longitude) + dlon + 540.0).rem_euclid(360.0) - 180.0;
        h.call(Command::SetSite { latitude: 60.0, longitude }).await.unwrap();
        sim.set_clock_offset_s(sim.clock_offset_s() + passed * 60.0);
        let t1 = Instant::now();
        loop {
            let m = minutes_to_meridian(&h.status_now()).unwrap();
            if (m + minutes_past).abs() < 0.3 { break }
            assert!(t1.elapsed().as_secs() < 30, "the mount says {m} minutes to its meridian, wanted {}", -minutes_past);
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }

    /// Gap 1 of the audit, the Sky-Watcher case, after the flip learned to wait (decision 4 of 2027-01-01): a Go to a few minutes past the meridian keeps the counterweight
    /// side (`set_sim_flip_margin_min`, 15 minutes). The runner waits for the geometry; when the wait is over (here at once: the cap is 0) it tries, the flip is checked,
    /// the run stops with its keyed reason, no second Go to is sent (error-handling.md, question 3) and the mount is left as it is.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_flip_that_leaves_the_mount_on_the_same_side_stops_the_run_and_sends_no_second_go_to() {
        let sim = skyctl_core::sim::SimSky::default();
        skyctl_mount::simulator::set_sim_flip_margin_min(&sim, 15.0);
        let (app, h, dir) = rig_sky("flip-same-side", sim).await;
        at_the_meridian(&app, &h, -0.5).await;
        assert_eq!(h.status_now().mount.unwrap().pier_pose, Some(-1), "the first side");
        let goto_events = || h.journal.since(0, 5000).events.iter().filter(|e| e["event"] == "goto").count();
        let before = goto_events();
        let mut r = req(vec![PlanStep { filter: None, frames: 40, exposure_s: Some(1.0), gain: None, offset: None, bin: None, disabled: false }]);
        r.name = Some("M31".into());
        r.format = Some("fits".into());
        r.object_id = Some("dso:M 31".into());
        r.flip_after_min = Some(0.0);
        r.flip_recentre = Some(false);
        r.flip_settle_s = Some(1.0);
        r.allow_unsynced_clock = true;
        r.then = Some("none".into());
        let n = Arc::new(Night::default());
        // the wait for the geometry is over at once: the flip is tried as it was before it waited
        *n.flip_wait_cap_min.lock().unwrap() = Some(0.0);
        let flat = check(&r).unwrap();
        begin(&n, &flat);
        let st = app_state(&h, &dir, &n);
        run(h.clone(), n.clone(), r, flat, Some(Reach { st })).await;
        let last = serde_json::to_value(n.plan_status().unwrap()).unwrap();
        assert_eq!(last["phase"], "failed", "{last}");
        // the End area says why the night ended (the mount did not do what it was told: only stops are sent); the flip's own last stage says what failed
        assert_eq!((last["message_key"].as_str(), last["message_params"]["why"].as_str()), (Some("run.end_mount_fault"), Some("flip_failed")), "{last}");
        assert_eq!(last["flip"]["phase"], "failed", "{last}");
        assert_eq!(last["flip"]["stages"].as_array().unwrap().last().unwrap()["message_key"], "night.flip_not_turned_over", "{last}");
        let stages: Vec<String> = last["flip"]["stages"].as_array().unwrap().iter().map(|x| x["stage"].as_str().unwrap().to_string()).collect();
        assert_eq!(stages, ["pausing", "going", "settling", "not_turned_over"], "{last}");
        assert!(last["frames_done"].as_u64().unwrap() < 40, "no frame was taken after the failed flip: {last}");
        assert_eq!(goto_events() - before, 1, "one Go to for the flip and no second one");
        assert_eq!(h.status_now().mount.unwrap().pier_pose, Some(-1), "still on the first side: nothing moved it again");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Decision 4 of 2027-01-01: on a mount that reports its pose, the flip waits for its geometry. The Sky-Watcher case (the simulated one keeps its side for the first 15
    /// minutes past the meridian): the flip is due at the meridian, the frames go on and no Go to is sent while the preview says the mount would stay; when the time has
    /// passed (the site's clock is moved) the flip goes, the mount turns over, and the run carries on. Nothing was tried that would have stopped the run.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_flip_waits_until_the_mounts_geometry_says_a_go_to_would_turn_it_over() {
        let sim = skyctl_core::sim::SimSky::default();
        skyctl_mount::simulator::set_sim_flip_margin_min(&sim, 15.0);
        let (app, h, dir) = rig_sky("flip-waits", sim.clone()).await;
        at_the_meridian(&app, &h, -0.5).await;
        let goto_events = || h.journal.since(0, 5000).events.iter().filter(|e| e["event"] == "goto").count();
        let before = goto_events();
        let (s, v) = call(&app, "POST", "/api/night/plan", json!({
            "name": "M31", "format": "fits", "steps": [{ "frames": 400, "exposure_s": 1.0 }],
            "object_id": "dso:M 31", "flip_after_min": 0.0, "flip_recentre": false, "flip_settle_s": 1.0, "allow_unsynced_clock": true, "then": "none",
        })).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        // the flip is armed (the mount was before its meridian when the plan began) before time passes
        let t_arm = Instant::now();
        while plan_state(&app).await["flip"]["phase"] != "armed" { assert!(t_arm.elapsed().as_secs() < 60, "the flip was never armed"); tokio::time::sleep(Duration::from_millis(100)).await; }
        // three minutes past the meridian: the flip is due by the clock, and the geometry says the mount would stay
        let_time_pass_to(&sim, &h, 3.0).await;
        let t0 = Instant::now();
        let waiting = loop {
            let v = plan_state(&app).await;
            if v["message_key"] == "night.flip_waiting_for_turn" { break v }
            assert!(v["phase"] == "running" && t0.elapsed().as_secs() < 60, "{v}");
            tokio::time::sleep(Duration::from_millis(200)).await;
        };
        let frames_then = waiting["frames_done"].as_u64().unwrap();
        // the frames go on while it waits, with no Go to and no flip
        let t1 = Instant::now();
        while plan_state(&app).await["frames_done"].as_u64().unwrap() < frames_then + 2 { assert!(t1.elapsed().as_secs() < 60, "the frames stopped"); tokio::time::sleep(Duration::from_millis(200)).await; }
        let v = plan_state(&app).await;
        assert_eq!((v["phase"].as_str(), v["flip"]["phase"].as_str()), (Some("running"), Some("armed")), "{v}");
        assert_eq!(goto_events(), before, "no Go to while the mount would stay");
        assert_eq!(h.status_now().mount.unwrap().pier_pose, Some(-1));
        // time passes: 16 minutes past, a Go to would turn it over
        let_time_pass_to(&sim, &h, 16.0).await;
        let t2 = Instant::now();
        let done = loop {
            let v = plan_state(&app).await;
            if v["flip"]["phase"] == "done" { break v }
            assert!(v["phase"] == "running" && t2.elapsed().as_secs() < 120, "{v}");
            tokio::time::sleep(Duration::from_millis(250)).await;
        };
        assert_eq!(h.status_now().mount.unwrap().pier_pose, Some(1), "the mount turned over: {done}");
        assert_eq!(goto_events() - before, 1, "one Go to, the flip's");
        assert_eq!(call(&app, "POST", "/api/night/plan/stop", json!({})).await.0, StatusCode::OK);
        plan_ended(&app, 60).await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// F14: a mount that stops tracking in the middle of a step is noticed by the runner. The frame in progress is given up, nothing switches tracking on again
    /// (error-handling.md, `tracking_off`: a person did, or the limit did) and the run ends with its keyed reason.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_mount_that_stops_tracking_during_a_step_ends_the_run_and_is_left_alone() {
        let (app, h, dir) = rig("tracking-lost").await;
        let (s, v) = call(&app, "POST", "/api/night/plan", json!({ "name": "T", "format": "fits", "steps": [{ "frames": 200, "exposure_s": 1.0 }], "then": "none" })).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        let t0 = Instant::now();
        while plan_state(&app).await["frames_done"].as_u64().unwrap_or(0) < 2 { assert!(t0.elapsed().as_secs() < 60, "no frames"); tokio::time::sleep(Duration::from_millis(200)).await; }
        h.call(Command::MountTracking { enabled: Some(false), rate: None }).await.unwrap();
        let last = plan_ended(&app, 120).await;
        assert_eq!(last["phase"], "failed", "{last}");
        assert_eq!((last["message_key"].as_str(), last["message_params"]["why"].as_str()), (Some("run.end_mount_fault"), Some("tracking_lost")), "{last}");
        let done = last["frames_done"].as_u64().unwrap();
        assert!((2..200).contains(&done), "the frames taken before are kept and counted, none after: {last}");
        assert!(!h.status_now().mount.unwrap().tracking, "nothing switched tracking on again");
        assert_eq!(h.status_now().capture.state, "idle");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The FITS frames under a folder, in name order, with the tags each carries.
    fn tagged_frames(dir: &Path) -> Vec<(String, Vec<String>)> {
        fn walk(d: &Path, out: &mut Vec<PathBuf>) {
            for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() { walk(&p, out) } else if p.extension().is_some_and(|x| x == "fits") { out.push(p) }
            }
        }
        let mut files = vec![];
        walk(dir, &mut files);
        files.sort();
        files.into_iter().map(|p| (p.file_name().unwrap().to_string_lossy().to_string(), skyctl_capture::fits::read_flags(&p))).collect()
    }

    /// Frame tags, the tracking case: the mount stops tracking for a few seconds and starts again (something, or somebody, switched it back on); the run goes on
    /// and the frames that were exposed through the gap carry `tracking_gap` in their header. The frames before it carry nothing.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_tracking_loss_that_recovers_tags_the_frames_taken_through_it() {
        let _turn = crate::engine::real_time_turn().await;
        let (app, h, dir) = rig("tracking-gap").await;
        let (s, v) = call(&app, "POST", "/api/night/plan", json!({ "name": "T", "format": "fits", "steps": [{ "frames": 14, "exposure_s": 1.0 }], "then": "none" })).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        let done = || async { plan_state(&app).await["frames_done"].as_u64().unwrap_or(0) };
        let t0 = Instant::now();
        while done().await < 2 { assert!(t0.elapsed().as_secs() < 60, "no frames"); tokio::time::sleep(Duration::from_millis(100)).await; }
        let at = done().await;
        h.call(Command::MountTracking { enabled: Some(false), rate: None }).await.unwrap();
        // the fault is held until three more frames have been exposed through it (more than the runner's 2 s, less than its 8 s)
        let t1 = Instant::now();
        while done().await < at + 3 { assert!(t1.elapsed().as_secs() < 60, "no frames while off"); tokio::time::sleep(Duration::from_millis(100)).await; }
        h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap();
        let last = plan_ended(&app, 120).await;
        assert_eq!(last["phase"], "done", "a loss that recovered does not end the run: {last}");
        let frames = tagged_frames(&dir.join("data"));
        assert_eq!(frames.len(), 14, "{frames:?}");
        let tagged: Vec<usize> = frames.iter().enumerate().filter(|(_, f)| f.1 == vec!["tracking_gap"]).map(|(i, _)| i).collect();
        assert!(!tagged.is_empty() && tagged.len() <= 4, "the frames exposed through the gap, and only those: {frames:?}");
        assert!(tagged.iter().all(|i| *i >= 2), "none before the gap: {frames:?}");
        assert!(frames.iter().all(|f| f.1.is_empty() || f.1 == vec!["tracking_gap"]), "no other tag: {frames:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Frame tags, the autofocus case (error-handling.md, `autofocus_failed`): a sweep that fails is tried once more after a wait, and when that fails too the
    /// night goes on and every frame after it is tagged `focus_suspect`. The frames before the sweep carry nothing. (No focuser is open: the sweep fails at once.)
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn an_autofocus_that_fails_twice_tags_the_frames_after_it_and_a_run_that_ends_clears_the_tag() {
        let _turn = crate::engine::real_time_turn().await;
        crate::nightnodes::set_retry_delay_for_tests(Some(Duration::from_millis(300)));
        let (_app, h, dir) = rig("focus-suspect").await;
        let mut r = req(vec![PlanStep { filter: None, frames: 6, exposure_s: Some(0.5), gain: None, offset: None, bin: None, disabled: false }]);
        r.autofocus = Some(crate::nightnodes::AutofocusTrigger { every_frames: 2, every_min: None, on_filter_change: false, on_temp_c: None, span: Some(200), points: Some(5), exposure_s: Some(0.2), then_finer: Some(false) });
        r.format = Some("fits".into());
        r.then = Some("none".into());
        let n = Arc::new(Night::default());
        let flat = check(&r).unwrap();
        begin(&n, &flat);
        let st = app_state(&h, &dir, &n);
        run(h.clone(), n.clone(), r, flat, Some(Reach { st })).await;
        crate::nightnodes::set_retry_delay_for_tests(None);
        let v = serde_json::to_value(n.plan_status().unwrap()).unwrap();
        // after frame 2 and after frame 4, each a sweep and its second try
        assert_eq!(v["autofocus"]["count"], 4, "{v}");
        assert_eq!(v["autofocus"]["failed"], 4, "{v}");
        let frames = tagged_frames(&dir.join("data"));
        assert_eq!(frames.len(), 6, "{frames:?}");
        assert!(frames[..2].iter().all(|f| f.1.is_empty()), "before the sweep: {frames:?}");
        assert!(frames[2..].iter().all(|f| f.1 == vec!["focus_suspect"]), "after it: {frames:?}");
        assert!(h.frame_tags.level().is_empty(), "the run's end clears what it raised");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The second try of a failed autofocus (error-handling.md, `autofocus_failed`), on the simulated star field with fault injection: the pictures of the first
    /// sweep are blank (a cloud), the fault is cleared while the run waits, and the second sweep finds the focus. The frames carry no `focus_suspect`.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_failed_autofocus_is_tried_once_more_and_when_that_works_no_frame_is_tagged() {
        let _turn = crate::engine::real_time_turn().await;
        let _focus = crate::seq_tests::FOCUS_TURN.lock().await;
        crate::nightnodes::set_retry_delay_for_tests(Some(Duration::from_secs(2)));
        let sim = skyctl_core::sim::SimSky::default();
        let (app, h, dir) = rig_star_field("focus-retry", sim.clone()).await;
        h.call(Command::SetProfile { id: "other".into() }).await.unwrap();
        h.call(Command::OpenFocuser { driver: "simulator".into(), id: "sim_eaf".into() }).await.unwrap();
        h.call(Command::SetControl { id: "sim_scene".into(), value: 4.0 }).await.unwrap();
        h.call(Command::SetManualExposure { enabled: true }).await.unwrap();
        h.call(Command::SetControl { id: skyctl_core::camera::CTRL_EXPOSURE_US.into(), value: 200_000.0 }).await.unwrap();
        // near the best focus, so that the sweep's wings are not the flat ones of a far defocus
        h.call(Command::FocuserMove { to: Some((skyctl_core::sim::SIM_BEST_FOCUS - 100) as u32), by: None }).await.unwrap();
        until_mount(&h, "the focuser is there", |s| s.focuser.as_ref().is_some_and(|f| !f.moving && f.position == (skyctl_core::sim::SIM_BEST_FOCUS - 100) as u32)).await;
        sim.set_starless_frames(10_000);
        let (s, v) = call(&app, "POST", "/api/night/plan", json!({ "format": "fits", "steps": [{ "frames": 4, "exposure_s": 0.2 }], "autofocus": { "every_frames": 2, "exposure_s": 0.2, "span": 500, "points": 7, "then_finer": false } })).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        let t0 = Instant::now();
        let last = loop {
            let v = plan_state(&app).await;
            // the fault is cleared while the run waits for its second try
            if v["message_key"] == "night.autofocus_retry" { sim.set_starless_frames(0) }
            if v["phase"] != "running" { break v }
            assert!(t0.elapsed().as_secs_f64() < 400.0 * crate::engine::test_slack(), "still running: {v}");
            tokio::time::sleep(Duration::from_millis(100)).await;
        };
        crate::nightnodes::set_retry_delay_for_tests(None);
        assert_eq!(last["phase"], "done", "{last}");
        assert_eq!(last["autofocus"]["count"], 2, "the failed sweep and the one that worked: {last}");
        assert_eq!(last["autofocus"]["failed"], 1, "{last}");
        assert!(tagged_frames(&dir.join("data")).iter().all(|f| f.1.is_empty()), "a good focus tags nothing");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Gap 3 of the audit: a flip that was seen to turn the mount over turns the loaded star calibration over with it (and saves it for the new side), and a
    /// manual Start of a guider whose calibration is for the other side is refused. (A mount that does not track at the start of a step, by a person's choice, is
    /// not one that stopped: `a_dither_is_skipped_with_its_reason_when_the_mount_does_not_track` runs a whole plan like that.)
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_flip_that_turned_the_mount_over_turns_the_star_calibration_over_and_a_start_on_the_wrong_side_is_refused() {
        let _turn = crate::engine::real_time_turn().await;
        let (app, h, dir) = rig("flip-calibration").await;
        h.call(Command::GuideCameraConnect { driver: "simulator-guide".into(), id: "simg0".into() }).await.unwrap();
        h.call(Command::GuideCameraSettings { exposure_s: Some(0.1), gain: None, binning: None, focal_mm: Some(240.0), pixel_um: Some(3.75) }).await.unwrap();
        until_mount(&h, "guide frames", |s| s.guide_camera.as_ref().is_some_and(|g| g.frames >= 3)).await;
        let a = 20f64.to_radians();
        let rate = skyctl_core::sim::PX_PER_SIDEREAL * crate::simguidecam::GUIDE_PX_PER_MAIN_PX * 0.5;
        h.call(Command::TestStarCalibrationSide(skyctl_tracking::starguide::StarCalibration { ra_dir: skyctl_core::Vec2::new(a.cos(), a.sin()), dec_dir: skyctl_core::Vec2::new(-a.sin(), a.cos()), ra_rate: rate, dec_rate: rate, dec_deg: 0.0 }, "east")).await.unwrap();
        at_the_meridian(&app, &h, -0.5).await;
        let mut r = req(vec![PlanStep { filter: None, frames: 40, exposure_s: Some(1.0), gain: None, offset: None, bin: None, disabled: false }]);
        r.object_id = Some("dso:M 31".into());
        r.flip_after_min = Some(0.0);
        r.flip_settle_s = Some(1.0);
        r.flip_recentre = Some(false);
        r.allow_unsynced_clock = true;
        r.then = Some("none".into());
        r.run = crate::runtriggers::RunRules { guide: true, ..Default::default() };
        let n = Arc::new(Night::default());
        let flat = check(&r).unwrap();
        begin(&n, &flat);
        let st = app_state(&h, &dir, &n);
        run_plan(h.clone(), n.clone(), r, flat, Some(Reach { st })).await;
        let v = serde_json::to_value(n.plan_status().unwrap()).unwrap();
        assert_eq!(v["flip"]["phase"], "done", "{v}");
        // the calibration in use was turned over with the mount, not measured again (a measured one is not `turned_over`), and is kept for the side the mount is on now
        let c = h.status_now().guide.and_then(|g| g.calibration).expect("a calibration");
        assert!(c.turned_over && !c.restored, "side {:?}", c.side);
        assert_eq!(c.side, Some("west"));
        let saved = std::fs::read_to_string(dir.join("cfg.json")).unwrap();
        assert!(saved.contains("\"west\""), "saved for the new side: {saved}");
        // a manual Start with the mount sent back to the first side is refused: the calibration is for the other side (ADR 0037)
        at_the_meridian(&app, &h, -40.0).await;
        let e = h.call(Command::StarGuideStart { source: None }).await.unwrap_err();
        assert_eq!(crate::msg::lookup(&e).map(|k| k.0), Some("error.guide.calibration_other_side".to_string()), "{e}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_mount_already_past_the_flip_point_is_not_flipped_and_the_plan_says_so() {
        let (app, h, dir) = rig("noflip").await;
        at_the_meridian(&app, &h, 6.0).await;
        let (s, v) = call(&app, "POST", "/api/night/plan", json!({ "format": "fits", "steps": [{ "frames": 2, "exposure_s": 1.0 }], "object_id": "dso:M 31", "flip_after_min": 2.0 })).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        let t0 = Instant::now();
        let last = loop {
            let v = plan_state(&app).await;
            if v["phase"] != "running" { break v }
            assert!(t0.elapsed().as_secs() < 120, "still running: {v}");
            tokio::time::sleep(Duration::from_millis(250)).await;
        };
        assert_eq!(last["phase"], "done", "{last}");
        assert_eq!(last["flip"]["phase"], "not_armed", "{last}");
        assert_eq!(last["flip"]["stages"].as_array().unwrap().len(), 0);
        // Stop reaches a plan that runs; a second one is refused while it does
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_dither_is_refused_on_the_sun_profile_and_a_flip_without_a_target() {
        let (app, h, dir) = rig("refuse").await;
        h.call(Command::SetProfile { id: "sun_white".into() }).await.unwrap();
        let (s, v) = call(&app, "POST", "/api/night/plan", json!({ "steps": [{ "frames": 2 }], "dither": { "arcsec": 10.0 } })).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
        assert!(v["error"].as_str().unwrap().contains("never done on the Sun"), "{v}");
        let (s, _) = call(&app, "POST", "/api/night/plan", json!({ "steps": [{ "frames": 2 }], "flip_after_min": 2.0 })).await;
        assert_eq!(s, StatusCode::BAD_REQUEST);
        h.call(Command::SetProfile { id: "other".into() }).await.unwrap();
        let (s, _) = call(&app, "POST", "/api/night/plan", json!({ "steps": [{ "frames": 1, "exposure_s": 1.0 }], "dither": { "arcsec": 10.0 } })).await;
        assert_eq!(s, StatusCode::OK, "a dither on the deep-sky profile starts");
        let _ = call(&app, "POST", "/api/night/plan/stop", json!({})).await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn the_flip_centres_the_target_with_a_solve_before_the_plan_carries_on() {
        let _g = crate::eclipse_tests::SOLVE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        crate::platesolve::set_sim_sky(None);
        let (app, h, dir) = rig("flip-solve").await;
        let t0 = Instant::now();
        while !h.status_now().solver.ready { assert!(t0.elapsed().as_secs() < 30, "no solver: {:?}", h.status_now().solver.reason); tokio::time::sleep(Duration::from_millis(100)).await; }
        h.call(Command::SetManualExposure { enabled: true }).await.unwrap();
        at_the_meridian(&app, &h, -0.4).await;
        let body = json!({ "name": "M31", "format": "fits", "steps": [{ "frames": 40, "exposure_s": 1.0 }], "object_id": "dso:M 31", "flip_after_min": 0.0, "flip_settle_s": 1.0, "allow_unsynced_clock": true });
        let (s, v) = call(&app, "POST", "/api/night/plan", body).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        let t1 = Instant::now();
        let last = loop {
            let v = plan_state(&app).await;
            if v["phase"] != "running" { break v }
            assert!(t1.elapsed().as_secs() < 300, "still running: {v}");
            tokio::time::sleep(Duration::from_millis(250)).await;
        };
        assert_eq!(last["phase"], "done", "{last}");
        let stages: Vec<String> = last["flip"]["stages"].as_array().unwrap().iter().map(|x| x["stage"].as_str().unwrap().to_string()).collect();
        assert_eq!(stages, ["pausing", "going", "settling", "centring", "resuming"], "{last}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---- the first sequencer nodes (nightnodes.rs): every one is off unless the plan asks for it

    #[tokio::test(flavor = "multi_thread")]
    async fn a_switched_off_step_is_skipped_and_listed_and_the_others_are_taken() {
        let (h, dir) = engine("disabled");
        ready(&h).await;
        let mut off = step(Some("Ha"), 4);
        off.disabled = true;
        let mut r = req(vec![step(Some("L"), 2), off, step(Some("OIII"), 1)]);
        r.name = Some("M31".into());
        let flat = check(&r).unwrap();
        let n = Arc::new(Night::default());
        begin(&n, &flat);
        tokio::spawn(run(h.clone(), n.clone(), r, flat, None));
        assert!(phase_is(&n, "done", 120).await, "{:?}", n.plan_status());
        let p = n.plan_status().unwrap();
        assert_eq!(p.frames_done, 3, "{p:?}");
        assert_eq!(p.nodes.skipped, [2]);
        let f = folders(&dir).join(" ");
        assert!(f.contains("M31_L") && f.contains("M31_OIII") && !f.contains("M31_Ha"), "folders: {f}");
        // a plan with nothing switched on is refused with its reason
        let mut all = req(vec![step(None, 1)]);
        all.steps[0].disabled = true;
        assert!(check(&all).unwrap_err().contains("switched off"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_loop_for_a_time_repeats_the_rounds_until_the_time_has_passed_and_finishes_the_round() {
        let (h, dir) = engine("loop");
        ready(&h).await;
        let mut r = req(vec![step(Some("L"), 1)]);
        r.steps[0].exposure_s = Some(1.0);
        r.loop_for_s = Some(60.0);
        let flat = check(&r).unwrap();
        assert_eq!(flat.rounds, 1);
        r.loop_for_s = Some(14.0); // the test's own span: the route's smallest is 60 s
        let n = Arc::new(Night::default());
        begin(&n, &flat);
        tokio::spawn(run(h.clone(), n.clone(), r, flat, None));
        assert!(phase_is(&n, "done", 180).await, "{:?}", n.plan_status());
        let p = n.plan_status().unwrap();
        assert!(p.rounds >= 2, "more than one round: {p:?}");
        assert_eq!(p.frames_done, p.rounds, "one frame a round, the round in progress was finished: {p:?}");
        assert_eq!(p.frames_done, p.frames_total, "{p:?}");
        assert!(p.nodes.loop_ends_at_unix.is_some());
        // the two ways of looping are not mixed
        let mut both = req(vec![step(None, 1)]);
        both.rounds = Some(2);
        both.loop_for_s = Some(120.0);
        assert!(check(&both).unwrap_err().contains("not both"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_camera_that_drops_is_brought_back_with_its_cooler_and_the_frames_that_are_left_are_taken() {
        let (h, dir) = engine("reconnect");
        ready(&h).await;
        h.call(Command::SetCooler { req: skyctl_core::CoolerRequest { on: Some(true), target_c: Some(-10.0), fan: None, heater: None } }).await.unwrap();
        let mut r = req(vec![step(Some("L"), 12)]);
        r.steps[0].exposure_s = Some(1.0);
        r.reconnect_camera = Some(crate::nightnodes::ReconnectRequest { attempts: Some(2), wait_s: Some(60.0) });
        let flat = check(&r).unwrap();
        let n = Arc::new(Night::default());
        begin(&n, &flat);
        tokio::spawn(run(h.clone(), n.clone(), r, flat, None));
        let t0 = Instant::now();
        while h.status_now().capture.done < 2 { assert!(t0.elapsed().as_secs() < 60, "no frames"); tokio::time::sleep(Duration::from_millis(100)).await; }
        h.call(Command::SimCameraDrop).await.unwrap();
        assert!(phase_is(&n, "done", 180).await, "{:?}", n.plan_status());
        let p = n.plan_status().unwrap();
        assert_eq!(p.nodes.reconnect.as_ref().map(|l| l.count), Some(1), "{p:?}");
        assert!(p.frames_done >= 10 && p.frames_done <= 12, "the frames that were left were taken: {p:?}");
        let c = h.status_now().camera.unwrap();
        assert!(c.cooler.on && c.cooler.target_c == Some(-10.0), "the cooler setpoint is back: on {} target {:?}", c.cooler.on, c.cooler.target_c);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn without_the_option_a_camera_drop_fails_the_plan_as_it_did() {
        let (h, dir) = engine("noreconnect");
        ready(&h).await;
        let mut r = req(vec![step(Some("L"), 30)]);
        r.steps[0].exposure_s = Some(1.0);
        let flat = check(&r).unwrap();
        let n = Arc::new(Night::default());
        begin(&n, &flat);
        tokio::spawn(run(h.clone(), n.clone(), r, flat, None));
        let t0 = Instant::now();
        while h.status_now().capture.done < 2 { assert!(t0.elapsed().as_secs() < 60, "no frames"); tokio::time::sleep(Duration::from_millis(100)).await; }
        h.call(Command::SimCameraDrop).await.unwrap();
        // as before the option: the plan is not brought back to life (it ends one way or the other), and the engine's own resume is its own
        let t1 = Instant::now();
        while n.plan_status().is_some_and(|p| p.phase == "running") { assert!(t1.elapsed().as_secs() < 90, "{:?}", n.plan_status()); tokio::time::sleep(Duration::from_millis(100)).await; }
        assert!(n.plan_status().unwrap().nodes.reconnect.is_none());
        let _ = h.call(Command::CancelSequenceResume).await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn the_cover_and_the_panel_light_are_nodes_before_and_after_the_frames() {
        let (app, h, dir) = rig("nodes").await;
        // refused with the reason while no cover is connected
        let body = json!({ "steps": [{ "frames": 2, "exposure_s": 1.0 }], "start_nodes": [{ "node": "cover_open" }] });
        let (s, v) = call(&app, "POST", "/api/night/plan", body.clone()).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
        assert!(v["error"].as_str().unwrap().contains("flat cover"), "{v}");
        h.call(Command::OpenFlatCover { driver: "simulator".into(), id: "0".into() }).await.unwrap();
        let (s, v) = call(&app, "POST", "/api/night/plan", json!({ "steps": [{ "frames": 1 }], "start_nodes": [{ "node": "panel_light", "on": true, "brightness": 99999 }] })).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
        let (s, v) = call(&app, "POST", "/api/night/plan", json!({ "steps": [{ "frames": 2, "exposure_s": 1.0 }], "start_nodes": [{ "node": "cover_open" }], "end_nodes": [{ "node": "cover_close" }] })).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        let t0 = Instant::now();
        let mut open_while_taking = false;
        let last = loop {
            let v = plan_state(&app).await;
            if h.status_now().capture.state != "idle" && h.status_now().flat_cover.is_some_and(|c| c.cap == skyctl_core::CapState::Open) { open_while_taking = true }
            if v["phase"] != "running" { break v }
            assert!(t0.elapsed().as_secs() < 240, "still running: {v}");
            tokio::time::sleep(Duration::from_millis(100)).await;
        };
        assert_eq!(last["phase"], "done", "{last}");
        let t2 = Instant::now();
        let last = loop {
            let v = plan_state(&app).await;
            if v["actions"].as_array().is_some_and(|a| a.len() == 2) { break v }
            assert!(t2.elapsed().as_secs() < 60, "the end node never ran: {v}");
            tokio::time::sleep(Duration::from_millis(100)).await;
        };
        assert!(open_while_taking, "the cover was open while frames were taken");
        let nodes: Vec<String> = last["actions"].as_array().unwrap().iter().map(|a| format!("{}:{}:{}", a["when"].as_str().unwrap(), a["node"].as_str().unwrap(), a["phase"].as_str().unwrap())).collect();
        assert_eq!(nodes, ["start:cover_open:done", "end:cover_close:done"], "{last}");
        let t1 = Instant::now();
        while h.status_now().flat_cover.is_some_and(|c| c.cap != skyctl_core::CapState::Closed) { assert!(t1.elapsed().as_secs() < 30, "the cover is not closed"); tokio::time::sleep(Duration::from_millis(100)).await; }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The autofocus trigger between frames, on the simulated star field (the focuser tests take `FOCUS_TURN`: its position is one process-wide value).
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn the_plan_refocuses_after_every_n_frames_and_never_while_a_frame_exposes() {
        let _turn = crate::engine::real_time_turn().await;
        let _focus = crate::seq_tests::FOCUS_TURN.lock().await;
        // the star-field camera, and a focuser near the best focus: a sweep that fails now would be retried (a minute later), and it must not fail here
        let (app, h, dir) = rig_star_field("autofocus", Default::default()).await;
        h.call(Command::SetProfile { id: "other".into() }).await.unwrap();
        h.call(Command::OpenFocuser { driver: "simulator".into(), id: "sim_eaf".into() }).await.unwrap();
        h.call(Command::SetControl { id: "sim_scene".into(), value: 4.0 }).await.unwrap();
        h.call(Command::SetManualExposure { enabled: true }).await.unwrap();
        h.call(Command::SetControl { id: skyctl_core::camera::CTRL_EXPOSURE_US.into(), value: 200_000.0 }).await.unwrap();
        h.call(Command::FocuserMove { to: Some((skyctl_core::sim::SIM_BEST_FOCUS - 100) as u32), by: None }).await.unwrap();
        until_mount(&h, "the focuser is there", |s| s.focuser.as_ref().is_some_and(|f| !f.moving && f.position == (skyctl_core::sim::SIM_BEST_FOCUS - 100) as u32)).await;
        let (s, v) = call(&app, "POST", "/api/night/plan", json!({ "steps": [{ "frames": 4, "exposure_s": 0.2 }], "autofocus": { "every_frames": 2, "exposure_s": 0.2, "span": 500, "points": 7, "then_finer": false } })).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        let t0 = Instant::now();
        let last = loop {
            let v = plan_state(&app).await;
            assert!(!(v["phase"] == "running" && h.status_now().capture.state != "idle" && h.status_now().star_focus.is_some_and(|f| f.phase == "running")), "a sweep ran during a recording");
            if v["phase"] != "running" { break v }
            assert!(t0.elapsed().as_secs() < 400, "still running: {v}");
            tokio::time::sleep(Duration::from_millis(100)).await;
        };
        assert_eq!(last["phase"], "done", "{last}");
        assert_eq!(last["frames_done"], 4, "{last}");
        assert_eq!(last["autofocus"]["count"], 1, "after frame 2, and not after the last: {last}");
        assert_eq!(last["autofocus"]["failed"], 0, "the sweep found its focus: {last}");
        // refused with the reason: no focuser on the Sun profile
        h.call(Command::SetProfile { id: "sun_white".into() }).await.unwrap();
        let (s, v) = call(&app, "POST", "/api/night/plan", json!({ "steps": [{ "frames": 2 }], "autofocus": { "every_frames": 1 } })).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn frames_arriving_in_a_step_folder_are_measured_and_lost_then_regained_stars_raise_and_clear_the_alert() {
        let d = std::env::temp_dir().join(format!("skyctl-starwatch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let star = skyctl_camera::simulator::star_field_frame(0.0);
        let (w, h) = (star.width as usize, star.height as usize);
        let rich: Vec<f32> = (0..w * h).map(|i| u16::from_le_bytes([star.data[2 * i], star.data[2 * i + 1]]) as f32).collect();
        let blank: Vec<f32> = vec![500.0; w * h];
        let mut known = std::collections::BTreeSet::new();
        let mut measured = std::collections::BTreeMap::new();
        let put = |known: &mut std::collections::BTreeSet<std::path::PathBuf>, measured: &mut std::collections::BTreeMap<std::path::PathBuf, (u64, String, u32, Option<f64>)>, i: usize, px: &[f32]| {
            skyctl_stack::fits::write(&d.join(format!("f{i:02}.fits")), w, h, px, false, &[]).unwrap();
            let f = [("t1.b0.expose".to_string(), d.clone())];
            for (p, v) in look(&f, &known) { known.insert(p.clone()); measured.insert(p, v); }
        };
        // the seconds of modification are equal in a test: the names order them
        let counts = |m: &std::collections::BTreeMap<std::path::PathBuf, (u64, String, u32, Option<f64>)>| m.iter().map(|(_, v)| (v.1.clone(), v.2)).collect::<Vec<_>>();
        for i in 0..4 { put(&mut known, &mut measured, i, &rich); }
        assert!(crate::runsignals::no_stars(&counts(&measured)).is_none());
        for i in 4..9 { put(&mut known, &mut measured, i, &blank); }
        let a = crate::runsignals::no_stars(&counts(&measured)).expect("five blank frames after four good ones");
        assert_eq!(a.frames, 5);
        put(&mut known, &mut measured, 9, &rich);
        assert!(crate::runsignals::no_stars(&counts(&measured)).is_none(), "stars are back");
        let _ = std::fs::remove_dir_all(&d);
    }

    // ---- the rules only a plan run has (`runtriggers.rs`), run here without a plan

    async fn run_with_rules(h: &Handle, dir: &Path, run: crate::runtriggers::RunRules, frames: u32) -> serde_json::Value {
        let mut r = req(vec![PlanStep { filter: None, frames, exposure_s: Some(0.5), gain: None, offset: None, bin: None, disabled: false }]);
        r.run = run;
        let n = Arc::new(Night::default());
        let flat = check(&r).unwrap();
        begin(&n, &flat);
        run_plan(h.clone(), n.clone(), r, flat, None).await;
        let _ = dir;
        serde_json::to_value(n.plan_status().unwrap()).unwrap()
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn the_run_ends_a_target_whose_moon_limit_closes() {
        let (h, dir) = engine("moon-end");
        ready(&h).await;
        h.call(Command::SetSite { latitude: 56.0, longitude: 0.0 }).await.unwrap();
        let t0 = Instant::now();
        while h.status_now().site.is_none() { assert!(t0.elapsed().as_secs() < 30); tokio::time::sleep(Duration::from_millis(100)).await; }
        let v = run_with_rules(&h, &dir, crate::runtriggers::RunRules { moon_min_sep_deg: Some(181.0), target: Some((0.7, 41.0)), ..Default::default() }, 3).await;
        assert_eq!((v["phase"].as_str(), v["message_key"].as_str(), v["frames_done"].as_u64()), (Some("ended"), Some("night.plan_moon"), Some(0)), "{v}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_run_that_wants_guiding_and_has_none_stops_after_its_unguided_time() {
        let _turn = crate::engine::real_time_turn().await;
        let (h, dir) = engine("unguided");
        ready(&h).await;
        let v = run_with_rules(&h, &dir, crate::runtriggers::RunRules { guide: true, unguided_after_s: Some(2.0), ..Default::default() }, 60).await;
        assert_eq!((v["phase"].as_str(), v["message_key"].as_str()), (Some("unguided"), Some("run.unguided_limit")), "{v}");
        let done = v["frames_done"].as_u64().unwrap();
        assert!((1..60).contains(&done), "stopped after a frame, not at once and not at the end: {done}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    #[ignore = "slow: runs on main and nightly (ci.yml, Slow simulations, sequencer)"]
    async fn a_drifted_target_is_centred_again_and_one_on_target_is_left_alone() {
        let _g = crate::eclipse_tests::SOLVE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        crate::platesolve::set_sim_sky(None);
        let (app, h, dir) = rig("drift").await;
        let t0 = Instant::now();
        while !h.status_now().solver.ready { assert!(t0.elapsed().as_secs() < 30, "no solver: {:?}", h.status_now().solver.reason); tokio::time::sleep(Duration::from_millis(100)).await; }
        h.call(Command::SetManualExposure { enabled: true }).await.unwrap();
        at_the_meridian(&app, &h, -40.0).await;
        // M 31 as the box knows it (J2000), and a solve that says the camera looks half a degree away from where the mount thinks
        let pointing = h.status_now().mount.unwrap().pointing.unwrap();
        let mut r = req(vec![PlanStep { filter: None, frames: 2, exposure_s: Some(1.0), gain: None, offset: None, bin: None, disabled: false }]);
        r.object_id = Some("dso:M 31".into());
        r.allow_unsynced_clock = true;
        r.then = Some("none".into());
        r.run = crate::runtriggers::RunRules { target: Some((0.7123, 41.27)), recentre: Some((0.5, 5.0)), ..Default::default() };
        let go = |r: PlanRequest| {
            let (h, app_dir) = (h.clone(), dir.clone());
            async move {
                let n = Arc::new(Night::default());
                let flat = check(&r).unwrap();
                begin(&n, &flat);
                let st = app_state(&h, &app_dir, &n);
                run_plan(h, n.clone(), r, flat, Some(Reach { st })).await;
                let s = serde_json::to_value(n.recentre.lock().unwrap().clone()).unwrap();
                s
            }
        };
        let left_alone = go(r.clone()).await;
        assert!(left_alone.is_null(), "on target: no centre ran: {left_alone}");
        crate::platesolve::set_sim_sky(Some((pointing.ra_hours, pointing.dec_deg + 0.5)));
        let centred = go(r).await;
        crate::platesolve::set_sim_sky(None);
        assert_eq!(centred["object_id"], "dso:M 31", "a centre ran: {centred}");
        assert!(!centred["offsets_arcmin"].as_array().is_none_or(|a| a.is_empty()), "it went there and looked: {centred}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    #[ignore = "slow: runs on main and nightly (ci.yml, Slow simulations, sequencer)"]
    async fn the_focus_is_found_again_after_the_flip_with_a_focuser_and_not_without() {
        let _turn = crate::engine::real_time_turn().await;
        let _focus = crate::seq_tests::FOCUS_TURN.lock().await;
        for focuser in [true, false] {
            let (app, h, dir) = rig(if focuser { "flip-focus" } else { "flip-nofocus" }).await;
            if focuser {
                h.call(Command::OpenFocuser { driver: "simulator".into(), id: "sim_eaf".into() }).await.unwrap();
            }
            h.call(Command::SetControl { id: "sim_scene".into(), value: 4.0 }).await.unwrap();
            h.call(Command::SetManualExposure { enabled: true }).await.unwrap();
            at_the_meridian(&app, &h, -0.4).await;
            let mut r = req(vec![PlanStep { filter: None, frames: 30, exposure_s: Some(1.0), gain: None, offset: None, bin: None, disabled: false }]);
            r.object_id = Some("dso:M 31".into());
            r.flip_after_min = Some(0.0);
            r.flip_settle_s = Some(0.0);
            r.flip_recentre = Some(false);
            r.allow_unsynced_clock = true;
            r.run = crate::runtriggers::RunRules { af_after_flip: true, ..Default::default() };
            let n = Arc::new(Night::default());
            let flat = check(&r).unwrap();
            begin(&n, &flat);
            let st = app_state(&h, &dir, &n);
            run_plan(h.clone(), n.clone(), r, flat, Some(Reach { st })).await;
            let v = serde_json::to_value(n.plan_status().unwrap()).unwrap();
            assert_eq!(v["flip"]["phase"], "done", "{v}");
            assert_eq!(v["autofocus"]["count"].as_u64(), focuser.then_some(1), "{v}");
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}
