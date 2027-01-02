//! The `.expect.toml` subset of the design note's section C.2 (docs/project/guide-log-and-test-framework-design-2026-12-14.md),
//! restricted as the plan says (4.2): `compare_logged`, `agreement`, pulse ms at a step, `state` at a step, `no_pulse_when = "lost"`,
//! RMS over a range. The list is closed; an unknown key is a failure, so a typo cannot pass silently.
//!
//! ```toml
//! log = "performance_dataset03.txt.gz"
//! about = "what this log is for"
//! source = "where it comes from"
//!
//! [replay]
//! mode = "open"               # open | none (a file that is not a replayable guide log)
//! compare_logged = "phd2_3dp" # tolerance 0.0015 px
//! reset_on_resume = true
//! reset_on_dither = false
//!
//! [[expect]]
//! name = "..."
//! axis = "ra"                 # ra | dec (omitted for the whole log)
//! guider = "legacy"           # the law replayed: legacy (frozen, stage 1) or phd2 (the ported algorithms)
//! agreement = { approx = 0.93, tol = 0.0005 }   # also: { min = 0.995 }, { max = .. }
//! ```
//! Other keys of an `[[expect]]`: `decision_agreement`, `value_agreement`, `pulse_agreement`, `replayable = bool`, `steps = n`,
//! `transform = "legacy" | "phd2"` with `transform_agreement`, `pulse_ms = {..}` with `at = { frame = n }`,
//! `state = { name = {..} }` with `at`, `no_pulse_when = "lost"`, `rms_raw_px = {..}` with `range = { from_frame, to_frame }`,
//! `problems = {..}` (the importer's problem count), `sections = n`.

use crate::legacy::{self, Legacy};
use crate::ported::Ported;
use crate::replay::{replay_axis, replay_transform, rms_raw, AxisLaw, AxisReplay, Policy};
use crate::transform;
use skyctl_tracking::phd2::log::{Axis, ImportedLog};
use toml::Value;

const KEYS: &[&str] = &[
    "name", "axis", "guider", "agreement", "decision_agreement", "value_agreement", "pulse_agreement", "replayable", "steps", "transform",
    "transform_agreement", "pulse_ms", "state", "at", "no_pulse_when", "rms_raw_px", "range", "problems", "sections",
];

fn make_legacy(k: &skyctl_tracking::phd2::log::AlgoKind) -> Option<Box<dyn AxisLaw>> {
    Legacy::from_kind(k).map(|l| Box::new(l) as Box<dyn AxisLaw>)
}

fn make_ported(k: &skyctl_tracking::phd2::log::AlgoKind) -> Option<Box<dyn AxisLaw>> {
    Ported::from_kind(k).map(|l| Box::new(l) as Box<dyn AxisLaw>)
}

fn axis_of(s: &str) -> Option<Axis> {
    match s {
        "ra" => Some(Axis::Ra),
        "dec" => Some(Axis::Dec),
        _ => None,
    }
}

fn as_f64(v: &Value) -> Option<f64> {
    v.as_float().or_else(|| v.as_integer().map(|i| i as f64))
}

/// `{ approx = x, tol = t }`, `{ min = x }`, `{ max = x }` or a bare number (exact).
fn check_num(what: &str, want: &Value, got: f64) -> Result<(), String> {
    if let Some(x) = as_f64(want) {
        return if (got - x).abs() <= 1e-12 { Ok(()) } else { Err(format!("{what}: wanted {x}, got {got}")) };
    }
    let t = want.as_table().ok_or_else(|| format!("{what}: not a number or a table"))?;
    let mut checked = false;
    if let Some(a) = t.get("approx").and_then(as_f64) {
        let tol = t.get("tol").and_then(as_f64).unwrap_or(1e-9);
        checked = true;
        if (got - a).abs() > tol {
            return Err(format!("{what}: wanted {a} within {tol}, got {got}"));
        }
    }
    if let Some(m) = t.get("min").and_then(as_f64) {
        checked = true;
        if got < m {
            return Err(format!("{what}: wanted at least {m}, got {got}"));
        }
    }
    if let Some(m) = t.get("max").and_then(as_f64) {
        checked = true;
        if got > m {
            return Err(format!("{what}: wanted at most {m}, got {got}"));
        }
    }
    if checked { Ok(()) } else { Err(format!("{what}: a table with none of approx, min, max")) }
}

pub struct Doc {
    pub log_file: String,
    pub table: toml::Table,
}

