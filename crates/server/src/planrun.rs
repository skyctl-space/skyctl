//! The plan's executor (persistent run, slice S6; docs/project/deep-sky/plan-workspace.md "Start", persistent-run-testing.md "What is built").
//!
//! `POST /api/run` starts a saved plan: its compiled tree is the run's document (`plancompile.rs`), the run is journaled as the night runner's are
//! (`nightrun.rs`, `runrec.rs`), and this module walks the targets in order. For each target: wait for its start time (tracking where the mount is:
//! **a wait never moves anything**, and past the flip limit tracking is switched off), the server's own Go to (the Sun guard and the limits of
//! ADR 0070 hold) and the centre, the rotator, the autofocus at the start, then the frames, which are the night runner's own (`night::run_plan`:
//! one engine, one recording per step, the dither, the flip, the autofocus every N frames). Nothing here is a driver and nothing here
//! sends a cooler command unless the plan itself has a cooler target (`start.cool`); the plan's end switches the cooler off only if it says so and
//! then parks or sends home, as `night::after` does. A Stop (`POST /api/night/plan/stop`) ends the run wherever it is: a wait, a Go to (the mount
//! is stopped), a step.
//!
//! The pure part (`target_runs`) is the plan's form turned into one night plan request per target, with the journal's node id of every step; a
//! `done` count per node (what a resumed run already took) lowers a step's frames or skips it.

use crate::api::{error_body, AppState};
use crate::engine::Command;
use crate::runcontrol::{Cut, Hold};
use crate::night::{say, unix_now, Night, PlanRequest, PlanStatus, PlanStep, Say, POLL};
use crate::plandoc::{self, Block, Form, PlanDoc, Target};
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::sync::atomic::Ordering;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// What a plan run says about itself (`status.plan_run`); the night runner's step by step view stays in `status.filter_plan`.
#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct ExecStatus {
    pub run_id: Option<String>,
    pub plan_id: String,
    pub plan_name: String,
    /// `starting`, `cooling`, `waiting`, `slewing`, `centring`, `rotating`, `focusing`, `imaging`, `paused`, `skipped`, `finishing`, then `done`,
    /// `ended`, `stopped` or `failed`.
    pub state: &'static str,
    /// What a person asked for that is not done yet: `pause`, `skip` or `end` (the frame in progress is being finished).
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub pending: Option<&'static str>,
    /// The target in hand (1 to `targets_total`; 0 before the first).
    pub target_index: u32,
    pub targets_total: u32,
    pub target_id: Option<String>,
    pub target_name: Option<String>,
    /// The panel in hand of a mosaic target.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub panel: Option<crate::mosaic::PanelStatus>,
    /// What a wait is for (`dark`, `start_time`, `target_up`) and until when, when that is known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub waiting_for: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub waiting_until_unix: Option<f64>,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_params: Option<Map<String, Value>>,
    pub started_unix: f64,
    pub ended_unix: Option<f64>,
    /// The plan's revision now (an edit or an undo moves it): the `base_revision` of the next edit.
    #[serde(default)]
    pub revision: u64,
    /// The targets an edit may not touch: the one in hand and every one with a node or a frame in the journal (ids, sorted). The page
    /// shows them locked from the status, not from a `409`.
    #[serde(default)]
    pub locked_targets: Vec<String>,
    /// The revision `POST /api/run/{id}/undo` takes back, while the newest edit is not undone and the plan is still at it.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub undo_revision: Option<u64>,
    /// What the run bar says beyond the state (`runsignals.rs`; set when the status is made, optional, absent when none applies): the run is unsafe,
    /// the frames are unguided, the run is paused until something.
    #[serde(rename = "unsafe", skip_serializing_if = "Option::is_none", default)]
    pub unsafe_: Option<crate::runsignals::RunUnsafe>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub unguided: Option<crate::runsignals::RunUnguided>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub paused_until: Option<crate::runsignals::RunPausedUntil>,
    /// The last frames show no stars (`runsignals::no_stars`): said, never acted on; clears when the stars return.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub no_stars: Option<crate::runsignals::RunNoStars>,
    /// The stars grew over the step's best frames (`runsignals::hfr_rise`, when the plan asks): said, never acted on.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub hfr_rise: Option<crate::runsignals::RunHfrRise>,
    /// The frames the journal holds per step and filter (the Night's per-filter progress: match `node` to the step's id).
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub frames: Vec<crate::runsignals::StepFrames>,
}

// ------------------------------------------------------------------ the pure part

/// When a target may start.
#[derive(Clone, Debug, PartialEq)]
pub enum StartRule {
    /// When the previous one ends.
    Asap,
    /// Not before this moment.
    At(f64),
    /// Not before the target is above this altitude.
    WhenUp(f64),
}

/// One target of the run: the night plan request its frames are taken with and what comes before them.
#[derive(Clone, Debug)]
pub struct TargetRun {
    pub id: String,
    pub name: String,
    pub object_id: String,
    /// Set for a panel of a mosaic.
    pub panel: Option<crate::mosaic::PanelStatus>,
    /// The frame's centre from the object (`plandoc::Framing`).
    pub offset: crate::aim::Offset,
    /// The frame's centre: the object plus `offset`. What the run waits for and checks is where it will point.
    pub ra_h: f64,
    pub dec_deg: f64,
    pub start: StartRule,
    /// What the target must be above before it is started (degrees, `plandoc::Target::start_altitude_deg`), whatever the start rule.
    pub min_alt_deg: Option<f64>,
    pub centre: bool,
    pub angle_deg: Option<f64>,
    pub autofocus_at_start: bool,
    /// `skip_to_end` (default), `skip_target` or `wait`: what the run does when this target fails (`plandoc::OnError`).
    pub on_error: &'static str,
    /// `continue`, `wait` or `skip_target` after the unguided minutes of `req.run`.
    pub unguided_then: &'static str,
    /// Tries of the target before `on_error` applies, and the seconds between them.
    pub attempts: u32,
    pub retry_delay_s: f64,
    pub req: PlanRequest,
    /// The journal's node id of each step of `req` once its rounds are taken out (`tgt.blk.expose`, `tgt.blk.expose#2` for the second round).
    pub node_ids: Vec<String>,
}

impl TargetRun {
    /// Where this target's Go to and re-centring point.
    pub fn aim(&self) -> crate::aim::Aim {
        crate::aim::Aim::new(&self.object_id, self.offset)
    }

    /// Every step is taken already (a resumed run): nothing to do for this target.
    pub fn all_done(&self) -> bool {
        self.req.steps.iter().all(|s| s.disabled)
    }
}

/// The request template of the run's own limits: dawn and the end time, nothing else.
pub fn blank_request() -> PlanRequest {
    PlanRequest { name: None, steps: vec![], rounds: None, format: None, on_full: None, home_when_done: false, end_when_sun_above_deg: None, end_when_below_deg: None, then: None, end_at_unix: None, cooler_off: false, warm_min: None, object_id: None, flip_after_min: None, flip_recentre: None, flip_settle_s: None, allow_unsynced_clock: false, dither: None, loop_for_s: None, autofocus: None, reconnect_camera: None, start_nodes: vec![], end_nodes: vec![], run: Default::default() }
}

/// `binned`: some block of the plan asks for more than 1x1, so every block says its binning (else the camera's own is left as it is).
fn step_of(b: &Block, frames: u32, binned: bool) -> PlanStep {
    PlanStep { filter: b.filter.clone(), frames, exposure_s: Some(b.exposure_s), gain: b.gain, offset: b.offset, bin: binned.then_some(b.bin), disabled: false }
}

/// The night plan request of one target, and the node id of each of its flat steps. `done` is what the run's journal counts per node id: a step
/// whose frames are all taken is disabled (it keeps its place in the numbering), a step half taken asks for what is left.
fn request_of(form: &Form, plan_name: &str, t: &Target, end_at_unix: Option<f64>, done: &BTreeMap<String, u32>) -> (PlanRequest, Vec<String>) {
    let blocks: Vec<&Block> = t.blocks.iter().filter(|b| b.enabled).collect();
    let in_turn = t.order != "one_after_another";
    let rounds = t.rounds.max(1);
    let binned = form.targets.iter().flat_map(|t| &t.blocks).any(|b| b.enabled && b.bin > 1);
    let mut r = blank_request();
    r.name = Some(if t.object.name.is_empty() { plan_name.to_string() } else { t.object.name.clone() });
    r.format = Some(form.defaults.format.clone());
    r.end_when_sun_above_deg = Some(form.end.when_sun_above_deg);
    r.end_when_below_deg = Some(t.end.below_alt_deg.or(t.constraints.min_alt_deg).unwrap_or(0.0));
    r.end_at_unix = end_at_unix;
    r.object_id = Some(t.object.id.clone());
    r.flip_after_min = Some(form.flip.after_min);
    r.flip_recentre = Some(form.flip.recentre);
    r.flip_settle_s = Some(form.flip.settle_s);
    r.dither = t.dither.as_ref().map(|d| crate::night::DitherRequest { every_frames: Some(d.every_frames), arcsec: Some(d.arcsec), settle_s: Some(d.settle_s), seed: None, mode: d.mode.clone(), ra_only: d.ra_only.then_some(true) });
    let (a, w) = (&t.autofocus, &form.rules);
    r.autofocus = (a.every_frames.is_some() || w.af_every_min.is_some() || w.af_on_filter_change || w.af_on_temp_c.is_some())
        .then(|| crate::nightnodes::AutofocusTrigger { every_frames: a.every_frames.unwrap_or(0), every_min: w.af_every_min, on_filter_change: w.af_on_filter_change, on_temp_c: w.af_on_temp_c, span: None, points: None, exposure_s: None, then_finer: None });
    // a camera that drops is brought back (error-handling.md, camera_dropped)
    r.reconnect_camera = Some(crate::nightnodes::ReconnectRequest { attempts: None, wait_s: None });
    let rules = &form.rules;
    let has_target = !t.object.id.is_empty();
    r.run = crate::runtriggers::RunRules {
        guide: rules.guiding,
        moon_min_sep_deg: t.constraints.moon_min_sep_deg,
        moon_max_illumination_pct: t.constraints.moon_max_illumination_pct,
        moon_down_only: t.constraints.moon_down_only == Some(true),
        max_alt_deg: t.constraints.max_alt_deg,
        hfr: rules.hfr_alert.then(|| (rules.hfr_rise_pct.unwrap_or(crate::runsignals::HFR_RISE_PCT), rules.hfr_rise_frames.unwrap_or(crate::runsignals::HFR_RISE_FRAMES))),
        offset: t.framing.offset(),
        target: has_target.then(|| t.framing.offset().apply(t.object.ra_deg / 15.0, t.object.dec_deg)),
        unguided_after_s: rules.unguided_after_min.filter(|_| matches!(unguided_then_of(form), "wait" | "skip_target")).map(|m| m * 60.0),
        cloud_hold: rules.cloud_hold,
        cloud_check_s: rules.cloud_check_s.unwrap_or(120.0),
        af_after_flip: rules.af_after_flip != Some(false),
        recentre: rules.recentre_every_min.filter(|_| t.centre_on_start).map(|m| (m * 60.0, rules.recentre_over_arcmin.unwrap_or(1.0))),
    };
    let id_of = |b: &Block, round: u32| if round <= 1 { format!("{}.{}.expose", t.id, b.id) } else { format!("{}.{}.expose#{round}", t.id, b.id) };
    let mut ids = Vec::new();
    if in_turn {
        // L R G B, L R G B: the night runner repeats the list `rounds` times; the ids follow it
        for round in 1..=rounds {
            for b in &blocks {
                ids.push(id_of(b, round));
            }
        }
        r.rounds = Some(rounds);
        r.steps = blocks.iter().map(|b| step_of(b, b.count, binned)).collect();
        // a resumed run: the night runner repeats one list, so what is already taken is carried by a flat list (one step per round and block)
        if ids.iter().any(|i| done.get(i).is_some_and(|n| *n > 0)) {
            // flat: one step per (round, block), each with what is left
            let mut steps = Vec::new();
            for round in 1..=rounds {
                for b in &blocks {
                    let taken = done.get(&id_of(b, round)).copied().unwrap_or(0);
                    let mut s = step_of(b, b.count.saturating_sub(taken).max(1), binned);
                    s.disabled = taken >= b.count;
                    steps.push(s);
                }
            }
            r.rounds = None;
            r.steps = steps;
        }
    } else {
        for b in &blocks {
            ids.push(id_of(b, 1));
        }
        r.steps = blocks
            .iter()
            .map(|b| {
                let all = b.count.saturating_mul(rounds);
                let taken = done.get(&id_of(b, 1)).copied().unwrap_or(0);
                let mut s = step_of(b, all.saturating_sub(taken).max(1), binned);
                s.disabled = taken >= all;
                s
            })
            .collect();
    }
    (r, ids)
}

fn unguided_then_of(form: &Form) -> &'static str {
    let v = form.rules.unguided_then.clone();
    plandoc::UNGUIDED_THEN.iter().copied().find(|x| Some(*x) == v.as_deref()).unwrap_or("continue")
}

/// The targets of a plan in order, for a night that began on the evening of `evening`. `zone` turns a local `HH:MM` into a moment. A target's end time
/// is the next target's start time when it has one (`at_next_start`), its own `at_local`, or the plan's, whichever is first.
pub fn target_runs(form: &Form, plan_name: &str, evening: (i64, i64, i64), zone: &dyn crate::plannight::Zone, plan_end: Option<f64>, done: &BTreeMap<String, u32>) -> Vec<TargetRun> {
    // a mosaic is its panels (ADR 0092): the same list the tree and the dry run read
    let form = &*crate::mosaic::expand(form);
    let on: Vec<&Target> = form.targets.iter().filter(|t| t.enabled && t.blocks.iter().any(|b| b.enabled)).collect();
    let at = |hhmm: &Option<String>| hhmm.as_deref().and_then(|h| crate::plannight::on_night(zone, evening, h)).map(|(u, _)| u);
    let start_of = |t: &Target| match t.start.rule.as_str() {
        "at_time" => at(&t.start.at_local).map_or(StartRule::Asap, StartRule::At),
        "when_up" => StartRule::WhenUp(t.start.above_deg.or(t.constraints.min_alt_deg).unwrap_or(0.0)),
        _ => StartRule::Asap,
    };
    on.iter()
        .enumerate()
        .map(|(k, t)| {
            // the next TARGET's start ends this one, not the next panel's
            let next_at = on[k + 1..].iter().find(|n| crate::mosaic::base_id(&n.id) != crate::mosaic::base_id(&t.id)).and_then(|n| match start_of(n) { StartRule::At(u) => Some(u), _ => None });
            let mut end: Option<f64> = plan_end;
            for c in [if t.end.at_next_start { next_at } else { None }, at(&t.end.at_local)].into_iter().flatten() {
                end = Some(end.map_or(c, |e| e.min(c)));
            }
            let (req, node_ids) = request_of(form, plan_name, t, end, done);
            let offset = t.framing.offset();
            let (ra_h, dec_deg) = offset.apply(t.object.ra_deg / 15.0, t.object.dec_deg);
            TargetRun {
                id: t.id.clone(),
                name: plandoc::shown(t, k + 1),
                panel: t.framing.panel.map(|p| crate::mosaic::PanelStatus { id: p.id().to_string(), label: p.label(), n: p.number, of: p.columns * p.rows, round: p.round, rounds: p.rounds }),
                object_id: t.object.id.clone(),
                offset,
                ra_h,
                dec_deg,
                start: start_of(t),
                min_alt_deg: t.start_altitude_deg(),
                centre: t.centre_on_start,
                angle_deg: t.framing.angle_deg,
                autofocus_at_start: t.autofocus.at_start,
                on_error: form.on_error_of(t),
                unguided_then: unguided_then_of(form),
                attempts: form.on_error_field(t, |o| o.attempts).unwrap_or(1),
                retry_delay_s: form.on_error_field(t, |o| o.retry_delay_s).unwrap_or(60.0),
                req,
                node_ids,
            }
        })
        .collect()
}

