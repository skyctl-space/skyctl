//! Deleting a whole day folder, and tidying empty ones (issue #513).
//!
//! A day folder is a top-level folder of the capture folder named `YYYY-MM-DD` (ADR 0031: the local date, or the UTC date of the old names): nothing
//! else qualifies. `stacks`, `logs`, `calibration`, the stacker's manifests and the box's own files never do. Deleting is permanent (no trash), is
//! refused while anything may be using the folder, never follows a link, and never renames or moves a thing.
//!
//! "Not stacked yet" is decided from the stacker's manifests (`stacks/manifest.json[l]`): a raw recording (`.ser`, not a dark or flat) counts as
//! stacked when a manifest line names it as its `source` and the stack file that line names is still on the drive.

use crate::api::AppState;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// `YYYY-MM-DD` and nothing more: four digits, a dash, two digits, a dash, two digits (month 01 to 12, day 01 to 31).
pub fn is_day_name(name: &str) -> bool {
    let b = name.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let digits = |r: std::ops::Range<usize>| b[r].iter().all(u8::is_ascii_digit);
    if !(digits(0..4) && digits(5..7) && digits(8..10)) {
        return false;
    }
    let (m, d) = (name[5..7].parse::<u32>().unwrap_or(0), name[8..10].parse::<u32>().unwrap_or(0));
    (1..=12).contains(&m) && (1..=31).contains(&d)
}

/// What is being done on the machine that may use a folder. Filled from the status and the stacker's own status file; tests make it by hand.
#[derive(Default, Clone, Debug)]
pub struct InUse {
    /// The capture state is not idle (a recording, a burst plan, flats or darks, or frames still being written).
    pub capturing: bool,
    /// The file or the lane folder being written, relative to the drive.
    pub writing: Vec<String>,
    /// A recording plan that can be resumed is on the app's own disk.
    pub plan: bool,
    /// A filter plan of the night is running.
    pub filter_plan: bool,
    /// Bursts handed to the stacker that have no answer yet, or the stacker says it is working.
    pub stacking: bool,
}

