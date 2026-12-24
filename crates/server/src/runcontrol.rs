//! What a person asks of a LIVE plan run (`planrun.rs`): skip the target in hand, end the night now, pause and resume.
//! (docs/project/deep-sky/shell.md "Actions and safety", error-handling.md section 3.) A request is a flag the runner reads between
//! steps of its own; nothing here sends a command to a device. The frame in progress is finished and kept (`Stop`, which is Abort,
//! gives it up at once). Every request is a journal line, synced before the runner can act on it.

use crate::api::{error_body, AppState};
use crate::night::{say, Night, PlanRequest, Say, POLL};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use std::time::Duration;

/// What the person has asked for and the runner has not finished with.
#[derive(Default)]
pub struct Control {
    /// The id of the target to give up (an id, so that a late press never skips the next one).
    pub skip: Option<String>,
    /// The skip is of the mosaic panel in hand only, not of its whole target.
    pub skip_panel: bool,
    pub end: bool,
    pub pause: bool,
    /// *Autofocus after this frame*: the id of the target it was asked for (one sweep, then forgotten).
    pub autofocus: Option<String>,
    /// The pause ends by itself at this time (Unix seconds): *Pause until a time*.
    pub until: Option<f64>,
    /// Set while the runner holds: what a Resume would move.
    pub hold: Option<Hold>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Hold {
    /// Resume goes on with a move of the mount (a Go to).
    pub moves: bool,
    /// Where the mount pointed when a step was paused (RA hours, Dec degrees): moved since, or not tracking, means a Go to again.
    pub at: Option<(f64, f64)>,
}

/// What cuts the runner's work short, the strongest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cut {
    End,
    Skip,
    Pause,
}

impl Cut {
    /// The word of the runner's outcome.
    pub fn phase(self) -> &'static str {
        match self {
            Cut::End => "person_end",
            Cut::Skip => "skipped",
            Cut::Pause => "paused",
        }
    }
    pub fn say(self) -> Say {
        match self {
            Cut::End => say("run.ended_by_person", &[]),
            Cut::Skip => say("run.skipped_by_person", &[]),
            Cut::Pause => say("run.paused", &[]),
        }
    }
}

