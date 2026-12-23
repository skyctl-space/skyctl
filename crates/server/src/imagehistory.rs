//! Image history (`ds.image_history`): what every frame of a run says about itself, one record per frame the run journal counted: the stars'
//! half-flux radius and their count, the exposure, the sensor's temperature and the time, read from the frame's own FITS file and measured with
//! [`crate::starhfr`]. `GET /api/run/:id/frames`.
//!
//! The records are made when they are asked for, a few at a time on a blocking thread (the engine is never involved), and kept as lines of
//! `frames.jsonl` in the run's folder, so a frame is measured once and a restart keeps them. A frame whose file cannot be read yet is left out
//! and counted in `pending`; the page asks again. Nothing here moves a device. The guide error (`guide_rms_arcsec`) is the star guider's rolling RMS
//! when the step that took the frame ended, stamped on the journal line; `null` when unguided. A hand run (`status.hand_run`, "Start N frames") is a run with a journal too.
//!
//! **Left out** (slice D2 of `docs/project/deep-sky/visual/build-plan.md`): a frame that reads much worse than the frames before it (a cloud?) carries
//! `left_out: {reason}`. It is a mark for the screen and for choosing frames, worked out again at every request: **no file is moved, renamed or deleted**,
//! and the run's counts are not changed. **Put back** (`POST /api/run/:id/frames/keep`) is remembered in `kept.json` in the run's folder.

