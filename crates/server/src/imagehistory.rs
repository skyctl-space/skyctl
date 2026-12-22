//! Image history (`ds.image_history`): what every frame of a run says about itself, one record per frame the run journal counted: the stars'
//! half-flux radius and their count, the exposure, the sensor's temperature and the time, read from the frame's own FITS file and measured with
//! [`crate::starhfr`]. `GET /api/run/:id/frames`.
//!
//! The records are made when they are asked for, a few at a time on a blocking thread (the engine is never involved), and kept as lines of
//! `frames.jsonl` in the run's folder, so a frame is measured once and a restart keeps them. A frame whose file cannot be read yet is left out
//! and counted in `pending`; the page asks again. Nothing here moves a device. The guide error (`guide_rms_arcsec`) is the star guider's rolling RMS
//! when the step that took the frame ended, stamped on the journal line; `null` when unguided. A hand run (`status.hand_run`, "Start N frames") is a run with a journal too.

use crate::api::{error_body, AppState};
use crate::runstore::{read_journal_on, RunStore};
use axum::extract::{Path as AxPath, State};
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
    })
}

fn read_cache(path: &Path) -> Vec<Record> {
    std::fs::read_to_string(path).map(|t| t.lines().filter_map(|l| serde_json::from_str(l).ok()).collect()).unwrap_or_default()
}

/// What the run's journal counted, in order: `(file, node, filter, guide rms)`.
fn counted(entries: &[crate::runstore::Entry]) -> Vec<(String, String, String, Option<f64>)> {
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
    (all, pending)
}

/// The run `active` means: the plan run on the status, else the last hand run.
pub fn active_run_id(plan: Option<String>, hand: Option<String>) -> Option<String> { plan.or(hand) }

/// `GET /api/run/:id/frames` (tag `read`): one record per frame of the run (`active` is the run that is on or waits). Reads the frames' files; moves nothing.
pub async fn get(State(st): State<AppState>, AxPath(id): AxPath<String>) -> Response {
    let no_run = || (StatusCode::NOT_FOUND, Json(error_body(&crate::msg::keyed("error.run.no_such_run", &[])))).into_response();
    let Some(dirs) = st.opts.night.runs.lock().unwrap_or_else(|e| e.into_inner()).clone() else { return no_run() };
    let id = if id == "active" {
        // the runners' own state (the engine's status does not carry it: `night::stamp` adds it on the way out)
        let n = &st.opts.night;
        let plan = n.exec.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|p| p.run_id.clone());
        let hand = n.hand_run.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|h| h.run_id.clone());
        active_run_id(plan, hand)
    } else { Some(id) };
    let Some(id) = id.filter(|i| crate::runstore::valid_run_id(i)) else { return no_run() };
    let store = RunStore::in_state_dir(&dirs.state_dir);
    if !store.journal_path(&id).is_file() { return no_run() }
    let Ok(read) = read_journal_on(store.fs().as_ref(), &store.journal_path(&id)) else { return no_run() };
    let run_dir = store.run_dir(&id);
    let data = dirs.data_dir.clone();
    match tokio::task::spawn_blocking(move || history(&run_dir, &data, &read.entries, PER_REQUEST)).await {
        Ok((frames, pending)) => Json(json!({ "run_id": id, "frames": frames, "pending": pending })).into_response(),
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
}