pub fn parse(text: &str) -> Result<Doc, String> {
    let table: toml::Table = text.parse().map_err(|e| format!("not valid TOML: {e}"))?;
    let log_file = table.get("log").and_then(|v| v.as_str()).ok_or("no `log = \"...\"`")?.to_string();
    if table.get("about").and_then(|v| v.as_str()).map_or(true, |s| s.trim().is_empty()) {
        return Err("no `about` line".into());
    }
    if table.get("source").and_then(|v| v.as_str()).map_or(true, |s| s.trim().is_empty()) {
        return Err("no `source` line".into());
    }
    Ok(Doc { log_file, table })
}

pub fn policy(doc: &Doc) -> Policy {
    let mut p = Policy::default();
    if let Some(r) = doc.table.get("replay").and_then(|v| v.as_table()) {
        if let Some(b) = r.get("reset_on_resume").and_then(|v| v.as_bool()) {
            p.reset_on_resume = b;
        }
        if let Some(b) = r.get("reset_on_dither").and_then(|v| v.as_bool()) {
            p.reset_on_dither = b;
        }
        if r.get("compare_logged").and_then(|v| v.as_str()) == Some("off") {
            p.tol = 1e9;
        }
    }
    p
}

/// Every failed expectation, with its name; empty when all hold.
pub fn check(doc: &Doc, log: &ImportedLog) -> Vec<String> {
    let mut fails = Vec::new();
    let pol = policy(doc);
    let ra = replay_axis(log, Axis::Ra, &make_legacy, pol);
    let dec = replay_axis(log, Axis::Dec, &make_legacy, pol);
    let ra_p = replay_axis(log, Axis::Ra, &make_ported, pol);
    let dec_p = replay_axis(log, Axis::Dec, &make_ported, pol);
    let Some(list) = doc.table.get("expect").and_then(|v| v.as_array()) else {
        return vec!["no [[expect]] entries".into()];
    };
    for (n, e) in list.iter().enumerate() {
        let Some(t) = e.as_table() else {
            fails.push(format!("expect #{n}: not a table"));
            continue;
        };
        let name = t.get("name").and_then(|v| v.as_str()).unwrap_or("(unnamed)").to_string();
        let mut fail = |m: String| fails.push(format!("[{name}] {m}"));
        for k in t.keys() {
            if !KEYS.contains(&k.as_str()) {
                fail(format!("unknown key `{k}`"));
            }
        }
        if t.get("name").is_none() {
            fail("no name".into());
        }
        let ported = match t.get("guider").and_then(|v| v.as_str()) {
            None | Some("legacy") => false,
            Some("phd2") => true,
            Some(g) => {
                fail(format!("guider `{g}` is not legacy or phd2"));
                continue;
            }
        };
        let replay_of = |a: Axis| -> &AxisReplay {
            match (a, ported) {
                (Axis::Ra, false) => &ra,
                (Axis::Dec, false) => &dec,
                (Axis::Ra, true) => &ra_p,
                (Axis::Dec, true) => &dec_p,
            }
        };
        let axis = t.get("axis").and_then(|v| v.as_str()).and_then(axis_of);
        if t.get("axis").is_some() && axis.is_none() {
            fail("axis must be \"ra\" or \"dec\"".into());
            continue;
        }
        let need_axis = |fail: &mut dyn FnMut(String), what: &str| -> Option<Axis> {
            if axis.is_none() {
                fail(format!("{what} needs an axis"));
            }
            axis
        };
        macro_rules! axis_num {
            ($key:literal, $get:expr) => {
                if let Some(w) = t.get($key) {
                    if let Some(a) = need_axis(&mut fail, $key) {
                        let r = replay_of(a);
                        if !r.replayable {
                            fail(format!("{}: the {} axis is not replayable ({})", $key, a.name(), r.algo));
                        } else if let Err(m) = check_num($key, w, $get(r)) {
                            fail(m);
                        }
                    }
                }
            };
        }
        axis_num!("agreement", |r: &AxisReplay| r.agreement());
        axis_num!("decision_agreement", |r: &AxisReplay| r.decision_agreement());
        axis_num!("value_agreement", |r: &AxisReplay| r.value_agreement());
        axis_num!("pulse_agreement", |r: &AxisReplay| r.pulse_agreement());
        axis_num!("steps", |r: &AxisReplay| r.steps.len() as f64);
        if let Some(w) = t.get("replayable").and_then(|v| v.as_bool()) {
            if let Some(a) = need_axis(&mut fail, "replayable") {
                if replay_of(a).replayable != w {
                    fail(format!("replayable: wanted {w}"));
                }
            }
        }
        if let Some(w) = t.get("problems") {
            if let Err(m) = check_num("problems", w, log.problems.len() as f64) {
                fail(m);
            }
        }
        if let Some(w) = t.get("sections") {
            if let Err(m) = check_num("sections", w, log.sections.len() as f64) {
                fail(m);
            }
        }
        if let Some(which) = t.get("transform").and_then(|v| v.as_str()) {
            let tr = match which {
                "legacy" => Some(replay_transform(log, &legacy::to_axes, pol.tol)),
                "phd2" => Some(replay_transform(log, &transform::camera_to_mount, pol.tol)),
                other => {
                    fail(format!("transform `{other}` is not legacy or phd2"));
                    None
                }
            };
            if let (Some(tr), Some(w)) = (tr, t.get("transform_agreement")) {
                if let Err(m) = check_num("transform_agreement", w, tr.agreement()) {
                    fail(m);
                }
            }
        }
        if let Some(w) = t.get("pulse_ms") {
            let frame = t.get("at").and_then(|v| v.get("frame")).and_then(|v| v.as_integer());
            match (need_axis(&mut fail, "pulse_ms"), frame) {
                (Some(a), Some(f)) => match replay_of(a).step_at(f as u32) {
                    Some(s) => match s.ms_ours {
                        Some(ms) => {
                            if let Err(m) = check_num(&format!("pulse_ms at frame {f}"), w, ms as f64) {
                                fail(m);
                            }
                        }
                        None => fail("the header has no rate: no pulse".into()),
                    },
                    None => fail(format!("no step at frame {f}")),
                },
                (Some(_), None) => fail("pulse_ms needs at = { frame = n }".into()),
                _ => {}
            }
        }
        if let Some(w) = t.get("state").and_then(|v| v.as_table()) {
            let frame = t.get("at").and_then(|v| v.get("frame")).and_then(|v| v.as_integer());
            if let (Some(a), Some(f)) = (need_axis(&mut fail, "state"), frame) {
                match replay_of(a).step_at(f as u32) {
                    Some(s) => {
                        for (k, want) in w {
                            match s.trace.iter().find(|(n, _)| n == k) {
                                Some((_, v)) => {
                                    if let Err(m) = check_num(&format!("state {k} at frame {f}"), want, *v) {
                                        fail(m);
                                    }
                                }
                                None => fail(format!("the law has no state `{k}`")),
                            }
                        }
                    }
                    None => fail(format!("no step at frame {f}")),
                }
            } else if frame.is_none() {
                fail("state needs at = { frame = n }".into());
            }
        }
        if let Some(w) = t.get("no_pulse_when").and_then(|v| v.as_str()) {
            if w != "lost" {
                fail("no_pulse_when knows only \"lost\"".into());
            }
            for a in [Axis::Ra, Axis::Dec] {
                let r = replay_of(a);
                if r.drop_pulses != 0 {
                    fail(format!("{} pulses on a dropped frame ({})", r.drop_pulses, a.name()));
                }
            }
            // and PHD2's own log sends nothing for a dropped frame: its rows carry no duration
            if log.guiding().flat_map(|s| s.items.iter()).any(|i| matches!(i, skyctl_tracking::phd2::log::Item::Step(s) if s.error_code >= 2 && s.star_mass == 0.0 && (s.ra_ms > 0 || s.dec_ms > 0))) {
                fail("a lost frame carries a pulse in the log".into());
            }
        }
        if let Some(w) = t.get("rms_raw_px") {
            let range = t.get("range").and_then(|v| v.as_table());
            let (from, to) = (
                range.and_then(|r| r.get("from_frame")).and_then(|v| v.as_integer()).unwrap_or(0) as u32,
                range.and_then(|r| r.get("to_frame")).and_then(|v| v.as_integer()).unwrap_or(u32::MAX as i64) as u32,
            );
            if let Some(a) = need_axis(&mut fail, "rms_raw_px") {
                match rms_raw(log, a, from, to) {
                    Some(v) => {
                        if let Err(m) = check_num("rms_raw_px", w, v) {
                            fail(m);
                        }
                    }
                    None => fail("no steps in the range".into()),
                }
            }
        }
    }
    fails
}

pub fn make_for_print() -> fn(&skyctl_tracking::phd2::log::AlgoKind) -> Option<Box<dyn AxisLaw>> {
    make_legacy
}

pub fn make_ported_for_print() -> fn(&skyctl_tracking::phd2::log::AlgoKind) -> Option<Box<dyn AxisLaw>> {
    make_ported
}
