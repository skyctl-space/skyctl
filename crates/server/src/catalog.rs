//! `catalog.json` in every recording folder (ADR 0024): the recordings in order with the settings they were taken with, and for each
//! the library dark and flat that calibrate it. The catalog is rebuilt from the files and their notes, so writing it after a recording
//! and refreshing it later (when new darks or flats exist) are the same operation.

use crate::calkey::{differences, CalKey, Kind};
use serde_json::{json, Value};

/// A raw dark or flat in the calibration library.
#[derive(Clone, Debug)]
pub struct LibFile {
    /// Path relative to the storage folder.
    pub rel: String,
    pub kind: Kind,
    pub key: CalKey,
    pub size: u64,
    /// When the note was written (UTC, ISO 8601): of two equal matches the newer wins.
    pub written: String,
    /// A flat: the exposure it was really taken at (the note's `details.exposure_us`). `key.exposure_us` of a flat is the imaging
    /// exposure that was restored after it, which is not what a flat dark must match.
    pub flat_exposure_us: Option<f64>,
    /// A dark taken for one flat (a flat dark): that flat's `.ser`, relative to the storage folder.
    pub flat_for: Option<String>,
}

/// A recording in the folder, as read from its file and note.
#[derive(Clone, Debug)]
pub struct Recording {
    pub file: String,
    pub start_utc: Option<String>,
    pub frames: Option<u32>,
    pub key: Option<CalKey>,
    pub profile: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    /// The exposure and gain the file was taken at (`None` without a file, or when its note does not say).
    pub taken_exposure_us: Option<f64>,
    pub taken_gain: Option<f64>,
    pub file: Option<String>,
    /// `exact`, `nearest` (the fewest differences, named) or `none`.
    pub quality: &'static str,
    pub differs: Vec<&'static str>,
    pub size: Option<u64>,
    /// The master the person chose (`choose_planned`) when it is not the one applied: `quality` says why (`pin_not_fitting`, `pin_missing`).
    pub chosen: Option<String>,
}

