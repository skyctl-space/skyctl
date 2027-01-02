//! What going back with the settings of an older version would undo (ADR 0098, decision 7). The helper writes `copies.json` (names, sizes and hashes of every
//! file of each copy, and one hash per section of `skyctl.json`; never contents); here those hashes are compared with the files the app has now.

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::Path;

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn sha_of(p: &Path) -> Option<String> {
    let md = std::fs::symlink_metadata(p).ok()?;
    if !md.is_file() || md.len() > 8 * 1024 * 1024 {
        return None;
    }
    Some(hex(&Sha256::digest(std::fs::read(p).ok()?)))
}

fn section_hashes(p: &Path) -> Option<serde_json::Map<String, Value>> {
    let v: Value = serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok()?;
    Some(v.as_object()?.iter().map(|(k, v)| (k.clone(), Value::String(hex(&Sha256::digest(v.to_string().as_bytes()))))).collect())
}

/// `{taken_at, files: [names that differ or are gone], sections: [sections of skyctl.json that differ or are gone]}` for one entry of `copies.json`.
pub fn undo(state: &Path, copy: &Value) -> Value {
    let mut files = Vec::new();
    let mut sections = Vec::new();
    if let Some(m) = copy["files"].as_object() {
        for (rel, e) in m {
            let live = state.join(rel);
            if sha_of(&live).as_deref() == e["sha256"].as_str() {
                continue;
            }
            files.push(rel.clone());
            if rel == "skyctl.json" {
                let was = e["sections"].as_object().cloned().unwrap_or_default();
                let now = section_hashes(&live).unwrap_or_default();
                for (k, h) in &was {
                    if now.get(k) != Some(h) {
                        sections.push(k.clone());
                    }
                }
            }
        }
    }
    files.sort();
    sections.sort();
    // names are shown as text only; a name that is not a plain file name is cut
    let clean = |v: Vec<String>| -> Vec<String> { v.into_iter().map(|s| s.chars().filter(|c| !c.is_control()).take(80).collect()).take(40).collect() };
    json!({"taken_at": copy["taken_at"], "files": clean(files), "sections": clean(sections)})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_which_files_and_sections_differ_from_the_copy() {
        let d = std::env::temp_dir().join(format!("skyctl-copies-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("plans")).unwrap();
        std::fs::write(d.join("skyctl.json"), r#"{"box":{"mode":"deepsky"},"power":{"a":1}}"#).unwrap();
        std::fs::write(d.join("plans/p1.json"), "{\"p\":1}").unwrap();
        let sec = |v: &str| hex(&Sha256::digest(v.as_bytes()));
        let copy = json!({"name":"1.0.1-x","version":"1.0.1","taken_at":"20270110T210000Z","files":{
            "skyctl.json":{"size":1,"sha256":"old","sections":{"box":sec(r#"{"mode":"solar"}"#),"power":sec(r#"{"a":1}"#),"gone":sec("1")}},
            "plans/p1.json":{"size":1,"sha256":hex(&Sha256::digest(b"{\"p\":1}"))},
            "plans/p2.json":{"size":1,"sha256":"x"}}});
        let u = undo(&d, &copy);
        assert_eq!(u["files"], json!(["plans/p2.json", "skyctl.json"]));
        assert_eq!(u["sections"], json!(["box", "gone"]));
        std::fs::remove_dir_all(d).ok();
    }
}
