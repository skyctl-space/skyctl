//! A plan's run taken up again (persistent run, slice S6 part 2): after a restart the recovery prologue (`runcheck.rs`) decided the run may carry on
//! (nothing has to move) or is waiting for Resume (something does); this module starts the executor (`planrun.rs`) again from the run's journal.
//!
//! * What was taken is read from the journal (`done_counts`): the executor asks only for what is left, a frame file is counted once (`runrec.rs`),
//!   the interrupted frame is not counted.
//! * A **carry-on** (nothing to move) does not Go to the target again: the mount is where the run left it, and the Go to, the centre, the rotator and
//!   the autofocus of the target in hand are skipped (`ExecOpts::skip_acquire`). A **Resume** by a person (`POST /api/run/{id}/resume`, which says
//!   what will move and asks to confirm) and a **pre-authorised recovery** (`unattended.rs`) go to the target again, through the server's Go to.
//! * The run is the same run: `RunLog::reopen` appends to its journal (a `resumed` line, synced, before anything is sent to a device), the plan's lock
//!   is set again (it lives in memory) and the plan must still be the revision the run started with.

use crate::api::AppState;
use crate::night::{say, unix_now, PlanStatus};
use crate::planrun::{self, ExecOpts, TargetRun};
use crate::runstore::{read_journal, read_journal_on, Loaded, RunState, RunStore};
use std::sync::Arc;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::Ordering;

/// How the run is taken up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// Nothing has to move: by itself, after a restart.
    CarryOn,
    /// A person pressed Resume: what the prologue listed may move.
    Person,
    /// The pre-authorised chain of unattended-nights.md (after its grace and inside its hard limits).
    Preauth,
}

impl How {
    /// The `by` of the `resumed` line. `recovery` and `preauth` count toward the guard of 3 resumes with no frame accepted.
    pub fn by(self) -> &'static str {
        match self {
            How::CarryOn => "recovery",
            How::Person => "person",
            How::Preauth => "recovery",
        }
    }
    pub fn word(self) -> &'static str {
        match self {
            How::CarryOn => "carry_on",
            How::Person => "person",
            How::Preauth => "preauth",
        }
    }
}

/// Why a run could not be taken up (the key of the answer, and the status it goes with).
#[derive(Debug, PartialEq)]
pub enum Refused {
    NoSuchRun,
    NotWaiting,
    NotAPlanRun,
    PlanGone,
    PlanChanged,
    NeedsCamera,
    /// The mount is in alt-az mode: a deep-sky run does not go on with it.
    FieldRotation,
    /// The Guiding Assistant is running.
    Assistant,
    Busy,
    PlanLocked(String),
    Disk,
}

impl Refused {
    pub fn key(&self) -> &'static str {
        match self {
            Refused::NoSuchRun => "error.run.no_such_run",
            Refused::NotWaiting => "error.run.not_waiting",
            Refused::NotAPlanRun => "error.run.not_resumable",
            Refused::PlanGone => "error.run.plan_gone",
            Refused::PlanChanged => "error.run.plan_changed",
            Refused::NeedsCamera => "error.run.needs_camera",
            Refused::FieldRotation => "error.alt_az_field_rotation",
            Refused::Assistant => "error.guide.assistant_running",
            Refused::Busy => "error.night.plan_running",
            Refused::PlanLocked(_) => "error.plan.running",
            Refused::Disk => "error.run.journal_failed",
        }
    }
    pub fn status(&self) -> u16 {
        match self {
            Refused::NoSuchRun | Refused::PlanGone => 404,
            Refused::NeedsCamera => 400,
            _ => 409,
        }
    }
}

/// Frames accepted per node, the filters added up: what the executor does not ask for again.
pub(crate) fn done_counts(state: &RunState) -> BTreeMap<String, u32> {
    state.frames.iter().map(|(k, m)| (k.clone(), m.values().sum())).collect()
}

/// The targets a carry-on does not Go to again: the ones that have a frame already, or whose `acquire` node ended `done`.
pub fn skip_acquire(state: &RunState, targets: &[TargetRun]) -> BTreeSet<String> {
    let done = done_counts(state);
    targets
        .iter()
        .filter(|t| {
            let taken = t.node_ids.iter().any(|n| done.get(n).is_some_and(|c| *c > 0));
            let acquired = state.nodes.get(&format!("{}.acquire", t.id)).is_some_and(|n| n.state == "done");
            taken || acquired
        })
        .map(|t| t.id.clone())
        .collect()
}

/// Takes the active run up again. `Ok` answers at once; the executor goes on in the background.
pub async fn resume(st: AppState, run_id: &str, how: How) -> Result<Value, Refused> {
    take_up(st, run_id, how, false, false).await
}

/// The waiting (or paused) plan run that is the active one, under this id or `active`: `(run_id, plan_id)`.
pub(crate) fn waiting_plan_run(night: &crate::night::Night, id: &str) -> Option<(String, String)> {
    if night.plan_status().is_some_and(|p| p.phase == "running") {
        return None;
    }
    let dirs = night.runs.lock().unwrap_or_else(|e| e.into_inner()).clone()?;
    let store = RunStore::in_state_dir(&dirs.state_dir);
    let Loaded::Run(f) = store.load_active() else { return None };
    if (id != "active" && id != f.run_id) || !matches!(f.state.status.as_str(), "waiting_for_resume" | "paused") {
        return None;
    }
    let read = read_journal_on(store.fs().as_ref(), &store.journal_path(&f.run_id)).ok()?;
    let plan = read.entries.iter().find(|e| e.k == "run_started" && e.text("kind") == Some("plan_run"))?.text("plan_id")?.to_string();
    Some((f.run_id.clone(), plan))
}