/// The evening a night began on, with no site: the civil date of the last local noon.
pub fn evening_of(now: f64, zone: &dyn crate::plannight::Zone) -> (i64, i64, i64) {
    let (y, m, d, h, ..) = skyctl_sky::time::civil_from_unix(now + zone.offset_s(now) as f64);
    if h >= 12 {
        (y, m, d)
    } else {
        let (y, m, d, ..) = skyctl_sky::time::civil_from_unix(now + zone.offset_s(now) as f64 - 86400.0);
        (y, m, d)
    }
}

// ------------------------------------------------------------------ the executor

/// How a run that was taken up again differs from a fresh one (`runresume.rs`).
#[derive(Clone, Debug, Default)]
pub struct ExecOpts {
    /// A resumed run: the cooler was brought back by the recovery prologue, not asked again.
    pub resumed: bool,
    /// Targets whose Go to, centre, rotator and focus are not repeated: the mount is where the run left it (a carry-on with nothing to move).
    pub skip_acquire: std::collections::BTreeSet<String>,
    /// The evening the night began on: with it an edit of the plan (`runedit.rs`) is read at each target's start. None: the targets are fixed.
    pub evening: Option<(i64, i64, i64)>,
    /// Targets that have frames or a node in the journal already (a resumed run): never replaced by an edit.
    pub begun: std::collections::BTreeSet<String>,
    /// The person ended the night (`runcontrol.rs`): no target is taken, only the plan's End runs. `false`: after an interruption, with
    /// nothing that moves the mount.
    pub end_now: Option<bool>,
    /// A mount fault nobody answered: the End sends only stops.
    pub mount_fault: bool,
    /// Mosaic panels that had reached their goal when the run started: not taken (ADR 0092).
    pub panels_done: std::collections::BTreeSet<String>,
    /// Cooling was switched off in the Start sheet: no cooler command at the start.
    pub cool_off: bool,
    /// The person said in Start that a parked mount is to be unparked: it is, just before the first Go to (unpark moves nothing).
    pub unpark: bool,
}

/// How a run ended.
struct Over {
    phase: &'static str,
    say: Say,
    /// The plan said `wait` for this failure (`on_error`): the run waits for a person, no End runs.
    policy_wait: bool,
}

struct X {
    st: AppState,
    night: std::sync::Arc<Night>,
    plan: PlanDoc,
    plan_end: Option<f64>,
    run_id: Option<String>,
    limits: PlanRequest,
    started: f64,
    targets_total: std::sync::atomic::AtomicU32,
    /// The revision of the plan the targets were last read from.
    seen_rev: Mutex<u64>,
    opts: ExecOpts,
    /// Targets of the list not to be taken: what a skip in a mosaic took with it.
    given_up: Mutex<std::collections::BTreeSet<String>>,
    /// The mount has been unparked (once: a person who parks it again is not overruled).
    unparked: std::sync::atomic::AtomicBool,
    /// The targets that ended with no frame, and why (`low`, `moon`, `window`, `other`): the run's last sentence names them.
    missed: Mutex<Vec<(String, &'static str)>>,
}

impl X {
    fn stopped(&self) -> bool {
        self.night.stop.load(Ordering::Relaxed)
    }

    /// The run's clock (a test puts it ahead instead of sleeping).
    fn now(&self) -> f64 {
        unix_now() + *self.night.clock_ahead_s.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn show(&self, state: &'static str, k: usize, t: Option<&TargetRun>, wait: Option<(&'static str, Option<f64>)>, m: Say) {
        let (message, message_key, message_params) = m.clone();
        *self.night.exec.lock().unwrap_or_else(|e| e.into_inner()) = Some(ExecStatus {
            run_id: self.run_id.clone(),
            plan_id: self.plan.id.clone(),
            plan_name: self.plan.name.clone(),
            state,
            pending: None,
            target_index: k as u32,
            targets_total: self.targets_total.load(Ordering::Relaxed),
            target_id: t.map(|t| t.id.clone()),
            target_name: t.map(|t| t.name.clone()),
            panel: t.and_then(|t| t.panel.clone()),
            waiting_for: wait.map(|w| w.0),
            waiting_until_unix: wait.and_then(|w| w.1),
            message: message.clone(),
            message_key: message_key.clone(),
            message_params: message_params.clone(),
            started_unix: self.started,
            ended_unix: None,
            revision: 0,
            locked_targets: vec![],
            undo_revision: None,
            unsafe_: None,
            unguided: None,
            paused_until: None,
            no_stars: None,
            hfr_rise: None,
            frames: vec![],
        });
        self.night.set(|p| (p.message, p.message_key, p.message_params) = (message, message_key, message_params));
    }

    /// The run's own limits: dawn and the plan's end time. (A target's low altitude is the target's, not the run's.)
    fn over(&self) -> Option<Over> {
        let (sun, _) = crate::night::sky_now(&self.st.engine.status_now());
        match crate::night::must_end(&self.limits, sun, None, self.now()) {
            Some(crate::night::EndWhy::Dawn { sun_deg }) => Some(Over { phase: "ended", say: say("night.plan_dawn", &[("sun", format!("{sun_deg:.1}"))]), policy_wait: false }),
            Some(_) => Some(Over { phase: "ended", say: say("night.plan_time", &[]), policy_wait: false }),
            None => None,
        }
    }

    /// Past the plan's flip limit a wait must not let the mount track on into its stop: tracking goes off (once), nothing moves.
    async fn guard_tracking(&self, off: &mut bool) {
        let st = self.st.engine.status_now();
        let limit = match self.plan.form.flip.after_min {
            l if l.is_finite() => l,
            _ => return,
        };
        if !*off && st.mount.as_ref().is_some_and(|m| m.tracking) && crate::night::minutes_to_meridian(&st).is_some_and(|m| m <= -limit) {
            *off = true;
            let r = self.st.engine.call(Command::MountTracking { enabled: Some(false), rate: None }).await;
            crate::nightrun::note(&self.night, "tracking_off_at_flip_limit", json!({"ok": r.is_ok()}));
        }
    }

    /// Waits for `ready` (looked at every second), looking at the Stop, the run's own end and the flip limit. Moves nothing.
    async fn wait(&self, k: usize, t: Option<&TargetRun>, why: &'static str, until: Option<f64>, m: Say, ready: impl Fn(&crate::status::Status, f64) -> bool) -> Result<(), Over> {
        self.show("waiting", k, t, Some((why, until)), m.clone());
        let mut off = false;
        let mut held = false;
        // a long wait does not leave the mount tracking into the night: tracking goes off (a stop; the Go to that follows turns it on again)
        if until.is_some_and(|u| u - self.now() > LONG_WAIT_S) {
            crate::runguide::stop(&self.st.engine, &self.night, "waiting").await;
        }
        if until.is_some_and(|u| u - self.now() > LONG_WAIT_S) && self.st.engine.status_now().mount.is_some_and(|m| m.tracking && m.park != Some(skyctl_core::ParkState::Parked)) {
            let r = self.st.engine.call(Command::MountTracking { enabled: Some(false), rate: None }).await;
            crate::nightrun::note(&self.night, "tracking_off_waiting", json!({"ok": r.is_ok()}));
        }
        loop {
            if self.stopped() {
                return Err(Over { phase: "stopped", say: say("night.plan_stopped", &[]), policy_wait: false });
            }
            let now = self.now();
            if let Some(o) = self.over() {
                return Err(o);
            }
            let go = ready(&self.st.engine.status_now(), now);
            match crate::runcontrol::cut(&self.night) {
                Some(Cut::Pause) => {
                    if !held {
                        held = true;
                        self.show("paused", k, t, None, Cut::Pause.say());
                    }
                    // a Resume after the time has come goes to the target at once
                    self.night.control.lock().unwrap_or_else(|e| e.into_inner()).hold = Some(Hold { moves: go && self.st.engine.status_now().mount.is_some(), at: None });
                }
                Some(c) => return Err(cut_over(c)),
                None => {
                    if held {
                        held = false;
                        self.night.control.lock().unwrap_or_else(|e| e.into_inner()).hold = None;
                        self.show("waiting", k, t, Some((why, until)), m.clone());
                    }
                    if go {
                        return Ok(());
                    }
                }
            }
            self.guard_tracking(&mut off).await;
            tokio::time::sleep(POLL).await;
        }
    }

    /// The pause between two steps of the executor (before or after a target's Go to): nothing moves; the next thing it does may.
    async fn hold(&self, k: usize, t: Option<&TargetRun>) -> Result<(), Over> {
        self.show("paused", k, t, None, Cut::Pause.say());
        let moves = self.st.engine.status_now().mount.is_some();
        self.night.control.lock().unwrap_or_else(|e| e.into_inner()).hold = Some(Hold { moves, at: None });
        let mut off = false;
        let r = loop {
            if self.stopped() {
                break Err(Over { phase: "stopped", say: say("night.plan_stopped", &[]), policy_wait: false });
            }
            if let Some(o) = self.over() {
                break Err(o);
            }
            match crate::runcontrol::cut(&self.night) {
                Some(Cut::Pause) => {}
                Some(Cut::End) => break Err(cut_over(Cut::End)),
                _ => break Ok(()),
            }
            self.guard_tracking(&mut off).await;
            tokio::time::sleep(POLL).await;
        };
        self.night.control.lock().unwrap_or_else(|e| e.into_inner()).hold = None;
        r
    }

    fn site(&self) -> Option<skyctl_sky::horizon::Site> {
        let s = self.st.engine.status_now();
        s.site.as_ref().filter(|x| x.latitude.is_finite() && x.longitude.is_finite()).map(|x| skyctl_sky::horizon::Site::new(x.latitude, x.longitude))
    }

    async fn rotate(&self, t: &TargetRun, angle: f64) {
        let engine = &self.st.engine;
        // a mosaic has one camera angle: between its panels the rotator stays (a frame turned half round covers the same sky)
        if t.panel.is_some() && engine.status_now().rotator.as_ref().is_some_and(|r| ((r.sky_pa_deg - angle + 90.0).rem_euclid(180.0) - 90.0).abs() < 0.5) {
            return;
        }
        if engine.status_now().rotator.is_none() {
            crate::nightrun::note(&self.night, "rotate_skipped", json!({"target": t.id, "why": "no_rotator"}));
            return;
        }
        let mid = crate::nightrun::motion_intent(&self.night, "rotator");
        let r = engine.call(Command::RotatorMove { to: None, by: None, sky: Some(angle) }).await;
        let mut ok = r.is_ok();
        if ok {
            let t0 = Instant::now();
            let mut saw = false;
            loop {
                if self.stopped() || crate::runcontrol::cut(&self.night).is_some() {
                    let _ = engine.call(Command::RotatorHalt).await;
                    ok = false;
                    break;
                }
                let moving = engine.status_now().rotator.as_ref().is_some_and(|r| r.moving);
                saw |= moving;
                if !moving && (saw || t0.elapsed() > Duration::from_secs(3)) {
                    break;
                }
                if t0.elapsed() > Duration::from_secs(180) {
                    ok = false;
                    break;
                }
                tokio::time::sleep(POLL).await;
            }
        }
        if let Some(id) = mid {
            if let Some(l) = self.night.log.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                l.motion_done(&id, "rotator", if ok { "done" } else { "failed" }, if ok { Some(angle) } else { None });
            }
        }
    }

