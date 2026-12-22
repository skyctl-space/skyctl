//! What the polar alignment remembers (PA-5, docs/project/deep-sky/polar-alignment.md "Repeat, save and restore"): the settings of the last run
//! (the direction and the turn between pictures) and the last results, kept per optical setup (the active one; none: the box default, key "")
//! in the settings file under `polar_saved`. Never a site coordinate: a result is the error in arcminutes and the time (UTC). Restoring the
//! settings loads them into the start screen and moves nothing; an old result says nothing about a mount that has been moved since (the screen says so).

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;

/// The key in the settings file.
const KEY: &str = "polar_saved";
/// How many results are kept per setup (the design's 20); the screen lists the newest few.
pub const KEEP: usize = 20;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    pub direction: String,
    pub step_deg: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Result {
    /// When the run ended, Unix seconds (UTC) and the same as text.
    pub at_unix: i64,
    pub at_utc: String,
    /// How far to raise (negative: lower) and to move toward the east (negative: west) the axis, as the last value said; arcminutes.
    pub alt_arcmin: f64,
    pub az_arcmin: f64,
    pub total_arcmin: f64,
    /// The total of the run before, when there was one.
    #[serde(default)]
    pub previous_total_arcmin: Option<f64>,
    /// `measured` (the value of the three pictures) or `live` (a value the live loop kept after the screws were turned; it was not measured again).
    pub kind: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    #[serde(default)]
    pub settings: Option<Settings>,
    /// Newest first.
    #[serde(default)]
    pub results: Vec<Result>,
}

/// The step range the start accepts (kept here so a saved value is never one the start would refuse).
fn settings_ok(s: &Settings) -> bool {
    matches!(s.direction.as_str(), "west" | "east") && s.step_deg.is_finite() && (8.0..=60.0).contains(&s.step_deg)
}

pub fn load(file: &Path, setup: Option<&str>) -> Entry {
    crate::config::read(file)
        .get(KEY)
        .and_then(|v| v.get(setup.unwrap_or("")))
        .and_then(|v| serde_json::from_value::<Entry>(v.clone()).ok())
        .map(|mut e| { e.settings = e.settings.filter(settings_ok); e.results.truncate(KEEP); e })
        .unwrap_or_default()
}

fn change(file: &Path, setup: Option<&str>, f: impl FnOnce(&mut Entry)) -> std::result::Result<(), String> {
    let name = setup.unwrap_or("").to_string();
    crate::config::update(file, |m| {
        let all = m.entry(KEY.to_string()).or_insert_with(|| json!({}));
        if !all.is_object() { *all = json!({}); }
        let map = all.as_object_mut().expect("an object");
        let mut e = map.get(&name).and_then(|v| serde_json::from_value::<Entry>(v.clone()).ok()).unwrap_or_default();
        f(&mut e);
        map.insert(name, serde_json::to_value(e).unwrap_or(Value::Null));
    })
}

pub fn save_settings(file: &Path, setup: Option<&str>, s: Settings) -> std::result::Result<(), String> {
    if !settings_ok(&s) { return Err("polar settings out of range".into()); }
    change(file, setup, |e| e.settings = Some(s))
}

pub fn add_result(file: &Path, setup: Option<&str>, r: Result) -> std::result::Result<(), String> {
    change(file, setup, |e| { e.results.insert(0, r); e.results.truncate(KEEP); })
}

/// A result from the numbers of a run's end, stamped with `at_unix` (UTC).
pub fn result_at(at_unix: i64, alt_arcmin: f64, az_arcmin: f64, total_arcmin: f64, previous_total_arcmin: Option<f64>, measured: bool) -> Result {
    let at_utc = chrono::DateTime::<chrono::Utc>::from_timestamp(at_unix, 0).map(|d| d.format("%Y-%m-%dT%H:%M:%SZ").to_string()).unwrap_or_default();
    let r1 = |x: f64| (x * 10.0).round() / 10.0;
    Result { at_unix, at_utc, alt_arcmin: r1(alt_arcmin), az_arcmin: r1(az_arcmin), total_arcmin: r1(total_arcmin), previous_total_arcmin: previous_total_arcmin.map(r1), kind: if measured { "measured" } else { "live" }.into() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("skyctl-polarsaved-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d.join("config.json")
    }

    #[test]
    fn results_are_kept_newest_first_and_capped_per_setup() {
        let f = tmp("cap");
        for i in 0..25 { add_result(&f, Some("c11"), result_at(1_000 + i, 1.0, 2.0, 2.2, None, true)).unwrap(); }
        add_result(&f, None, result_at(5, 0.0, 0.0, 1.0, Some(3.0), false)).unwrap();
        let e = load(&f, Some("c11"));
        assert_eq!(e.results.len(), KEEP);
        assert_eq!(e.results[0].at_unix, 1_024);
        assert_eq!(load(&f, None).results.len(), 1);
        assert_eq!(load(&f, None).results[0].kind, "live");
        assert_eq!(load(&f, Some("other")), Entry::default());
    }

    #[test]
    fn a_result_names_its_time_in_utc_and_stores_no_place() {
        let r = result_at(1_766_361_600, 1.04, -2.26, 2.49, None, true);
        assert_eq!(r.at_utc, "2025-12-22T00:00:00Z");
        assert_eq!((r.alt_arcmin, r.az_arcmin, r.total_arcmin), (1.0, -2.3, 2.5));
        let text = serde_json::to_string(&r).unwrap();
        assert!(!text.contains("lat") && !text.contains("lon"));
    }

    #[test]
    fn settings_out_of_range_are_not_kept_and_an_old_file_still_reads() {
        let f = tmp("settings");
        assert!(save_settings(&f, None, Settings { direction: "up".into(), step_deg: 30.0 }).is_err());
        assert!(save_settings(&f, None, Settings { direction: "east".into(), step_deg: 99.0 }).is_err());
        save_settings(&f, None, Settings { direction: "east".into(), step_deg: 25.0 }).unwrap();
        assert_eq!(load(&f, None).settings, Some(Settings { direction: "east".into(), step_deg: 25.0 }));
        // a result written later does not lose the settings
        add_result(&f, None, result_at(1, 0.0, 0.0, 1.0, None, true)).unwrap();
        assert!(load(&f, None).settings.is_some());
        crate::config::set(&f, KEY, json!({ "": { "settings": { "direction": "x", "step_deg": 1.0 } } })).unwrap();
        assert_eq!(load(&f, None).settings, None);
    }
}
