//! The server's messages as a key, parameters and English text (ADR 0053).
//!
//! The server never translates. A notice, a status error or an error response may carry a stable `key` and `params` next to its English
//! `text`; the page translates by key and falls back to the text. The English comes from ONE catalog (`data/messages.en.json`: key to a
//! template with `{name}` parameters, and `key_one` / `key_other` variants chosen by a `count` parameter), so the English the API shows and
//! the English the page shows when it has no translation are the same string, and the catalog is the file a translator reads.
//!
//! Parameters are strings (what the code printed before), inserted as they are: a number that needs a given number of decimals is
//! formatted by the caller. A parameter that is free text of someone else's (an operating-system error, a device's reply) is inserted
//! as it is by the translation too.
//!
//! A parameter that is a WORD a translation must translate (the Sun, a planet, east, the camera) is sent as a term id, `@sun`: the English text is
//! made from the catalog's `term.sun` (and `term.sun.the` for `{name_the}`, `{name_The}`), the page resolves the id per language (ADR 0053, addendum).

use serde_json::{Map, Value};
use std::collections::HashMap;
use std::sync::OnceLock;

const CATALOG: &str = include_str!("../data/messages.en.json");

fn catalog() -> &'static HashMap<String, String> {
    static C: OnceLock<HashMap<String, String>> = OnceLock::new();
    C.get_or_init(|| serde_json::from_str(CATALOG).expect("data/messages.en.json is a JSON object of strings"))
}

/// The template of a key in a catalog, the plural variant chosen by `count` when there is one.
fn pick<'a>(c: &'a HashMap<String, String>, key: &str, count: Option<f64>) -> Option<&'a str> {
    if let Some(n) = count {
        let variant = if n == 1.0 { "one" } else { "other" };
        if let Some(t) = c.get(&format!("{key}_{variant}")).or_else(|| c.get(&format!("{key}_other"))) {
            return Some(t.as_str());
        }
    }
    c.get(key).map(String::as_str)
}

/// The id of a term in a parameter value (`@sun` is the term `sun`), when the catalog has it: a value that only looks like one is a literal.
pub fn term_id(value: &str) -> Option<&str> {
    let id = value.strip_prefix('@')?;
    (!id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && catalog().contains_key(&format!("term.{id}"))).then_some(id)
}

/// The parameter value for a term id (`term("sun")` is `@sun`): the page resolves it per language, the server renders its English.
pub fn term(id: &str) -> String {
    format!("@{id}")
}

/// A parameter that is a word which may be a term (`dark`, `flat dark`): its term id when the catalog has `term.<word>` (spaces as `_`), else the text.
pub fn term_word(word: &str) -> String {
    let id = word.replace(' ', "_");
    if catalog().contains_key(&format!("term.{id}")) { term(&id) } else { word.to_string() }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Form {
    Bare,
    The,
    Capital,
}

/// A form of a term in English: the bare word, the one with its article (`{name_the}`), or that capitalised for a sentence start (`{name_The}`).
fn term_form(id: &str, form: Form) -> String {
    let c = catalog();
    let bare = c.get(&format!("term.{id}")).cloned().unwrap_or_else(|| id.to_string());
    let text = match form {
        Form::Bare => bare,
        Form::The | Form::Capital => c.get(&format!("term.{id}.the")).cloned().unwrap_or(bare),
    };
    if form == Form::Capital {
        let mut ch = text.chars();
        return ch.next().map_or(String::new(), |f| f.to_uppercase().chain(ch).collect());
    }
    text
}

/// The text a placeholder stands for: the parameter of that name, or (for `{name_the}` and `{name_The}`) the parameter `name` in the form
/// with its article. A value that is a term id (`@sun`) is written as its English form.
fn param_text(params: &[(&str, String)], name: &str) -> Option<String> {
    let (base, form) = match params.iter().find(|(k, _)| *k == name) {
        Some(_) => (name, Form::Bare),
        None => match (name.strip_suffix("_the"), name.strip_suffix("_The")) {
            (Some(b), _) => (b, Form::The),
            (_, Some(b)) => (b, Form::Capital),
            _ => return None,
        },
    };
    let (_, v) = params.iter().find(|(k, _)| *k == base)?;
    Some(match term_id(v) {
        Some(id) => term_form(id, form),
        None => v.clone(),
    })
}

/// A template with its `{name}` parameters filled; a `{` that does not open a parameter, and a parameter nobody gave, stay as they are.
fn fill(t: &str, params: &[(&str, String)]) -> String {
    let mut out = String::with_capacity(t.len() + 16);
    let mut rest = t;
    while let Some(i) = rest.find('{') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        match after.find('}') {
            Some(j) if j > 0 && after[..j].chars().all(|c| c.is_alphanumeric() || c == '_') => {
                let name = &after[..j];
                match param_text(params, name) {
                    Some(v) => out.push_str(&v),
                    None => {
                        out.push('{');
                        out.push_str(name);
                        out.push('}')
                    }
                }
                rest = &after[j + 1..];
            }
            _ => {
                out.push('{');
                rest = after
            }
        }
    }
    out.push_str(rest);
    out
}

