//! The guide logs and their analysis (slice 1 of docs/project/mockups-guide-log-2027-01-02/README.md): `GET /api/guide/logs` lists the
//! guide logs of the box (`logs/<local day>/guide-<local time>.log` of the internal log folder, written by `engine/star_log.rs`) with their
//! stretches, and `GET /api/guide/log/analysis` answers the numbers, the decimated series and the events of a range of one of them. The
//! arithmetic is `skyctl_tracking::guideanalysis` (pure); this file only finds the file, refuses what is not a guide log of the list and
//! bounds the work.
//!
//! Safety: `file` is matched, as a whole string, against the names this module itself lists (`<day>/<name>`, a day folder of the form
//! `YYYY-MM-DD` and a file `guide-*.log`); it is never turned into a path by concatenation, so no `..`, no absolute path, no other folder and
//! no other file of the log folder can be read. A log over `MAX_LOG_BYTES` is refused (listed with `too_large`). Nothing is written, and the
//! answers carry what the log carries (times in UTC, the optics, pixel errors), no site, no coordinates of the mount, no serial number.

use crate::api::AppState;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};
use skyctl_tracking::guideanalysis::{self as ga, Query as AnalysisQuery};
use std::collections::HashMap;
use std::path::PathBuf;

/// Most day folders and most logs listed (the box keeps 14 days, `logs::MAX_DAYS`).
const MAX_DAYS: usize = 14;
const MAX_FILES: usize = 60;

struct Found {
    /// `<day>/<name>`: the name the list gives and the route accepts.
    name: String,
    path: PathBuf,
    bytes: u64,
    modified_unix: u64,
}

fn is_day(n: &str) -> bool {
    let b = n.as_bytes();
    b.len() == 10 && b.iter().enumerate().all(|(i, c)| if i == 4 || i == 7 { *c == b'-' } else { c.is_ascii_digit() })
}

fn is_guide_log(n: &str) -> bool {
    n.len() <= 64 && n.starts_with("guide-") && n.ends_with(".log") && n.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'.' || c == b'_')
}

/// The guide logs under `dir`, newest day first and newest file first.
fn list(dir: &std::path::Path) -> Vec<Found> {
    let mut days: Vec<String> = std::fs::read_dir(dir)
        .map(|rd| rd.flatten().filter(|e| e.path().is_dir()).filter_map(|e| e.file_name().to_str().filter(|n| is_day(n)).map(str::to_string)).collect())
        .unwrap_or_default();
    days.sort();
    days.reverse();
    days.truncate(MAX_DAYS);
    let mut out = Vec::new();
    for d in days {
        let mut files: Vec<Found> = std::fs::read_dir(dir.join(&d))
            .map(|rd| {
                rd.flatten()
                    .filter_map(|e| {
                        let n = e.file_name().to_str().filter(|n| is_guide_log(n))?.to_string();
                        let m = e.metadata().ok().filter(|m| m.is_file())?;
                        let modified_unix = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |t| t.as_secs());
                        Some(Found { name: format!("{d}/{n}"), path: e.path(), bytes: m.len(), modified_unix })
                    })
                    .collect()
            })
            .unwrap_or_default();
        files.sort_by(|a, b| b.name.cmp(&a.name));
        out.extend(files);
        if out.len() >= MAX_FILES {
            break;
        }
    }
    out.truncate(MAX_FILES);
    out
}

