//! The first sequencer nodes of the deep-sky night, beside the plan runner (`night.rs`): what a plan can carry besides its steps.
//!
//! Every node is optional and defaults to nothing, so a plan written before them runs as it did. Each is checked before the plan starts (a refusal
//! says why, ADR 0021's spirit: the person is told, nothing is hidden), and each runs between frames, never while a frame is exposing:
//!
//! * `disabled` on a step (in `night.rs`): the step is skipped and listed in `skipped`.
//! * `loop_for_s` (in `night.rs`): rounds are repeated until a time has passed; `rounds` is the loop for N iterations.
//! * `autofocus`: the star autofocus (`starfocus.rs`) after every N frames. MOVES the focuser.
//! * `reconnect_camera`: after a camera drop the camera is brought back and what was set (cooler, exposure, gain, wheel, focuser) is put back. NEVER
//!   sends the mount anything (the engine's own tracking resume after a drop is the engine's).
//! * `start_nodes` / `end_nodes`: the flat cover's cap and its panel light, through the engine's own commands of `/api/flat-cover/*`: no driver here.

use crate::api::AppState;
use crate::engine::{Command, Handle};
use crate::night::{plain, say, unix_now, Night, Say, POLL};
use serde::{Deserialize, Serialize};
use skyctl_core::CapState;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

pub const MAX_NODES: usize = 6;
pub const LOOP_S: std::ops::RangeInclusive<f64> = 60.0..=172_800.0;
pub const MAX_AUTOFOCUS_EVERY: u32 = 10_000;
/// A cap that has not reached its end after this long is reported as stuck.
const CAP_LIMIT: Duration = Duration::from_secs(120);

/// Autofocus on stars after every `every_frames` frames of the plan (a count of frames taken, across steps).
#[derive(Clone, Debug, Deserialize, Serialize, schemars::JsonSchema)]
pub struct AutofocusTrigger {
    /// 1 to 10000; 0 (or left out): not by a count of frames.
    #[serde(default)]
    pub every_frames: u32,
    /// Again when this many minutes have passed since the last autofocus of the run (5 to 600).
    #[serde(default)]
    pub every_min: Option<f64>,
    /// Again when the step's filter differs from the one of the last frames.
    #[serde(default)]
    pub on_filter_change: bool,
    /// Again when the focuser's temperature has moved this many degrees Celsius since the last autofocus (0.5 to 10).
    #[serde(default)]
    pub on_temp_c: Option<f64>,
    /// As `POST /api/night/autofocus`: the sweep's width in focuser steps (50 to 200000), the positions (odd, 5 to 15), the seconds of each picture and the finer pass.
    pub span: Option<u32>,
    pub points: Option<u32>,
    pub exposure_s: Option<f64>,
    pub then_finer: Option<bool>,
}

impl AutofocusTrigger {
    /// One sweep with the box's own settings, for a sweep a person asks for.
    pub(crate) fn once() -> Self {
        AutofocusTrigger { every_frames: 1, every_min: None, on_filter_change: false, on_temp_c: None, span: None, points: None, exposure_s: None, then_finer: None }
    }
}

/// What to bring back after a camera drop.
#[derive(Clone, Debug, Deserialize, Serialize, schemars::JsonSchema)]
pub struct ReconnectRequest {
    /// Drops in a row the plan lives through (1 to 5, default 3); a chunk of frames that was taken resets the count.
    pub attempts: Option<u32>,
    /// Seconds to wait for the camera each time (10 to 600, default 90).
    pub wait_s: Option<f64>,
}

/// A node before or after the frames. All of them go through the flat cover that is connected (Camera tab).
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, schemars::JsonSchema)]
#[serde(tag = "node", rename_all = "snake_case")]
pub enum NodeAction {
    CoverOpen,
    CoverClose,
    /// `brightness` 0 to the device's maximum; left out: as it is.
    PanelLight {
        on: bool,
        brightness: Option<u32>,
    },
}