use crate::api::{error_body, AppState};
use crate::runstore::{read_journal_on, RunStore};
use axum::extract::{Path as AxPath, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeSet;
use std::io::Write;
use std::path::Path;

const CACHE: &str = "frames.jsonl";
/// Frames measured by one request: a star measure of a big frame takes a second or two, and a request must answer.
const PER_REQUEST: usize = 6;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Record {
    /// The frame's place in the run, from 1 (the order the journal counted them): what `frames/:n/thumb.jpg` takes. Not stored.
    #[serde(default, skip_deserializing)]
    pub n: u32,
    /// The frame's file, relative to the capture folder (what the journal says).
    pub file: String,
    pub node: String,
    pub filter: String,
    /// `DATE-OBS`, UTC, as the file has it.
    pub t: Option<String>,
    pub exposure_s: Option<f64>,
    pub temp_c: Option<f64>,
    /// None: no stars were found (a cloud, a closed cover, a stretch of frames with only clipped stars).
    pub hfr_px: Option<f64>,
    pub fwhm_px: Option<f64>,
    pub stars: u32,
    /// The star guider's rolling RMS when the step that took the frame ended (the journal's `guide_rms_arcsec`); None: unguided, or not known.
    pub guide_rms_arcsec: Option<f64>,
    /// Null: kept. Worked out from the records at each request, never stored.
    #[serde(default, skip_deserializing)]
    pub left_out: Option<LeftOut>,
    /// The person put it back: it is never marked again (until they leave it to the judgement again).
    #[serde(default, skip_deserializing)]
    pub put_back: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LeftOut {
    /// `no_stars`, `few_stars` or `large_stars`.
    pub reason: &'static str,
}

/// A frame is compared with the last kept frames of its kind, this many at most...
const BASELINE: usize = 10;
/// ...and only once there are this many (one measurement is never acted on).
const BASELINE_MIN: usize = 3;

fn median(mut v: Vec<f64>) -> Option<f64> {
    if v.is_empty() { return None }
    v.sort_by(f64::total_cmp);
    Some((v[(v.len() - 1) / 2] + v[v.len() / 2]) / 2.0)
}

fn reason(r: &Record, before: &[(u32, Option<f64>)]) -> Option<&'static str> {
    if before.len() < BASELINE_MIN { return None }
    let stars = median(before.iter().map(|b| f64::from(b.0)).collect())?;
    let hfr = median(before.iter().filter_map(|b| b.1).collect());
    let n = f64::from(r.stars);
    if r.stars == 0 && stars >= 5.0 { return Some("no_stars") }
    if stars >= 10.0 && n < 0.5 * stars { return Some("few_stars") }
    match (r.hfr_px, hfr) {
        (Some(h), Some(m)) if h > 1.4 * m => Some("large_stars"),
        _ => None,
    }
}

/// Marks the frames (in the order taken). The frames of one step, filter and exposure are compared among themselves; a frame that was left out is not
/// part of what the next ones are compared with, a frame that was put back is.
pub fn judge(records: &mut [Record], kept: &BTreeSet<String>) {
    let mut seen: std::collections::BTreeMap<(String, String, String), Vec<(u32, Option<f64>)>> = Default::default();
    for r in records {
        let before = seen.entry((r.node.clone(), r.filter.clone(), format!("{:?}", r.exposure_s))).or_default();
        r.put_back = kept.contains(&r.file);
        r.left_out = if r.put_back { None } else { reason(r, before).map(|reason| LeftOut { reason }) };
        if r.left_out.is_none() {
            before.push((r.stars, r.hfr_px));
            if before.len() > BASELINE { before.remove(0); }
        }
    }
}

const KEPT: &str = "kept.json";

fn read_kept(run_dir: &Path) -> BTreeSet<String> {
    std::fs::read(run_dir.join(KEPT)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Puts a frame back (`keep`) or leaves it to the judgement again. Only the run's own list changes; the frame's file is not touched.
pub fn set_kept(run_dir: &Path, file: &str, keep: bool) -> std::io::Result<()> {
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let mut kept = read_kept(run_dir);
    let changed = if keep { kept.insert(file.to_string()) } else { kept.remove(file) };
    if !changed { return Ok(()) }
    let bytes = serde_json::to_vec(&kept).map_err(std::io::Error::other)?;
    skyctl_core::durable::write_atomic(&run_dir.join(KEPT), &[&bytes], skyctl_core::durable::Sync::Full)
}

fn num(cards: &[(String, String)], key: &str) -> Option<f64> {
    cards.iter().find(|c| c.0 == key).and_then(|c| c.1.trim().parse::<f64>().ok()).filter(|v| v.is_finite())
}

/// Measures one frame file. `Err` when the file is not (yet) a readable FITS.
pub fn measure_file(path: &Path, rel: &str, node: &str, filter: &str) -> Result<Record, String> {
    let (w, h, px, cards) = skyctl_stack::fits::read_with_cards(path)?;
    let bayer = cards.iter().any(|c| c.0 == "BAYERPAT");
    let (px, w, h, k) = if bayer { let (p, bw, bh) = crate::starhfr::bin2(&px, w, h); (p, bw, bh, 2.0) } else { (px, w, h, 1.0) };
    let r2 = |v: f64| (v * 100.0).round() / 100.0;
    let (hfr, _clipped) = crate::starhfr::survey(&px, w, h, None);
    Ok(Record {
        n: 0,
        file: rel.to_string(),
        node: node.to_string(),
        filter: filter.to_string(),
        t: cards.iter().find(|c| c.0 == "DATE-OBS").map(|c| c.1.clone()),
        exposure_s: num(&cards, "EXPTIME"),
        temp_c: num(&cards, "CCD-TEMP"),
        hfr_px: hfr.as_ref().map(|r| r2(r.hfr_px * k)),
        fwhm_px: hfr.as_ref().map(|r| r2(r.fwhm_px * k)),
        stars: hfr.map_or(0, |r| r.stars as u32),
        guide_rms_arcsec: None,
        left_out: None,
        put_back: false,
    })
}

fn read_cache(path: &Path) -> Vec<Record> {
    std::fs::read_to_string(path).map(|t| t.lines().filter_map(|l| serde_json::from_str(l).ok()).collect()).unwrap_or_default()
}

/// What the run's journal counted, in order: `(file, node, filter, guide rms)`.
pub(crate) fn counted(entries: &[crate::runstore::Entry]) -> Vec<(String, String, String, Option<f64>)> {
    let mut seen = BTreeSet::new();
    entries
        .iter()
        .filter(|e| e.k == "frame_accepted")
        .filter_map(|e| Some((e.text("file")?.to_string(), e.text("node").unwrap_or("").to_string(), e.text("filter").unwrap_or("").to_string(), e.fields.get("guide_rms_arcsec").and_then(|v| v.as_f64()))))
        .filter(|f| seen.insert(f.0.clone()))
        .collect()
}

/// The records of a run: the cached ones, and up to `limit` more measured now. Returns them in the journal's order and how many are still to do.
pub fn history(run_dir: &Path, data_dir: &Path, entries: &[crate::runstore::Entry], limit: usize) -> (Vec<Record>, usize) {
    let cache_path = run_dir.join(CACHE);
    let cached = read_cache(&cache_path);
    let have: BTreeSet<&str> = cached.iter().map(|r| r.file.as_str()).collect();
    let todo: Vec<(String, String, String, Option<f64>)> = counted(entries).into_iter().filter(|f| !have.contains(f.0.as_str())).collect();
    let mut fresh: Vec<Record> = Vec::new();
    for (file, node, filter, rms) in todo.iter().take(limit) {
        if let Ok(mut r) = measure_file(&data_dir.join(file), file, node, filter) { r.guide_rms_arcsec = *rms; fresh.push(r) }
    }
    if !fresh.is_empty() {
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&cache_path) {
            for r in &fresh {
                if let Ok(l) = serde_json::to_string(r) { let _ = writeln!(f, "{l}"); }
            }
        }
    }
    let pending = todo.len() - fresh.len();
    let mut all = cached;
    all.extend(fresh);
    // two readers at once (two pages) both measure a new frame and both append it: a frame is listed once, whatever the cache holds
    let mut once = BTreeSet::new();
    all.retain(|r| once.insert(r.file.clone()));
    let order: Vec<String> = counted(entries).into_iter().map(|f| f.0).collect();
    all.sort_by_key(|r| order.iter().position(|o| *o == r.file).unwrap_or(usize::MAX));
    for r in &mut all { r.n = order.iter().position(|o| *o == r.file).map_or(0, |p| p as u32 + 1) }
    judge(&mut all, &read_kept(run_dir));
    (all, pending)
}

/// The records already measured of a run, judged as `history` judges them. Measures nothing.
pub(crate) fn judged_cache(run_dir: &Path, entries: &[crate::runstore::Entry]) -> Vec<Record> {
    let mut all = read_cache(&run_dir.join(CACHE));
    let mut once = BTreeSet::new();
    all.retain(|r| once.insert(r.file.clone()));
    let order: Vec<String> = counted(entries).into_iter().map(|f| f.0).collect();
    all.sort_by_key(|r| order.iter().position(|o| *o == r.file).unwrap_or(usize::MAX));
    judge(&mut all, &read_kept(run_dir));
    all
}

/// The run `active` means: the plan run on the status, else the last hand run.
pub fn active_run_id(plan: Option<String>, hand: Option<String>) -> Option<String> { plan.or(hand) }

type Found = (String, RunStore, std::path::PathBuf, Vec<crate::runstore::Entry>);

/// The run an id means (`active` is the run that is on or waits), with its journal. `Err` is the 404 to answer.
fn find_run(st: &AppState, id: String) -> Result<Found, Response> {
    let no_run = || (StatusCode::NOT_FOUND, Json(error_body(&crate::msg::keyed("error.run.no_such_run", &[])))).into_response();
    let Some(dirs) = st.opts.night.runs.lock().unwrap_or_else(|e| e.into_inner()).clone() else { return Err(no_run()) };
    let id = if id == "active" {
        // the runners' own state (the engine's status does not carry it: `night::stamp` adds it on the way out)
        let n = &st.opts.night;
        let plan = n.exec.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|p| p.run_id.clone());
        let hand = n.hand_run.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|h| h.run_id.clone());
        active_run_id(plan, hand)
    } else { Some(id) };
    let Some(id) = id.filter(|i| crate::runstore::valid_run_id(i)) else { return Err(no_run()) };
    let store = RunStore::in_state_dir(&dirs.state_dir);
    if !store.journal_path(&id).is_file() { return Err(no_run()) }
    let Ok(read) = read_journal_on(store.fs().as_ref(), &store.journal_path(&id)) else { return Err(no_run()) };
    Ok((id, store, dirs.data_dir.clone(), read.entries))
}

