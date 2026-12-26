//! The routes of the plan store (PR PL2; docs/project/deep-sky/plan-workspace.md, "The routes"), under `/api/plans`.
//!
//! | route | tag |
//! |---|---|
//! | `GET /api/plans`, `GET /api/plans/{id}`, `GET /api/plans/{id}/check`, `GET /api/plans/{id}/export` | `read` (memory only: no disk, no sky maths) |
//! | `POST /api/plans`, `PUT` and `DELETE /api/plans/{id}`, `PUT /api/plans/active`, `POST /api/plans/{id}/targets`, `POST /api/plans/import` | `settings` |
//!
//! **No route here moves the mount** (ADR 0070 R5; ADR 0082): a plan is a document, and what runs one is `POST /api/run` (a later pull request, tag
//! `moves`). An id in a path is parsed as a UUID first and looked up in memory: no file is opened by a name. A target's object is resolved HERE from
//! the catalogue or the person's own objects (R1): the name and the position in a request are never read, only the id; a body (`body:`) is refused.
//! The override fields (R3) are dropped from every request and counted in `dropped`. A client never sends a tree: the server compiles it.

use crate::api::{error_body, AppState};
use crate::gotoapi::{resolve_id, Found};
use crate::planstore::{PlanStore, StoreError};
use crate::plandoc::{self, Form, Object, PlanDoc, PlanError};
use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::sync::Arc;

fn keyed(status: StatusCode, key: &str, params: &[(&str, String)]) -> Response {
    (status, Json(error_body(&crate::msg::keyed(key, params)))).into_response()
}

fn etag(mut r: Response, rev: u64) -> Response {
    if let Ok(v) = HeaderValue::from_str(&format!("\"{rev}\"")) {
        r.headers_mut().insert(header::ETAG, v);
    }
    r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

fn if_match(h: &HeaderMap) -> Result<Option<u64>, Response> {
    let Some(v) = h.get(header::IF_MATCH) else { return Ok(None) };
    let s = v.to_str().unwrap_or("").trim();
    let s = s.strip_prefix("W/").unwrap_or(s).trim_matches('"');
    s.parse::<u64>().map(Some).map_err(|_| keyed(StatusCode::BAD_REQUEST, "error.sky.bad_if_match", &[]))
}

fn json_body(b: &Bytes) -> Result<Value, Response> {
    if b.len() > plandoc::MAX_FILE_BYTES {
        return Err(keyed(StatusCode::PAYLOAD_TOO_LARGE, "error.sky.body_too_big", &[]));
    }
    serde_json::from_slice::<Value>(b).ok().filter(Value::is_object).ok_or_else(|| keyed(StatusCode::BAD_REQUEST, "error.sky.bad_json", &[]))
}

fn plan_error(e: PlanError) -> Response {
    let p: Vec<(&str, String)> = e.params.iter().map(|(a, b)| (*a, b.clone())).collect();
    keyed(if e.too_big { StatusCode::PAYLOAD_TOO_LARGE } else { StatusCode::BAD_REQUEST }, e.key, &p)
}

fn doc_json(d: &PlanDoc) -> Value {
    serde_json::to_value(d).unwrap_or(Value::Null)
}

/// The answer to a store error; `current` is the plan a client that lost a race should see.
fn failed(e: StoreError, current: Option<PlanDoc>) -> Response {
    match e {
        StoreError::Plan(p) => plan_error(p),
        StoreError::NotFound => keyed(StatusCode::NOT_FOUND, "error.plan.no_such_plan", &[]),
        StoreError::NeedsIfMatch => keyed(StatusCode::PRECONDITION_REQUIRED, "error.sky.needs_if_match", &[]),
        StoreError::Exists => keyed(StatusCode::CONFLICT, "error.plan.exists", &[]),
        StoreError::ReadOnly => keyed(StatusCode::CONFLICT, "error.sky.read_only", &[]),
        StoreError::Running(run) => {
            let mut b = error_body(&crate::msg::keyed("error.plan.running", &[("run_id", run.clone())]));
            b["running_run_id"] = json!(run);
            (StatusCode::CONFLICT, Json(b)).into_response()
        }
        StoreError::Stale => {
            let mut b = error_body(&crate::msg::keyed("error.sky.stale", &[]));
            let rev = current.as_ref().map(|c| c.rev);
            if let Some(c) = current {
                b["current"] = doc_json(&c);
            }
            let r = (StatusCode::CONFLICT, Json(b)).into_response();
            match rev {
                Some(rev) => etag(r, rev),
                None => r,
            }
        }
        StoreError::RateLimited => {
            let mut r = keyed(StatusCode::TOO_MANY_REQUESTS, "error.sky.writes_busy", &[]);
            r.headers_mut().insert(header::RETRY_AFTER, HeaderValue::from_static("1"));
            r
        }
        StoreError::TooBig(k, p) => keyed(StatusCode::PAYLOAD_TOO_LARGE, k, &p.iter().map(|(a, b)| (*a, b.clone())).collect::<Vec<_>>()),
        StoreError::Io(_) => keyed(StatusCode::INTERNAL_SERVER_ERROR, "error.sky.store_failed", &[]),
    }
}

async fn blocking<T: Send + 'static>(s: &Arc<PlanStore>, f: impl FnOnce(&PlanStore) -> T + Send + 'static) -> Option<T> {
    let s = s.clone();
    tokio::task::spawn_blocking(move || f(&s)).await.ok()
}

fn broke() -> Response {
    keyed(StatusCode::INTERNAL_SERVER_ERROR, "error.sky.store_failed", &[])
}

fn not_found() -> Response {
    keyed(StatusCode::NOT_FOUND, "error.plan.no_such_plan", &[])
}

// ------------------------------------------------------------------ objects: the server is the authority (R1)

/// What an id is, from the catalogue or the person's own objects. Never from the request's coordinates.
async fn resolve_object(st: &AppState, id: &str) -> Result<Object, Response> {
    let id = skyctl_core::clean_text(id, skyctl_core::TextLimit { chars: 128, bytes: 512 });
    if id.starts_with("body:") {
        return Err(keyed(StatusCode::BAD_REQUEST, "error.plan.body_target", &[]));
    }
    match resolve_id(st, &id).await? {
        Found::Point { ra, dec, name, .. } => Ok(Object { id, name, ra_deg: (ra * 15.0).rem_euclid(360.0), dec_deg: dec, extra: Map::new() }),
        Found::Body(_) => Err(keyed(StatusCode::BAD_REQUEST, "error.plan.body_target", &[])),
    }
}

/// Makes every target's object copy the server's own: the copy kept in the stored plan when the id is the same, else resolved now.
pub(crate) async fn fill_objects(st: &AppState, stored: Option<&Form>, form: &mut Form) -> Result<(), Response> {
    let mut known: HashMap<String, Object> = HashMap::new();
    for t in stored.into_iter().flat_map(|f| &f.targets) {
        known.entry(t.object.id.clone()).or_insert_with(|| t.object.clone());
    }
    for t in &mut form.targets {
        let id = skyctl_core::clean_text(&t.object.id, skyctl_core::TextLimit { chars: 128, bytes: 512 });
        let extra = std::mem::take(&mut t.object.extra);
        let o = match known.get(&id) {
            Some(o) => o.clone(),
            None => {
                let o = resolve_object(st, &id).await?;
                known.insert(id.clone(), o.clone());
                o
            }
        };
        t.object = Object { extra, ..o };
    }
    crate::mosaic::fill_from_status(&st.engine.status_now(), form);
    Ok(())
}

// ------------------------------------------------------------------ reads

