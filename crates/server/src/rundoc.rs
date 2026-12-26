//! The sequence document of a deep-sky run (docs/project/deep-sky/sequencer.md, "The document and the run"; ADR 0080).
//!
//! One versioned JSON document: `schema_version`, a stable id on every node, and everything this build does not know kept as it was read (an
//! unknown node kind, an unknown field on a node or on the document), so an older box never strips what a newer editor wrote and a document saved
//! here can still be read there. A document of a NEWER schema is never read into these types and never rewritten (`parse` says `Newer`; the
//! file stays as it is). Nothing here moves a device or touches the disk: the run folder is `runstore.rs`. Built ahead of the sequencer (PR S1
//! of persistent-run-testing.md), so nothing calls it yet.

#![allow(dead_code)]

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering};

/// The schema this build writes and reads. A bigger number in a file is `DocError::Newer`.
pub const SCHEMA_VERSION: u32 = 1;

/// The node kinds this build knows (sequencer.md: containers and instructions). Any other kind is kept and cannot be started.
pub const CONTAINER_KINDS: &[&str] = &["sequential", "parallel", "if", "loop", "target"];
pub const INSTRUCTION_KINDS: &[&str] = &[
    "expose", "switch_filter", "cool_camera", "warm_camera", "slew", "slew_center", "solve_sync", "rotate", "park", "unpark", "home", "set_tracking",
    "start_guiding", "stop_guiding", "dither", "autofocus", "move_focuser", "flats", "darks", "wait_until", "wait_for", "notify", "run_script",
    "set_switch", "recover", "save_checkpoint", "annotation",
];

/// The kinds of a trigger (sequencer.md, "Trigger order, fixed"): they sit in `Document::triggers`, not in the areas.
pub const TRIGGER_KINDS: &[&str] = &["meridian_flip", "recentre", "autofocus", "dither", "reconnect", "on_unsafe"];

pub fn is_known_kind(kind: &str) -> bool {
    CONTAINER_KINDS.contains(&kind) || INSTRUCTION_KINDS.contains(&kind) || TRIGGER_KINDS.contains(&kind)
}

/// One node of the tree. `kind` is a string, not an enum, so a kind from a newer build survives a load and a save; whatever else the node carries
/// (coordinates, a plan, constraints, triggers, a disabled flag) is in `fields`, untouched.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Node {
    /// Stable for the life of the node (edits, undo, the run's journal point at it). Empty only before `ensure_ids`.
    #[serde(default)]
    pub id: String,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Node>,
    #[serde(flatten)]
    pub fields: Map<String, Value>,
}

/// The document: the three areas and the global triggers, each a list of nodes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Document {
    pub schema_version: u32,
    /// Counts up with every edit of a run ("each edit is a new revision").
    #[serde(default)]
    pub revision: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default)]
    pub start: Vec<Node>,
    #[serde(default)]
    pub targets: Vec<Node>,
    /// The finally: it also runs after *Skip to End*.
    #[serde(default)]
    pub end: Vec<Node>,
    #[serde(default)]
    pub triggers: Vec<Node>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum DocError {
    /// Not JSON, or not a document (the reason is for the log and the notice; the file is left alone).
    Damaged(String),
    /// Written by a newer build: never read further, never rewritten.
    Newer { found: u64, known: u32 },
}

impl std::fmt::Display for DocError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DocError::Damaged(why) => write!(f, "the sequence document cannot be read: {why}"),
            DocError::Newer { found, known } => write!(f, "the sequence document is of schema {found}, this version of SkyCtl knows up to {known}"),
        }
    }
}

impl Document {
    pub fn new() -> Document {
        Document { schema_version: SCHEMA_VERSION, revision: 1, name: None, start: vec![], targets: vec![], end: vec![], triggers: vec![], extra: Map::new() }
    }