impl NodeAction {
    fn name(&self) -> &'static str {
        match self {
            NodeAction::CoverOpen => "cover_open",
            NodeAction::CoverClose => "cover_close",
            NodeAction::PanelLight { on: true, .. } => "panel_light_on",
            NodeAction::PanelLight { .. } => "panel_light_off",
        }
    }
}

/// What a counter node says about itself (`status.filter_plan.autofocus` and `.reconnect`).
#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct NodeLog {
    /// Times it ran, and times it did not work out.
    pub count: u32,
    pub failed: u32,
    pub at_unix: f64,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_params: Option<serde_json::Map<String, serde_json::Value>>,
    /// Autofocus only: where it went and the radius it measured there (pixels).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub best: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub best_hfr_px: Option<f64>,
}

/// One start or end node that ran.
#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct ActionLog {
    /// `cover_open`, `cover_close`, `panel_light_on` or `panel_light_off`.
    pub node: &'static str,
    /// `start` or `end`.
    pub when: &'static str,
    /// `done` or `failed`.
    pub phase: &'static str,
    pub at_unix: f64,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_params: Option<serde_json::Map<String, serde_json::Value>>,
}

/// The nodes' part of `status.filter_plan` (each field is absent when its node is not used).
#[derive(Clone, Debug, Default, Serialize, schemars::JsonSchema)]
pub struct PlanNodes {
    /// The numbers (1 to `steps_total`) of the steps that are switched off and were skipped.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub skipped: Vec<u32>,
    /// A loop for a time: when no new round is started any more.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loop_ends_at_unix: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub autofocus: Option<NodeLog>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reconnect: Option<NodeLog>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<ActionLog>,
}

/// The checks of the plan's own request (numbers and shapes); the checks that need the box's state are `refuse_for`.
pub fn check(req: &crate::night::PlanRequest) -> Result<(), String> {
    if req.steps.iter().all(|s| s.disabled) {
        return Err(crate::msg::keyed("error.night.plan_all_disabled", &[]));
    }
    if let Some(s) = req.loop_for_s {
        if !s.is_finite() || !LOOP_S.contains(&s) {
            return Err(crate::msg::keyed("error.night.plan_loop_span", &[]));
        }
        if req.rounds.is_some_and(|r| r > 1) {
            return Err(crate::msg::keyed("error.night.plan_loop_both", &[]));
        }
        if req.home_when_done {
            return Err(crate::msg::keyed("error.night.plan_loop_home", &[]));
        }
    }
    if let Some(a) = &req.autofocus {
        let other = a.every_min.is_some() || a.on_filter_change || a.on_temp_c.is_some();
        if !(if other { 0 } else { 1 }..=MAX_AUTOFOCUS_EVERY).contains(&a.every_frames)
            || a.every_min.is_some_and(|m| !(5.0..=600.0).contains(&m))
            || a.on_temp_c.is_some_and(|c| !(0.5..=10.0).contains(&c))
            || a.points
                .is_some_and(|p| !(5..=15).contains(&p) || p % 2 == 0)
            || a.span.is_some_and(|s| !(50..=200_000).contains(&s))
            || a.exposure_s
                .is_some_and(|e| !e.is_finite() || e <= 0.0 || e > crate::night::MAX_EXPOSURE_S)
        {
            return Err(crate::msg::keyed(
                "error.night.plan_focus_numbers",
                &[("max", MAX_AUTOFOCUS_EVERY.to_string())],
            ));
        }
    }
    if let Some(r) = &req.reconnect_camera {
        if r.attempts.is_some_and(|a| !(1..=5).contains(&a))
            || r.wait_s
                .is_some_and(|w| !w.is_finite() || !(10.0..=600.0).contains(&w))
        {
            return Err(crate::msg::keyed("error.night.plan_reconnect_numbers", &[]));
        }
    }
    if req.start_nodes.len() > MAX_NODES || req.end_nodes.len() > MAX_NODES {
        return Err(crate::msg::keyed(
            "error.night.plan_nodes_too_many",
            &[("max", MAX_NODES.to_string())],
        ));
    }
    Ok(())
}