    /// One target: wait, Go to and centre, rotate, focus, frames. `Ok`: the run goes on to the next target (`Some(why)`: given up, no frame taken in
    /// this call); `Err`: it is cut or the run ends.
    async fn target(&self, k: usize, t: &TargetRun) -> Result<Option<&'static str>, Over> {
        // a Stop, or what a person asked for: both end a move of the start of a target at once. What was seen is kept: a Resume that comes
        // while the move is being stopped must not make a cut-off Go to look like a failed one
        let asked: Mutex<Option<Cut>> = Mutex::new(None);
        let stop = || {
            let mut a = asked.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(c) = crate::runcontrol::cut(&self.night) {
                *a = Some(c);
            }
            self.stopped() || a.is_some()
        };
        let stopped = || match *asked.lock().unwrap_or_else(|e| e.into_inner()) {
            Some(c) if !self.stopped() => cut_over(c),
            _ => Over { phase: "stopped", say: say("night.plan_stopped", &[]), policy_wait: false },
        };
        // 1. its start time
        match &t.start {
            StartRule::At(u) if *u > self.now() => {
                let u = *u;
                let m = say("run.waiting_start_time", &[("target", t.name.clone())]);
                self.wait(k, Some(t), "start_time", Some(u), m, move |_, now| now >= u).await?;
            }
            _ => {}
        }
        // its lowest altitude, whatever the start rule: it is waited for and never imaged below it
        if let (Some(min), Some(site), false) = (t.min_alt_deg, self.site(), t.all_done()) {
            let (ra, dec) = (t.ra_h, t.dec_deg);
            let alt = move |x: f64| skyctl_sky::target::Target::fixed(ra, dec).sampler(site, x).altitude(x);
            let now = self.now();
            if alt(now) < min {
                let dawn = self.limits.end_when_sun_above_deg.unwrap_or(-12.0);
                // a target that does not get there while it is dark, before its end, is given up: it must not hold the others back
                let to = t.req.end_at_unix.unwrap_or(f64::MAX);
                let dark = move |x: f64| skyctl_sky::twilight::sun_altitude(site, x) <= dawn;
                let was_dark = dark(now);
                // a little above the limit, so that the mount's own altitude does not read under it at the first frame
                let up = move |x: f64| alt(x) >= min + UP_MARGIN_DEG;
                let Some(eta) = next_time(now, to, |x| up(x) && (dark(x) || !was_dark)) else {
                    let why = if now >= to { "window" } else { "low" };
                    crate::nightrun::note(&self.night, "target_skipped", json!({"target": t.id, "why": "never_up", "min_deg": min}));
                    self.show("skipped", k, Some(t), None, say("run.target_skipped_low", &[("target", t.name.clone()), ("alt", format!("{min:.0}"))]));
                    return Ok(Some(why));
                };
                let m = say("run.waiting_target_up", &[("target", t.name.clone()), ("alt", format!("{min:.0}")), ("time", crate::plannight::local_hhmm(&chrono::Local, eta))]);
                self.wait(k, Some(t), "target_up", Some(eta), m, move |_, now| up(now)).await?;
            }
        }
        if stop() {
            return Err(stopped());
        }
        // the Moon, the maximum altitude and the horizon: wait for them, or give the target up when they never open before the target's end
        if let (Some(site), false) = (self.site(), t.all_done()) {
            let now = self.now();
            let rules = t.req.run.clone();
            let horizon = self.night.horizon();
            if let Some(why) = crate::runtriggers::closed_now(&rules, &horizon, Some(site), now) {
                let end = t.req.end_at_unix.unwrap_or(now + 16.0 * 3600.0);
                let dawn = self.limits.end_when_sun_above_deg.unwrap_or(-12.0);
                // with a limit beyond the Moon's distance, the wait also holds until the target is over its lowest altitude
                let more = rules.moon_max_illumination_pct.is_some() || rules.moon_down_only || rules.max_alt_deg.is_some() || !horizon.is_empty();
                let min_alt = t.req.end_when_below_deg.filter(|_| more);
                let (ra, dec) = (t.ra_h, t.dec_deg);
                let open = move |x: f64| {
                    crate::runtriggers::closed_now(&rules, &horizon, Some(site), x).is_none() && min_alt.is_none_or(|m| skyctl_sky::target::Target::fixed(ra, dec).sampler(site, x).altitude(x) >= m)
                };
                let opens = next_time(now + 300.0, end, |x| skyctl_sky::twilight::sun_altitude(site, x) <= dawn && open(x));
                let num = |v: f64| format!("{v:.0}");
                let (name, moon_min) = (("target", t.name.clone()), ("min", num(t.req.run.moon_min_sep_deg.unwrap_or(0.0))));
                let max_pct = ("max", num(t.req.run.moon_max_illumination_pct.unwrap_or(0.0)));
                let max_alt = ("max", num(t.req.run.max_alt_deg.unwrap_or(0.0)));
                if opens.is_none() {
                    crate::nightrun::note(&self.night, "target_skipped", json!({"target": t.id, "why": why.word()}));
                    let m = match why {
                        crate::limits::Closed::MoonNear { .. } => say("run.target_skipped_moon", &[name, moon_min]),
                        crate::limits::Closed::MoonBright { .. } => say("run.target_skipped_moon_bright", &[name, max_pct]),
                        crate::limits::Closed::MoonUp => say("run.target_skipped_moon_up", &[name]),
                        crate::limits::Closed::High { .. } => say("run.target_skipped_high", &[name, max_alt]),
                        crate::limits::Closed::Horizon { .. } => say("run.target_skipped_horizon", &[name]),
                    };
                    self.show("skipped", k, Some(t), None, m);
                    return Ok(Some(if why.word().starts_with("moon") { "moon" } else { "other" }));
                }
                let (waiting_for, m) = match why {
                    crate::limits::Closed::MoonNear { .. } => ("moon", say("run.waiting_moon", &[name, moon_min])),
                    crate::limits::Closed::MoonBright { .. } => ("moon", say("run.waiting_moon_bright", &[name, max_pct])),
                    crate::limits::Closed::MoonUp => ("moon", say("run.waiting_moon_down", &[name])),
                    crate::limits::Closed::High { .. } => ("target_up", say("run.waiting_high", &[name, max_alt])),
                    crate::limits::Closed::Horizon { .. } => ("target_up", say("run.waiting_horizon", &[name])),
                };
                self.wait(k, Some(t), waiting_for, opens, m, move |_, now| now >= end || open(now)).await?;
                if stop() {
                    return Err(stopped());
                }
            }
        }
        // 2 to 4: a carry-on with nothing to move does not go to the target again
        if !self.opts.skip_acquire.contains(&t.id) {
            // 2. the Go to and the centre: the server's own, the Sun guard holds
            let has_mount = self.st.engine.status_now().mount.is_some();
            let parked = self.st.engine.status_now().mount.is_some_and(|m| m.park == Some(skyctl_core::ParkState::Parked));
            if parked && self.opts.unpark && !self.unparked.swap(true, Ordering::Relaxed) {
                let r = self.st.engine.call(Command::MountUnpark).await;
                crate::nightrun::note(&self.night, "unparked", json!({"ok": r.is_ok()}));
                if let Err(e) = r {
                    return Err(Over { phase: "failed", say: crate::night::plain(e), policy_wait: false });
                }
            }
            if has_mount {
                let node = format!("{}.acquire", t.id);
                crate::nightrun::node_begin(&self.night, &node);
                self.show("slewing", k, Some(t), None, say("run.slewing", &[("target", t.name.clone())]));
                let mid = crate::nightrun::motion_intent(&self.night, "goto");
                let r = crate::recentre::goto_and_wait(&self.st, &t.aim(), false, &stop).await;
                if stop() || r.is_err() {
                    let _ = self.st.engine.call(Command::MountStop).await;
                }
                crate::nightrun::motion_done(&self.night, mid, "goto", if r.is_ok() { "done" } else if stop() { "stopped" } else { "failed" });
                if stop() {
                    crate::nightrun::node_ended(&self.night, &node, None, "stopped");
                    return Err(stopped());
                }
                if let Err(e) = r {
                    crate::nightrun::node_ended(&self.night, &node, None, "failed");
                    // a refusal is a decision; a Go to that did not end in time is a mount that did not do what it was told
                    if crate::recentre::goto_timed_out(&e) {
                        crate::night::raise_mount_fault(&self.night, "goto_failed");
                    }
                    return Err(Over { phase: "failed", say: crate::night::plain(e), policy_wait: false });
                }
                if t.centre && !stop() && self.st.engine.status_now().solver.ready {
                    self.show("centring", k, Some(t), None, say("run.centring", &[("target", t.name.clone())]));
                    let exposure = t.req.steps.first().and_then(|s| s.exposure_s).unwrap_or(5.0).clamp(1.0, 30.0);
                    if let Err(e) = crate::recentre::run_for(&self.st, &t.aim(), false, exposure).await {
                        if stop() {
                            crate::nightrun::node_ended(&self.night, &node, None, "stopped");
                            return Err(stopped());
                        }
                        // the night goes on at the Go to's aim: a solve that failed must not cost the rest of it
                        crate::nightrun::note(&self.night, "centre_failed", json!({"target": t.id, "why": e}));
                        crate::frametags::set_level(&self.st.engine, &self.night, crate::frametags::POINTING_UNVERIFIED, true);
                    } else {
                        crate::frametags::set_level(&self.st.engine, &self.night, crate::frametags::POINTING_UNVERIFIED, false);
                    }
                    crate::runtriggers::centred(&self.night);
                }
                crate::nightrun::node_ended(&self.night, &node, None, "done");
            } else {
                crate::nightrun::note(&self.night, "slew_skipped", json!({"target": t.id, "why": "no_mount"}));
            }
            // 3. the rotator
            if let Some(a) = t.angle_deg {
                self.show("rotating", k, Some(t), None, say("run.rotating", &[("target", t.name.clone())]));
                if stop() {
                    return Err(stopped());
                }
                self.rotate(t, a).await;
                if stop() {
                    return Err(stopped());
                }
            }
            // 4. the autofocus at the start
            if t.autofocus_at_start && self.st.engine.status_now().focuser.is_some() {
                if stop() {
                    return Err(stopped());
                }
                self.show("focusing", k, Some(t), None, say("run.focusing", &[("target", t.name.clone())]));
                let mid = crate::nightrun::motion_intent(&self.night, "focuser");
                let r = crate::nightnodes::autofocus(&self.st, &self.night, &crate::nightnodes::AutofocusTrigger { every_frames: 1, every_min: None, on_filter_change: false, on_temp_c: None, span: None, points: None, exposure_s: None, then_finer: None }).await;
                crate::nightrun::motion_done(&self.night, mid, "focuser", match r { crate::nightnodes::Focused::Done => "done", crate::nightnodes::Focused::Stopped => "stopped", _ => "failed" });
                // a sweep halted with no Stop of the run was halted by a person's request: the start of the target is done again
                if matches!(r, crate::nightnodes::Focused::Stopped) && !self.stopped() && !stop() {
                    *asked.lock().unwrap_or_else(|e| e.into_inner()) = Some(Cut::Pause);
                }
                if stop() || matches!(r, crate::nightnodes::Focused::Stopped) {
                    return Err(stopped());
                }
            }

        }
        // guiding, after the centre and the focus (also when a run carries on: guide pulses only)
        if !t.all_done() && crate::runguide::wanted(&self.st.engine.status_now(), t.req.run.guide) {
            if stop() {
                return Err(stopped());
            }
            self.show("guiding", k, Some(t), None, say("run.guide_starting", &[]));
            crate::runguide::start(&self.st.engine, &self.night, false, &stop).await;
            if stop() {
                return Err(stopped());
            }
        }
        crate::runtriggers::guided_again(&self.night);
        // 5. the frames: the night runner's own
        if stop() {
            return Err(stopped());
        }
        if t.all_done() {
            return Ok(None);
        }
        *self.night.hfr_rule.lock().unwrap_or_else(|e| e.into_inner()) = t.req.run.hfr;
        self.show("imaging", k, Some(t), None, say("run.imaging", &[("target", t.name.clone())]));
        let flat = match crate::night::check(&t.req) {
            Ok(f) => f,
            Err(e) => return Err(Over { phase: "failed", say: crate::night::plain(e), policy_wait: false }),
        };
        *self.night.node_ids.lock().unwrap_or_else(|e| e.into_inner()) = t.node_ids.clone();
        *self.night.outcome.lock().unwrap_or_else(|e| e.into_inner()) = None;
        let frames: u32 = flat.list.iter().filter(|s| !s.disabled).map(|s| s.frames).sum();
        self.night.set(|p| {
            p.step = 0;
            p.steps_total = flat.list.len() as u32;
            p.rounds = flat.rounds;
            p.round = 1;
            p.frames_done = 0;
            p.frames_total = frames;
            p.flip = None;
            p.dither = None;
        });
        crate::night::run_plan(self.st.engine.clone(), self.night.clone(), t.req.clone(), flat, Some(crate::night::Reach { st: self.st.clone() })).await;
        let out = self.night.outcome.lock().unwrap_or_else(|e| e.into_inner()).take();
        let none = self.night.plan_status().is_some_and(|p| p.frames_done == 0);
        match out {
            Some(("done", _)) => Ok(None),
            Some(("skipped", _)) => Err(cut_over(Cut::Skip)),
            Some(("unguided", m)) => Err(Over { phase: "unguided", say: m, policy_wait: false }),
            Some(("person_end", _)) => Err(cut_over(Cut::End)),
            Some(("stopped", m)) => Err(Over { phase: "stopped", say: m, policy_wait: false }),
            Some(("failed", m)) => Err(Over { phase: "failed", say: m, policy_wait: false }),
            // the target's own limit: its altitude or its end time moves the run on; dawn and the plan's end time end it
            Some(("ended", m)) => {
                let why = match m.1.as_deref() {
                    Some("night.plan_low") => Some("low"),
                    Some("night.plan_moon" | "night.plan_moon_bright" | "night.plan_moon_up") => Some("moon"),
                    Some("night.plan_high" | "night.plan_horizon") => Some("other"),
                    _ => None,
                };
                if why.is_some() {
                    return Ok(why.filter(|_| none));
                }
                match self.over() {
                    Some(o) => Err(o),
                    None => Ok(none.then_some("window")),
                }
            }
            _ => Err(Over { phase: "failed", say: say("run.lost_track", &[]), policy_wait: false }),
        }
    }

    /// An edit of the running plan (`runedit.rs`) takes effect at the start of the next target: the targets from `k` on are read again from the plan
    /// when its revision changed. The ones before `k` and the begun ones are kept as they are (an edit never changes them).
    fn refresh(&self, cur: &mut Vec<TargetRun>, k: usize) {
        let Some(ev) = self.opts.evening else { return };
        let Some(mut p) = self.st.opts.plans.get(&self.plan.id) else { return };
        crate::mosaic::without(&mut p.form, &self.opts.panels_done);
        let mut seen = self.seen_rev.lock().unwrap_or_else(|e| e.into_inner());
        if p.rev == *seen {
            return;
        }
        *seen = p.rev;
        let z = chrono::Local;
        let fresh = target_runs(&p.form, &p.name, ev, &z, self.plan_end, &BTreeMap::new());
        let kept: Vec<String> = cur.iter().take(k).map(|t| t.id.clone()).collect();
        let same_prefix = fresh.iter().take(k).map(|t| t.id.clone()).collect::<Vec<_>>() == kept;
        if !same_prefix {
            log::warn!("the plan was edited under the run's feet (a target already visited moved): the run keeps the targets it has");
            return;
        }
        let old: BTreeMap<String, TargetRun> = cur.drain(..).map(|t| (t.id.clone(), t)).collect();
        for (i, f) in fresh.into_iter().enumerate() {
            let keep = i < k || self.opts.begun.contains(&f.id);
            match old.get(&f.id) {
                Some(o) if keep => cur.push(o.clone()),
                _ => cur.push(f),
            }
        }
        self.targets_total.store(cur.len() as u32, Ordering::Relaxed);
        crate::nightrun::note(&self.night, "edit_applied", json!({"rev": p.rev, "targets": cur.len()}));
    }

    /// A retry asks only for what the journal does not hold yet.
    fn take_off_done(&self, t: &mut TargetRun) {
        let Some(ev) = self.opts.evening else { return };
        let done = self.night.log.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|l| crate::runresume::done_counts(&l.state));
        let (Some(done), Some(mut p)) = (done, self.st.opts.plans.get(&self.plan.id)) else { return };
        crate::mosaic::without(&mut p.form, &self.opts.panels_done);
        if let Some(fresh) = target_runs(&p.form, &p.name, ev, &chrono::Local, self.plan_end, &done).into_iter().find(|f| f.id == t.id) {
            *t = fresh;
        }
    }

    /// The frames the journal holds for a target (0 with no journal).
    fn frames_of(&self, t: &TargetRun) -> u32 {
        let prefix = format!("{}.", t.id);
        self.night.log.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map_or(0, |l| l.state.frames.iter().filter(|(n, _)| n.starts_with(&prefix)).map(|(_, m)| m.values().sum::<u32>()).sum())
    }

    /// A target that is given up: remembered for the run's last sentence when it has no frame.
    fn missed(&self, t: &TargetRun, why: &'static str) {
        if self.frames_of(t) == 0 && !self.opts.begun.contains(&t.id) {
            self.missed.lock().unwrap_or_else(|e| e.into_inner()).push((t.name.clone(), why));
        }
    }

    /// The last sentence of a run that went through its targets: never "done" for a target that has no frame without saying so.
    fn done_say(&self, targets: usize) -> Say {
        let missed = self.missed.lock().unwrap_or_else(|e| e.into_inner());
        match missed.as_slice() {
            [] => say("run.done", &[("targets", targets.to_string())]),
            [(name, why)] => {
                let key = match *why {
                    "low" => "run.done_skipped_low",
                    "moon" => "run.done_skipped_moon",
                    "window" => "run.done_skipped_window",
                    _ => "run.done_skipped_other",
                };
                say(key, &[("target", name.clone()), ("done", targets.saturating_sub(1).to_string()), ("targets", targets.to_string())])
            }
            many => say("run.done_skipped_many", &[("names", many.iter().map(|m| m.0.as_str()).collect::<Vec<_>>().join(", ")), ("done", targets.saturating_sub(many.len()).to_string()), ("targets", targets.to_string())]),
        }
    }

    /// Says a target was skipped. In a mosaic what goes with it is given up too: a skip of the target takes all its panels that are left, a skip of
    /// the panel the later rounds on it (`round_each`).
    fn skipped(&self, k: usize, t: &TargetRun, rest: &[TargetRun]) {
        self.missed(t, "other");
        let panel_only = std::mem::take(&mut self.night.control.lock().unwrap_or_else(|e| e.into_inner()).skip_panel);
        let same = |x: &&TargetRun| {
            t.panel.is_some()
                && crate::mosaic::base_id(&x.id) == crate::mosaic::base_id(&t.id)
                && (!panel_only || crate::mosaic::panel_of(&x.id) == crate::mosaic::panel_of(&t.id))
        };
        // written as asked for, so that a resumed run leaves them out too
        for x in rest.iter().filter(same) {
            crate::nightrun::note(&self.night, "skip_requested", json!({"target": x.id, "by": "person"}));
            self.given_up.lock().unwrap_or_else(|e| e.into_inner()).insert(x.id.clone());
        }
        crate::nightrun::note(&self.night, "target_skipped", json!({"target": t.id, "by": "person"}));
        self.show("skipped", k, Some(t), None, say("run.target_skipped_by_person", &[("target", t.name.clone())]));
        self.night.control.lock().unwrap_or_else(|e| e.into_inner()).skip = None;
    }

    async fn all(&self, mut targets: Vec<TargetRun>) -> Over {
        let form = &self.plan.form;
        // the plan's start time: nothing is cooled or moved until a quarter of an hour before it
        let start_at = self.opts.evening.zip(form.start.at_local.as_deref()).and_then(|(e, h)| crate::plannight::on_night(&chrono::Local, e, h)).map(|(u, _)| u);
        const COOL_AHEAD_S: f64 = 900.0;
        let cool = if self.opts.resumed || self.opts.cool_off { None } else { cool_target(&form.start.cool, self.st.engine.status_now().camera.as_ref().map(|c| &c.cooler)) };
        if let Some(at) = start_at.filter(|at| *at > self.now()) {
            let m = say("run.waiting_plan_start", &[("time", crate::plannight::local_hhmm(&chrono::Local, at))]);
            if at - self.now() > COOL_AHEAD_S && cool.is_some() {
                let early = at - COOL_AHEAD_S;
                if let Err(o) = self.wait(0, None, "plan_start", Some(at), m.clone(), move |_, now| now >= early).await {
                    return o;
                }
            }
        }
        // a cooled camera is cooled at the start, unless the plan or the Start sheet says not to
        if let Some(c) = cool {
            self.show("cooling", 0, None, None, say("run.cooling", &[("target_c", format!("{c:.0}"))]));
            let r = self.st.engine.call(Command::SetCooler { req: skyctl_core::CoolerRequest { on: Some(true), target_c: Some(c), fan: None, heater: None } }).await;
            crate::nightrun::note(&self.night, "cooler", json!({"target_c": c, "ok": r.is_ok()}));
        }
        if let Some(at) = start_at.filter(|at| *at > self.now()) {
            let m = say("run.waiting_plan_start", &[("time", crate::plannight::local_hhmm(&chrono::Local, at))]);
            if let Err(o) = self.wait(0, None, "plan_start", Some(at), m, move |_, now| now >= at).await {
                return o;
            }
        }
        // the dark: nothing moves while the Sun is up
        if let Some(site) = self.site() {
            let limit = form.start.when_sun_below_deg;
            if skyctl_sky::twilight::sun_altitude(site, self.now()) > limit {
                let m = say("run.waiting_dark", &[("sun", format!("{limit:.0}"))]);
                let dark = next_time(self.now(), f64::MAX, |x| skyctl_sky::twilight::sun_altitude(site, x) <= limit);
                if let Err(o) = self.wait(0, None, "dark", dark, m, move |_, now| skyctl_sky::twilight::sun_altitude(site, now) <= limit).await {
                    return o;
                }
            }
        }
        // the cover (with its light off) opens once it is dark, before the first target
        if form.rules.cover_open && !self.opts.resumed {
            let nodes = cover_nodes(&self.st.engine.status_now(), true);
            if let Err(m) = crate::nightnodes::run_nodes(&self.st.engine, &self.night, &nodes, "start").await {
                return Over { phase: if self.stopped() { "stopped" } else { "failed" }, say: m, policy_wait: false };
            }
        }
        let (mut k, mut tries, mut tried_of) = (0, 0u32, usize::MAX);
        loop {
            if tried_of != k {
                (tried_of, tries) = (k, 0);
            }
            if self.stopped() {
                return Over { phase: "stopped", say: say("night.plan_stopped", &[]), policy_wait: false };
            }
            if let Some(o) = self.over() {
                return o;
            }
            match crate::runcontrol::cut(&self.night) {
                Some(Cut::End) => return cut_over(Cut::End),
                Some(Cut::Pause) if k < targets.len() => {
                    if let Err(o) = self.hold(k + 1, None).await {
                        return o;
                    }
                    continue;
                }
                _ => {}
            }
            // entering a target: an edit is read now, and the target in hand is the one an edit may not touch from here on
            let t = {
                let _gate = self.night.edit_gate.lock().unwrap_or_else(|e| e.into_inner());
                self.refresh(&mut targets, k);
                if k >= targets.len() {
                    break;
                }
                if let Some(e) = self.night.exec.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                    e.target_index = k as u32 + 1;
                    e.target_id = Some(targets[k].id.clone());
                    e.target_name = Some(targets[k].name.clone());
                    e.panel = targets[k].panel.clone();
                    e.targets_total = targets.len() as u32;
                }
                targets[k].clone()
            };
            // a target that has all its frames (a run taken up again) is not visited at all
            if !t.all_done() && !self.given_up.lock().unwrap_or_else(|e| e.into_inner()).contains(&t.id) {
                let outcome = self.target(k + 1, &t).await;
                if let Ok(Some(why)) = outcome {
                    self.missed(&t, why);
                }
                if let Err(mut o) = outcome {
                    if o.phase == "paused" && !self.stopped() {
                        // the start of the target was cut off: it is done again after the Resume (a skip or an end takes over there)
                        if let Err(o) = self.hold(k + 1, Some(&t)).await {
                            return o;
                        }
                        continue;
                    }
                    if o.phase == "skipped" && !self.stopped() {
                        self.skipped(k + 1, &t, &targets[k + 1..]);
                        k += 1;
                        continue;
                    }
                    // unguided for too long: the plan's choice (only `wait` and `skip_target` ever get here)
                    if o.phase == "unguided" && !self.stopped() {
                        crate::runguide::stop(&self.st.engine, &self.night, "unguided").await;
                        crate::nightrun::note(&self.night, "unguided_limit", json!({"target": t.id, "then": t.unguided_then}));
                        if t.unguided_then == "skip_target" {
                            crate::nightrun::note(&self.night, "target_skipped", json!({"target": t.id, "why": "unguided"}));
                            self.missed(&t, "other");
                            self.show("skipped", k + 1, Some(&t), None, say("run.target_skipped", &[("target", t.name.clone())]));
                            k += 1;
                            continue;
                        }
                        o.phase = "failed";
                        o.policy_wait = true;
                        *self.night.policy_wait.lock().unwrap_or_else(|e| e.into_inner()) = Some(t.name.clone());
                        return o;
                    }
                    // the plan's policy for a failed target (`on_error.then`): the default ends the night; `skip_target` gives this target up and
                    // goes on; `wait` stops and waits for a person. A mount fault and a Stop are never resolved away.
                    let faulted = self.night.mount_fault.lock().unwrap_or_else(|e| e.into_inner()).is_some();
                    if o.phase == "failed" && !faulted && !self.stopped() && tries + 1 < t.attempts {
                        tries += 1;
                        crate::nightrun::note(&self.night, "retry_scheduled", json!({"target": t.id, "attempt": tries + 1, "of": t.attempts, "reason": o.say.0}));
                        let due = self.now() + t.retry_delay_s;
                        let m = say("run.waiting_retry", &[("target", t.name.clone()), ("attempt", (tries + 1).to_string()), ("attempts", t.attempts.to_string())]);
                        if let Err(o) = self.wait(k + 1, Some(&t), "retry", Some(due), m, move |_, now| now >= due).await {
                            return o;
                        }
                        self.take_off_done(&mut targets[k]);
                        continue;
                    }
                    if o.phase == "failed" && !faulted && !self.stopped() {
                        crate::nightrun::note(&self.night, "target_failed", json!({"target": t.id, "then": t.on_error, "reason": o.say.0}));
                        match t.on_error {
                            "skip_target" => {
                                self.missed(&t, "other");
                                crate::nightrun::note(&self.night, "target_skipped", json!({"target": t.id}));
                                self.show("skipped", k + 1, Some(&t), None, say("run.target_skipped", &[("target", t.name.clone())]));
                                k += 1;
                                continue;
                            }
                            "wait" => {
                                o.policy_wait = true;
                                *self.night.policy_wait.lock().unwrap_or_else(|e| e.into_inner()) = Some(t.name.clone());
                            }
                            _ => {}
                        }
                    }
                    return o;
                }
            }
            // a skip asked during the last frame of the target: there is nothing left of it to give up, but it is said
            if crate::runcontrol::cut(&self.night) == Some(Cut::Skip) {
                self.skipped(k + 1, &t, &targets[k + 1..]);
            }
            k += 1;
        }
        Over { phase: "done", say: self.done_say(targets.len()), policy_wait: false }
    }
}