fn lock<T>(m: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// What the runner must do now. Always `None` outside a plan run (only its routes set the flags).
pub fn cut(night: &Night) -> Option<Cut> {
    let target = lock(&night.exec).as_ref().and_then(|e| e.target_id.clone());
    let c = lock(&night.control);
    if c.end {
        Some(Cut::End)
    } else if c.skip.is_some() && c.skip == target {
        Some(Cut::Skip)
    } else if c.pause {
        Some(Cut::Pause)
    } else {
        None
    }
}

/// Is a sweep asked for the target in hand and not yet taken?
pub fn autofocus_asked(night: &Night) -> bool {
    let target = lock(&night.exec).as_ref().and_then(|e| e.target_id.clone());
    let asked = lock(&night.control).autofocus.clone();
    asked.is_some() && asked == target
}

/// The request, taken once (one for another target is dropped).
pub fn take_autofocus(night: &Night) -> bool {
    let asked = autofocus_asked(night);
    lock(&night.control).autofocus = None;
    asked
}

/// A run starts or ends: nothing that was asked of another one is left.
pub fn clear(night: &Night) {
    *lock(&night.control) = Control::default();
}

/// Changes what the run says about itself (`status.plan_run.state`); returns what it said before.
pub fn show(night: &Night, state: &'static str, m: Say) -> Option<&'static str> {
    let mut g = lock(&night.exec);
    let e = g.as_mut()?;
    let was = e.state;
    e.state = state;
    (e.message, e.message_key, e.message_params) = m.clone();
    drop(g);
    night.set(|p| (p.message, p.message_key, p.message_params) = m);
    Some(was)
}

/// Has the mount left the place a paused step was at (or stopped tracking there)?
pub fn moved(at: Option<(f64, f64)>, st: &crate::status::Status) -> bool {
    let (Some((ra, dec)), Some(m)) = (at, st.mount.as_ref()) else { return false };
    !m.tracking || m.pointing.as_ref().is_some_and(|p| skyctl_sky::separation::separation_deg(p.ra_hours, p.dec_deg, ra, dec) > 0.25)
}

/// How a pause inside a step of frames ended.
pub(crate) enum Held {
    /// Resumed, or another request took over: the runner looks again.
    Go,
    Stopped,
    Over(crate::night::EndWhy),
    Failed(Say),
}

/// The pause of a step of frames: the recording is stopped already. Tracking, the cooler and the guider are left as they are (past the
/// flip limit tracking is switched off, as in any wait); dawn, the end time and the target's altitude still end the step. On Resume a
/// mount that was moved, or that does not track, is sent to the target again through the server's Go to (the person confirmed it).
pub(crate) async fn hold_step(night: &Night, reach: Option<&AppState>, engine: &crate::engine::Handle, req: &PlanRequest) -> Held {
    let was = show(night, "paused", Cut::Pause.say()).unwrap_or("imaging");
    let st = engine.status_now();
    let at = st.mount.as_ref().filter(|m| m.tracking).and_then(|m| m.pointing.as_ref()).map(|p| (p.ra_hours, p.dec_deg));
    lock(&night.control).hold = Some(Hold { moves: false, at });
    let mut off = false;
    let stopped = || night.stop.load(Ordering::Relaxed);
    let held = loop {
        if stopped() {
            break Held::Stopped;
        }
        let st = engine.status_now();
        let (sun, alt) = crate::night::sky_now(&st);
        if let Some(why) = crate::night::must_end(req, sun, alt, crate::night::unix_now()).or_else(|| crate::runtriggers::limits_end(night, req, &st)) {
            break Held::Over(why);
        }
        if cut(night) != Some(Cut::Pause) {
            break Held::Go;
        }
        if !off && req.flip_after_min.is_some_and(|l| crate::trackguard::past_the_limit(&st, l)) {
            off = true;
            let r = engine.call(crate::engine::Command::MountTracking { enabled: Some(false), rate: None }).await;
            crate::nightrun::note(night, "tracking_off_at_flip_limit", json!({"ok": r.is_ok(), "why": "paused"}));
        }
        tokio::time::sleep(POLL).await;
    };
    lock(&night.control).hold = None;
    if !matches!(held, Held::Go) || cut(night).is_some() {
        return held;
    }
    if let (true, Some(st), Some(aim)) = (moved(at, &engine.status_now()), reach, req.aim()) {
        show(night, "slewing", say("run.going_back", &[]));
        let stop = || stopped() || cut(night).is_some();
        let mid = crate::nightrun::motion_intent(night, "goto");
        let r = crate::recentre::goto_and_wait(st, &aim, req.allow_unsynced_clock, &stop).await;
        if stop() || r.is_err() {
            let _ = engine.call(crate::engine::Command::MountStop).await;
        }
        crate::nightrun::motion_done(night, mid, "goto", if r.is_ok() { "done" } else if stop() { "stopped" } else { "failed" });
        if stop() {
            return Held::Go;
        }
        if let Err(e) = r {
            if crate::recentre::goto_timed_out(&e) {
                crate::night::raise_mount_fault(night, "goto_failed");
            }
            return Held::Failed(crate::night::plain(e));
        }
        if req.flip_recentre.unwrap_or(true) && engine.status_now().solver.ready {
            let exposure = req.steps.first().and_then(|s| s.exposure_s).unwrap_or(5.0).clamp(1.0, 30.0);
            if let Err(e) = crate::recentre::run_for(st, &aim, req.allow_unsynced_clock, exposure).await {
                crate::nightrun::note(night, "centre_failed", json!({"why": e}));
            }
        }
    }
    show(night, was, say("run.resumed", &[("how", "person".to_string())]));
    Held::Go
}

/// How long the frame in progress is waited for before it is given up (a camera that stopped answering must not hold the request).
pub fn frame_wait(exposure_s: Option<f64>) -> Duration {
    Duration::from_secs_f64(exposure_s.unwrap_or(60.0).clamp(0.0, 3600.0) * 2.0 + 60.0)
}

// ------------------------------------------------------------------ the routes

#[derive(serde::Deserialize, Default, schemars::JsonSchema)]
pub struct SkipBody {
    /// The person has read what a skip does: the run goes to the next target.
    #[serde(default)]
    pub confirm: bool,
    /// The target meant (`status.plan_run.target_id`): a press that arrives after the run moved on is refused. Left out: the one in hand.
    pub target_id: Option<String>,
    /// In a mosaic: `next_panel` gives up the panel in hand only; `next_target` (default) the target with all its panels.
    pub to: Option<String>,
}

#[derive(serde::Deserialize, Default, schemars::JsonSchema)]
pub struct EndBody {
    /// The person has read what the plan's End does (it may park or send the mount home).
    #[serde(default)]
    pub confirm: bool,
}

/// Present when the caller is a key of another box's page.
type Bound = Option<axum::extract::Extension<crate::access_http::BoundKey>>;

fn refuse(status: StatusCode, key: &str, params: &[(&str, String)]) -> Response {
    (status, Json(error_body(&crate::msg::keyed(key, params)))).into_response()
}

fn ask(moves: &[String]) -> Response {
    let list = if moves.is_empty() { "-".to_string() } else { moves.join(", ") };
    (StatusCode::CONFLICT, Json(json!({ "error": crate::msg::keyed("error.run.confirm_needed", &[("moves", list)]), "will_move": moves }))).into_response()
}

/// The live plan run: its id, the target in hand and its state.
struct Live {
    run_id: String,
    plan_id: String,
    target_id: Option<String>,
    target_name: Option<String>,
    state: &'static str,
}

/// The run that is going now under this id (or `active`); `None`: no plan run is going (none, over, or waiting for a person).
fn live(night: &Night, id: &str) -> Option<Live> {
    if !night.hold.load(Ordering::Relaxed) || !night.plan_status().is_some_and(|p| p.phase == "running") {
        return None;
    }
    let g = lock(&night.exec);
    let e = g.as_ref()?;
    let run_id = e.run_id.clone().unwrap_or_else(|| "active".into());
    if matches!(e.state, "done" | "ended" | "stopped" | "failed") || (id != "active" && id != run_id) {
        return None;
    }
    Some(Live { run_id, plan_id: e.plan_id.clone(), target_id: e.target_id.clone(), target_name: e.target_name.clone(), state: e.state })
}

fn not_live() -> Response {
    refuse(StatusCode::CONFLICT, "error.run.not_running", &[])
}

/// `POST /api/run/:id/skip` (tag `moves`): gives up the target in hand after the frame in progress; the run goes on with the next one
/// (its own Go to), or ends as planned after the last one.
pub async fn skip(State(st): State<AppState>, Path(id): Path<String>, bound: Bound, body: Option<Json<SkipBody>>) -> Response {
    let body = body.map(|b| b.0).unwrap_or_default();
    let night = st.opts.night.clone();
    let Some(run) = live(&night, &id) else { return not_live() };
    if run.state == "finishing" || lock(&night.control).end {
        return refuse(StatusCode::CONFLICT, "error.run.already_ending", &[]);
    }
    let Some(target) = run.target_id else { return refuse(StatusCode::CONFLICT, "error.run.no_target_in_hand", &[]) };
    if body.target_id.as_ref().is_some_and(|t| *t != target) {
        return refuse(StatusCode::CONFLICT, "error.run.not_this_target", &[("target", run.target_name.unwrap_or_default())]);
    }
    let panel_only = match body.to.as_deref() {
        None | Some("next_target") => false,
        Some("next_panel") if crate::mosaic::base_id(&target) != target => true,
        Some("next_panel") => return refuse(StatusCode::CONFLICT, "error.run.not_a_panel", &[]),
        Some(_) => return refuse(StatusCode::BAD_REQUEST, "error.run.bad_skip", &[]),
    };
    if !body.confirm {
        return ask(&["mount_must_move".to_string()]);
    }
    if bound.is_some() {
        crate::runend::remote_hand(&night);
    }
    lock(&night.control).skip_panel = panel_only;
    crate::nightrun::note(&night, "skip_requested", json!({"target": target, "by": "person"}));
    lock(&night.control).skip = Some(target.clone());
    // a centre or a focus at the start of the target ends now; a sweep between frames is left to finish
    match run.state {
        "centring" => night.recentre_stop.store(true, Ordering::Relaxed),
        "focusing" => night.focus_stop.store(true, Ordering::Relaxed),
        _ => {}
    }
    Json(json!({ "run_id": run.run_id, "target_id": target, "skipping": true })).into_response()
}

/// `POST /api/run/:id/autofocus` (tag `moves`): one sweep of the focuser after the frame in progress, then the run goes on. Nothing else changes.
pub async fn autofocus(State(st): State<AppState>, Path(id): Path<String>) -> Response {
    let night = st.opts.night.clone();
    let Some(run) = live(&night, &id) else { return not_live() };
    if run.state == "finishing" || lock(&night.control).end {
        return refuse(StatusCode::CONFLICT, "error.run.already_ending", &[]);
    }
    let Some(target) = run.target_id else { return refuse(StatusCode::CONFLICT, "error.run.no_target_in_hand", &[]) };
    if st.engine.status_now().focuser.is_none() {
        return refuse(StatusCode::CONFLICT, "error.run.no_focuser", &[]);
    }
    crate::nightrun::note(&night, "autofocus_requested", json!({"target": target, "by": "person"}));
    lock(&night.control).autofocus = Some(target.clone());
    Json(json!({ "run_id": run.run_id, "target_id": target, "autofocus": true })).into_response()
}

/// `POST /api/run/:id/end` (tag `moves`): ends the night now. A live run finishes the frame in progress, then the plan's End runs
/// (cooler, park or home or tracking off, as planned; after a mount fault only stops). A run that waits for Resume is ended the same way.
pub async fn end(State(st): State<AppState>, Path(id): Path<String>, bound: Bound, body: Option<Json<EndBody>>) -> Response {
    let confirm = body.map(|b| b.0.confirm).unwrap_or(false);
    let night = st.opts.night.clone();
    let then_of = |plan: &str| st.opts.plans.get(plan).map(|p| p.form.end.then.clone()).unwrap_or_default();
    let moves = |then: &str| if matches!(then, "home" | "park") { vec![format!("end_{then}")] } else { vec![] };
    if let Some(run) = live(&night, &id) {
        if run.state == "finishing" || lock(&night.control).end {
            return refuse(StatusCode::CONFLICT, "error.run.already_ending", &[]);
        }
        if !confirm {
            return ask(&moves(&then_of(&run.plan_id)));
        }
        if bound.is_some() {
            crate::runend::remote_hand(&night);
        }
        crate::nightrun::note(&night, "end_requested", json!({"by": "person"}));
        lock(&night.control).end = true;
        match run.state {
            "centring" => night.recentre_stop.store(true, Ordering::Relaxed),
            "focusing" => night.focus_stop.store(true, Ordering::Relaxed),
            _ => {}
        }
        return Json(json!({ "run_id": run.run_id, "ending": true })).into_response();
    }
    // no executor: the run that waits for a person, or stays paused after a restart
    let Some((run_id, plan_id)) = crate::runresume::waiting_plan_run(&night, &id) else { return not_live() };
    if !confirm {
        return ask(&moves(&then_of(&plan_id)));
    }
    match crate::runresume::end_waiting(st, &run_id, bound.is_some()).await {
        Ok(_) => Json(json!({ "run_id": run_id, "ending": true })).into_response(),
        Err(e) => refuse(StatusCode::from_u16(e.status()).unwrap_or(StatusCode::CONFLICT), e.key(), &[]),
    }
}

#[derive(serde::Deserialize, Default, schemars::JsonSchema)]
pub struct PauseBody {
    /// Carry on by itself at this time of the box's clock (`HH:MM`, the next one, at most 24 hours away).
    pub until_local: Option<String>,
    /// The same as Unix seconds (`until_local` wins).
    pub until_unix: Option<f64>,
}

/// The next `HH:MM` of the box's clock after `now`.
fn next_local(z: &dyn crate::plannight::Zone, now: f64, hhmm: &str) -> Option<f64> {
    (-1..=1).filter_map(|d| {
        let t = now + z.offset_s(now) as f64 + f64::from(d) * 86400.0;
        let (y, m, dd, ..) = skyctl_sky::time::civil_from_unix(t);
        let midnight = skyctl_sky::time::unix_from_civil(y, m, dd, 0, 0, 0.0);
        let at = midnight + f64::from(crate::plandoc::parse_hhmm(hhmm)?) * 60.0;
        Some(at - z.offset_s(at - z.offset_s(now) as f64) as f64)
    }).find(|u| *u > now)
}

/// Ends a pause that has a time, when the time comes. A mount somebody else moved meanwhile is not sent back by itself (ADR 0030): the run stays
/// paused and waits for Resume.
fn resume_at(st: AppState, at: f64) {
    let night = st.opts.night.clone();
    crate::bgtasks::spawn(&st.opts.night, async move {
        loop {
            {
                let c = lock(&night.control);
                if !c.pause || c.until != Some(at) || night.stop.load(Ordering::Relaxed) {
                    return;
                }
            }
            // a timed pause waits while the Guiding Assistant runs
            if crate::night::unix_now() >= at && !st.engine.status_now().guide.is_some_and(|g| g.assistant.is_some()) {
                break;
            }
            tokio::time::sleep(POLL).await;
        }
        let status = st.engine.status_now();
        let mut c = lock(&night.control);
        if !c.pause || c.until != Some(at) {
            return;
        }
        c.until = None;
        let moved = match (c.hold.and_then(|h| h.at), status.mount.as_ref().and_then(|m| m.pointing.as_ref())) {
            (Some((ra, dec)), Some(p)) => skyctl_sky::separation::separation_deg(p.ra_hours, p.dec_deg, ra, dec) > 0.25,
            _ => false,
        };
        if moved {
            drop(c);
            crate::nightrun::note(&night, "pause_time_passed", json!({"why": "mount_moved"}));
            show(&night, "paused", say("run.paused_mount_moved", &[]));
            return;
        }
        c.pause = false;
        drop(c);
        crate::nightrun::note(&night, "unpaused", json!({"by": "time"}));
    });
}

/// `POST /api/run/:id/pause` (tag `session`): holds the run after the frame in progress; the filter plan and the counts are kept. A Go
/// to, a rotator turn or a focus sweep at the start of a target ends at once and is done again on Resume.
pub async fn pause(State(st): State<AppState>, Path(id): Path<String>, body: Option<Json<PauseBody>>) -> Response {
    let body = body.map(|b| b.0).unwrap_or_default();
    let now = crate::night::unix_now();
    let until = match (&body.until_local, body.until_unix) {
        (Some(t), _) => match next_local(&chrono::Local, now, t) {
            Some(u) => Some(u),
            None => return refuse(StatusCode::BAD_REQUEST, "error.run.bad_until", &[]),
        },
        (None, u) => u,
    };
    if until.is_some_and(|u| !u.is_finite() || u <= now || u > now + 86400.0 + 3600.0) {
        return refuse(StatusCode::BAD_REQUEST, "error.run.bad_until", &[]);
    }
    let night = st.opts.night.clone();
    let Some(run) = live(&night, &id) else { return not_live() };
    if run.state == "finishing" || lock(&night.control).end {
        return refuse(StatusCode::CONFLICT, "error.run.already_ending", &[]);
    }
    if night.plan_status().is_some_and(|p| p.flip.is_some_and(|f| f.phase == "running")) {
        return refuse(StatusCode::CONFLICT, "error.run.pause_during_flip", &[]);
    }
    if lock(&night.control).pause {
        return refuse(StatusCode::CONFLICT, "error.run.already_paused", &[]);
    }
    crate::nightrun::note(&night, "paused", json!({"by": "person", "until_unix": until}));
    {
        let mut c = lock(&night.control);
        c.pause = true;
        c.until = until;
    }
    if let Some(u) = until {
        resume_at(st.clone(), u);
    }
    match run.state {
        "centring" => night.recentre_stop.store(true, Ordering::Relaxed),
        "focusing" => night.focus_stop.store(true, Ordering::Relaxed),
        _ => {}
    }
    Json(json!({ "run_id": run.run_id, "pausing": true })).into_response()
}

/// The Resume of a LIVE paused run (`POST /api/run/:id/resume`); `None`: no live run under this id, the recovery's Resume takes it.
pub(crate) fn unpause(st: &AppState, id: &str, confirm: bool) -> Option<Response> {
    let night = st.opts.night.clone();
    let run = live(&night, id)?;
    let (paused, hold) = {
        let c = lock(&night.control);
        (c.pause, c.hold)
    };
    if !paused {
        return Some(refuse(StatusCode::CONFLICT, "error.run.not_waiting", &[]));
    }
    let status = st.engine.status_now();
    if status.guide.as_ref().is_some_and(|g| g.assistant.is_some()) {
        return Some(refuse(StatusCode::CONFLICT, "error.guide.assistant_running", &[]));
    }
    if status.mount.as_ref().is_some_and(|m| m.park == Some(skyctl_core::ParkState::Parked)) {
        return Some(refuse(StatusCode::CONFLICT, "error.run.mount_parked", &[]));
    }
    if run.state == "paused" && status.capture.state != "idle" {
        return Some(refuse(StatusCode::CONFLICT, "error.a_recording_is_running", &[]));
    }
    // does going on move the mount? a Go to that was held, a mount that was moved meanwhile, or a flip that came due
    let flip_due = night.plan_status().is_some_and(|p| p.flip.is_some_and(|f| f.phase == "armed"))
        && st.opts.plans.get(&run.plan_id).is_some_and(|p| crate::night::flip_due(true, Some(p.form.flip.after_min), crate::night::minutes_to_meridian(&status)));
    if hold.is_some_and(|h| h.moves || moved(h.at, &status) || flip_due) && !confirm {
        return Some(ask(&["mount_must_move".to_string()]));
    }
    crate::nightrun::note(&night, "unpaused", json!({"by": "person"}));
    {
        let mut c = lock(&night.control);
        c.pause = false;
        c.until = None;
    }
    Some(Json(json!({ "run_id": run.run_id, "resumed": true })).into_response())
}

/// `status.plan_run.pending`: what was asked and is not done yet.
pub fn pending(night: &Night, state: &str, target: Option<&str>) -> Option<&'static str> {
    let c = lock(&night.control);
    if matches!(state, "done" | "ended" | "stopped" | "failed" | "finishing") {
        None
    } else if c.end {
        Some("end")
    } else if c.skip.is_some() && c.skip.as_deref() == target && state != "skipped" {
        Some("skip")
    } else if c.pause && state != "paused" {
        Some("pause")
    } else {
        None
    }
}

/// The ids of the targets a person skipped, from the journal.
pub fn skipped_targets(entries: &[crate::runstore::Entry]) -> std::collections::BTreeSet<String> {
    entries.iter().filter(|e| e.k == "skip_requested").filter_map(|e| e.fields.get("target").and_then(Value::as_str).map(str::to_string)).collect()
}

/// The person had asked for the night to end.
pub fn end_requested(entries: &[crate::runstore::Entry]) -> bool {
    entries.iter().any(|e| e.k == "end_requested")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planrun::tests::{call, make_plan, plan_form, plan_run, rig, start_at, until_state, until_unlocked, Rig};
    use crate::plandoc::{Form, PlanDoc};
    use crate::runstore::{read_journal, replay, RunStore};
    use std::time::Instant;

    fn long_form(count: u32) -> Form {
        let mut f = plan_form(None);
        for t in f.targets.iter_mut() {
            t.blocks[0].count = count;
        }
        f
    }

    async fn start(r: &Rig, form: Form, night: Option<String>) -> (PlanDoc, String) {
        let plan = make_plan(r, form);
        let (s, v) = call(&r.app, "POST", "/api/run", json!({ "plan_id": plan.id, "night": night })).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        (plan, v["run_id"].as_str().unwrap().to_string())
    }

    /// Waits until the run's journal or status says at least one frame of the recording in progress is taken.
    async fn until_a_frame(r: &Rig) {
        let t0 = Instant::now();
        loop {
            let s = r.h.status_now();
            if s.capture.state != "idle" && s.capture.done >= 1 {
                return;
            }
            assert!(t0.elapsed().as_secs_f64() < 120.0 * crate::engine::test_slack(), "no frame");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    fn journal(r: &Rig, run_id: &str) -> Vec<crate::runstore::Entry> {
        read_journal(&RunStore::in_state_dir(&r.dir.join("state")).journal_path(run_id)).unwrap().entries
    }

    fn frames_of(r: &Rig, run_id: &str, plan: &PlanDoc, k: usize) -> u32 {
        let node = format!("{}.{}.expose", plan.form.targets[k].id, plan.form.targets[k].blocks[0].id);
        replay(run_id, &journal(r, run_id)).frames.get(&node).map(|m| m.values().sum()).unwrap_or(0)
    }

    async fn post(r: &Rig, run_id: &str, what: &str, body: Value) -> (StatusCode, Value) {
        call(&r.app, "POST", &format!("/api/run/{run_id}/{what}"), body).await
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn with_no_run_every_request_is_refused_with_its_reason() {
        let _turn = crate::engine::real_time_turn().await;
        let r = rig("ctl-none").await;
        for (what, body) in [("pause", json!({})), ("skip", json!({ "confirm": true })), ("end", json!({ "confirm": true }))] {
            let (s, v) = post(&r, "active", what, body).await;
            assert_eq!((s, v["key"].as_str()), (StatusCode::CONFLICT, Some("error.run.not_running")), "{what} {v}");
        }
        assert!(cut(&r.st.opts.night).is_none());
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    /// Pause keeps the filter plan: the frame in progress is finished, nothing is taken while it holds, and Resume takes exactly the rest.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn pause_holds_the_run_and_resume_takes_the_frames_that_are_left() {
        let _turn = crate::engine::real_time_turn().await;
        let r = rig("ctl-pause").await;
        let mut form = long_form(6);
        form.targets.truncate(1);
        let (plan, run_id) = start(&r, form, None).await;
        until_a_frame(&r).await;
        // the recording's own pause would drop the step: refused with the run's one named
        let (s, v) = call(&r.app, "POST", "/api/capture/pause", json!({})).await;
        assert_eq!((s, v["key"].as_str()), (StatusCode::CONFLICT, Some("error.run.use_run_pause")), "{v}");
        let (s, v) = post(&r, &run_id, "pause", json!({})).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        let held = until_state(&r, &["paused"], 120).await;
        assert_eq!(held["paused_until"]["reason"], "user", "{held}");
        assert!(held.get("pending").is_none(), "{held}");
        let st = r.h.status_now();
        assert_eq!(st.capture.state, "idle");
        // the mount keeps tracking, unless this hour of the day has it past the plan's flip limit (then, as in any wait, tracking goes off)
        let off = !st.mount.as_ref().unwrap().tracking;
        assert!(!off || crate::night::minutes_to_meridian(&st).is_some_and(|m| m <= -15.0), "tracking was switched off before the flip limit");
        let status = call(&r.app, "GET", "/api/status", json!({})).await.1;
        let taken = status["filter_plan"]["frames_done"].as_u64().unwrap();
        assert!((1..6).contains(&taken), "{status}");
        assert_eq!(status["filter_plan"]["phase"], "running", "{status}");
        let (s, v) = post(&r, &run_id, "pause", json!({})).await;
        assert_eq!((s, v["key"].as_str()), (StatusCode::CONFLICT, Some("error.run.already_paused")), "{v}");
        assert_eq!(replay(&run_id, &journal(&r, &run_id)).status, "paused");
        // nothing has to move: no confirmation (with tracking off the mount goes to the target again, and that is asked)
        if off {
            let (s, v) = post(&r, &run_id, "resume", json!({})).await;
            assert_eq!(s, StatusCode::CONFLICT, "{v}");
        }
        let (s, v) = post(&r, &run_id, "resume", json!({ "confirm": off })).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        let last = until_state(&r, &["done", "failed", "stopped", "ended"], 240).await;
        assert_eq!(last["state"], "done", "{last}");
        assert_eq!(frames_of(&r, &run_id, &plan, 0), 6);
        let j = journal(&r, &run_id);
        assert_eq!(j.iter().filter(|e| e.k == "motion_intent" && e.text("kind") == Some("goto")).count(), 1 + off as usize, "a second Go to only when the mount stopped tracking");
        until_unlocked(&r, &plan.id).await;
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn skip_asks_first_names_its_target_and_goes_on_with_the_next() {
        let _turn = crate::engine::real_time_turn().await;
        let r = rig("ctl-skip").await;
        let mut form = long_form(40);
        form.targets[1].blocks[0].count = 2;
        let (plan, run_id) = start(&r, form, None).await;
        until_a_frame(&r).await;
        let (s, v) = post(&r, &run_id, "skip", json!({})).await;
        assert_eq!((s, v["will_move"][0].as_str()), (StatusCode::CONFLICT, Some("mount_must_move")), "{v}");
        let (s, v) = post(&r, &run_id, "skip", json!({ "confirm": true, "target_id": plan.form.targets[1].id })).await;
        assert_eq!((s, v["key"].as_str()), (StatusCode::CONFLICT, Some("error.run.not_this_target")), "{v}");
        let (s, v) = post(&r, &run_id, "skip", json!({ "confirm": true, "target_id": plan.form.targets[0].id })).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        let last = until_state(&r, &["done", "failed", "stopped", "ended"], 240).await;
        assert_eq!(last["state"], "done", "{last}");
        let taken = frames_of(&r, &run_id, &plan, 0);
        assert!((1..40).contains(&taken), "the frame in progress is kept and no more: {taken}");
        assert_eq!(frames_of(&r, &run_id, &plan, 1), 2);
        let j = journal(&r, &run_id);
        assert!(j.iter().any(|e| e.k == "target_skipped" && e.text("by") == Some("person")));
        assert_eq!(skipped_targets(&j).into_iter().collect::<Vec<_>>(), [plan.form.targets[0].id.clone()]);
        until_unlocked(&r, &plan.id).await;
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn end_the_night_asks_first_keeps_the_frame_and_runs_the_plans_end() {
        let _turn = crate::engine::real_time_turn().await;
        let r = rig("ctl-end").await;
        let mut form = long_form(40);
        form.end.then = "park".into();
        let (plan, run_id) = start(&r, form, None).await;
        until_a_frame(&r).await;
        let (s, v) = post(&r, &run_id, "end", json!({})).await;
        assert_eq!((s, v["will_move"][0].as_str()), (StatusCode::CONFLICT, Some("end_park")), "{v}");
        assert!(journal(&r, &run_id).iter().all(|e| e.k != "end_requested"), "nothing asked yet");
        let (s, v) = post(&r, &run_id, "end", json!({ "confirm": true })).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        let last = until_state(&r, &["done", "failed", "stopped", "ended"], 240).await;
        assert_eq!((last["state"].as_str(), last["message_key"].as_str()), (Some("ended"), Some("run.ended_by_person")), "{last}");
        assert!((1..40).contains(&frames_of(&r, &run_id, &plan, 0)));
        assert_eq!(frames_of(&r, &run_id, &plan, 1), 0);
        let t0 = Instant::now();
        while r.h.status_now().mount.and_then(|m| m.park) != Some(skyctl_core::ParkState::Parked) {
            assert!(t0.elapsed().as_secs_f64() < 90.0 * crate::engine::test_slack(), "not parked");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let j = journal(&r, &run_id);
        assert!(j.iter().any(|e| e.k == "end_requested") && j.iter().any(|e| e.k == "end_decision" && e.text("ending") == Some("normal")));
        assert_eq!(replay(&run_id, &j).status, "ended");
        until_unlocked(&r, &plan.id).await;
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    /// A wait for a start time can be paused, the target being waited for skipped while paused (the run stays paused), and the night ended.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_wait_can_be_paused_skipped_and_ended() {
        let _turn = crate::engine::real_time_turn().await;
        let r = rig("ctl-wait").await;
        let (at, night) = start_at(400.0);
        let (plan, run_id) = start(&r, plan_form(Some(&at)), Some(night)).await;
        let w = until_state(&r, &["waiting"], 240).await;
        assert_eq!(w["target_index"], 2, "{w}");
        let (s, v) = post(&r, &run_id, "pause", json!({})).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        until_state(&r, &["paused"], 30).await;
        let (s, v) = post(&r, &run_id, "resume", json!({})).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        until_state(&r, &["waiting"], 30).await;
        let (s, v) = post(&r, &run_id, "end", json!({ "confirm": true })).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        let last = until_state(&r, &["ended", "done", "failed", "stopped"], 60).await;
        assert_eq!(last["state"], "ended", "{last}");
        assert_eq!(journal(&r, &run_id).iter().filter(|e| e.k == "motion_intent" && e.text("kind") == Some("goto")).count(), 1, "the second target never got a Go to");
        until_unlocked(&r, &plan.id).await;
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    /// A run that waits for a person after a mount fault can be ended: only stops are sent, never the park.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_waiting_run_is_ended_without_a_park_after_a_mount_fault() {
        let _turn = crate::engine::real_time_turn().await;
        let r = rig("ctl-fault-end").await;
        let (at, night) = start_at(400.0);
        let mut form = plan_form(Some(&at));
        form.end.then = "park".into();
        let (plan, run_id) = start(&r, form, Some(night)).await;
        until_state(&r, &["waiting"], 240).await;
        crate::night::raise_mount_fault(&r.st.opts.night, "stop_unconfirmed");
        r.st.opts.night.stop.store(true, Ordering::Relaxed);
        let t0 = Instant::now();
        while plan_run(&r).await["waiting_for"] != "resume" {
            assert!(t0.elapsed().as_secs_f64() < 60.0 * crate::engine::test_slack(), "never waits");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        until_unlocked(&r, &plan.id).await;
        let parks = |j: &[crate::runstore::Entry]| j.iter().filter(|e| e.k == "motion_intent" && e.text("kind") == Some("park")).count();
        let (s, v) = post(&r, &run_id, "end", json!({ "confirm": true })).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        let last = until_state(&r, &["ended", "failed", "stopped", "done"], 60).await;
        assert_eq!(last["state"], "ended", "{last}");
        let t0 = Instant::now();
        while replay(&run_id, &journal(&r, &run_id)).status != "ended" {
            assert!(t0.elapsed().as_secs_f64() < 60.0 * crate::engine::test_slack(), "the journal is not finished");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert_eq!(parks(&journal(&r, &run_id)), 0);
        assert!(r.h.status_now().mount.and_then(|m| m.park) != Some(skyctl_core::ParkState::Parked));
        let _ = std::fs::remove_dir_all(&r.dir);
    }
}