/// The checks that need what the box has now: a refusal names what is missing.
pub fn refuse_for(
    req: &crate::night::PlanRequest,
    st: &crate::status::Status,
) -> Result<(), String> {
    let modes = st.camera.as_ref().map(|c| c.binning_modes.clone()).unwrap_or_default();
    if let Some(b) = req.steps.iter().filter(|s| !s.disabled).filter_map(|s| s.bin).find(|b| *b > 1 && !modes.contains(b)) {
        return Err(crate::msg::keyed("error.night.plan_bin", &[("bin", b.to_string())]));
    }
    if st.profile == "deep_sky" && st.mount.as_ref().is_some_and(|m| m.alt_az == Some(true)) {
        return Err(crate::msg::keyed("error.alt_az_field_rotation", &[]));
    }
    if req.autofocus.is_some() {
        if matches!(st.profile, "sun_white" | "sun_ha" | "moon" | "planet") {
            return Err(crate::msg::keyed("error.night.plan_focus_profile", &[]));
        }
        if st.focuser.is_none() {
            return Err(crate::msg::keyed("error.night.focus_no_focuser", &[]));
        }
        if !st.camera.as_ref().is_some_and(|c| c.manual_exposure) {
            return Err(crate::msg::keyed("error.night.recentre_still", &[]));
        }
    }
    for n in req.start_nodes.iter().chain(&req.end_nodes) {
        let Some(c) = st.flat_cover.as_ref() else {
            return Err(crate::msg::keyed("error.night.plan_node_needs_cover", &[]));
        };
        if let NodeAction::PanelLight { brightness, .. } = n {
            if !c.has_light {
                return Err(crate::msg::keyed("error.night.plan_node_needs_light", &[]));
            }
            if brightness.is_some_and(|b| b > c.brightness_max) {
                return Err(crate::msg::keyed(
                    "error.night.plan_node_brightness",
                    &[("max", c.brightness_max.to_string())],
                ));
            }
        }
    }
    Ok(())
}

fn log_action(night: &Night, n: &NodeAction, when: &'static str, phase: &'static str, m: Say) {
    night.set(|p| {
        p.message = m.0.clone();
        p.message_key = m.1.clone();
        p.message_params = m.2.clone();
        p.nodes.actions.push(ActionLog {
            node: n.name(),
            when,
            phase,
            at_unix: unix_now(),
            message: m.0,
            message_key: m.1,
            message_params: m.2,
        });
    });
}

/// Runs the nodes one after the other. The first that fails ends the run (the rest are not tried): a cover that did not open must not be followed by frames.
pub async fn run_nodes(
    engine: &Handle,
    night: &Night,
    nodes: &[NodeAction],
    when: &'static str,
) -> Result<(), Say> {
    for n in nodes {
        if night.stop.load(Ordering::Relaxed) {
            return Err(say("night.plan_stopped", &[]));
        }
        match run_node(engine, night, n).await {
            Ok(m) => log_action(night, n, when, "done", m),
            Err(m) => {
                log_action(
                    night,
                    n,
                    when,
                    "failed",
                    say(
                        "night.node_failed",
                        &[("node", n.name().to_string()), ("why", m.0.clone())],
                    ),
                );
                return Err(m);
            }
        }
    }
    Ok(())
}

