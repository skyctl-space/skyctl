//! The night plan's journal (persistent run, slice S3): the glue between the night runner (`night.rs`) and the run folder (`runrec.rs`).
//! Every call is a no-op when the box has no run folder set (a test, a runner with no disk). A failure of the box's disk never stops a night.

use crate::night::{Flat, Night, PlanRequest};
use crate::rundoc::{Document, Node};
use crate::runrec::RunLog;
use crate::runstore::RunStore;
use serde_json::{json, Map, Value};
use std::path::PathBuf;

/// Where the runs live: the state folder and the capture folder.
#[derive(Clone)]
pub struct RunsDirs {
    pub state_dir: PathBuf,
    pub data_dir: PathBuf,
}

fn lock<T>(m: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The document of a night plan: one target with an `expose` node per step (`step1`, `step2`...), and the plan itself kept whole in `night_plan`
/// so that a later slice can start it again from a step.
pub fn document(req: &PlanRequest, flat: &Flat) -> Document {
    let mut doc = Document::new();
    doc.name = Some(flat.name.clone()).filter(|n| !n.is_empty());
    let children = flat
        .list
        .iter()
        .enumerate()
        .filter(|(_, s)| !s.disabled)
        .map(|(i, s)| {
            let mut f = Map::new();
            f.insert("frames".into(), json!(s.frames));
            if let Some(x) = &s.filter {
                f.insert("filter".into(), json!(x));
            }
            Node { id: format!("step{}", i + 1), kind: "expose".into(), children: vec![], fields: f }
        })
        .collect();
    doc.targets = vec![Node { id: "night".into(), kind: "target".into(), children, fields: Map::new() }];
    doc.extra.insert("night_plan".into(), serde_json::to_value(req).unwrap_or(Value::Null));
    doc
}

pub fn begin(night: &Night, req: &PlanRequest, flat: &Flat, st: &crate::status::Status) {
    let Some(d) = lock(&night.runs).clone() else { return };
    let mut started = Map::new();
    started.insert("kind".into(), json!("night_plan"));
    if let Some(t) = req.end_at_unix {
        started.insert("night_ends_unix".into(), json!(t));
    }
    // what the devices were when the night began: the recovery prologue (`runcheck.rs`) looks at the same ones
    started.insert("had_mount".into(), json!(st.mount.is_some()));
    started.insert("had_rotator".into(), json!(st.rotator.is_some()));
    if let Some(f) = req.flip_after_min {
        started.insert("flip_after_min".into(), json!(f));
    }
    let boot = crate::runrec::boot_now().boot_id;
    match RunLog::start(RunStore::in_state_dir(&d.state_dir), d.data_dir, &document(req, flat), started, &boot) {
        Ok(l) => *lock(&night.log) = Some(l),
        Err(e) => log::warn!("the night's run journal could not be started ({e}): this night cannot be resumed after a power cut"),
    }
}

/// A plan run begins (`planrun.rs`): its compiled tree is the document, `started` what `run_started` keeps. The run's id; `None` when the box has no
/// run folder (a test, a box with no disk) or the journal could not be started: the run then goes on without one, as the night runner does.
pub fn begin_run(night: &Night, doc: &Document, started: Map<String, Value>) -> Option<String> {
    let d = lock(&night.runs).clone()?;
    let boot = crate::runrec::boot_now().boot_id;
    match RunLog::start(RunStore::in_state_dir(&d.state_dir), d.data_dir, doc, started, &boot) {
        Ok(l) => {
            let id = l.run_id.clone();
            *lock(&night.log) = Some(l);
            Some(id)
        }
        Err(e) => {
            log::warn!("the run's journal could not be started ({e}): this run cannot be resumed after a power cut");
            None
        }
    }
}

/// A node that is not a step of frames begins (a Go to, a wait).
pub fn node_begin(night: &Night, node: &str) {
    if let Some(l) = lock(&night.log).as_mut() {
        l.node_started(node, None);
    }
}

/// The run is over with this journal line and reason (a start that did not go through).
pub fn finish_as(night: &Night, kind: &str, reason: &str) {
    if let Some(mut l) = lock(&night.log).take() {
        l.finish(kind, reason);
    }
}

/// The run waits for a person after a mount fault: the journal says so and the run stays active (it can be resumed). Without a journal: nothing.
pub fn wait_for_resume(night: &Night, why: &[&str], end_not_done: &[&str]) -> bool {
    match lock(&night.log).take() {
        Some(mut l) => {
            l.wait_for_resume(why, end_not_done);
            true
        }
        None => false,
    }
}

/// A step (or the part of one) begins. Returns its node id.
pub fn node_started(night: &Night, filter: Option<&str>) -> String {
    let step = night.plan_status().map(|p| p.step).unwrap_or(0);
    // a plan run names the nodes after the plan's own (`tgt_x.blk_y.expose`); the night runner's own are `stepN`
    let node = lock(&night.node_ids).get((step as usize).wrapping_sub(1)).cloned().unwrap_or_else(|| format!("step{step}"));
    if let Some(l) = lock(&night.log).as_mut() {
        l.node_started(&node, filter);
    }
    node
}

/// The folder a recording's frames are in, from the recording's current or last file (relative to the capture folder): a frame file's own
/// folder, or, for the burst's side file (`seq_..._L.json`), the folder named like it next to it.
pub fn frames_folder(data_dir: &std::path::Path, file: &str) -> Option<String> {
    let (parent, name) = file.rsplit_once('/')?;
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".fits") || lower.ends_with(".fit") || lower.ends_with(".part") {
        return Some(parent.to_string());
    }
    let stem = name.rsplit_once('.').map(|(s, _)| s).unwrap_or(name);
    let candidate = format!("{parent}/{stem}");
    data_dir.join(&candidate).is_dir().then_some(candidate)
}

