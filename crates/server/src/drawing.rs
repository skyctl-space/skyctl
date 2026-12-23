//! A telescope drawing as declarative JSON (`skyctl.drawing/1` and `/2`, ADR 0091): the validator. The text comes from somebody else (an
//! AI assistant's answer), so it is data only (ADR 0070): parts and looks from fixed lists, millimetres within ranges, palette NAMES (never a
//! colour code), labels and the name cleaned. The cleaned drawing is REBUILT from the known fields, so nothing unknown is ever stored.

use crate::msg::{msg, msg as message, Msg};
// `message` is `msg` for a key that is a variable: the catalog test of `msg.rs` reads the literal calls only (the test below covers these).
use serde_json::{json, Map, Value};
use skyctl_core::{clean_text, TextLimit};

/// The most a pasted answer may weigh.
pub const MAX_BYTES: usize = 8192;
/// Levels of nesting below the drawing's own object (`side_focuser.parts[0].details[0]` is the fourth).
const MAX_DEPTH: usize = 4;
/// Problems listed at most: a hostile answer cannot make a huge reply.
const MAX_PROBLEMS: usize = 20;
const NAME_MAX: usize = 48;
const LABEL_MAX: usize = 24;

pub const SCHEMAS: [&str; 2] = ["skyctl.drawing/1", "skyctl.drawing/2"];
pub const TYPES: [&str; 6] = ["refractor", "sct", "maksutov", "newtonian", "ritchey_chretien", "other"];
pub const PARTS: [&str; 15] = ["dew_shield", "lens_cell", "corrector_cell", "tube", "rear_cell", "focuser_body", "helical_focuser", "drawtube", "adapter", "spacer", "field_flattener", "reducer", "coma_corrector", "visual_back", "rotation_ring"];
pub const PALETTE: [&str; 10] = ["black", "white", "grey", "silver", "red", "orange", "gold", "blue", "green", "carbon"];
pub const FINISHES: [&str; 7] = ["anodised", "matte", "gloss", "knurled", "grooved", "painted", "carbon"];
pub const DETAILS: [&str; 8] = ["gear_teeth", "engraved_scale", "dew_strap", "bevel", "holes", "logo", "fins", "clamp_knob"];
pub const TRAIN: [&str; 4] = ["rotator", "oag", "filter_wheel", "camera"];
const TOP_KEYS: [&str; 10] = ["schema", "name", "type", "style", "optical_tube", "side_focuser", "focus_motor", "mounting", "guiding", "train"];

/// A drawing that passed: the cleaned JSON, and what was ignored in it (never an error).
#[derive(Debug)]
pub struct Accepted {
    pub drawing: Value,
    pub ignored: Vec<Msg>,
}

/// Why a drawing was refused: the problems that stop it, then what was ignored.
#[derive(Debug)]
pub struct Refused {
    pub problems: Vec<Msg>,
    pub ignored: Vec<Msg>,
}

#[derive(Default)]
struct Check {
    problems: Vec<Msg>,
    ignored: Vec<Msg>,
    v2: bool,
}

/// What somebody else wrote, made short and harmless, to quote it back in a message.
fn quote(s: &str) -> String {
    plain(s, 30)
}

/// `clean_text`, without the characters that could read as markup or JSON (ADR 0091).
fn plain(s: &str, max: usize) -> String {
    let stripped: String = s.chars().take(1000).filter(|c| !matches!(c, '<' | '>' | '{' | '}' | '[' | ']' | '`' | '\\')).collect();
    clean_text(&stripped, TextLimit { chars: max, bytes: max * 4 })
}

fn shown(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => quote(s),
        Some(v) => quote(&v.to_string()),
        None => "-".into(),
    }
}

fn depth(v: &Value) -> usize {
    match v {
        Value::Array(a) => 1 + a.iter().map(depth).max().unwrap_or(0),
        Value::Object(o) => 1 + o.values().map(depth).max().unwrap_or(0),
        _ => 0,
    }
}