async fn run_node(engine: &Handle, night: &Night, n: &NodeAction) -> Result<Say, Say> {
    match n {
        NodeAction::CoverOpen | NodeAction::CoverClose => {
            let open = *n == NodeAction::CoverOpen;
            let want = if open {
                CapState::Open
            } else {
                CapState::Closed
            };
            let done = say(
                if open {
                    "night.node_cover_open"
                } else {
                    "night.node_cover_close"
                },
                &[],
            );
            if engine
                .status_now()
                .flat_cover
                .as_ref()
                .is_some_and(|c| c.cap == want)
            {
                return Ok(done);
            }
            engine
                .call(Command::FlatCoverCap { open })
                .await
                .map_err(plain)?;
            let t0 = Instant::now();
            loop {
                if night.stop.load(Ordering::Relaxed) {
                    return Err(say("night.plan_stopped", &[]));
                }
                match engine.status_now().flat_cover.as_ref().map(|c| c.cap) {
                    Some(c) if c == want => return Ok(done),
                    Some(CapState::Stuck) => return Err(say("night.node_cap_stuck", &[])),
                    None => return Err(say("night.node_cover_gone", &[])),
                    _ => {}
                }
                if t0.elapsed() > CAP_LIMIT {
                    return Err(say(
                        "night.node_cap_timeout",
                        &[("seconds", CAP_LIMIT.as_secs().to_string())],
                    ));
                }
                tokio::time::sleep(POLL).await;
            }
        }
        NodeAction::PanelLight { on, brightness } => {
            engine
                .call(Command::FlatCoverLight {
                    on: Some(*on),
                    brightness: *brightness,
                })
                .await
                .map_err(plain)?;
            Ok(say(
                if *on {
                    "night.node_light_on"
                } else {
                    "night.node_light_off"
                },
                &[],
            ))
        }
    }
}

// ---- autofocus

/// What an autofocus between frames came to.
pub enum Focused {
    Done,
    Failed,
    Stopped,
}

/// The width of a sweep where this optical setup has one: the width the star sweep itself learned (`star_span`), else twice the Refocus range (the range is steps either side of the focus), which is either the one the person
/// set or the width the last Find focus measured for the active setup (`FocusRangesStatus`, D2 of the Focus tab review of 2026-12-27). `None` where neither exists: the
/// sweep then takes a tenth of the focuser's range. A learned range is never wider than the focuser.
pub(crate) fn learned_span(r: &crate::status::FocusRangesStatus, max_step: u32) -> Option<u32> {
    // the star sweep's own width, once a sweep has worked for this setup; until then the solar Refocus range is the best guess there is
    if let Some(own) = r.star_span { return Some(own.clamp(50, max_step.max(50))) }
    (r.refocus_set || r.refocus_learned).then(|| (r.refocus * 2).clamp(50, max_step.max(50)))
}

/// Runs the star autofocus now (the caller is between frames: nothing exposes) and reports it in the plan's `autofocus`. A failure never ends the
/// night (the focuser stays where the sweep left it, which `run_loop` puts back at the start on a flat or end-stopped curve); a Stop does.
pub async fn autofocus(st: &AppState, night: &Night, a: &AutofocusTrigger) -> Focused {
    let (first, why) = autofocus_once(st, night, a).await;
    let r = if matches!(first, Focused::Failed) {
        // error-handling.md, class `autofocus_failed`: two attempts, 60 s apart (the sweep put the focuser back where it began), then the night goes on
        // and the frames are tagged `focus_suspect` until a sweep works
        let delay = retry_delay();
        night.set(|p| (p.message, p.message_key, p.message_params) = say("night.autofocus_retry", &[("why", why.clone()), ("seconds", format!("{:.0}", delay.as_secs_f64()))]));
        crate::nightrun::note(night, "autofocus_retry", serde_json::json!({"why": why, "in_s": delay.as_secs_f64()}));
        let t0 = Instant::now();
        while t0.elapsed() < delay {
            // a Stop of the run, or a person's pause or skip, ends the wait; the caller tells which
            if night.stop.load(Ordering::Relaxed) || crate::runcontrol::cut(night).is_some() { return Focused::Stopped; }
            tokio::time::sleep(POLL).await;
        }
        autofocus_once(st, night, a).await.0
    } else {
        first
    };
    match r {
        Focused::Done => crate::frametags::set_level(&st.engine, night, crate::frametags::FOCUS_SUSPECT, false),
        Focused::Failed => crate::frametags::set_level(&st.engine, night, crate::frametags::FOCUS_SUSPECT, true),
        Focused::Stopped => {}
    }
    r
}

