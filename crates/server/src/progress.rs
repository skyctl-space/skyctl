//! Kept light per target across nights (slice D8 of `docs/project/deep-sky/visual/build-plan.md`): `GET /api/plans/:id/progress`.
//!
//! The runs on the box are read: each run's document says which object a target node points at, its journal which frames it counted. A frame the
//! image history leaves out (`imagehistory::judge`) is not added; a frame nobody has measured counts as kept and is said to be `unjudged`. Nothing is
//! measured or written here.

use crate::api::{error_body, AppState};
use crate::runstore::{read_journal_on, RunStore};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};

/// Seconds of light per filter (`""`: no filter).
type Light = BTreeMap<String, f64>;

#[derive(Debug, Serialize)]
pub(crate) struct Night {
    run_id: String,
    started: String,
    kept_s: Light,
}

#[derive(Debug, Default, Serialize)]
pub(crate) struct Sum {
    kept_s: Light,
    left_out: u32,
    unjudged: u32,
    /// Oldest first.
    nights: Vec<Night>,
    /// The kept light of each mosaic panel, by its id.
    #[serde(skip)]
    panels: HashMap<String, Light>,
    /// Where each mosaic panel's kept frames were taken: the planned centres (degrees) of the runs that took them.
    #[serde(skip)]
    places: Places,
}

/// Panel id to the centres `(ra_deg, dec_deg)` its kept frames were taken at.
pub(crate) type Places = HashMap<String, Vec<(f64, f64)>>;

/// The sums by object id over every run of the store.
pub(crate) fn sums(store: &RunStore) -> HashMap<String, Sum> {
    let mut out: HashMap<String, Sum> = HashMap::new();
    let mut runs: Vec<_> = store
        .run_ids()
        .into_iter()
        .filter_map(|id| {
            let read = read_journal_on(store.fs().as_ref(), &store.journal_path(&id)).ok()?;
            let started = read.entries.first().map(|e| e.t.clone()).unwrap_or_default();
            Some((started, id, read.entries))
        })
        .collect();
    runs.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
    for (started, id, entries) in runs {
        let dir = store.run_dir(&id);
        let Some(doc) = store.document(&id) else { continue };
        let records: HashMap<String, _> = crate::imagehistory::judged_cache(&dir, &entries).into_iter().map(|r| (r.file.clone(), r)).collect();
        let mut tonight: HashMap<String, Light> = HashMap::new();
        for (file, node, filter, _) in crate::imagehistory::counted(&entries) {
            // a step's node id is `target.block.expose` (`#2` for a later round); the target node says which object it is
            let target = node.split('.').next().unwrap_or("");
            let Some(at) = doc.targets.iter().find(|t| t.id == target) else { continue };
            let Some(object) = at.fields.get("object").and_then(|o| o.get("id")?.as_str()) else { continue };
            let sum = out.entry(object.to_string()).or_default();
            let record = records.get(&file);
            if record.is_some_and(|r| r.left_out.is_some()) {
                sum.left_out += 1;
                continue;
            }
            if record.is_none() {
                sum.unjudged += 1;
            }
            let planned = || doc.find(node.split('#').next().unwrap_or("")).and_then(|n| n.fields.get("exposure_s")?.as_f64());
            let Some(seconds) = record.and_then(|r| r.exposure_s).or_else(planned) else { continue };
            *sum.kept_s.entry(filter.clone()).or_default() += seconds;
            if let Some(panel) = crate::mosaic::panel_of(target) {
                *sum.panels.entry(panel.to_string()).or_default().entry(filter.clone()).or_default() += seconds;
                if let Some(place) = at.fields.get("panel").and_then(|p| Some((p.get("ra_deg")?.as_f64()?, p.get("dec_deg")?.as_f64()?))) {
                    let places = sum.places.entry(panel.to_string()).or_default();
                    if !places.contains(&place) {
                        places.push(place);
                    }
                }
            }
            *tonight.entry(object.to_string()).or_default().entry(filter).or_default() += seconds;
        }
        for (object, kept_s) in tonight {
            out.entry(object).or_default().nights.push(Night { run_id: id.clone(), started: started.clone(), kept_s });
        }
    }
    out
}

/// The mosaic panels of a form that have their goal, from the runs on the box. Reads the runs only when some mosaic has a goal.
pub(crate) async fn reached_panels(st: &AppState, form: &crate::plandoc::Form) -> std::collections::BTreeSet<String> {
    if !crate::mosaic::has_goals(form) {
        return Default::default();
    }
    panel_history(st, form).await.0
}

/// What the runs on the box say of a form's mosaic panels: those that have their goal, and where the kept frames of each were taken. Reads the runs
/// only when the form has a mosaic.
pub(crate) async fn panel_history(st: &AppState, form: &crate::plandoc::Form) -> (std::collections::BTreeSet<String>, Places) {
    let dirs = st.opts.night.runs.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let (Some(dirs), true) = (dirs, form.targets.iter().any(|t| t.framing.mosaic.is_some())) else { return Default::default() };
    let form = form.clone();
    tokio::task::spawn_blocking(move || {
        let (mut kept, mut places) = (HashMap::new(), Places::new());
        for sum in sums(&RunStore::in_state_dir(&dirs.state_dir)).into_values() {
            // panel ids are unique, and belong to one object
            kept.extend(sum.panels);
            places.extend(sum.places);
        }
        (crate::mosaic::reached(&form, &kept), places)
    })
    .await
    .unwrap_or_default()
}

