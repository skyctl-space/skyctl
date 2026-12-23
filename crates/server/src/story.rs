//! The night's story (D5 of `docs/project/deep-sky/visual/build-plan.md`): one sentence per meaningful journal event, for the Logs screen.
//!
//! `GET /api/events` puts `story: {key, params, text, lane, chapter, needs_you}` next to an event that has one. The sentence is a key of
//! `data/messages.en.json` (ADR 0053), the lane says which icon and filter it belongs to, `chapter` where in the night it happened and
//! `needs_you` whether a person should look. Events without a story are debugging detail: the page shows them only with the event names.
//! The raw line (`event`, `detail`) is never changed.

mod table;

use crate::msg;
use serde_json::{json, Value};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Lane {
    Run,
    Mount,
    Guiding,
    Camera,
    Focus,
    Box,
}

impl Lane {
    fn id(self) -> &'static str {
        match self {
            Lane::Run => "run",
            Lane::Mount => "mount",
            Lane::Guiding => "guiding",
            Lane::Camera => "camera",
            Lane::Focus => "focus",
            Lane::Box => "box",
        }
    }
}

/// How a field of `detail` is written into the sentence.
#[derive(Clone, Copy)]
pub(crate) enum F {
    /// A string or a number as it is.
    Text,
    /// A number with one decimal.
    One,
    /// A word the catalog may translate (`flat dark`).
    Term,
}

/// A parameter: its name in the sentence, the field of `detail` (dots go deeper), and its form.
pub(crate) struct P(&'static str, &'static str, F);

/// A sentence of one event kind, taken when `when` (a field of `detail` and its value) holds and every parameter is there.
pub(crate) struct Row {
    kind: &'static str,
    when: Option<(&'static str, &'static str)>,
    key: &'static str,
    lane: Lane,
    needs_you: bool,
    params: &'static [P],
}

const fn r(kind: &'static str, when: Option<(&'static str, &'static str)>, key: &'static str, lane: Lane, needs_you: bool, params: &'static [P]) -> Row {
    Row { kind, when, key, lane, needs_you, params }
}

fn field<'a>(detail: &'a Value, path: &str) -> Option<&'a Value> {
    path.split('.').try_fold(detail, |v, k| v.get(k))
}

fn written(v: &Value, f: F) -> Option<String> {
    let plain = match v {
        Value::String(s) if !s.is_empty() => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        _ => return None,
    };
    Some(match f {
        F::Text => plain,
        F::One => format!("{:.1}", v.as_f64()?),
        F::Term => msg::term_word(&plain.replace('_', " ")),
    })
}

fn told(key: &str, params: serde_json::Map<String, Value>, lane: Lane, needs_you: bool) -> Value {
    let owned: Vec<(&str, String)> = params.iter().filter_map(|(k, v)| v.as_str().map(|v| (k.as_str(), v.to_string()))).collect();
    let text = msg::render(key, &owned);
    json!({ "key": key, "params": params, "text": text, "lane": lane.id(), "needs_you": needs_you })
}

/// The sentence of one event, without its chapter; `None` for an event that is only detail.
pub(crate) fn sentence(kind: &str, detail: &Value) -> Option<Value> {
    if kind == "notice" {
        return notice(detail);
    }
    'rows: for row in table::ROWS.iter().filter(|r| r.kind == kind) {
        if let Some((f, want)) = row.when {
            if field(detail, f).and_then(|v| written(v, F::Text)).as_deref() != Some(want) {
                continue;
            }
        }
        let mut params = serde_json::Map::new();
        for P(name, path, form) in row.params {
            match field(detail, path).and_then(|v| written(v, *form)) {
                Some(v) => params.insert((*name).to_string(), json!(v)),
                None => continue 'rows,
            };
        }
        return Some(told(row.key, params, row.lane, row.needs_you));
    }
    None
}

/// A notice already is a sentence with a key: it is told as it is. The guider's notices that repeat an event of the story are left out.
fn notice(detail: &Value) -> Option<Value> {
    const TWICE: &[&str] = &["notice.guide.stars_lost", "notice.guide.stars_back", "notice.guide.diverged"];
    let needs_you = matches!(detail["level"].as_str(), Some("warning" | "warn" | "error"));
    let text = detail["text"].as_str()?;
    let Some(key) = detail["key"].as_str() else {
        let params = serde_json::Map::from_iter([("text".to_string(), json!(text))]);
        return Some(told("story.notice", params, Lane::Box, needs_you));
    };
    if TWICE.contains(&key) {
        return None;
    }
    let lane = if key.contains("guid") { Lane::Guiding } else if key.contains("mount") || key.contains("flip") || key.contains("polar") { Lane::Mount } else if key.contains("camera") || key.contains("cooler") { Lane::Camera } else if key.contains("focus") || key.contains("rotator") { Lane::Focus } else if key.contains("run") || key.contains("plan") || key.contains("sequence") || key.contains("capture") { Lane::Run } else { Lane::Box };
    Some(json!({ "key": key, "params": detail["params"], "text": text, "lane": lane.id(), "needs_you": needs_you }))
}