/// A target is taken up this far above its lowest altitude.
const UP_MARGIN_DEG: f64 = 0.2;

/// The temperature a cooled camera is cooled to when neither the plan nor the camera has one.
pub const DEFAULT_COOL_C: f64 = -10.0;

/// What Start cools the camera to: the plan's target, else the camera's last one, else [`DEFAULT_COOL_C`], inside the camera's range; nothing when the
/// plan says not to cool. A camera with no cooler is told only what the plan names.
pub fn cool_target(plan: &plandoc::Cool, camera: Option<&crate::status::CoolerView>) -> Option<f64> {
    if plan.off {
        return None;
    }
    let Some(c) = camera.filter(|c| c.available) else { return plan.target_c };
    let t = plan.target_c.or(c.target_c).unwrap_or(DEFAULT_COOL_C);
    Some(t.max(c.target_min_c.unwrap_or(t)).min(c.target_max_c.unwrap_or(t)))
}

/// Waits longer than this switch tracking off.
const LONG_WAIT_S: f64 = 300.0;

/// The first moment at or after `from` (looked at every five minutes, up to 24 hours) that `ok` holds.
fn next_time(from: f64, to: f64, ok: impl Fn(f64) -> bool) -> Option<f64> {
    (0..=288).map(|k| from + f64::from(k) * 300.0).take_while(|x| *x <= to.min(from + 86400.0)).find(|x| ok(*x))
}