fn count_of(params: &[(&str, String)]) -> Option<f64> {
    params.iter().find(|(k, _)| *k == "count").and_then(|(_, v)| v.parse::<f64>().ok())
}

/// The English text of a key with its parameters filled. A key the catalog lacks gives the key itself (a test keeps that from happening).
pub fn render(key: &str, params: &[(&str, String)]) -> String {
    match pick(catalog(), key, count_of(params)) {
        Some(t) => fill(t, params),
        None => key.to_string(),
    }
}

/// The keys of the error strings that went out recently, by their text. An error travels through the code as the plain English `String` it always
/// was (logs, tests and `status.error` see that string and nothing else); `keyed` remembers which key and parameters made it, and the API (`lookup`)
/// attaches them to the response next to `error`. The same text is always the same message, so the text is a safe handle.
fn keyed_table() -> &'static std::sync::Mutex<HashMap<String, (String, Map<String, Value>)>> {
    static T: OnceLock<std::sync::Mutex<HashMap<String, (String, Map<String, Value>)>>> = OnceLock::new();
    T.get_or_init(Default::default)
}

/// The English text of a key (for an `Err(..)` or a status error), remembering its key and parameters for `lookup`.
pub fn keyed(key: &str, params: &[(&str, String)]) -> String {
    let text = render(key, params);
    if params.is_empty() && plain_keys().get(&text).is_some_and(|k| k == key) { return text }
    if let Ok(mut t) = keyed_table().lock() {
        // a message without parameters needs no entry (`lookup` finds it in the catalog); when the table is full a quarter of it goes, not all of it
        if t.len() >= 4096 && !t.contains_key(&text) {
            let old: Vec<String> = t.keys().take(1024).cloned().collect();
            for k in old { t.remove(&k); }
        }
        t.insert(text.clone(), (key.to_string(), params_object(params)));
    }
    text
}

/// The key and parameters that made this text. A message with parameters is found only when `keyed` made it lately; one without parameters is always found, whichever engine (or none) raised it
/// first: its key comes from the catalog itself (issue #550), so a key never depends on the order the tests ran in or on what the server did before.
pub fn lookup(text: &str) -> Option<(String, Map<String, Value>)> {
    if let Some(found) = keyed_table().lock().ok().and_then(|t| t.get(text).cloned()) { return Some(found) }
    plain_keys().get(text).map(|k| (k.clone(), Map::new()))
}

/// The keys of the catalog whose text has no parameter, by that text. Two keys with the same text: an `error.` key first, then the first by name.
fn plain_keys() -> &'static HashMap<String, String> {
    static P: OnceLock<HashMap<String, String>> = OnceLock::new();
    P.get_or_init(|| {
        let mut keys: Vec<&String> = catalog().keys().filter(|k| !k.ends_with("_one") && !k.ends_with("_other")).collect();
        keys.sort_by_key(|k| (!k.starts_with("error."), k.as_str()));
        let mut out: HashMap<String, String> = HashMap::new();
        for k in keys {
            let t = &catalog()[k];
            if !t.contains('{') { out.entry(t.clone()).or_insert_with(|| k.clone()); }
        }
        out
    })
}

/// A message on the wire: the key, its parameters (object of strings) and the English text.
#[derive(Clone, Debug, serde::Serialize, schemars::JsonSchema, PartialEq)]
pub struct Msg {
    pub key: String,
    pub params: Map<String, Value>,
    pub text: String,
}

pub fn params_object(params: &[(&str, String)]) -> Map<String, Value> {
    params.iter().map(|(k, v)| ((*k).to_string(), Value::String(v.clone()))).collect()
}

