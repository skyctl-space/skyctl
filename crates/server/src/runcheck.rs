//! The recovery prologue (persistent run, slice S4; docs/project/deep-sky/persistent-run.md part b, ADR 0080).
//!
//! `runrec::recover` (S3) reads the run folder at start and decides without looking at a device. This module is what follows, once the devices
//! are up: it READS them (the mount, the rotator, the camera's cooler), says what has to move, and does the only few things a recovery does by
//! itself, none of which moves the mount or the rotator to a place:
//!
//! * **stops a move of ours that was left running** (a `motion_intent` in the journal with no `motion_done`, and the device is moving): the
//!   stop a person's Stop motion sends. A move with no open intent of ours is never touched (ADR 0030): a hand controller or another program may
//!   be driving it;
//! * **switches tracking off at the flip limit while the run waits** (a stop, never a move), for a plan that has a flip limit of its own;
//! * **cools the camera again to the run's own target** (the run's `cooler` line, so only a run that cooled; the owner's decision 4 of
//!   2026-12-20, with the rule of 2026-12-14 withdrawn), also while the run waits, and waits for the sensor to hold within 1 degree for 60 s.
//!
//! "Has to move" is the mount (parked, at home, not tracking, moving, past its flip limit, not connected) and the rotator (not at the angle of
//! the run, moving, not connected). The filter wheel, the focuser and the panel light are put back by the executor that does not exist yet.
//! `assess` is pure: the same facts give the same answer, and a decision to carry on never contains a move (tested over every combination).
//!
//! What this does not do: no executor (a run that could carry on is written `recovery_wait` with the reason `no_executor`), no Resume action, no
//! plate-solve "on target" check, no clock, drive or camera check beyond what S3 decided. Every device call goes through the trait `Rig`, so the
//! tests use fake devices.

#![allow(dead_code)]

use crate::crashpoints::{crash_point, points};
use crate::runrec::{decide, Decision, Facts, Why};
use crate::runstore::{read_journal_on, Entry, Journal, Loaded, RunStore, Sync};
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::time::Duration;

/// The sensor is ready when it has been within this many degrees of the target for `COOLER_HOLD_S`.
pub const COOLER_BAND_C: f64 = 1.0;
pub const COOLER_HOLD_S: f64 = 60.0;
/// A rotator within this many degrees of the angle of the run is where it was.
pub const ROTATOR_BAND_DEG: f64 = 0.5;
/// How long the prologue waits for the devices to come up (the engine connects them by itself after a start) before it says they are not there.
pub const DEVICE_WAIT_S: f64 = 180.0;
/// How often a run that waits is looked at again (the cooler, the flip limit).
pub const WATCH_POLL_S: f64 = 30.0;

// ---- what is known ------------------------------------------------------------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MountFacts {
    pub link_up: bool,
    pub tracking: bool,
    pub slewing: bool,
    pub parked: bool,
    pub at_home: bool,
    /// The mount's position is in doubt (`status.mount.power_on_doubt` is `position`, issue #600).
    pub position_untrusted: bool,
    /// Minutes to the meridian; negative past it.
    pub minutes_to_meridian: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RotatorFacts {
    pub angle_deg: f64,
    pub moving: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CoolerFacts {
    pub available: bool,
    pub on: bool,
    pub target_c: Option<f64>,
    pub temp_c: Option<f64>,
}

/// What the devices say now: `None` is "not connected".
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeviceFacts {
    pub mount: Option<MountFacts>,
    pub rotator: Option<RotatorFacts>,
    pub cooler: Option<CoolerFacts>,
}

/// A move the run started and did not finish, from the journal: `motion_intent` without its `motion_done`.
#[derive(Clone, Debug, PartialEq)]
pub struct OpenMotion {
    pub id: String,
    /// `goto`, `pad`, `flip`, `park`, `rotator`, `focuser`, `wheel`.
    pub kind: String,
}

/// What the run's own journal says about its devices.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RunFacts {
    pub had_mount: bool,
    pub had_rotator: bool,
    /// The last angle the run asked for (a `motion_done` of kind `rotator` with a `target`).
    pub wanted_rotator_deg: Option<f64>,
    /// The target of the run's last `cooler` line, unless a `cooler_off` line came after it.
    pub cooler_target_c: Option<f64>,
    /// Minutes past the meridian at which the plan flips (its `flip_after_min`).
    pub flip_limit_min: Option<f64>,
    pub open_motions: Vec<OpenMotion>,
}

impl RunFacts {
    pub fn from_entries(entries: &[Entry]) -> RunFacts {
        let mut f = RunFacts::default();
        let mut open: Vec<OpenMotion> = Vec::new();
        for e in entries {
            let num = |k: &str| e.fields.get(k).and_then(Value::as_f64);
            match e.k.as_str() {
                "run_started" => {
                    f.had_mount = e.fields.get("had_mount").and_then(Value::as_bool).unwrap_or(false);
                    f.had_rotator = e.fields.get("had_rotator").and_then(Value::as_bool).unwrap_or(false);
                    f.flip_limit_min = num("flip_after_min");
                }
                "cooler" => f.cooler_target_c = num("target_c"),
                "cooler_off" => f.cooler_target_c = None,
                "motion_intent" => {
                    if let (Some(id), Some(kind)) = (e.text("id"), e.text("kind")) {
                        open.push(OpenMotion { id: id.into(), kind: kind.into() });
                    }
                }
                "motion_done" => {
                    if let Some(id) = e.text("id") {
                        open.retain(|m| m.id != id);
                    }
                    if e.text("kind") == Some("rotator") {
                        if let Some(t) = num("target") {
                            f.wanted_rotator_deg = Some(t);
                        }
                    }
                }
                _ => {}
            }
        }
        f.open_motions = open;
        f
    }
}

// ---- the assessment (pure) ----------------------------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Serialize, schemars::JsonSchema)]
pub struct Check {
    pub name: &'static str,
    /// `passed`, `failed`, `waiting` (goes on by itself) or `not_applicable`.
    pub state: &'static str,
    /// The word for why, when it is not passed: `position_untrusted`, `parked`, `at_home`, `not_tracking`, `moving`, `flip_due`, `not_connected`, `off_angle`, `cooling`...
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<&'static str>,
}

fn check(name: &'static str, state: &'static str, reason: Option<&'static str>) -> Check {
    Check { name, state, reason }
}

/// What the prologue does by itself. None of these sends the mount or the rotator anywhere.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// Stop a move of ours (`kind` as in the journal): the mount's stop, or the rotator's halt.
    StopMove { kind: String },
    /// Tracking off: the mount is past the flip limit and nobody is there.
    TrackingOff,
    /// The camera's cooler on, at the target.
    CoolTo { target_c: f64 },
}