pub fn seen(night: &Night, node: &str, file: &Option<String>) {
    let Some(f) = file else { return };
    let Some(d) = lock(&night.runs).clone() else { return };
    let Some(folder) = frames_folder(&d.data_dir, f) else { return };
    if let Some(l) = lock(&night.log).as_mut() {
        l.step_folder(node, &folder);
    }
}

/// The guide error to stamp on the frames of the step that is about to end (`None`: not guiding, nothing is stamped).
/// The frames that are on the drive by now get their lines (while the step goes on).
pub fn frames_arrived(night: &Night, node: &str, filter: Option<&str>) {
    if let Some(l) = night.log.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        l.frames_arrived(node, filter);
    }
}

pub fn guide_rms(night: &Night, rms: Option<f64>) {
    if let Some(l) = lock(&night.log).as_mut() { l.set_guide_rms(rms); }
}

pub fn node_ended(night: &Night, node: &str, filter: Option<&str>, result: &str) {
    if let Some(l) = lock(&night.log).as_mut() {
        l.node_ended(node, filter, result);
    }
}

/// The plan is over: the journal says how, `active` is cleared and the old runs are pruned.
pub fn finish(night: &Night) {
    let phase = night.plan_status().map(|p| p.phase).unwrap_or("done");
    if let Some(mut l) = lock(&night.log).take() {
        match phase {
            "stopped" => l.finish("stopped_by_user", "stopped"),
            p => l.finish("ended", p),
        }
    }
}

/// A move of the night runner is about to be sent: the intent is on the disk first. `None` when there is no journal.
pub fn motion_intent(night: &Night, kind: &str) -> Option<String> {
    lock(&night.log).as_mut().map(|l| l.motion_intent(kind))
}

/// The move is over. A `None` id (no journal) writes nothing.
pub fn motion_done(night: &Night, id: Option<String>, kind: &str, result: &str) {
    let Some(id) = id else { return };
    if let Some(l) = lock(&night.log).as_mut() {
        l.motion_done(&id, kind, result, None);
    }
}

