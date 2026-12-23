//! Editing a plan while its run is live (persistent run, slice S6 part 3; plan-workspace.md, "Plans and the persistent run").
//!
//! While a run holds a plan, the run is the only writer of it: `POST /api/run/{id}/edit` applies a list of operations to the plan's TARGETS, writes the
//! plan file (`PlanStore::replace_by_run`) and puts an `edit` line in the run's journal with what Undo needs; `POST /api/run/{id}/undo` takes the
//! newest edit back. A direct `PUT` of the plan stays `409 error.plan.running`. The executor reads the plan again when it enters a target
//! (`planrun.rs`, `refresh`), so an edit reaches every target that was not begun. The target in hand, the ones already visited and the ones that have
//! frames or a node in the journal are never changed, moved or removed; nothing outside `targets` is edited while the run lives (the start and end
//! rules are read once, at Start). An edit sends nothing to a device: a target added now gets its Go to when its turn comes, through the server's checks.
//!
//! The journal line comes BEFORE the plan file is written (the same write-ahead as a move's intent): a cut between them leaves a plan at the
//! revision before the edit, which `plan_rev_ok` accepts, so the run can still be taken up again, without an edit that was never acknowledged.

use crate::api::AppState;
use crate::crashpoints::points;
use crate::runresume::refuse;
use crate::runstore::{read_journal, replay, Entry, RunState, RunStore};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};
use std::collections::BTreeSet;

/// The ids of the targets the journal says were begun: any node or frame under `<target id>.`.
pub fn begun_ids(state: &RunState) -> BTreeSet<String> {
    let mut ids = BTreeSet::new();
    for k in state.nodes.keys().chain(state.frames.keys()) {
        if let Some((id, _)) = k.split_once('.') {
            ids.insert(id.to_string());
            // a panel begun is its mosaic target begun (ADR 0092)
            ids.insert(crate::mosaic::base_id(id).to_string());
        }
    }
    ids
}

/// The plan revisions a resume accepts: the run's start, moved by every edit and undo (an edit line says its `base_rev` and its `rev`; a cut between
/// the line and the plan's write leaves either).
pub fn plan_rev_ok(entries: &[Entry], plan_rev: u64) -> bool {
    let mut ok: BTreeSet<u64> = entries.iter().find(|e| e.k == "run_started").and_then(|e| e.fields.get("plan_rev").and_then(Value::as_u64)).into_iter().collect();
    for e in entries {
        let n = |k: &str| e.fields.get(k).and_then(Value::as_u64);
        match e.k.as_str() {
            "edit" => ok = [n("base_rev"), n("rev")].into_iter().flatten().collect(),
            "edit_undone" => ok = [n("rev"), n("new_rev")].into_iter().flatten().collect(),
            _ => {}
        }
    }
    ok.contains(&plan_rev)
}

/// What `status.plan_run` says about edits: the plan's revision, and the revision an Undo would take back (the newest open edit, while the plan
/// is still at it). Read from the journal when a run starts or is taken up again, so Undo survives a reload and a restart.
pub fn set_edit_info(night: &crate::night::Night, run_id: Option<&str>, plan_rev: u64) {
    let undo = run_id.and_then(|id| {
        let dirs = night.runs.lock().unwrap_or_else(|e| e.into_inner()).clone()?;
        let entries = read_journal(&RunStore::in_state_dir(&dirs.state_dir).journal_path(id)).ok()?.entries;
        open_edits(&entries).pop().map(|e| e.0).filter(|r| *r == plan_rev)
    });
    *night.edit_info.lock().unwrap_or_else(|e| e.into_inner()) = (plan_rev, undo);
}

/// The edits not yet undone, oldest first: `(rev, base_rev, before)`.
fn open_edits(entries: &[Entry]) -> Vec<(u64, u64, Value)> {
    let mut v: Vec<(u64, u64, Value)> = vec![];
    for e in entries {
        match e.k.as_str() {
            "edit" => v.push((e.fields.get("rev").and_then(Value::as_u64).unwrap_or(0), e.fields.get("base_rev").and_then(Value::as_u64).unwrap_or(0), e.fields.get("before").cloned().unwrap_or(Value::Null))),
            "edit_undone" => {
                let r = e.fields.get("rev").and_then(Value::as_u64);
                if v.last().map(|x| Some(x.0)) == Some(r) {
                    v.pop();
                }
            }
            _ => {}
        }
    }
    v
}