/// Seconds between a failed autofocus and its second try.
pub const AUTOFOCUS_RETRY_S: f64 = 60.0;
static RETRY_DELAY_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new((AUTOFOCUS_RETRY_S * 1000.0) as u64);
fn retry_delay() -> Duration { Duration::from_millis(RETRY_DELAY_MS.load(Ordering::Relaxed)) }
/// A test shortens the wait (the tests of the focuser already hold the process-wide focuser turn); `None` puts the 60 s back.
#[cfg(test)]
pub(crate) fn set_retry_delay_for_tests(d: Option<Duration>) {
    RETRY_DELAY_MS.store(d.map_or((AUTOFOCUS_RETRY_S * 1000.0) as u64, |d| d.as_millis() as u64), Ordering::Relaxed);
}

/// One sweep and what it says in the plan's status. The text is why it failed, for the retry's message.
async fn autofocus_once(st: &AppState, night: &Night, a: &AutofocusTrigger) -> (Focused, String) {
    let req = crate::starfocus::FocusRequest {
        span: a.span.or_else(|| st.engine.status_now().focuser.as_ref().and_then(|f| learned_span(&f.ranges, f.max_step))),
        points: a.points,
        exposure_s: a.exposure_s,
        then_finer: a.then_finer,
    };
    night.set(|p| {
        let m = say(
            "night.autofocus_running",
            &[("frames", a.every_frames.to_string())],
        );
        (p.message, p.message_key, p.message_params) = m;
    });
    let Some(done) = crate::starfocus::run_for_plan(st, &req).await else {
        return (Focused::Stopped, String::new());
    };
    let ok = done.phase == "done";
    if done.phase != "stopped" {
        crate::runtriggers::swept(night, st.storage.config_file(), &st.engine.status_now(), done.best.filter(|_| ok));
    }
    // a sweep whose result was no better than where the focuser began went back there: it says so in its own words
    let m = if ok && done.message_key.as_deref() == Some("night.focus_kept_old") {
        (done.message.clone(), done.message_key.clone(), done.message_params.clone())
    } else if ok {
        say(
            "night.autofocus_done",
            &[
                ("pos", done.best.unwrap_or(0).to_string()),
                ("hfr", format!("{:.2}", done.best_hfr_px.unwrap_or(0.0))),
            ],
        )
    } else {
        say("night.autofocus_failed", &[("why", done.message.clone())])
    };
    night.set(|p| {
        let (count, failed) = p
            .nodes
            .autofocus
            .as_ref()
            .map_or((0, 0), |l| (l.count, l.failed));
        p.nodes.autofocus = Some(NodeLog {
            count: count + 1,
            failed: failed + u32::from(!ok),
            at_unix: unix_now(),
            message: m.0.clone(),
            message_key: m.1.clone(),
            message_params: m.2.clone(),
            best: done.best,
            best_hfr_px: done.best_hfr_px,
        });
        (p.message, p.message_key, p.message_params) = m;
    });
    let why = done.message.clone();
    (match done.phase {
        "done" => Focused::Done,
        "stopped" => Focused::Stopped,
        _ => Focused::Failed,
    }, why)
}

// ---- reconnect

/// What the camera had before the chunk of frames that was cut off: what a reopened camera must be given again. The mount is never in it.
#[derive(Clone, Debug)]
pub struct Snapshot {
    pub camera: Option<(String, String)>,
    pub cooler_on: bool,
    pub cooler_target_c: Option<f64>,
    pub exposure_us: Option<f64>,
    pub gain: Option<f64>,
    pub focuser: Option<u32>,
    pub wheel: Option<u32>,
}

pub fn snapshot(st: &crate::status::Status) -> Snapshot {
    let c = st.camera.as_ref();
    let ctl = |id: &str| c.and_then(|c| c.controls.iter().find(|x| x.id == id).map(|x| x.value));
    Snapshot {
        camera: c.map(|c| (c.driver.clone(), c.id.clone())),
        cooler_on: c.is_some_and(|c| c.cooler.available && c.cooler.on),
        cooler_target_c: c.and_then(|c| c.cooler.target_c),
        exposure_us: ctl(skyctl_core::camera::CTRL_EXPOSURE_US),
        gain: ctl("gain"),
        focuser: st.focuser.as_ref().map(|f| f.position),
        wheel: st.filter_wheel.as_ref().and_then(|w| w.position),
    }
}