/// A person ends a run that waits: it is taken up only to run the plan's End.
pub(crate) async fn end_waiting(st: AppState, run_id: &str, bound: bool) -> Result<Value, Refused> {
    take_up(st, run_id, How::Person, true, bound).await
}

/// `bound`: the person who asks is a key of another box's page.
async fn take_up(st: AppState, run_id: &str, how: How, end: bool, bound: bool) -> Result<Value, Refused> {
    let night = st.opts.night.clone();
    let dirs = night.runs.lock().unwrap_or_else(|e| e.into_inner()).clone().ok_or(Refused::NoSuchRun)?;
    let store = RunStore::in_state_dir(&dirs.state_dir);
    let found = match store.load_active() {
        Loaded::Run(f) if f.run_id == run_id => f,
        _ => return Err(Refused::NoSuchRun),
    };
    if !matches!(found.state.status.as_str(), "waiting_for_resume" | "paused") {
        return Err(Refused::NotWaiting);
    }
    let read = read_journal_on(store.fs().as_ref(), &store.journal_path(run_id)).map_err(|_| Refused::NoSuchRun)?;
    let started = read.entries.iter().find(|e| e.k == "run_started").ok_or(Refused::NoSuchRun)?;
    if started.text("kind") != Some("plan_run") {
        return Err(Refused::NotAPlanRun);
    }
    let plan_id = started.text("plan_id").ok_or(Refused::NotAPlanRun)?.to_string();
    let plan = st.opts.plans.get(&plan_id).ok_or(Refused::PlanGone)?;
    // the night was ended by a person, now or before an interruption: only the End is left
    let end = end || crate::runcontrol::end_requested(&read.entries);
    if !end && !crate::runedit::plan_rev_ok(&read.entries, plan.rev) {
        return Err(Refused::PlanChanged);
    }
    if !end && st.engine.status_now().camera.is_none() {
        return Err(Refused::NeedsCamera);
    }
    if !end && st.engine.status_now().mount.is_some_and(|m| m.alt_az == Some(true)) {
        return Err(Refused::FieldRotation);
    }
    if !end && st.engine.status_now().guide.is_some_and(|g| g.assistant.is_some()) {
        return Err(Refused::Assistant);
    }
    let z = chrono::Local;
    let evening = started
        .fields
        .get("evening")
        .and_then(Value::as_array)
        .and_then(|a| Some((a.first()?.as_i64()?, a.get(1)?.as_i64()?, a.get(2)?.as_i64()?)))
        .unwrap_or_else(|| planrun::evening_of(started.fields.get("started_unix").and_then(Value::as_f64).unwrap_or_else(unix_now), &z));
    let plan_end = plan.form.end.at_local.as_deref().and_then(|h| crate::plannight::on_night(&z, evening, h)).map(|(u, _)| u);
    let done = done_counts(&found.state);
    let panels_done: BTreeSet<String> = started.fields.get("panels_done").and_then(Value::as_array).into_iter().flatten().filter_map(|v| v.as_str().map(str::to_string)).collect();
    let mut plan = plan;
    crate::mosaic::without(&mut plan.form, &panels_done);
    let mut targets = planrun::target_runs(&plan.form, &plan.name, evening, &z, plan_end, &done);
    let mut begun = crate::runedit::begun_ids(&found.state);
    // a target the person skipped is not taken again
    let skipped = crate::runcontrol::skipped_targets(&read.entries);
    for t in targets.iter_mut().filter(|t| skipped.contains(&t.id)) {
        t.req.steps.iter_mut().for_each(|s| s.disabled = true);
    }
    begun.extend(skipped);
    let mount_fault = end && crate::runrec::unresolved_mount_fault(&read.entries).is_some();
    let skip = if how == How::CarryOn { skip_acquire(&found.state, &targets) } else { BTreeSet::new() };

    // from here to the spawn nothing waits: a second Resume cannot also pass
    if night.plan_status().is_some_and(|p| p.phase == "running") {
        return Err(Refused::Busy);
    }
    let boot = crate::runrec::boot_now().boot_id;
    let log = crate::runrec::RunLog::reopen(store, dirs.data_dir.clone(), run_id, how.by(), json!({"how": how.word()}), &boot).map_err(|_| Refused::Disk)?;
    *night.log.lock().unwrap_or_else(|e| e.into_inner()) = Some(log);
    if let Err(e) = st.opts.plans.set_running(&plan.id, run_id) {
        crate::nightrun::finish_as(&night, "ended", "not_resumed");
        return Err(match e {
            crate::planstore::StoreError::Running(r) => Refused::PlanLocked(r),
            _ => Refused::PlanGone,
        });
    }
    let frames_left: u32 = targets.iter().flat_map(|t| t.req.steps.iter().filter(|s| !s.disabled).map(|s| s.frames)).sum();
    let (message, message_key, message_params) = say("run.resumed", &[("how", how.word().to_string())]);
    night.stop.store(false, Ordering::Relaxed);
    // what the journal says another box's page did to this run, before this or an earlier restart
    let remote = read.entries.iter().any(|e| ["remote", "remote_start"].iter().any(|k| e.fields.get(*k) == Some(&Value::Bool(true))));
    night.remote_hand.store(remote, Ordering::Relaxed);
    if bound {
        crate::runend::remote_hand(&night);
    }
    crate::runcontrol::clear(&night);
    night.hold.store(true, Ordering::Relaxed);
    *night.outcome.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *night.recovery.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *night.plan.lock().unwrap_or_else(|e| e.into_inner()) = Some(PlanStatus { phase: "running", message, message_key, message_params, step: 0, steps_total: 0, round: 1, rounds: 1, filter: None, frames_done: 0, frames_total: frames_left, started_unix: unix_now(), ended_unix: None, ends_at_unix: plan_end, flip: None, dither: None, nodes: Default::default() });
    let out = json!({ "run_id": run_id, "plan_id": plan.id, "how": how.word(), "targets": targets.len(), "frames_left": frames_left });
    crate::bgtasks::spawn(&st.opts.night, planrun::execute(st.clone(), plan, Some(run_id.to_string()), targets, plan_end, ExecOpts { unpark: how == How::Person && started.fields.get("unpark") == Some(&Value::Bool(true)) && !read.entries.iter().any(|e| e.k == "unparked"), resumed: true, cool_off: false, skip_acquire: skip, evening: Some(evening), begun, panels_done, end_now: end.then_some(how == How::Person), mount_fault }));
    Ok(out)
}