/// A line of what the night did (`flip_stage`, `cooler_off`).
pub fn note(night: &Night, k: &str, f: serde_json::Value) {
    if let Some(l) = lock(&night.log).as_mut() {
        l.note(k, f);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crashpoints::{self, points};
    use crate::runcheck::RunFacts;
    use crate::runrec::{recover, Boot};
    use crate::runstore::read_journal;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("skyctl-nightrun-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("data")).unwrap();
        d
    }

    fn boot(id: &str) -> Boot {
        Boot { now_unix: chrono::Utc::now().timestamp() as f64, ntp_synced: true, boot_id: id.into() }
    }

    fn open(dir: &std::path::Path) -> RunLog {
        RunLog::start(RunStore::in_state_dir(&dir.join("state")), dir.join("data"), &Document::new(), Map::new(), "boot-a").unwrap()
    }

    fn facts(dir: &std::path::Path, id: &str) -> (RunFacts, Vec<String>) {
        let j = read_journal(&RunStore::in_state_dir(&dir.join("state")).journal_path(id)).unwrap();
        (RunFacts::from_entries(&j.entries), j.entries.iter().map(|e| e.k.clone()).collect())
    }

    #[test]
    fn an_intent_stays_open_until_its_done_and_ids_are_never_reused() {
        let d = tmp("open");
        let mut l = open(&d);
        let a = l.motion_intent("pad");
        assert_eq!(facts(&d, &l.run_id).0.open_motions.len(), 1);
        l.motion_done(&a, "pad", "done", None);
        let b = l.motion_intent("flip");
        assert_ne!(a, b);
        l.note("flip_stage", json!({"stage": "going"}));
        let f = facts(&d, &l.run_id).0;
        assert_eq!(f.open_motions.len(), 1);
        assert_eq!(f.open_motions[0].kind, "flip");
        l.motion_done(&b, "flip", "failed", None);
        assert!(facts(&d, &l.run_id).0.open_motions.is_empty());
    }

    /// A cut at each new crash point, then a restart: the run loads, the intent is still open where the move may be running (CP12, CP13, CP16,
    /// CP22), a restart again changes nothing, and a run that was cut never carries on by itself (there is no executor: it waits).
    #[test]
    fn a_cut_at_each_motion_point_leaves_the_intent_open_and_the_run_waiting() {
        for (point, open_after) in [(points::MOTION_AFTER_INTENT, true), (points::MOTION_BEFORE_DONE, true), (points::FLIP_AFTER_STAGE, true)] {
            let d = tmp(&format!("cut-{}", point.replace('.', "_")));
            let mut l = open(&d);
            let id = l.run_id.clone();
            crashpoints::arm(point, 1);
            let cut = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let m = l.motion_intent("flip");
                l.note("flip_stage", json!({"stage": "going"}));
                l.motion_done(&m, "flip", "done", None);
            }));
            crashpoints::disarm();
            assert!(cut.is_err(), "{point} was never reached");
            drop(l);
            let (f, kinds) = facts(&d, &id);
            assert_eq!(!f.open_motions.is_empty(), open_after, "{point}: {kinds:?}");
            let store = RunStore::in_state_dir(&d.join("state"));
            let r = recover(&store, &d.join("data"), &boot("boot-b")).expect("the run loads");
            assert!(matches!(r.decision, crate::runrec::Decision::Wait(_)), "{point}: {:?}", r.decision);
            let again = recover(&store, &d.join("data"), &boot("boot-c")).expect("and again");
            assert!(matches!(again.decision, crate::runrec::Decision::Wait(_)), "{point}");
            assert_eq!(facts(&d, &id).0.open_motions, f.open_motions, "{point}: a restart adds no move and closes none");
        }
    }

    /// A cut right after the End area's decision line: the line is on the disk (what it will do and skip, and why), nothing of it is done, no move
    /// is open, and a restart waits and adds nothing.
    #[test]
    fn a_cut_after_the_end_decision_leaves_the_line_and_no_open_move() {
        let d = tmp("cut-end-decision");
        let mut l = open(&d);
        let id = l.run_id.clone();
        crashpoints::arm(points::END_AFTER_DECISION, 1);
        let cut = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            l.note("end_decision", json!({"ending": "mount_fault", "then": "park", "skipped": ["park"], "why": "flip_failed"}));
        }));
        crashpoints::disarm();
        assert!(cut.is_err(), "the end decision's point was never reached");
        drop(l);
        let (f, kinds) = facts(&d, &id);
        assert!(kinds.iter().any(|k| k == "end_decision"), "{kinds:?}");
        assert!(f.open_motions.is_empty());
        let store = RunStore::in_state_dir(&d.join("state"));
        let r = recover(&store, &d.join("data"), &boot("boot-b")).expect("the run loads");
        assert!(matches!(r.decision, crate::runrec::Decision::Wait(_)), "{:?}", r.decision);
    }

    #[test]
    fn no_journal_means_no_line_and_no_panic() {
        let n = Night::default();
        assert_eq!(motion_intent(&n, "pad"), None);
        motion_done(&n, None, "pad", "done");
        note(&n, "cooler_off", json!({}));
    }
}