impl InUse {
    pub fn read(st: &AppState) -> InUse {
        let s = st.engine.status.borrow();
        let mut writing: Vec<String> = vec![];
        if s.capture.state != "idle" {
            writing.extend(s.capture.file.clone());
        }
        let stacker_working = std::fs::read_to_string(crate::stack_api::state_dir(st).join("stack-status.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .is_some_and(|v| v["state"] == "working");
        InUse {
            capturing: s.capture.state != "idle",
            writing,
            plan: s.capture.plan.is_some(),
            filter_plan: s.filter_plan.as_ref().is_some_and(|p| p.phase == "running"),
            stacking: s.after_burst.stacking > 0 || stacker_working,
        }
    }

    /// The keyed refusal, or None when the folder is free to go. `day` is the folder's name.
    pub fn refusal(&self, day: &str) -> Option<String> {
        let inside = |p: &String| p == day || p.starts_with(&format!("{day}/"));
        // the order says the most useful reason first
        if self.capturing || self.plan {
            return Some(crate::msg::keyed("files.day_busy_recording", &[("day", day.to_string())]));
        }
        if self.writing.iter().any(inside) {
            return Some(crate::msg::keyed("files.day_busy_target", &[("day", day.to_string())]));
        }
        if self.filter_plan {
            return Some(crate::msg::keyed("files.day_busy_plan", &[("day", day.to_string())]));
        }
        if self.stacking {
            return Some(crate::msg::keyed("files.day_busy_stacker", &[("day", day.to_string())]));
        }
        None
    }
}

/// What a day folder holds, for the confirmation.
#[derive(Debug, Default, PartialEq)]
pub struct Summary {
    pub files: usize,
    pub bytes: u64,
    /// Raw recordings (`.ser`, not a dark or a flat).
    pub recordings: usize,
    /// Of those, the ones no stack on the drive was made from.
    pub unstacked: usize,
    /// Calibration masters in the folder (`*_master.fits`): the stacker may use them for other days.
    pub masters: usize,
    /// A link inside the folder (never followed): the folder is not deleted while there is one.
    pub links: usize,
}

/// The raw recordings that a manifest line names as a source and whose stack is still on the drive: `source (relative to the drive)`.
fn stacked_sources(root: &Path) -> HashMap<String, ()> {
    let mut out = HashMap::new();
    for m in skyctl_stack::session::manifest_values(&root.join("stacks")) {
        let (Some(src), Some(o)) = (m["source"].as_str(), m["output"].as_str()) else { continue };
        if root.join("stacks").join(o).is_file() {
            out.insert(src.to_string(), ());
        }
    }
    out
}

fn is_recording(name: &str) -> bool {
    let l = name.to_lowercase();
    l.ends_with(".ser") && !l.starts_with("dark_") && !l.starts_with("flat_")
}

/// Walks one day folder without following a link: counts and sizes of what is there, as the file list counts (hidden helper files are not counted).
pub fn summarize(root: &Path, day: &str) -> Summary {
    let stacked = stacked_sources(root);
    let mut s = Summary::default();
    fn go(dir: &Path, rel: &str, stacked: &HashMap<String, ()>, s: &mut Summary) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let Ok(md) = std::fs::symlink_metadata(e.path()) else { continue };
            if md.file_type().is_symlink() {
                s.links += 1;
                continue;
            }
            let r = format!("{rel}/{name}");
            if md.is_dir() && name == ".thumbs" {
                // the small pictures of the frames: not the person's files, but a link in there still counts
                let mut inside = Summary::default();
                go(&e.path(), &r, stacked, &mut inside);
                s.links += inside.links;
            } else if md.is_dir() {
                go(&e.path(), &r, stacked, s);
            } else if !(name.ends_with(".ready") || name.ends_with(".tmp") || name.starts_with('.')) {
                s.files += 1;
                s.bytes += md.len();
                if is_recording(&name) {
                    s.recordings += 1;
                    if !stacked.contains_key(&r) {
                        s.unstacked += 1;
                    }
                }
                if name.ends_with(crate::dayfolders::MASTER_SUFFIX) {
                    s.masters += 1;
                }
            }
        }
    }
    go(&root.join(day), day, &stacked, &mut s);
    s
}

pub const MASTER_SUFFIX: &str = skyctl_stack::master::SUFFIX;

/// The day folder `name` names, as a real folder of the capture folder, or the keyed reason it is not one. Never a link, never outside the drive.
pub fn day_path(st: &AppState, name: &str) -> Result<PathBuf, String> {
    resolve_day(&st.storage.dir(), name, |p| st.storage.capture_path(p))
}

fn resolve_day(root: &Path, name: &str, capture_path: impl Fn(&str) -> Result<PathBuf, String>) -> Result<PathBuf, String> {
    if !is_day_name(name) {
        return Err(crate::msg::keyed("files.day_not_a_day", &[("name", name.chars().take(80).collect())]));
    }
    let p = capture_path(name).map_err(|_| crate::msg::keyed("files.day_not_a_day", &[("name", name.to_string())]))?;
    // the folder itself must be a real folder directly under the capture folder (a link, even to a folder inside the drive, is not a day)
    let md = std::fs::symlink_metadata(&p).map_err(|_| crate::msg::keyed("files.day_missing", &[("name", name.to_string())]))?;
    if md.file_type().is_symlink() || !md.is_dir() || p.parent() != Some(root) {
        return Err(crate::msg::keyed("files.day_not_a_day", &[("name", name.to_string())]));
    }
    Ok(p)
}