/// The part of the night an event happened in: `setup` (before the Sun is 12 degrees down, or the afternoon), `night`, or `morning`.
/// Without a place the local hour decides: 12 to 19 is setting up, 5 to 12 the morning.
pub(crate) fn chapter(unix_secs: f64, local_hour: u32, site: Option<(f64, f64)>) -> &'static str {
    let dark = match site {
        Some((lat, lon)) => {
            let (ra, dec) = skyctl_tracking::solar::sun_equatorial(unix_secs);
            skyctl_tracking::solar::alt_az(ra, dec, unix_secs, lat, lon).0 < -12.0
        }
        None => !(5..19).contains(&local_hour),
    };
    match (dark, local_hour) {
        (true, _) => "night",
        (false, 12..=23) => "setup",
        (false, _) => "morning",
    }
}

/// Puts `story` on an event line of the journal (`t`, `event`, `detail`), when it has one.
pub(crate) fn tell(event: &mut Value, site: Option<(f64, f64)>) {
    let Some(mut s) = event["event"].as_str().and_then(|k| sentence(k, &event["detail"])) else { return };
    if let Some(t) = event["t"].as_str().and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok()) {
        let hour = chrono::Timelike::hour(&t.with_timezone(&chrono::Local));
        s["chapter"] = json!(chapter(t.timestamp() as f64, hour, site));
    }
    if let Some(o) = event.as_object_mut() {
        o.insert("story".into(), s);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_has_a_catalog_sentence_with_its_parameters() {
        for row in table::ROWS {
            let params: Vec<(&str, String)> = row.params.iter().map(|p| (p.0, "7".to_string())).collect();
            let text = msg::render(row.key, &params);
            assert_ne!(text, row.key, "{} is not in data/messages.en.json", row.key);
            assert!(!text.contains('{'), "{}: a parameter the row does not give: {text}", row.key);
        }
    }

    #[test]
    fn a_sentence_takes_the_variant_that_fits_and_its_parameters() {
        let s = sentence("autofocus_end", &json!({ "state": "done", "best": { "position": 12480 } })).unwrap();
        assert_eq!(s["text"], "Autofocus done: best position 12480.");
        assert_eq!((s["lane"].as_str(), s["needs_you"].as_bool()), (Some("focus"), Some(false)));
        assert_eq!(sentence("autofocus_end", &json!({ "state": "done", "best": null })).unwrap()["text"], "Autofocus done.");
        let s = sentence("plate_solve", &json!({ "solved": false, "error": "no stars" })).unwrap();
        assert_eq!((s["text"].as_str(), s["needs_you"].as_bool()), (Some("Plate solve failed: no stars"), Some(true)));
        assert!(sentence("plate_solve", &json!({ "started": true })).is_none());
        assert!(sentence("guide_correction", &json!({})).is_none(), "debugging detail has no sentence");
    }

    #[test]
    fn a_notice_is_told_with_its_own_key_and_a_warning_needs_you() {
        let s = sentence("notice", &json!({ "level": "warning", "text": "The guide camera is back.", "key": "notice.guide_camera_back", "params": {} })).unwrap();
        assert_eq!((s["key"].as_str(), s["needs_you"].as_bool(), s["lane"].as_str()), (Some("notice.guide_camera_back"), Some(true), Some("guiding")));
        assert_eq!(sentence("notice", &json!({ "level": "info", "text": "free text" })).unwrap()["text"], "free text");
        assert!(sentence("notice", &json!({ "level": "warning", "text": "x", "key": "notice.guide.stars_lost" })).is_none(), "the event tells it");
    }

    #[test]
    fn the_chapters_follow_the_sun() {
        let at = |s: &str| chrono::DateTime::parse_from_rfc3339(s).unwrap().timestamp() as f64;
        let greenwich = Some((51.5, 0.0));
        assert_eq!(chapter(at("2026-12-22T15:00:00Z"), 15, greenwich), "setup");
        assert_eq!(chapter(at("2026-12-22T23:00:00Z"), 23, greenwich), "night");
        assert_eq!(chapter(at("2026-12-23T08:00:00Z"), 8, greenwich), "morning");
        assert_eq!((chapter(0.0, 14, None), chapter(0.0, 2, None), chapter(0.0, 7, None)), ("setup", "night", "morning"));
    }

    /// An event kind the code emits by name is either told or listed as detail: a new one has to be decided.
    #[test]
    fn every_event_kind_of_the_engine_is_told_or_quiet() {
        fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let p = e.path();
                let name = p.file_name().unwrap().to_string_lossy().to_string();
                if name.contains("test") || name == "scenarios" {
                    continue;
                }
                if p.is_dir() { walk(&p, out) } else if name.ends_with(".rs") { out.push(p) }
            }
        }
        let mut files = Vec::new();
        walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut files);
        let mut missing = std::collections::BTreeSet::new();
        for f in files {
            let text = std::fs::read_to_string(&f).unwrap();
            let code = text.split("#[cfg(test)]").next().unwrap();
            for (i, _) in code.match_indices("event(\"") {
                let kind: String = code[i + 7..].chars().take_while(|c| *c != '"').collect();
                if kind != "notice" && !table::ROWS.iter().any(|r| r.kind == kind) && !table::QUIET.contains(&kind.as_str()) {
                    missing.insert(kind);
                }
            }
        }
        assert!(missing.is_empty(), "give these a sentence or list them as quiet in story/table.rs: {missing:?}");
    }
}