/// The records as the route answers them, each with `size`: the file's bytes as the journal counted them.
fn with_sizes(frames: &[Record], entries: &[crate::runstore::Entry]) -> Vec<serde_json::Value> {
    let sizes: std::collections::HashMap<&str, u64> = entries.iter().filter(|e| e.k == "frame_accepted").filter_map(|e| Some((e.text("file")?, e.fields.get("size")?.as_u64()?))).collect();
    frames.iter().filter_map(|r| {
        let mut v = serde_json::to_value(r).ok()?;
        v["size"] = json!(sizes.get(r.file.as_str()));
        Some(v)
    }).collect()
}

/// The run's targets: which object each target node points at (a record's `node` begins with the target node's id).
fn targets_of(doc: Option<crate::rundoc::Document>) -> Vec<serde_json::Value> {
    let Some(doc) = doc else { return vec![] };
    doc.targets.iter().map(|t| {
        let object = t.fields.get("object");
        let mut v = json!({ "id": t.id, "object_id": object.and_then(|o| o.get("id")), "name": object.and_then(|o| o.get("name")) });
        if let Some(p) = t.fields.get("panel") {
            v["panel"] = p.clone();
        }
        v
    }).collect()
}

/// `GET /api/run/:id/frames` (tag `read`): one record per frame of the run. Reads the frames' files; moves nothing.
pub async fn get(State(st): State<AppState>, AxPath(id): AxPath<String>) -> Response {
    let (id, store, data, entries) = match find_run(&st, id) { Ok(f) => f, Err(r) => return r };
    let run_dir = store.run_dir(&id);
    let targets = targets_of(store.document(&id));
    match tokio::task::spawn_blocking(move || { let (frames, pending) = history(&run_dir, &data, &entries, PER_REQUEST); (with_sizes(&frames, &entries), pending) }).await {
        Ok((mut frames, pending)) => {
            // a frame of a mosaic panel says which one
            for f in &mut frames {
                let of = f["node"].as_str().and_then(|n| n.split('.').next()).map(str::to_string);
                if let Some(p) = of.and_then(|id| targets.iter().find(|t| t["id"] == json!(id))).and_then(|t| t.get("panel")) {
                    (f["panel_id"], f["panel"]) = (p["id"].clone(), p["label"].clone());
                }
            }
            Json(json!({ "run_id": id, "targets": targets, "frames": frames, "pending": pending })).into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(error_body(&e.to_string()))).into_response(),
    }
}