pub async fn plans_get(State(st): State<AppState>) -> Response {
    let s = &st.opts.plans;
    Json(json!({
        "plans": s.summaries(),
        "active": s.active(),
        "limits": { "max_plans": plandoc::MAX_PLANS, "max_targets": plandoc::MAX_TARGETS, "max_blocks": plandoc::MAX_BLOCKS },
        "damaged": s.damaged(),
    }))
    .into_response()
}

pub async fn plan_get(State(st): State<AppState>, Path(id): Path<String>) -> Response {
    match st.opts.plans.get(&id) {
        Some(d) => etag(Json(doc_json(&d)).into_response(), d.rev),
        None if st.opts.plans.is_newer(&id) => keyed(StatusCode::CONFLICT, "error.sky.read_only", &[]),
        None => not_found(),
    }
}

/// The check of a plan: the structural validation (PL1, always) and, when the box has its place and no recording runs, the model night with the sky checks
/// (PL3, `plannight.rs`): the timeline of targets, the start times worked out, the Sun, Moon, altitude and window warnings. Worked out on the sky's own pool
/// (the same `429`, cache and recording rule as the sky routes): **while a recording runs only the structural checks and an answer already in the cache**
/// (plan-workspace.md, question 6, default). `sky_checked` says which. Nothing here touches the engine thread, a camera or the mount.
pub async fn plan_check(State(st): State<AppState>, Path(id): Path<String>, Query(q): Query<HashMap<String, String>>) -> Response {
    let Some(d) = st.opts.plans.get(&id) else { return not_found() };
    if q.get("night").is_some_and(|n| !plandoc::valid_night(n)) {
        return keyed(StatusCode::BAD_REQUEST, "error.plan.bad_night", &[]);
    }
    let night = q.get("night").cloned().or(d.night.clone());
    let mut structural = plandoc::check(&d.form);
    // a block that names a filter the connected wheel does not have: the recording would not start, so Start is refused (a wheel that is not connected judges nothing)
    let wheel_filters = st.engine.status.borrow().filter_wheel.as_ref().map(|w| w.filters.clone());
    if let Some(w) = wheel_filters.as_deref() {
        structural.extend(plandoc::check_filters(&d.form, w));
    }
    // Deep sky: a block without its own gain or offset takes the camera's, which may still be the Sun's
    let unchecked = st.engine.status.borrow().camera.as_ref().filter(|c| c.gain_unchecked).map(|c| {
        let v = |id: &str| c.controls.iter().find(|x| x.id == id).map_or_else(|| "-".to_string(), |x| format!("{:.0}", x.value));
        (v("gain"), v("offset"))
    });
    if let Some((gain, offset)) = unchecked {
        structural.extend(plandoc::check_camera_gain(&d.form, &gain, &offset));
    }
    // an exposure the camera cannot take is refused, never shortened
    if let Some(c) = st.engine.status.borrow().camera.as_ref() {
        structural.extend(plandoc::check_exposure(&d.form, c));
        // cooling switched off on a warm cooled camera: said, never changed
        if d.form.start.cool.off && c.cooler.available && !c.cooler.on {
            if let Some(temp) = c.cooler.temp_c.or(c.temperature_c) {
                structural.push(plandoc::issue(false, None, "plan.check.cooling_off", &[("temp", format!("{temp:.0}"))]));
            }
        }
    }
    let enabled = d.form.targets.iter().filter(|t| t.enabled).count();
    // what the run would take: without the mosaic panels that have their goal (ADR 0092)
    let (panels_done, taken_at) = crate::progress::panel_history(&st, &d.form).await;
    structural.extend(crate::mosaic::moved(&d.form, &taken_at));
    let mut to_run = d.form.clone();
    crate::mosaic::without(&mut to_run, &panels_done);
    let run = crate::mosaic::expand(&to_run);
    let frames: u64 = run.targets.iter().filter(|t| t.enabled).flat_map(|t| t.blocks.iter().filter(|b| b.enabled).map(move |b| b.count as u64 * t.rounds as u64)).sum();
    let exposure_s: f64 = run.targets.iter().filter(|t| t.enabled).flat_map(|t| t.blocks.iter().filter(|b| b.enabled).map(move |b| b.count as f64 * t.rounds as f64 * b.exposure_s)).sum();

    let (site, solver_ready, focal) = {
        let s = st.engine.status.borrow();
        let site = s.site.as_ref().filter(|x| x.latitude.is_finite() && x.longitude.is_finite()).map(|x| skyctl_sky::Site::new((x.latitude * 100.0).round() / 100.0, (x.longitude * 100.0).round() / 100.0));
        (site, s.solver.ready, s.optics.effective_focal_mm)
    };
    let rec = crate::skyapi::recording(&st);
    let now = crate::skyapi::now_unix();
    let mut sky: Option<Arc<Value>> = None;
    let mut note: Option<&str> = None;
    match site {
        None => note = Some("plan.check.sky_no_site"),
        Some(site) => {
            let horizon = st.opts.night.horizon();
            let key = format!("plancheck|{}|{}|{}|{:.2},{:.2}|{solver_ready}|{focal:?}|{}|{}|{}", d.id, d.rev, night.as_deref().unwrap_or("tonight"), site.lat_deg, site.lon_east_deg, (now / 60.0).floor(), st.opts.sky.pack_info(), horizon.key()) + &format!("|{panels_done:?}");
            let form = to_run.clone();
            let night2 = night.clone();
            let r = st
                .opts
                .sky
                .run(key, std::time::Duration::from_secs(30), rec, move |_| {
                    let z = chrono::Local;
                    let (n, dry) = crate::plannight::judge(&form, site, night2.as_deref(), now, &z, solver_ready, focal, &horizon);
                    let mut v = crate::plannight::to_json(&dry, &z);
                    v["issues"] = serde_json::to_value(&dry.issues).unwrap_or(Value::Null);
                    v["night"] = json!(crate::plannight::date_text(n.evening));
                    Ok(v)
                })
                .await;
            match r {
                Ok(v) => sky = Some(v),
                Err(crate::skyapi::SkyError::Recording) => note = Some("plan.check.sky_waits_for_recording"),
                Err(e) => return crate::skyapi::respond(Err(e), || json!({})),
            }
        }
    }
    let mut issues: Vec<Value> = structural.iter().filter_map(|i| serde_json::to_value(i).ok()).collect();
    if let Some(v) = &sky {
        issues.extend(v["issues"].as_array().cloned().unwrap_or_default());
    }
    let (blocking, warnings): (Vec<Value>, Vec<Value>) = issues.into_iter().partition(|i| i["blocking"] == json!(true));
    let get = |k: &str| sky.as_ref().map(|v| v[k].clone());
    let dt = |k: &str| sky.as_ref().map_or(json!(0), |v| v["totals"][k].clone());
    etag(
        Json(json!({
            "plan_id": d.id,
            "rev": d.rev,
            "night": sky.as_ref().and_then(|v| v["night"].as_str().map(str::to_string)).or(night),
            "blocking": blocking,
            "warnings": warnings,
            "timeline": get("timeline").unwrap_or(json!([])),
            "targets": get("targets").unwrap_or(json!([])),
            "dark": get("dark").unwrap_or(Value::Null),
            "estimates": sky.as_ref().map_or_else(|| json!({ "guess": true, "centre_s": crate::plannight::CENTRE_S, "autofocus_s": crate::plannight::AUTOFOCUS_S, "flip_s": crate::plannight::FLIP_S }), |v| v["estimates"].clone()),
            "sky_checked": sky.is_some(),
            "sky_note": note.map(|k| crate::msg::msg(k, &[])),
            "totals": { "targets": enabled, "frames": frames, "exposure_s": exposure_s, "imaged": dt("imaged"), "skipped": dt("skipped"), "short": dt("short"), "frames_done": dt("frames_done"), "exposure_done_s": dt("exposure_s") },
        }))
        .into_response(),
        d.rev,
    )
}