    /// Reads a document. The schema version is looked at first, on the bare JSON, so a newer document is refused whatever else it holds.
    pub fn parse(bytes: &[u8]) -> Result<Document, DocError> {
        let v: Value = serde_json::from_slice(bytes).map_err(|e| DocError::Damaged(crate::skystore::json_error(&e)))?;
        let obj = v.as_object().ok_or_else(|| DocError::Damaged("not a JSON object".into()))?;
        let found = obj
            .get("schema_version")
            .and_then(Value::as_u64)
            .ok_or_else(|| DocError::Damaged("no schema_version".into()))?;
        if found == 0 {
            return Err(DocError::Damaged("schema_version 0".into()));
        }
        if found > SCHEMA_VERSION as u64 {
            return Err(DocError::Newer { found, known: SCHEMA_VERSION });
        }
        serde_json::from_value(v).map_err(|e| DocError::Damaged(crate::skystore::json_error(&e)))
    }

    pub fn to_vec(&self) -> Vec<u8> {
        serde_json::to_vec_pretty(self).unwrap_or_default()
    }

    /// Every node, depth first, areas in order (start, targets, end, triggers).
    pub fn walk(&self) -> Vec<&Node> {
        fn go<'a>(n: &'a Node, out: &mut Vec<&'a Node>) {
            out.push(n);
            for c in &n.children {
                go(c, out);
            }
        }
        let mut out = Vec::new();
        for n in self.start.iter().chain(&self.targets).chain(&self.end).chain(&self.triggers) {
            go(n, &mut out);
        }
        out
    }

    pub fn find(&self, id: &str) -> Option<&Node> {
        self.walk().into_iter().find(|n| n.id == id)
    }

    /// Gives an id to every node that has none (a document made by hand or by the Target form), by `mint`. Returns how many were given.
    pub fn ensure_ids(&mut self, mint: &mut dyn FnMut() -> String) -> usize {
        fn go(n: &mut Node, mint: &mut dyn FnMut() -> String, count: &mut usize) {
            if n.id.is_empty() {
                n.id = mint();
                *count += 1;
            }
            for c in &mut n.children {
                go(c, mint, count);
            }
        }
        let mut count = 0;
        for n in self.start.iter_mut().chain(&mut self.targets).chain(&mut self.end).chain(&mut self.triggers) {
            go(n, mint, &mut count);
        }
        count
    }

    /// The JSON Schema of the document (what the editor and the API's description are built from).
    pub fn json_schema() -> Value {
        serde_json::to_value(schemars::schema_for!(Document)).unwrap_or(Value::Null)
    }
}

impl Default for Document {
    fn default() -> Self {
        Document::new()
    }
}

/// A new node id, unique in the process and, with the clock, between runs of it (`n_` and 16 hex digits).
pub fn mint_id() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("n_{:016x}", nanos.rotate_left(17) ^ n.wrapping_mul(0x9E37_79B9_7F4A_7C15))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    /// Refuses Start (there is no "start anyway").
    Blocking,
    /// Read and logged.
    Warning,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Issue {
    pub severity: Severity,
    /// The node's id ("" for the document).
    pub node: String,
    /// A stable code, the key of the sentence the page will show.
    pub code: &'static str,
}

/// What stops a start: a node with no id or an id used twice, a kind this build does not know. A document with an unknown kind still loads and
/// saves (it is kept); it just cannot be started here.
pub fn validate(doc: &Document) -> Vec<Issue> {
    let mut issues = Vec::new();
    let mut seen = HashSet::new();
    for n in doc.walk() {
        if n.id.is_empty() {
            issues.push(Issue { severity: Severity::Blocking, node: String::new(), code: "node_without_id" });
        } else if !seen.insert(n.id.as_str()) {
            issues.push(Issue { severity: Severity::Blocking, node: n.id.clone(), code: "duplicate_node_id" });
        }
        if !is_known_kind(&n.kind) {
            issues.push(Issue { severity: Severity::Blocking, node: n.id.clone(), code: "unknown_node_kind" });
        }
        if !n.children.is_empty() && !CONTAINER_KINDS.contains(&n.kind.as_str()) && is_known_kind(&n.kind) {
            issues.push(Issue { severity: Severity::Warning, node: n.id.clone(), code: "children_on_an_instruction" });
        }
    }
    if doc.targets.is_empty() {
        issues.push(Issue { severity: Severity::Warning, node: String::new(), code: "no_targets" });
    }
    issues
}