/// Runs a started plan to its end. Never panics the server; always leaves the plan's lock cleared and the journal finished.
pub async fn execute(st: AppState, plan: PlanDoc, run_id: Option<String>, targets: Vec<TargetRun>, plan_end: Option<f64>, opts: ExecOpts) {
    let night = st.opts.night.clone();
    let mut limits = blank_request();
    limits.end_when_sun_above_deg = Some(plan.form.end.when_sun_above_deg);
    limits.end_at_unix = plan_end;
    let x = X { st: st.clone(), night: night.clone(), plan: plan.clone(), plan_end, run_id: run_id.clone(), limits, started: unix_now(), targets_total: std::sync::atomic::AtomicU32::new(targets.len() as u32), seen_rev: Mutex::new(plan.rev), opts, given_up: Default::default(), unparked: Default::default(), missed: Default::default() };
    let _ = crate::night::take_mount_fault(&night);
    crate::runedit::set_edit_info(&night, run_id.as_deref(), plan.rev);
    x.show("starting", 0, None, None, say("night.plan_starting", &[]));
    *night.camera_wait.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *night.policy_wait.lock().unwrap_or_else(|e| e.into_inner()) = None;
    crate::runtriggers::reset(&night);
    *night.hfr_rule.lock().unwrap_or_else(|e| e.into_inner()) = None;
    crate::frametags::clear(&st.engine);
    let watch = crate::mountwatch::spawn(st.engine.clone(), night.clone());
    let stall_watch = crate::stallwatch::spawn(st.engine.clone(), night.clone());
    let over = match x.opts.end_now {
        Some(_) => cut_over(Cut::End),
        None => x.all(targets).await,
    };
    watch.abort();
    stall_watch.abort();
    crate::frametags::clear(&st.engine);
    // the guider the run started ends with the run (a stop, never a move)
    if night.guided_by_run.swap(false, Ordering::Relaxed) {
        crate::runguide::stop(&st.engine, &night, "run_over").await;
    }
    // the plan's own end: the cooler, the cover, then the mount. It runs when the run ended by itself and when an error ended it (question 7), with
    // only stops for the mount after a mount fault (question 3); never after a Stop by the person
    let mut over = over;
    let fault = crate::night::take_mount_fault(&night).or(x.opts.mount_fault.then_some("mount_fault"));
    // the person's End of the night: a normal ending, with the plan's End
    let by_person = over.phase == "person_end";
    if by_person {
        over = Over { phase: "ended", say: Cut::End.say(), policy_wait: false };
    }
    // a fault that asked the run to stop (an unconfirmed stop, a position that cannot be trusted) is not a Stop by the person: it is an error that ends
    // the night, and the mount-fault rule applies
    if over.phase == "stopped" && fault.is_some() {
        over = Over { phase: "failed", say: say("run.end_mount_fault", &[("why", fault.unwrap_or("mount_fault").to_string())]), policy_wait: false };
    }
    // a camera stuck in its driver for two minutes (question 10): the run waits; nothing is moved and no End runs (a person looks at the camera first)
    let stalled = night.camera_wait.lock().unwrap_or_else(|e| e.into_inner()).take().filter(|_| over.phase == "stopped" && fault.is_none());
    if let Some(secs) = stalled {
        over = Over { phase: "failed", say: say("run.recovery.camera_stalled", &[("seconds", secs.to_string())]), policy_wait: false };
    }
    // the plan said `wait` for a failed target: like the camera wait, nothing is moved and no End runs
    let policy = night.policy_wait.lock().unwrap_or_else(|e| e.into_inner()).take().filter(|_| over.policy_wait && over.phase == "failed" && fault.is_none() && stalled.is_none());
    if matches!(over.phase, "done" | "ended" | "failed") && stalled.is_none() && policy.is_none() {
        x.show("finishing", x.targets_total.load(Ordering::Relaxed) as usize, None, None, say("run.finishing", &[]));
        let mut req = blank_request();
        req.cooler_off = plan.form.end.cooler_off && plan.form.end.warm_min.is_none();
        req.warm_min = plan.form.end.warm_min;
        req.then = Some(plan.form.end.then.clone());
        // the cover closes with the End, except after an interruption nobody answered (its arm is a move)
        if plan.form.rules.cover_close && x.opts.end_now != Some(false) {
            req.end_nodes = cover_nodes(&st.engine.status_now(), false);
        }
        // ended after an interruption with nobody asked just now: nothing moves (ADR 0080), tracking goes off
        if x.opts.end_now == Some(false) && matches!(plan.form.end.then.as_str(), "home" | "park") {
            crate::nightrun::note(&night, "end_skipped", json!({"step": plan.form.end.then, "why": "after_interruption"}));
            req.then = Some("tracking_off".into());
        }
        let why = match (over.phase, fault) {
            ("failed", Some(w)) => crate::night::End::MountFault(w),
            (_, Some(w)) if by_person => crate::night::End::MountFault(w),
            ("failed", None) => crate::night::End::Failed,
            _ => crate::night::End::Normal,
        };
        let normal = !matches!(why, crate::night::End::Failed);
        if normal && x.opts.end_now != Some(false) {
            let clock = || x.now();
            crate::runend::flats(&st, &night, &plan.form, matches!(why, crate::night::End::Normal), &clock).await;
        }
        crate::night::end_area(&st.engine, &night, &req, why).await;
        if plan.form.end.power_off && matches!(why, crate::night::End::Normal) && x.opts.end_now != Some(false) && !night.stop.load(Ordering::Relaxed) {
            if night.remote_hand.load(Ordering::Relaxed) {
                crate::nightrun::note(&night, "power_off_skipped", json!({"why": "remote_page"}));
            } else {
                crate::runend::power_off(&st, &night, &plan.form.end.then).await;
            }
        }
        if let crate::night::End::MountFault(w) = why {
            // a person must look: the message names the fault and says what was not done
            over.say = say("run.end_mount_fault", &[("why", w.to_string())]);
        }
    }
    night.hold.store(false, Ordering::Relaxed);
    crate::runcontrol::clear(&night);
    let (message, message_key, message_params) = over.say.clone();
    night.set(|p| {
        p.phase = over.phase;
        p.ended_unix = Some(unix_now());
        p.message = message.clone();
        p.message_key = message_key.clone();
        p.message_params = message_params.clone();
    });
    if let Some(e) = night.exec.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        e.state = over.phase;
        e.ended_unix = Some(unix_now());
        e.waiting_for = None;
        e.waiting_until_unix = None;
        e.message = message;
        e.message_key = message_key;
        e.message_params = message_params;
    }
    night.node_ids.lock().unwrap_or_else(|e| e.into_inner()).clear();
    // after a mount fault the run does not end: it waits for a person (error-handling.md, question 3). The journal says what the End did not do, the run
    // stays active so that Resume finds it, and the status says it waits. No journal: the run just ends, as it did.
    let waits = match (fault, &run_id) {
        (Some(w), Some(_)) if over.phase == "failed" => {
            let not_done: Vec<&str> = match plan.form.end.then.as_str() { t @ ("home" | "park") => vec![t], _ => vec![] };
            crate::nightrun::wait_for_resume(&night, &["mount_fault", w], &not_done).then(|| (w, not_done))
        }
        _ => None,
    };
    // the camera wait: nothing to move, nothing skipped
    let stall_waits = match (stalled, &run_id) {
        (Some(secs), Some(_)) => crate::nightrun::wait_for_resume(&night, &["camera_stalled"], &[]).then_some(secs),
        _ => None,
    };
    let policy_waits = match (&policy, &run_id) {
        (Some(name), Some(_)) => crate::nightrun::wait_for_resume(&night, &["on_error_wait"], &[]).then(|| name.clone()),
        _ => None,
    };
    let waited = waits.is_some() || stall_waits.is_some() || policy_waits.is_some();
    match waits {
        Some((w, not_done)) => {
            let mut will_move = vec!["mount_must_move".to_string()];
            will_move.extend(not_done.iter().map(|s| format!("end_{s}_not_done")));
            *night.recovery.lock().unwrap_or_else(|e| e.into_inner()) = Some(crate::runcheck::fault_wait_view(run_id.as_deref().unwrap_or(""), w, will_move));
            if let Some(e) = night.exec.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                e.state = "waiting";
                e.waiting_for = Some("resume");
            }
        }
        None if policy_waits.is_some() => {
            *night.recovery.lock().unwrap_or_else(|e| e.into_inner()) = Some(crate::runcheck::policy_wait_view(run_id.as_deref().unwrap_or(""), policy_waits.as_deref().unwrap_or("")));
            if let Some(e) = night.exec.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                e.state = "waiting";
                e.waiting_for = Some("resume");
            }
        }
        None if stall_waits.is_some() => {
            *night.recovery.lock().unwrap_or_else(|e| e.into_inner()) = Some(crate::runcheck::stall_wait_view(run_id.as_deref().unwrap_or(""), stall_waits.unwrap_or(0)));
            if let Some(e) = night.exec.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                e.state = "waiting";
                e.waiting_for = Some("resume");
            }
        }
        None => crate::nightrun::finish(&night),
    }
    // a run that waits, or that an error ended by itself, is not left tracking for ever: tracking goes off at the flip limit (question 6)
    if over.phase == "failed" {
        crate::trackguard::after_failure(&st, plan.form.flip.after_min, run_id.clone().filter(|_| waited));
    }
    if let Some(r) = &run_id {
        st.opts.plans.clear_running(&plan.id, r);
    }
    st.opts.plans.clear_running(&plan.id, &format!("pending:{}", plan.id));
}

/// The cover's steps: the panel light off, then the cover open (at the start) or closed (at the end). Nothing without a connected cover.
pub(crate) fn cover_nodes(st: &crate::status::Status, open: bool) -> Vec<crate::nightnodes::NodeAction> {
    use crate::nightnodes::NodeAction;
    let Some(c) = st.flat_cover.as_ref() else { return vec![] };
    let mut v = Vec::new();
    if c.has_light {
        v.push(NodeAction::PanelLight { on: false, brightness: None });
    }
    v.push(if open { NodeAction::CoverOpen } else { NodeAction::CoverClose });
    v
}

/// How a target or the run ends when a person asked for it.
fn cut_over(c: Cut) -> Over {
    Over { phase: c.phase(), say: c.say(), policy_wait: false }
}

// ------------------------------------------------------------------ the route

#[derive(Deserialize, schemars::JsonSchema)]
pub struct StartBody {
    /// The plan's id (`GET /api/plans`).
    pub plan_id: String,
    /// The evening the night began on (`YYYY-MM-DD`); left out: the plan's own, or the night in progress.
    pub night: Option<String>,
    /// What the box may do by itself if the night is interrupted and nobody answers: `wait_for_me` (the default: nothing that moves the mount, the
    /// rotator or a cover) or `go_back_to_the_plan` (the recovery chain of unattended-nights.md, inside its hard limits). Kept in the journal.
    pub preauth: Option<String>,
    /// The person has read that the mount is parked and will be unparked (just before the first Go to; unparking moves nothing, the Go to does).
    /// Left out or false: a parked mount refuses Start.
    #[serde(default)]
    pub unpark: bool,
    /// `false`: the camera's cooler is left as it is (the Start sheet's switch). Left out: cooled when the plan says so (the default for a cooled camera).
    #[serde(default)]
    pub cool: Option<bool>,
}

fn refuse(status: StatusCode, key: &str, params: &[(&str, String)]) -> Response {
    (status, Json(error_body(&crate::msg::keyed(key, params)))).into_response()
}