pub async fn plan_export(State(st): State<AppState>, Path(id): Path<String>, Query(q): Query<HashMap<String, String>>) -> Response {
    let Some(d) = st.opts.plans.get(&id) else { return not_found() };
    let format = q.get("format").map(String::as_str);
    let as_list = match q.get("as").map(String::as_str) {
        None | Some("plan") => false,
        Some("list") => true,
        Some(_) => return keyed(StatusCode::BAD_REQUEST, "error.sky.export_bad_format", &[]),
    };
    let short = &d.id[..8];
    let (body, ctype, ext) = if !as_list {
        if !matches!(format, None | Some("json")) {
            return keyed(StatusCode::BAD_REQUEST, "error.sky.export_bad_format", &[]);
        }
        (serde_json::to_string_pretty(&doc_json(&d)).unwrap_or_default(), "application/json", "json")
    } else {
        // the targets as a list: references and notes only (no exposures, no times); an object twice is one item
        let mut seen = std::collections::BTreeSet::new();
        let targets: Vec<&plandoc::Target> = d.form.targets.iter().filter(|t| seen.insert(t.object.id.clone())).collect();
        let list = crate::skystore::List {
            version: crate::skystore::VERSION,
            id: d.id.clone(),
            name: d.name.clone(),
            rev: d.rev,
            created_utc: d.created_utc.clone(),
            changed_utc: d.changed_utc.clone(),
            items: targets.iter().map(|t| crate::skystore::Item { reference: t.object.id.clone(), note: t.note.clone() }).collect(),
            next: None,
        };
        match format {
            None | Some("csv") => {
                let rows: Vec<crate::skyimport::ExportRow> = targets
                    .iter()
                    .map(|t| crate::skyimport::ExportRow { name: t.object.name.clone(), ra_deg: Some(t.object.ra_deg), dec_deg: Some(t.object.dec_deg), kind: String::new(), mag: None, note: t.note.clone(), id: t.object.id.clone() })
                    .collect();
                (crate::skyimport::export_csv(&rows), "text/csv; charset=utf-8", "csv")
            }
            Some("json") => (serde_json::to_string_pretty(&crate::skyimport::export_json(&list, &st.opts.sky.store.objects().1)).unwrap_or_default(), "application/json", "json"),
            Some(_) => return keyed(StatusCode::BAD_REQUEST, "error.sky.export_bad_format", &[]),
        }
    };
    let mut r = (StatusCode::OK, body).into_response();
    r.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static(ctype));
    // a file name from the plan's id (hex), never from its name
    if let Ok(v) = HeaderValue::from_str(&format!("attachment; filename=\"skyctl-{}-{short}.{ext}\"", if as_list { "list" } else { "plan" })) {
        r.headers_mut().insert(header::CONTENT_DISPOSITION, v);
    }
    r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

// ------------------------------------------------------------------ writes

#[derive(Deserialize, Default)]
#[serde(default)]
struct CreateIn {
    id: Option<String>,
    name: Option<String>,
    night: Option<String>,
    from_list: Option<String>,
    from_plan: Option<String>,
    /// The page's old device setting `capture-plan`: it becomes the plan's blocks and choices, with NO target.
    from_device_plan: Option<Value>,
    form: Option<Value>,
}

/// A form of a copy of a plan: every target and block gets a new id.
/// Present when the caller is a key of another box's page.
type Bound = Option<axum::extract::Extension<crate::access_http::BoundKey>>;

fn fresh_ids(form: &mut Form) {
    for t in &mut form.targets {
        t.id.clear();
        t.blocks.iter_mut().for_each(|b| b.id.clear());
    }
}

pub async fn plan_post(State(st): State<AppState>, bound: Bound, body: Bytes) -> Response {
    let mut v = match json_body(&body) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let dropped = crate::skystore::strip_overrides(&mut v);
    let inp: CreateIn = match serde_json::from_value(v) {
        Ok(i) => i,
        Err(_) => return keyed(StatusCode::BAD_REQUEST, "error.sky.bad_json", &[]),
    };
    let sources = [inp.from_list.is_some(), inp.from_plan.is_some(), inp.from_device_plan.is_some(), inp.form.is_some()].iter().filter(|b| **b).count();
    if sources > 1 {
        return keyed(StatusCode::BAD_REQUEST, "error.plan.one_source", &[]);
    }
    let mut left_out: Vec<Value> = Vec::new();
    let mut extra = Map::new();
    let mut night = inp.night.clone();
    let mut name = inp.name.clone();
    let mut form = Form::default();
    // the default block comes from the connected wheel (its first named filter), else it names no filter: never an "L" the wheel may not have
    let wheel_filters = st.engine.status.borrow().filter_wheel.as_ref().map(|w| w.filters.clone());
    if let Some(b) = form.defaults.blocks.first_mut() {
        b.filter = plandoc::default_filter(wheel_filters.as_deref());
    }
    if let Some(src) = &inp.from_plan {
        let Some(p) = st.opts.plans.get(src) else { return not_found() };
        form = p.form.clone();
        fresh_ids(&mut form);
        extra = p.extra.clone();
        night = night.or(p.night.clone());
    } else if let Some(list_id) = &inp.from_list {
        let Some(list) = st.opts.sky.store.list(list_id) else { return keyed(StatusCode::NOT_FOUND, "error.sky.no_such_item", &[]) };
        name = name.or(Some(list.name.clone()));
        for (i, item) in list.items.iter().enumerate() {
            if form.targets.len() >= plandoc::MAX_TARGETS {
                left_out.extend(list.items[i..].iter().map(|it| json!({ "ref": it.reference, "key": "error.plan.too_many_targets" })));
                break;
            }
            match resolve_object(&st, &item.reference).await {
                Ok(o) => {
                    let mut t = form.new_target(o);
                    t.note = skyctl_core::clean_text(&item.note, skyctl_core::TextLimit::NOTE);
                    form.targets.push(t);
                }
                Err(r) if r.status() == StatusCode::NOT_FOUND || r.status() == StatusCode::BAD_REQUEST => {
                    let key = if item.reference.starts_with("body:") { "error.plan.body_target" } else { "error.sky.no_such_object" };
                    left_out.push(json!({ "ref": item.reference, "key": key }));
                }
                Err(r) => return r,
            }
        }
    } else if let Some(old) = &inp.from_device_plan {
        form = plandoc::form_from_run_plan(old);
    } else if let Some(f) = &inp.form {
        let f = match plandoc::read_body(f.clone()) {
            Ok(x) => x.0,
            Err(e) => return plan_error(e),
        };
        form = match serde_json::from_value(f) {
            Ok(f) => f,
            Err(_) => return keyed(StatusCode::BAD_REQUEST, "error.sky.bad_json", &[]),
        };
        if let Err(r) = fill_objects(&st, None, &mut form).await {
            return r;
        }
    }
    // another box's page never says that this box switches off (ADR 0093)
    if bound.is_some() {
        form.end.power_off = false;
    }
    let Some(name) = name else { return plan_error(PlanError { key: "error.plan.bad_name", params: vec![], too_big: false }) };
    let id = inp.id.clone();
    match blocking(&st.opts.plans, move |s| s.create(id.as_deref(), &name, night, form, extra)).await {
        Some(Ok(d)) => {
            let mut j = doc_json(&d);
            j["dropped"] = json!(dropped);
            j["left_out"] = json!(left_out);
            etag((StatusCode::CREATED, Json(j)).into_response(), d.rev)
        }
        Some(Err(e)) => failed(e, None),
        None => broke(),
    }
}