/// How well a master of `kind` with these differences fits: `exact`; a dark that differs only in temperature `temperature`; a dark taken
/// at another exposure when both are under 2 ms `short` (all three are applied); otherwise `nearest` (not applied).
fn quality_of(f: &LibFile, want: &CalKey, kind: Kind, d: &[&'static str]) -> &'static str {
    if d.is_empty() {
        "exact"
    } else if kind == Kind::Dark && d == ["temperature"] {
        "temperature"
    } else if kind == Kind::Dark && crate::calkey::short_dark(d, f.key.exposure_us, want.exposure_us) {
        "short"
    } else {
        "nearest"
    }
}

fn chosen_file(f: &LibFile, quality: &'static str, differs: Vec<&'static str>) -> Choice {
    Choice { file: Some(f.rel.clone()), quality, differs, size: Some(f.size), chosen: None, taken_exposure_us: f.key.exposure_us, taken_gain: f.key.gain }
}

/// The library file of `kind` that fits `want` best: no differences is `exact`; a dark that differs only in temperature is `temperature`
/// (applied), a dark for a short exposure (under 2 ms) the nearest one (`short`, applied); otherwise the fewest differences is `nearest`
/// (not applied). Of equals, the closest sensor temperature (darks), then the newest. A flat ignores the temperature (it does not depend
/// on the sensor's temperature) and the gain: of the flats that fit, one at the recording's gain wins, then the newest.
pub fn choose(lib: &[LibFile], want: &CalKey, kind: Kind) -> Choice {
    let mut best: Option<(&LibFile, Vec<&'static str>)> = None;
    let rank = |f: &LibFile, d: &Vec<&'static str>| {
        let dt = if kind == Kind::Flat { 0 } else { ((f.key.temp_c.unwrap_or(0.0) - want.temp_c.unwrap_or(0.0)).abs() * 10.0) as i64 };
        // what can be applied comes first (exact or temperature only, then the nearest short exposure); of the rest, exposure, gain,
        // offset, region and bit depth rank before the temperature
        let class = match quality_of(f, want, kind, d) { "exact" | "temperature" => 0, "short" => 1, _ => 2 };
        let hard = d.iter().filter(|x| **x != "temperature").count();
        let off_exposure = if class == 1 { (f.key.exposure_us.unwrap_or(0.0) - want.exposure_us.unwrap_or(0.0)).abs() as i64 } else { 0 };
        let other_gain = kind == Kind::Flat && matches!((f.key.gain, want.gain), (Some(a), Some(b)) if (a - b).abs() > 0.5);
        (class, hard, d.len() - hard, off_exposure, other_gain, dt, std::cmp::Reverse(f.written.clone()))
    };
    for f in lib.iter().filter(|f| f.kind == kind) {
        let d = differences(&f.key, want, kind);
        if best.as_ref().map_or(true, |(b, bd)| rank(f, &d) < rank(b, bd)) {
            best = Some((f, d));
        }
    }
    match best {
        None => no_choice(),
        Some((f, d)) => {
            // a dark that differs ONLY in temperature is still applied (quality `temperature`): the sensor warms up during a session and
            // a dark a few degrees off is far better than none
            let quality = quality_of(f, want, kind, &d);
            chosen_file(f, quality, d)
        }
    }
}

/// How far a flat dark's exposure may be from the flat's.
pub const FLAT_DARK_EXPOSURE_TOLERANCE: f64 = 0.03;

fn no_choice() -> Choice {
    Choice { file: None, quality: "none", differs: vec![], size: None, chosen: None, taken_exposure_us: None, taken_gain: None }
}

/// What a dark `f` differs in from the key a flat dark must have (`want`: the flat's settings at the flat's own exposure): the exposure counts as the same within 3 percent.
fn flat_dark_differences(f: &LibFile, want: &CalKey) -> Vec<&'static str> {
    let mut d = differences(&f.key, want, Kind::Dark);
    if let (Some(a), Some(b)) = (f.key.exposure_us, want.exposure_us) {
        if (a - b).abs() <= FLAT_DARK_EXPOSURE_TOLERANCE * a.abs().max(b.abs()) {
            d.retain(|x| *x != "exposure");
        }
    }
    d
}

/// The dark that belongs to `flat` (a library flat): taken at the flat's own exposure (within 3 percent; NOT the imaging exposure its key
/// carries), the same gain and offset, the nearest temperature, of equals the newest. A dark made for this very flat (`flat_for`) beats
/// one that only matches by settings. `exact` or `nearest` (differences named) or `none`.
pub fn choose_flat_dark(lib: &[LibFile], flat: &LibFile) -> Choice {
    let Some(used) = flat.flat_exposure_us else { return no_choice() };
    let mut want = flat.key.clone();
    want.exposure_us = Some(used);
    let mut best: Option<(&LibFile, Vec<&'static str>)> = None;
    let rank = |f: &LibFile, d: &Vec<&'static str>| {
        (d.len(), f.flat_for.as_deref() != Some(flat.rel.as_str()), ((f.key.temp_c.unwrap_or(0.0) - want.temp_c.unwrap_or(0.0)).abs() * 10.0) as i64, std::cmp::Reverse(f.written.clone()))
    };
    for f in lib.iter().filter(|f| f.kind == Kind::Dark && f.key.camera == flat.key.camera) {
        let d = flat_dark_differences(f, &want);
        if best.as_ref().map_or(true, |(b, bd)| rank(f, &d) < rank(b, bd)) {
            best = Some((f, d));
        }
    }
    match best {
        None => no_choice(),
        Some((f, d)) => chosen_file(f, if d.is_empty() { "exact" } else { "nearest" }, d),
    }
}

/// The flat dark for the library flat a `choose` picked: only an exact flat (the one that is applied) gets one.
pub fn flat_dark_of(lib: &[LibFile], flat: &Choice) -> Choice {
    match (&flat.file, flat.quality) {
        (Some(rel), "exact") => lib.iter().find(|f| &f.rel == rel).map_or_else(no_choice, |f| choose_flat_dark(lib, f)),
        _ => no_choice(),
    }
}


// ---- the plan (ADR 0033, addendum): what the person said the recorder applies ----

/// What the person decided for one step: the best fit (`auto`, today's rule), nothing (`skip`) or one master (`{file}`).
#[derive(Clone, Debug, PartialEq)]
pub enum Pick {
    Auto,
    Skip,
    File(String),
}

impl Pick {
    pub fn to_json(&self) -> Value {
        match self {
            Pick::Auto => json!("auto"),
            Pick::Skip => json!("skip"),
            Pick::File(f) => json!({ "file": f }),
        }
    }
    /// `"auto"`, `"skip"` or `{"file": "<library path>"}`; anything else is not a choice.
    pub fn from_json(v: &Value) -> Option<Pick> {
        match v {
            Value::String(s) if s == "auto" => Some(Pick::Auto),
            Value::String(s) if s == "skip" => Some(Pick::Skip),
            Value::Object(o) => o.get("file").and_then(|f| f.as_str()).filter(|f| !f.is_empty()).map(|f| Pick::File(f.to_string())),
            _ => None,
        }
    }
}

/// The three steps of the line (a flat dark is a dark with its own rule, so `Kind` alone cannot name it).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Dark,
    Flat,
    FlatDark,
}

impl Step {
    pub const ALL: [Step; 3] = [Step::Dark, Step::Flat, Step::FlatDark];
    pub fn word(self) -> &'static str {
        match self {
            Step::Dark => "dark",
            Step::Flat => "flat",
            Step::FlatDark => "flat_dark",
        }
    }
    pub fn parse(s: &str) -> Option<Step> {
        Step::ALL.into_iter().find(|k| k.word() == s)
    }
}

/// The plans of every camera and profile, as kept in the settings file (`calibration_plan`: `"<camera>|<profile>"` to `{dark, flat, flat_dark}`).
#[derive(Clone, Debug, Default)]
pub struct Plans(serde_json::Map<String, Value>);