impl Action {
    pub fn word(&self) -> &'static str {
        match self {
            Action::StopMove { .. } => "stop_move",
            Action::TrackingOff => "tracking_off",
            Action::CoolTo { .. } => "cool_to",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Assessment {
    pub checks: Vec<Check>,
    /// What needs the person: the mount or the rotator has to move, or is not there.
    pub moves: Vec<Why>,
    /// What goes on by itself and is not met yet: `cooler_settling`.
    pub waiting_for: Vec<&'static str>,
    pub actions: Vec<Action>,
}

fn angle_off(a: f64, b: f64) -> f64 {
    let d = (a - b).rem_euclid(360.0);
    d.min(360.0 - d)
}

/// The checks of persistent-run.md for the devices, from the run's own facts and what the devices say. `settled_s` is how long the sensor has
/// been within the band. `stop_ours`: the first pass, the only one that stops a move left running.
pub fn assess(run: &RunFacts, dev: &DeviceFacts, settled_s: f64, stop_ours: bool) -> Assessment {
    let mut checks = Vec::new();
    let mut moves: Vec<Why> = Vec::new();
    let mut waiting_for = Vec::new();
    let mut actions = Vec::new();

    // a move of ours that was left running, and the stop of it
    let moving_kind = |k: &str| match k {
        "rotator" => dev.rotator.as_ref().is_some_and(|r| r.moving),
        // a focuser and a wheel are not stopped; a park or a home is left to finish by itself (the night is over: nothing of ours is added to it)
        "focuser" | "wheel" | "park" | "home" => false,
        _ => dev.mount.as_ref().is_some_and(|m| m.slewing),
    };
    let mut stopped_kinds: Vec<&str> = Vec::new();
    for m in &run.open_motions {
        if moving_kind(&m.kind) && !stopped_kinds.contains(&m.kind.as_str()) {
            stopped_kinds.push(&m.kind);
            if stop_ours {
                actions.push(Action::StopMove { kind: m.kind.clone() });
            }
        }
    }
    let left = !stopped_kinds.is_empty();
    checks.push(if run.open_motions.is_empty() { check("left_motion", "not_applicable", None) } else if left { check("left_motion", "failed", Some("moving")) } else { check("left_motion", "passed", None) });

    // the mount
    if !run.had_mount {
        checks.push(check("mount", "not_applicable", None));
    } else {
        match &dev.mount {
            Some(m) if m.link_up => {
                let flip_due = matches!((run.flip_limit_min, m.minutes_to_meridian), (Some(l), Some(t)) if t <= -l);
                let why = if m.position_untrusted { Some("position_untrusted") } else if m.parked { Some("parked") } else if m.at_home { Some("at_home") } else if m.slewing { Some("moving") } else if !m.tracking { Some("not_tracking") } else if flip_due { Some("flip_due") } else { None };
                match why {
                    Some(w) => {
                        moves.push(Why::MountMustMove);
                        checks.push(check("mount", "failed", Some(w)));
                    }
                    None => checks.push(check("mount", "passed", None)),
                }
                if flip_due && m.tracking {
                    actions.push(Action::TrackingOff);
                }
            }
            _ => {
                moves.push(Why::MountNotConnected);
                checks.push(check("mount", "failed", Some("not_connected")));
            }
        }
    }

    // the rotator
    if !run.had_rotator {
        checks.push(check("rotator", "not_applicable", None));
    } else {
        match &dev.rotator {
            None => {
                moves.push(Why::RotatorNotConnected);
                checks.push(check("rotator", "failed", Some("not_connected")));
            }
            Some(r) if r.moving => {
                moves.push(Why::RotatorMustMove);
                checks.push(check("rotator", "failed", Some("moving")));
            }
            Some(r) => match run.wanted_rotator_deg {
                Some(w) if angle_off(r.angle_deg, w) > ROTATOR_BAND_DEG => {
                    moves.push(Why::RotatorMustMove);
                    checks.push(check("rotator", "failed", Some("off_angle")));
                }
                Some(_) => checks.push(check("rotator", "passed", None)),
                None => checks.push(check("rotator", "not_applicable", Some("no_angle_in_the_run"))),
            },
        }
    }

    // the cooler: only a run that cooled has a target
    match run.cooler_target_c {
        None => checks.push(check("cooler", "not_applicable", None)),
        Some(t) => match &dev.cooler {
            Some(c) if c.available => {
                let on_at_target = c.on && c.target_c.is_some_and(|x| (x - t).abs() < 0.5);
                if !on_at_target {
                    actions.push(Action::CoolTo { target_c: t });
                }
                let near = c.temp_c.is_some_and(|x| (x - t).abs() <= COOLER_BAND_C);
                if on_at_target && near && settled_s >= COOLER_HOLD_S {
                    checks.push(check("cooler", "passed", None));
                } else {
                    waiting_for.push("cooler_settling");
                    checks.push(check("cooler", "waiting", Some("cooling")));
                }
            }
            _ => {
                waiting_for.push("camera");
                checks.push(check("cooler", "waiting", Some("no_camera")));
            }
        },
    }
    Assessment { checks, moves, waiting_for, actions }
}

// ---- what the person sees ----------------------------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Serialize, schemars::JsonSchema)]
pub struct RunRecovery {
    pub run_id: String,
    /// `checking`, `waiting_for_resume` (something has to move), `waiting_for` (something goes on by itself), `no_executor` (nothing has to move,
    /// this build cannot carry the run on yet).
    pub phase: &'static str,
    pub cause: String,
    pub gap_s: Option<f64>,
    pub headline: String,
    pub headline_key: String,
    pub headline_params: Map<String, Value>,
    pub checks: Vec<Check>,
    /// The `Why` words of what has to move, in order: `mount_must_move`, `rotator_must_move`, `mount_not_connected`...
    pub will_move: Vec<String>,
    pub waiting_for: Vec<String>,
    /// Message ids of the words above, for the page to translate (ADR 0053): `cause_key` is `run.recovery.cause.<cause>`, each of `will_move_keys` and
    /// `waiting_for_keys` is `run.recovery.word.<word>`, in the same order as `will_move` and `waiting_for`. The English text of each is in the catalog.
    pub cause_key: String,
    pub will_move_keys: Vec<String>,
    pub waiting_for_keys: Vec<String>,
    /// What the cooler was asked and where it is, while the run cools.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cooler: Option<CoolerProgress>,
    /// "Go back to the plan": the moment the computer goes back to the plan's target by itself unless a person says Wait (`POST /api/run/{id}/wait`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grace_until_unix: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, schemars::JsonSchema)]
pub struct CoolerProgress {
    pub target_c: f64,
    pub temp_c: Option<f64>,
}

/// The message id of a cause (`power_cut`, `reboot`, `service_restart`, `crash`, `mount_fault`, `camera_stalled`, `on_error_wait`).
pub fn cause_key(cause: &str) -> String {
    format!("run.recovery.cause.{cause}")
}

/// The message id of a word of `will_move` or `waiting_for` (`mount_must_move`, `cooler_settling`, ...).
pub fn word_key(word: &str) -> String {
    format!("run.recovery.word.{word}")
}

fn word_keys(words: &[String]) -> Vec<String> {
    words.iter().map(|w| word_key(w)).collect()
}

/// The run carried on by itself after a restart (`status.run_carried_on`): nothing had to move. Kept until the run ends or another starts.
#[derive(Clone, Debug, PartialEq, Serialize, schemars::JsonSchema)]
pub struct CarriedOn {
    pub run_id: String,
    pub cause: String,
    pub cause_key: String,
    pub gap_s: Option<f64>,
    pub at_unix: f64,
    pub message: String,
    pub message_key: String,
    pub message_params: Map<String, Value>,
}

pub fn carried_on(run_id: &str, cause: &str, gap_s: Option<f64>, at_unix: f64) -> CarriedOn {
    let word = crate::msg::render(&cause_key(cause), &[]);
    let p = [("cause", word.clone())];
    CarriedOn { run_id: run_id.to_string(), cause: cause.to_string(), cause_key: cause_key(cause), gap_s, at_unix, message: crate::msg::keyed("run.carried_on", &[("cause", word)]), message_key: "run.carried_on".to_string(), message_params: params_of(&p) }
}

fn params_of(params: &[(&str, String)]) -> Map<String, Value> {
    params.iter().map(|(k, v)| (k.to_string(), Value::String(v.clone()))).collect()
}

/// What the page reads while a run waits after a mount fault (`planrun.rs`): the mount did not do what it was told, only stops were sent, and a person
/// must look. `will_move` has `mount_must_move` (Resume sends the Go to again and asks the person to confirm) and one `end_<step>_not_done` word for each
/// moving step of the End that was not done.
pub fn fault_wait_view(run_id: &str, why: &str, will_move: Vec<String>) -> RunRecovery {
    let p = [("why", why.to_string())];
    RunRecovery {
        run_id: run_id.to_string(),
        phase: "waiting_for_resume",
        cause: "mount_fault".to_string(),
        gap_s: None,
        headline: crate::msg::keyed("run.recovery.mount_fault", &[("why", why.to_string())]),
        headline_key: "run.recovery.mount_fault".to_string(),
        headline_params: params_of(&p),
        checks: vec![],
        cause_key: cause_key("mount_fault"),
        will_move_keys: word_keys(&will_move),
        will_move,
        waiting_for: vec![],
        waiting_for_keys: vec![],
        cooler: None,
        grace_until_unix: None,
    }
}

/// What the page reads while a run waits because the camera is stuck inside its driver (`stallwatch.rs`): nothing has to move, a person looks at the camera.
pub fn stall_wait_view(run_id: &str, seconds: u32) -> RunRecovery {
    let p = [("seconds", seconds.to_string())];
    RunRecovery {
        run_id: run_id.to_string(),
        phase: "waiting_for_resume",
        cause: "camera_stalled".to_string(),
        gap_s: None,
        headline: crate::msg::keyed("run.recovery.camera_stalled", &[("seconds", seconds.to_string())]),
        headline_key: "run.recovery.camera_stalled".to_string(),
        headline_params: params_of(&p),
        checks: vec![],
        cause_key: cause_key("camera_stalled"),
        will_move_keys: vec![],
        will_move: vec![],
        waiting_for: vec![],
        waiting_for_keys: vec![],
        cooler: None,
        grace_until_unix: None,
    }
}

/// What the page reads while a run waits because the plan said `wait` for the failure of a target (`on_error.then`): nothing is moved, a person looks.
pub fn policy_wait_view(run_id: &str, target: &str) -> RunRecovery {
    let p = [("target", target.to_string())];
    RunRecovery {
        run_id: run_id.to_string(),
        phase: "waiting_for_resume",
        cause: "on_error_wait".to_string(),
        gap_s: None,
        headline: crate::msg::keyed("run.recovery.on_error_wait", &[("target", target.to_string())]),
        headline_key: "run.recovery.on_error_wait".to_string(),
        headline_params: params_of(&p),
        checks: vec![],
        cause_key: cause_key("on_error_wait"),
        will_move_keys: vec![],
        will_move: vec![],
        waiting_for: vec![],
        waiting_for_keys: vec![],
        cooler: None,
        grace_until_unix: None,
    }
}

/// A run that was paused when the box stopped: it stays paused, and Resume goes to the target again.
pub fn paused_view(mut v: RunRecovery) -> RunRecovery {
    v.phase = "waiting_for_resume";
    v.headline = crate::msg::keyed("run.recovery.paused", &[]);
    v.headline_key = "run.recovery.paused".to_string();
    v.headline_params = Map::new();
    v.will_move = vec!["mount_must_move".to_string()];
    v.will_move_keys = word_keys(&v.will_move);
    v
}

pub fn view(run_id: &str, cause: &str, gap_s: Option<f64>, a: Option<&Assessment>, dev: &DeviceFacts, run: &RunFacts) -> RunRecovery {
    // each call names its key as a literal (the catalog test reads them)
    let (phase, headline, headline_key, params): (&'static str, String, &str, Vec<(&str, String)>) = match a {
        None => {
            let p = [("cause", cause.to_string())];
            ("checking", crate::msg::keyed("run.recovery.checking", &[("cause", cause.to_string())]), "run.recovery.checking", p.to_vec())
        }
        Some(a) if !a.moves.is_empty() => ("waiting_for_resume", crate::msg::keyed("run.recovery.waiting", &[]), "run.recovery.waiting", vec![]),
        Some(a) if !a.waiting_for.is_empty() => {
            let p = [("what", a.waiting_for.join(", "))];
            ("waiting_for", crate::msg::keyed("run.recovery.waiting_for", &[("what", a.waiting_for.join(", "))]), "run.recovery.waiting_for", p.to_vec())
        }
        Some(_) => ("no_executor", crate::msg::keyed("run.recovery.no_executor", &[]), "run.recovery.no_executor", vec![]),
    };
    let (headline_key, headline_params) = (headline_key.to_string(), params_of(&params));
    let will_move: Vec<String> = a.map(|a| a.moves.iter().map(|w| w.word().to_string()).collect()).unwrap_or_default();
    let waiting_for: Vec<String> = a.map(|a| a.waiting_for.iter().map(|s| s.to_string()).collect()).unwrap_or_default();
    RunRecovery {
        run_id: run_id.to_string(),
        phase,
        cause: cause.to_string(),
        gap_s,
        headline,
        headline_key,
        headline_params,
        checks: a.map(|a| a.checks.clone()).unwrap_or_default(),
        cause_key: cause_key(cause),
        will_move_keys: word_keys(&will_move),
        will_move,
        waiting_for_keys: word_keys(&waiting_for),
        waiting_for,
        cooler: run.cooler_target_c.map(|t| CoolerProgress { target_c: t, temp_c: dev.cooler.as_ref().and_then(|c| c.temp_c) }),
        grace_until_unix: None,
    }
}

// ---- the devices (a trait, so that tests have fakes) -----------------------------------------------------------------------------------------

#[allow(async_fn_in_trait)]
pub trait Rig {
    async fn read(&self) -> DeviceFacts;
    /// Does one action. The stop of a move, tracking off, the cooler: nothing else is ever sent.
    async fn act(&self, a: &Action) -> Result<(), String>;
    /// Waits `d`; `false` ends the watch (the process is going down, a test is over).
    async fn pause(&self, d: Duration) -> bool;
    /// An event of the box's journal (`run_recovery_check`, `run_left_motion_stopped`...).
    fn event(&self, name: &str, detail: Value);
    /// Where the person reads it.
    fn show(&self, v: Option<RunRecovery>);
    /// Nothing has to move and the clock is good: take the run up again by itself (S6 part 2, `runresume.rs`). `true`: it was taken up, the prologue's
    /// job is over. The default (a fake, a build with no executor) does not: the run waits as it did.
    async fn carry_on(&self, _run_id: &str) -> bool {
        false
    }
    /// The run was taken up again by itself (`carry_on` answered `true`): where the person reads that it did (`status.run_carried_on`).
    fn carried_on(&self, _c: CarriedOn) {}
    /// The run waits because the mount or the rotator must move: start the pre-authorised chain, if the run has one (it returns at once).
    fn go_back_to_the_plan(&self, _run_id: &str) {}
}

/// What the start left for the prologue: the run and what was decided without the devices.
#[derive(Clone, Debug, PartialEq)]
pub struct Pending {
    pub run_id: String,
    pub cause: &'static str,
    pub gap_s: Option<f64>,
    /// The facts `decide` was given at start (the moves are replaced by what the devices say).
    pub facts: Facts,
}

pub struct Config {
    pub device_wait_s: f64,
    pub poll_s: f64,
    /// Keep looking while the run waits (the cooler, the flip limit). False: look once.
    pub watch: bool,
}

impl Default for Config {
    fn default() -> Config {
        Config { device_wait_s: DEVICE_WAIT_S, poll_s: WATCH_POLL_S, watch: true }
    }
}

fn t() -> String {
    crate::runrec::now_utc()
}

fn fields(v: Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap_or_default()
}

/// One line, written through a journal opened for it and closed again: the night runner may start another run (and end this one) at any time, so
/// no handle is kept. Only while the run is still the active one and still waiting.
pub(crate) fn line(store: &RunStore, run_id: &str, k: &str, f: Value, how: Sync) -> bool {
    let Loaded::Run(found) = store.load_active() else { return false };
    if found.run_id != run_id || !matches!(found.state.status.as_str(), "waiting_for_resume" | "paused") {
        return false;
    }
    let _one = crate::runstore::ONE_LINE.lock().unwrap_or_else(|e| e.into_inner());
    let Ok(mut j) = Journal::open_on(store.fs(), &store.journal_path(run_id)) else { return false };
    j.append(&t(), k, fields(f), how).is_ok()
}

pub(crate) fn still_waiting(store: &RunStore, run_id: &str) -> bool {
    matches!(store.load_active(), Loaded::Run(f) if f.run_id == run_id && matches!(f.state.status.as_str(), "waiting_for_resume" | "paused"))
}

#[derive(Debug, PartialEq)]
pub struct Done {
    pub decision: Decision,
    pub assessment: Assessment,
    pub actions_done: Vec<&'static str>,
}

/// The prologue: wait for the devices, read them, do what it may, decide, write it. Returns what it decided; with `watch` it then goes on looking
/// until the run is no longer waiting.
pub async fn prologue<R: Rig>(rig: &R, store: &RunStore, p: &Pending, cfg: &Config) -> Option<Done> {
    let Ok(read) = read_journal_on(store.fs().as_ref(), &store.journal_path(&p.run_id)) else { return None };
    let run = RunFacts::from_entries(&read.entries);
    rig.show(Some(view(&p.run_id, p.cause, p.gap_s, None, &DeviceFacts::default(), &run)));
    rig.event("run_recovery_started", json!({"run": p.run_id, "cause": p.cause}));

    // the devices come up by themselves after a start: wait for the ones the run had, up to the limit
    let mut waited = 0.0;
    let mut dev = rig.read().await;
    let ready = |d: &DeviceFacts| (!run.had_mount || d.mount.as_ref().is_some_and(|m| m.link_up)) && (!run.had_rotator || d.rotator.is_some()) && (run.cooler_target_c.is_none() || d.cooler.is_some());
    while !ready(&dev) && waited < cfg.device_wait_s {
        if !rig.pause(Duration::from_secs_f64(cfg.poll_s.min(5.0))).await {
            return None;
        }
        waited += cfg.poll_s.min(5.0);
        dev = rig.read().await;
    }

    let mut settled = 0.0;
    let mut a = assess(&run, &dev, settled, true);
    let mut done: Vec<&'static str> = Vec::new();
    // the first pass: act, then look again
    if !a.actions.is_empty() {
        for act in a.actions.clone() {
            let r = rig.act(&act).await;
            crash_point!(points::PROLOGUE_AFTER_ACTION);
            let detail = match &act {
                Action::StopMove { kind } => json!({"action": act.word(), "kind": kind, "ok": r.is_ok()}),
                Action::CoolTo { target_c } => json!({"action": act.word(), "target_c": target_c, "ok": r.is_ok()}),
                Action::TrackingOff => json!({"action": act.word(), "ok": r.is_ok()}),
            };
            line(store, &p.run_id, "recovery_action", detail.clone(), Sync::Now);
            let name = if matches!(act, Action::StopMove { .. }) { "run_left_motion_stopped" } else { "run_recovery_action" };
            rig.event(name, detail);
            if r.is_ok() {
                done.push(act.word());
            }
        }
        dev = rig.read().await;
        a = assess(&run, &dev, settled, false);
    }
    for c in &a.checks {
        line(store, &p.run_id, "recovery_check", json!({"name": c.name, "state": c.state, "reason": c.reason}), Sync::Later);
        rig.event("run_recovery_check", json!({"name": c.name, "state": c.state, "reason": c.reason}));
    }
    crash_point!(points::PROLOGUE_AFTER_CHECKS);

    let mut facts = p.facts.clone();
    facts.moves = a.moves.clone();
    let decision = decide(&facts);
    let mut why: Vec<&str> = a.moves.iter().map(|w| w.word()).collect();
    let words = |a: &Assessment| -> Vec<&'static str> { a.waiting_for.clone() };
    if matches!(decision, Decision::CarryOn) && a.waiting_for.is_empty() {
        // the executor takes the run up again by itself: the line is written first (a cut here finds a run that waits, and carries on again)
        line(store, &p.run_id, "recovery_wait", json!({"why": ["carrying_on"], "waiting_for": []}), Sync::Now);
        if rig.carry_on(&p.run_id).await {
            rig.show(None);
            rig.carried_on(carried_on(&p.run_id, p.cause, p.gap_s, crate::night::unix_now()));
            return Some(Done { decision, assessment: a, actions_done: done });
        }
        why.push("no_executor");
    }
    if matches!(&decision, Decision::Wait(w) if !w.is_empty() && w.iter().all(|x| matches!(x, Why::MountMustMove | Why::RotatorMustMove))) {
        line(store, &p.run_id, "recovery_wait", json!({"why": why, "waiting_for": words(&a)}), Sync::Now);
        rig.show(Some(view(&p.run_id, p.cause, p.gap_s, Some(&a), &dev, &run)));
        rig.go_back_to_the_plan(&p.run_id);
    } else if matches!(decision, Decision::Wait(_) | Decision::CarryOn) {
        line(store, &p.run_id, "recovery_wait", json!({"why": why, "waiting_for": words(&a)}), Sync::Now);
    }
    let shown = |a: &Assessment, dev: &DeviceFacts| {
        let v = view(&p.run_id, p.cause, p.gap_s, Some(a), dev, &run);
        if decision == Decision::StayPaused { paused_view(v) } else { v }
    };
    rig.show(Some(shown(&a, &dev)));
    let out = Done { decision: decision.clone(), assessment: a.clone(), actions_done: done };
    if !cfg.watch || !matches!(decision, Decision::Wait(_) | Decision::CarryOn | Decision::StayPaused) {
        return Some(out);
    }

    // the run waits for the person: the cooler goes on, the flip limit is watched, nothing is moved
    let mut last = a;
    loop {
        if !rig.pause(Duration::from_secs_f64(cfg.poll_s)).await || !still_waiting(store, &p.run_id) {
            return Some(Done { decision, assessment: last, actions_done: out.actions_done });
        }
        dev = rig.read().await;
        let near = |d: &DeviceFacts| match (run.cooler_target_c, d.cooler.as_ref()) {
            (Some(t), Some(c)) => c.on && c.temp_c.is_some_and(|x| (x - t).abs() <= COOLER_BAND_C),
            _ => false,
        };
        settled = if near(&dev) { settled + cfg.poll_s } else { 0.0 };
        let now = assess(&run, &dev, settled, false);
        for act in &now.actions {
            let r = rig.act(act).await;
            rig.event("run_recovery_action", json!({"action": act.word(), "ok": r.is_ok()}));
            line(store, &p.run_id, "recovery_action", json!({"action": act.word(), "ok": r.is_ok()}), Sync::Now);
        }
        if now != last {
            if now.moves == last.moves && now.waiting_for != last.waiting_for {
                line(store, &p.run_id, "recovery_wait", json!({"why": now.moves.iter().map(|w| w.word()).collect::<Vec<_>>(), "waiting_for": now.waiting_for}), Sync::Now);
            }
            rig.show(Some(shown(&now, &dev)));
            last = now;
        }
    }
}

// ---- the real devices ---------------------------------------------------------------------------------------------------------------------

/// The engine's own status and commands.
pub struct EngineRig {
    pub engine: crate::engine::Handle,
    pub night: std::sync::Arc<crate::night::Night>,
    /// The box's state: set in the server, so that a run can be taken up again by itself. `None` (a test): the run waits.
    pub app: Option<crate::api::AppState>,
}

pub fn facts_of(st: &crate::status::Status) -> DeviceFacts {
    DeviceFacts {
        mount: st.mount.as_ref().map(|m| MountFacts {
            link_up: m.link_up,
            tracking: m.tracking,
            slewing: m.slewing == Some(true) || st.goto.is_some(),
            parked: m.park == Some(skyctl_core::ParkState::Parked),
            at_home: m.at_home == Some(true),
            position_untrusted: m.power_on_doubt == Some("position"),
            minutes_to_meridian: m.pointing.as_ref().and_then(|p| p.minutes_to_meridian),
        }),
        rotator: st.rotator.as_ref().map(|r| RotatorFacts { angle_deg: r.angle_deg, moving: r.moving }),
        cooler: st.camera.as_ref().map(|c| CoolerFacts { available: c.cooler.available, on: c.cooler.on, target_c: c.cooler.target_c, temp_c: c.cooler.temp_c }),
    }
}

impl Rig for EngineRig {
    async fn read(&self) -> DeviceFacts {
        facts_of(&self.engine.status_now())
    }
    async fn act(&self, a: &Action) -> Result<(), String> {
        use crate::engine::Command;
        let cmd = match a {
            Action::StopMove { kind } if kind == "rotator" => Command::RotatorHalt,
            Action::StopMove { .. } => Command::MountStop,
            Action::TrackingOff => Command::MountTracking { enabled: Some(false), rate: None },
            Action::CoolTo { target_c } => Command::SetCooler { req: skyctl_core::CoolerRequest { on: Some(true), target_c: Some(*target_c), fan: None, heater: None } },
        };
        self.engine.call(cmd).await.map(|_| ())
    }
    async fn pause(&self, d: Duration) -> bool {
        tokio::time::sleep(d).await;
        // a run that is going again (a Resume, or a new one) is not the prologue's to watch, even when it is paused
        !self.night.plan_status().is_some_and(|p| p.phase == "running")
    }
    fn event(&self, name: &str, detail: Value) {
        self.engine.journal.append(json!({"t": chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true), "event": name, "detail": detail}));
    }
    fn show(&self, v: Option<RunRecovery>) {
        let mut g = self.night.recovery.lock().unwrap_or_else(|e| e.into_inner());
        // the grace of the pre-authorised chain belongs to the run, not to one reading of the devices
        let grace = g.as_ref().and_then(|r| r.grace_until_unix);
        *g = v.map(|mut r| {
            r.grace_until_unix = r.grace_until_unix.or(grace);
            r
        });
    }
    fn go_back_to_the_plan(&self, run_id: &str) {
        let Some(st) = self.app.clone() else { return };
        let id = run_id.to_string();
        let night_k = self.night.clone();
        crate::bgtasks::spawn(&night_k.clone(), async move {
            let _ = crate::unattended::chain(st, id, crate::unattended::Limits::default()).await;
        });
    }
    fn carried_on(&self, c: CarriedOn) {
        *self.night.carried_on.lock().unwrap_or_else(|e| e.into_inner()) = Some(c);
    }
    async fn carry_on(&self, run_id: &str) -> bool {
        let Some(st) = self.app.clone() else { return false };
        match crate::runresume::resume(st, run_id, crate::runresume::How::CarryOn).await {
            Ok(_) => true,
            Err(e) => {
                self.event("run_carry_on_refused", json!({"run": run_id, "why": e.key()}));
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn every_word_the_page_can_read_has_a_message_in_the_catalog_and_the_carry_on_notice_says_the_cause() {
        use crate::runrec::Why;
        let whys = [Why::BootLoop, Why::ClockDoubtful, Why::MountMustMove, Why::RotatorMustMove, Why::MountNotConnected, Why::RotatorNotConnected, Why::DevicesNotChecked, Why::MountFault];
        let mut words: Vec<String> = whys.iter().map(|w| w.word().to_string()).collect();
        words.extend(["cooler_settling", "camera", "end_park_not_done", "end_home_not_done"].map(String::from));
        for w in &words {
            let k = word_key(w);
            assert_ne!(crate::msg::render(&k, &[]), k, "{k} is not in the catalog");
        }
        for c in ["power_cut", "reboot", "service_restart", "crash", "mount_fault", "camera_stalled", "on_error_wait"] {
            let k = cause_key(c);
            assert_ne!(crate::msg::render(&k, &[]), k, "{k} is not in the catalog");
        }
        let n = carried_on("run_x", "power_cut", Some(95.0), 1.0);
        assert_eq!((n.cause_key.as_str(), n.message_key.as_str()), ("run.recovery.cause.power_cut", "run.carried_on"));
        assert_eq!(n.message, "The computer restarted (power cut) and the run carried on by itself: nothing had to move.");
        assert_eq!(n.message_params["cause"], "power cut");
    }
    use super::*;
    use crate::crashpoints::{self, arm, catch};
    use crate::runrec::{recover, Boot, RunLog};
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::path::{Path, PathBuf};

    fn d_state(s: &RunStore) -> PathBuf { s.root_for_tests() }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("skyctl-runcheck-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn good_mount() -> MountFacts {
        MountFacts { link_up: true, tracking: true, slewing: false, parked: false, at_home: false, position_untrusted: false, minutes_to_meridian: Some(60.0) }
    }

    fn run_facts() -> RunFacts {
        RunFacts { had_mount: true, had_rotator: true, wanted_rotator_deg: Some(90.0), cooler_target_c: None, flip_limit_min: Some(10.0), open_motions: vec![] }
    }

    fn all_good() -> DeviceFacts {
        DeviceFacts { mount: Some(good_mount()), rotator: Some(RotatorFacts { angle_deg: 90.2, moving: false }), cooler: None }
    }

    fn state_of(a: &Assessment, name: &str) -> (&'static str, Option<&'static str>) {
        let c = a.checks.iter().find(|c| c.name == name).unwrap();
        (c.state, c.reason)
    }

    #[test]
    fn the_mount_and_the_rotator_that_are_where_they_were_need_no_move() {
        let a = assess(&run_facts(), &all_good(), 0.0, true);
        assert!(a.moves.is_empty() && a.actions.is_empty() && a.waiting_for.is_empty(), "{a:?}");
        assert_eq!(state_of(&a, "mount"), ("passed", None));
        assert_eq!(state_of(&a, "rotator"), ("passed", None));
    }

    #[test]
    fn each_way_the_mount_can_be_elsewhere_is_a_move_with_its_reason() {
        let cases: Vec<(&str, Box<dyn Fn(&mut MountFacts)>)> = vec![
            ("parked", Box::new(|m| m.parked = true)),
            ("at_home", Box::new(|m| m.at_home = true)),
            ("position_untrusted", Box::new(|m| m.position_untrusted = true)),
            ("not_tracking", Box::new(|m| m.tracking = false)),
            ("moving", Box::new(|m| m.slewing = true)),
            ("flip_due", Box::new(|m| m.minutes_to_meridian = Some(-11.0))),
        ];
        for (why, f) in cases {
            let mut d = all_good();
            f(d.mount.as_mut().unwrap());
            let a = assess(&run_facts(), &d, 0.0, true);
            assert_eq!(a.moves, vec![Why::MountMustMove], "{why}");
            assert_eq!(state_of(&a, "mount"), ("failed", Some(why)));
        }
        let mut d = all_good();
        d.mount = None;
        assert_eq!(assess(&run_facts(), &d, 0.0, true).moves, vec![Why::MountNotConnected]);
        // a run that never had a mount does not wait for one
        let mut r = run_facts();
        r.had_mount = false;
        assert!(assess(&r, &d, 0.0, true).moves.is_empty());
    }

    #[test]
    fn the_rotator_is_judged_against_the_angle_of_the_run_across_zero() {
        let mut r = run_facts();
        r.wanted_rotator_deg = Some(359.8);
        let mut d = all_good();
        d.rotator = Some(RotatorFacts { angle_deg: 0.1, moving: false });
        assert!(assess(&r, &d, 0.0, true).moves.is_empty(), "0.3 degrees apart across zero is where it was");
        d.rotator = Some(RotatorFacts { angle_deg: 5.0, moving: false });
        assert_eq!(assess(&r, &d, 0.0, true).moves, vec![Why::RotatorMustMove]);
        d.rotator = None;
        assert_eq!(assess(&r, &d, 0.0, true).moves, vec![Why::RotatorNotConnected]);
        r.wanted_rotator_deg = None;
        d.rotator = Some(RotatorFacts { angle_deg: 5.0, moving: false });
        assert_eq!(state_of(&assess(&r, &d, 0.0, true), "rotator").0, "not_applicable");
    }

    #[test]
    fn a_park_or_home_left_running_is_left_to_finish_and_the_mount_still_has_to_be_dealt_with() {
        let mut d = all_good();
        d.mount.as_mut().unwrap().slewing = true;
        for kind in ["park", "home"] {
            let mut r = run_facts();
            r.open_motions = vec![OpenMotion { id: "p1".into(), kind: kind.into() }];
            let a = assess(&r, &d, 0.0, true);
            assert!(a.actions.is_empty(), "{kind}: nothing of ours is added to a park");
            assert_eq!(a.moves, vec![Why::MountMustMove], "{kind}");
        }
    }

    #[test]
    fn a_move_of_ours_is_stopped_and_one_that_is_not_ours_is_left_alone() {
        let mut d = all_good();
        d.mount.as_mut().unwrap().slewing = true;
        // no intent in the journal: nothing is sent (ADR 0030), the mount still has to be dealt with by the person
        let a = assess(&run_facts(), &d, 0.0, true);
        assert!(a.actions.is_empty());
        assert_eq!(a.moves, vec![Why::MountMustMove]);
        // an open intent: the stop
        let mut r = run_facts();
        r.open_motions = vec![OpenMotion { id: "m1".into(), kind: "pad".into() }];
        assert_eq!(assess(&r, &d, 0.0, true).actions, vec![Action::StopMove { kind: "pad".into() }]);
        assert!(assess(&r, &d, 0.0, false).actions.is_empty(), "only the first pass stops it");
        // an open intent of a mount that is not moving: nothing to stop
        assert!(assess(&r, &all_good(), 0.0, true).actions.is_empty());
        // the rotator's own move is halted by the rotator's halt
        r.open_motions = vec![OpenMotion { id: "m2".into(), kind: "rotator".into() }];
        let mut d = all_good();
        d.rotator.as_mut().unwrap().moving = true;
        assert_eq!(assess(&r, &d, 0.0, true).actions, vec![Action::StopMove { kind: "rotator".into() }]);
    }

    #[test]
    fn tracking_goes_off_only_past_the_flip_limit_of_the_run() {
        let mut d = all_good();
        d.mount.as_mut().unwrap().minutes_to_meridian = Some(-12.0);
        assert!(assess(&run_facts(), &d, 0.0, false).actions.contains(&Action::TrackingOff));
        let mut r = run_facts();
        r.flip_limit_min = None;
        assert!(assess(&r, &d, 0.0, false).actions.is_empty(), "a plan with no flip has no limit of its own to enforce");
        d.mount.as_mut().unwrap().minutes_to_meridian = Some(-5.0);
        assert!(assess(&run_facts(), &d, 0.0, false).actions.is_empty());
    }

    #[test]
    fn the_cooler_is_asked_only_for_a_run_that_cooled_and_is_ready_after_a_minute_in_the_band() {
        let mut r = run_facts();
        let mut d = all_good();
        d.cooler = Some(CoolerFacts { available: true, on: false, target_c: None, temp_c: Some(20.0) });
        assert!(assess(&r, &d, 0.0, true).actions.is_empty(), "a run that never cooled is not given a cooler");
        r.cooler_target_c = Some(-10.0);
        let a = assess(&r, &d, 0.0, true);
        assert_eq!(a.actions, vec![Action::CoolTo { target_c: -10.0 }]);
        assert_eq!(a.waiting_for, vec!["cooler_settling"]);
        assert!(a.moves.is_empty(), "cooling is not a move");
        d.cooler = Some(CoolerFacts { available: true, on: true, target_c: Some(-10.0), temp_c: Some(-9.5) });
        assert!(assess(&r, &d, 0.0, false).actions.is_empty(), "already asked");
        assert_eq!(assess(&r, &d, 59.0, false).waiting_for, vec!["cooler_settling"]);
        assert!(assess(&r, &d, 60.0, false).waiting_for.is_empty());
        d.cooler = None;
        assert_eq!(assess(&r, &d, 0.0, false).waiting_for, vec!["camera"]);
    }

    /// Property test 6: for every combination of check results, the decision is the table's, and a decision to carry on never holds a move or a
    /// stop of the mount, and never switches tracking off (a flip due is a move).
    #[test]
    fn the_decision_table_holds_over_every_combination_and_carry_on_moves_nothing() {
        let bools = [false, true];
        let mut n = 0;
        for &parked in &bools { for &home in &bools { for &track in &bools { for &slew in &bools { for &mtm in &[Some(60.0), Some(-30.0), None] {
        for &rot in &[None, Some((90.0, false)), Some((10.0, false)), Some((90.0, true))] {
        for &cool in &[None, Some((true, true, -10.0)), Some((false, false, 20.0))] {
        for &intent in &bools { for &mount_up in &bools {
            n += 1;
            let mut r = run_facts();
            r.cooler_target_c = cool.map(|_| -10.0);
            if intent { r.open_motions = vec![OpenMotion { id: "x".into(), kind: "goto".into() }]; }
            let d = DeviceFacts {
                mount: mount_up.then(|| MountFacts { link_up: true, tracking: track, slewing: slew, parked, at_home: home, position_untrusted: false, minutes_to_meridian: mtm }),
                rotator: rot.map(|(a, m)| RotatorFacts { angle_deg: a, moving: m }),
                cooler: cool.map(|(av, on, t)| CoolerFacts { available: av, on, target_c: on.then_some(-10.0), temp_c: Some(t) }),
            };
            let a = assess(&r, &d, 0.0, true);
            let mount_ok = mount_up && !parked && !home && track && !slew && !matches!(mtm, Some(m) if m <= -10.0);
            let rot_ok = matches!(rot, Some((a, false)) if (a - 90.0f64).abs() < 0.5);
            assert_eq!(a.moves.is_empty(), mount_ok && rot_ok, "mount_ok {mount_ok} rot_ok {rot_ok}: {a:?}");
            let facts = Facts { status: "running".into(), now_unix: Some(100.0), night_ends_unix: 1000.0, resumes_without_frame: 0, moves: a.moves.clone() };
            match decide(&facts) {
                Decision::CarryOn => {
                    assert!(a.moves.is_empty());
                    assert!(!a.actions.contains(&Action::TrackingOff), "{a:?}");
                    assert!(a.actions.iter().all(|x| matches!(x, Action::CoolTo { .. }) || matches!(x, Action::StopMove { .. })), "{a:?}");
                }
                Decision::Wait(w) => assert_eq!(w, a.moves),
                other => panic!("{other:?}"),
            }
        }}}}}}}}}
        assert!(n > 1000);
    }

    // ---- the prologue on fake devices --------------------------------------------------------------------------------------------------

    struct Fake {
        reads: RefCell<VecDeque<DeviceFacts>>,
        last: RefCell<DeviceFacts>,
        acts: RefCell<Vec<Action>>,
        events: RefCell<Vec<String>>,
        shown: RefCell<Vec<RunRecovery>>,
        pauses_left: RefCell<u32>,
        /// what a read shows after an action of this kind
        after: Box<dyn Fn(&Action, &mut DeviceFacts, &mut VecDeque<DeviceFacts>)>,
    }

    impl Fake {
        fn new(d: DeviceFacts, pauses: u32) -> Fake {
            Fake { reads: RefCell::new(VecDeque::new()), last: RefCell::new(d), acts: RefCell::new(vec![]), events: RefCell::new(vec![]), shown: RefCell::new(vec![]), pauses_left: RefCell::new(pauses), after: Box::new(|_, _, _| {}) }
        }
    }

    impl Rig for Fake {
        async fn read(&self) -> DeviceFacts {
            if let Some(d) = self.reads.borrow_mut().pop_front() {
                *self.last.borrow_mut() = d;
            }
            self.last.borrow().clone()
        }
        async fn act(&self, a: &Action) -> Result<(), String> {
            self.acts.borrow_mut().push(a.clone());
            (self.after)(a, &mut self.last.borrow_mut(), &mut self.reads.borrow_mut());
            Ok(())
        }
        async fn pause(&self, _d: Duration) -> bool {
            let mut n = self.pauses_left.borrow_mut();
            if *n == 0 { return false; }
            *n -= 1;
            true
        }
        fn event(&self, name: &str, _d: Value) {
            self.events.borrow_mut().push(name.to_string());
        }
        fn show(&self, v: Option<RunRecovery>) {
            if let Some(v) = v { self.shown.borrow_mut().push(v); }
        }
    }

    fn block_on<F: std::future::Future>(f: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(f)
    }

    fn boot(id: &str) -> Boot {
        Boot { now_unix: chrono::Utc::now().timestamp() as f64, ntp_synced: true, boot_id: id.into() }
    }

    /// A run the power cut: a journal started on "boot-a", with the lines `extra` after `run_started`, then a restart on "boot-b".
    fn cut_run(dir: &Path, started: Value, extra: &[(&str, Value)]) -> (RunStore, Pending) {
        let store = RunStore::new(dir.join("state"));
        let data = dir.join("data");
        std::fs::create_dir_all(&data).unwrap();
        let log = RunLog::start(RunStore::new(d_state(&store)), data.clone(), &crate::rundoc::Document::new(), fields(started), "boot-a").unwrap();
        let run_id = log.run_id.clone();
        drop(log);
        let mut j = Journal::open_on(store.fs(), &store.journal_path(&run_id)).unwrap();
        for (k, v) in extra {
            j.append(&t(), k, fields(v.clone()), Sync::Now).unwrap();
        }
        drop(j);
        let r = recover(&store, &data, &boot("boot-b")).unwrap();
        (store, r.pending.expect("the run waits for the devices to be looked at"))
    }

    fn journal_kinds(store: &RunStore, id: &str) -> Vec<String> {
        crate::runstore::read_journal(&store.journal_path(id)).unwrap().entries.iter().map(|e| e.k.clone()).collect()
    }

    fn cfg() -> Config {
        Config { device_wait_s: 10.0, poll_s: 5.0, watch: false }
    }

    #[test]
    fn a_mount_at_home_makes_the_run_wait_for_resume_and_nothing_is_sent() {
        let d = tmp("home");
        let (store, p) = cut_run(&d, json!({"had_mount": true, "had_rotator": false}), &[]);
        let mut dev = all_good();
        dev.mount.as_mut().unwrap().at_home = true;
        let rig = Fake::new(dev, 0);
        let done = block_on(prologue(&rig, &store, &p, &cfg())).unwrap();
        assert_eq!(done.decision, Decision::Wait(vec![Why::MountMustMove]));
        assert!(rig.acts.borrow().is_empty(), "reads only");
        let kinds = journal_kinds(&store, &p.run_id);
        assert!(kinds.contains(&"recovery_check".to_string()));
        let shown = rig.shown.borrow();
        assert_eq!(shown.first().unwrap().phase, "checking");
        let last = shown.last().unwrap();
        assert_eq!((last.phase, last.will_move.clone()), ("waiting_for_resume", vec!["mount_must_move".to_string()]));
        assert_eq!(last.headline_key, "run.recovery.waiting");
    }

    #[test]
    fn a_mount_that_tracks_and_a_rotator_in_place_wait_only_because_nothing_can_carry_on() {
        let d = tmp("ok");
        let (store, p) = cut_run(&d, json!({"had_mount": true, "had_rotator": true}), &[("motion_done", json!({"id": "r", "kind": "rotator", "target": 90.0}))]);
        let rig = Fake::new(all_good(), 0);
        let done = block_on(prologue(&rig, &store, &p, &cfg())).unwrap();
        assert_eq!(done.decision, Decision::CarryOn);
        assert!(rig.acts.borrow().is_empty());
        let e = crate::runstore::read_journal(&store.journal_path(&p.run_id)).unwrap().entries;
        let w = e.iter().rev().find(|e| e.k == "recovery_wait").unwrap();
        assert_eq!(w.fields["why"], json!(["no_executor"]));
        assert_eq!(rig.shown.borrow().last().unwrap().phase, "no_executor");
    }

    #[test]
    fn a_move_left_running_by_the_run_is_stopped_once_and_then_the_mount_is_judged_where_it_stopped() {
        let d = tmp("stale");
        let (store, p) = cut_run(&d, json!({"had_mount": true}), &[("motion_intent", json!({"id": "m1", "kind": "pad"}))]);
        let mut dev = all_good();
        dev.mount.as_mut().unwrap().slewing = true;
        let mut rig = Fake::new(dev, 0);
        rig.after = Box::new(|a, d, _| if let Action::StopMove { .. } = a { d.mount.as_mut().unwrap().slewing = false; });
        let done = block_on(prologue(&rig, &store, &p, &cfg())).unwrap();
        assert_eq!(*rig.acts.borrow(), vec![Action::StopMove { kind: "pad".into() }]);
        assert!(rig.events.borrow().contains(&"run_left_motion_stopped".to_string()));
        assert_eq!(done.decision, Decision::CarryOn, "stopped and tracking: nothing else has to move");
        assert!(journal_kinds(&store, &p.run_id).contains(&"recovery_action".to_string()));
    }

    #[test]
    fn a_move_with_no_intent_of_ours_is_never_touched() {
        let d = tmp("notours");
        let (store, p) = cut_run(&d, json!({"had_mount": true}), &[]);
        let mut dev = all_good();
        dev.mount.as_mut().unwrap().slewing = true;
        let rig = Fake::new(dev, 0);
        let done = block_on(prologue(&rig, &store, &p, &cfg())).unwrap();
        assert!(rig.acts.borrow().is_empty());
        assert_eq!(done.decision, Decision::Wait(vec![Why::MountMustMove]));
    }

    #[test]
    fn devices_that_never_come_up_are_said_not_connected_after_the_wait() {
        let d = tmp("absent");
        let (store, p) = cut_run(&d, json!({"had_mount": true, "had_rotator": true}), &[]);
        let rig = Fake::new(DeviceFacts::default(), 100);
        let done = block_on(prologue(&rig, &store, &p, &cfg())).unwrap();
        assert_eq!(done.decision, Decision::Wait(vec![Why::MountNotConnected, Why::RotatorNotConnected]));
        // and a mount that comes up on the second read is found
        let d = tmp("late");
        let (store, p) = cut_run(&d, json!({"had_mount": true}), &[]);
        let rig = Fake::new(DeviceFacts::default(), 100);
        rig.reads.borrow_mut().push_back(DeviceFacts::default());
        rig.reads.borrow_mut().push_back(all_good());
        assert_eq!(block_on(prologue(&rig, &store, &p, &cfg())).unwrap().decision, Decision::CarryOn);
    }

    #[test]
    fn a_doubtful_clock_still_waits_with_its_reason_first() {
        let d = tmp("clock");
        let store = RunStore::new(d.join("state"));
        let data = d.join("data");
        std::fs::create_dir_all(&data).unwrap();
        let log = RunLog::start(RunStore::new(d_state(&store)), data.clone(), &crate::rundoc::Document::new(), fields(json!({"had_mount": true})), "boot-a").unwrap();
        let id = log.run_id.clone();
        drop(log);
        let mut b = boot("boot-b");
        b.ntp_synced = false;
        b.now_unix -= 3.0 * 86400.0; // behind the run's last line
        let r = recover(&store, &data, &b).unwrap();
        let rig = Fake::new(all_good(), 0);
        let done = block_on(prologue(&rig, &store, &r.pending.unwrap(), &cfg())).unwrap();
        assert_eq!(done.decision, Decision::Wait(vec![Why::ClockDoubtful]));
        assert!(journal_kinds(&store, &id).contains(&"recovery_wait".to_string()));
    }

    #[test]
    fn the_cooler_is_brought_back_while_the_run_waits_and_the_tracking_goes_off_at_the_limit() {
        let d = tmp("watch");
        let (store, p) = cut_run(&d, json!({"had_mount": true, "flip_after_min": 10.0}), &[("cooler", json!({"target_c": -10.0}))]);
        let mut dev = all_good();
        dev.mount.as_mut().unwrap().at_home = true; // the run waits for a person
        dev.cooler = Some(CoolerFacts { available: true, on: false, target_c: None, temp_c: Some(20.0) });
        let mut rig = Fake::new(dev.clone(), 5);
        // once the cooler is asked, it is on; then the mount drifts past its limit while the run waits, and goes off tracking when told
        let mut past = all_good();
        past.mount.as_mut().unwrap().minutes_to_meridian = Some(-15.0);
        past.cooler = Some(CoolerFacts { available: true, on: true, target_c: Some(-10.0), temp_c: Some(-9.8) });
        rig.after = Box::new(move |a, d, q| match a {
            Action::CoolTo { target_c } => {
                *d.cooler.as_mut().unwrap() = CoolerFacts { available: true, on: true, target_c: Some(*target_c), temp_c: Some(-9.8) };
                for _ in 0..3 { q.push_back(past.clone()); }
            }
            Action::TrackingOff => {
                d.mount.as_mut().unwrap().tracking = false;
                q.clear();
                q.push_back(d.clone());
            }
            _ => {}
        });
        let cfg = Config { device_wait_s: 10.0, poll_s: 30.0, watch: true };
        block_on(prologue(&rig, &store, &p, &cfg));
        let acts = rig.acts.borrow();
        assert_eq!(acts.iter().filter(|a| matches!(a, Action::CoolTo { .. })).count(), 1, "asked once: {acts:?}");
        assert!(acts.contains(&Action::TrackingOff), "{acts:?}");
        assert!(!acts.iter().any(|a| matches!(a, Action::StopMove { .. })));
        let shown = rig.shown.borrow();
        assert!(shown.iter().any(|v| v.cooler.as_ref().is_some_and(|c| c.target_c == -10.0)));
    }

    #[test]
    fn the_watch_ends_when_the_run_is_no_longer_waiting() {
        let d = tmp("watchend");
        let (store, p) = cut_run(&d, json!({"had_mount": true}), &[]);
        let mut dev = all_good();
        dev.mount.as_mut().unwrap().at_home = true;
        let rig = Fake::new(dev, 1000);
        // somebody ends the run (a new plan replaces it): the loop must stop by itself
        store.clear_active();
        let cfg = Config { device_wait_s: 10.0, poll_s: 30.0, watch: true };
        let r = block_on(prologue(&rig, &store, &p, &cfg));
        assert!(r.is_some());
        assert!(*rig.pauses_left.borrow() >= 999, "it looked once and went");
    }

    /// Property test 5 and the crash points of the prologue: cut anywhere in it, restart, and the run still loads, the decision is the same
    /// and nothing was sent twice that should not be.
    #[test]
    fn a_cut_in_the_prologue_and_a_restart_reach_the_same_decision() {
        for point in [points::PROLOGUE_AFTER_ACTION, points::PROLOGUE_AFTER_CHECKS, points::JOURNAL_MID_LINE, points::JOURNAL_BEFORE_SYNC] {
            for nth in 1..6u32 {
                let d = tmp(&format!("cut-{}-{nth}", point.replace('.', "_")));
                let (store, p) = cut_run(&d, json!({"had_mount": true}), &[("motion_intent", json!({"id": "m1", "kind": "pad"}))]);
                let mut dev = all_good();
                dev.mount.as_mut().unwrap().slewing = true;
                let rig = Fake::new(dev.clone(), 0);
                arm(point, nth);
                let cut = catch(|| { block_on(prologue(&rig, &store, &p, &cfg())); });
                crashpoints::disarm();
                // the restart: recovery again on the same folder, then the prologue again
                let r = recover(&store, &d.join("data"), &boot("boot-c")).expect("the run is still there");
                assert!(matches!(r.decision, Decision::Wait(_)), "{point} #{nth}: {:?}", r.decision);
                let p2 = r.pending.expect("still waiting for the devices to be looked at");
                let mut dev2 = all_good();
                dev2.mount.as_mut().unwrap().slewing = false;
                let rig2 = Fake::new(dev2, 0);
                let done = block_on(prologue(&rig2, &store, &p2, &cfg())).unwrap();
                assert_eq!(done.decision, Decision::CarryOn, "{point} #{nth}");
                let loaded = store.load_active();
                assert!(matches!(&loaded, Loaded::Run(f) if f.state.status == "waiting_for_resume"), "{point} #{nth}");
                if cut.is_ok() { break; }
            }
        }
    }

    #[test]
    fn recovering_twice_reaches_the_same_decision() {
        let d = tmp("twice");
        let (store, p) = cut_run(&d, json!({"had_mount": true}), &[]);
        let again = recover(&store, &d.join("data"), &boot("boot-c")).unwrap();
        assert_eq!(again.decision, Decision::Wait(vec![Why::DevicesNotChecked]));
        assert_eq!(again.pending.unwrap().facts.moves, p.facts.moves);
    }
}