fn number_text(v: f64) -> String {
    if v.abs() < 1e7 { format!("{}", (v * 100.0).round() / 100.0) } else { format!("{v:e}") }
}

impl Check {
    fn problem(&mut self, key: &str, params: &[(&str, String)]) {
        if self.problems.len() < MAX_PROBLEMS {
            self.problems.push(message(key, params));
        }
    }

    fn ignore(&mut self, at: &str, field: &str) {
        if self.ignored.len() < MAX_PROBLEMS {
            self.ignored.push(msg("drawing.ignored", &[("at", at.to_string()), ("field", quote(field))]));
        }
    }

    /// The object at `at`, with every field that is not in `known` noted as ignored.
    fn object<'a>(&mut self, v: &'a Value, at: &str, known: &[&str]) -> Option<&'a Map<String, Value>> {
        let Some(o) = v.as_object() else {
            self.problem("drawing.not_object", &[("at", at.to_string())]);
            return None;
        };
        for k in o.keys() {
            if !known.contains(&k.as_str()) {
                self.ignore(at, k);
            }
        }
        Some(o)
    }

    fn number(&mut self, v: Option<&Value>, at: &str, min: f64, max: f64) -> Option<f64> {
        let Some(n) = v.and_then(Value::as_f64).filter(|n| n.is_finite()) else {
            self.problem("drawing.number", &[("at", at.to_string())]);
            return None;
        };
        if n < min || n > max {
            self.problem("drawing.range", &[("at", at.to_string()), ("value", number_text(n)), ("min", number_text(min)), ("max", number_text(max))]);
            return None;
        }
        Some(n)
    }

    /// One of `list`, else a problem that names the list.
    fn one_of(&mut self, v: Option<&Value>, at: &str, list: &[&str]) -> Option<String> {
        match v.and_then(Value::as_str) {
            Some(s) if list.contains(&s) => Some(s.to_string()),
            _ => {
                self.problem("drawing.choice", &[("at", at.to_string()), ("value", shown(v)), ("list", list.join(", "))]);
                None
            }
        }
    }

    /// A look field (`/2` only): a palette name, or `accent`.
    fn colour(&mut self, o: &Map<String, Value>, key: &str, at: &str, out: &mut Map<String, Value>) {
        let Some(v) = o.get(key) else { return };
        let at = format!("{at}.{key}");
        if !self.v2 {
            return self.problem("drawing.needs_v2", &[("at", at)]);
        }
        match v.as_str() {
            Some(s) if PALETTE.contains(&s) || s == "accent" => {
                out.insert(key.into(), json!(s));
            }
            _ => self.problem("drawing.colour", &[("at", at), ("value", shown(Some(v))), ("list", format!("{}, accent", PALETTE.join(", ")))]),
        }
    }

    fn part(&mut self, v: &Value, at: &str) -> Option<(Value, f64)> {
        let o = self.object(v, at, &["part", "length_mm", "diameter_mm", "diameter_back_mm", "label", "colour", "finish", "details"])?;
        let mut out = Map::new();
        let part = self.one_of(o.get("part"), &format!("{at}.part"), &PARTS);
        if let Some(p) = &part {
            out.insert("part".into(), json!(p));
        }
        let length = self.number(o.get("length_mm"), &format!("{at}.length_mm"), 1.0, 1500.0);
        out.insert("length_mm".into(), json!(length));
        out.insert("diameter_mm".into(), json!(self.number(o.get("diameter_mm"), &format!("{at}.diameter_mm"), 10.0, 600.0)));
        if let Some(b) = o.get("diameter_back_mm") {
            out.insert("diameter_back_mm".into(), json!(self.number(Some(b), &format!("{at}.diameter_back_mm"), 10.0, 600.0)));
        }
        if let Some(l) = o.get("label") {
            match l.as_str() {
                Some(s) => {
                    let l = plain(s, LABEL_MAX);
                    if !l.is_empty() {
                        out.insert("label".into(), json!(l));
                    }
                }
                None => self.problem("drawing.text", &[("at", format!("{at}.label"))]),
            }
        }
        self.colour(o, "colour", at, &mut out);
        if let Some(f) = o.get("finish") {
            if !self.v2 {
                self.problem("drawing.needs_v2", &[("at", format!("{at}.finish"))]);
            } else if let Some(f) = self.one_of(Some(f), &format!("{at}.finish"), &FINISHES) {
                out.insert("finish".into(), json!(f));
            }
        }
        if let Some(d) = o.get("details") {
            let ok = d.as_array().filter(|a| a.len() <= 4 && a.iter().all(|x| x.as_str().is_some_and(|s| DETAILS.contains(&s))));
            match ok {
                _ if !self.v2 => self.problem("drawing.needs_v2", &[("at", format!("{at}.details"))]),
                Some(a) => {
                    out.insert("details".into(), Value::Array(a.clone()));
                }
                None => self.problem("drawing.details", &[("at", format!("{at}.details")), ("list", DETAILS.join(", "))]),
            }
        }
        Some((Value::Object(out), length.unwrap_or(0.0)))
    }

    /// 1 to `max` parts; the cleaned list and the sum of the lengths.
    fn parts(&mut self, v: Option<&Value>, at: &str, max: usize) -> (Vec<Value>, f64) {
        let Some(a) = v.and_then(Value::as_array).filter(|a| !a.is_empty()) else {
            self.problem("drawing.parts_missing", &[("at", at.to_string())]);
            return (vec![], 0.0);
        };
        if a.len() > max {
            self.problem("drawing.too_many", &[("at", at.to_string()), ("value", a.len().to_string()), ("max", max.to_string())]);
        }
        let mut total = 0.0;
        let out = a.iter().take(max).enumerate().filter_map(|(i, p)| self.part(p, &format!("{at}[{}]", i + 1))).map(|(p, l)| { total += l; p }).collect();
        (out, total)
    }

    fn mounting(&mut self, v: &Value, total: f64) -> Value {
        let mut out = Map::new();
        let at = "mounting";
        let Some(o) = self.object(v, at, &["rings_at_mm", "ring_width_mm", "ring_style", "ring_colour", "handle", "handle_colour", "dovetail"]) else { return Value::Object(out) };
        if let Some(r) = o.get("rings_at_mm") {
            match r.as_array().filter(|a| a.len() <= 3) {
                Some(a) => {
                    let rings: Vec<f64> = a.iter().enumerate().filter_map(|(i, x)| self.number(Some(x), &format!("{at}.rings_at_mm[{}]", i + 1), 0.0, total)).collect();
                    out.insert("rings_at_mm".into(), json!(rings));
                }
                None => self.problem("drawing.rings", &[("at", format!("{at}.rings_at_mm"))]),
            }
        }
        if let Some(w) = o.get("ring_width_mm") {
            out.insert("ring_width_mm".into(), json!(self.number(Some(w), &format!("{at}.ring_width_mm"), 5.0, 60.0)));
        }
        if let Some(s) = o.get("ring_style") {
            if !self.v2 {
                self.problem("drawing.needs_v2", &[("at", format!("{at}.ring_style"))]);
            } else if let Some(s) = self.one_of(Some(s), &format!("{at}.ring_style"), &["clamp", "tube_ring"]) {
                out.insert("ring_style".into(), json!(s));
            }
        }
        self.colour(o, "ring_colour", at, &mut out);
        self.colour(o, "handle_colour", at, &mut out);
        if let Some(h) = o.get("handle") {
            match h.as_bool() {
                Some(b) => {
                    out.insert("handle".into(), json!(b));
                }
                None => self.problem("drawing.choice", &[("at", format!("{at}.handle")), ("value", shown(Some(h))), ("list", "true, false".into())]),
            }
        }
        if let Some(d) = o.get("dovetail") {
            let at = "mounting.dovetail";
            if let Some(d) = self.object(d, at, &["from_mm", "to_mm", "kind", "colour"]) {
                let mut dv = Map::new();
                let from = self.number(d.get("from_mm"), &format!("{at}.from_mm"), 0.0, total);
                let to = self.number(d.get("to_mm"), &format!("{at}.to_mm"), 0.0, total);
                if let (Some(f), Some(t)) = (from, to) {
                    if f >= t {
                        self.problem("drawing.order", &[("at", at.to_string())]);
                    }
                }
                dv.insert("from_mm".into(), json!(from));
                dv.insert("to_mm".into(), json!(to));
                if let Some(k) = self.one_of(d.get("kind"), &format!("{at}.kind"), &["vixen", "losmandy"]) {
                    dv.insert("kind".into(), json!(k));
                }
                self.colour(d, "colour", at, &mut dv);
                out.insert("dovetail".into(), Value::Object(dv));
            }
        }
        Value::Object(out)
    }

    fn guiding(&mut self, v: &Value) -> Value {
        let mut out = Map::new();
        let Some(o) = self.object(v, "guiding", &["kind", "guide_scope"]) else { return Value::Object(out) };
        let Some(kind) = self.one_of(o.get("kind"), "guiding.kind", &["guide_scope", "oag", "none"]) else { return Value::Object(out) };
        out.insert("kind".into(), json!(kind));
        if kind == "guide_scope" {
            let at = "guiding.guide_scope";
            let Some(g) = o.get("guide_scope") else {
                self.problem("drawing.not_object", &[("at", at.to_string())]);
                return Value::Object(out);
            };
            if let Some(g) = self.object(g, at, &["aperture_mm", "length_mm", "on", "colour", "accent", "ring_colour"]) {
                let mut gs = Map::new();
                gs.insert("aperture_mm".into(), json!(self.number(g.get("aperture_mm"), &format!("{at}.aperture_mm"), 20.0, 120.0)));
                gs.insert("length_mm".into(), json!(self.number(g.get("length_mm"), &format!("{at}.length_mm"), 80.0, 600.0)));
                if let Some(on) = g.get("on") {
                    if let Some(on) = self.one_of(Some(on), &format!("{at}.on"), &["handle", "shoe", "rings"]) {
                        gs.insert("on".into(), json!(on));
                    }
                }
                for k in ["colour", "accent", "ring_colour"] {
                    self.colour(g, k, at, &mut gs);
                }
                out.insert("guide_scope".into(), Value::Object(gs));
            }
        }
        Value::Object(out)
    }

    fn drawing(&mut self, o: &Map<String, Value>) -> Value {
        for k in o.keys() {
            if !TOP_KEYS.contains(&k.as_str()) && self.ignored.len() < MAX_PROBLEMS {
                self.ignored.push(msg("drawing.ignored_top", &[("field", quote(k)), ("list", TOP_KEYS.join(", "))]));
            }
        }
        let mut out = Map::new();
        let schema = o.get("schema").and_then(Value::as_str).filter(|s| SCHEMAS.contains(s));
        match schema {
            Some(s) => {
                self.v2 = s == SCHEMAS[1];
                out.insert("schema".into(), json!(s));
            }
            None => self.problem("drawing.schema", &[("value", shown(o.get("schema"))), ("list", SCHEMAS.join(", "))]),
        }
        if let Some(n) = o.get("name") {
            match n.as_str() {
                Some(s) => {
                    out.insert("name".into(), json!(plain(s, NAME_MAX)));
                }
                None => self.problem("drawing.text", &[("at", "name".into())]),
            }
        }
        let kind = self.one_of(o.get("type"), "type", &TYPES);
        if let Some(k) = &kind {
            out.insert("type".into(), json!(k));
        }
        if let Some(s) = o.get("style") {
            if !self.v2 {
                self.problem("drawing.needs_v2", &[("at", "style".into())]);
            } else if let Some(s) = self.object(s, "style", &["accent", "shading"]) {
                let mut st = Map::new();
                if let Some(a) = s.get("accent") {
                    if let Some(a) = self.one_of(Some(a), "style.accent", &PALETTE) {
                        st.insert("accent".into(), json!(a));
                    }
                }
                if let Some(h) = s.get("shading") {
                    if let Some(h) = self.one_of(Some(h), "style.shading", &["soft", "flat"]) {
                        st.insert("shading".into(), json!(h));
                    }
                }
                out.insert("style".into(), Value::Object(st));
            }
        }
        let (tube, total) = self.parts(o.get("optical_tube"), "optical_tube", 16);
        if !tube.is_empty() && self.problems.is_empty() && !(60.0..=3000.0).contains(&total) {
            self.problem("drawing.total", &[("value", number_text(total))]);
        }
        out.insert("optical_tube".into(), Value::Array(tube));
        // positions along the tube are checked against its length (the widest allowed while the tube itself is wrong)
        let total = if (60.0..=3000.0).contains(&total) { total } else { 3000.0 };
        if let Some(s) = o.get("side_focuser") {
            if kind.as_deref().is_some_and(|k| k != "newtonian") {
                self.problem("drawing.side_focuser", &[]);
            } else if let Some(s) = self.object(s, "side_focuser", &["at_mm", "parts"]) {
                let at_mm = self.number(s.get("at_mm"), "side_focuser.at_mm", 0.0, total);
                let (parts, _) = self.parts(s.get("parts"), "side_focuser.parts", 6);
                out.insert("side_focuser".into(), json!({ "at_mm": at_mm, "parts": parts }));
            }
        }
        if let Some(m) = o.get("focus_motor") {
            if let Some(m) = self.object(m, "focus_motor", &["at_mm", "side", "drive"]) {
                let mut fm = Map::new();
                fm.insert("at_mm".into(), json!(self.number(m.get("at_mm"), "focus_motor.at_mm", 0.0, total)));
                if let Some(s) = m.get("side") {
                    if let Some(s) = self.one_of(Some(s), "focus_motor.side", &["below", "above"]) {
                        fm.insert("side".into(), json!(s));
                    }
                }
                if let Some(d) = self.one_of(m.get("drive"), "focus_motor.drive", &["knob", "belt", "direct"]) {
                    fm.insert("drive".into(), json!(d));
                }
                out.insert("focus_motor".into(), Value::Object(fm));
            }
        }
        if let Some(m) = o.get("mounting") {
            let m = self.mounting(m, total);
            out.insert("mounting".into(), m);
        }
        let guiding = o.get("guiding").map(|g| self.guiding(g));
        let oag = guiding.as_ref().is_some_and(|g| g["kind"] == "oag");
        if let Some(g) = guiding {
            out.insert("guiding".into(), g);
        }
        match o.get("train") {
            None => {
                if oag {
                    self.problem("drawing.oag_train", &[]);
                }
            }
            Some(t) => {
                let list: Option<Vec<&str>> = t.as_array().filter(|a| a.len() <= 6).and_then(|a| a.iter().map(|x| x.as_str().filter(|s| TRAIN.contains(s))).collect());
                match list {
                    None => self.problem("drawing.train", &[("list", TRAIN.join(", "))]),
                    Some(l) if l.iter().enumerate().any(|(i, x)| l[..i].contains(x)) => self.problem("drawing.train", &[("list", TRAIN.join(", "))]),
                    Some(l) if l.contains(&"camera") && l.last() != Some(&"camera") => self.problem("drawing.camera_last", &[]),
                    Some(l) => {
                        if oag && !l.contains(&"oag") {
                            self.problem("drawing.oag_train", &[]);
                        }
                        out.insert("train".into(), json!(l));
                    }
                }
            }
        }
        Value::Object(out)
    }
}