impl Plans {
    pub fn from_config(cfg: &serde_json::Map<String, Value>) -> Plans {
        Plans(cfg.get("calibration_plan").and_then(|v| v.as_object()).cloned().unwrap_or_default())
    }
    pub fn id(camera: &str, profile: &str) -> String {
        format!("{camera}|{profile}")
    }
    fn stored(&self, camera: &str, profile: &str, step: Step) -> Option<Pick> {
        self.0.get(&Self::id(camera, profile))?.get(step.word()).and_then(Pick::from_json)
    }
    /// The plan in force for a step: what the person stored, else `auto`, whatever the profile (only an explicit choice changes what the recorder applies).
    pub fn get(&self, camera: &str, profile: &str, step: Step) -> Pick {
        self.stored(camera, profile, step).unwrap_or(Pick::Auto)
    }
    /// The steps the screen shows as skipped by the profile's default (the planet's flat, when nothing is stored). ADVISORY: the recorder still
    /// applies a fitting master there, as `auto`; only an explicit Skip stops it.
    pub fn defaulted(&self, camera: &str, profile: &str) -> Vec<&'static str> {
        if profile == "planet" && self.stored(camera, profile, Step::Flat).is_none() { vec![Step::Flat.word()] } else { vec![] }
    }
    /// The three plans as the API shows them.
    pub fn to_json(&self, camera: &str, profile: &str) -> Value {
        json!({
            "dark": self.get(camera, profile, Step::Dark).to_json(), "flat": self.get(camera, profile, Step::Flat).to_json(),
            "flat_dark": self.get(camera, profile, Step::FlatDark).to_json(), "defaulted": self.defaulted(camera, profile),
        })
    }
    /// The value of the settings file's `calibration_plan` with one plan removed: the step follows the profile's default again.
    pub fn without(&self, camera: &str, profile: &str, step: Step) -> Value {
        let mut all = self.0.clone();
        if let Some(o) = all.get_mut(&Self::id(camera, profile)).and_then(|e| e.as_object_mut()) {
            o.remove(step.word());
        }
        Value::Object(all)
    }
    /// The value of the settings file's `calibration_plan` with one plan changed.
    pub fn with(&self, camera: &str, profile: &str, step: Step, pick: &Pick) -> Value {
        let mut all = self.0.clone();
        let entry = all.entry(Self::id(camera, profile)).or_insert_with(|| json!({}));
        if let Some(o) = entry.as_object_mut() {
            o.insert(step.word().to_string(), pick.to_json());
        }
        Value::Object(all)
    }
}

/// `choose` under a plan, for a dark or a flat. `auto` is exactly `choose`. `skip` applies nothing (`skipped`). A chosen file is applied only
/// while it fits (`exact`, or `temperature` for a dark); when it does not, nothing is applied and the choice says why (`pin_not_fitting` with
/// what differs, `pin_missing` when the file is gone): never a silent substitute.
pub fn choose_planned(lib: &[LibFile], want: &CalKey, kind: Kind, plan: &Pick) -> Choice {
    match plan {
        Pick::Auto => choose(lib, want, kind),
        Pick::Skip => Choice { quality: "skipped", ..no_choice() },
        Pick::File(rel) => match lib.iter().find(|f| &f.rel == rel && f.kind == kind) {
            None => Choice { quality: "pin_missing", chosen: Some(rel.clone()), ..no_choice() },
            Some(f) => {
                let d = differences(&f.key, want, kind);
                let quality = quality_of(f, want, kind, &d);
                if quality == "nearest" {
                    Choice { quality: "pin_not_fitting", differs: d, chosen: Some(rel.clone()), ..no_choice() }
                } else {
                    chosen_file(f, quality, d)
                }
            }
        },
    }
}

/// The flat dark under a plan, for the flat that was picked (`flat`): `auto` is `flat_dark_of`; `skip` applies none; a chosen dark is used only
/// while it fits the flat's own exposure (the rule of `choose_flat_dark`), else none and why.
pub fn flat_dark_planned(lib: &[LibFile], flat: &Choice, plan: &Pick) -> Choice {
    match plan {
        Pick::Auto => flat_dark_of(lib, flat),
        Pick::Skip => Choice { quality: "skipped", ..no_choice() },
        Pick::File(rel) => {
            let Some(f) = lib.iter().find(|f| &f.rel == rel && f.kind == Kind::Dark) else { return Choice { quality: "pin_missing", chosen: Some(rel.clone()), ..no_choice() } };
            // without an applied flat there is nothing to take it off
            let Some(fl) = flat.file.as_ref().filter(|_| flat.quality == "exact").and_then(|r| lib.iter().find(|l| &l.rel == r)) else { return no_choice() };
            let Some(used) = fl.flat_exposure_us else { return no_choice() };
            let mut want = fl.key.clone();
            want.exposure_us = Some(used);
            let d = flat_dark_differences(f, &want);
            if d.is_empty() {
                chosen_file(f, "exact", vec![])
            } else {
                Choice { quality: "pin_not_fitting", differs: d, chosen: Some(rel.clone()), ..no_choice() }
            }
        }
    }
}