/// Builds a message from a key and parameters.
pub fn msg(key: &str, params: &[(&str, String)]) -> Msg {
    Msg { key: key.to_string(), params: params_object(params), text: render(key, params) }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_plain_message_carries_its_key_whichever_engine_raised_it_first() {
        // nobody called `keyed` in this test, and the table is shared by the whole test binary: the key comes from the catalog itself (#550)
        let (k, p) = lookup("no camera open").expect("the text of a key without parameters is found");
        assert_eq!(k, "error.no_camera_open");
        assert!(p.is_empty());
        // a message with parameters still needs `keyed`, and is found after it
        let text = keyed("error.the_mount_has_tracked_across_the_meridian", &[("then", "-0.50".into()), ("now", "+0.50".into()), ("name", term("sun"))]);
        assert_eq!(lookup(&text).map(|(k, _)| k).as_deref(), Some("error.the_mount_has_tracked_across_the_meridian"));
    }

    use super::*;

    fn small() -> HashMap<String, String> {
        [("a.hello", "Hello {name}, bye {other}."), ("a.frames_one", "{count} frame"), ("a.frames_other", "{count} frames"), ("a.braces", "a { b } and {} stay")]
            .into_iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn a_template_is_filled_with_its_parameters() {
        assert_eq!(fill(pick(&small(), "a.hello", None).unwrap(), &[("name", "Sun".into())]), "Hello Sun, bye {other}.");
    }

    #[test]
    fn the_plural_variant_follows_count() {
        let c = small();
        for (n, want) in [(1, "1 frame"), (3, "3 frames"), (0, "0 frames")] {
            let p = [("count", n.to_string())];
            assert_eq!(fill(pick(&c, "a.frames", count_of(&p)).unwrap(), &p), want);
        }
    }

    /// The messages whose parameters became term ids (`@sun`): the English text is byte for byte what it was when the parameter was the word
    /// itself (the old strings below were produced by the code before the terms existed).
    #[test]
    fn a_message_with_a_term_reads_exactly_as_before() {
        let table: Vec<(&str, Vec<(&str, String)>, &str)> = vec![
            ("error.is_below_the_horizon_altitude_degrees", vec![("name", "@sun".to_string()), ("alt", "-3".to_string())], "the Sun is below the horizon (altitude -3 degrees)"),
            ("error.is_below_the_horizon_altitude_degrees", vec![("name", "@moon".to_string()), ("alt", "-3".to_string())], "the Moon is below the horizon (altitude -3 degrees)"),
            ("error.is_below_the_horizon_altitude_degrees", vec![("name", "@mars".to_string()), ("alt", "-3".to_string())], "Mars is below the horizon (altitude -3 degrees)"),
            ("error.is_below_the_horizon_altitude_degrees", vec![("name", "@saturn".to_string()), ("alt", "-3".to_string())], "Saturn is below the horizon (altitude -3 degrees)"),
            ("error.is_below_the_horizon_altitude_degrees_2", vec![("name", "@sun".to_string()), ("alt", "-3".to_string())], "the Sun is below the horizon (altitude -3 degrees): there is nothing to centre"),
            ("error.is_below_the_horizon_altitude_degrees_2", vec![("name", "@moon".to_string()), ("alt", "-3".to_string())], "the Moon is below the horizon (altitude -3 degrees): there is nothing to centre"),
            ("error.is_below_the_horizon_altitude_degrees_2", vec![("name", "@mars".to_string()), ("alt", "-3".to_string())], "Mars is below the horizon (altitude -3 degrees): there is nothing to centre"),
            ("error.is_below_the_horizon_altitude_degrees_2", vec![("name", "@saturn".to_string()), ("alt", "-3".to_string())], "Saturn is below the horizon (altitude -3 degrees): there is nothing to centre"),
            ("error.the_pi_s_clock_is_not_2", vec![("name", "@sun".to_string())], "the computer's clock is not synchronised to a time server, so the position of the Sun and the time given to the mount may be off: check the clock, or go anyway"),
            ("error.the_pi_s_clock_is_not_2", vec![("name", "@moon".to_string())], "the computer's clock is not synchronised to a time server, so the position of the Moon and the time given to the mount may be off: check the clock, or go anyway"),
            ("error.the_pi_s_clock_is_not_2", vec![("name", "@jupiter".to_string())], "the computer's clock is not synchronised to a time server, so the position of Jupiter and the time given to the mount may be off: check the clock, or go anyway"),
            ("error.the_pi_s_clock_is_not_3", vec![("name", "@sun".to_string())], "the computer's clock is not synchronised to a time server, so the position of the Sun may be off: check the clock, or sync anyway"),
            ("error.the_pi_s_clock_is_not_3", vec![("name", "@moon".to_string())], "the computer's clock is not synchronised to a time server, so the position of the Moon may be off: check the clock, or sync anyway"),
            ("error.the_pi_s_clock_is_not_3", vec![("name", "@jupiter".to_string())], "the computer's clock is not synchronised to a time server, so the position of Jupiter may be off: check the clock, or sync anyway"),
            ("notice.calibration_lost_blind", vec![("noun", "@sun".to_string()), ("blind", "12".to_string())], "The Sun was lost for 12 s while calibrating, so the calibration was stopped and the mount too. Calibrate again when the target is back."),
            ("notice.calibration_lost_blind", vec![("noun", "@moon".to_string()), ("blind", "12".to_string())], "The Moon was lost for 12 s while calibrating, so the calibration was stopped and the mount too. Calibrate again when the target is back."),
            ("notice.calibration_lost_blind", vec![("noun", "@planet".to_string()), ("blind", "12".to_string())], "The planet was lost for 12 s while calibrating, so the calibration was stopped and the mount too. Calibrate again when the target is back."),
            ("notice.calibration_lost_blind", vec![("noun", "@target".to_string()), ("blind", "12".to_string())], "The target was lost for 12 s while calibrating, so the calibration was stopped and the mount too. Calibrate again when the target is back."),
            ("notice.calibration_lost_blind_kept", vec![("noun", "@sun".to_string()), ("blind", "12".to_string())], "The Sun was lost for 12 s while calibrating, so the calibration was stopped and the mount too. The calibration in use was kept."),
            ("notice.calibration_lost_blind_kept", vec![("noun", "@moon".to_string()), ("blind", "12".to_string())], "The Moon was lost for 12 s while calibrating, so the calibration was stopped and the mount too. The calibration in use was kept."),
            ("notice.calibration_lost_blind_kept", vec![("noun", "@planet".to_string()), ("blind", "12".to_string())], "The planet was lost for 12 s while calibrating, so the calibration was stopped and the mount too. The calibration in use was kept."),
            ("notice.calibration_lost_blind_kept", vec![("noun", "@target".to_string()), ("blind", "12".to_string())], "The target was lost for 12 s while calibrating, so the calibration was stopped and the mount too. The calibration in use was kept."),
            ("notice.calibration_lost_moved", vec![("noun", "@sun".to_string()), ("blind", "12".to_string())], "The Sun was lost for 12 s while calibrating, so the calibration was stopped and the mount too. The mount had been moved for the calibration and the Sun was not back in view, so it was not brought back: it may be off its place, centre it again before you calibrate. Calibrate again when the target is back."),
            ("notice.calibration_lost_moved", vec![("noun", "@moon".to_string()), ("blind", "12".to_string())], "The Moon was lost for 12 s while calibrating, so the calibration was stopped and the mount too. The mount had been moved for the calibration and the Moon was not back in view, so it was not brought back: it may be off its place, centre it again before you calibrate. Calibrate again when the target is back."),
            ("notice.calibration_lost_moved", vec![("noun", "@planet".to_string()), ("blind", "12".to_string())], "The planet was lost for 12 s while calibrating, so the calibration was stopped and the mount too. The mount had been moved for the calibration and the planet was not back in view, so it was not brought back: it may be off its place, centre it again before you calibrate. Calibrate again when the target is back."),
            ("notice.calibration_lost_moved", vec![("noun", "@target".to_string()), ("blind", "12".to_string())], "The target was lost for 12 s while calibrating, so the calibration was stopped and the mount too. The mount had been moved for the calibration and the target was not back in view, so it was not brought back: it may be off its place, centre it again before you calibrate. Calibrate again when the target is back."),
            ("notice.calibration_lost_moved_kept", vec![("noun", "@sun".to_string()), ("blind", "12".to_string())], "The Sun was lost for 12 s while calibrating, so the calibration was stopped and the mount too. The mount had been moved for the calibration and the Sun was not back in view, so it was not brought back: it may be off its place, centre it again before you calibrate. The calibration in use was kept."),
            ("notice.calibration_lost_moved_kept", vec![("noun", "@moon".to_string()), ("blind", "12".to_string())], "The Moon was lost for 12 s while calibrating, so the calibration was stopped and the mount too. The mount had been moved for the calibration and the Moon was not back in view, so it was not brought back: it may be off its place, centre it again before you calibrate. The calibration in use was kept."),
            ("notice.calibration_lost_moved_kept", vec![("noun", "@planet".to_string()), ("blind", "12".to_string())], "The planet was lost for 12 s while calibrating, so the calibration was stopped and the mount too. The mount had been moved for the calibration and the planet was not back in view, so it was not brought back: it may be off its place, centre it again before you calibrate. The calibration in use was kept."),
            ("notice.calibration_lost_moved_kept", vec![("noun", "@target".to_string()), ("blind", "12".to_string())], "The target was lost for 12 s while calibrating, so the calibration was stopped and the mount too. The mount had been moved for the calibration and the target was not back in view, so it was not brought back: it may be off its place, centre it again before you calibrate. The calibration in use was kept."),
            ("error.the_meridian_flip_did_not_finish", vec![("noun", "@sun".to_string()), ("blind", "12".to_string())], "the meridian flip did not finish cleanly: the recording is paused, not stopped (Resume continues it with the same names); check the Sun and resume it"),
            ("error.the_meridian_flip_did_not_finish", vec![("noun", "@moon".to_string()), ("blind", "12".to_string())], "the meridian flip did not finish cleanly: the recording is paused, not stopped (Resume continues it with the same names); check the Moon and resume it"),
            ("error.the_meridian_flip_did_not_finish", vec![("noun", "@planet".to_string()), ("blind", "12".to_string())], "the meridian flip did not finish cleanly: the recording is paused, not stopped (Resume continues it with the same names); check the planet and resume it"),
            ("error.the_meridian_flip_did_not_finish", vec![("noun", "@target".to_string()), ("blind", "12".to_string())], "the meridian flip did not finish cleanly: the recording is paused, not stopped (Resume continues it with the same names); check the target and resume it"),
            ("error.tracking_lost_for_too_long_guiding", vec![("noun", "@sun".to_string()), ("blind", "12".to_string())], "tracking lost for too long: guiding paused until the Sun is back"),
            ("error.tracking_lost_for_too_long_guiding", vec![("noun", "@moon".to_string()), ("blind", "12".to_string())], "tracking lost for too long: guiding paused until the Moon is back"),
            ("error.tracking_lost_for_too_long_guiding", vec![("noun", "@planet".to_string()), ("blind", "12".to_string())], "tracking lost for too long: guiding paused until the planet is back"),
            ("error.tracking_lost_for_too_long_guiding", vec![("noun", "@target".to_string()), ("blind", "12".to_string())], "tracking lost for too long: guiding paused until the target is back"),
            ("error.the_object_is_px_from_the_2", vec![("off_px", "250".to_string()), ("word", "@east".to_string()), ("centre_it", "centre it by hand".to_string())], "the object is 250 px from the middle of the sensor and the guiding calibration is not known to be for the east side of the pier the mount is on (measure it again on this side, or centre it by hand)"),
            ("error.the_object_is_px_from_the_2", vec![("off_px", "250".to_string()), ("word", "@west".to_string()), ("centre_it", "centre it by hand".to_string())], "the object is 250 px from the middle of the sensor and the guiding calibration is not known to be for the west side of the pier the mount is on (measure it again on this side, or centre it by hand)"),
            ("error.no_named_has_a_tag_yet", vec![("scope", "@camera".to_string()), ("full", "ZWO ASI533MC Pro".to_string())], "no camera named ZWO ASI533MC Pro has a tag yet"),
            ("error.another_already_uses_the_tag", vec![("scope", "@camera".to_string()), ("tag", "x".to_string())], "another camera already uses the tag x"),
            ("error.no_named_has_a_tag_yet", vec![("scope", "@setup".to_string()), ("full", "ZWO ASI533MC Pro".to_string())], "no setup named ZWO ASI533MC Pro has a tag yet"),
            ("error.another_already_uses_the_tag", vec![("scope", "@setup".to_string()), ("tag", "x".to_string())], "another setup already uses the tag x"),
        ];
        for (key, params, old) in table {
            assert_eq!(render(key, &params), old, "{key} {params:?}");
        }
    }

    #[test]
    fn a_term_has_a_bare_form_one_with_its_article_and_a_capitalised_one() {
        let p = [("b", term("sun")), ("m", term("mars"))];
        assert_eq!(fill("{b} {b_the} {b_The}", &p), "Sun the Sun The Sun");
        assert_eq!(fill("{m} {m_the} {m_The}", &p), "Mars Mars Mars");
    }

    #[test]
    fn a_value_that_only_looks_like_a_term_is_a_literal() {
        assert_eq!(term_id("@sun"), Some("sun"));
        assert_eq!(term_id("@nobody"), None);
        assert_eq!(term_id("sun"), None);
        assert_eq!(fill("{x} {x_the}", &[("x", "@nobody".to_string())]), "@nobody @nobody");
        // a plain parameter keeps its text in every form
        assert_eq!(fill("{x_the}", &[("x", "the Sun".to_string())]), "the Sun");
    }

    #[test]
    fn the_wire_params_hold_the_term_id() {
        let m = msg("error.the_pi_s_clock_is_not_3", &[("name", term("moon"))]);
        assert_eq!(m.params["name"], "@moon");
        assert!(m.text.contains("the position of the Moon may be off"));
    }

    #[test]
    fn a_missing_key_gives_the_key() {
        assert_eq!(render("no.such.key", &[]), "no.such.key");
    }

    #[test]
    fn braces_that_are_not_parameters_stay() {
        assert_eq!(fill(pick(&small(), "a.braces", None).unwrap(), &[]), "a { b } and {} stay");
    }

    #[test]
    fn the_catalog_is_well_formed() {
        for (k, v) in catalog() {
            assert!(!v.is_empty(), "{k} is empty");
            assert!(k.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_'), "{k}: a key is dotted lower-case words");
        }
    }

    /// Every key the code names exists in the catalog, and every `{name}` of a template is given by the call that uses it.
    #[test]
    fn every_key_in_the_code_is_in_the_catalog_with_its_parameters() {
        let mut files = Vec::new();
        fn walk(dir: &std::path::Path, files: &mut Vec<std::path::PathBuf>) {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() { walk(&p, files) } else if p.extension().is_some_and(|x| x == "rs") { files.push(p) }
            }
        }
        walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut files);
        let call = regex_lite_find_calls();
        let mut seen = 0;
        for f in files {
            let src = std::fs::read_to_string(&f).unwrap();
            for (key, names) in call(&src) {
                seen += 1;
                let base = key.clone();
                let variants = [base.clone(), format!("{base}_one"), format!("{base}_other")];
                let found: Vec<&String> = variants.iter().filter(|k| catalog().contains_key(*k)).collect();
                assert!(!found.is_empty(), "{}: the key {key} is not in data/messages.en.json", f.display());
                for k in found {
                    let t = &catalog()[k];
                    let mut rest = t.as_str();
                    while let Some(i) = rest.find('{') {
                        let after = &rest[i + 1..];
                        if let Some(j) = after.find('}') {
                            let n = &after[..j];
                            if !n.is_empty() && n.chars().all(|c| c.is_alphanumeric() || c == '_') {
                                assert!(names.iter().any(|x| x == n || n.strip_suffix("_the").or(n.strip_suffix("_The")) == Some(x.as_str())), "{}: {key} has {{{n}}} but the call does not give it ({names:?})", f.display());
                            }
                            rest = &after[j + 1..];
                        } else { break }
                    }
                }
            }
        }
        assert!(seen > 0, "no converted call found: the test looks for notice_key(..) and msg(..)");
    }

    /// (key, parameter names) of every `notice_key("level", "key", &[("a", ..), ..])` and `msg("key", &[..])` call in a source text.
    fn regex_lite_find_calls() -> impl Fn(&str) -> Vec<(String, Vec<String>)> {
        |src: &str| {
            let mut out = Vec::new();
            for needle in ["notice_key(", "msg(", "keyed("] {
                let mut from = 0;
                while let Some(i) = src[from..].find(needle) {
                    let at = from + i + needle.len();
                    from = at;
                    // not the definition, and not a longer name (`fn msg(`, `rmsg(`)
                    let before = src[..from - needle.len()].chars().last().unwrap_or(' ');
                    if before.is_alphanumeric() || before == '_' { continue }
                    let rest = &src[at..];
                    let line_start = src[..at].rfind('\n').map_or(0, |x| x + 1);
                    if src[line_start..at].contains("fn ") { continue }
                    let strings: Vec<&str> = rest.split('"').collect();
                    // the key is the first string literal that looks like a key (`notice.` or another dotted word): skip the level of notice_key
                    let mut key = None;
                    for (n, s) in strings.iter().enumerate() {
                        if n % 2 == 1 && s.contains('.') && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_') { key = Some(s.to_string()); break }
                        if n > 3 { break }
                    }
                    let Some(key) = key else { continue };
                    let end = rest.find(");").unwrap_or(rest.len());
                    let call = &rest[..end];
                    let names: Vec<String> = call.split("(\"").skip(1).filter_map(|p| p.split('"').next().map(str::to_string)).collect();
                    out.push((key, names));
                }
            }
            out
        }
    }
}
