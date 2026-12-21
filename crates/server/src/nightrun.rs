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

/// A step (or the part of one) begins. Returns its node id.
pub fn node_started(night: &Night, filter: Option<&str>) -> String {
    let node = format!("step{}", night.plan_status().map(|p| p.step).unwrap_or(0));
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