/// The dark, the flat and the flat dark the recorder applies to a recording taken with `want` under `profile`, by the plans.
pub fn choose_all(lib: &[LibFile], want: &CalKey, plans: &Plans, profile: &str) -> (Choice, Choice, Choice) {
    let p = |s| plans.get(&want.camera, profile, s);
    let dark = choose_planned(lib, want, Kind::Dark, &p(Step::Dark));
    let flat = choose_planned(lib, want, Kind::Flat, &p(Step::Flat));
    let fd = flat_dark_planned(lib, &flat, &p(Step::FlatDark));
    (dark, flat, fd)
}

/// `../../calibration/...`: the path to `target` (relative to the storage folder) from the folder `from` (also relative to it).
pub fn relative(from: &str, target: &str) -> String {
    let up = from.split('/').filter(|c| !c.is_empty()).count();
    format!("{}{}", "../".repeat(up), target)
}

/// What the stacker is told beside the file when the master is not at the recording's own exposure (a short dark) or gain (a flat), so
/// that the stack's note can say it.
pub fn note_values(c: &Choice, want: &CalKey, kind: Kind, out: &mut Value) {
    if c.quality == "short" {
        out["taken_exposure_us"] = json!(c.taken_exposure_us);
        out["recording_exposure_us"] = json!(want.exposure_us);
    }
    if kind == Kind::Flat && c.file.is_some() && matches!((c.taken_gain, want.gain), (Some(a), Some(b)) if (a - b).abs() > 0.5) {
        out["taken_gain"] = json!(c.taken_gain);
        out["recording_gain"] = json!(want.gain);
    }
}

fn choice_json(c: &Choice, folder: &str) -> Value {
    match &c.file {
        Some(f) => json!({ "file": relative(folder, f), "match": c.quality, "differs": c.differs, "size": c.size }),
        None => json!({ "file": null, "match": c.quality, "differs": c.differs, "size": null, "chosen": c.chosen }),
    }
}