/// The camera went away (a download that failed makes the engine close it and reopen it, ADR 0032's drop path).
pub fn camera_gone(st: &crate::status::Status) -> bool {
    st.camera.is_none()
}

fn camera_back(st: &crate::status::Status) -> bool {
    st.camera
        .as_ref()
        .is_some_and(|c| c.width > 0 && c.frames > 0)
}

/// Waits for the camera and puts back what it had. The engine reopens a remembered camera by itself (its re-plug handling); when it has not done so by
/// a few seconds in, the camera that was open is asked for again by its driver and id. The engine's own resume of the cut recording is cancelled
/// (the plan carries on with the frames that are left, so the two would take the same frames twice). Nothing here moves the mount.
pub async fn recover(
    engine: &Handle,
    night: &Night,
    snap: &Snapshot,
    r: &ReconnectRequest,
    attempt: u32,
) -> Result<(), Say> {
    let attempts = r.attempts.unwrap_or(3);
    let wait = r.wait_s.unwrap_or(90.0);
    night.set(|p| {
        let m = say(
            "night.reconnect_waiting",
            &[
                ("attempt", attempt.to_string()),
                ("attempts", attempts.to_string()),
            ],
        );
        (p.message, p.message_key, p.message_params) = m;
    });
    let _ = engine.call(Command::CancelSequenceResume).await;
    let t0 = Instant::now();
    let mut asked = Duration::ZERO;
    while !camera_back(&engine.status_now()) {
        if night.stop.load(Ordering::Relaxed) {
            return Err(say("night.plan_stopped", &[]));
        }
        if t0.elapsed().as_secs_f64() > wait {
            return Err(say(
                "night.reconnect_timeout",
                &[("seconds", format!("{wait:.0}"))],
            ));
        }
        // the engine's own try comes first; ours after 6 seconds and every 15 after that
        if t0.elapsed() >= asked + Duration::from_secs(6) && engine.status_now().camera.is_none() {
            asked = t0.elapsed() + Duration::from_secs(9);
            if let Some((driver, id)) = snap.camera.clone() {
                let _ = engine.call(Command::OpenCamera { driver, id }).await;
            }
        }
        tokio::time::sleep(POLL).await;
    }
    let _ = engine.call(Command::CancelSequenceResume).await;
    // a recording the engine resumed before the cancel reached it is ended: the plan takes it from here
    if engine.status_now().capture.state != "idle" {
        let _ = engine.call(Command::CaptureStop).await;
        crate::night::wait_idle(engine).await;
    }
    if let Some(us) = snap.exposure_us {
        let _ = engine
            .call(Command::SetControl {
                id: skyctl_core::camera::CTRL_EXPOSURE_US.into(),
                value: us,
            })
            .await;
    }
    if let Some(g) = snap.gain {
        let _ = engine
            .call(Command::SetControl {
                id: "gain".into(),
                value: g,
            })
            .await;
    }
    let now = engine.status_now();
    if let Some(c) = now.camera.as_ref() {
        if snap.cooler_on
            && c.cooler.available
            && (!c.cooler.on || c.cooler.target_c != snap.cooler_target_c)
        {
            let _ = engine
                .call(Command::SetCooler {
                    req: skyctl_core::CoolerRequest {
                        on: Some(true),
                        target_c: snap.cooler_target_c,
                        fan: None,
                        heater: None,
                    },
                })
                .await;
        }
    }
    if let (Some(pos), Some(f)) = (snap.focuser, now.focuser.as_ref()) {
        if f.position != pos {
            engine
                .call(Command::FocuserMove {
                    to: Some(pos),
                    by: None,
                })
                .await
                .map_err(plain)?;
            wait_for(
                night,
                Duration::from_secs(120),
                || {
                    engine
                        .status_now()
                        .focuser
                        .is_some_and(|f| !f.moving && f.position == pos)
                },
                "focuser",
            )
            .await?;
        }
    }
    if let (Some(slot), Some(w)) = (snap.wheel, now.filter_wheel.as_ref()) {
        if w.position != Some(slot) {
            engine
                .call(Command::FilterWheelSelect {
                    slot: Some(slot),
                    name: None,
                })
                .await
                .map_err(plain)?;
            wait_for(
                night,
                Duration::from_secs(60),
                || {
                    engine
                        .status_now()
                        .filter_wheel
                        .is_some_and(|w| w.position == Some(slot))
                },
                "filter wheel",
            )
            .await?;
        }
    }
    let m = say("night.reconnect_done", &[]);
    night.set(|p| {
        let (count, failed) = p
            .nodes
            .reconnect
            .as_ref()
            .map_or((0, 0), |l| (l.count, l.failed));
        p.nodes.reconnect = Some(NodeLog {
            count: count + 1,
            failed,
            at_unix: unix_now(),
            message: m.0.clone(),
            message_key: m.1.clone(),
            message_params: m.2.clone(),
            best: None,
            best_hfr_px: None,
        });
        (p.message, p.message_key, p.message_params) = m;
    });
    Ok(())
}