fn bad(status: StatusCode, msg: &str) -> Response {
    (status, Json(json!({ "error": msg }))).into_response()
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// `GET /api/guide/logs` (tag `read`).
pub async fn logs(State(st): State<AppState>) -> Response {
    let dir = st.storage.internal_log_dir();
    let out = tokio::task::spawn_blocking(move || {
        let now = now_ms();
        list(&dir)
            .into_iter()
            .map(|f| {
                let too_large = f.bytes as usize > ga::MAX_LOG_BYTES;
                let stretches = if too_large { Vec::new() } else { std::fs::read(&f.path).map(|b| ga::stretches(&String::from_utf8_lossy(&b), now).stretches).unwrap_or_default() };
                json!({ "file": f.name, "bytes": f.bytes, "modified_unix": f.modified_unix, "too_large": too_large, "stretches": stretches })
            })
            .collect::<Vec<Value>>()
    })
    .await
    .unwrap_or_default();
    Json(json!({ "logs": out })).into_response()
}

fn int(q: &HashMap<String, String>, key: &str) -> Result<Option<i64>, Response> {
    match q.get(key).filter(|v| !v.is_empty()) {
        None => Ok(None),
        Some(v) => v.parse::<i64>().map(Some).map_err(|_| bad(StatusCode::BAD_REQUEST, &format!("{key} must be a whole number of Unix milliseconds (UTC)"))),
    }
}

/// `GET /api/guide/log/analysis?file=&stretch=&from=&to=&view=time|scatter|dithers|periodic&settling=exclude|include&columns=&points=` (tag `read`).
pub async fn analysis(State(st): State<AppState>, Query(q): Query<HashMap<String, String>>) -> Response {
    let Some(file) = q.get("file").filter(|f| !f.is_empty()) else { return bad(StatusCode::BAD_REQUEST, "file is required: a name from GET /api/guide/logs") };
    let view = match q.get("view").map(String::as_str) {
        None | Some("time") => ga::View::Time,
        Some("scatter") => ga::View::Scatter,
        Some("dithers") => ga::View::Dithers,
        Some("periodic") => ga::View::Periodic,
        Some(_) => return bad(StatusCode::BAD_REQUEST, "view must be \"time\", \"scatter\", \"dithers\" or \"periodic\""),
    };
    let exclude = match q.get("settling").map(String::as_str) {
        None | Some("exclude") => true,
        Some("include") => false,
        Some(_) => return bad(StatusCode::BAD_REQUEST, "settling must be \"exclude\" or \"include\""),
    };
    let (from_ms, to_ms) = match (int(&q, "from"), int(&q, "to")) {
        (Ok(a), Ok(b)) => (a, b),
        (Err(e), _) | (_, Err(e)) => return e,
    };
    if let (Some(a), Some(b)) = (from_ms, to_ms) {
        if a > b {
            return bad(StatusCode::BAD_REQUEST, "from must not be after to");
        }
    }
    let stretch = match q.get("stretch").filter(|s| !s.is_empty()) {
        None => None,
        Some(s) if s.len() <= 8 && s.starts_with('g') && s[1..].bytes().all(|c| c.is_ascii_digit()) && s.len() > 1 => Some(s.clone()),
        Some(_) => return bad(StatusCode::BAD_REQUEST, "stretch must be the id of a guiding stretch of the log (g1, g2 ...)"),
    };
    let columns = match q.get("columns").filter(|v| !v.is_empty()) {
        None => ga::DEFAULT_COLUMNS,
        Some(v) => match v.parse::<usize>() {
            Ok(n) if n >= 1 => n.min(ga::MAX_COLUMNS),
            _ => return bad(StatusCode::BAD_REQUEST, &format!("columns must be a whole number from 1 to {}", ga::MAX_COLUMNS)),
        },
    };
    let points = match q.get("points").filter(|v| !v.is_empty()) {
        None => ga::DEFAULT_POINTS,
        Some(v) => match v.parse::<usize>() {
            Ok(n) if n >= 1 => n.min(ga::MAX_POINTS),
            _ => return bad(StatusCode::BAD_REQUEST, &format!("points must be a whole number from 1 to {}", ga::MAX_POINTS)),
        },
    };
    let dir = st.storage.internal_log_dir();
    let file = file.clone();
    let res = tokio::task::spawn_blocking(move || -> Result<Value, Response> {
        let Some(found) = list(&dir).into_iter().find(|f| f.name == file) else { return Err(bad(StatusCode::NOT_FOUND, "no such guide log: use a name from GET /api/guide/logs")) };
        if found.bytes as usize > ga::MAX_LOG_BYTES {
            return Err(bad(StatusCode::PAYLOAD_TOO_LARGE, "this guide log is too large to analyse"));
        }
        let bytes = std::fs::read(&found.path).map_err(|_| bad(StatusCode::NOT_FOUND, "the guide log could not be read"))?;
        let text = String::from_utf8_lossy(&bytes);
        let query = AnalysisQuery { stretch: stretch.clone(), from_ms, to_ms, exclude_settling: exclude, columns, points, now_ms: now_ms() };
        let a = ga::analyse(&text, &query, view);
        if let Some(id) = &stretch {
            if !a.stretches.iter().any(|s| s.id == *id) {
                return Err(bad(StatusCode::NOT_FOUND, "no such stretch in this guide log"));
            }
        }
        let mut v = serde_json::to_value(&a).unwrap_or(Value::Null);
        v["file"] = json!(found.name);
        word_findings(&a.findings, &mut v);
        Ok(v)
    })
    .await;
    match res {
        Ok(Ok(v)) => Json(v).into_response(),
        Ok(Err(r)) => r,
        Err(_) => bad(StatusCode::INTERNAL_SERVER_ERROR, "the analysis failed"),
    }
}

/// The English of each finding next to its key and parameters (ADR 0053): `text` (the sentence), `evidence_text` and `action_text`. The page
/// translates by key; an agent reads the text.
pub(crate) fn word_findings(findings: &[skyctl_tracking::guidefindings::Finding], answer: &mut Value) {
    let Some(list) = answer.get_mut("findings").and_then(Value::as_array_mut) else { return };
    for (f, out) in findings.iter().zip(list.iter_mut()) {
        let params: Vec<(&str, String)> = f.params.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
        out["text"] = json!(crate::msg::render(&f.key, &params));
        out["evidence_text"] = json!(crate::msg::render(&f.evidence_key, &params));
        out["action_text"] = json!(crate::msg::render(&f.action_key, &params));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_finding_is_worded_in_english_next_to_its_key() {
        use skyctl_tracking::guidefindings::Finding;
        let f = Finding {
            rule: "dither_not_settled", severity: "warn", stretch: "g1".into(), from_ms: 1, to_ms: 2, view: "dithers", key: "finding.dither_not_settled".into(),
            evidence_key: "finding.dither_not_settled.evidence".into(), action_key: "finding.dither_not_settled.action".into(),
            params: [("count", "2"), ("total", "5"), ("longest", "61"), ("timeout", "60")].iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), evidence: Default::default(),
        };
        let mut answer = json!({ "findings": [serde_json::to_value(&f).unwrap()] });
        word_findings(&[f], &mut answer);
        let w = &answer["findings"][0];
        assert_eq!(w["text"], "2 of 5 dithers did not settle");
        assert_eq!(w["evidence_text"], "The guider gave up after 61 s at the longest; the rule allows 60 s.");
        assert_eq!(w["action_text"], "A smaller dither, or a longer time-out in the plan.");
        assert_eq!((w["key"].as_str(), w["rule"].as_str()), (Some("finding.dither_not_settled"), Some("dither_not_settled")));
    }

    #[test]
    fn every_message_of_a_finding_is_in_the_catalog_with_its_parameters() {
        use skyctl_tracking::guidefindings::MESSAGE_KEYS;
        for (key, params) in MESSAGE_KEYS {
            let given: Vec<(&str, String)> = params.iter().map(|p| (*p, "7".to_string())).collect();
            let text = crate::msg::render(key, &given);
            assert_ne!(text, *key, "{key} is not in data/messages.en.json");
            assert!(!text.contains('{'), "{key}: a parameter the rule does not give: {text}");
        }
    }

    fn dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("skyctl-guidelogs-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn only_guide_logs_of_day_folders_are_listed() {
        let d = dir("list");
        for day in ["2027-01-01", "2027-01-02", "not-a-day", "2027-1-3"] {
            std::fs::create_dir_all(d.join(day)).unwrap();
            std::fs::write(d.join(day).join("guide-21-00-00.log"), "x").unwrap();
            std::fs::write(d.join(day).join("events.jsonl"), "x").unwrap();
            std::fs::write(d.join(day).join("guide-1.txt"), "x").unwrap();
        }
        std::fs::write(d.join("guide-21-00-00.log"), "x").unwrap();
        let names: Vec<String> = list(&d).into_iter().map(|f| f.name).collect();
        assert_eq!(names, vec!["2027-01-02/guide-21-00-00.log", "2027-01-01/guide-21-00-00.log"]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_name_outside_the_list_never_matches() {
        let d = dir("names");
        std::fs::create_dir_all(d.join("2027-01-01")).unwrap();
        std::fs::write(d.join("2027-01-01").join("guide-21-00-00.log"), "x").unwrap();
        std::fs::write(d.join("secret.txt"), "x").unwrap();
        let listed = list(&d);
        for bad_name in ["../secret.txt", "2027-01-01/../secret.txt", "/etc/passwd", "2027-01-01/guide-21-00-00.log/../../secret.txt", "guide-21-00-00.log", "2027-01-01//guide-21-00-00.log", "2027-01-01/guide-21-00-00.log ", ""] {
            assert!(!listed.iter().any(|f| f.name == bad_name), "{bad_name}");
        }
        assert!(listed.iter().any(|f| f.name == "2027-01-01/guide-21-00-00.log"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_symlink_is_not_a_guide_log() {
        #[cfg(unix)]
        {
            let d = dir("link");
            std::fs::create_dir_all(d.join("2027-01-01")).unwrap();
            std::fs::write(d.join("target.txt"), "x").unwrap();
            std::os::unix::fs::symlink(d.join("target.txt"), d.join("2027-01-01").join("guide-21-00-00.log")).unwrap();
            // the symlink's own metadata says it is not a file: `DirEntry::metadata` does not follow it
            assert!(list(&d).is_empty());
            let _ = std::fs::remove_dir_all(&d);
        }
    }
}