// ------------------------------------------------------------------ the route

use crate::api::error_body;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;

#[derive(serde::Deserialize, Default, schemars::JsonSchema)]
pub struct ResumeBody {
    /// Required while something has to move (`status.run_recovery.will_move`): the person has read what the Resume will do.
    #[serde(default)]
    pub confirm: bool,
}

pub(crate) fn refuse(status: StatusCode, key: &str, params: &[(&str, String)]) -> Response {
    (status, Json(error_body(&crate::msg::keyed(key, params)))).into_response()
}

/// `POST /api/run/:id/resume` (tag `moves`): takes an interrupted plan run up again. While the run waits for something to move the body must say
/// `{"confirm": true}` (`409 error.run.confirm_the_moves` otherwise, with `will_move`); the executor then goes to the target again through the
/// server's Go to. It never moves anything else.
pub async fn route(State(st): State<AppState>, Path(id): Path<String>, bound: Option<axum::extract::Extension<crate::access_http::BoundKey>>, body: Option<Json<ResumeBody>>) -> Response {
    let confirm = body.map(|b| b.0.confirm).unwrap_or(false);
    if let Some(r) = crate::runcontrol::unpause(&st, &id, confirm) {
        if bound.is_some() && r.status().is_success() {
            crate::runend::remote_hand(&st.opts.night);
        }
        return r;
    }
    let mut will_move: Vec<String> = st.opts.night.recovery.lock().unwrap_or_else(|e| e.into_inner()).as_ref().filter(|r| r.run_id == id).map(|r| r.will_move.clone()).unwrap_or_default();
    if will_move.is_empty() {
        // a mount fault that no Resume has answered (also after a restart, when the page has no view of it): the mount must move again, so the person confirms
        let dirs = st.opts.night.runs.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let faulty = dirs.and_then(|d| read_journal(&RunStore::in_state_dir(&d.state_dir).journal_path(&id)).ok()).is_some_and(|j| crate::runrec::unresolved_mount_fault(&j.entries).is_some());
        if faulty {
            will_move.push("mount_must_move".to_string());
        }
    }
    // a run that stayed paused over a restart goes to its target again, whether or not the devices have been read yet
    if will_move.is_empty() {
        let dirs = st.opts.night.runs.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if dirs.is_some_and(|d| matches!(RunStore::in_state_dir(&d.state_dir).load_active(), Loaded::Run(f) if f.run_id == id && f.state.status == "paused")) {
            will_move.push("mount_must_move".to_string());
        }
    }
    if !will_move.is_empty() && !confirm {
        return (StatusCode::CONFLICT, Json(json!({ "error": crate::msg::keyed("error.run.confirm_the_moves", &[("moves", will_move.join(", "))]), "will_move": will_move }))).into_response();
    }
    match take_up(st, &id, How::Person, false, bound.is_some()).await {
        Ok(v) => Json(v).into_response(),
        Err(Refused::PlanLocked(r)) => refuse(StatusCode::CONFLICT, "error.plan.running", &[("run_id", r)]),
        Err(e) => refuse(StatusCode::from_u16(e.status()).unwrap_or(StatusCode::CONFLICT), e.key(), &[]),
    }
}