/// Records a reconnect that did not work out (the plan then fails with the same message).
pub fn reconnect_failed(night: &Night, m: &Say) {
    night.set(|p| {
        let count = p.nodes.reconnect.as_ref().map_or(0, |l| l.count);
        let failed = p.nodes.reconnect.as_ref().map_or(0, |l| l.failed);
        p.nodes.reconnect = Some(NodeLog {
            count,
            failed: failed + 1,
            at_unix: unix_now(),
            message: m.0.clone(),
            message_key: m.1.clone(),
            message_params: m.2.clone(),
            best: None,
            best_hfr_px: None,
        });
    });
}

async fn wait_for(
    night: &Night,
    limit: Duration,
    mut ready: impl FnMut() -> bool,
    what: &str,
) -> Result<(), Say> {
    let t0 = Instant::now();
    loop {
        if night.stop.load(Ordering::Relaxed) {
            return Err(say("night.plan_stopped", &[]));
        }
        if ready() {
            return Ok(());
        }
        if t0.elapsed() > limit {
            return Err(say("night.recentre_timeout", &[("what", what.to_string())]));
        }
        tokio::time::sleep(POLL).await;
    }
}

/// Selects the step's filter before an autofocus, so the sweep is made through the filter the next frames use.
pub async fn select_filter(engine: &Handle, night: &Night, name: &str) -> Result<(), Say> {
    engine
        .call(Command::FilterWheelSelect {
            slot: None,
            name: Some(name.to_string()),
        })
        .await
        .map_err(plain)?;
    wait_for(
        night,
        Duration::from_secs(60),
        || {
            engine
                .status_now()
                .filter_wheel
                .is_some_and(|w| w.target.is_none() && w.position.is_some())
        },
        "filter wheel",
    )
    .await
}

#[cfg(test)]
mod tests {
    use crate::status::FocusRangesStatus;

    /// Gap 5: a plan's sweep takes the width the setup has learned (or the person set), and the tenth of the range only where there is none.
    #[test]
    fn a_sweep_takes_the_span_the_setup_learned_and_the_default_only_where_there_is_none() {
        let r = |refocus, set, learned| FocusRangesStatus { find: 400, find_set: false, refocus, refocus_set: set, refocus_learned: learned, star_span: None };
        assert_eq!(learned_span(&r(100, false, false), 10_000), None, "the default range is no knowledge: the sweep keeps its own default");
        assert_eq!(learned_span(&r(120, false, true), 10_000), Some(240), "both sides of the focus");
        assert_eq!(learned_span(&r(80, true, false), 10_000), Some(160), "the person's own range");
        assert_eq!(learned_span(&r(200, false, true), 300), Some(300), "never wider than the focuser");
        assert_eq!(learned_span(&r(10, true, false), 10_000), Some(50), "never narrower than a sweep can use");
        // the star sweep's own width wins over the solar range once it exists, in both cases, and is bounded the same way
        let own = |span| FocusRangesStatus { star_span: Some(span), ..r(120, true, true) };
        assert_eq!(learned_span(&own(600), 10_000), Some(600), "its own, not twice the Refocus range (240)");
        assert_eq!(learned_span(&FocusRangesStatus { star_span: Some(600), ..r(100, false, false) }, 10_000), Some(600), "also where the solar side knows nothing");
        assert_eq!(learned_span(&own(600), 300), Some(300));
        assert_eq!(learned_span(&own(10), 10_000), Some(50));
    }