/// Reads the first `{ ... }` of `text` (an assistant's chatter around it does no harm) and checks it.
pub fn validate(text: &str) -> Result<Accepted, Refused> {
    let refuse = |m: Msg| Refused { problems: vec![m], ignored: vec![] };
    if text.len() > MAX_BYTES {
        return Err(refuse(msg("drawing.too_big", &[("value", text.len().to_string()), ("max", MAX_BYTES.to_string())])));
    }
    let block = match (text.find('{'), text.rfind('}')) {
        (Some(a), Some(b)) if a < b => &text[a..=b],
        _ => return Err(refuse(msg("drawing.no_json", &[]))),
    };
    let v: Value = match serde_json::from_str(block) {
        Ok(v) => v,
        Err(e) => return Err(refuse(msg("drawing.bad_json", &[("line", e.line().to_string()), ("column", e.column().to_string())]))),
    };
    let Some(o) = v.as_object() else { return Err(refuse(msg("drawing.no_json", &[]))) };
    if depth(&v) > MAX_DEPTH + 1 {
        return Err(refuse(msg("drawing.too_deep", &[("max", MAX_DEPTH.to_string())])));
    }
    let mut c = Check::default();
    let drawing = c.drawing(o);
    if c.problems.is_empty() {
        Ok(Accepted { drawing, ignored: c.ignored })
    } else {
        Err(Refused { problems: c.problems, ignored: c.ignored })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REDCAT: &str = include_str!("../tests/fixtures/drawing/redcat71-gen1.json");
    const BUILTINS: [(&str, &str); 4] = [
        ("refractor", include_str!("../../../web/src/drawing/builtin/refractor.json")),
        ("sct", include_str!("../../../web/src/drawing/builtin/sct.json")),
        ("maksutov", include_str!("../../../web/src/drawing/builtin/maksutov.json")),
        ("newtonian", include_str!("../../../web/src/drawing/builtin/newtonian.json")),
    ];
    /// The mockup's broken answer (`spec_draw.py`, `BROKEN_TEXT`).
    const BROKEN: &str = r##"Sure! Here is the drawing for your RedCat 71:
```json
{
  "schema": "skyctl.drawing/2",
  "name": "RedCat 71 <b>WIFD</b>",
  "type": "refractor",
  "colour": "red",
  "optical_tube": [
    {"part": "dew_shield", "length_mm": 110, "diameter_mm": 98, "colour": "#ff2200"},
    {"part": "lens hood", "length_mm": 20, "diameter_mm": 96},
    {"part": "tube", "length_mm": 170, "diameter_mm": 1200},
    {"part": "helical_focuser", "length_mm": 55, "diameter_mm": 94}
  ],
  "focus_motor": {"at_mm": 330, "side": "below", "drive": "gear"},
  "guiding": {"kind": "oag"},
  "train": ["filter_wheel", "camera"]
}
```"##;

    fn texts(m: &[Msg]) -> String {
        m.iter().map(|m| m.text.clone()).collect::<Vec<_>>().join("\n")
    }

    fn minimal() -> Value {
        json!({ "schema": "skyctl.drawing/2", "type": "refractor", "optical_tube": [{ "part": "tube", "length_mm": 300, "diameter_mm": 90 }] })
    }

    fn refused(v: Value) -> String {
        let t = texts(&validate(&v.to_string()).expect_err("must be refused").problems);
        for p in ["{at}", "{value}", "{list}", "{field}", "{min}", "{max}"] {
            assert!(!t.contains(p), "a parameter was not given: {t}");
        }
        t
    }

    #[test]
    fn every_problem_key_is_in_the_catalog() {
        let src = include_str!("drawing.rs");
        let keys: Vec<&str> = src.split('"').filter(|s| s.strip_prefix("drawing.").is_some_and(|k| !k.is_empty() && k != "rs" && k.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'))).collect();
        assert!(keys.len() > 20);
        for k in keys {
            assert_ne!(crate::msg::render(k, &[]), k, "not in data/messages.en.json");
        }
    }

    #[test]
    fn the_redcat_and_the_built_ins_pass_unchanged_in_meaning() {
        let r = validate(REDCAT).unwrap();
        assert!(r.ignored.is_empty(), "{}", texts(&r.ignored));
        // the cleaned drawing is the same drawing (numbers become floats)
        assert_eq!(r.drawing["optical_tube"].as_array().unwrap().len(), 6);
        assert_eq!(r.drawing["mounting"]["dovetail"]["kind"], "vixen");
        assert_eq!(r.drawing["guiding"]["guide_scope"]["accent"], "gold");
        for (kind, text) in BUILTINS {
            let a = validate(text).unwrap_or_else(|e| panic!("{kind}: {}", texts(&e.problems)));
            assert!(a.ignored.is_empty(), "{kind}: {}", texts(&a.ignored));
            assert_eq!(a.drawing["type"], kind);
            // validating what was accepted accepts it again
            assert_eq!(validate(&a.drawing.to_string()).unwrap().drawing, a.drawing);
        }
    }

    #[test]
    fn the_broken_answer_is_explained_in_plain_words() {
        let r = validate(BROKEN).unwrap_err();
        let t = texts(&r.problems);
        for want in [
            "optical_tube[1].colour: \"#ff2200\" is not in the palette. Use one of: black",
            "optical_tube[2].part: \"lens hood\" is not one of: dew_shield",
            "optical_tube[3].diameter_mm: 1200 mm is outside 10 to 600 mm",
            "focus_motor.drive: \"gear\" is not one of: knob, belt, direct",
            "\"train\" must include \"oag\"",
        ] {
            assert!(t.contains(want), "missing {want:?} in\n{t}");
        }
        assert!(texts(&r.ignored).contains("\"colour\" is not part of a drawing; it was ignored"));
        assert!(r.problems.iter().all(|p| p.key.starts_with("drawing.")));
    }

    #[test]
    fn hostile_text_is_data_and_is_cleaned() {
        let mut d = minimal();
        d["name"] = json!("<img src=x onerror=alert(1)>\u{202e}\u{0}{}[]`\\ and a very very very very very very long tail");
        d["optical_tube"][0]["label"] = json!("</script><script>x</script>\n\u{1b}[31m");
        d["__proto__"] = json!({ "polluted": true });
        d["style"] = json!({ "accent": "red", "css": "body{display:none}", "url": "https://example.invalid/x" });
        d["optical_tube"][0]["svg"] = json!("<svg onload=alert(1)>");
        let a = validate(&d.to_string()).unwrap();
        let out = a.drawing.to_string();
        for bad in ["<", ">", "script>", "example.invalid", "onload", "__proto__", "polluted", "\\u", "`"] {
            assert!(!out.contains(bad), "{bad} survived in {out}");
        }
        assert!(a.drawing["name"].as_str().unwrap().chars().count() <= NAME_MAX);
        assert!(a.drawing["optical_tube"][0]["label"].as_str().unwrap().chars().count() <= LABEL_MAX);
        assert!(a.ignored.len() >= 3, "{}", texts(&a.ignored));
    }

    #[test]
    fn markup_colours_and_urls_are_refused_where_a_value_is_expected() {
        for bad in ["#ff0000", "rgb(0,255,0)", "url(https://example.invalid/a)", "var(--accent)", "red;} body{display:none", "Red", ""] {
            let mut d = minimal();
            d["optical_tube"][0]["colour"] = json!(bad);
            assert!(refused(d).contains("not in the palette"), "{bad}");
        }
        for (field, value) in [("finish", json!("expression(alert(1))")), ("part", json!("<script>")), ("details", json!(["bevel", "<b>"])), ("details", json!(["bevel", "bevel", "bevel", "bevel", "bevel"])), ("label", json!({ "a": 1 }))] {
            let mut d = minimal();
            d["optical_tube"][0][field] = value.clone();
            let t = refused(d);
            assert!(!t.contains('<'), "a message quotes markup: {t}");
        }
    }

    #[test]
    fn limits_hold() {
        let big = format!("{{\"name\": \"{}\"}}", "x".repeat(MAX_BYTES));
        assert!(texts(&validate(&big).unwrap_err().problems).contains("at most 8192 bytes"));
        for text in ["", "hello", "}{", "[1,2]"] {
            assert!(validate(text).is_err(), "{text}");
        }
        assert!(texts(&validate("{\n  \"a\" 1}").unwrap_err().problems).contains("line 2"));
        // numbers that are no numbers
        for bad in ["NaN", "Infinity", "1e999"] {
            assert!(validate(&minimal().to_string().replace("300", bad)).is_err(), "{bad}");
        }
        for bad in [json!("300"), json!(null), json!(true), json!(0), json!(-5), json!(1501), json!(1e300)] {
            let mut d = minimal();
            d["optical_tube"][0]["length_mm"] = bad;
            refused(d);
        }
        // deep nesting, also where it would be ignored
        let deep = format!("{{\"x\": {}1{}}}", "[".repeat(6), "]".repeat(6));
        assert!(texts(&validate(&deep).unwrap_err().problems).contains("levels"));
        let very_deep = format!("{{\"x\": {}{}}}", "[".repeat(4000), "]".repeat(4000));
        assert!(validate(&very_deep).is_err(), "no stack overflow");
        // too many parts, a tube too short and too long
        let part = json!({ "part": "tube", "length_mm": 1000, "diameter_mm": 90 });
        let mut d = minimal();
        d["optical_tube"] = Value::Array(vec![part.clone(); 17]);
        assert!(refused(d).contains("at most 16"));
        let mut d = minimal();
        d["optical_tube"] = Value::Array(vec![part; 4]);
        assert!(refused(d).contains("4000 mm"));
        let mut d = minimal();
        d["optical_tube"][0]["length_mm"] = json!(10);
        assert!(refused(d).contains("60 to 3000"));
        // a thousand unknown keys do not make a huge reply
        let mut d = minimal();
        for i in 0..400 {
            d[format!("k{i}")] = json!(1);
        }
        assert!(validate(&d.to_string()).unwrap().ignored.len() <= MAX_PROBLEMS);
    }

    #[test]
    fn the_rules_between_the_fields() {
        let with = |k: &str, v: Value| {
            let mut d = minimal();
            d[k] = v;
            d
        };
        assert!(refused(with("schema", json!("skyctl.drawing/3"))).contains("schema"));
        assert!(refused(with("train", json!(["camera", "filter_wheel"]))).contains("camera is the last"));
        assert!(refused(with("train", json!(["camera", "camera"]))).contains("train"));
        assert!(refused(with("train", json!(["mount"]))).contains("train"));
        assert!(refused(with("guiding", json!({ "kind": "oag" }))).contains("oag"));
        assert!(refused(with("guiding", json!({ "kind": "guide_scope" }))).contains("guiding.guide_scope"));
        assert!(refused(with("side_focuser", json!({ "at_mm": 10, "parts": [] }))).contains("newtonian"));
        assert!(refused(with("mounting", json!({ "rings_at_mm": [301] }))).contains("outside"));
        assert!(refused(with("mounting", json!({ "rings_at_mm": [1, 2, 3, 4] }))).contains("3"));
        assert!(refused(with("mounting", json!({ "dovetail": { "from_mm": 200, "to_mm": 100, "kind": "vixen" } }))).contains("from_mm"));
        // the look needs /2
        let mut d = minimal();
        d["schema"] = json!("skyctl.drawing/1");
        d["optical_tube"][0]["colour"] = json!("red");
        assert!(refused(d).contains("skyctl.drawing/2"));
    }
}