/// The catalog of `folder` (relative to the storage folder), from its recordings and the library.
pub fn build(folder: &str, camera: Option<&str>, camera_tag: Option<&str>, setup: Option<&str>, recordings: &[Recording], lib: &[LibFile], plans: &Plans, profile_now: &str) -> Value {
    let recs: Vec<Value> = recordings
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let (dark, flat, flat_dark) = match &r.key {
                Some(k) => {
                    // each recording follows the plan of its own camera and profile (the note rarely says which profile: then the one in force now)
                    let (d, f, fd) = choose_all(lib, k, plans, r.profile.as_deref().unwrap_or(profile_now));
                    let (mut dj, mut fj) = (choice_json(&d, folder), choice_json(&f, folder));
                    note_values(&d, k, Kind::Dark, &mut dj);
                    note_values(&f, k, Kind::Flat, &mut fj);
                    (dj, fj, choice_json(&fd, folder))
                }
                None => {
                    let nothing = || json!({ "file": null, "match": "none", "differs": [], "size": null, "why": "the recording's note has no settings" });
                    (nothing(), nothing(), nothing())
                }
            };
            json!({
                "file": r.file, "order": i + 1, "start_utc": r.start_utc, "frames": r.frames, "profile": r.profile,
                "settings": r.key, "dark": dark, "flat": flat, "flat_dark": flat_dark,
            })
        })
        .collect();
    json!({
        "version": 1,
        "camera": { "tag": camera_tag, "name": camera },
        "setup": setup,
        "recordings": recs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key() -> CalKey {
        CalKey { camera: "ZWO ASI533MC Pro".into(), roi: Some([1248, 1248, 512, 512]), exposure_us: Some(8000.0), gain: Some(100.0), offset: Some(30.0), bit16: Some(true), temp_c: Some(18.0), setup: Some("c11-barlow2x".into()), binning: Some(1), filter: None }
    }
    fn lib(rel: &str, kind: Kind, key: CalKey, written: &str) -> LibFile {
        LibFile { rel: rel.into(), kind, key, size: 1000, written: written.into(), flat_exposure_us: None, flat_for: None }
    }

    fn file(rel: &str, kind: Kind, exposure_us: f64, gain: f64) -> LibFile {
        let mut k = key();
        (k.exposure_us, k.gain) = (Some(exposure_us), Some(gain));
        LibFile { rel: rel.into(), kind, key: k, written: rel.into(), size: 1, flat_exposure_us: (kind == Kind::Flat).then_some(3000.0), flat_for: None }
    }

    #[test]
    fn under_2_ms_the_nearest_dark_of_the_same_gain_is_used_and_an_exact_one_wins() {
        let mut want = key();
        want.exposure_us = Some(1500.0);
        let lib = [file("a", Kind::Dark, 500.0, 100.0), file("b", Kind::Dark, 1200.0, 100.0), file("c", Kind::Dark, 1500.0, 200.0), file("d", Kind::Dark, 4000.0, 100.0)];
        let c = choose(&lib, &want, Kind::Dark);
        assert_eq!((c.file.as_deref(), c.quality, c.taken_exposure_us), (Some("b"), "short", Some(1200.0)));
        // the person's chosen dark follows the same rule
        assert_eq!(choose_planned(&lib, &want, Kind::Dark, &Pick::File("a".into())).quality, "short");
        assert_eq!(choose_planned(&lib, &want, Kind::Dark, &Pick::File("d".into())).quality, "pin_not_fitting");
        let mut exact = lib.to_vec();
        exact.push(file("e", Kind::Dark, 1505.0, 100.0));
        assert_eq!(choose(&exact, &want, Kind::Dark).quality, "exact");
        // from 2 ms on, only the exposure itself
        want.exposure_us = Some(2000.0);
        assert_eq!(choose(&lib, &want, Kind::Dark).quality, "nearest");
    }

    #[test]
    fn a_flat_at_another_gain_is_used_and_its_flat_dark_is_at_the_flats_gain() {
        let mut want = key();
        want.gain = Some(250.0);
        let lib = [file("f", Kind::Flat, 8000.0, 100.0), file("fd", Kind::Dark, 3000.0, 100.0), file("other", Kind::Dark, 3000.0, 250.0)];
        let f = choose(&lib, &want, Kind::Flat);
        assert_eq!((f.quality, f.taken_gain), ("exact", Some(100.0)));
        assert_eq!(flat_dark_of(&lib, &f).file.as_deref(), Some("fd"));
        let mut note = serde_json::json!({});
        note_values(&f, &want, Kind::Flat, &mut note);
        assert_eq!(note["taken_gain"], 100.0);
    }

    #[test]
    fn an_exact_dark_wins_and_of_two_the_newer_one() {
        let mut other = key();
        other.offset = Some(10.0);
        let l = vec![
            lib("calibration/533/darks/old.ser", Kind::Dark, key(), "2026-11-20T10:00:00Z"),
            lib("calibration/533/darks/new.ser", Kind::Dark, key(), "2026-11-27T10:00:00Z"),
            lib("calibration/533/darks/off.ser", Kind::Dark, other, "2026-11-28T10:00:00Z"),
        ];
        let c = choose(&l, &key(), Kind::Dark);
        assert_eq!((c.file.as_deref(), c.quality), (Some("calibration/533/darks/new.ser"), "exact"));
    }

    #[test]
    fn without_an_exact_one_the_nearest_says_what_differs_and_without_any_it_is_none() {
        let mut other = key();
        other.offset = Some(10.0);
        let l = vec![lib("calibration/533/darks/off.ser", Kind::Dark, other, "2026-11-28T10:00:00Z")];
        let c = choose(&l, &key(), Kind::Dark);
        assert_eq!((c.quality, c.differs.clone()), ("nearest", vec!["offset"]));
        assert_eq!(choose(&l, &key(), Kind::Flat).quality, "none");
        assert_eq!(choose(&[], &key(), Kind::Dark).file, None);
    }

    #[test]
    fn a_warm_dark_loses_to_a_dark_at_the_right_temperature_when_both_fit() {
        let mut warm = key();
        warm.temp_c = Some(20.5); // within the tolerance
        let l = vec![
            lib("calibration/533/darks/warm.ser", Kind::Dark, warm, "2026-11-28T10:00:00Z"),
            lib("calibration/533/darks/right.ser", Kind::Dark, key(), "2026-11-20T10:00:00Z"),
        ];
        assert_eq!(choose(&l, &key(), Kind::Dark).file.as_deref(), Some("calibration/533/darks/right.ser"));
    }

    #[test]
    fn a_dark_with_only_the_temperature_off_beats_one_with_the_wrong_exposure_and_is_applied() {
        let mut taken = key();
        taken.temp_c = Some(33.4); // the sensor has since warmed past the tolerance
        let mut yesterday = key();
        yesterday.exposure_us = Some(6767.0);
        yesterday.temp_c = Some(36.5);
        let mut want = key();
        want.temp_c = Some(37.0);
        let l = vec![
            lib("calibration/533/darks/yesterday.ser", Kind::Dark, yesterday, "2026-12-08T15:00:00Z"),
            lib("calibration/533/darks/today.ser", Kind::Dark, taken, "2026-12-09T14:00:00Z"),
        ];
        let c = choose(&l, &want, Kind::Dark);
        assert_eq!(c.file.as_deref(), Some("calibration/533/darks/today.ser"));
        assert_eq!((c.quality, c.differs.clone()), ("temperature", vec!["temperature"]));
    }

    #[test]
    fn a_newer_flat_wins_even_when_an_older_one_is_nearer_in_temperature_but_darks_keep_the_temperature_rule() {
        let mut yesterday = key();
        yesterday.temp_c = Some(35.2);
        let mut today = key();
        today.temp_c = Some(31.7);
        let mut want = key();
        want.temp_c = Some(35.7);
        let l = vec![
            lib("calibration/533/flats/yesterday.ser", Kind::Flat, yesterday.clone(), "2026-12-08T16:00:00Z"),
            lib("calibration/533/flats/today.ser", Kind::Flat, today.clone(), "2026-12-09T16:00:00Z"),
        ];
        assert_eq!(choose(&l, &want, Kind::Flat).file.as_deref(), Some("calibration/533/flats/today.ser"));
        let l = vec![
            lib("calibration/533/darks/yesterday.ser", Kind::Dark, yesterday, "2026-12-08T16:00:00Z"),
            lib("calibration/533/darks/today.ser", Kind::Dark, today, "2026-12-09T16:00:00Z"),
        ];
        assert_eq!(choose(&l, &want, Kind::Dark).file.as_deref(), Some("calibration/533/darks/yesterday.ser"));
    }

    #[test]
    fn paths_in_the_catalog_are_relative_to_its_folder() {
        assert_eq!(relative("2026-11-28/saturn_533_c11", "calibration/533/darks/d.ser"), "../../calibration/533/darks/d.ser");
        assert_eq!(relative("", "calibration/x.ser"), "calibration/x.ser");
    }

    #[test]
    fn the_catalog_lists_the_recordings_in_order_with_their_calibration() {
        let l = vec![lib("calibration/533/darks/d.ser", Kind::Dark, key(), "2026-11-27T10:00:00Z"), lib("calibration/533/flats/f.ser", Kind::Flat, key(), "2026-11-27T11:00:00Z")];
        let recs = vec![
            Recording { file: "seq_a.ser".into(), start_utc: Some("2026-11-28T04:12:33Z".into()), frames: Some(900), key: Some(key()), profile: Some("moon".into()) },
            Recording { file: "seq_b.ser".into(), start_utc: None, frames: None, key: None, profile: None },
        ];
        let c = build("2026-11-28/saturn_533_c11", Some("ZWO ASI533MC Pro"), Some("533"), Some("C11 + Barlow 2x"), &recs, &l, &Plans::default(), "sun_ha");
        assert_eq!(c["version"], 1);
        assert_eq!(c["recordings"][0]["order"], 1);
        assert_eq!(c["recordings"][0]["dark"]["file"], "../../calibration/533/darks/d.ser");
        assert_eq!(c["recordings"][0]["dark"]["match"], "exact");
        assert_eq!(c["recordings"][0]["flat"]["match"], "exact");
        assert_eq!(c["recordings"][1]["dark"]["match"], "none");
        assert!(c["recordings"][1]["dark"]["why"].is_string());
    }

    fn flat_lib(rel: &str, used_us: f64, written: &str) -> LibFile {
        // the flat's key carries the RESTORED imaging exposure (8000 us); the flat itself was taken at `used_us`
        LibFile { flat_exposure_us: Some(used_us), ..lib(rel, Kind::Flat, key(), written) }
    }
    fn dark_at(rel: &str, exposure_us: f64, written: &str) -> LibFile {
        let mut k = key();
        k.exposure_us = Some(exposure_us);
        lib(rel, Kind::Dark, k, written)
    }

    #[test]
    fn a_flat_dark_matches_the_flats_own_exposure_and_not_the_restored_imaging_exposure() {
        let flat = flat_lib("calibration/533/flats/f.ser", 3_694_429.0, "2026-12-08T16:00:00Z");
        // only an imaging dark (8000 us, the exposure the flat's key carries): not a flat dark
        let l = vec![flat.clone(), dark_at("calibration/533/darks/img.ser", 8000.0, "2026-12-08T15:00:00Z")];
        let c = choose_flat_dark(&l, &flat);
        assert_eq!((c.quality, c.differs.clone()), ("nearest", vec!["exposure"]), "the imaging dark is not applied to the flat");
        // a dark at the flat's exposure, 2 percent off: exact
        let mut l = l;
        l.push(dark_at("calibration/533/darks/fd.ser", 3_694_429.0 * 1.02, "2026-12-08T16:10:00Z"));
        let c = choose_flat_dark(&l, &flat);
        assert_eq!((c.file.as_deref(), c.quality), (Some("calibration/533/darks/fd.ser"), "exact"));
        // 5 percent off is outside the tolerance
        let l = vec![flat.clone(), dark_at("calibration/533/darks/far.ser", 3_694_429.0 * 1.05, "2026-12-08T16:10:00Z")];
        assert_eq!(choose_flat_dark(&l, &flat).quality, "nearest");
        // a flat whose note has no real exposure has no flat dark
        let unknown = LibFile { flat_exposure_us: None, ..flat.clone() };
        assert_eq!(choose_flat_dark(&[unknown.clone(), dark_at("calibration/533/darks/fd.ser", 3_694_429.0, "x")], &unknown).quality, "none");
        assert_eq!(choose_flat_dark(&[flat.clone()], &flat).quality, "none");
    }

    #[test]
    fn the_flat_dark_needs_the_same_gain_and_offset_and_prefers_the_linked_one_then_the_nearest_temperature_then_the_newest() {
        let flat = flat_lib("calibration/533/flats/f.ser", 3_694_429.0, "2026-12-08T16:00:00Z");
        let mut other_offset = dark_at("calibration/533/darks/off.ser", 3_694_429.0, "2026-12-08T17:00:00Z");
        other_offset.key.offset = Some(12.0);
        assert_eq!(choose_flat_dark(&[flat.clone(), other_offset], &flat).differs, vec!["offset"]);
        let old = dark_at("calibration/533/darks/old.ser", 3_694_429.0, "2026-12-01T10:00:00Z");
        let new = dark_at("calibration/533/darks/new.ser", 3_694_429.0, "2026-12-07T10:00:00Z");
        assert_eq!(choose_flat_dark(&[flat.clone(), old.clone(), new.clone()], &flat).file.as_deref(), Some("calibration/533/darks/new.ser"));
        let mut warm = new.clone();
        warm.key.temp_c = Some(20.5); // newer but warmer, still within the tolerance
        assert_eq!(choose_flat_dark(&[flat.clone(), warm.clone(), old.clone()], &flat).file.as_deref(), Some("calibration/533/darks/old.ser"), "nearest temperature before newest");
        let linked = LibFile { flat_for: Some(flat.rel.clone()), ..old };
        assert_eq!(choose_flat_dark(&[flat.clone(), new, linked.clone()], &flat).file, Some(linked.rel.clone()));
        assert_eq!(choose_flat_dark(&[flat.clone(), warm, linked.clone()], &flat).file, Some(linked.rel), "the dark made for this flat wins");
    }

    #[test]
    fn a_flat_dark_is_also_an_ordinary_dark_when_its_settings_match_and_the_catalog_names_it_beside_the_flat() {
        let flat = flat_lib("calibration/533/flats/f.ser", 8000.0, "2026-12-08T16:00:00Z"); // a flat that happened to be taken at the imaging exposure
        let fd = LibFile { flat_for: Some(flat.rel.clone()), ..dark_at("calibration/533/darks/fd.ser", 8000.0, "2026-12-08T16:10:00Z") };
        let l = vec![flat, fd];
        assert_eq!(choose(&l, &key(), Kind::Dark).file.as_deref(), Some("calibration/533/darks/fd.ser"));
        let recs = vec![Recording { file: "seq.ser".into(), start_utc: None, frames: None, key: Some(key()), profile: None }];
        let c = build("2026-12-08/sun_533", None, None, None, &recs, &l, &Plans::default(), "sun_ha");
        assert_eq!(c["recordings"][0]["flat_dark"]["file"], "../../calibration/533/darks/fd.ser");
        assert_eq!(c["recordings"][0]["flat_dark"]["match"], "exact");
        // no flat in the library: no flat dark
        let c = build("2026-12-08/sun_533", None, None, None, &recs, &l[1..], &Plans::default(), "sun_ha");
        assert_eq!(c["recordings"][0]["flat_dark"]["match"], "none");
    }

    // ---- the plan ----

    fn two_darks() -> Vec<LibFile> {
        let mut warm = key();
        warm.temp_c = Some(24.0); // only the temperature differs
        let mut other_gain = key();
        other_gain.gain = Some(50.0);
        vec![
            lib("calibration/533/darks/old.ser", Kind::Dark, key(), "2026-11-20T10:00:00Z"),
            lib("calibration/533/darks/new.ser", Kind::Dark, key(), "2026-11-27T10:00:00Z"),
            lib("calibration/533/darks/warm.ser", Kind::Dark, warm, "2026-11-28T10:00:00Z"),
            lib("calibration/533/darks/gain50.ser", Kind::Dark, other_gain, "2026-11-29T10:00:00Z"),
        ]
    }

    #[test]
    fn auto_is_the_plain_choice_and_skip_applies_nothing() {
        let l = two_darks();
        assert_eq!(choose_planned(&l, &key(), Kind::Dark, &Pick::Auto), choose(&l, &key(), Kind::Dark));
        let s = choose_planned(&l, &key(), Kind::Dark, &Pick::Skip);
        assert_eq!((s.file, s.quality), (None, "skipped"));
    }

    #[test]
    fn a_chosen_master_wins_over_a_newer_one_while_it_fits() {
        let l = two_darks();
        let c = choose_planned(&l, &key(), Kind::Dark, &Pick::File("calibration/533/darks/old.ser".into()));
        assert_eq!((c.file.as_deref(), c.quality), (Some("calibration/533/darks/old.ser"), "exact"));
        // a dark that differs only in temperature is still applied, as for the automatic pick
        let c = choose_planned(&l, &key(), Kind::Dark, &Pick::File("calibration/533/darks/warm.ser".into()));
        assert_eq!((c.file.as_deref(), c.quality), (Some("calibration/533/darks/warm.ser"), "temperature"));
    }

    #[test]
    fn a_chosen_master_that_does_not_fit_applies_nothing_and_says_why_and_never_a_substitute() {
        let l = two_darks();
        let c = choose_planned(&l, &key(), Kind::Dark, &Pick::File("calibration/533/darks/gain50.ser".into()));
        assert_eq!((c.file.clone(), c.quality, c.differs.clone(), c.chosen.as_deref()), (None, "pin_not_fitting", vec!["gain"], Some("calibration/533/darks/gain50.ser")));
        // a file that was deleted, or that is a flat when a dark was asked for
        let gone = choose_planned(&l, &key(), Kind::Dark, &Pick::File("calibration/533/darks/deleted.ser".into()));
        assert_eq!((gone.file, gone.quality), (None, "pin_missing"));
        let wrong_kind = vec![lib("calibration/533/flats/f.ser", Kind::Flat, key(), "2026-11-27T10:00:00Z")];
        assert_eq!(choose_planned(&wrong_kind, &key(), Kind::Dark, &Pick::File("calibration/533/flats/f.ser".into())).quality, "pin_missing");
    }

    #[test]
    fn a_chosen_flat_dark_is_used_only_at_the_flats_own_exposure() {
        let flat = flat_lib("calibration/533/flats/f.ser", 3_694_429.0, "2026-12-08T16:00:00Z");
        let right = dark_at("calibration/533/darks/right.ser", 3_694_429.0 * 1.02, "2026-12-08T16:10:00Z");
        let imaging = dark_at("calibration/533/darks/img.ser", 8000.0, "2026-12-08T15:00:00Z");
        let l = vec![flat.clone(), right, imaging];
        let fc = choose(&l, &key(), Kind::Flat);
        let ok = flat_dark_planned(&l, &fc, &Pick::File("calibration/533/darks/right.ser".into()));
        assert_eq!((ok.file.as_deref(), ok.quality), (Some("calibration/533/darks/right.ser"), "exact"));
        let bad = flat_dark_planned(&l, &fc, &Pick::File("calibration/533/darks/img.ser".into()));
        assert_eq!((bad.file, bad.quality, bad.differs), (None, "pin_not_fitting", vec!["exposure"]));
        assert_eq!(flat_dark_planned(&l, &fc, &Pick::Skip).quality, "skipped");
        // a skipped flat has no flat dark, whatever was chosen
        let none = Choice { quality: "skipped", ..no_choice() };
        assert_eq!(flat_dark_planned(&l, &none, &Pick::File("calibration/533/darks/right.ser".into())).file, None);
    }

    #[test]
    fn plans_are_kept_per_camera_and_profile_and_the_planets_flat_default_is_only_advice() {
        let mut p = Plans::default();
        assert_eq!(p.get("Cam", "sun_ha", Step::Flat), Pick::Auto);
        assert_eq!(p.get("Cam", "planet", Step::Flat), Pick::Auto, "the planet's default is advisory: the recorder applies what fits");
        assert_eq!(p.get("Cam", "planet", Step::Dark), Pick::Auto);
        assert_eq!(p.defaulted("Cam", "planet"), vec!["flat"]);
        // saved through the settings file's shape and read back
        let v = p.with("Cam", "sun_ha", Step::Dark, &Pick::File("calibration/x.ser".into()));
        let mut cfg = serde_json::Map::new();
        cfg.insert("calibration_plan".into(), v);
        p = Plans::from_config(&cfg);
        assert_eq!(p.get("Cam", "sun_ha", Step::Dark), Pick::File("calibration/x.ser".into()));
        assert_eq!(p.get("Cam", "moon", Step::Dark), Pick::Auto, "another profile is another plan");
        assert_eq!(p.get("Other", "sun_ha", Step::Dark), Pick::Auto, "another camera is another plan");
        // taking a flat after all: auto stored on purpose ends the screen's default
        cfg.insert("calibration_plan".into(), p.with("Cam", "planet", Step::Flat, &Pick::Auto));
        let p = Plans::from_config(&cfg);
        assert_eq!(p.get("Cam", "planet", Step::Flat), Pick::Auto);
        assert!(p.defaulted("Cam", "planet").is_empty());
        assert_eq!(Pick::from_json(&json!({ "file": "" })), None);
        assert_eq!(Pick::from_json(&json!("maybe")), None);
    }

    #[test]
    fn the_catalog_follows_the_plan_of_each_recordings_camera_and_profile() {
        let l = vec![lib("calibration/533/darks/d.ser", Kind::Dark, key(), "2026-11-27T10:00:00Z"), lib("calibration/533/flats/f.ser", Kind::Flat, key(), "2026-11-27T11:00:00Z")];
        let rec = |profile: &str| Recording { file: "seq.ser".into(), start_utc: None, frames: None, key: Some(key()), profile: Some(profile.into()) };
        let mut cfg = serde_json::Map::new();
        cfg.insert("calibration_plan".into(), Plans::default().with(&key().camera, "sun_ha", Step::Dark, &Pick::Skip));
        let plans = Plans::from_config(&cfg);
        let c = build("2026-12-08/x", None, None, None, &[rec("sun_ha"), rec("moon"), rec("planet")], &l, &plans, "moon");
        assert_eq!(c["recordings"][0]["dark"]["match"], "skipped");
        assert_eq!(c["recordings"][0]["flat"]["match"], "exact");
        assert_eq!(c["recordings"][1]["dark"]["match"], "exact");
        assert_eq!(c["recordings"][2]["flat"]["match"], "exact", "a planet recording with no stored choice gets the flat that fits");
        cfg.insert("calibration_plan".into(), plans.with(&key().camera, "planet", Step::Flat, &Pick::Skip));
        let c = build("2026-12-08/x", None, None, None, &[rec("planet")], &l, &Plans::from_config(&cfg), "moon");
        assert_eq!(c["recordings"][0]["flat"]["match"], "skipped", "an explicit Skip");
    }
}