/// `POST /api/run/:id/wait` (tag `session`): the person says Wait during the grace of "Go back to the plan": the box does not go back by itself and
/// the run stays waiting for Resume. It sends nothing to a device (a line in the journal).
pub async fn wait_route(State(st): State<AppState>, Path(id): Path<String>) -> Response {
    let Some(dirs) = st.opts.night.runs.lock().unwrap_or_else(|e| e.into_inner()).clone() else { return refuse(StatusCode::NOT_FOUND, "error.run.no_such_run", &[]) };
    let store = RunStore::in_state_dir(&dirs.state_dir);
    if crate::unattended::wait_route_effect(&store, &id) {
        Json(json!({ "run_id": id, "waiting": true })).into_response()
    } else {
        refuse(StatusCode::CONFLICT, "error.run.not_waiting", &[])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crashpoints::{self, points};
    use crate::planrun::tests::{call, make_plan, plan_form, plan_run, rig, until_state, Rig};
    use crate::plandoc::PlanDoc;
    use crate::runrec::{recover, Boot, Decision, RunLog};
    use crate::runstore::{read_journal, replay, Sync};
    use serde_json::Map;
    use std::path::Path;
    use std::time::{Duration, Instant};

    fn fields(v: Value) -> Map<String, Value> {
        v.as_object().cloned().unwrap_or_default()
    }

    fn boot(id: &str) -> Boot {
        Boot { now_unix: unix_now(), ntp_synced: false, boot_id: id.into() }
    }

    fn t() -> String {
        crate::runrec::now_utc()
    }

    /// The journal of a plan run that was cut: target 1 took `t1` frames of its block, target 2 took `t2` (each with its Go to done), `preauth` as the
    /// person chose. Fake frame files: the journal alone says what was taken. Then the restart: `recover` writes what it finds.
    fn cut(r: &Rig, plan: &PlanDoc, t1: u32, t2: u32, preauth: &str, flip: Option<f64>) -> (RunStore, String, crate::runrec::Recovered) {
        let store = RunStore::in_state_dir(&r.dir.join("state"));
        let doc = crate::plancompile::compile(&plan.form, &plan.name, plan.rev);
        let z = chrono::Local;
        let ev = planrun::evening_of(unix_now(), &z);
        let mut s = fields(json!({"kind": "plan_run", "plan_id": plan.id, "plan_rev": plan.rev, "evening": [ev.0, ev.1, ev.2], "had_mount": true, "had_rotator": false, "preauth": preauth, "boot": "boot-a", "started_unix": unix_now() - 60.0}));
        if let Some(f) = flip {
            s.insert("flip_after_min".into(), json!(f));
        }
        let run_id = crate::runrec::new_run_id();
        let mut j = store.start(&run_id, &doc, &t(), s).unwrap();
        for (k, (tg, n)) in plan.form.targets.iter().zip([t1, t2]).enumerate() {
            let acq = format!("{}.acquire", tg.id);
            let node = format!("{}.{}.expose", tg.id, tg.blocks[0].id);
            j.append(&t(), "node_started", fields(json!({"node": acq})), Sync::Now).unwrap();
            j.append(&t(), "node_ended", fields(json!({"node": acq, "result": "done"})), Sync::Now).unwrap();
            j.append(&t(), "node_started", fields(json!({"node": node, "filter": "L", "boot": "boot-a"})), Sync::Now).unwrap();
            for i in 0..n {
                j.append(&t(), "frame_accepted", fields(json!({"node": node, "filter": "L", "file": format!("fake{k}/f{i}.fits"), "size": 1})), Sync::Now).unwrap();
            }
        }
        drop(j);
        let rec = recover(&store, &r.dir.join("data"), &boot("boot-b")).expect("the run is found");
        (store, run_id, rec)
    }

    async fn goto_m31(r: &Rig) {
        let (s, v) = call(&r.app, "POST", "/api/mount/goto", json!({ "object_id": "dso:M 31", "confirm": true, "allow_unsynced_clock": true })).await;
        assert_eq!(s, axum::http::StatusCode::OK, "{v}");
        let t0 = Instant::now();
        loop {
            let st = r.h.status_now();
            if st.goto.is_none() && st.mount.as_ref().is_some_and(|m| m.slewing != Some(true) && m.tracking) && t0.elapsed().as_secs() > 2 {
                break;
            }
            assert!(t0.elapsed().as_secs() < 120, "the Go to never ended");
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }

    fn kinds(store: &RunStore, id: &str) -> Vec<String> {
        read_journal(&store.journal_path(id)).unwrap().entries.iter().map(|e| e.k.clone()).collect()
    }

    /// The restart of the box with the mount where the run left it: the prologue reads the devices, finds nothing to move and the executor takes the
    /// run up again by itself, asking only for the frames that are left and not going to the target again.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_run_with_nothing_to_move_carries_on_by_itself_and_takes_only_what_is_left() {
        let _turn = crate::engine::real_time_turn().await;
        let r = rig("carry").await;
        let plan = make_plan(&r, plan_form(None));
        goto_m31(&r).await;
        let (store, run_id, rec) = cut(&r, &plan, 2, 1, "wait_for_me", None);
        let pending = rec.pending.expect("the devices are to be read");
        let before = kinds(&store, &run_id).len();
        let rig_ = crate::runcheck::EngineRig { engine: r.h.clone(), night: r.st.opts.night.clone(), app: Some(r.st.clone()) };
        let done = crate::runcheck::prologue(&rig_, &store, &pending, &crate::runcheck::Config { device_wait_s: 20.0, poll_s: 1.0, watch: false }).await.unwrap();
        assert_eq!(done.decision, Decision::CarryOn, "{:?}", done.assessment);
        let last = until_state(&r, &["done", "failed", "ended", "stopped"], 240).await;
        assert_eq!(last["state"], "done", "{last}");
        // the status says the run carried on by itself, with the cause as a word the page translates
        let carried = crate::planrun::tests::call(&r.app, "GET", "/api/status", json!({})).await.1["run_carried_on"].clone();
        assert_eq!((carried["run_id"].as_str(), carried["message_key"].as_str(), carried["cause_key"].as_str().map(|k| k.starts_with("run.recovery.cause."))), (Some(run_id.as_str()), Some("run.carried_on"), Some(true)), "{carried}");
        let j = read_journal(&store.journal_path(&run_id)).unwrap();
        let after: Vec<&crate::runstore::Entry> = j.entries.iter().skip(before).collect();
        assert!(after.iter().any(|e| e.k == "resumed" && e.text("by") == Some("recovery") && e.text("how") == Some("carry_on")), "{:?}", after.iter().map(|e| &e.k).collect::<Vec<_>>());
        assert!(!after.iter().any(|e| e.k == "motion_intent"), "nothing was sent to a mount that was where it was: {:?}", after.iter().map(|e| &e.k).collect::<Vec<_>>());
        let state = replay(&run_id, &j.entries);
        let n2 = format!("{}.{}.expose", plan.form.targets[1].id, plan.form.targets[1].blocks[0].id);
        assert_eq!(state.frames.get(&n2).map(|m| m.values().sum::<u32>()), Some(2), "one before the cut, one now: {:?}", state.frames);
        let n1 = format!("{}.{}.expose", plan.form.targets[0].id, plan.form.targets[0].blocks[0].id);
        assert_eq!(state.frames.get(&n1).map(|m| m.values().sum::<u32>()), Some(2), "the first target was not taken again");
        assert_eq!(state.status, "ended");
        crate::planrun::tests::until_unlocked(&r, &plan.id).await;
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    /// A mount that has to move waits for a person; Resume lists the moves and asks, then the executor goes to the target again and finishes.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn resume_by_a_person_asks_first_then_goes_to_the_target_again() {
        let _turn = crate::engine::real_time_turn().await;
        let r = rig("person").await;
        let plan = make_plan(&r, plan_form(None));
        // the mount stands at home (it lost its position): something has to move
        r.h.call(crate::engine::Command::MountHome { switched_on_at_home: true }).await.ok();
        let t0 = Instant::now();
        while !r.h.status_now().mount.as_ref().is_some_and(|m| m.at_home == Some(true)) {
            assert!(t0.elapsed().as_secs_f64() < 60.0 * crate::engine::test_slack(), "the mount never went home");
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        let (store, run_id, rec) = cut(&r, &plan, 2, 0, "wait_for_me", None);
        let rig_ = crate::runcheck::EngineRig { engine: r.h.clone(), night: r.st.opts.night.clone(), app: Some(r.st.clone()) };
        let done = crate::runcheck::prologue(&rig_, &store, &rec.pending.unwrap(), &crate::runcheck::Config { device_wait_s: 20.0, poll_s: 1.0, watch: false }).await.unwrap();
        assert!(matches!(done.decision, Decision::Wait(_)), "{:?}", done.decision);
        assert!(plan_run(&r).await.is_null(), "nothing runs by itself");
        assert!(r.st.opts.night.plan_status().is_none_or(|p| p.phase != "running"));
        // a Resume without confirm says what will move and does nothing
        let (s, v) = call(&r.app, "POST", &format!("/api/run/{run_id}/resume"), json!({})).await;
        assert_eq!(s, axum::http::StatusCode::CONFLICT, "{v}");
        assert!(v["will_move"].as_array().is_some_and(|a| !a.is_empty()), "{v}");
        assert!(r.h.status_now().goto.is_none());
        let (s, v) = call(&r.app, "POST", &format!("/api/run/{run_id}/resume"), json!({ "confirm": true })).await;
        assert_eq!(s, axum::http::StatusCode::OK, "{v}");
        let last = until_state(&r, &["done", "failed", "ended", "stopped"], 240).await;
        assert_eq!(last["state"], "done", "{last}");
        let j = read_journal(&store.journal_path(&run_id)).unwrap();
        assert!(j.entries.iter().any(|e| e.k == "resumed" && e.text("by") == Some("person")));
        let goto = j.entries.iter().filter(|e| e.k == "motion_intent" && e.text("kind") == Some("goto")).count();
        assert_eq!(goto, 1, "the target of the interrupted run was gone to once more, the finished one never");
        // a second Resume finds a run that does not wait
        let (s, _) = call(&r.app, "POST", &format!("/api/run/{run_id}/resume"), json!({ "confirm": true })).await;
        assert!(s == axum::http::StatusCode::NOT_FOUND || s == axum::http::StatusCode::CONFLICT);
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    /// A plan that was changed since the run started is never run again from a journal that does not match it.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_changed_plan_is_not_resumed() {
        let _turn = crate::engine::real_time_turn().await;
        let r = rig("changed").await;
        let plan = make_plan(&r, plan_form(None));
        let (_store, run_id, _rec) = cut(&r, &plan, 1, 0, "wait_for_me", None);
        let mut f = plan.form.clone();
        f.end.then = "home".into();
        r.st.opts.plans.replace(&plan.id, "Night one", None, f, Map::new(), Some(plan.rev)).unwrap_or_else(|e| panic!("{e:?}"));
        let (s, v) = call(&r.app, "POST", &format!("/api/run/{run_id}/resume"), json!({ "confirm": true })).await;
        assert_eq!(s, axum::http::StatusCode::CONFLICT, "{v}");
        assert!(v["error"].as_str().unwrap().contains("changed"), "{v}");
        assert!(r.st.opts.night.plan_status().is_none());
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    /// "Go back to the plan" never moves a mount that says it is at home (it may have lost its position): the chain stops at its first limit, says
    /// why, and the run keeps waiting for a person. A Wait during the grace ends the chain.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn go_back_to_the_plan_stops_at_a_lost_mount_and_a_wait_ends_the_grace() {
        let _turn = crate::engine::real_time_turn().await;
        let r = rig("preauth").await;
        let plan = make_plan(&r, plan_form(None));
        r.h.call(crate::engine::Command::MountHome { switched_on_at_home: true }).await.ok();
        let t0 = Instant::now();
        while !r.h.status_now().mount.as_ref().is_some_and(|m| m.at_home == Some(true)) {
            assert!(t0.elapsed().as_secs_f64() < 60.0 * crate::engine::test_slack(), "the mount never went home");
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        let (store, run_id, _rec) = cut(&r, &plan, 1, 0, "go_back_to_the_plan", None);
        let limits = crate::unattended::Limits { grace_s: 0.5, ..Default::default() };
        let out = crate::unattended::chain(r.st.clone(), run_id.clone(), limits).await;
        assert_eq!(out, Err(crate::unattended::Refusal::MountLostItsPosition));
        let k = kinds(&store, &run_id);
        assert!(k.contains(&"preauth_grace".to_string()) && k.contains(&"preauth_refused".to_string()), "{k:?}");
        assert!(!k.contains(&"motion_intent".to_string()) && !k.contains(&"preauth_proof".to_string()), "no picture was needed, and nothing moved: {k:?}");
        assert!(r.h.status_now().goto.is_none());
        // the person says Wait during a longer grace: the chain ends, nothing else is written
        let st2 = r.st.clone();
        let id2 = run_id.clone();
        let h = tokio::spawn(async move { crate::unattended::chain(st2, id2, crate::unattended::Limits { grace_s: 30.0, ..Default::default() }).await });
        let t1 = Instant::now();
        loop {
            let (s, v) = call(&r.app, "POST", &format!("/api/run/{run_id}/wait"), json!({})).await;
            if s == axum::http::StatusCode::OK {
                break;
            }
            assert!(t1.elapsed().as_secs_f64() < 10.0 * crate::engine::test_slack(), "{s} {v}");
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        assert_eq!(tokio::time::timeout(Duration::from_secs_f64(10.0 * crate::engine::test_slack()), h).await.expect("the chain ends").unwrap(), Ok(()));
        assert!(kinds(&store, &run_id).contains(&"preauth_cancelled".to_string()));
        assert!(!kinds(&store, &run_id).contains(&"resumed".to_string()));
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    /// A run left with `wait_for_me` has no chain at all.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn wait_for_me_never_starts_a_chain() {
        let _turn = crate::engine::real_time_turn().await;
        let r = rig("waitforme").await;
        let plan = make_plan(&r, plan_form(None));
        let (store, run_id, _rec) = cut(&r, &plan, 1, 0, "wait_for_me", None);
        let before = kinds(&store, &run_id);
        assert_eq!(crate::unattended::chain(r.st.clone(), run_id.clone(), crate::unattended::Limits { grace_s: 0.0, ..Default::default() }).await, Ok(()));
        assert_eq!(kinds(&store, &run_id), before, "not a line was written");
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    /// The shutdown (SIGTERM) ends the executor at once: the journal says `interrupted`, the task is gone (so its handle to the engine is released and the
    /// engine can stop), nothing is sent to a device, and the next start reads the run as an interruption.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn the_shutdown_ends_a_live_run_at_once_and_the_next_start_reads_it_as_cut() {
        let _turn = crate::engine::real_time_turn().await;
        let r = rig("shutdown").await;
        let (at, night) = crate::planrun::tests::start_at(600.0);
        let plan = make_plan(&r, plan_form(Some(&at)));
        let (s, v) = call(&r.app, "POST", "/api/run", json!({ "plan_id": plan.id, "night": night })).await;
        assert_eq!(s, axum::http::StatusCode::OK, "{v}");
        let run_id = v["run_id"].as_str().unwrap().to_string();
        until_state(&r, &["waiting"], 240).await;
        assert_eq!(crate::bgtasks::live(&r.st.opts.night), 1);
        let t0 = Instant::now();
        assert_eq!(crate::bgtasks::interrupt_all(&r.st.opts.night), 1);
        let t = Instant::now();
        while crate::bgtasks::live(&r.st.opts.night) > 0 {
            assert!(t.elapsed().as_secs() < 5, "the task did not end");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(t0.elapsed().as_secs() < 5);
        let store = RunStore::in_state_dir(&r.dir.join("state"));
        let k = kinds(&store, &run_id);
        assert_eq!(k.last().map(String::as_str), Some("interrupted"), "{k:?}");
        // the next start: the run is found, still `running`, and decided like a cut one
        let rec = recover(&store, &r.dir.join("data"), &boot("boot-next")).expect("the run is found");
        assert!(rec.pending.is_some(), "the devices are to be read again");
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    // ---- the journal side: no engine, every cut

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("skyctl-resume-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("data")).unwrap();
        d
    }

    fn open_cut(dir: &Path) -> (RunStore, String) {
        let store = RunStore::in_state_dir(&dir.join("state"));
        let l = RunLog::start(RunStore::in_state_dir(&dir.join("state")), dir.join("data"), &crate::rundoc::Document::new(), fields(json!({"kind": "plan_run", "had_mount": true})), "boot-a").unwrap();
        let id = l.run_id.clone();
        drop(l);
        let r = recover(&store, &dir.join("data"), &boot("boot-b")).unwrap();
        assert!(matches!(r.decision, Decision::Wait(_)));
        (store, id)
    }

    /// A cut just before the `resumed` line leaves a run that still waits and a restart decides the same; a cut just after leaves the line and the run
    /// "running", which the next start reads as an interruption again. Neither counts a frame, neither leaves a move open, and `resumed` by recovery
    /// is what the boot-loop guard counts.
    #[test]
    fn a_cut_around_the_resumed_line_leaves_a_run_that_loads_and_is_decided_again() {
        for (point, line) in [(points::RESUME_BEFORE_LINE, false), (points::RESUME_AFTER_LINE, true)] {
            let d = tmp(&format!("cut-{}", point.replace('.', "_")));
            let (store, id) = open_cut(&d);
            crashpoints::arm(point, 1);
            let cut = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| RunLog::reopen(RunStore::in_state_dir(&d.join("state")), d.join("data"), &id, "recovery", json!({"how": "carry_on"}), "boot-b").map(|_| ())));
            crashpoints::disarm();
            assert!(cut.is_err(), "{point} was never reached");
            let k = kinds(&store, &id);
            assert_eq!(k.iter().filter(|x| *x == "resumed").count(), usize::from(line), "{point}: {k:?}");
            for boot_id in ["boot-c", "boot-d"] {
                let r = recover(&store, &d.join("data"), &boot(boot_id)).expect("loads again");
                assert!(!matches!(r.decision, Decision::Over | Decision::NightOver), "{point}: {:?}", r.decision);
            }
            assert!(crate::runcheck::RunFacts::from_entries(&read_journal(&store.journal_path(&id)).unwrap().entries).open_motions.is_empty());
        }
    }

    /// Property test 4, the journal side: whatever prefix of a two-target run's journal a power cut leaves, what is asked of the executor is what is
    /// left (never more than the plan wants, never a frame twice), a Go to is skipped only for a target that has a frame or finished its Go to, and a run
    /// resumed three times with no frame is given up.
    #[test]
    fn whatever_a_cut_leaves_the_executor_is_asked_only_for_what_is_left() {
        let form = crate::plandoc::tests::sample_form(2);
        let (a, b) = (&form.targets[0], &form.targets[1]);
        let node = |t: &crate::plandoc::Target| format!("{}.{}.expose", t.id, t.blocks[0].id);
        let want = |t: &crate::plandoc::Target| t.blocks[0].count;
        let mut lines: Vec<(String, Value)> = vec![];
        for (t, n) in [(a, 3u32), (b, 2u32)] {
            lines.push(("node_started".into(), json!({"node": format!("{}.acquire", t.id)})));
            lines.push(("node_ended".into(), json!({"node": format!("{}.acquire", t.id), "result": "done"})));
            lines.push(("node_started".into(), json!({"node": node(t), "filter": "L"})));
            for i in 0..n {
                lines.push(("frame_accepted".into(), json!({"node": node(t), "filter": "L", "file": format!("{}/{i}.fits", t.id)})));
            }
            lines.push(("node_ended".into(), json!({"node": node(t), "result": "done"})));
        }
        let ev = (2026, 12, 21);
        for k in 0..=lines.len() {
            let entries: Vec<crate::runstore::Entry> = std::iter::once(("run_started".to_string(), json!({})))
                .chain(lines[..k].iter().cloned())
                .enumerate()
                .map(|(i, (kind, f))| crate::runstore::Entry { n: i as u64 + 1, t: t(), k: kind, fields: fields(f) })
                .collect();
            let state = replay("run_x", &entries);
            let done = done_counts(&state);
            let runs = planrun::target_runs(&form, "P", ev, &crate::plannight::FixedZone(0), None, &done);
            let skip = skip_acquire(&state, &runs);
            for t in &runs {
                let asked: u32 = t.req.steps.iter().filter(|s| !s.disabled).map(|s| s.frames).sum();
                let taken = done.get(&node(form.targets.iter().find(|x| x.id == t.id).unwrap())).copied().unwrap_or(0);
                let w = want(form.targets.iter().find(|x| x.id == t.id).unwrap()) * form.targets.iter().find(|x| x.id == t.id).unwrap().rounds.max(1);
                assert_eq!(asked + taken.min(w), w, "cut {k}: {} asked for {asked} with {taken} taken of {w}", t.id);
                assert_eq!(t.all_done(), taken >= w, "cut {k}");
                let begun = taken > 0 || state.nodes.get(&format!("{}.acquire", t.id)).is_some_and(|n| n.state == "done");
                assert_eq!(skip.contains(&t.id), begun, "cut {k}: a Go to is skipped exactly for a target that was gone to");
            }
        }
        // three resumes by recovery with no frame accepted after them: given up
        let mut e: Vec<crate::runstore::Entry> = vec![];
        for i in 0..3 {
            e.push(crate::runstore::Entry { n: i + 1, t: t(), k: "resumed".into(), fields: fields(json!({"by": "recovery"})) });
        }
        assert_eq!(crate::runrec::resumes_without_frame(&e), 3);
    }

    /// The power-cut disk: a run is taken up again and carries on, with a cut after every disk operation; the run loads, nothing is counted twice, the
    /// snapshot equals the replay and `resumed` is there at most once.
    #[test]
    fn a_power_cut_after_every_disk_operation_of_a_resume_leaves_a_run_that_loads() {
        use crate::simdisk::{Choice, DataFate, SimFs};
        let data = tmp("simcut");
        let fs = Arc::new(SimFs::new("/sim"));
        let store = RunStore::with_fs("/sim/runs", fs.clone());
        let l = RunLog::start(RunStore::with_fs("/sim/runs", fs.clone()), data.clone(), &crate::rundoc::Document::new(), fields(json!({"kind": "plan_run"})), "boot-a").unwrap();
        let id = l.run_id.clone();
        drop(l);
        recover(&store, &data, &boot("boot-b")).unwrap();
        let start = fs.op_count();
        let mut l = RunLog::reopen(RunStore::with_fs("/sim/runs", fs.clone()), data.clone(), &id, "recovery", json!({"how": "carry_on"}), "boot-b").unwrap();
        l.node_started("n1", Some("L"));
        l.node_ended("n1", Some("L"), "done");
        l.finish("ended", "done");
        let n = fs.op_count();
        let mut cases = 0;
        for k in start..=n {
            for dirs in [0usize, 2, 6] {
                for fate in [DataFate::Lost, DataFate::Kept, DataFate::Torn(4)] {
                    let crashed = Arc::new(fs.crash(k, &Choice::Level { dirs, data: fate }));
                    let st = RunStore::with_fs("/sim/runs", crashed.clone());
                    cases += 1;
                    if recover(&st, &data, &boot("boot-c")).is_some() {
                        if let Loaded::Run(f) = st.load_active() {
                            let j = read_journal_on(crashed.as_ref(), &st.journal_path(&id)).unwrap();
                            assert!(j.entries.iter().filter(|e| e.k == "resumed").count() <= 1, "cut {k}");
                            assert_eq!(f.state, replay(&id, &j.entries), "cut {k}: snapshot and replay differ");
                        }
                    }
                }
            }
        }
        assert!(cases > 30);
    }

    /// A run that was paused when the box stopped stays paused: nothing carries it on, the status says so, and Resume asks before it goes
    /// to the target again.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_paused_run_stays_paused_over_a_restart_and_resume_asks_first() {
        let _turn = crate::engine::real_time_turn().await;
        let r = rig("paused-restart").await;
        let plan = make_plan(&r, plan_form(None));
        let (store, run_id) = cut_with(&r, &plan, 1, 0, &[("paused", json!({"by": "person"}))]);
        let rec = recover(&store, &r.dir.join("data"), &boot("boot-c")).expect("the run is found");
        assert_eq!(rec.decision, Decision::StayPaused);
        let pending = rec.pending.expect("the devices are still to be read");
        let rig_ = crate::runcheck::EngineRig { engine: r.h.clone(), night: r.st.opts.night.clone(), app: Some(r.st.clone()) };
        crate::runcheck::prologue(&rig_, &store, &pending, &crate::runcheck::Config { device_wait_s: 20.0, poll_s: 1.0, watch: false }).await.unwrap();
        let v = call(&r.app, "GET", "/api/status", json!({})).await.1["run_recovery"].clone();
        assert_eq!((v["headline_key"].as_str(), v["phase"].as_str()), (Some("run.recovery.paused"), Some("waiting_for_resume")), "{v}");
        let (s, v) = call(&r.app, "POST", &format!("/api/run/{run_id}/resume"), json!({})).await;
        assert_eq!(s, axum::http::StatusCode::CONFLICT, "{v}");
        assert!(!kinds(&store, &run_id).contains(&"resumed".to_string()));
        let (s, v) = call(&r.app, "POST", &format!("/api/run/{run_id}/resume"), json!({ "confirm": true })).await;
        assert_eq!(s, axum::http::StatusCode::OK, "{v}");
        let last = until_state(&r, &["done", "failed", "ended", "stopped"], 240).await;
        assert_eq!(last["state"], "done", "{last}");
        crate::planrun::tests::until_unlocked(&r, &plan.id).await;
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    /// The power goes between "End the night now" and the End: the box never images on and never moves by itself; a skipped target is not
    /// taken again.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn an_end_or_a_skip_asked_before_a_power_cut_is_kept_and_nothing_moves_by_itself() {
        let _turn = crate::engine::real_time_turn().await;
        let r = rig("end-restart").await;
        let mut form = plan_form(None);
        form.end.then = "park".into();
        let plan = make_plan(&r, form);
        let skip = json!({"target": plan.form.targets[0].id, "by": "person"});
        let (store, run_id) = cut_with(&r, &plan, 1, 0, &[("skip_requested", skip), ("end_requested", json!({"by": "person"}))]);
        resume(r.st.clone(), &run_id, How::CarryOn).await.unwrap();
        let last = until_state(&r, &["done", "failed", "ended", "stopped"], 120).await;
        assert_eq!(last["state"], "ended", "{last}");
        crate::planrun::tests::until_unlocked(&r, &plan.id).await;
        let j = read_journal(&store.journal_path(&run_id)).unwrap();
        assert!(!j.entries.iter().any(|e| e.k == "motion_intent"), "nothing moved by itself");
        assert!(j.entries.iter().any(|e| e.k == "end_skipped" && e.text("why") == Some("after_interruption")));
        let from = j.entries.iter().position(|e| e.k == "resumed").unwrap();
        assert!(!j.entries[from..].iter().any(|e| e.k == "node_started"), "no frame is taken");
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    /// `cut` (below) with more lines of the run that was cut.
    fn cut_with(r: &Rig, plan: &PlanDoc, t1: u32, t2: u32, more: &[(&str, Value)]) -> (RunStore, String) {
        let (store, run_id, _) = cut(r, plan, t1, t2, "wait_for_me", None);
        let mut j = crate::runstore::Journal::open_on(store.fs(), &store.journal_path(&run_id)).unwrap();
        for (k, v) in more {
            j.append(&t(), k, fields(v.clone()), Sync::Now).unwrap();
        }
        (store, run_id)
    }

}