fn bad(why: &str) -> (String, String) {
    ("error.run.bad_edit".into(), why.to_string())
}

fn walk<'a>(v: &'a mut Value, path: &[&str]) -> Option<&'a mut Value> {
    let mut cur = v;
    for p in path {
        cur = match cur {
            Value::Array(a) => a.get_mut(p.parse::<usize>().ok()?)?,
            Value::Object(o) => o.get_mut(*p)?,
            _ => return None,
        };
    }
    Some(cur)
}

/// Applies the operations to the form's JSON: `set` (a path and a value), `remove` (a path), `insert` (an array path, an `index`, a value) and
/// `move` (an array path, `from`, `to`). Anything else is refused with a reason.
pub fn apply_ops(form: &Value, ops: &[Value]) -> Result<Value, (String, String)> {
    let mut v = form.clone();
    for (i, op) in ops.iter().enumerate() {
        let kind = op.get("op").and_then(Value::as_str).unwrap_or("");
        let path = op.get("path").and_then(Value::as_str).unwrap_or("");
        let parts: Vec<&str> = path.split('.').filter(|p| !p.is_empty()).collect();
        if parts.first() != Some(&"targets") {
            return Err(bad(&format!("op {i}: only paths under targets are edited while a run lives")));
        }
        let idx = |k: &str| op.get(k).and_then(Value::as_u64).map(|n| n as usize);
        match kind {
            "set" => {
                let (last, parent) = parts.split_last().ok_or_else(|| bad("empty path"))?;
                let value = op.get("value").cloned().ok_or_else(|| bad(&format!("op {i}: set needs a value")))?;
                match walk(&mut v, parent).ok_or_else(|| bad(&format!("op {i}: no such path")))? {
                    Value::Object(o) => {
                        o.insert(last.to_string(), value);
                    }
                    Value::Array(a) => {
                        let at = last.parse::<usize>().map_err(|_| bad(&format!("op {i}: not an index")))?;
                        *a.get_mut(at).ok_or_else(|| bad(&format!("op {i}: no such element")))? = value;
                    }
                    _ => return Err(bad(&format!("op {i}: no such path"))),
                }
            }
            "remove" => {
                let (last, parent) = parts.split_last().ok_or_else(|| bad("empty path"))?;
                match walk(&mut v, parent).ok_or_else(|| bad(&format!("op {i}: no such path")))? {
                    Value::Object(o) => {
                        o.remove(*last).ok_or_else(|| bad(&format!("op {i}: no such key")))?;
                    }
                    Value::Array(a) => {
                        let at = last.parse::<usize>().map_err(|_| bad(&format!("op {i}: not an index")))?;
                        if at >= a.len() {
                            return Err(bad(&format!("op {i}: no such element")));
                        }
                        a.remove(at);
                    }
                    _ => return Err(bad(&format!("op {i}: no such path"))),
                }
            }
            "insert" => {
                let value = op.get("value").cloned().ok_or_else(|| bad(&format!("op {i}: insert needs a value")))?;
                let Some(Value::Array(a)) = walk(&mut v, &parts) else { return Err(bad(&format!("op {i}: not a list"))) };
                let at = idx("index").unwrap_or(a.len());
                if at > a.len() {
                    return Err(bad(&format!("op {i}: index past the end")));
                }
                a.insert(at, value);
            }
            "move" => {
                let Some(Value::Array(a)) = walk(&mut v, &parts) else { return Err(bad(&format!("op {i}: not a list"))) };
                let (Some(from), Some(to)) = (idx("from"), idx("to")) else { return Err(bad(&format!("op {i}: move needs from and to"))) };
                if from >= a.len() || to >= a.len() {
                    return Err(bad(&format!("op {i}: index past the end")));
                }
                let x = a.remove(from);
                a.insert(to, x);
            }
            other => return Err(bad(&format!("op {i}: unknown operation {other}"))),
        }
    }
    Ok(v)
}