/// `POST /api/run`: starts the plan's run (tag `moves`: it Goes to, rotates, focuses and parks; the caller asks first). Answers at once with
/// `{run_id, plan_id, targets, frames}`; the progress is `status.plan_run` and `status.filter_plan`. `409` while a run, a night plan or a
/// recording is on, and for a plan that is already being run.
pub async fn start(State(st): State<AppState>, bound: Option<axum::extract::Extension<crate::access_http::BoundKey>>, Json(body): Json<StartBody>) -> Response {
    let night = st.opts.night.clone();
    let preauth = match body.preauth.as_deref() {
        None | Some("wait_for_me") => "wait_for_me",
        Some("go_back_to_the_plan") => "go_back_to_the_plan",
        Some(_) => return refuse(StatusCode::BAD_REQUEST, "error.run.bad_preauth", &[]),
    };
    let Some(plan) = st.opts.plans.get(&body.plan_id) else { return refuse(StatusCode::NOT_FOUND, "error.plan.no_such_plan", &[]) };
    if body.night.as_deref().is_some_and(|n| !plandoc::valid_night(n)) {
        return refuse(StatusCode::BAD_REQUEST, "error.plan.bad_night", &[]);
    }
    let status = st.engine.status_now();
    let camera_issues = status.camera.as_ref().map(|c| plandoc::check_exposure(&plan.form, c)).unwrap_or_default();
    if let Some(i) = plandoc::check(&plan.form).into_iter().chain(camera_issues).find(|i| i.blocking) {
        return (StatusCode::BAD_REQUEST, Json(error_body(&i.text))).into_response();
    }
    if status.camera.is_none() {
        return refuse(StatusCode::BAD_REQUEST, "error.run.needs_camera", &[]);
    }
    if status.mount.as_ref().is_some_and(|m| m.alt_az == Some(true)) {
        return refuse(StatusCode::CONFLICT, "error.alt_az_field_rotation", &[]);
    }
    if !body.unpark && status.mount.as_ref().is_some_and(|m| m.park == Some(skyctl_core::ParkState::Parked)) {
        return refuse(StatusCode::CONFLICT, "error.run.mount_parked", &[]);
    }
    let z = chrono::Local;
    let now = unix_now();
    let site = status.site.as_ref().filter(|x| x.latitude.is_finite() && x.longitude.is_finite()).map(|x| skyctl_sky::horizon::Site::new(x.latitude, x.longitude));
    let evening = match (site, body.night.as_deref().or(plan.night.as_deref())) {
        (Some(s), n) => crate::plannight::night_of(s, n, now, &z).evening,
        (None, _) => evening_of(now, &z),
    };
    let plan_end = plan.form.end.at_local.as_deref().and_then(|h| crate::plannight::on_night(&z, evening, h)).map(|(u, _)| u);
    // a mosaic panel that has its goal is not taken again (ADR 0092)
    let mut plan = plan;
    let panels_done = crate::progress::reached_panels(&st, &plan.form).await;
    crate::mosaic::without(&mut plan.form, &panels_done);
    let targets = target_runs(&plan.form, &plan.name, evening, &z, plan_end, &BTreeMap::new());
    if targets.is_empty() {
        return refuse(StatusCode::BAD_REQUEST, "error.run.nothing_to_run", &[]);
    }
    // every target's night plan request is checked now, as a plan of its own would be: a refusal names the target
    for t in &targets {
        if let Err(e) = crate::night::check(&t.req).and_then(|_| crate::nightnodes::refuse_for(&t.req, &status)) {
            return refuse(StatusCode::BAD_REQUEST, "error.run.target_refused", &[("target", t.name.clone()), ("why", e)]);
        }
    }
    if status.capture.state != "idle" {
        return refuse(StatusCode::CONFLICT, "error.a_recording_is_running", &[]);
    }
    if status.camera.as_ref().is_some_and(|c| c.cooler.warmup.is_some()) {
        return refuse(StatusCode::CONFLICT, "error.cooler_warming_up", &[]);
    }
    if let Some(r) = st.opts.plans.running_run(&plan.id) {
        return refuse(StatusCode::CONFLICT, "error.plan.running", &[("run_id", r)]);
    }
    // from here to the spawn nothing waits: two starts cannot both pass
    if night.plan_status().is_some_and(|p| p.phase == "running") {
        return refuse(StatusCode::CONFLICT, "error.night.plan_running", &[]);
    }
    let frames: u32 = targets.iter().flat_map(|t| t.req.steps.iter().filter(|s| !s.disabled).map(|s| s.frames * if t.req.rounds.is_some() { t.req.rounds.unwrap_or(1) } else { 1 })).sum();
    let doc = crate::plancompile::compile(&plan.form, &plan.name, plan.rev);
    let mut started = Map::new();
    started.insert("kind".into(), json!("plan_run"));
    started.insert("plan_id".into(), json!(plan.id));
    started.insert("plan_rev".into(), json!(plan.rev));
    if let Some(t) = plan_end {
        started.insert("night_ends_unix".into(), json!(t));
    }
    started.insert("had_mount".into(), json!(status.mount.is_some()));
    started.insert("had_rotator".into(), json!(status.rotator.is_some()));
    started.insert("flip_after_min".into(), json!(plan.form.flip.after_min));
    started.insert("evening".into(), json!([evening.0, evening.1, evening.2]));
    started.insert("preauth".into(), json!(preauth));
    if body.unpark {
        started.insert("unpark".into(), json!(true));
    }
    if !panels_done.is_empty() {
        started.insert("panels_done".into(), json!(panels_done));
    }
    if body.cool == Some(false) {
        started.insert("cool".into(), json!(false));
    }
    if bound.is_some() {
        started.insert("remote_start".into(), json!(true));
    }
    let run_id = crate::nightrun::begin_run(&night, &doc, started);
    let lock_id = run_id.clone().unwrap_or_else(|| format!("pending:{}", plan.id));
    if let Err(e) = st.opts.plans.set_running(&plan.id, &lock_id) {
        // the plan has a run already: the journal just started is ended again
        crate::nightrun::finish_as(&night, "ended", "not_started");
        return match e {
            crate::planstore::StoreError::Running(r) => refuse(StatusCode::CONFLICT, "error.plan.running", &[("run_id", r)]),
            _ => refuse(StatusCode::NOT_FOUND, "error.plan.no_such_plan", &[]),
        };
    }
    let (message, message_key, message_params) = say("night.plan_starting", &[]);
    night.stop.store(false, Ordering::Relaxed);
    night.remote_hand.store(bound.is_some(), Ordering::Relaxed);
    crate::runcontrol::clear(&night);
    night.hold.store(true, Ordering::Relaxed);
    *night.outcome.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *night.carried_on.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *night.plan.lock().unwrap_or_else(|e| e.into_inner()) = Some(PlanStatus { phase: "running", message, message_key, message_params, step: 0, steps_total: 0, round: 1, rounds: 1, filter: None, frames_done: 0, frames_total: frames, started_unix: now, ended_unix: None, ends_at_unix: plan_end, flip: None, dither: None, nodes: Default::default() });
    let out = json!({ "run_id": run_id, "plan_id": plan.id, "targets": targets.len(), "frames": frames });
    crate::bgtasks::spawn(&st.opts.night, execute(st.clone(), plan, run_id, targets, plan_end, ExecOpts { evening: Some(evening), unpark: body.unpark, cool_off: body.cool == Some(false), panels_done, ..ExecOpts::default() }));
    Json(out).into_response()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::plandoc::tests::sample_form;
    use crate::plannight::FixedZone;

    fn done(pairs: &[(&str, u32)]) -> BTreeMap<String, u32> {
        pairs.iter().map(|(k, v)| (k.to_string(), *v)).collect()
    }

    #[test]
    fn a_target_becomes_a_night_plan_request_with_the_ids_of_its_steps() {
        let f = sample_form(2);
        let runs = target_runs(&f, "Plan", (2026, 12, 21), &FixedZone(0), None, &BTreeMap::new());
        assert!(!runs.is_empty());
        for t in &runs {
            assert_eq!(t.node_ids.len(), t.req.steps.len() * t.req.rounds.unwrap_or(1) as usize, "one id per flat step: {t:?}");
            let mut ids = t.node_ids.clone();
            ids.sort();
            ids.dedup();
            assert_eq!(ids.len(), t.node_ids.len(), "ids are unique");
            assert!(t.req.object_id.is_some() && t.req.flip_after_min.is_some());
        }
    }

    #[test]
    fn what_a_resumed_run_took_is_not_asked_for_again() {
        let mut f = sample_form(2);
        f.targets.truncate(1);
        let t = &mut f.targets[0];
        t.order = "in_turn".into();
        t.rounds = 2;
        t.blocks.truncate(2);
        while t.blocks.len() < 2 {
            t.blocks.push(Block { id: "blk_x".into(), ..Block::default() });
        }
        for (i, b) in t.blocks.iter_mut().enumerate() {
            b.id = format!("blk_{i}");
            b.count = 10;
            b.enabled = true;
        }
        let tid = t.id.clone();
        let fresh = target_runs(&f, "P", (2026, 12, 21), &FixedZone(0), None, &BTreeMap::new());
        assert_eq!(fresh[0].node_ids, [format!("{tid}.blk_0.expose"), format!("{tid}.blk_1.expose"), format!("{tid}.blk_0.expose#2"), format!("{tid}.blk_1.expose#2")]);
        assert_eq!(fresh[0].req.rounds, Some(2));
        let d = done(&[(&format!("{tid}.blk_0.expose"), 10), (&format!("{tid}.blk_1.expose"), 4)]);
        let again = target_runs(&f, "P", (2026, 12, 21), &FixedZone(0), None, &d);
        let r = &again[0].req;
        assert_eq!(r.rounds, None, "flattened: one step per round and block");
        assert_eq!(r.steps.len(), 4);
        assert!(r.steps[0].disabled, "the first step was taken whole");
        assert_eq!((r.steps[1].frames, r.steps[1].disabled), (6, false), "ten asked, four taken");
        assert_eq!((r.steps[2].frames, r.steps[3].frames), (10, 10));
        assert_eq!(again[0].node_ids, fresh[0].node_ids, "the ids never change");
        // everything taken: the target has nothing left
        let all: BTreeMap<String, u32> = fresh[0].node_ids.iter().map(|i| (i.clone(), 10)).collect();
        assert!(target_runs(&f, "P", (2026, 12, 21), &FixedZone(0), None, &all)[0].all_done());
    }

    #[test]
    fn one_after_another_takes_all_the_rounds_of_a_block_at_once() {
        let mut f = sample_form(2);
        f.targets.truncate(1);
        let t = &mut f.targets[0];
        t.order = "one_after_another".into();
        t.rounds = 3;
        t.blocks.truncate(1);
        t.blocks[0].id = "blk_a".into();
        t.blocks[0].count = 5;
        t.blocks[0].enabled = true;
        let tid = t.id.clone();
        let r = &target_runs(&f, "P", (2026, 12, 21), &FixedZone(0), None, &BTreeMap::new())[0];
        assert_eq!(r.req.steps[0].frames, 15);
        assert_eq!(r.node_ids, [format!("{tid}.blk_a.expose")]);
    }

    #[test]
    fn start_times_and_ends_come_from_the_plan_on_its_night() {
        let mut f = sample_form(2);
        f.targets.truncate(2);
        if f.targets.len() < 2 {
            let t = f.targets[0].clone();
            f.targets.push(Target { id: "tgt_two".into(), ..t });
        }
        f.targets[0].start.rule = "asap".into();
        f.targets[1].start.rule = "at_time".into();
        f.targets[1].start.at_local = Some("01:30".into());
        f.targets[1].enabled = true;
        f.targets[0].enabled = true;
        f.targets[0].end.at_next_start = true;
        let z = FixedZone(0);
        let runs = target_runs(&f, "P", (2026, 12, 21), &z, Some(1.0e12), &BTreeMap::new());
        let at = crate::plannight::on_night(&z, (2026, 12, 21), "01:30").unwrap().0;
        assert_eq!(runs[1].start, StartRule::At(at));
        assert_eq!(runs[0].req.end_at_unix, Some(at), "the first target ends when the second is due");
        assert_eq!(runs[1].req.end_at_unix, Some(1.0e12), "the last one ends with the plan");
    }

    #[test]
    fn a_cooled_camera_is_cooled_to_the_plans_target_else_its_own_unless_the_plan_says_not() {
        let cam = |target_c| crate::status::CoolerView { available: true, on: false, target_c, target_min_c: Some(-20.0), target_max_c: Some(30.0), power_pct: None, temp_c: None, fan: None, heater: None, ..Default::default() };
        let plan = |target_c, off| plandoc::Cool { target_c, off, extra: Map::new() };
        assert_eq!(cool_target(&plan(Some(-5.0), false), Some(&cam(Some(0.0)))), Some(-5.0));
        assert_eq!(cool_target(&plan(None, false), Some(&cam(Some(0.0)))), Some(0.0));
        assert_eq!(cool_target(&plan(None, false), Some(&cam(None))), Some(DEFAULT_COOL_C));
        assert_eq!(cool_target(&plan(Some(-40.0), false), Some(&cam(None))), Some(-20.0), "inside the camera's range");
        assert_eq!(cool_target(&plan(Some(-5.0), true), Some(&cam(None))), None);
        assert_eq!(cool_target(&plan(None, false), None), None, "no cooler, no command");
    }

    #[test]
    fn the_evening_is_the_date_of_the_last_local_noon() {
        let z = FixedZone(0);
        let noon = skyctl_sky::time::unix_from_civil(2026, 12, 21, 12, 0, 0.0);
        assert_eq!(evening_of(noon + 3600.0, &z), (2026, 12, 21));
        assert_eq!(evening_of(noon + 13.0 * 3600.0, &z), (2026, 12, 21), "01:00 the next morning is still the evening of the 21st");
        assert_eq!(evening_of(noon - 3600.0, &z), (2026, 12, 20));
    }

    // ---- the executor on the simulators

    use crate::api::AppState;
    use crate::engine::Handle;
    use crate::runstore::{read_journal, RunStore};
    use std::path::PathBuf;
    use std::sync::Arc;
    use tower::ServiceExt;

    pub(crate) struct Rig {
        pub(crate) app: axum::Router,
        pub(crate) h: Handle,
        pub(crate) st: AppState,
        pub(crate) dir: PathBuf,
    }

    pub(crate) async fn rig(name: &str) -> Rig {
        let dir = std::env::temp_dir().join(format!("skyctl-planrun-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        skyctl_sky::testpack::write_test_pack(&dir.join("pack")).unwrap();
        let storage = Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (h, _t) = crate::engine::spawn(storage.clone(), Default::default(), Default::default());
        let sky = Arc::new(crate::skyapi::Sky::with_pool(vec![dir.join("pack")], crate::skyapi::SkyPool::new(2, 8)).with_store(crate::skystore::SkyStore::memory().unlimited()));
        let night = Arc::new(Night::default());
        night.set_runs(dir.join("state"), dir.join("data"));
        let opts = crate::api::Options { sky, night, plans: Arc::new(crate::planstore::PlanStore::memory().unlimited()), ..Default::default() };
        let st = AppState { engine: h.clone(), storage, stretch: Default::default(), demand: Default::default(), access: crate::access_http::Access::temp(), opts };
        let app = crate::api::router(st.clone(), dir.clone());
        let t0 = Instant::now();
        loop {
            match h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim_cooled".into() }).await {
                Ok(_) => break,
                Err(e) if e.contains("still writing") && t0.elapsed().as_secs() < 20 => tokio::time::sleep(Duration::from_millis(100)).await,
                Err(e) => panic!("opening the camera: {e}"),
            }
        }
        h.call(Command::OpenFilterWheel { driver: "simulator".into(), id: "0".into() }).await.unwrap();
        h.call(Command::FilterWheelSettings { names: Some(vec!["L".into(), "Ha".into()]), slots: None }).await.unwrap();
        while h.status_now().camera.map_or(0, |c| c.width) == 0 {
            assert!(t0.elapsed().as_secs() < 30, "no frame");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        h.call(Command::SetProfile { id: "other".into() }).await.unwrap();
        // a place where it is dark whatever the hour (the Sun at its lowest) and where M 31 never sinks below 5 degrees
        let now = unix_now();
        let lon = (0..72).map(|k| k as f64 * 5.0 - 180.0).min_by(|a, b| skyctl_sky::twilight::sun_altitude(skyctl_sky::horizon::Site::new(56.0, *a), now).total_cmp(&skyctl_sky::twilight::sun_altitude(skyctl_sky::horizon::Site::new(56.0, *b), now))).unwrap();
        h.call(Command::SetSite { latitude: 56.0, longitude: lon }).await.unwrap();
        h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
        let t1 = Instant::now();
        while h.status_now().mount.and_then(|m| m.pointing).is_none() || h.status_now().sky_sun.is_none() {
            assert!(t1.elapsed().as_secs() < 30, "the mount's position or the Sun is never read");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap();
        Rig { app, h, st, dir }
    }

    pub(crate) async fn call(app: &axum::Router, method: &str, path: &str, body: Value) -> (StatusCode, Value) {
        let req = axum::http::Request::builder().method(method).uri(path).header("content-type", "application/json").body(axum::body::Body::from(body.to_string())).unwrap();
        let r = app.clone().oneshot(req).await.unwrap();
        let st = r.status();
        let b = axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap();
        (st, serde_json::from_slice(&b).unwrap_or_default())
    }

    /// A plan of two M objects, one block each, taken fast; nothing in it waits for the sky.
    pub(crate) fn plan_form(second_at: Option<&str>) -> Form {
        let mut f = sample_form(2);
        f.start.when_sun_below_deg = 0.0;
        f.end.when_sun_above_deg = 0.0;
        f.end.then = "none".into();
        f.end.cooler_off = false;
        // the simulated camera is cooled: these tests are not about the cooler
        f.start.cool.off = true;
        f.flip.after_min = 15.0;
        for (t, id) in f.targets.iter_mut().zip(["dso:M 31", "dso:M 32"]) {
            t.object.id = id.into();
            // where the object really is (the run waits by these, the Go to by the id): M 31 and M 32
            (t.object.ra_deg, t.object.dec_deg) = if id == "dso:M 31" { (10.685, 41.269) } else { (10.674, 40.865) };
            t.centre_on_start = false;
            t.constraints.min_alt_deg = Some(0.0);
            t.start.rule = "asap".into();
            t.start.at_local = None;
            t.end.at_next_start = true;
            t.blocks.truncate(1);
            t.blocks[0] = Block { id: t.blocks[0].id.clone(), filter: Some("L".into()), exposure_s: 0.5, count: 2, ..Block::default() };
        }
        if let Some(h) = second_at {
            f.targets[1].start.rule = "at_time".into();
            f.targets[1].start.at_local = Some(h.into());
        }
        f
    }

    /// A start time `ahead_s` seconds from now (`HH:MM`) and the evening to name when the run starts (`night`, `YYYY-MM-DD`). The run places `HH:MM` on
    /// its night (12:00 to 23:59 on the evening, 00:00 to 11:59 on the next day) and a night begins at the SITE's local noon, which is not 12:00 on the
    /// clock: for about ten minutes before 12:00 the evening is today and an `at` of 11:5x lands a day ahead (CI ran at that hour and the run waited
    /// until tomorrow). Naming the evening the time belongs to keeps a test from depending on the hour of the day.
    pub(crate) fn start_at(ahead_s: f64) -> (String, String) {
        let z = chrono::Local;
        let now = unix_now();
        let at = crate::plannight::local_hhmm(&z, now + ahead_s);
        let evening = (-1..=1)
            .map(|d| {
                let (y, m, dd, ..) = skyctl_sky::time::civil_from_unix(now + crate::plannight::Zone::offset_s(&z, now) as f64 + d as f64 * 86400.0);
                (y, m, dd)
            })
            .find(|e| crate::plannight::on_night(&z, *e, &at).is_some_and(|(u, _)| u > now && u < now + ahead_s + 90.0))
            .expect("an evening that puts the start time just ahead");
        (at, crate::plannight::date_text(evening))
    }

    pub(crate) fn make_plan(r: &Rig, form: Form) -> PlanDoc {
        r.st.opts.plans.create(None, "Night one", None, form, Map::new()).unwrap()
    }

    pub(crate) async fn plan_run(r: &Rig) -> Value {
        call(&r.app, "GET", "/api/status", json!({})).await.1["plan_run"].clone()
    }

    /// The plan's lock is let go a moment AFTER the run's state says it is over (the runner sets the state, then clears the lock): wait for it, never
    /// assert it in the same breath as the state.
    pub(crate) async fn until_unlocked(r: &Rig, plan_id: &str) {
        let t0 = Instant::now();
        while let Some(run) = r.st.opts.plans.running_run(plan_id) {
            assert!(t0.elapsed().as_secs_f64() < 30.0 * crate::engine::test_slack(), "the plan stays locked by {run}");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    pub(crate) async fn until_state(r: &Rig, want: &[&str], secs: u64) -> Value {
        let t0 = Instant::now();
        loop {
            let v = plan_run(r).await;
            if v["state"].as_str().is_some_and(|s| want.contains(&s)) {
                return v;
            }
            assert!(t0.elapsed().as_secs() < secs, "wanted {want:?}, the run says {v}");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// What becomes of one target: its frames are taken, the run waits for it (until about when), or it is given up.
    #[derive(Debug)]
    enum Fate {
        Imaged,
        Waits(f64),
        Skipped,
    }

    /// The dry run (`plannight.rs`) and the run agree, target by target and in the plan's order, on who is imaged, who is waited for and until when,
    /// and who is skipped: Night promises what the run does.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn the_dry_run_and_the_run_agree_on_order_waits_and_skips() {
        let _turn = crate::engine::real_time_turn().await;
        let r = rig("parity").await;
        let z = chrono::Local;
        let now = unix_now();
        // A start time that the plan reads as 25 to 90 minutes ahead, inside the dark. The clock times of a plan belong to the night of the ZONE (noon to
        // noon, named by the date of the place's noon), and this rig's place is wherever it is dark now, up to 12 hours from the zone of the machine: the
        // time 30 minutes ahead by the clock can then fall on the other side of the zone's noon from the evening the night is named by, and name the
        // NEXT day (at 16:00 UTC in UTC-6 the check skipped the target and the run waited a day). A box's place is in its zone, where the two agree. So the
        // place is the first one (the rig's own, then the others) where a clock time 25 to 90 minutes ahead is read as such, and where it stays dark.
        let start_for = |site: skyctl_sky::horizon::Site| -> Option<String> {
            let night = crate::plannight::night_of(site, None, now, &z);
            let dark = (0..=6).all(|k| skyctl_sky::twilight::sun_altitude(site, now + k as f64 * 1800.0) < -20.0);
            let at = (0..144)
                .map(|k| crate::plannight::local_hhmm(&z, night.t0 + k as f64 * 600.0))
                .find(|h| crate::plannight::on_night(&z, night.evening, h).is_some_and(|(u, _)| u > now + 1500.0 && u < now + 5400.0))?;
            dark.then_some(at)
        };
        let own = r.h.status_now().site.as_ref().map(|s| skyctl_sky::horizon::Site::new(s.latitude, s.longitude)).unwrap();
        let (site, at) = std::iter::once(own)
            .chain((0..72).map(|k| skyctl_sky::horizon::Site::new(56.0, k as f64 * 5.0 - 180.0)))
            .find_map(|c| start_for(c).map(|a| (c, a)))
            .expect("a place that is dark for 3 hours and where a start time 25 to 90 minutes ahead exists");
        if site.lon_east_deg != own.lon_east_deg {
            r.h.call(Command::SetSite { latitude: 56.0, longitude: site.lon_east_deg }).await.unwrap();
        }
        let jd = now / 86400.0 + 2_440_587.5;
        let lst = (280.460_618_37 + 360.985_647_366_29 * (jd - 2_451_545.0) + site.lon_east_deg).rem_euclid(360.0);
        // at latitude 56: always high; about 16 degrees and rising; never up
        let mut object = 0;
        let mut add = |ra: f64, dec: f64| {
            object += 1;
            let (app, name) = (r.app.clone(), format!("Parity {object}"));
            async move {
                let rev = call(&app, "GET", "/api/sky/user-objects", json!({})).await.1["rev"].clone();
                let req = axum::http::Request::builder().method("POST").uri("/api/sky/user-objects").header("content-type", "application/json").header("if-match", format!("\"{rev}\""))
                    .body(axum::body::Body::from(json!({"name": name, "ra_deg": ra, "dec_deg": dec, "epoch": "j2000", "kind": "galaxy"}).to_string())).unwrap();
                let res = app.clone().oneshot(req).await.unwrap();
                assert_eq!(res.status(), StatusCode::CREATED);
                let v: Value = serde_json::from_slice(&axum::body::to_bytes(res.into_body(), 1 << 20).await.unwrap()).unwrap();
                (v["object"]["id"].as_str().unwrap().to_string(), ra, dec)
            }
        };
        let high = add((lst - 45.0).rem_euclid(360.0), 78.0).await;
        let high2 = add((lst - 60.0).rem_euclid(360.0), 76.0).await;
        let rising = add((lst + 90.0).rem_euclid(360.0), 20.0).await;
        let never = add(lst, -60.0).await;
        // (the targets, the start rule of each: `asap`, `at` a time, or `up` above a number of degrees)
        let cases: Vec<Vec<(&(String, f64, f64), &str)>> = vec![
            vec![(&high, "asap"), (&never, "asap"), (&high2, "asap")],
            vec![(&high, "asap"), (&rising, "asap")],
            vec![(&rising, "asap"), (&high, "asap")],
            vec![(&rising, "up40")],
            vec![(&high, "up20"), (&rising, "up20")],
            vec![(&high, "at")],
        ];
        for (n, case) in cases.iter().enumerate() {
            let mut form = plan_form(None);
            let template = form.targets[0].clone();
            form.targets = case
                .iter()
                .enumerate()
                .map(|(k, (o, rule))| {
                    let mut t = template.clone();
                    t.id = format!("tgt_{k}");
                    t.blocks[0].id = format!("blk_{k}");
                    (t.object.id, t.object.ra_deg, t.object.dec_deg) = (o.0.clone(), o.1, o.2);
                    t.object.name = format!("T{k}");
                    t.constraints.min_alt_deg = Some(30.0);
                    t.end.at_next_start = false;
                    if *rule == "at" {
                        t.start.rule = "at_time".into();
                        t.start.at_local = Some(at.clone());
                    } else if let Some(deg) = rule.strip_prefix("up") {
                        t.start.rule = "when_up".into();
                        t.start.above_deg = Some(deg.parse().unwrap());
                    }
                    t
                })
                .collect();
            // what the check says
            let z = chrono::Local;
            let now = unix_now();
            // the night by name: around local midnight (where this rig's place is) `judge` may look at the next one
            // The rig's site is wherever it is dark now, up to 12 hours from the test machine's zone: the date of the night in progress in that zone can
            // then name the night before or after it. Name the one that is the night in progress (seen in CI on 2026-12-24 about 12:00 UTC).
            let current = crate::plannight::night_of(site, None, now, &z);
            let evening = [0.0, -86400.0, 86400.0]
                .iter()
                .map(|shift| {
                    let t = current.t0 + shift;
                    let (y, m, d, ..) = skyctl_sky::time::civil_from_unix(t + crate::plannight::Zone::offset_s(&z, t) as f64);
                    crate::plannight::date_text((y, m, d))
                })
                .find(|e| (crate::plannight::night_of(site, Some(e), now, &z).t0 - current.t0).abs() < 43200.0)
                .unwrap_or_else(|| crate::plannight::date_text(current.evening));
            // A case with a start time takes the night in progress as the zone names it (see above); the others name the evening by the place's noon
            let by_clock = case.iter().any(|(_, rule)| *rule == "at");
            let (night, dry) = crate::plannight::judge(&form, site, if by_clock { None } else { Some(&evening) }, now, &z, true, None, &Default::default());
            let promised: Vec<Fate> = {
                let mut free = now;
                dry.targets
                    .iter()
                    .map(|t| match (t.status, t.start, t.end) {
                        ("skipped", ..) => Fate::Skipped,
                        (_, Some(s), end) => {
                            let waits = s - free > 600.0;
                            free = end.unwrap_or(s);
                            if waits { Fate::Waits(s) } else { Fate::Imaged }
                        }
                        other => panic!("case {n}: {other:?}"),
                    })
                    .collect()
            };
            // what the run does, up to the first wait (a wait is as far as a test can follow)
            let plan = r.st.opts.plans.create(None, &format!("Parity {n}"), None, form.clone(), Map::new()).unwrap();
            let (s, v) = call(&r.app, "POST", "/api/run", json!({ "plan_id": plan.id, "night": crate::plannight::date_text(night.evening), "cool": false })).await;
            assert_eq!(s, StatusCode::OK, "case {n}: {v}");
            let run_id = v["run_id"].as_str().unwrap().to_string();
            // (the run before this one still says it is over for a moment: its state is read by the run's id)
            let t0 = Instant::now();
            let last = loop {
                let v = plan_run(&r).await;
                if v["run_id"] == run_id.as_str() && v["state"].as_str().is_some_and(|s| ["waiting", "done", "failed", "ended", "stopped"].contains(&s)) {
                    break v;
                }
                assert!(t0.elapsed().as_secs() < 120, "case {n}: {v}");
                tokio::time::sleep(Duration::from_millis(100)).await;
            };
            let _ = call(&r.app, "POST", "/api/night/plan/stop", json!({})).await;
            until_state(&r, &["stopped", "done", "ended", "failed"], 60).await;
            until_unlocked(&r, &plan.id).await;
            let j = read_journal(&RunStore::in_state_dir(&r.dir.join("state")).journal_path(&run_id)).unwrap();
            for (k, promise) in promised.iter().enumerate() {
                let id = format!("tgt_{k}");
                let frames = j.entries.iter().any(|e| e.k == "frame_accepted" && e.text("node").is_some_and(|x| x.starts_with(&format!("{id}."))));
                let skipped = j.entries.iter().any(|e| e.k == "target_skipped" && e.text("target") == Some(id.as_str()));
                let waiting = last["state"] == "waiting" && last["target_id"] == id.as_str();
                match *promise {
                    Fate::Imaged => assert!(frames && !skipped && !waiting, "case {n} target {k}: promised frames; {last}"),
                    Fate::Skipped => assert!(skipped && !frames, "case {n} target {k}: promised a skip; {last}"),
                    Fate::Waits(t) => {
                        assert!(waiting && !frames, "case {n} target {k}: promised a wait; {last}");
                        let eta = last["waiting_until_unix"].as_f64().unwrap();
                        assert!((eta - t).abs() < 900.0, "case {n} target {k}: the check says {t}, the run {eta}");
                        break;
                    }
                }
            }
        }
    }

    /// A mount fault (here: the marker and the stop that `mountwatch.rs` raises for an unconfirmed stop) ends the run as an error, the End sends only
    /// stops, and the run WAITS: its journal says so (what the End did not do), it stays active, the status says it waits for Resume, and Resume asks the
    /// person to confirm because the mount must move again.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_mount_fault_leaves_the_run_waiting_for_a_person_who_has_looked() {
        let _turn = crate::engine::real_time_turn().await;
        let r = rig("fault-wait").await;
        let (at, night) = start_at(150.0);
        let mut form = plan_form(Some(&at));
        form.end.then = "park".into();
        let plan = make_plan(&r, form);
        let (s, v) = call(&r.app, "POST", "/api/run", json!({ "plan_id": plan.id, "night": night })).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        let run_id = v["run_id"].as_str().unwrap().to_string();
        let w = until_state(&r, &["waiting"], 120).await;
        assert_eq!(w["waiting_for"], "start_time", "{w}");
        let night = r.st.opts.night.clone();
        crate::night::raise_mount_fault(&night, "stop_unconfirmed");
        night.stop.store(true, Ordering::Relaxed);
        let t0 = Instant::now();
        let v = loop {
            let v = plan_run(&r).await;
            if v["waiting_for"] == "resume" {
                break v;
            }
            assert!(t0.elapsed().as_secs() < 60, "the run never waits: {v}");
            tokio::time::sleep(Duration::from_millis(100)).await;
        };
        assert_eq!(v["state"], "waiting", "{v}");
        let status = call(&r.app, "GET", "/api/status", json!({})).await.1;
        assert_eq!((status["run_recovery"]["headline_key"].as_str(), status["run_recovery"]["phase"].as_str()), (Some("run.recovery.mount_fault"), Some("waiting_for_resume")), "{status}");
        let will_move: Vec<&str> = status["run_recovery"]["will_move"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
        assert_eq!(will_move, ["mount_must_move", "end_park_not_done"]);
        until_unlocked(&r, &plan.id).await; // the plan is free to be looked at
        assert_eq!(r.h.status_now().mount.map(|m| m.tracking), Some(false), "tracking is off: the one stop of the End");
        // the journal: the fault, the End's decision (the park skipped), the wait with what was not done; the run is still the active one
        let store = RunStore::in_state_dir(&r.dir.join("state"));
        let j = read_journal(&store.journal_path(&run_id)).unwrap();
        let k: Vec<&str> = j.entries.iter().map(|e| e.k.as_str()).collect();
        let at_of = |name: &str| k.iter().position(|x| *x == name).unwrap_or_else(|| panic!("no {name}: {k:?}"));
        assert!(at_of("mount_fault") < at_of("end_decision") && at_of("end_decision") < at_of("recovery_wait"), "{k:?}");
        assert!(!k.contains(&"motion_intent") || !j.entries.iter().any(|e| e.k == "motion_intent" && e.text("kind") == Some("park")), "no park was sent");
        assert_eq!(k.iter().filter(|x| **x == "end_decision").count(), 1, "the End runs once, at the end of the run, not at the end of each target: {k:?}");
        let w = j.entries.iter().find(|e| e.k == "recovery_wait").unwrap();
        assert_eq!(w.fields["end_not_done"], json!(["park"]));
        assert!(matches!(store.load_active(), crate::runstore::Loaded::Run(f) if f.run_id == run_id && f.state.status == "waiting_for_resume"));
        // Resume asks the person to confirm
        let path = format!("/api/run/{run_id}/resume");
        let (s, v) = call(&r.app, "POST", &path, json!({})).await;
        assert_eq!((s, v["will_move"].is_array()), (StatusCode::CONFLICT, true), "{v}");
        let (s, v) = call(&r.app, "POST", &path, json!({ "confirm": true })).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        let j = read_journal(&store.journal_path(&run_id)).unwrap();
        assert!(j.entries.iter().any(|e| e.k == "resumed"), "the resume is journaled");
        assert_eq!(crate::runrec::unresolved_mount_fault(&j.entries), None);
        let _ = call(&r.app, "POST", "/api/night/plan/stop", json!({})).await;
        until_state(&r, &["stopped", "done", "ended", "failed"], 120).await;
    }

    /// A run that an error ended (or that waits) is not left tracking: the guard switches tracking off past the limit and leaves a mount alone that a new
    /// run owns.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn the_guard_after_a_failed_run_switches_tracking_off_at_the_limit() {
        let _turn = crate::engine::real_time_turn().await;
        let r = rig("track-guard").await;
        assert_eq!(r.h.status_now().mount.map(|m| m.tracking), Some(true));
        // the limit is far in the past of any meridian: it is reached at once
        crate::trackguard::guard(r.st.clone(), -10_000.0, None).await;
        assert_eq!(r.h.status_now().mount.map(|m| m.tracking), Some(false), "tracking is off");
        // a limit that is not reached: the guard does not touch a mount that tracks (it ends when tracking is off)
        r.h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap();
        assert!(!crate::trackguard::past_the_limit(&r.h.status_now(), 10_000.0), "nowhere near 10000 minutes past the meridian");
    }

    /// A camera stuck in its driver for two minutes (here: the marker and the stop `stallwatch.rs` raises): the run WAITS, nothing is moved, no End runs
    /// (the cooler and tracking stay as they are), the journal says `camera_stalled`, and Resume needs no confirmation because nothing has to move.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_stalled_camera_leaves_the_run_waiting_and_moves_nothing() {
        let _turn = crate::engine::real_time_turn().await;
        let r = rig("stall-wait").await;
        let (at, night) = start_at(150.0);
        let mut form = plan_form(Some(&at));
        form.end.then = "park".into();
        let plan = make_plan(&r, form);
        let (s, v) = call(&r.app, "POST", "/api/run", json!({ "plan_id": plan.id, "night": night })).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        let run_id = v["run_id"].as_str().unwrap().to_string();
        until_state(&r, &["waiting"], 120).await;
        let night = r.st.opts.night.clone();
        *night.camera_wait.lock().unwrap() = Some(130);
        night.stop.store(true, Ordering::Relaxed);
        let t0 = Instant::now();
        loop {
            let v = plan_run(&r).await;
            if v["waiting_for"] == "resume" {
                break;
            }
            assert!(t0.elapsed().as_secs() < 60, "the run never waits: {v}");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let status = call(&r.app, "GET", "/api/status", json!({})).await.1;
        assert_eq!((status["run_recovery"]["headline_key"].as_str(), status["run_recovery"]["will_move"].as_array().map(Vec::len)), (Some("run.recovery.camera_stalled"), Some(0)), "{status}");
        let store = RunStore::in_state_dir(&r.dir.join("state"));
        let j = read_journal(&store.journal_path(&run_id)).unwrap();
        let k: Vec<&str> = j.entries.iter().map(|e| e.k.as_str()).collect();
        assert!(!k.contains(&"end_decision") && k.contains(&"recovery_wait"), "{k:?}");
        assert!(matches!(store.load_active(), crate::runstore::Loaded::Run(f) if f.state.status == "waiting_for_resume"));
        let (s, v) = call(&r.app, "POST", &format!("/api/run/{run_id}/resume"), json!({})).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        let _ = call(&r.app, "POST", "/api/night/plan/stop", json!({})).await;
        until_state(&r, &["stopped", "done", "ended", "failed"], 120).await;
    }

    /// The plan's answer to a failed target (`on_error.then`): the first target cannot be reached (an object the sky does not know, a refusal),
    /// `skip_target` goes on with the second, `wait` leaves the run waiting with nothing moved and no End, and a plan that says nothing ends the night.
    async fn run_with_a_target_that_fails(name: &str, then: Option<&str>) -> (Rig, String, Value) {
        let r = rig(name).await;
        let mut form = plan_form(None);
        form.targets[0].object.id = "dso:No Such Object".into();
        if let Some(t) = then {
            form.targets[0].on_error = Some(crate::plandoc::OnError { then: Some(t.into()), ..Default::default() });
        }
        let plan = make_plan(&r, form);
        let (s, v) = call(&r.app, "POST", "/api/run", json!({ "plan_id": plan.id })).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        let run_id = v["run_id"].as_str().unwrap().to_string();
        let t0 = Instant::now();
        let end = loop {
            let v = plan_run(&r).await;
            if v["waiting_for"] == "resume" || ["done", "failed", "stopped", "ended"].contains(&v["state"].as_str().unwrap_or("")) {
                break v;
            }
            assert!(t0.elapsed().as_secs() < 120, "the run never ends: {v}");
            tokio::time::sleep(Duration::from_millis(100)).await;
        };
        (r, run_id, end)
    }

    pub(crate) fn entries_of(r: &Rig, run_id: &str) -> Vec<(String, Map<String, Value>)> {
        let store = RunStore::in_state_dir(&r.dir.join("state"));
        read_journal(&store.journal_path(run_id)).unwrap().entries.iter().map(|e| (e.k.clone(), e.fields.clone().into_iter().collect())).collect()
    }

    pub(crate) fn kinds_of(r: &Rig, run_id: &str) -> Vec<String> {
        let store = RunStore::in_state_dir(&r.dir.join("state"));
        read_journal(&store.journal_path(run_id)).unwrap().entries.iter().map(|e| e.k.clone()).collect()
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_failed_target_ends_the_night_unless_the_plan_says_otherwise() {
        let _turn = crate::engine::real_time_turn().await;
        let (r, run_id, end) = run_with_a_target_that_fails("onerr-default", None).await;
        assert_eq!(end["state"], "failed", "{end}");
        let k = kinds_of(&r, &run_id);
        assert!(k.contains(&"end_decision".to_string()) && !k.contains(&"target_skipped".to_string()) && !k.contains(&"recovery_wait".to_string()), "{k:?}");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn skip_target_gives_the_failed_target_up_and_goes_on() {
        let _turn = crate::engine::real_time_turn().await;
        let (r, run_id, end) = run_with_a_target_that_fails("onerr-skip", Some("skip_target")).await;
        assert_eq!(end["state"], "done", "{end}");
        let k = kinds_of(&r, &run_id);
        assert!(k.contains(&"target_failed".to_string()) && k.contains(&"target_skipped".to_string()), "{k:?}");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn wait_leaves_the_run_waiting_for_a_person_and_moves_nothing() {
        let _turn = crate::engine::real_time_turn().await;
        let (r, run_id, end) = run_with_a_target_that_fails("onerr-wait", Some("wait")).await;
        assert_eq!((end["state"].as_str(), end["waiting_for"].as_str()), (Some("waiting"), Some("resume")), "{end}");
        let status = call(&r.app, "GET", "/api/status", json!({})).await.1;
        assert_eq!(status["run_recovery"]["headline_key"], "run.recovery.on_error_wait", "{status}");
        let k = kinds_of(&r, &run_id);
        assert!(k.contains(&"recovery_wait".to_string()) && !k.contains(&"end_decision".to_string()), "{k:?}");
        let _ = call(&r.app, "POST", "/api/night/plan/stop", json!({})).await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_plan_runs_its_targets_in_order_and_journals_them() {
        let _turn = crate::engine::real_time_turn().await;
        let r = rig("two").await;
        let plan = make_plan(&r, plan_form(None));
        let (s, v) = call(&r.app, "POST", "/api/run", json!({ "plan_id": plan.id })).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        let run_id = v["run_id"].as_str().unwrap().to_string();
        assert_eq!((v["targets"].as_u64(), v["frames"].as_u64()), (Some(2), Some(4)), "{v}");
        // the plan is locked while it runs, and a second start is refused for the plan and for the night runner
        assert_eq!(r.st.opts.plans.running_run(&plan.id).as_deref(), Some(run_id.as_str()));
        let (s, v) = call(&r.app, "POST", "/api/run", json!({ "plan_id": plan.id })).await;
        assert_eq!(s, StatusCode::CONFLICT, "{v}");
        let (s, _) = call(&r.app, "POST", "/api/night/plan", json!({ "steps": [{ "frames": 1 }] })).await;
        assert_eq!(s, StatusCode::CONFLICT);
        let last = until_state(&r, &["done", "ended", "stopped", "failed"], 240).await;
        assert_eq!(last["state"], "done", "{last}");
        assert_eq!(last["target_index"], 2, "{last}");
        until_unlocked(&r, &plan.id).await; // the lock is cleared
        // the journal: both targets' frames under the plan's own node ids, every Go to closed, the run ended
        let store = RunStore::in_state_dir(&r.dir.join("state"));
        let j = read_journal(&store.journal_path(&run_id)).unwrap();
        let state = crate::runstore::replay(&run_id, &j.entries);
        let t1 = format!("{}.{}.expose", plan.form.targets[0].id, plan.form.targets[0].blocks[0].id);
        let t2 = format!("{}.{}.expose", plan.form.targets[1].id, plan.form.targets[1].blocks[0].id);
        assert_eq!(state.frames.get(&t1).map(|m| m.values().sum::<u32>()), Some(2), "{:?}", state.frames);
        assert_eq!(state.frames.get(&t2).map(|m| m.values().sum::<u32>()), Some(2), "{:?}", state.frames);
        assert_eq!(state.status, "ended");
        let facts = crate::runcheck::RunFacts::from_entries(&j.entries);
        assert!(facts.open_motions.is_empty(), "{:?}", facts.open_motions);
        assert_eq!(j.entries.iter().filter(|e| e.k == "motion_intent" && e.text("kind") == Some("goto")).count(), 2, "one Go to a target");
        // no cooler command was sent: the plan has no cooler target
        assert!(!j.entries.iter().any(|e| e.k == "cooler"), "{:?}", j.entries.iter().map(|e| &e.k).collect::<Vec<_>>());
        assert!(!r.h.status_now().camera.unwrap().cooler.on);
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    /// A framing with a centre offset: the run's Go to lands on the offset position, not on the object.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_plan_run_points_at_the_framed_centre() {
        let _turn = crate::engine::real_time_turn().await;
        let r = rig("offset").await;
        let mut form = plan_form(None);
        form.targets.truncate(1);
        form.targets[0].framing.offset_east_arcmin = Some(90.0);
        form.targets[0].framing.offset_north_arcmin = Some(-120.0);
        let plan = make_plan(&r, form);
        let t = &target_runs(&plan.form, &plan.name, (2026, 12, 21), &FixedZone(0), None, &BTreeMap::new())[0];
        let o = &plan.form.targets[0].object;
        assert_eq!((t.ra_h, t.dec_deg), t.aim().offset.apply(o.ra_deg / 15.0, o.dec_deg));
        assert_eq!(t.req.aim(), Some(t.aim()), "the flip and the drift check go where the first Go to goes");
        assert_eq!(t.req.run.target, Some((t.ra_h, t.dec_deg)), "and a solve is compared with it");
        // the pack's own place of M 31 is what the server resolves, whatever the plan carries
        let (ra, dec) = t.aim().offset.apply(10.6847 / 15.0, 41.2687);
        let (s, v) = call(&r.app, "POST", "/api/run", json!({ "plan_id": plan.id })).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        let last = until_state(&r, &["done", "ended", "stopped", "failed"], 240).await;
        assert_eq!(last["state"], "done", "{last}");
        let want = skyctl_sky::apparent::apparent_place(ra, dec, unix_now());
        let t0 = Instant::now();
        loop {
            let p = r.h.status_now().mount.and_then(|m| m.pointing).map(|p| (p.ra_hours, p.dec_deg));
            if p.is_some_and(|p| skyctl_sky::separation::separation_deg(p.0, p.1, want.0, want.1) < 0.1) {
                break;
            }
            assert!(t0.elapsed().as_secs_f64() < 20.0 * crate::engine::test_slack(), "the mount says {p:?}, the framed centre is {want:?}");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        until_unlocked(&r, &plan.id).await;
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    /// The status counts the run's frames per step and filter while it goes (the Night's per-filter progress), and says nothing of unsafe, unguided or
    /// paused for a run that goes well.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn the_status_counts_frames_per_step_and_stays_quiet_when_all_is_well() {
        let _turn = crate::engine::real_time_turn().await;
        let r = rig("counts").await;
        let plan = make_plan(&r, plan_form(None));
        let (s, v) = call(&r.app, "POST", "/api/run", json!({ "plan_id": plan.id })).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        let first = format!("{}.{}.expose", plan.form.targets[0].id, plan.form.targets[0].blocks[0].id);
        let t0 = Instant::now();
        let seen = loop {
            let v = plan_run(&r).await;
            if v["frames"].as_array().is_some_and(|a| a.iter().any(|f| f["node"] == first.as_str() && f["done"].as_u64() >= Some(1))) {
                break v;
            }
            assert!(t0.elapsed().as_secs_f64() < 120.0 * crate::engine::test_slack(), "no frame is counted: {v}");
            tokio::time::sleep(Duration::from_millis(50)).await;
        };
        let f = seen["frames"].as_array().unwrap().iter().find(|f| f["node"] == first.as_str()).unwrap();
        assert_eq!(f["filter"], "L", "{seen}");
        for k in ["unsafe", "unguided", "paused_until"] {
            assert!(seen.get(k).is_none(), "{k} is absent while all is well: {seen}");
        }
        call(&r.app, "POST", "/api/night/plan/stop", json!({})).await;
        until_state(&r, &["done", "ended", "stopped", "failed"], 120).await;
        until_unlocked(&r, &plan.id).await;
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_start_time_waits_where_the_mount_is_and_a_stop_ends_the_wait() {
        let _turn = crate::engine::real_time_turn().await;
        let r = rig("wait").await;
        // the second target is due in about three minutes: the run takes the first and waits
        let (at, night) = start_at(200.0);
        let plan = make_plan(&r, plan_form(Some(&at)));
        let (s, v) = call(&r.app, "POST", "/api/run", json!({ "plan_id": plan.id, "night": night })).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        let run_id = v["run_id"].as_str().unwrap().to_string();
        let w = until_state(&r, &["waiting", "done", "failed", "ended"], 240).await;
        assert_eq!(w["state"], "waiting", "{w}");
        assert_eq!((w["waiting_for"].as_str(), w["target_index"].as_u64()), (Some("start_time"), Some(2)), "{w}");
        assert!(w["waiting_until_unix"].as_f64().unwrap() > unix_now() + 30.0, "{w}");
        // while it waits nothing moves: no Go to, no slew, and the mount keeps tracking
        for _ in 0..8 {
            let st = r.h.status_now();
            assert!(st.goto.is_none() && st.mount.as_ref().unwrap().slewing != Some(true), "the mount moved during a wait");
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        // tracking goes off only past the plan's flip limit (this mount stands wherever the test's site put it)
        let st = r.h.status_now();
        let past = crate::night::minutes_to_meridian(&st).is_some_and(|m| m <= -15.0);
        if !past {
            assert!(st.mount.unwrap().tracking, "tracking is left alone before the flip limit");
        }
        let (s, _) = call(&r.app, "POST", "/api/night/plan/stop", json!({})).await;
        assert_eq!(s, StatusCode::OK);
        let last = until_state(&r, &["stopped", "done", "failed", "ended"], 30).await;
        assert_eq!(last["state"], "stopped", "{last}");
        until_unlocked(&r, &plan.id).await;
        let j = read_journal(&RunStore::in_state_dir(&r.dir.join("state")).journal_path(&run_id)).unwrap();
        assert_eq!(j.entries.last().map(|e| e.k.as_str()), Some("stopped_by_user"));
        // the second target never got a Go to
        assert_eq!(j.entries.iter().filter(|e| e.k == "motion_intent" && e.text("kind") == Some("goto")).count(), 1);
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    /// A run that fails (a filter the wheel has) still runs its End: the mount is parked and the cooler goes off, and the journal says what End did.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn an_error_that_ends_the_night_runs_the_plans_end_and_says_so() {
        let _turn = crate::engine::real_time_turn().await;
        let r = rig("end-failed").await;
        let mut form = plan_form(None);
        form.end.then = "park".into();
        form.end.cooler_off = true;
        form.start.cool.target_c = Some(-5.0);
        form.targets[0].blocks[0].filter = Some("NoSuchFilter".into());
        let plan = make_plan(&r, form);
        let (s, v) = call(&r.app, "POST", "/api/run", json!({ "plan_id": plan.id })).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        let run_id = v["run_id"].as_str().unwrap().to_string();
        let last = until_state(&r, &["done", "ended", "stopped", "failed"], 120).await;
        assert_eq!(last["state"], "failed", "{last}");
        let t0 = Instant::now();
        while r.h.status_now().mount.and_then(|m| m.park) != Some(skyctl_core::ParkState::Parked) || r.h.status_now().camera.is_some_and(|c| c.cooler.on) {
            assert!(t0.elapsed().as_secs() < 90, "the End did not run after the failure");
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        let j = read_journal(&RunStore::in_state_dir(&r.dir.join("state")).journal_path(&run_id)).unwrap();
        let d = j.entries.iter().find(|e| e.k == "end_decision").expect("the End's decision is a journal line");
        assert_eq!(d.text("ending"), Some("failed"));
        assert!(j.entries.iter().any(|e| e.k == "motion_intent" && e.text("kind") == Some("park")));
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_start_is_refused_with_its_reason_and_starts_nothing() {
        let _turn = crate::engine::real_time_turn().await;
        let r = rig("refuse").await;
        let (s, _) = call(&r.app, "POST", "/api/run", json!({ "plan_id": "no-such-plan" })).await;
        assert_eq!(s, StatusCode::NOT_FOUND);
        let empty = make_plan(&r, Form::default());
        let (s, v) = call(&r.app, "POST", "/api/run", json!({ "plan_id": empty.id })).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
        r.h.call(Command::MountPark).await.unwrap();
        let t0 = Instant::now();
        while r.h.status_now().mount.and_then(|m| m.park) != Some(skyctl_core::ParkState::Parked) {
            assert!(t0.elapsed().as_secs() < 60, "never parked");
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        let plan = make_plan(&r, plan_form(None));
        let (s, v) = call(&r.app, "POST", "/api/run", json!({ "plan_id": plan.id })).await;
        assert_eq!(s, StatusCode::CONFLICT, "{v}");
        assert!(v["error"].as_str().unwrap().contains("parked"), "{v}");
        assert!(r.st.opts.plans.running_run(&plan.id).is_none(), "a refused start locks nothing");
        assert!(r.st.opts.night.plan_status().is_none(), "and runs nothing");
        let _ = std::fs::remove_dir_all(&r.dir);
    }
}