/// Deletes the day folder `name`: every file and folder in it, then it. Refuses a folder with a link in it. Returns (files, bytes) removed.
pub fn delete_day(root: &Path, name: &str) -> Result<(usize, u64), String> {
    let p = resolve_day(root, name, |r| crate::files::resolve(root, r))?;
    fn rm(p: &Path, n: &mut usize, bytes: &mut u64) -> Result<(), String> {
        for e in std::fs::read_dir(p).map_err(|e| e.to_string())?.flatten() {
            let md = std::fs::symlink_metadata(e.path()).map_err(|e| e.to_string())?;
            if md.file_type().is_symlink() {
                return Err(crate::msg::keyed("files.day_has_link", &[("name", e.file_name().to_string_lossy().to_string())]));
            }
            if md.is_dir() {
                rm(&e.path(), n, bytes)?;
            } else {
                *bytes += md.len();
                *n += 1;
                std::fs::remove_file(e.path()).map_err(|er| format!("{}: {er}", e.path().display()))?;
            }
        }
        std::fs::remove_dir(p).map_err(|e| format!("{}: {e}", p.display()))
    }
    // look for a link first: the folder is either deleted whole or left as it was
    let pre = summarize(root, name);
    if pre.links > 0 {
        return Err(crate::msg::keyed("files.day_has_link", &[("name", name.to_string())]));
    }
    let (mut n, mut bytes) = (0, 0);
    rm(&p, &mut n, &mut bytes)?;
    Ok((n, bytes))
}

/// True when a folder holds no file at all (not even a hidden one), at any depth, and no link: only folders.
pub fn holds_no_file(dir: &Path) -> bool {
    let Ok(rd) = std::fs::read_dir(dir) else { return false };
    for e in rd.flatten() {
        let Ok(md) = std::fs::symlink_metadata(e.path()) else { return false };
        if !md.is_dir() || md.file_type().is_symlink() || !holds_no_file(&e.path()) {
            return false;
        }
    }
    true
}

/// The day folders of the drive that hold nothing but empty folders.
pub fn empty_day_folders(root: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(root)
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| {
                    let name = e.file_name().to_string_lossy().to_string();
                    let md = std::fs::symlink_metadata(e.path()).ok()?;
                    (is_day_name(&name) && md.is_dir() && !md.file_type().is_symlink() && holds_no_file(&e.path())).then_some(name)
                })
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

/// Removes the empty day folders (bottom up, `remove_dir` only: it cannot remove anything that has a file in it). Returns the names removed.
pub fn remove_empty_day_folders(root: &Path, skip: impl Fn(&str) -> bool) -> Vec<String> {
    fn down(p: &Path) -> bool {
        if let Ok(rd) = std::fs::read_dir(p) {
            for e in rd.flatten() {
                if std::fs::symlink_metadata(e.path()).is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink()) {
                    down(&e.path());
                }
            }
        }
        std::fs::remove_dir(p).is_ok()
    }
    empty_day_folders(root).into_iter().filter(|n| !skip(n) && down(&root.join(n))).collect()
}

fn bad(code: StatusCode, e: String) -> Response {
    let mut v = json!({ "error": e });
    if let Some((k, p)) = crate::msg::lookup(&e) {
        v["error_key"] = json!(k);
        v["error_params"] = Value::Object(p);
    }
    (code, Json(v)).into_response()
}

/// The answer of `day-summary`. `is_today`: the folder is the Pi's local date today (ADR 0031), where the next recording goes; it is deletable like any
/// other (when nothing uses it) but the page warns more strongly. `today` is passed in so that a test never reads the clock.
pub fn summary_json(name: &str, s: &Summary, today: &str) -> Value {
    json!({ "name": name, "files": s.files, "size": s.bytes, "recordings": s.recordings, "unstacked": s.unstacked, "masters": s.masters, "is_today": name == today })
}

#[derive(Deserialize)]
pub struct DayQuery {
    #[serde(default)]
    path: String,
}