pub fn is_startable(doc: &Document) -> bool {
    !validate(doc).iter().any(|i| i.severity == Severity::Blocking)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample() -> Value {
        json!({
            "schema_version": 1,
            "revision": 3,
            "name": "M42 night",
            "future_top_field": {"a": [1, 2, {"b": null}]},
            "start": [{"id": "n_a", "kind": "cool_camera", "target_c": -10}],
            "targets": [
                {"id": "n_t", "kind": "target", "ra": 5.58, "dec": -5.39, "children": [
                    {"id": "n_e", "kind": "expose", "seconds": 30.0, "gain": 120, "future_field": "kept"},
                    {"id": "n_x", "kind": "hologram_from_the_future", "weird": [true]}
                ]}
            ],
            "end": [{"id": "n_p", "kind": "park"}],
            "triggers": []
        })
    }

    #[test]
    fn a_load_and_a_save_keep_unknown_kinds_and_fields() {
        let doc = Document::parse(sample().to_string().as_bytes()).unwrap();
        let back: Value = serde_json::from_slice(&doc.to_vec()).unwrap();
        assert_eq!(back, sample(), "nothing is dropped or reordered into a different document");
        assert_eq!(doc.find("n_x").unwrap().kind, "hologram_from_the_future");
        assert_eq!(doc.extra["future_top_field"]["a"][2]["b"], Value::Null);
    }

    #[test]
    fn a_newer_schema_is_refused_whatever_else_it_holds() {
        let newer = json!({"schema_version": 2, "targets": "not even the shape we know"});
        assert_eq!(Document::parse(newer.to_string().as_bytes()), Err(DocError::Newer { found: 2, known: 1 }));
    }

    #[test]
    fn a_damaged_document_is_an_error_not_a_panic() {
        for bad in [&b""[..], b"{", b"[]", b"{}", br#"{"schema_version":"1"}"#, br#"{"schema_version":0}"#, br#"{"schema_version":1,"targets":7}"#] {
            assert!(matches!(Document::parse(bad), Err(DocError::Damaged(_))), "{}", String::from_utf8_lossy(bad));
        }
    }

    #[test]
    fn a_document_made_by_hand_gets_stable_unique_ids() {
        let mut doc = Document::parse(br#"{"schema_version":1,"targets":[{"kind":"target","children":[{"kind":"expose"},{"id":"mine","kind":"expose"}]}]}"#).unwrap();
        assert!(!is_startable(&doc), "a node with no id refuses Start");
        let mut k = 0;
        let given = doc.ensure_ids(&mut || {
            k += 1;
            format!("n_{k}")
        });
        assert_eq!(given, 2);
        assert_eq!(doc.find("mine").unwrap().id, "mine", "an id that exists is never replaced");
        let again = doc.ensure_ids(&mut || panic!("no id is missing now"));
        assert_eq!(again, 0);
        assert!(is_startable(&doc));
        assert!(mint_id() != mint_id());
    }

    #[test]
    fn validation_blocks_duplicate_ids_and_unknown_kinds_but_the_document_still_saves() {
        let doc = Document::parse(sample().to_string().as_bytes()).unwrap();
        let issues = validate(&doc);
        assert!(issues.contains(&Issue { severity: Severity::Blocking, node: "n_x".into(), code: "unknown_node_kind" }));
        assert!(!is_startable(&doc));
        let mut dup = Document::new();
        dup.targets = vec![
            Node { id: "same".into(), kind: "target".into(), children: vec![], fields: Map::new() },
            Node { id: "same".into(), kind: "target".into(), children: vec![], fields: Map::new() },
        ];
        assert!(validate(&dup).iter().any(|i| i.code == "duplicate_node_id" && i.severity == Severity::Blocking));
        assert!(validate(&Document::new()).iter().all(|i| i.severity == Severity::Warning));
    }

    #[test]
    fn the_json_schema_names_the_version_and_the_nodes() {
        let s = Document::json_schema().to_string();
        assert!(s.contains("schema_version") && s.contains("Node"));
    }
}
