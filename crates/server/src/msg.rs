//! The server's messages as a key, parameters and English text (ADR 0052).
//!
//! The server never translates. A notice, a status error or an error response may carry a stable `key` and `params` next to its English
//! `text`; the page translates by key and falls back to the text. The English comes from ONE catalog (`data/messages.en.json`: key to a
//! template with `{name}` parameters, and `key_one` / `key_other` variants chosen by a `count` parameter), so the English the API shows and
//! the English the page shows when it has no translation are the same string, and the catalog is the file a translator reads.
//!
//! Parameters are strings (what the code printed before), inserted as they are: a number that needs a given number of decimals is
//! formatted by the caller. A parameter that is free text of someone else's (an operating-system error, a device's reply) is inserted
//! as it is by the translation too.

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
                match params.iter().find(|(k, _)| *k == name) {
                    Some((_, v)) => out.push_str(v),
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
    if let Ok(mut t) = keyed_table().lock() {
        if t.len() >= 256 {
            t.clear();
        }
        t.insert(text.clone(), (key.to_string(), params_object(params)));
    }
    text
}

/// The key and parameters that made this text, when it was made by `keyed` lately.
pub fn lookup(text: &str) -> Option<(String, Map<String, Value>)> {
    keyed_table().lock().ok()?.get(text).cloned()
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
                                assert!(names.iter().any(|x| x == n), "{}: {key} has {{{n}}} but the call does not give it ({names:?})", f.display());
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