/// `GET /api/files/day-summary?path=<day>`: what deleting the day folder would remove (files, bytes, recordings, those not stacked yet, masters),
/// or the refusal (409) when something is using it, so the confirmation never opens for a folder that cannot go.
pub async fn day_summary(State(st): State<AppState>, Query(q): Query<DayQuery>) -> Response {
    let root = st.storage.dir();
    if !is_day_name(&q.path) {
        return bad(StatusCode::BAD_REQUEST, crate::msg::keyed("files.day_not_a_day", &[("name", q.path.chars().take(80).collect())]));
    }
    if let Some(e) = InUse::read(&st).refusal(&q.path) {
        return bad(StatusCode::CONFLICT, e);
    }
    if let Err(e) = day_path(&st, &q.path) {
        return bad(StatusCode::BAD_REQUEST, e);
    }
    let name = q.path.clone();
    match tokio::task::spawn_blocking(move || summarize(&root, &name)).await {
        Ok(s) => {
            if s.links > 0 {
                return bad(StatusCode::BAD_REQUEST, crate::msg::keyed("files.day_has_link", &[("name", q.path)]));
            }
            Json(summary_json(&q.path, &s, &crate::layout::local_stamp_now().0)).into_response()
        }
        Err(e) => bad(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

#[derive(Deserialize)]
pub struct DeleteDayBody {
    path: String,
    #[serde(default)]
    confirm: bool,
}

/// `POST /api/files/delete-day` `{path, confirm: true}`: deletes the whole day folder, permanently.
pub async fn delete_day_route(State(st): State<AppState>, Json(b): Json<DeleteDayBody>) -> Response {
    if !b.confirm {
        return bad(StatusCode::BAD_REQUEST, crate::msg::keyed("files.day_confirm", &[]));
    }
    if !is_day_name(&b.path) {
        return bad(StatusCode::BAD_REQUEST, crate::msg::keyed("files.day_not_a_day", &[("name", b.path.chars().take(80).collect())]));
    }
    if let Some(e) = InUse::read(&st).refusal(&b.path) {
        return bad(StatusCode::CONFLICT, e);
    }
    if let Err(e) = day_path(&st, &b.path) {
        return bad(StatusCode::BAD_REQUEST, e);
    }
    let root = st.storage.dir();
    let name = b.path.clone();
    match tokio::task::spawn_blocking(move || { let r = delete_day(&root, &name); crate::browse::forget_under(&root.join(&name)); r }).await {
        Ok(Ok((files, bytes))) => {
            log::info!("day folder {} deleted: {files} files, {bytes} bytes", b.path);
            Json(json!({ "deleted": b.path, "files": files, "freed": bytes })).into_response()
        }
        Ok(Err(e)) => bad(StatusCode::BAD_REQUEST, e),
        Err(e) => bad(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

#[derive(Deserialize, Default)]
pub struct EmptyBody {
    #[serde(default)]
    confirm: bool,
}

/// `POST /api/files/remove-empty` `{confirm: true}`: removes the day folders that hold no file (only empty folders inside). Never a folder with a file.
pub async fn remove_empty(State(st): State<AppState>, Json(b): Json<EmptyBody>) -> Response {
    if !b.confirm {
        return bad(StatusCode::BAD_REQUEST, crate::msg::keyed("files.day_confirm", &[]));
    }
    let inuse = InUse::read(&st);
    if inuse.capturing || inuse.plan {
        return bad(StatusCode::CONFLICT, crate::msg::keyed("error.a_recording_is_running", &[]));
    }
    // an empty folder that a running plan is about to write into is left alone
    let writing = inuse.writing.clone();
    let root = st.storage.dir();
    match tokio::task::spawn_blocking(move || remove_empty_day_folders(&root, |n| writing.iter().any(|w| w == n || w.starts_with(&format!("{n}/"))))).await {
        Ok(removed) => Json(json!({ "removed": removed.len(), "names": removed })).into_response(),
        Err(e) => bad(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sk-day-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    fn put(p: &Path, n: usize) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, vec![7u8; n]).unwrap();
    }

    #[test]
    fn only_dated_names_are_day_folders() {
        for ok in ["2026-12-10", "2024-02-29", "2026-01-31"] {
            assert!(is_day_name(ok), "{ok}");
        }
        for no in ["stacks", "logs", "calibration", "2026-12-10Z", "2026-13-01", "2026-12-00", "2026-12-1", "../2026-12-10", "2026-12-10/x", "", "2026_12_10", "２０２６-12-10", "rustflare", "skyctl"] { // rustflare-legacy: the drive folder of an old box is not a day folder
            assert!(!is_day_name(no), "{no}");
        }
    }

    #[test]
    fn a_path_that_is_not_a_plain_day_is_refused_and_nothing_is_touched() {
        let root = tmp("guards");
        put(&root.join("2026-12-10/a.ser"), 10);
        put(&root.join("stacks/x.fits"), 10);
        put(&root.join("logs/e.jsonl"), 10);
        for bad in ["stacks", "logs", "calibration", "..", "../x", "2026-12-10/a.ser", "2026-12-10/", "/2026-12-10", "/etc", "2026-12-11"] {
            let e = delete_day(&root, bad).unwrap_err();
            assert!(!e.is_empty(), "{bad}");
        }
        assert!(root.join("2026-12-10/a.ser").is_file() && root.join("stacks/x.fits").is_file() && root.join("logs/e.jsonl").is_file());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_never_followed_and_a_day_folder_with_one_stays() {
        let root = tmp("links");
        let outside = tmp("links-out");
        put(&outside.join("precious.ser"), 10);
        // a day that is a link to a folder outside, and one inside the drive
        std::os::unix::fs::symlink(&outside, root.join("2026-12-10")).unwrap();
        put(&root.join("2026-12-11/b.ser"), 10);
        std::os::unix::fs::symlink(root.join("2026-12-11"), root.join("2026-12-12")).unwrap();
        // a real day with a link out inside it
        put(&root.join("2026-12-13/c.ser"), 10);
        std::os::unix::fs::symlink(&outside, root.join("2026-12-13/out")).unwrap();
        for d in ["2026-12-10", "2026-12-12", "2026-12-13"] {
            assert!(delete_day(&root, d).is_err(), "{d}");
        }
        assert!(outside.join("precious.ser").is_file() && root.join("2026-12-11/b.ser").is_file() && root.join("2026-12-13/c.ser").is_file());
        assert_eq!(summarize(&root, "2026-12-13").links, 1);
        // a link is not a folder to remove when it is "empty"
        assert!(!empty_day_folders(&root).contains(&"2026-12-10".to_string()));
    }

    #[test]
    fn a_day_goes_with_everything_in_it_and_only_it() {
        let root = tmp("delete");
        put(&root.join("2026-12-10/t_cam/a.ser"), 100);
        put(&root.join("2026-12-10/t_cam/a.json"), 5);
        put(&root.join("2026-12-10/t_cam/lane-1/b.ser"), 50);
        put(&root.join("2026-12-10/.thumbs/x.png"), 3);
        put(&root.join("2026-12-11/keep.ser"), 9);
        put(&root.join("stacks/2026-12-10/stack_a.fits"), 9);
        put(&root.join("stacks/manifest.json"), 9);
        put(&root.join("calibration/cam/darks/dark_1.ser"), 9);
        let (n, bytes) = delete_day(&root, "2026-12-10").unwrap();
        assert_eq!((n, bytes), (4, 158));
        put(&root.join("2026-12-12/a.fits"), 7);
        put(&root.join("2026-12-12/.thumbs/a.jpg"), 3);
        let s = summarize(&root, "2026-12-12");
        assert_eq!((s.files, s.bytes), (1, 7), "the small pictures are not counted as the person's files");
        assert!(!root.join("2026-12-10").exists());
        for keep in ["2026-12-11/keep.ser", "stacks/2026-12-10/stack_a.fits", "stacks/manifest.json", "calibration/cam/darks/dark_1.ser"] {
            assert!(root.join(keep).is_file(), "{keep}");
        }
    }

    #[test]
    fn a_recording_counts_as_stacked_only_when_its_stack_is_still_there() {
        let root = tmp("stacked");
        put(&root.join("2026-12-10/a.ser"), 10);
        put(&root.join("2026-12-10/b.ser"), 10);
        put(&root.join("2026-12-10/c.ser"), 10);
        put(&root.join("2026-12-10/dark_1.ser"), 10);
        put(&root.join("2026-12-10/flat_1_master.fits"), 10);
        put(&root.join("stacks/2026-12-10/stack_a.fits"), 10);
        std::fs::write(
            root.join("stacks/manifest.jsonl"),
            "{\"source\":\"2026-12-10/a.ser\",\"output\":\"2026-12-10/stack_a.fits\"}\n{\"source\":\"2026-12-10/b.ser\",\"output\":\"2026-12-10/stack_b.fits\"}\n",
        )
        .unwrap();
        let s = summarize(&root, "2026-12-10");
        assert_eq!((s.files, s.recordings, s.unstacked, s.masters), (5, 3, 2, 1), "{s:?}");
    }

    #[test]
    fn nothing_that_may_use_the_folder_lets_it_go() {
        let free = InUse::default();
        assert!(free.refusal("2026-12-10").is_none());
        let key = |u: &InUse| crate::msg::lookup(&u.refusal("2026-12-10").unwrap()).map(|(k, _)| k).unwrap();
        assert_eq!(key(&InUse { capturing: true, ..Default::default() }), "files.day_busy_recording");
        assert_eq!(key(&InUse { plan: true, ..Default::default() }), "files.day_busy_recording");
        assert_eq!(key(&InUse { writing: vec!["2026-12-10/t/a.ser".into()], ..Default::default() }), "files.day_busy_target");
        assert_eq!(key(&InUse { filter_plan: true, ..Default::default() }), "files.day_busy_plan");
        assert_eq!(key(&InUse { stacking: true, ..Default::default() }), "files.day_busy_stacker");
        // another day's file is not this day's
        assert!(InUse { writing: vec!["2026-12-11/a.ser".into(), "2026-12-100/a.ser".into()], ..Default::default() }.refusal("2026-12-10").is_none());
    }

    #[test]
    fn todays_folder_says_so_in_its_summary_and_is_still_deletable_when_idle() {
        let root = tmp("today");
        put(&root.join("2026-12-18/a.ser"), 10);
        put(&root.join("2026-12-17/b.ser"), 10);
        let s = summarize(&root, "2026-12-18");
        assert_eq!(summary_json("2026-12-18", &s, "2026-12-18")["is_today"], true);
        assert_eq!(summary_json("2026-12-17", &summarize(&root, "2026-12-17"), "2026-12-18")["is_today"], false);
        // nothing is using it: no refusal, and the folder goes
        assert!(InUse::default().refusal("2026-12-18").is_none());
        assert_eq!(delete_day(&root, "2026-12-18").unwrap().0, 1);
        assert!(!root.join("2026-12-18").exists());
    }

    #[test]
    fn only_folders_without_any_file_are_empty_and_removed() {
        let root = tmp("empty");
        std::fs::create_dir_all(root.join("2026-12-01")).unwrap();
        std::fs::create_dir_all(root.join("2026-12-02/t_cam/lane-1")).unwrap();
        put(&root.join("2026-12-03/t_cam/a.ser"), 1);
        put(&root.join("2026-12-04/.thumbs/x.png"), 1);
        put(&root.join("2026-12-05/notes.json"), 1);
        std::fs::create_dir_all(root.join("2026-12-06")).unwrap();
        std::fs::create_dir_all(root.join("stacks/2026-12-07")).unwrap();
        std::fs::create_dir_all(root.join("logs")).unwrap();
        std::fs::create_dir_all(root.join("calibration")).unwrap();
        assert_eq!(empty_day_folders(&root), vec!["2026-12-01", "2026-12-02", "2026-12-06"]);
        let gone = remove_empty_day_folders(&root, |n| n == "2026-12-06");
        assert_eq!(gone, vec!["2026-12-01", "2026-12-02"]);
        assert!(root.join("2026-12-06").is_dir() && root.join("2026-12-03/t_cam/a.ser").is_file() && root.join("2026-12-04/.thumbs/x.png").is_file());
        // protected folders stay, empty or not
        assert!(root.join("stacks/2026-12-07").is_dir() && root.join("logs").is_dir() && root.join("calibration").is_dir());
    }
}