/// `GET /api/plans/:id/progress` (tag `read`).
pub async fn get(State(st): State<AppState>, Path(id): Path<String>) -> Response {
    let Some(plan) = st.opts.plans.get(&id) else {
        return (StatusCode::NOT_FOUND, Json(error_body(&crate::msg::keyed("error.plan.no_such_plan", &[])))).into_response();
    };
    let dirs = st.opts.night.runs.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let found = tokio::task::spawn_blocking(move || dirs.map(|d| sums(&RunStore::in_state_dir(&d.state_dir))).unwrap_or_default()).await;
    let found = match found {
        Ok(f) => f,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, Json(error_body(&e.to_string()))).into_response(),
    };
    let empty = Sum::default();
    let targets: Vec<_> = plan
        .form
        .targets
        .iter()
        .map(|t| {
            let s = found.get(&t.object.id).unwrap_or(&empty);
            let mut j = serde_json::json!({ "id": t.id, "object_id": t.object.id, "name": t.object.name, "goal_h": t.goal_h, "kept_s": s.kept_s, "left_out": s.left_out, "unjudged": s.unjudged, "nights": s.nights });
            if let Some(m) = &t.framing.mosaic {
                let none = Light::new();
                let kept = m.panels.iter().filter_map(|p| Some((p.id.clone(), s.panels.get(&p.id)?.clone()))).collect();
                let done = crate::mosaic::reached(&plan.form, &kept);
                j["panels"] = m.panels.iter().map(|p| serde_json::json!({ "id": p.id, "label": format!("P{}", p.seq), "enabled": p.enabled, "kept_s": s.panels.get(&p.id).unwrap_or(&none), "done": done.contains(&p.id) })).collect();
            }
            j
        })
        .collect();
    Json(serde_json::json!({ "plan_id": plan.id, "targets": targets })).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rundoc::{Document, Node};
    use serde_json::{json, Map, Value};

    fn node(id: &str, kind: &str, fields: Value, children: Vec<Node>) -> Node {
        Node { id: id.into(), kind: kind.into(), children, fields: fields.as_object().cloned().unwrap_or_default() }
    }

    fn map(v: Value) -> Map<String, Value> {
        v.as_object().cloned().unwrap()
    }

    /// A run of one target on `object` with `frames` counted frames of 120 s in Ha.
    fn run(store: &RunStore, id: &str, t: &str, object: &str, frames: u32) {
        let mut doc = Document::new();
        let expose = node("tgt_1.blk_1.expose", "expose", json!({ "exposure_s": 120.0 }), vec![]);
        doc.targets = vec![node("tgt_1", "target", json!({ "object": { "id": object } }), vec![expose])];
        let mut j = store.start(id, &doc, t, Map::new()).unwrap();
        for i in 0..frames {
            let node = if i == 0 { "tgt_1.blk_1.expose" } else { "tgt_1.blk_1.expose#2" };
            j.append(t, "frame_accepted", map(json!({ "node": node, "filter": "Ha", "file": format!("{id}/{i}.fits") })), crate::runstore::Sync::Now).unwrap();
        }
    }

    #[test]
    fn the_light_of_an_object_adds_up_over_the_nights_and_a_left_out_frame_does_not_count() {
        let dir = std::env::temp_dir().join(format!("skyctl-progress-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = RunStore::new(&dir);
        run(&store, "run_b", "2026-12-21T20:00:00Z", "dso:M 31", 2);
        run(&store, "run_a", "2026-12-20T20:00:00Z", "dso:M 31", 4);
        run(&store, "run_c", "2026-12-22T20:00:00Z", "dso:M 42", 1);
        // run_a was measured: its fourth frame has lost its stars
        let lines: String = (0..4)
            .map(|i| format!("{}\n", json!({ "file": format!("run_a/{i}.fits"), "node": "n", "filter": "Ha", "t": null, "exposure_s": 120.0, "temp_c": null, "hfr_px": 2.0, "fwhm_px": null, "stars": if i == 3 { 0 } else { 100 }, "guide_rms_arcsec": null })))
            .collect();
        std::fs::write(store.run_dir("run_a").join("frames.jsonl"), lines).unwrap();
        let all = sums(&store);
        let m31 = &all["dso:M 31"];
        assert_eq!((m31.kept_s["Ha"], m31.left_out, m31.unjudged), (600.0, 1, 2), "{m31:?}");
        assert_eq!(m31.nights.iter().map(|n| (n.run_id.as_str(), n.kept_s["Ha"])).collect::<Vec<_>>(), [("run_a", 360.0), ("run_b", 240.0)]);
        assert_eq!(all["dso:M 42"].kept_s["Ha"], 120.0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