    use super::*;
    use crate::night::{PlanRequest, PlanStep};

    fn req() -> PlanRequest {
        let s = || PlanStep {
            filter: None,
            frames: 1,
            exposure_s: Some(1.0),
            gain: None,
            offset: None,
            bin: None,
            disabled: false,
        };
        serde_json::from_value(serde_json::json!({ "steps": [s()] })).unwrap()
    }

    #[test]
    fn a_plan_that_uses_no_node_is_as_it_was() {
        let r = req();
        assert!(check(&r).is_ok());
        assert!(
            r.loop_for_s.is_none()
                && r.autofocus.is_none()
                && r.reconnect_camera.is_none()
                && r.start_nodes.is_empty()
                && r.end_nodes.is_empty()
        );
    }

    #[test]
    fn the_numbers_of_every_node_are_checked_with_their_reason() {
        let mut r = req();
        r.steps[0].disabled = true;
        assert!(check(&r).unwrap_err().contains("switched off"));
        r.steps[0].disabled = false;
        r.loop_for_s = Some(10.0);
        assert!(check(&r).is_err());
        r.loop_for_s = Some(3600.0);
        assert!(check(&r).is_ok());
        r.rounds = Some(3);
        assert!(check(&r).unwrap_err().contains("not both"));
        r.rounds = None;
        r.home_when_done = true;
        assert!(check(&r).is_err());
        r.home_when_done = false;
        r.autofocus = Some(AutofocusTrigger {
            every_frames: 0,
            every_min: None,
            on_filter_change: false,
            on_temp_c: None,
            span: None,
            points: None,
            exposure_s: None,
            then_finer: None,
        });
        assert!(check(&r).is_err());
        r.autofocus = Some(AutofocusTrigger {
            every_frames: 20,
            every_min: None,
            on_filter_change: false,
            on_temp_c: None,
            span: None,
            points: Some(6),
            exposure_s: None,
            then_finer: None,
        });
        assert!(check(&r).is_err(), "an even number of positions");
        r.autofocus = Some(AutofocusTrigger {
            every_frames: 20,
            every_min: None,
            on_filter_change: false,
            on_temp_c: None,
            span: Some(400),
            points: Some(7),
            exposure_s: Some(2.0),
            then_finer: None,
        });
        assert!(check(&r).is_ok());
        r.reconnect_camera = Some(ReconnectRequest {
            attempts: Some(9),
            wait_s: None,
        });
        assert!(check(&r).is_err());
        r.reconnect_camera = Some(ReconnectRequest {
            attempts: Some(2),
            wait_s: Some(30.0),
        });
        assert!(check(&r).is_ok());
        r.start_nodes = vec![NodeAction::CoverOpen; MAX_NODES + 1];
        assert!(check(&r).is_err());
    }

    #[test]
    fn a_node_is_written_as_a_tagged_object() {
        let v: Vec<NodeAction> = serde_json::from_str(
            r#"[{"node":"cover_open"},{"node":"panel_light","on":true,"brightness":40}]"#,
        )
        .unwrap();
        assert_eq!(
            v,
            [
                NodeAction::CoverOpen,
                NodeAction::PanelLight {
                    on: true,
                    brightness: Some(40)
                }
            ]
        );
        assert!(serde_json::from_str::<NodeAction>(r#"{"node":"dome_open"}"#).is_err());
    }
}