#[derive(Deserialize)]
pub struct Keep {
    file: String,
    #[serde(default = "yes")]
    keep: bool,
}

fn yes() -> bool { true }

#[derive(Deserialize)]
pub struct Size {
    #[serde(default)]
    size: String,
}

/// How long a request waits for its picture before it says "later".
const THUMB_WAIT: std::time::Duration = std::time::Duration::from_secs(20);

fn later() -> Response {
    (StatusCode::SERVICE_UNAVAILABLE, [(axum::http::header::RETRY_AFTER, "10")], Json(error_body("the picture is not made yet: try again later"))).into_response()
}

/// `GET /api/run/:id/frames/:n/thumb.jpg` (tag `read`): the small picture of the run's `n`th frame, made now if there is none (never during a
/// high-rate recording). Reads the frame; writes only the picture beside it.
pub async fn thumb(State(st): State<AppState>, AxPath((id, n)): AxPath<(String, u32)>, Query(q): Query<Size>) -> Response {
    let width = if q.size == "large" { crate::thumbs::LARGE } else { crate::thumbs::WIDTH };
    let (_, _, data, entries) = match find_run(&st, id) { Ok(f) => f, Err(r) => return r };
    let none = || (StatusCode::NOT_FOUND, Json(error_body("the run has no picture for that frame"))).into_response();
    let Some(frame) = (n as usize).checked_sub(1).and_then(|i| counted(&entries).into_iter().nth(i)).and_then(|f| crate::thumbs::frame_path(&data, &f.0)) else { return none() };
    let out = crate::thumbs::path_at(&frame, width);
    if !out.is_file() {
        if !frame.is_file() { return none() }
        if crate::thumbs::high_rate(&st.engine.status.borrow()) { return later() }
        let Some(rx) = crate::thumbs::request(frame, width) else { return later() };
        match tokio::time::timeout(THUMB_WAIT, rx).await {
            Ok(Ok(Ok(()))) => {}
            Ok(Ok(Err(_))) => return none(),
            _ => return later(),
        }
    }
    match tokio::fs::read(&out).await {
        Ok(jpg) => ([(axum::http::header::CONTENT_TYPE, "image/jpeg"), (axum::http::header::CACHE_CONTROL, "private, max-age=3600")], jpg).into_response(),
        Err(_) => none(),
    }
}