/// The targets that run (enabled, with an enabled block), in order: the list the executor counts.
fn running_list(form: &crate::plandoc::Form) -> Vec<&crate::plandoc::Target> {
    form.targets.iter().filter(|t| t.enabled && t.blocks.iter().any(|b| b.enabled)).collect()
}

/// What an edit may not touch: the target in hand and every begun one must keep their place and their content.
fn protected_ok(old: &crate::plandoc::Form, new: &crate::plandoc::Form, begun: &BTreeSet<String>, current: Option<usize>) -> Result<(), String> {
    let (o, n) = (running_list(old), running_list(new));
    let mut keep: BTreeSet<String> = begun.clone();
    if let Some(c) = current.and_then(|c| o.get(c)) {
        keep.insert(c.id.clone());
    }
    for (i, t) in o.iter().enumerate() {
        if !keep.contains(&t.id) {
            continue;
        }
        match n.get(i) {
            Some(x) if x.id == t.id && serde_json::to_value(x).ok() == serde_json::to_value(t).ok() => {}
            _ => return Err(crate::plandoc::shown(t, i + 1)),
        }
    }
    Ok(())
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
pub struct EditBody {
    /// The plan's revision the person saw (`status.plan_run` and the plan's `rev`).
    pub base_revision: u64,
    pub ops: Vec<Value>,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
pub struct UndoBody {
    /// The revision `edit` answered.
    pub revision: u64,
}

struct Live {
    store: RunStore,
    plan: crate::plandoc::PlanDoc,
    state: RunState,
    entries: Vec<Entry>,
    current: Option<usize>,
}

/// The live run `id` and its plan, or the refusal.
fn live(st: &AppState, id: &str) -> Result<Live, Response> {
    let night = &st.opts.night;
    let no = || refuse(StatusCode::NOT_FOUND, "error.run.no_such_run", &[]);
    let dirs = night.runs.lock().unwrap_or_else(|e| e.into_inner()).clone().ok_or_else(no)?;
    let ex = night.exec.lock().unwrap_or_else(|e| e.into_inner()).clone().filter(|e| e.run_id.as_deref() == Some(id)).ok_or_else(no)?;
    if !night.plan_status().is_some_and(|p| p.phase == "running") {
        return Err(refuse(StatusCode::CONFLICT, "error.run.not_running", &[]));
    }
    let plan = st.opts.plans.get(&ex.plan_id).ok_or_else(|| refuse(StatusCode::NOT_FOUND, "error.run.plan_gone", &[]))?;
    let store = RunStore::in_state_dir(&dirs.state_dir);
    let entries = read_journal(&store.journal_path(id)).map_err(|_| no())?.entries;
    let state = replay(id, &entries);
    // the plan's target in hand: of a mosaic the run has one panel in hand, and the whole target is held
    let current = ex.target_id.as_deref().and_then(|id| running_list(&plan.form).iter().position(|t| t.id == crate::mosaic::base_id(id)));
    Ok(Live { store, plan, state, entries, current })
}

fn plan_failed(e: crate::planstore::StoreError) -> Response {
    use crate::planstore::StoreError as E;
    match e {
        E::Plan(p) => refuse(StatusCode::BAD_REQUEST, p.key, &p.params.iter().map(|(a, b)| (*a, b.clone())).collect::<Vec<_>>()),
        E::Stale => refuse(StatusCode::CONFLICT, "error.run.edit_stale", &[]),
        E::Running(_) | E::NotFound => refuse(StatusCode::CONFLICT, "error.run.not_running", &[]),
        _ => refuse(StatusCode::INTERNAL_SERVER_ERROR, "error.run.journal_failed", &[]),
    }
}

/// After the plan file: the run's own copy of the document is written again (best effort: the Review reads it).
fn write_copy(l: &Live, run_id: &str, form: &crate::plandoc::Form, rev: u64) {
    let doc = crate::plancompile::compile(form, &l.plan.name, rev);
    let _ = l.store.write_document(run_id, &doc);
}

/// `POST /api/run/{id}/edit` (tag `session`): `{base_revision, ops}`. Answers `{revision, undo: {revision}}`.
pub async fn edit(State(st): State<AppState>, Path(id): Path<String>, Json(body): Json<EditBody>) -> Response {
    let l = match live(&st, &id) {
        Ok(l) => l,
        Err(r) => return r,
    };
    if body.ops.is_empty() || body.ops.len() > 64 {
        return refuse(StatusCode::BAD_REQUEST, "error.run.bad_edit", &[("why", "1 to 64 operations".to_string())]);
    }
    if body.base_revision != l.plan.rev {
        return (StatusCode::CONFLICT, Json(json!({ "error": crate::msg::keyed("error.run.edit_stale", &[]), "revision": l.plan.rev }))).into_response();
    }
    let old_json = serde_json::to_value(&l.plan.form).unwrap_or(Value::Null);
    let new_json = match apply_ops(&old_json, &body.ops) {
        Ok(v) => v,
        Err((k, why)) => return refuse(StatusCode::BAD_REQUEST, &k, &[("why", why)]),
    };
    let mut new_form: crate::plandoc::Form = match serde_json::from_value(new_json) {
        Ok(f) => f,
        Err(e) => return refuse(StatusCode::BAD_REQUEST, "error.run.bad_edit", &[("why", e.to_string())]),
    };
    // the server's own copy of each target's object, as a plan's own PUT makes it
    if let Err(r) = crate::planapi::fill_objects(&st, Some(&l.plan.form), &mut new_form).await {
        return r;
    }
    if let Err(e) = new_form.normalize() {
        return refuse(StatusCode::BAD_REQUEST, e.key, &e.params.iter().map(|(a, b)| (*a, b.clone())).collect::<Vec<_>>());
    }
    let strip = |f: &crate::plandoc::Form| {
        let mut j = serde_json::to_value(f).unwrap_or(Value::Null);
        if let Some(o) = j.as_object_mut() {
            o.remove("targets");
        }
        j
    };
    if strip(&new_form) != strip(&l.plan.form) {
        return refuse(StatusCode::BAD_REQUEST, "error.run.edit_targets_only", &[]);
    }
    let night = st.opts.night.clone();
    let _gate = night.edit_gate.lock().unwrap_or_else(|e| e.into_inner());
    // the check and the write happen under the gate: the executor cannot enter a target between them. What the gate saw is read again.
    let l = match live(&st, &id) {
        Ok(l) => l,
        Err(r) => return r,
    };
    if body.base_revision != l.plan.rev {
        return (StatusCode::CONFLICT, Json(json!({ "error": crate::msg::keyed("error.run.edit_stale", &[]), "revision": l.plan.rev }))).into_response();
    }
    if let Err(target) = protected_ok(&l.plan.form, &new_form, &begun_ids(&l.state), l.current) {
        return refuse(StatusCode::CONFLICT, "error.run.edit_running_step", &[("target", target)]);
    }
    let new_rev = l.plan.rev + 1;
    let before = old_json.get("targets").cloned().unwrap_or(Value::Null);
    crate::crashpoints::crash_point!(points::EDIT_BEFORE_LINE);
    crate::nightrun::note(&night, "edit", json!({"rev": new_rev, "base_rev": l.plan.rev, "ops": body.ops, "before": before}));
    crate::crashpoints::crash_point!(points::EDIT_AFTER_LINE);
    let written = st.opts.plans.replace_by_run(&l.plan.id, &id, &l.plan.name, l.plan.night.clone(), new_form.clone(), l.plan.extra.clone(), Some(l.plan.rev));
    crate::crashpoints::crash_point!(points::EDIT_AFTER_PLAN);
    match written {
        Ok(d) => {
            write_copy(&l, &id, &d.form, d.rev);
            *night.edit_info.lock().unwrap_or_else(|e| e.into_inner()) = (d.rev, Some(d.rev));
            Json(json!({ "revision": d.rev, "undo": { "revision": d.rev } })).into_response()
        }
        Err(e) => plan_failed(e),
    }
}

/// `POST /api/run/{id}/undo` (tag `session`): `{revision}` puts the plan's targets back as they were before that edit. Only the newest edit that has
/// not been undone, and only while the plan is still at that edit's revision.
pub async fn undo(State(st): State<AppState>, Path(id): Path<String>, Json(body): Json<UndoBody>) -> Response {
    let night = st.opts.night.clone();
    let _gate = night.edit_gate.lock().unwrap_or_else(|e| e.into_inner());
    let l = match live(&st, &id) {
        Ok(l) => l,
        Err(r) => return r,
    };
    let Some((rev, _base, before)) = open_edits(&l.entries).pop() else { return refuse(StatusCode::CONFLICT, "error.run.nothing_to_undo", &[]) };
    if rev != body.revision {
        return refuse(StatusCode::CONFLICT, "error.run.undo_not_newest", &[]);
    }
    if l.plan.rev != rev {
        return refuse(StatusCode::CONFLICT, "error.run.edit_stale", &[]);
    }
    let mut j = serde_json::to_value(&l.plan.form).unwrap_or(Value::Null);
    j["targets"] = before;
    let mut form: crate::plandoc::Form = match serde_json::from_value(j) {
        Ok(f) => f,
        Err(_) => return refuse(StatusCode::INTERNAL_SERVER_ERROR, "error.run.journal_failed", &[]),
    };
    if let Err(e) = form.normalize() {
        return refuse(StatusCode::BAD_REQUEST, e.key, &[]);
    }
    if let Err(target) = protected_ok(&l.plan.form, &form, &begun_ids(&l.state), l.current) {
        return refuse(StatusCode::CONFLICT, "error.run.undo_blocked", &[("target", target)]);
    }
    let new_rev = rev + 1;
    crate::crashpoints::crash_point!(points::EDIT_BEFORE_LINE);
    crate::nightrun::note(&night, "edit_undone", json!({"rev": rev, "new_rev": new_rev}));
    crate::crashpoints::crash_point!(points::EDIT_AFTER_LINE);
    let written = st.opts.plans.replace_by_run(&l.plan.id, &id, &l.plan.name, l.plan.night.clone(), form, l.plan.extra.clone(), Some(rev));
    crate::crashpoints::crash_point!(points::EDIT_AFTER_PLAN);
    match written {
        Ok(d) => {
            write_copy(&l, &id, &d.form, d.rev);
            *night.edit_info.lock().unwrap_or_else(|e| e.into_inner()) = (d.rev, None);
            Json(json!({ "revision": d.rev, "undone": rev })).into_response()
        }
        Err(e) => plan_failed(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planrun::tests::{call, make_plan, plan_form, plan_run, rig, until_state};
    use crate::runrec::{recover, Boot, RunLog};
    use crate::runstore::{read_journal_on, Loaded};
    use crate::simdisk::{Choice, DataFate, SimFs};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    fn entry(n: u64, k: &str, f: Value) -> Entry {
        Entry { n, t: "2026-12-21T00:00:00Z".into(), k: k.into(), fields: f.as_object().cloned().unwrap_or_default() }
    }

    #[test]
    fn the_operations_edit_paths_under_targets_and_nothing_else() {
        let f = json!({"start": {"a": 1}, "targets": [{"id": "a", "blocks": [{"count": 2}]}, {"id": "b", "blocks": [{"count": 3}]}]});
        let set = apply_ops(&f, &[json!({"op": "set", "path": "targets.1.blocks.0.count", "value": 9})]).unwrap();
        assert_eq!(set["targets"][1]["blocks"][0]["count"], 9);
        assert_eq!(f["targets"][1]["blocks"][0]["count"], 3, "the input is not changed");
        let ins = apply_ops(&f, &[json!({"op": "insert", "path": "targets", "index": 1, "value": {"id": "c"}})]).unwrap();
        assert_eq!(ins["targets"].as_array().unwrap().iter().map(|t| t["id"].as_str().unwrap()).collect::<Vec<_>>(), ["a", "c", "b"]);
        let mv = apply_ops(&f, &[json!({"op": "move", "path": "targets", "from": 1, "to": 0})]).unwrap();
        assert_eq!(mv["targets"][0]["id"], "b");
        let rm = apply_ops(&f, &[json!({"op": "remove", "path": "targets.0"})]).unwrap();
        assert_eq!(rm["targets"].as_array().unwrap().len(), 1);
        for bad in [
            json!({"op": "set", "path": "start.a", "value": 2}),
            json!({"op": "set", "path": "targets.7.id", "value": "x"}),
            json!({"op": "remove", "path": "targets.9"}),
            json!({"op": "insert", "path": "targets", "index": 9, "value": {}}),
            json!({"op": "move", "path": "targets", "from": 0, "to": 5}),
            json!({"op": "frobnicate", "path": "targets"}),
            json!({"op": "set", "path": "targets.0.id"}),
        ] {
            assert!(apply_ops(&f, &[bad.clone()]).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_plan_revisions_a_resume_accepts_follow_the_journal() {
        let started = entry(1, "run_started", json!({"plan_rev": 4}));
        let mut e = vec![started];
        assert!(plan_rev_ok(&e, 4) && !plan_rev_ok(&e, 5));
        // the line is written, the plan maybe not: both are accepted, nothing else
        e.push(entry(2, "edit", json!({"rev": 5, "base_rev": 4, "before": []})));
        assert!(plan_rev_ok(&e, 4) && plan_rev_ok(&e, 5) && !plan_rev_ok(&e, 6) && !plan_rev_ok(&e, 3));
        assert_eq!(open_edits(&e).len(), 1);
        e.push(entry(3, "edit_undone", json!({"rev": 5, "new_rev": 6})));
        assert!(plan_rev_ok(&e, 5) && plan_rev_ok(&e, 6) && !plan_rev_ok(&e, 4));
        assert!(open_edits(&e).is_empty());
    }

    #[test]
    fn a_begun_target_keeps_its_place_and_its_content() {
        let form = plan_form(None);
        let (a, b) = (form.targets[0].id.clone(), form.targets[1].id.clone());
        let begun: BTreeSet<String> = [a.clone()].into_iter().collect();
        let mut changed = form.clone();
        changed.targets[1].blocks[0].count = 7;
        assert!(protected_ok(&form, &changed, &begun, Some(0)).is_ok(), "a target that is not begun may change");
        let mut touched = form.clone();
        touched.targets[0].blocks[0].count = 7;
        assert!(protected_ok(&form, &touched, &begun, None).is_err());
        let mut moved = form.clone();
        moved.targets.swap(0, 1);
        assert!(protected_ok(&form, &moved, &begun, None).is_err(), "{b}");
        let mut removed = form.clone();
        removed.targets.remove(1);
        assert!(protected_ok(&form, &removed, &BTreeSet::new(), Some(1)).is_err(), "the target in hand");
        assert!(protected_ok(&form, &removed, &BTreeSet::new(), Some(0)).is_ok());
    }

    /// The power-cut disk: edit and undo lines in a run's journal with a cut after every operation: the run loads, every state the plan can be left in
    /// is one a resume accepts, and the open edits are exactly the ones whose lines survived.
    #[test]
    fn a_cut_after_every_disk_operation_of_an_edit_and_an_undo_leaves_a_run_a_resume_accepts() {
        let data = std::env::temp_dir().join(format!("skyctl-edit-simcut-{}", std::process::id()));
        std::fs::create_dir_all(&data).unwrap();
        let fs = Arc::new(SimFs::new("/sim"));
        let store = RunStore::with_fs("/sim/runs", fs.clone());
        let mut start = serde_json::Map::new();
        start.insert("kind".into(), json!("plan_run"));
        start.insert("plan_rev".into(), json!(4));
        let mut l = RunLog::start(RunStore::with_fs("/sim/runs", fs.clone()), data.clone(), &crate::rundoc::Document::new(), start, "boot-a").unwrap();
        let id = l.run_id.clone();
        let from = fs.op_count();
        l.note("edit", json!({"rev": 5, "base_rev": 4, "ops": [], "before": []}));
        l.note("edit_undone", json!({"rev": 5, "new_rev": 6}));
        let to = fs.op_count();
        let mut cases = 0;
        for k in from..=to {
            for dirs in [0usize, 2, 6] {
                for fate in [DataFate::Lost, DataFate::Kept, DataFate::Torn(4)] {
                    let crashed = Arc::new(fs.crash(k, &Choice::Level { dirs, data: fate }));
                    let st = RunStore::with_fs("/sim/runs", crashed.clone());
                    cases += 1;
                    let boot = Boot { now_unix: crate::night::unix_now(), ntp_synced: false, boot_id: "boot-b".into() };
                    if recover(&st, &data, &boot).is_some() {
                        if let Loaded::Run(_) = st.load_active() {
                            let j = read_journal_on(crashed.as_ref(), &st.journal_path(&id)).unwrap();
                            let n_edit = j.entries.iter().filter(|e| e.k == "edit").count();
                            let n_undo = j.entries.iter().filter(|e| e.k == "edit_undone").count();
                            assert!(n_undo <= n_edit, "cut {k}: an undo with no edit");
                            // whichever the plan file holds (4, 5 or 6), the resume accepts exactly what the journal can explain
                            let accepted: Vec<u64> = (3..8).filter(|r| plan_rev_ok(&j.entries, *r)).collect();
                            let want: Vec<u64> = match (n_edit, n_undo) {
                                (0, _) => vec![4],
                                (_, 0) => vec![4, 5],
                                _ => vec![5, 6],
                            };
                            assert_eq!(accepted, want, "cut {k}");
                            assert_eq!(open_edits(&j.entries).len(), n_edit - n_undo, "cut {k}");
                        }
                    }
                }
            }
        }
        assert!(cases > 20);
        let _ = std::fs::remove_dir_all(&data);
    }

    async fn plan_json(r: &crate::planrun::tests::Rig, id: &str) -> Value {
        call(&r.app, "GET", &format!("/api/plans/{id}"), json!({})).await.1
    }

    /// A live run: the target in hand and the one before it cannot be changed, a new target can be added and is run when its turn comes, a direct PUT is
    /// refused, Undo puts the targets back (once), and the plan file and the journal tell the same.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn an_edit_of_a_live_run_reaches_the_next_target_and_undo_takes_it_back() {
        let _turn = crate::engine::real_time_turn().await;
        let r = rig("edit").await;
        let (at, night) = crate::planrun::tests::start_at(90.0);
        let plan = make_plan(&r, plan_form(Some(&at)));
        let (s, v) = call(&r.app, "POST", "/api/run", json!({ "plan_id": plan.id, "night": night })).await;
        assert_eq!(s, axum::http::StatusCode::OK, "{v}");
        let run_id = v["run_id"].as_str().unwrap().to_string();
        let w = until_state(&r, &["waiting"], 240).await;
        assert_eq!(w["target_index"], 2, "{w}");
        let path = format!("/api/run/{run_id}/edit");
        let rev = r.st.opts.plans.get(&plan.id).unwrap().rev;
        // the status says what the page needs: the revision, the targets an edit may not touch (the visited one and the one in hand), no Undo yet
        let ids: Vec<String> = plan.form.targets.iter().take(2).map(|t| t.id.clone()).collect();
        assert_eq!((w["revision"].as_u64(), w["undo_revision"].is_null()), (Some(rev), true), "{w}");
        let locked: Vec<String> = w["locked_targets"].as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect();
        assert!(ids.iter().all(|i| locked.contains(i)) && locked.len() == 2, "{w}");
        // the one visited, and the one in hand (it waits for its start time): never changed
        for p in ["targets.0.blocks.0.count", "targets.1.blocks.0.count"] {
            let (s, v) = call(&r.app, "POST", &path, json!({ "base_revision": rev, "ops": [{"op": "set", "path": p, "value": 9}] })).await;
            assert_eq!(s, axum::http::StatusCode::CONFLICT, "{p}: {v}");
            assert_eq!(v["key"], "error.run.edit_running_step", "{v}");
        }
        let (s, v) = call(&r.app, "POST", &path, json!({ "base_revision": rev, "ops": [{"op": "set", "path": "start.when_sun_below_deg", "value": -5}] })).await;
        assert_eq!(s, axum::http::StatusCode::BAD_REQUEST, "{v}");
        let (s, v) = call(&r.app, "POST", &path, json!({ "base_revision": rev + 3, "ops": [{"op": "remove", "path": "targets.1"}] })).await;
        assert_eq!((s, v["revision"].as_u64()), (axum::http::StatusCode::CONFLICT, Some(rev)), "{v}");
        assert_eq!(r.st.opts.plans.get(&plan.id).unwrap().rev, rev, "nothing was written by a refusal");
        // a third target after the one in hand
        let mut t3 = plan_json(&r, &plan.id).await["form"]["targets"][1].clone();
        t3.as_object_mut().unwrap().remove("id");
        for b in t3["blocks"].as_array_mut().unwrap() {
            b.as_object_mut().unwrap().remove("id");
        }
        t3["start"] = json!({"rule": "asap"});
        t3["name"] = json!("Third");
        let (s, v) = call(&r.app, "POST", &path, json!({ "base_revision": rev, "ops": [{"op": "insert", "path": "targets", "value": t3}] })).await;
        assert_eq!(s, axum::http::StatusCode::OK, "{v}");
        let new_rev = v["revision"].as_u64().unwrap();
        assert_eq!((new_rev, v["undo"]["revision"].as_u64()), (rev + 1, Some(new_rev)));
        assert_eq!(r.st.opts.plans.get(&plan.id).unwrap().form.targets.len(), 3);
        let s3 = plan_run(&r).await;
        assert_eq!((s3["revision"].as_u64(), s3["undo_revision"].as_u64()), (Some(new_rev), Some(new_rev)), "Undo is on the status: it survives a reload: {s3}");
        // a direct PUT is still refused while the run lives
        let (s, v) = call(&r.app, "PUT", &format!("/api/plans/{}", plan.id), json!({"name": "x", "form": {}})).await;
        assert!(s == axum::http::StatusCode::CONFLICT || s == axum::http::StatusCode::PRECONDITION_REQUIRED, "{s} {v}");
        // Undo takes it back, once; the stale one cannot be undone twice
        let upath = format!("/api/run/{run_id}/undo");
        let (s, v) = call(&r.app, "POST", &upath, json!({ "revision": new_rev + 5 })).await;
        assert_eq!(s, axum::http::StatusCode::CONFLICT, "{v}");
        let (s, v) = call(&r.app, "POST", &upath, json!({ "revision": new_rev })).await;
        assert_eq!(s, axum::http::StatusCode::OK, "{v}");
        assert_eq!(r.st.opts.plans.get(&plan.id).unwrap().form.targets.len(), 2);
        let s4 = plan_run(&r).await;
        assert!(s4["undo_revision"].is_null() && s4["revision"].as_u64() == Some(new_rev + 1), "{s4}");
        let (s, v) = call(&r.app, "POST", &upath, json!({ "revision": new_rev })).await;
        assert_eq!((s, v["key"].as_str()), (axum::http::StatusCode::CONFLICT, Some("error.run.nothing_to_undo")), "{v}");
        // edit again: the third target is run after the second, whose wait ends
        let rev2 = r.st.opts.plans.get(&plan.id).unwrap().rev;
        let (s, v) = call(&r.app, "POST", &path, json!({ "base_revision": rev2, "ops": [{"op": "insert", "path": "targets", "value": t3}] })).await;
        assert_eq!(s, axum::http::StatusCode::OK, "{v}");
        let last = until_state(&r, &["done", "failed", "ended", "stopped"], 300).await;
        assert_eq!(last["state"], "done", "{last}");
        assert_eq!(last["targets_total"], 3, "{last}");
        let store = RunStore::in_state_dir(&r.dir.join("state"));
        let j = read_journal(&store.journal_path(&run_id)).unwrap();
        let k: Vec<&str> = j.entries.iter().map(|e| e.k.as_str()).collect();
        assert_eq!(k.iter().filter(|x| **x == "edit").count(), 2, "{k:?}");
        assert_eq!(k.iter().filter(|x| **x == "edit_undone").count(), 1);
        let state = replay(&run_id, &j.entries);
        let third = r.st.opts.plans.get(&plan.id).map(|p| p.form.targets[2].id.clone());
        assert!(third.is_none() || state.frames.keys().any(|n| n.starts_with(&format!("{}.", third.as_ref().unwrap()))), "the added target took its frames: {:?}", state.frames.keys().collect::<Vec<_>>());
        let _ = (Instant::now(), Duration::from_secs(0));
        let _ = std::fs::remove_dir_all(&r.dir);
    }
}