#[derive(Deserialize)]
struct PutIn {
    name: String,
    #[serde(default)]
    night: Option<String>,
    form: Form,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

pub async fn plan_put(State(st): State<AppState>, Path(id): Path<String>, h: HeaderMap, bound: Bound, body: Bytes) -> Response {
    let (v, m) = match (json_body(&body), if_match(&h)) {
        (Ok(v), Ok(m)) => (v, m),
        (Err(r), _) | (_, Err(r)) => return r,
    };
    let Some(cur) = st.opts.plans.get(&id) else { return if st.opts.plans.is_newer(&id) { failed(StoreError::ReadOnly, None) } else { not_found() } };
    let (v, dropped) = match plandoc::read_body(v) {
        Ok(x) => x,
        Err(e) => return plan_error(e),
    };
    let mut inp: PutIn = match serde_json::from_value(v) {
        Ok(i) => i,
        Err(_) => return keyed(StatusCode::BAD_REQUEST, "error.sky.bad_json", &[]),
    };
    if let Err(r) = fill_objects(&st, Some(&cur.form), &mut inp.form).await {
        return r;
    }
    if bound.is_some() {
        inp.form.end.power_off = cur.form.end.power_off;
    }
    let u2 = id.clone();
    let r = blocking(&st.opts.plans, move |s| (s.replace(&id, &inp.name, inp.night, inp.form, inp.extra, m), s.get(&u2))).await;
    match r {
        Some((Ok(d), _)) => {
            let mut j = doc_json(&d);
            j["dropped"] = json!(dropped);
            etag(Json(j).into_response(), d.rev)
        }
        Some((Err(e), cur)) => failed(e, cur),
        None => broke(),
    }
}

pub async fn plan_delete(State(st): State<AppState>, Path(id): Path<String>, h: HeaderMap) -> Response {
    let m = match if_match(&h) {
        Ok(m) => m,
        Err(r) => return r,
    };
    let u2 = id.clone();
    match blocking(&st.opts.plans, move |s| (s.delete(&id, m), s.get(&u2))).await {
        Some((Ok(d), _)) => Json(doc_json(&d)).into_response(),
        Some((Err(e), cur)) => failed(e, cur),
        None => broke(),
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ActiveIn {
    id: Option<String>,
}

pub async fn active_put(State(st): State<AppState>, body: Bytes) -> Response {
    let v = match json_body(&body) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let inp: ActiveIn = match serde_json::from_value(v) {
        Ok(i) => i,
        Err(_) => return keyed(StatusCode::BAD_REQUEST, "error.sky.bad_json", &[]),
    };
    match blocking(&st.opts.plans, move |s| s.set_active(inp.id.as_deref())).await {
        Some(Ok(a)) => Json(json!({ "active": a })).into_response(),
        Some(Err(e)) => failed(e, None),
        None => broke(),
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct TargetIn {
    object_id: Option<String>,
    /// `add` (default) or `replace`.
    mode: Option<String>,
    target_id: Option<String>,
    at: Option<usize>,
}

/// *Use as target* and *Add to plan*: one request, the server resolves the id (R1), `If-Match` required.
pub async fn targets_post(State(st): State<AppState>, Path(id): Path<String>, h: HeaderMap, body: Bytes) -> Response {
    let (v, m) = match (json_body(&body), if_match(&h)) {
        (Ok(v), Ok(m)) => (v, m),
        (Err(r), _) | (_, Err(r)) => return r,
    };
    let mut v = v;
    let dropped = crate::skystore::strip_overrides(&mut v);
    let inp: TargetIn = match serde_json::from_value(v) {
        Ok(i) => i,
        Err(_) => return keyed(StatusCode::BAD_REQUEST, "error.sky.bad_json", &[]),
    };
    let Some(cur) = st.opts.plans.get(&id) else { return if st.opts.plans.is_newer(&id) { failed(StoreError::ReadOnly, None) } else { not_found() } };
    let Some(object_id) = inp.object_id.as_deref() else { return keyed(StatusCode::BAD_REQUEST, "error.plan.bad_object", &[("id", String::new())]) };
    let replace = match inp.mode.as_deref() {
        None | Some("add") => false,
        Some("replace") => true,
        Some(_) => return keyed(StatusCode::BAD_REQUEST, "error.plan.bad_mode", &[]),
    };
    let object = match resolve_object(&st, object_id).await {
        Ok(o) => o,
        Err(r) => return r,
    };
    let mut form = cur.form.clone();
    match (replace, inp.target_id.as_deref()) {
        (true, Some(tid)) => {
            let Some(t) = form.targets.iter_mut().find(|t| t.id == tid) else { return keyed(StatusCode::NOT_FOUND, "error.plan.no_such_target", &[]) };
            // its object, name and framing (angle and centre offset) change; its blocks, times and settings stay
            t.object = object;
            t.framing.angle_deg = None;
            t.framing.mosaic = None;
            (t.framing.offset_east_arcmin, t.framing.offset_north_arcmin) = (None, None);
        }
        (true, None) if !form.targets.is_empty() => return keyed(StatusCode::BAD_REQUEST, "error.plan.no_such_target", &[]),
        _ => {
            if form.targets.len() >= plandoc::MAX_TARGETS {
                return keyed(StatusCode::PAYLOAD_TOO_LARGE, "error.plan.too_many_targets", &[("max", plandoc::MAX_TARGETS.to_string())]);
            }
            let t = form.new_target(object);
            let at = inp.at.unwrap_or(form.targets.len()).min(form.targets.len());
            form.targets.insert(at, t);
        }
    }
    let (name, night, extra) = (cur.name.clone(), cur.night.clone(), cur.extra.clone());
    let u2 = id.clone();
    let r = blocking(&st.opts.plans, move |s| (s.replace(&id, &name, night, form, extra, m), s.get(&u2))).await;
    match r {
        Some((Ok(d), _)) => {
            // the id of the target that was made: the one the plan has now that it did not have
            let had: std::collections::HashSet<&String> = cur.form.targets.iter().map(|t| &t.id).collect();
            let tid = if replace { inp.target_id.clone().unwrap_or_default() } else { d.form.targets.iter().find(|t| !had.contains(&t.id)).map(|t| t.id.clone()).unwrap_or_default() };
            let mut j = doc_json(&d);
            j["target_id"] = json!(tid);
            j["dropped"] = json!(dropped);
            etag(Json(j).into_response(), d.rev)
        }
        Some((Err(e), cur)) => failed(e, cur),
        None => broke(),
    }
}

/// `POST /api/plans/import`: a plan's JSON (an export of this one) as a NEW plan, with a dry run. Every object is looked up again here (an id the
/// catalogue does not know is left out and listed, never guessed), every text is cleaned, the overrides are dropped, the ids of the plan are new.
pub async fn plan_import(State(st): State<AppState>, Query(q): Query<HashMap<String, String>>, bound: Bound, body: Bytes) -> Response {
    if body.len() > plandoc::MAX_FILE_BYTES {
        return keyed(StatusCode::PAYLOAD_TOO_LARGE, "error.sky.body_too_big", &[]);
    }
    let dry = matches!(q.get("dry_run").map(String::as_str), Some("true") | Some("1"));
    let mut v: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(_) => return keyed(StatusCode::BAD_REQUEST, "error.plan.import_bad", &[]),
    };
    let dropped = crate::skystore::strip_overrides(&mut v);
    let parsed = PlanDoc::parse(v.to_string().as_bytes());
    let doc = match parsed {
        Ok(d) => d,
        Err(plandoc::DocError::Newer { found, known }) => return keyed(StatusCode::BAD_REQUEST, "error.plan.import_newer", &[("found", found.to_string()), ("known", known.to_string())]),
        Err(_) => return keyed(StatusCode::BAD_REQUEST, "error.plan.import_bad", &[]),
    };
    let mut form = doc.form.clone();
    if bound.is_some() {
        form.end.power_off = false;
    }
    let mut skipped = Vec::new();
    let mut kept = Vec::new();
    let mut known: HashMap<String, Object> = HashMap::new();
    for mut t in std::mem::take(&mut form.targets) {
        let oid = skyctl_core::clean_text(&t.object.id, skyctl_core::TextLimit { chars: 128, bytes: 512 });
        let o = match known.get(&oid) {
            Some(o) => Ok(o.clone()),
            None => resolve_object(&st, &oid).await,
        };
        match o {
            Ok(o) => {
                known.insert(oid, o.clone());
                t.object = Object { extra: std::mem::take(&mut t.object.extra), ..o };
                kept.push(t);
            }
            Err(r) if r.status() == StatusCode::NOT_FOUND || r.status() == StatusCode::BAD_REQUEST => {
                let key = if oid.starts_with("body:") { "error.plan.body_target" } else { "error.sky.no_such_object" };
                skipped.push(json!({ "ref": oid, "key": key }));
            }
            Err(r) => return r,
        }
    }
    form.targets = kept;
    crate::mosaic::fill_from_status(&st.engine.status_now(), &mut form);
    // a copy never keeps the ids of the plan it came from, nor its server-made fields
    fresh_ids(&mut form);
    let mut extra = doc.extra.clone();
    let name = q.get("name").cloned().unwrap_or_else(|| doc.name.clone());
    let night = doc.night.clone();
    if dry {
        let mut f = form.clone();
        if let Err(e) = f.normalize() {
            return plan_error(e);
        }
        return Json(json!({ "dry_run": true, "name": skyctl_core::clean_text(&name, skyctl_core::TextLimit::NAME), "night": night, "targets": f.targets.len(), "skipped": skipped, "dropped": dropped })).into_response();
    }
    PlanDoc::strip_reserved(&mut extra);
    match blocking(&st.opts.plans, move |s| s.create(None, &name, night, form, extra)).await {
        Some(Ok(d)) => {
            let mut j = doc_json(&d);
            j["skipped"] = json!(skipped);
            j["dropped"] = json!(dropped);
            etag((StatusCode::CREATED, Json(j)).into_response(), d.rev)
        }
        Some(Err(e)) => failed(e, None),
        None => broke(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::router;
    use axum::body::Body;
    use tower::ServiceExt;

    struct Rig {
        app: axum::Router,
        dir: std::path::PathBuf,
        h: crate::engine::Handle,
        plans: Arc<PlanStore>,
    }

    fn rig(name: &str) -> Rig {
        let dir = std::env::temp_dir().join(format!("skyctl-planapi-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        skyctl_sky::testpack::write_test_pack(&dir.join("pack")).unwrap();
        let storage = Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (h, _t) = crate::engine::spawn(storage.clone(), Default::default(), Default::default());
        let sky = Arc::new(crate::skyapi::Sky::with_pool(vec![dir.join("pack")], crate::skyapi::SkyPool::new(2, 8)).with_store(crate::skystore::SkyStore::memory().unlimited()));
        let plans = Arc::new(PlanStore::open(&dir.join("state").join("plans")).unlimited());
        let opts = crate::api::Options { sky, plans: plans.clone(), ..Default::default() };
        let app = router(AppState { engine: h.clone(), storage, stretch: Default::default(), demand: Default::default(), access: crate::access_http::Access::temp(), opts }, dir.clone());
        Rig { app, dir, h, plans }
    }

    async fn call(app: &axum::Router, method: &str, uri: &str, if_match: Option<&str>, body: Vec<u8>) -> (StatusCode, HeaderMap, Value, String) {
        let mut rq = axum::http::Request::builder().method(method).uri(uri).header("content-type", "application/json");
        if let Some(m) = if_match {
            rq = rq.header("if-match", m);
        }
        let r = app.clone().oneshot(rq.body(Body::from(body)).unwrap()).await.unwrap();
        let (st, h) = (r.status(), r.headers().clone());
        let b = axum::body::to_bytes(r.into_body(), 10_000_000).await.unwrap();
        (st, h, serde_json::from_slice(&b).unwrap_or(Value::Null), String::from_utf8_lossy(&b).to_string())
    }

    async fn send(app: &axum::Router, method: &str, uri: &str, if_match: Option<&str>, body: Value) -> (StatusCode, HeaderMap, Value) {
        let (s, h, v, _) = call(app, method, uri, if_match, body.to_string().into_bytes()).await;
        (s, h, v)
    }

    fn etag_of(h: &HeaderMap) -> String {
        h.get("etag").unwrap().to_str().unwrap().to_string()
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_plan_is_made_with_targets_the_server_resolves_and_a_tree_it_compiles() {
        let r = rig("crud");
        let (s, h, v) = send(&r.app, "POST", "/api/plans", None, json!({ "name": "Tonight", "tree": { "schema_version": 1, "targets": [ { "kind": "park", "id": "evil" } ], "start": [] }, "allow_near_sun": true })).await;
        assert_eq!((s, etag_of(&h), v["dropped"].clone(), v["tree"]["targets"].clone(), v["form"]["targets"].clone()), (StatusCode::CREATED, "\"1\"".to_string(), json!(1), json!([]), json!([])), "{v}");
        let id = v["id"].as_str().unwrap().to_string();
        assert_eq!((v["kind"].clone(), v["schema_version"].clone()), (json!("skyctl.sequence"), json!(1)));
        // Use as target / Add to plan: the id is the only thing read; the answer has the name and position the SERVER found
        let (s, _, v) = send(&r.app, "POST", &format!("/api/plans/{id}/targets"), None, json!({ "object_id": "dso:NGC 224" })).await;
        assert_eq!((s, v["key"].clone()), (StatusCode::PRECONDITION_REQUIRED, json!("error.sky.needs_if_match")));
        let (s, h, v) = send(&r.app, "POST", &format!("/api/plans/{id}/targets"), Some("1"), json!({ "object_id": "dso:NGC 224", "name": "Spoofed", "ra_deg": 1.0, "dec_deg": 1.0 })).await;
        assert_eq!((s, etag_of(&h)), (StatusCode::OK, "\"2\"".to_string()), "{v}");
        let t = v["form"]["targets"][0].clone();
        let tid = t["id"].as_str().unwrap().to_string();
        assert_eq!(v["target_id"], json!(tid));
        assert!(t["object"]["name"] != "Spoofed" && (t["object"]["ra_deg"].as_f64().unwrap() - 10.68).abs() < 1.0, "{t}");
        assert_eq!(t["blocks"].as_array().unwrap().len(), 1, "the plan's default blocks");
        assert_eq!(v["tree"]["targets"][0]["id"], json!(tid), "the tree is the server's, made from the form");
        // a body is refused, a bad id too, an unknown one is a 404
        for (oid, code, key) in [("body:Moon", 400, "error.plan.body_target"), ("nonsense", 400, "error.sky.bad_id"), ("dso:NGC 99999", 404, "error.sky.no_such_object")] {
            let (s, _, v) = send(&r.app, "POST", &format!("/api/plans/{id}/targets"), Some("2"), json!({ "object_id": oid })).await;
            assert_eq!((s.as_u16(), v["key"].clone()), (code, json!(key)), "{oid}: {v}");
        }
        // a second add goes to the front with `at`; replace keeps the blocks and times of the target and resets its angle
        let (s, _, v) = send(&r.app, "POST", &format!("/api/plans/{id}/targets"), Some("2"), json!({ "object_id": "dso:NGC 224", "at": 0 })).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        assert_eq!(v["form"]["targets"][1]["id"], json!(tid));
        let (s, _, v) = send(&r.app, "POST", &format!("/api/plans/{id}/targets"), Some("3"), json!({ "object_id": "dso:NGC 224", "mode": "replace", "target_id": "tgt_NOPE" })).await;
        assert_eq!((s, v["key"].clone()), (StatusCode::NOT_FOUND, json!("error.plan.no_such_target")));
        // PUT: the whole form, If-Match, the client's object copy is ignored, ids are kept, unknown fields kept
        let (_, _, cur) = send(&r.app, "GET", &format!("/api/plans/{id}"), None, Value::Null).await;
        let mut form = cur["form"].clone();
        form["targets"][1]["object"]["name"] = json!("Spoofed again");
        form["targets"][1]["note"] = json!("n\u{202e}ote");
        form["targets"][1]["future_field"] = json!({ "a": 1 });
        form["targets"][1]["start"] = json!({ "rule": "at_time", "at_local": "23:30" });
        let body = json!({ "name": "Renamed", "form": form, "unattended": { "choice": "wait" }, "near_sun_ticket": "x" });
        let (s, _, v) = send(&r.app, "PUT", &format!("/api/plans/{id}"), None, body.clone()).await;
        assert_eq!((s, v["key"].clone()), (StatusCode::PRECONDITION_REQUIRED, json!("error.sky.needs_if_match")));
        let (s, _, v) = send(&r.app, "PUT", &format!("/api/plans/{id}"), Some("\"1\""), body.clone()).await;
        assert_eq!((s, v["key"].clone(), v["current"]["rev"].clone()), (StatusCode::CONFLICT, json!("error.sky.stale"), json!(3)), "{v}");
        let (s, h, v) = send(&r.app, "PUT", &format!("/api/plans/{id}"), Some("\"3\""), body).await;
        assert_eq!((s, etag_of(&h), v["dropped"].clone()), (StatusCode::OK, "\"4\"".to_string(), json!(1)), "{v}");
        let t1 = &v["form"]["targets"][1];
        assert_eq!((t1["id"].clone(), t1["note"].clone(), t1["future_field"]["a"].clone(), t1["object"]["name"].clone() != json!("Spoofed again")), (json!(tid), json!("note"), json!(1), true), "{t1}");
        assert_eq!(v["unattended"]["choice"], "wait");
        assert!(!v.to_string().contains("near_sun_ticket"));
        assert_eq!(v["tree"]["targets"][1]["children"][0]["kind"], "wait_until");
        // the list, the active plan, the check
        let (_, _, l) = send(&r.app, "GET", "/api/plans", None, Value::Null).await;
        assert_eq!((l["plans"][0]["targets"].clone(), l["active"].clone(), l["limits"]["max_targets"].clone()), (json!(2), Value::Null, json!(50)), "{l}");
        let (s, _, v) = send(&r.app, "PUT", "/api/plans/active", None, json!({ "id": id })).await;
        assert_eq!((s, v["active"].clone()), (StatusCode::OK, json!(id)));
        let (s, _, v) = send(&r.app, "PUT", "/api/plans/active", None, json!({ "id": "5b0c1111-2222-4333-8444-555566667777" })).await;
        assert_eq!((s, v["key"].clone()), (StatusCode::NOT_FOUND, json!("error.plan.no_such_plan")));
        let (s, _, c) = send(&r.app, "GET", &format!("/api/plans/{id}/check"), None, Value::Null).await;
        assert_eq!((s, c["blocking"].as_array().unwrap().len(), c["totals"]["targets"].clone(), c["sky_checked"].clone()), (StatusCode::OK, 0, json!(2), json!(false)), "{c}");
        // delete answers the plan; Undo posts it back with its id
        let (s, _, _) = send(&r.app, "DELETE", &format!("/api/plans/{id}"), Some("3"), Value::Null).await;
        assert_eq!(s, StatusCode::CONFLICT);
        let (s, _, gone) = send(&r.app, "DELETE", &format!("/api/plans/{id}"), Some("4"), Value::Null).await;
        assert_eq!((s, gone["name"].clone()), (StatusCode::OK, json!("Renamed")));
        let (_, _, l) = send(&r.app, "GET", "/api/plans", None, Value::Null).await;
        assert_eq!((l["plans"].as_array().unwrap().len(), l["active"].clone()), (0, Value::Null));
        let (s, _, v) = send(&r.app, "POST", "/api/plans", None, json!({ "id": id, "name": gone["name"], "form": gone["form"] })).await;
        assert_eq!((s, v["id"].clone(), v["form"]["targets"][1]["id"].clone()), (StatusCode::CREATED, json!(id), json!(tid)), "{v}");
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn the_check_works_out_the_night_once_the_box_knows_its_place() {
        let r = rig("check-sky");
        // tomorrow evening, so that the night is never already over whenever the test runs (a fixed date made it fail once that night had passed)
        let night = (chrono::Local::now() + chrono::Duration::days(1)).format("%Y-%m-%d").to_string();
        let (_, _, v) = send(&r.app, "POST", "/api/plans", None, json!({ "name": "Night", "night": night })).await;
        let id = v["id"].as_str().unwrap().to_string();
        let (s, _, v) = send(&r.app, "POST", &format!("/api/plans/{id}/targets"), Some("1"), json!({ "object_id": "dso:NGC 224" })).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        let (_, _, c) = send(&r.app, "GET", &format!("/api/plans/{id}/check"), None, Value::Null).await;
        assert_eq!((c["sky_checked"].clone(), c["timeline"].clone(), c["sky_note"]["key"].clone()), (json!(false), json!([]), json!("plan.check.sky_no_site")), "{c}");
        // a fictitious place
        r.h.call(crate::engine::Command::SetSite { latitude: 47.0, longitude: 8.0 }).await.unwrap();
        let t0 = std::time::Instant::now();
        let c = loop {
            let (s, _, c) = send(&r.app, "GET", &format!("/api/plans/{id}/check"), None, Value::Null).await;
            assert_eq!(s, StatusCode::OK, "{c}");
            if c["sky_checked"] == json!(true) {
                break c;
            }
            assert!(t0.elapsed().as_secs_f64() < 30.0 * crate::engine::test_slack(), "never checked: {c}");
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        };
        assert_eq!(c["night"], json!(night));
        let kinds: Vec<&str> = c["timeline"].as_array().unwrap().iter().filter_map(|l| l["kind"].as_str()).collect();
        assert!(kinds.contains(&"start") && kinds.contains(&"end") && kinds.contains(&"finish"), "{kinds:?}");
        let l = &c["timeline"][0];
        assert!(l["t_utc"].is_string() && l["t_local"].is_string() && l["key"].is_string() && l["text"].is_string() && l["params"].is_object(), "{l}");
        assert_eq!((c["estimates"]["guess"].clone(), c["targets"][0]["status"].clone()), (json!(true), json!("imaged")));
        // no plate solver is ready on a bare box: a blocking error that says so
        assert!(c["blocking"].as_array().unwrap().iter().any(|i| i["key"].as_str().is_some_and(|k| k.starts_with("plan.check.no_solver"))), "{c}");
        // another night through the query
        let (_, _, c2) = send(&r.app, "GET", &format!("/api/plans/{id}/check?night=2026-06-21"), None, Value::Null).await;
        assert_eq!(c2["night"], json!("2026-06-21"));
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_plan_that_is_running_is_written_only_by_its_run() {
        let r = rig("running");
        let (_, _, v) = send(&r.app, "POST", "/api/plans", None, json!({ "name": "Night" })).await;
        let id = v["id"].as_str().unwrap().to_string();
        r.plans.set_running(&id, "run_A").unwrap();
        assert!(matches!(r.plans.set_running(&id, "run_B"), Err(StoreError::Running(x)) if x == "run_A"), "one run a plan");
        let (_, _, l) = send(&r.app, "GET", "/api/plans", None, Value::Null).await;
        assert_eq!(l["plans"][0]["running_run_id"], json!("run_A"), "{l}");
        let (s, _, v) = send(&r.app, "PUT", &format!("/api/plans/{id}"), Some("1"), json!({ "name": "Other", "form": {} })).await;
        assert_eq!((s, v["running_run_id"].clone(), v["key"].clone()), (StatusCode::CONFLICT, json!("run_A"), json!("error.plan.running")), "{v}");
        let (s, _, v) = send(&r.app, "POST", &format!("/api/plans/{id}/targets"), Some("1"), json!({ "object_id": "dso:NGC 224" })).await;
        assert_eq!((s, v["running_run_id"].clone()), (StatusCode::CONFLICT, json!("run_A")), "{v}");
        let (s, _, _) = send(&r.app, "DELETE", &format!("/api/plans/{id}"), Some("1"), Value::Null).await;
        assert_eq!(s, StatusCode::CONFLICT);
        // reads are free, and the run itself may write
        let (s, ..) = send(&r.app, "GET", &format!("/api/plans/{id}/check"), None, Value::Null).await;
        assert_eq!(s, StatusCode::OK);
        let cur = r.plans.get(&id).unwrap();
        assert!(matches!(r.plans.replace_by_run(&id, "run_B", "x", None, cur.form.clone(), Default::default(), Some(1)), Err(StoreError::Running(_))), "another run is no writer");
        let d = r.plans.replace_by_run(&id, "run_A", "From the run", None, cur.form.clone(), Default::default(), Some(1)).unwrap();
        assert_eq!((d.rev, d.name.as_str()), (2, "From the run"));
        r.plans.clear_running(&id, "run_B");
        assert_eq!(r.plans.running_run(&id).as_deref(), Some("run_A"), "only the run that set it clears it");
        r.plans.clear_running(&id, "run_A");
        let (s, ..) = send(&r.app, "PUT", &format!("/api/plans/{id}"), Some("2"), json!({ "name": "Other", "form": {} })).await;
        assert_eq!(s, StatusCode::OK);
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_plan_is_made_from_a_list_a_copy_and_the_old_setting_and_a_user_object_is_a_target() {
        let r = rig("from");
        let (_, _, l) = send(&r.app, "POST", "/api/sky/lists", None, json!({ "name": "Autumn", "items": [ { "ref": "dso:NGC 224", "note": "first" }, { "ref": "body:Moon" }, { "ref": "dso:NGC 99999" } ] })).await;
        // a list is not linked: the plan is a copy; what does not resolve is listed and left out
        let (s, _, v) = send(&r.app, "POST", "/api/plans", None, json!({ "from_list": l["id"] })).await;
        assert_eq!(s, StatusCode::CREATED, "{v}");
        assert_eq!((v["name"].clone(), v["form"]["targets"].as_array().unwrap().len(), v["form"]["targets"][0]["note"].clone()), (json!("Autumn"), 1, json!("first")), "{v}");
        let keys: Vec<(String, String)> = v["left_out"].as_array().unwrap().iter().map(|x| (x["ref"].as_str().unwrap().to_string(), x["key"].as_str().unwrap().to_string())).collect();
        assert_eq!(keys, [("body:Moon".to_string(), "error.plan.body_target".to_string()), ("dso:NGC 99999".to_string(), "error.sky.no_such_object".to_string())]);
        let (s, _, v2) = send(&r.app, "POST", "/api/plans", None, json!({ "from_plan": v["id"], "name": "Copy" })).await;
        assert_eq!((s, v2["form"]["targets"][0]["id"] != v["form"]["targets"][0]["id"]), (StatusCode::CREATED, true), "a copy has its own ids");
        let (s, _, v3) = send(&r.app, "POST", "/api/plans", None, json!({ "from_list": l["id"], "from_plan": v["id"], "name": "x" })).await;
        assert_eq!((s, v3["key"].clone()), (StatusCode::BAD_REQUEST, json!("error.plan.one_source")));
        let (s, _, v) = send(&r.app, "POST", "/api/plans", None, json!({ "name": "Plan 1", "from_device_plan": { "frames": 40, "filter": "Ha", "extra": [ { "filter": "OIII", "frames": 20, "seconds": 300 } ], "rounds": 2, "then": "home", "flipMin": 7, "recent": { "id": "dso:NGC 224" } } })).await;
        assert_eq!((s, v["form"]["targets"].clone(), v["form"]["defaults"]["blocks"].as_array().unwrap().len(), v["form"]["end"]["then"].clone()), (StatusCode::CREATED, json!([]), 2, json!("home")), "no target comes from the old setting: {v}");
        // a person's own object is a target (R1: the position is the stored one)
        let (_, _, o) = send(&r.app, "POST", "/api/sky/user-objects", Some("0"), json!({ "name": "SN field", "ra_deg": 49.5, "dec_deg": 18.0 })).await;
        let uid = o["object"]["id"].as_str().unwrap().to_string();
        let (s, _, p) = send(&r.app, "POST", &format!("/api/plans/{}/targets", v["id"].as_str().unwrap()), Some("1"), json!({ "object_id": uid })).await;
        assert_eq!((s, p["form"]["targets"][0]["object"]["name"].clone(), p["form"]["targets"][0]["object"]["ra_deg"].clone()), (StatusCode::OK, json!("SN field"), json!(49.5)), "{p}");
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn export_and_import_round_trip_a_plan_and_a_list_of_its_targets() {
        let r = rig("export");
        let (_, _, p) = send(&r.app, "POST", "/api/plans", None, json!({ "name": "Out" })).await;
        let id = p["id"].as_str().unwrap().to_string();
        let (_, _, p) = send(&r.app, "POST", &format!("/api/plans/{id}/targets"), Some("1"), json!({ "object_id": "dso:NGC 224" })).await;
        let (s, h, text) = {
            let (s, h, _, t) = call(&r.app, "GET", &format!("/api/plans/{id}/export"), None, vec![]).await;
            (s, h, t)
        };
        assert_eq!(s, StatusCode::OK);
        assert!(h["content-disposition"].to_str().unwrap().contains(&format!("skyctl-plan-{}", &id[..8])) && !h["content-disposition"].to_str().unwrap().contains("Out"));
        // the same plan back in as a new one (dry run first)
        let (s, _, v, _) = call(&r.app, "POST", "/api/plans/import?dry_run=true", None, text.clone().into_bytes()).await;
        assert_eq!((s, v["dry_run"].clone(), v["targets"].clone()), (StatusCode::OK, json!(true), json!(1)), "{v}");
        let (_, _, l) = send(&r.app, "GET", "/api/plans", None, Value::Null).await;
        assert_eq!(l["plans"].as_array().unwrap().len(), 1, "a dry run saves nothing");
        let mut tampered: Value = serde_json::from_str(&text).unwrap();
        tampered["form"]["targets"][0]["object"]["name"] = json!("Spoofed");
        tampered["form"]["targets"][0]["object"]["ra_deg"] = json!(1.0);
        tampered["allow_below_horizon"] = json!(true);
        tampered["name"] = json!("Copy\u{202e}");
        let mut extra_target = tampered["form"]["targets"][0].clone();
        extra_target["object"]["id"] = json!("dso:NGC 99999");
        tampered["form"]["targets"].as_array_mut().unwrap().push(extra_target);
        let (s, _, v, _) = call(&r.app, "POST", "/api/plans/import", None, tampered.to_string().into_bytes()).await;
        assert_eq!((s, v["name"].clone(), v["dropped"].clone(), v["skipped"][0]["ref"].clone()), (StatusCode::CREATED, json!("Copy"), json!(1), json!("dso:NGC 99999")), "{v}");
        assert!(v["id"] != json!(id) && v["form"]["targets"][0]["id"] != p["form"]["targets"][0]["id"], "new ids");
        assert!(v["form"]["targets"][0]["object"]["name"] != json!("Spoofed"));
        for (bad, key) in [(b"not json".to_vec(), "error.plan.import_bad"), (br#"{"schema_version":1}"#.to_vec(), "error.plan.import_bad"), (br#"{"schema_version":2,"kind":"skyctl.sequence"}"#.to_vec(), "error.plan.import_newer")] {
            let (s, _, v, _) = call(&r.app, "POST", "/api/plans/import", None, bad).await;
            assert_eq!((s, v["key"].clone()), (StatusCode::BAD_REQUEST, json!(key)));
        }
        // the targets as a list: the list formats, references and notes only
        let (s, _, _, csv) = call(&r.app, "GET", &format!("/api/plans/{id}/export?as=list&format=csv"), None, vec![]).await;
        assert!(s == StatusCode::OK && csv.starts_with("name,ra_deg,dec_deg,type,magnitude,note,id\r\n") && csv.contains("dso:NGC 224"), "{csv}");
        let (_, _, j, _) = call(&r.app, "GET", &format!("/api/plans/{id}/export?as=list&format=json"), None, vec![]).await;
        assert_eq!((j["format"].clone(), j["items"][0]["ref"].clone()), (json!("skyctl-list"), json!("dso:NGC 224")), "{j}");
        let (s, _, _) = send(&r.app, "GET", &format!("/api/plans/{id}/export?format=xml"), None, Value::Null).await;
        assert_eq!(s, StatusCode::BAD_REQUEST);
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    /// Every file on the capture drive (logs, snapshots, the session log), as text.
    fn drive_text(dir: &std::path::Path) -> String {
        let mut out = String::new();
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                out.push_str(&drive_text(&p));
            } else if let Ok(b) = std::fs::read(&p) {
                out.push_str(&String::from_utf8_lossy(&b));
            }
        }
        out
    }

    /// An observation list and a person's own objects are personal data: none of their names or notes is in what the debugging routes answer or
    /// in anything written on the capture drive.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn the_debug_snapshot_holds_no_list_or_object() {
        let r = rig("private");
        let (s, _, o) = send(&r.app, "POST", "/api/sky/user-objects", Some("0"), json!({ "name": "Zqxname field", "ra_deg": 49.5, "dec_deg": 18.0, "note": "Zqxnote1" })).await;
        assert_eq!(s, StatusCode::CREATED, "{o}");
        let (s, _, l) = send(&r.app, "POST", "/api/sky/lists", None, json!({ "name": "Zqxlist", "items": [ { "ref": "dso:NGC 224", "note": "Zqxnote2" }, { "ref": o["object"]["id"] } ] })).await;
        assert_eq!(s, StatusCode::CREATED, "{l}");
        let (s, ..) = send(&r.app, "POST", "/api/debug/snapshot", None, Value::Null).await;
        assert!(s.is_success() || s == StatusCode::CONFLICT || s.is_client_error(), "{s}");
        let mut seen = String::new();
        for (m, p) in [("GET", "/api/status"), ("GET", "/api/debug/state"), ("GET", "/api/debug/events?since=0"), ("GET", "/api/events?since=0")] {
            let (_, _, _, t) = call(&r.app, m, p, None, vec![]).await;
            seen.push_str(&t);
        }
        seen.push_str(&drive_text(&r.dir.join("data")));
        assert!(!seen.contains("Zqx"), "a list or object reached a debugging answer or the drive");
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    /// No export holds the site or a value worked out from it: the place is set to unusual digits and every format is searched for them.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn no_export_format_contains_the_site() {
        let r = rig("nosite");
        r.h.call(crate::engine::Command::SetSite { latitude: 47.913579, longitude: 8.246813 }).await.unwrap();
        let (_, _, o) = send(&r.app, "POST", "/api/sky/user-objects", Some("0"), json!({ "name": "Own", "ra_deg": 49.5, "dec_deg": 18.0 })).await;
        let (_, _, l) = send(&r.app, "POST", "/api/sky/lists", None, json!({ "name": "L", "items": [ { "ref": "dso:NGC 224" }, { "ref": o["object"]["id"] } ] })).await;
        let lid = l["id"].as_str().unwrap().to_string();
        let night = (chrono::Local::now() + chrono::Duration::days(1)).format("%Y-%m-%d").to_string();
        let (_, _, p) = send(&r.app, "POST", "/api/plans", None, json!({ "name": "P", "night": night })).await;
        let pid = p["id"].as_str().unwrap().to_string();
        let (s, _, _) = send(&r.app, "POST", &format!("/api/plans/{pid}/targets"), Some("1"), json!({ "object_id": "dso:NGC 224" })).await;
        assert_eq!(s, StatusCode::OK);
        // the box knows its place before anything is exported (the plan's check works it out)
        let t0 = std::time::Instant::now();
        loop {
            let (_, _, c) = send(&r.app, "GET", &format!("/api/plans/{pid}/check"), None, Value::Null).await;
            if c["sky_checked"] == json!(true) {
                break;
            }
            assert!(t0.elapsed().as_secs_f64() < 30.0 * crate::engine::test_slack(), "never checked: {c}");
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        let digits = ["47.913", "913579", "8.2468", "246813"];
        for uri in [
            format!("/api/sky/lists/{lid}/export?format=csv"),
            format!("/api/sky/lists/{lid}/export?format=json"),
            format!("/api/plans/{pid}/export"),
            format!("/api/plans/{pid}/export?as=list&format=csv"),
            format!("/api/plans/{pid}/export?as=list&format=json"),
        ] {
            let (s, _, _, text) = call(&r.app, "GET", &uri, None, vec![]).await;
            assert_eq!(s, StatusCode::OK, "{uri}");
            for d in digits {
                assert!(!text.contains(d), "{uri} holds {d}: {text}");
            }
            for word in ["\"rise", "\"transit", "\"set\"", "\"alt_deg\"", "best_time", "\"site", "latitude", "longitude"] {
                assert!(!text.contains(word), "{uri} holds {word}: {text}");
            }
        }
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_plan_id_that_is_not_a_uuid_is_a_404_and_touches_no_file() {
        let r = rig("paths");
        send(&r.app, "POST", "/api/plans", None, json!({ "name": "one" })).await;
        let list = |d: &std::path::Path| {
            let mut v: Vec<String> = std::fs::read_dir(d).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
            v.sort();
            v
        };
        let before = list(&r.dir.join("state").join("plans"));
        for bad in ["..%2F..%2Fcfg.json", "not-a-uuid", "5b0c1111-2222-4333-8444-55556666777", "%2e%2e", "5b0c1111-2222-4333-8444-555566667777%2f..", "%00"] {
            for (m, suffix, b) in [("GET", "", Value::Null), ("PUT", "", json!({ "name": "x", "form": {} })), ("DELETE", "", Value::Null), ("GET", "/check", Value::Null), ("GET", "/export", Value::Null), ("POST", "/targets", json!({ "object_id": "dso:NGC 224" }))] {
                let (s, _, _) = send(&r.app, m, &format!("/api/plans/{bad}{suffix}"), Some("1"), b).await;
                assert!(s == StatusCode::NOT_FOUND || s == StatusCode::BAD_REQUEST || s == StatusCode::METHOD_NOT_ALLOWED, "{m} {bad}{suffix}: {s}");
            }
        }
        assert_eq!(list(&r.dir.join("state").join("plans")), before, "no file was touched");
        // a GET never reads the disk: remove the file and the plan is still served from memory
        let _ = std::fs::remove_dir_all(&r.dir);
    }
}