/// `POST /api/run/:id/frames/keep` (tag `session`): put a left-out frame back. Only a frame the run's journal counted; no file is touched.
pub async fn keep(State(st): State<AppState>, AxPath(id): AxPath<String>, Json(b): Json<Keep>) -> Response {
    let (id, store, _, entries) = match find_run(&st, id) { Ok(f) => f, Err(r) => return r };
    if !counted(&entries).iter().any(|f| f.0 == b.file) {
        return (StatusCode::NOT_FOUND, Json(error_body("the run has no such frame"))).into_response();
    }
    let run_dir = store.run_dir(&id);
    let (file, put_back) = (b.file.clone(), b.keep);
    match tokio::task::spawn_blocking(move || set_kept(&run_dir, &file, put_back)).await {
        Ok(Ok(())) => Json(json!({ "run_id": id, "file": b.file, "put_back": b.keep })).into_response(),
        Ok(Err(e)) => (StatusCode::INTERNAL_SERVER_ERROR, Json(error_body(&e.to_string()))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(error_body(&e.to_string()))).into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runstore::Entry;
    use serde_json::{Map, Value};

    fn dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("skyctl-imghist-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn write_frame(path: &Path, defocus: f64, temp: f64) {
        let f = skyctl_camera::simulator::star_field_frame(defocus);
        let (w, h) = (f.width as usize, f.height as usize);
        let px: Vec<f32> = (0..w * h).map(|i| u16::from_le_bytes([f.data[2 * i], f.data[2 * i + 1]]) as f32).collect();
        let extra = vec![
            ("DATE-OBS".to_string(), "'2026-12-20T22:00:00'".to_string(), String::new()),
            ("EXPTIME".to_string(), "30.0".to_string(), String::new()),
            ("CCD-TEMP".to_string(), format!("{temp}"), String::new()),
        ];
        skyctl_stack::fits::write(path, w, h, &px, false, &extra).unwrap();
    }

    fn line(n: u64, file: &str) -> Entry {
        let mut fields = Map::new();
        fields.insert("node".into(), Value::from("t1.b1.expose"));
        fields.insert("filter".into(), Value::from("L"));
        fields.insert("file".into(), Value::from(file));
        Entry { n, t: "2026-12-20T22:00:00Z".into(), k: "frame_accepted".into(), fields }
    }

    #[test]
    fn active_is_the_plan_run_else_the_hand_run() {
        assert_eq!(active_run_id(Some("p".into()), Some("h".into())).as_deref(), Some("p"));
        assert_eq!(active_run_id(None, Some("h".into())).as_deref(), Some("h"));
        assert_eq!(active_run_id(None, None), None);
    }

    #[test]
    fn a_frame_the_cache_holds_twice_is_listed_once() {
        let d = dir("twice");
        write_frame(&d.join("a.fits"), 0.0, -10.0);
        let one = serde_json::to_string(&measure_file(&d.join("a.fits"), "a.fits", "n", "L").unwrap()).unwrap();
        std::fs::write(d.join(CACHE), format!("{one}\n{one}\n")).unwrap();
        let (all, pending) = history(&d, &d, &[line(1, "a.fits")], 8);
        assert_eq!((all.len(), pending), (1, 0));
    }

    #[test]
    fn a_frame_gives_its_radius_stars_exposure_temperature_and_time() {
        let d = dir("one");
        write_frame(&d.join("a.fits"), 0.0, -10.0);
        let r = measure_file(&d.join("a.fits"), "a.fits", "n", "L").unwrap();
        assert!(r.stars >= 4, "{r:?}");
        assert!((1.5..3.5).contains(&r.hfr_px.unwrap()), "{r:?}");
        assert_eq!((r.exposure_s, r.temp_c, r.t.as_deref()), (Some(30.0), Some(-10.0), Some("2026-12-20T22:00:00")));
    }

    #[test]
    fn a_defocused_frame_reads_larger_and_the_history_keeps_the_journals_order() {
        let d = dir("two");
        write_frame(&d.join("1.fits"), 0.0, -10.0);
        write_frame(&d.join("2.fits"), 80.0, -9.5);
        let entries = vec![line(1, "1.fits"), line(2, "2.fits"), line(3, "1.fits")];
        let (all, pending) = history(&d, &d, &entries, 10);
        assert_eq!(pending, 0);
        assert_eq!(all.iter().map(|r| r.file.as_str()).collect::<Vec<_>>(), ["1.fits", "2.fits"]);
        assert!(all[1].hfr_px.unwrap_or(99.0) > all[0].hfr_px.unwrap(), "{all:?}");
    }

    #[test]
    fn a_guided_frame_carries_its_guide_rms_and_an_unguided_one_none() {
        let d = dir("guide");
        write_frame(&d.join("g.fits"), 0.0, -10.0);
        write_frame(&d.join("u.fits"), 0.0, -10.0);
        let mut g = line(1, "g.fits");
        g.fields.insert("guide_rms_arcsec".into(), Value::from(0.83));
        let (all, _) = history(&d, &d, &[g, line(2, "u.fits")], 10);
        assert_eq!((all[0].guide_rms_arcsec, all[1].guide_rms_arcsec), (Some(0.83), None));
    }

    #[test]
    fn a_frame_is_measured_once_and_a_bounded_number_at_a_time() {
        let d = dir("three");
        for i in 1..=3 { write_frame(&d.join(format!("{i}.fits")), 0.0, -10.0) }
        let entries = vec![line(1, "1.fits"), line(2, "2.fits"), line(3, "3.fits"), line(4, "missing.fits")];
        let (a, pending) = history(&d, &d, &entries, 2);
        assert_eq!((a.len(), pending), (2, 2));
        // the cache holds the first two; the file that is not there stays pending
        std::fs::remove_file(d.join("1.fits")).unwrap();
        let (b, pending) = history(&d, &d, &entries, 10);
        assert_eq!((b.len(), pending), (3, 1));
        assert_eq!(b[0].file, "1.fits");
    }

    fn rec(file: &str, stars: u32, hfr: Option<f64>) -> Record {
        Record { n: 0, file: file.into(), node: "n".into(), filter: "Ha".into(), t: None, exposure_s: Some(120.0), temp_c: None, hfr_px: hfr, fwhm_px: None, stars, guide_rms_arcsec: None, left_out: None, put_back: false }
    }

    fn marks(r: &[Record]) -> Vec<Option<&str>> { r.iter().map(|r| r.left_out.as_ref().map(|l| l.reason)).collect() }

    #[test]
    fn a_frame_far_worse_than_the_frames_before_it_is_left_out_and_does_not_lower_the_bar() {
        let mut r = vec![rec("1", 100, Some(2.0)), rec("2", 2, Some(2.0)), rec("3", 104, Some(2.1)), rec("4", 96, Some(2.0)),
            rec("5", 30, Some(2.0)), rec("6", 0, None), rec("7", 40, Some(2.0)), rec("8", 99, Some(3.2)), rec("9", 98, Some(2.1))];
        judge(&mut r, &Default::default());
        // the second one has nothing to be compared with: one measurement is never acted on
        assert_eq!(marks(&r), [None, None, None, None, Some("few_stars"), Some("no_stars"), Some("few_stars"), Some("large_stars"), None]);
    }

    #[test]
    fn another_filter_or_exposure_is_compared_with_its_own_kind_and_a_frame_put_back_stays() {
        let mut r = vec![rec("1", 100, Some(2.0)), rec("2", 100, Some(2.0)), rec("3", 100, Some(2.0)), rec("4", 20, Some(2.0)), rec("o", 20, Some(2.0))];
        r[4].filter = "OIII".into();
        let kept: BTreeSet<String> = ["4".to_string()].into();
        judge(&mut r, &kept);
        assert_eq!(marks(&r), [None; 5]);
        assert!(r[3].put_back);
    }

    #[test]
    fn put_back_is_remembered_and_can_be_undone_and_no_frame_file_changes() {
        let d = dir("keep");
        for i in 1..=4 { write_frame(&d.join(format!("{i}.fits")), if i == 4 { 80.0 } else { 0.0 }, -10.0) }
        let before = std::fs::read(d.join("4.fits")).unwrap();
        let entries: Vec<Entry> = (1..=4).map(|i| line(i, &format!("{i}.fits"))).collect();
        let (all, _) = history(&d, &d, &entries, 10);
        assert!(all[3].left_out.is_some() && all[..3].iter().all(|r| r.left_out.is_none()), "{all:?}");
        set_kept(&d, "4.fits", true).unwrap();
        let (all, _) = history(&d, &d, &entries, 10);
        assert!(all[3].left_out.is_none() && all[3].put_back);
        set_kept(&d, "4.fits", false).unwrap();
        assert!(history(&d, &d, &entries, 10).0[3].left_out.is_some());
        assert_eq!(std::fs::read(d.join("4.fits")).unwrap(), before);
    }

    #[tokio::test]
    async fn the_thumbnail_route_serves_the_nth_counted_frame_and_nothing_else() {
        let d = dir("route");
        let (state_dir, data) = (d.join("state"), d.join("data"));
        std::fs::create_dir_all(data.join("t")).unwrap();
        write_frame(&data.join("t/a.fits"), 0.0, -10.0);
        let doc = crate::rundoc::Document::parse(br#"{"schema_version":1,"revision":1,"targets":[{"id":"t1","kind":"target","children":[{"id":"e1","kind":"expose"}]}]}"#).unwrap();
        let mut j = RunStore::in_state_dir(&state_dir).start("run_thumb", &doc, "2026-12-20T22:00:00Z", Default::default()).unwrap();
        for f in ["t/a.fits", "t/gone.fits"] {
            j.append("2026-12-20T22:00:00Z", "frame_accepted", line(1, f).fields, crate::runstore::Sync::Now).unwrap();
        }
        drop(j);
        let storage = std::sync::Arc::new(crate::storage::Storage::load(d.join("cfg.json"), data.clone()));
        let (engine, _t) = crate::engine::spawn(storage.clone(), Default::default(), Default::default());
        let st = AppState { engine, storage, stretch: Default::default(), demand: Default::default(), access: crate::access_http::Access::temp(), opts: Default::default() };
        st.opts.night.set_runs(state_dir, data.clone());
        let ask = |n: u32| thumb(State(st.clone()), AxPath(("run_thumb".to_string(), n)), Query(Size { size: String::new() }));
        let ok = ask(1).await;
        assert_eq!((ok.status(), ok.headers()["content-type"].to_str().unwrap()), (StatusCode::OK, "image/jpeg"));
        assert!(data.join("t/.thumbs/a.jpg").is_file());
        for n in [0, 2, 3] {
            assert_eq!(ask(n).await.status(), StatusCode::NOT_FOUND, "{n}");
        }
        let _ = std::fs::remove_dir_all(&d);
    }
}
