//! The file manager's folder view: list any folder of the storage drive (recordings, stacks, logs) with sizes and what each thing
//! is, and download a whole folder as one tar stream. Reading only; deleting stays in `files.rs`.
//!
//! Why tar and not zip: recordings and stacks are already compressed or incompressible, tar needs no checksums, so it can be
//! written while the files are read (no temp copy on the Pi's drive), the size is known up front (the browser shows progress)
//! and macOS, Windows and Linux open it without extra tools.

use crate::api::AppState;
use axum::body::Body;
use axum::extract::{Query, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tokio::io::AsyncReadExt;

/// Entries counted below a folder before the size is reported as "at least" (a logs folder can hold tens of thousands of pictures).
const WALK_CAP: usize = 200_000;

#[derive(Deserialize)]
pub struct ListQuery {
    #[serde(default)]
    path: String,
    /// Archive only: a JSON array of names inside the folder `path`, to archive just those (the selection of the file manager).
    #[serde(default)]
    names: String,
    /// Archive only: a token from `POST /api/files/archive`.
    #[serde(default)]
    token: String,
    /// A storage device (`GET /api/storage/devices`): the listing, search or download is of that drive's folder instead of the capture drive's.
    #[serde(default)]
    device: Option<String>,
}

fn rel_ok(p: &str) -> bool {
    Path::new(p).components().all(|c| matches!(c, Component::Normal(_)))
}

fn mtime(md: &std::fs::Metadata) -> Option<u64> {
    md.modified().ok().and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs())
}

/// Things the user never needs to see: the "complete" markers, half-written files and the thumbnail cache.
fn hidden(name: &str) -> bool {
    name.ends_with(".ready") || name.ends_with(".tmp") || name.ends_with(skyctl_core::durable::PART_SUFFIX) || name.ends_with(".png.tmp") || name == ".thumbs" || name.starts_with('.')
}

/// (bytes, files, capped) below a folder; `None` when `stop()` turned true (checked at every folder and every 256 entries).
fn walk_until(p: &Path, budget: &mut usize, stop: &dyn Fn() -> bool) -> Option<(u64, usize, bool)> {
    let (mut bytes, mut files, mut capped) = (0, 0, false);
    if stop() {
        return None;
    }
    let Ok(rd) = std::fs::read_dir(p) else { return Some((0, 0, false)) };
    for (i, e) in rd.flatten().enumerate() {
        if i % 256 == 255 && stop() {
            return None;
        }
        let name = e.file_name().to_string_lossy().to_string();
        if hidden(&name) {
            continue;
        }
        if *budget == 0 {
            return Some((bytes, files, true));
        }
        *budget -= 1;
        // a capture is never a link: nothing here follows one out of the folder (review 2 of #507, N3)
        let Ok(md) = std::fs::symlink_metadata(e.path()) else { continue };
        if md.file_type().is_symlink() {
            continue;
        }
        if md.is_dir() {
            let (b, f, c) = walk_until(&e.path(), budget, stop)?;
            bytes += b;
            files += f;
            capped |= c;
        } else {
            bytes += md.len();
            files += 1;
        }
    }
    Some((bytes, files, capped))
}

/// What a folder holds below it, as it was last counted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Total {
    bytes: u64,
    files: usize,
    capped: bool,
}

/// The counter of a folder: whatever walks the folder below `p` (until `stop()`), so that a test can play a drive that is slow.
type Walker = dyn Fn(&Path, &dyn Fn() -> bool) -> Option<(u64, usize, bool)> + Send + Sync;

/// A count older than this is made again (when nothing records).
const TOTAL_FRESH: Duration = Duration::from_secs(60);
/// The time one list request may spend counting folders itself, when nothing records (the rest is left to the background thread).
const INLINE_COUNT: Duration = Duration::from_millis(600);
/// How long the file view waits for the drive before it answers with the last list it made.
pub const DEADLINE: Duration = Duration::from_millis(1500);

/// What the file view remembers so that a busy drive never holds it up (the same idea as `Storage::snapshot`): the last answer of every
/// list and search with its age, and the totals of the folders (counted when nothing records, at the lowest I/O priority, one thread at a time).
pub struct Browse {
    totals: Mutex<HashMap<PathBuf, (Instant, Total)>>,
    wanted: Mutex<VecDeque<PathBuf>>,
    counting: AtomicBool,
    answers: Mutex<HashMap<String, (Instant, Result<Value, String>)>>,
    inflight: Mutex<HashSet<String>>,
    walker: Arc<Walker>,
}

/// The one memory of this kind a box has.
pub fn shared() -> &'static Arc<Browse> {
    static B: OnceLock<Arc<Browse>> = OnceLock::new();
    B.get_or_init(|| Browse::new(Arc::new(|p, stop| walk_until(p, &mut WALK_CAP.clone(), stop))))
}

/// Something under `path` was deleted or changed by us: the totals of it and of every folder above it are forgotten.
pub fn forget_under(path: &Path) {
    shared().forget_under(path);
}

impl Browse {
    pub fn new(walker: Arc<Walker>) -> Arc<Browse> {
        Arc::new(Browse { totals: Default::default(), wanted: Default::default(), counting: Default::default(), answers: Default::default(), inflight: Default::default(), walker })
    }

    pub fn forget_under(&self, path: &Path) {
        self.totals.lock().unwrap().retain(|k, _| !(k.starts_with(path) || path.starts_with(k)));
        self.answers.lock().unwrap().clear();
    }

    /// The last count of a folder and its age in seconds; the folder is asked for again when there is none or it is old.
    fn cached(&self, p: &Path) -> Option<(Total, u64)> {
        let t = self.totals.lock().unwrap().get(p).copied();
        if t.is_none_or(|(at, _)| at.elapsed() >= TOTAL_FRESH) {
            let mut w = self.wanted.lock().unwrap();
            if w.len() < 500 && !w.iter().any(|x| x == p) {
                w.push_back(p.to_path_buf());
            }
        }
        t.map(|(at, n)| (n, at.elapsed().as_secs()))
    }

    /// Like `cached`, but a folder with no fresh count is counted here, on the request's thread, when nothing records and the request has
    /// not used up `until` (a healthy drive gives the numbers at once; a slow one leaves them to the background thread).
    fn counted(&self, p: &Path, busy: &dyn Fn() -> bool, until: Instant) -> Option<(Total, u64)> {
        if let Some((n, age)) = self.totals.lock().unwrap().get(p).filter(|(at, _)| at.elapsed() < TOTAL_FRESH).map(|(at, n)| (*n, at.elapsed().as_secs())) {
            return Some((n, age));
        }
        if !busy() && Instant::now() < until {
            if let Some((bytes, files, capped)) = (self.walker)(p, &|| busy() || Instant::now() >= until) {
                self.totals.lock().unwrap().insert(p.to_path_buf(), (Instant::now(), Total { bytes, files, capped }));
                return Some((Total { bytes, files, capped }, 0));
            }
        }
        self.cached(p)
    }

    /// Counts the folders that were asked for on a thread of its own, at the lowest priority, one at a time, and only while `busy()` is
    /// false: the moment a capture starts the walk gives up and the queue is dropped. Returns at once.
    pub fn count_in_background(self: &Arc<Self>, busy: Arc<dyn Fn() -> bool + Send + Sync>) {
        if busy() {
            self.wanted.lock().unwrap().clear();
            return;
        }
        if self.wanted.lock().unwrap().is_empty() || self.counting.swap(true, SeqCst) {
            return;
        }
        let me = self.clone();
        let spawned = std::thread::Builder::new().name("files-count".into()).spawn(move || {
            crate::storage::lower_thread_priority();
            loop {
                if busy() {
                    me.wanted.lock().unwrap().clear();
                    break;
                }
                let Some(p) = me.wanted.lock().unwrap().pop_front() else { break };
                if let Some((bytes, files, capped)) = (me.walker)(&p, &|| busy()) {
                    me.totals.lock().unwrap().insert(p, (Instant::now(), Total { bytes, files, capped }));
                }
            }
            me.counting.store(false, SeqCst);
        });
        if spawned.is_err() {
            self.counting.store(false, SeqCst);
        }
    }

    /// The answer for `key`, never later than `deadline`. A computed answer younger than `fresh` is given as it is; otherwise `compute` runs on
    /// a blocking thread (one per key, at most two in all, never abandoned: it fills the memory when it ends) and, when it is not done in
    /// time, the last answer is given with `stale: true` and its `age_s`. `None` only when there is no earlier answer to give.
    pub async fn answer<F>(self: &Arc<Self>, key: String, fresh: Duration, deadline: Duration, compute: F) -> Option<Result<Value, String>>
    where
        F: FnOnce() -> Result<Value, String> + Send + 'static,
    {
        let t0 = Instant::now();
        let given = |me: &Browse, newer_than: Option<Instant>, max_age: Option<Duration>| -> Option<Result<Value, String>> {
            let a = me.answers.lock().unwrap();
            let (at, r) = a.get(&key)?;
            if newer_than.is_some_and(|t| *at < t) || max_age.is_some_and(|m| at.elapsed() > m) {
                return None;
            }
            Some(r.clone().map(|mut v| {
                let age = at.elapsed().as_secs_f64();
                v["age_s"] = json!((age * 10.0).round() / 10.0);
                v["stale"] = json!(newer_than.is_none() && age >= 2.0);
                v
            }))
        };
        if let Some(r) = given(self, None, Some(fresh)) {
            return Some(r);
        }
        {
            let mut inflight = self.inflight.lock().unwrap();
            if inflight.len() < 2 && inflight.insert(key.clone()) {
                let me = self.clone();
                let key = key.clone();
                tokio::task::spawn_blocking(move || {
                    let r = compute();
                    me.answers.lock().unwrap().insert(key.clone(), (Instant::now(), r));
                    me.inflight.lock().unwrap().remove(&key);
                });
            }
        }
        let end = tokio::time::Instant::now() + deadline;
        loop {
            if let Some(r) = given(self, Some(t0), None) {
                return Some(r);
            }
            if tokio::time::Instant::now() >= end {
                return given(self, None, None).map(|r| r.map(|mut v| { v["stale"] = json!(true); v }));
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
}

/// What the stacker has done: recording → stack and stack → recording, from `stacks/manifest.json` (paths relative to the drive).
struct StackLinks {
    by_source: HashMap<String, Value>,
    by_output: HashMap<String, Value>,
    /// What each stack measured and the settings it was made with, by its path (`stacks/<day>/<name>.fits`): the grade reads these.
    measures: HashMap<String, skyctl_stack::measure::GradeInput>,
    /// The seeing of each burst (ADR 0050), by its recording's path: from its stack's manifest entry, else from `stacks/seeing.json`.
    seeing: HashMap<String, skyctl_stack::seeing::Seeing>,
}

fn stack_links(root: &Path) -> StackLinks {
    let mut l = StackLinks { by_source: HashMap::new(), by_output: HashMap::new(), measures: HashMap::new(), seeing: HashMap::new() };
    let store = skyctl_stack::seeing::read_store(&root.join("stacks"));
    for m in skyctl_stack::session::manifest_values(&root.join("stacks")) {
        let (Some(src), Some(out)) = (m["source"].as_str(), m["output"].as_str()) else { continue };
        let out = format!("stacks/{out}");
        // the manifest's own words on which dark and flat the stack used and why ("dark: <file> (exact match, from catalog.json)")
        let note = |kind: &str| m["notes"].as_array().and_then(|a| a.iter().filter_map(|n| n.as_str()).find(|n| n.starts_with(&format!("{kind}: ")))).map(|n| n[kind.len() + 2..].to_string());
        let info = json!({ "frames": m["frames"], "kept": m["kept"], "seconds": m["seconds"], "dark": m["dark_applied"], "flat": m["flat_applied"], "dark_note": note("dark"), "flat_note": note("flat"), "seeing": m["seeing"], "colour": m["colour"].as_bool().unwrap_or(false), "bayer": m["bayer"] });
        let measure: Option<skyctl_stack::measure::Measure> = serde_json::from_value(m["measure"].clone()).ok();
        if let Ok(sg) = serde_json::from_value::<skyctl_stack::seeing::Seeing>(m["seeing"].clone()) {
            l.seeing.insert(src.to_string(), sg);
        }
        l.measures.insert(out.clone(), skyctl_stack::measure::GradeInput { measure, exposure_us: m["exposure_us"].as_f64(), gain: m["gain"].as_f64() });
        l.by_source.insert(src.to_string(), json!({ "output": out, "info": info }));
        l.by_output.insert(out, json!({ "source": src, "info": info }));
    }
    for (src, sg) in store {
        l.seeing.entry(src).or_insert(sg);
    }
    l
}

/// What the file view shows of the seeing of the bursts (recordings) of a folder: the summary the stacker made, and `rel`, the burst's top mean over the
/// median of the folder's bursts taken with the same exposure and gain (absent until three such bursts are measured). Bursts that were not measured
/// are left out.
fn seeing_of_folder(links: &StackLinks, recordings: &[String]) -> HashMap<String, Value> {
    let known: Vec<(&String, &skyctl_stack::seeing::Seeing)> = recordings.iter().filter_map(|p| links.seeing.get_key_value(p)).collect();
    let rel = skyctl_stack::seeing::relative_to_folder(&known.iter().map(|(_, s)| **s).collect::<Vec<_>>());
    known
        .iter()
        .zip(rel)
        .map(|((p, s), r)| {
            let mut v = serde_json::to_value(s).unwrap_or(Value::Null);
            if let (Some(r), Some(o)) = (r, v.as_object_mut()) {
                o.insert("rel".into(), json!((r * 1000.0).round() / 1000.0));
            }
            ((*p).clone(), v)
        })
        .collect()
}

/// What the file view shows of a stack's usefulness: `measured`, and when it can be compared with the other stacks of its folder (three or
/// more of the same exposure and gain, on the drive now) `quality` 0 to 100, `grade` (`good`, `dim`, `soft`, `noisy`, `patchy`, `dark`), `reason`,
/// `level_rel` and `sharp_rel` (over the folder's median). The grade is made here, when the folder is listed, from the stored measurements.
fn stack_quality(links: &StackLinks, folder_paths: &[String]) -> HashMap<String, Value> {
    let known: Vec<(&String, &skyctl_stack::measure::GradeInput)> = folder_paths.iter().filter_map(|p| links.measures.get_key_value(p)).collect();
    let inputs: Vec<skyctl_stack::measure::GradeInput> = known.iter().map(|(_, i)| **i).collect();
    let grades = skyctl_stack::measure::grade_folder(&inputs);
    known
        .iter()
        .zip(grades)
        .map(|((p, i), g)| {
            let mut v = json!({ "measured": i.measure.is_some() });
            if let Some(g) = g {
                v["quality"] = json!(g.quality);
                v["grade"] = json!(g.grade);
                v["reason"] = json!(g.reason);
                v["level_rel"] = json!((g.level_rel * 1000.0).round() / 1000.0);
                v["sharp_rel"] = json!((g.sharp_rel * 1000.0).round() / 1000.0);
            }
            ((*p).clone(), v)
        })
        .collect()
}

fn classify(rel: &str, name: &str, is_dir: bool, depth: usize) -> &'static str {
    if is_dir {
        return match () {
            _ if depth == 0 && name == "stacks" => "stacks",
            _ if depth == 0 && name == "logs" => "logs",
            _ if depth == 0 && name == "calibration" => "folder",
            _ if name.starts_with("hdr_") => "hdr",
            _ if name.starts_with("prominence_") => "prominence",
            _ if name.starts_with("lane-") => "lane",
            _ if depth == 0 => "day",
            _ => "folder",
        };
    }
    let lower = name.to_lowercase();
    match lower.rsplit('.').next().unwrap_or("") {
        "ser" => "recording",
        "fits" | "fit" if rel.starts_with("stacks/") => "stack",
        "fits" | "fit" => "fits",
        "png" | "jpg" | "jpeg" => "image",
        "json" | "jsonl" | "log" | "txt" => "notes",
        _ => "file",
    }
}

/// Where a list or a search gets the totals of the folders it shows: the last count of a folder (and its age in seconds), if there is one.
struct Totals<'a> {
    get: &'a dyn Fn(&Path) -> Option<(Total, u64)>,
    /// A capture is running: no folder is counted now, the list shows the last counts and says the rest waits.
    capturing: bool,
}

/// The fields a folder's totals give an entry: `size`, `files`, `capped`, and for a folder `counted` (false: not counted yet, `size` and `files`
/// are 0 and mean nothing) and `size_age_s`.
fn sized(e: &mut Value, dir: bool, t: Option<(Total, u64)>) -> bool {
    let known = !dir || t.is_some();
    if dir {
        let (n, age) = t.map(|(n, a)| (Some(n), a)).unwrap_or((None, 0));
        e["size"] = json!(n.map_or(0, |n| n.bytes));
        e["files"] = json!(n.map_or(0, |n| n.files));
        e["capped"] = json!(n.is_some_and(|n| n.capped));
        e["counted"] = json!(n.is_some());
        if n.is_some() {
            e["size_age_s"] = json!(age);
        }
    }
    known
}

/// How `list` says that the folder itself is not there: the only answer a page may take as "it is gone" (404).
const GONE: &str = "no such folder: ";

fn list(root: &Path, rel: &str, totals: &Totals) -> Result<Value, String> {
    if !rel_ok(rel) {
        return Err("invalid path".into());
    }
    let dir = if rel.is_empty() { root.to_path_buf() } else { crate::files::resolve(root, rel)? };
    let rd = std::fs::read_dir(&dir).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory if !rel.is_empty() => format!("{GONE}{rel}"),
        _ => format!("{}: {e}", if rel.is_empty() { "the drive" } else { rel }),
    })?;
    let depth = if rel.is_empty() { 0 } else { rel.split('/').count() };
    let links = stack_links(root);
    let raw: Vec<(String, std::fs::Metadata, PathBuf)> = rd
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            (!hidden(&name)).then(|| std::fs::symlink_metadata(e.path()).ok().filter(|m| !m.file_type().is_symlink()).map(|m| (name, m, e.path()))).flatten()
        })
        .collect();
    let names: Vec<&str> = raw.iter().map(|(n, ..)| n.as_str()).collect();
    let mut entries = vec![];
    let mut empty_days = 0usize;
    let mut pending = false;
    let folder_stacks: Vec<String> = if rel.starts_with("stacks/") { names.iter().filter(|n| n.ends_with(".fits")).map(|n| format!("{rel}/{n}")).collect() } else { vec![] };
    let quality = stack_quality(&links, &folder_stacks);
    let folder_recordings: Vec<String> = names.iter().filter(|n| n.to_lowercase().ends_with(".ser")).map(|n| if rel.is_empty() { n.to_string() } else { format!("{rel}/{n}") }).collect();
    let seeing = seeing_of_folder(&links, &folder_recordings);
    let mut folders: HashMap<PathBuf, bool> = HashMap::new();
    for (name, md, path) in &raw {
        // a notes file that belongs to a recording travels with it
        if let Some(stem) = name.strip_suffix(".json") {
            if names.iter().any(|o| *o != name && o.starts_with(stem) && o[stem.len()..].starts_with(|c: char| c == '.' || c == '_')) {
                continue;
            }
        }
        let rpath = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
        let is_dir = md.is_dir();
        let kind = classify(&rpath, name, is_dir, depth);
        // a dated folder that holds no file is not shown (issue #513); "Remove empty folders" deletes it
        if depth == 0 && kind == "day" && is_dir && crate::dayfolders::is_day_name(name) && crate::dayfolders::holds_no_file(path) {
            empty_days += 1;
            continue;
        }
        let mut e = json!({ "name": name, "path": rpath, "dir": is_dir, "type": kind, "size": md.len(), "files": 1, "capped": false, "modified": mtime(md) });
        pending |= !sized(&mut e, is_dir, if is_dir { (totals.get)(path) } else { None });
        // the manifest outlives folders deleted on a computer: no link to a stack that is not there, and a recording's folder that is
        // gone is named but not linked
        if let Some(l) = links.by_source.get(&rpath).filter(|l| l["output"].as_str().is_some_and(|o| root.join(o).exists())) {
            e["stack"] = l.clone();
        }
        if let Some(l) = links.by_output.get(&rpath) {
            let mut l = l.clone();
            let folder = l["source"].as_str().and_then(|s| root.join(s).parent().map(Path::to_path_buf));
            if folder.is_some_and(|d| !*folders.entry(d).or_insert_with_key(|d| d.is_dir())) {
                l["source_gone"] = json!(true);
            }
            e["from"] = l;
        }
        if let Some(sg) = seeing.get(&rpath) {
            e["seeing"] = sg.clone();
        }
        if let (Some(q), Some(o)) = (quality.get(&rpath), e.as_object_mut()) {
            o.extend(q.as_object().cloned().unwrap_or_default());
        }
        entries.push(e);
    }
    Ok(json!({ "path": rel, "entries": entries, "empty_days": empty_days, "totals_pending": pending, "totals_paused": pending && totals.capturing }))
}

const SEARCH_MAX: usize = 200;
const SEARCH_DEPTH: usize = 6;

/// How much of the drive a search looks through: it stops at `time` or after `scan` names and says so (`partial`).
struct SearchLimit {
    time: Duration,
    scan: usize,
}

/// Every file and folder on the drive whose name holds `q` (any case), at most `SEARCH_MAX`, newest first, in the shape `list` gives. A folder's
/// size is the last one counted (a search never counts), and the answer says `partial` when the time or the number of names ran out first.
fn search(root: &Path, q: &str, totals: &Totals, limit: &SearchLimit) -> Result<Value, String> {
    let needle = q.trim().to_lowercase();
    if needle.chars().count() < 2 {
        return Err("type at least 2 letters to search".into());
    }
    let links = stack_links(root);
    let end = Instant::now() + limit.time;
    let (mut scanned, mut partial) = (0usize, false);
    let mut out: Vec<Value> = vec![];
    let mut todo: Vec<(PathBuf, String, usize)> = vec![(root.to_path_buf(), String::new(), 0)];
    'all: while let Some((dir, rel, depth)) = todo.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            scanned += 1;
            if scanned > limit.scan || (scanned % 64 == 0 && Instant::now() >= end) {
                partial = true;
                break 'all;
            }
            let name = e.file_name().to_string_lossy().to_string();
            if hidden(&name) { continue; }
            let Ok(md) = std::fs::symlink_metadata(e.path()) else { continue };
            if md.file_type().is_symlink() { continue; }
            let rpath = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
            let is_dir = md.is_dir();
            if is_dir && depth < SEARCH_DEPTH { todo.push((e.path(), rpath.clone(), depth + 1)); }
            if !name.to_lowercase().contains(&needle) { continue; }
            let kind = classify(&rpath, &name, is_dir, depth);
            let mut v = json!({ "name": name, "path": rpath, "dir": is_dir, "type": kind, "size": md.len(), "files": 1, "capped": false, "modified": mtime(&md) });
            sized(&mut v, is_dir, if is_dir { (totals.get)(&e.path()) } else { None });
            if let Some(l) = links.by_source.get(&rpath) { v["stack"] = l.clone(); }
            if let Some(l) = links.by_output.get(&rpath) { v["from"] = l.clone(); }
            out.push(v);
            if out.len() >= SEARCH_MAX { break 'all; }
        }
    }
    out.sort_by(|a, b| b["modified"].as_i64().unwrap_or(0).cmp(&a["modified"].as_i64().unwrap_or(0)));
    Ok(json!({ "query": q.trim(), "entries": out, "capped": out.len() >= SEARCH_MAX, "partial": partial }))
}

#[derive(Deserialize)]
pub struct SearchQuery {
    q: String,
    #[serde(default)]
    device: Option<String>,
}

fn answer_response(r: Option<Result<Value, String>>) -> Response {
    match r {
        Some(Ok(v)) => Json(v).into_response(),
        Some(Err(e)) if e.starts_with(GONE) => (StatusCode::NOT_FOUND, Json(json!({ "error": e }))).into_response(),
        Some(Err(e)) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
        None => (StatusCode::SERVICE_UNAVAILABLE, Json(json!({ "error": "the drive did not answer yet" }))).into_response(),
    }
}

/// True while anything records or writes: then no folder is counted and a search looks less far.
fn busy_fn(st: &AppState) -> Arc<dyn Fn() -> bool + Send + Sync> {
    let rx = st.engine.status.clone();
    Arc::new(move || rx.borrow().capture.state != "idle")
}

/// `GET /api/files/search?q=<text>`: names containing the text, in every folder of the drive. Never waits on the drive for more than 1.5 s
/// (the last answer for the same text comes back marked `stale` with its `age_s`), looks through the drive for a limited time and says
/// `partial` when it stopped early.
pub async fn files_search(State(st): State<AppState>, Query(q): Query<SearchQuery>) -> Response {
    let root = match crate::transferapi::root_for(&st, q.device.as_deref()).await {
        Ok(r) => r.unwrap_or_else(|| st.storage.dir()),
        Err(r) => return r,
    };
    let b = shared().clone();
    let busy = busy_fn(&st);
    let capturing = busy();
    let limit = if capturing { SearchLimit { time: Duration::from_millis(800), scan: 20_000 } } else { SearchLimit { time: Duration::from_millis(1200), scan: 200_000 } };
    let (b2, query) = (b.clone(), q.q.clone());
    let r = b
        .answer(format!("search:{}:{}", root.display(), q.q.trim().to_lowercase()), if capturing { Duration::from_secs(2) } else { Duration::ZERO }, DEADLINE, move || {
            search(&root, &query, &Totals { get: &|p| b2.cached(p), capturing }, &limit)
        })
        .await;
    b.count_in_background(busy);
    answer_response(r)
}

/// `GET /api/files/list?path=<folder>`: one folder of the drive ("" is the top). The folder totals come from a memory with their age (a drive
/// that records is never walked for them), and the answer never waits on the drive for more than 1.5 s: the last list of the same folder comes
/// back marked `stale` with its `age_s`.
pub async fn files_list(State(st): State<AppState>, Query(q): Query<ListQuery>) -> Response {
    let root = match crate::transferapi::root_for(&st, q.device.as_deref()).await {
        Ok(r) => r.unwrap_or_else(|| st.storage.dir()),
        Err(r) => return r,
    };
    let rel = q.path.trim_matches('/').to_string();
    if !rel_ok(&rel) {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "invalid path" }))).into_response();
    }
    let b = shared().clone();
    let busy = busy_fn(&st);
    let capturing = busy();
    let (b2, busy2) = (b.clone(), busy.clone());
    let r = b
        .answer(format!("list:{}:{rel}", root.display()), if capturing { Duration::from_secs(2) } else { Duration::ZERO }, DEADLINE, move || {
            let until = Instant::now() + INLINE_COUNT;
            list(&root, &rel, &Totals { get: &|p| b2.counted(p, &*busy2, until), capturing })
        })
        .await;
    b.count_in_background(busy);
    answer_response(r)
}

// ---- tar ----

fn octal(buf: &mut [u8], v: u64) {
    let s = format!("{:0width$o}\0", v, width = buf.len() - 1);
    buf.copy_from_slice(s.as_bytes());
}

/// A ustar header. Long names use the prefix field (up to 155 + 100 bytes); a name that cannot be split is an error, never a silent cut.
fn header_block(name: &str, size: u64, mtime: u64, dir: bool) -> Result<[u8; 512], String> {
    let name = if dir { format!("{name}/") } else { name.to_string() };
    let (prefix, base) = if name.len() <= 100 {
        (String::new(), name.clone())
    } else {
        let cut = name.char_indices().filter(|(i, c)| *c == '/' && *i <= 155 && name.len() - i - 1 <= 100 && *i + 1 < name.len()).map(|(i, _)| i).last();
        match cut {
            Some(i) => (name[..i].to_string(), name[i + 1..].to_string()),
            None => return Err(format!("the name is too long for a tar file: {name}")),
        }
    };
    let mut h = [0u8; 512];
    h[..base.len()].copy_from_slice(base.as_bytes());
    octal(&mut h[100..108], if dir { 0o755 } else { 0o644 });
    octal(&mut h[108..116], 0);
    octal(&mut h[116..124], 0);
    octal(&mut h[124..136], if dir { 0 } else { size });
    octal(&mut h[136..148], mtime);
    h[148..156].copy_from_slice(b"        ");
    h[156] = if dir { b'5' } else { b'0' };
    h[257..263].copy_from_slice(b"ustar\0");
    h[263..265].copy_from_slice(b"00");
    h[345..345 + prefix.len()].copy_from_slice(prefix.as_bytes());
    let sum: u32 = h.iter().map(|b| *b as u32).sum();
    let s = format!("{:06o}\0 ", sum);
    h[148..156].copy_from_slice(s.as_bytes());
    Ok(h)
}

#[derive(Clone, Debug)]
struct Item {
    arc: String,
    path: PathBuf,
    size: u64,
    mtime: u64,
    dir: bool,
}

fn collect(src: &Path, arc: &str, out: &mut Vec<Item>) -> Result<(), String> {
    let md = std::fs::symlink_metadata(src).map_err(|e| format!("{}: {e}", src.display()))?;
    if md.file_type().is_symlink() {
        return Ok(()); // a link is never archived: a capture is not a link
    }
    if md.is_dir() {
        out.push(Item { arc: arc.to_string(), path: src.to_path_buf(), size: 0, mtime: mtime(&md).unwrap_or(0), dir: true });
        let mut kids: Vec<_> = std::fs::read_dir(src).map_err(|e| e.to_string())?.flatten().collect();
        kids.sort_by_key(|k| k.file_name());
        for k in kids {
            let n = k.file_name().to_string_lossy().to_string();
            if !hidden(&n) {
                collect(&k.path(), &format!("{arc}/{n}"), out)?;
            }
        }
    } else {
        out.push(Item { arc: arc.to_string(), path: src.to_path_buf(), size: md.len(), mtime: mtime(&md).unwrap_or(0), dir: false });
    }
    Ok(())
}

fn padded(n: u64) -> u64 {
    n.div_ceil(512) * 512
}

#[derive(Clone)]
struct Plan {
    items: Vec<Item>,
    top: String,
}

impl Plan {
    fn length(&self) -> u64 {
        self.items.iter().map(|i| 512 + padded(i.size)).sum::<u64>() + 1024
    }
}

type Failure = (StatusCode, String);

fn build_items(tops: &[(PathBuf, String)]) -> Result<Vec<Item>, String> {
    let mut v = vec![];
    let mut seen = std::collections::HashSet::new();
    for (src, name) in tops {
        if !seen.insert(name.clone()) {
            return Err(format!("two of the selected items are both called {name}"));
        }
        collect(src, name, &mut v)?;
    }
    for i in &v {
        header_block(&i.arc, i.size, i.mtime, i.dir)?; // every name must fit, before the first byte is sent
    }
    Ok(v)
}

/// Everything that can be refused before the first byte of a tar is sent.
async fn plan_archive(st: &AppState, device: Option<PathBuf>, path: &str, names: Option<Vec<String>>) -> Result<Plan, Failure> {
    let bad = |c: StatusCode, e: &str| -> Failure { (c, e.to_string()) };
    let folder = path.trim_matches('/').to_string();
    let rels: Vec<String> = match names {
        None => vec![folder],
        Some(v) if v.iter().all(|n| !n.is_empty() && !n.contains('/')) => v.into_iter().map(|n| if folder.is_empty() { n } else { format!("{folder}/{n}") }).collect(),
        Some(_) => return Err(bad(StatusCode::BAD_REQUEST, "names are file or folder names inside the folder, without a path")),
    };
    plan_rels(st, device, rels, false).await
}

/// The plan of the items `rels` (below the capture folder). `keep_paths`: each keeps its whole path inside the tar (two nights' folders of one
/// name stay apart); without it an item is called by its own name.
async fn plan_rels(st: &AppState, device: Option<PathBuf>, rels: Vec<String>, keep_paths: bool) -> Result<Plan, Failure> {
    let bad = |c: StatusCode, e: &str| -> Failure { (c, e.to_string()) };
    if rels.is_empty() || rels.iter().any(|r| r.is_empty() || !rel_ok(r)) {
        return Err(bad(StatusCode::BAD_REQUEST, "choose a folder to download"));
    }
    // files being written change size under a running tar: refuse, except in stacks/ where the stacker renames finished files into place
    if rels.iter().any(|r| !r.starts_with("stacks")) && st.engine.status.borrow().capture.state != "idle" {
        return Err(bad(StatusCode::CONFLICT, "a capture is running or still writing: wait until it finishes"));
    }
    let root = st.storage.dir();
    let mut tops: Vec<(PathBuf, String)> = vec![];
    for r in &rels {
        // the one door: the path stays under the capture folder (links resolved) and is not one of the box's own files
        let p = match &device {
            None => st.storage.capture_path(r),
            Some(root) => crate::devices::path_under(root, r).and_then(|p| if st.storage.is_protected(&p) { Err("this belongs to the computer itself and is not a capture".into()) } else { Ok(p) }),
        }
        .map_err(|e| bad(StatusCode::BAD_REQUEST, &e))?;
        if std::fs::symlink_metadata(&p).is_ok_and(|m| m.file_type().is_symlink()) {
            return Err(bad(StatusCode::BAD_REQUEST, "invalid path"));
        }
        tops.push((p, if keep_paths { r.clone() } else { r.rsplit('/').next().unwrap_or(r).to_string() }));
    }
    let _ = &root;
    let top = if tops.len() == 1 { tops[0].1.clone() } else { "selection".to_string() };
    match tokio::task::spawn_blocking(move || build_items(&tops))
    .await
    {
        Ok(Ok(items)) => Ok(Plan { items, top }),
        Ok(Err(e)) => Err((StatusCode::BAD_REQUEST, e)),
        Err(e) => Err((StatusCode::INTERNAL_SERVER_ERROR, e.to_string())),
    }
}

/// Plans waiting for their download: the URL of a selection of hundreds of names is too long for HTTP/2 (431), so the page posts the
/// names, gets a short token and downloads that. Memory only, short lived, bounded.
const PLAN_TTL: std::time::Duration = std::time::Duration::from_secs(600);
const PLAN_MAX: usize = 32;
const NAMES_MAX: usize = 100_000;

static PLANS: std::sync::Mutex<Vec<(String, std::time::Instant, Plan)>> = std::sync::Mutex::new(Vec::new());

fn new_token() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut t = String::new();
    for i in 0..2u8 {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u8(i);
        h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
        t.push_str(&format!("{:016x}", h.finish()));
    }
    t
}

fn store_plan(plan: Plan, ttl: std::time::Duration) -> String {
    let token = new_token();
    let mut g = PLANS.lock().unwrap();
    let now = std::time::Instant::now();
    g.retain(|(_, t, _)| now.duration_since(*t) < ttl);
    while g.len() >= PLAN_MAX {
        g.remove(0);
    }
    g.push((token.clone(), now, plan));
    token
}

fn take_plan(token: &str, ttl: std::time::Duration) -> Option<Plan> {
    let g = PLANS.lock().unwrap();
    g.iter().find(|(k, t, _)| k == token && t.elapsed() < ttl).map(|(_, _, p)| p.clone())
}

#[derive(Deserialize)]
pub struct ArchiveBody {
    #[serde(default)]
    path: String,
    #[serde(default)]
    names: Vec<String>,
    /// Folders anywhere below the capture folder (a night's frames); with them `path` and `names` are not read.
    #[serde(default)]
    folders: Vec<String>,
    #[serde(default)]
    device: Option<String>,
}

/// `POST /api/files/archive {path, names}`: checks everything the download checks, keeps the plan for ten minutes and answers
/// `{token, size, files}`; then `GET /api/files/archive?token=...` streams it. Errors are JSON here, in the page, not in a saved file.
pub async fn files_archive_prepare(State(st): State<AppState>, Json(b): Json<ArchiveBody>) -> Response {
    if b.names.len() > NAMES_MAX || b.folders.len() > NAMES_MAX {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": format!("too many items selected (at most {NAMES_MAX}): download the folder instead") }))).into_response();
    }
    let names = if b.names.is_empty() { None } else { Some(b.names) };
    let device = match crate::transferapi::root_for(&st, b.device.as_deref()).await {
        Ok(r) => r,
        Err(r) => return r,
    };
    let planned = if b.folders.is_empty() { plan_archive(&st, device, &b.path, names).await } else { plan_rels(&st, device, b.folders, true).await };
    match planned {
        Ok(plan) => {
            let (size, files) = (plan.length(), plan.items.iter().filter(|i| !i.dir).count());
            let token = store_plan(plan, PLAN_TTL);
            Json(json!({ "token": token, "size": size, "files": files })).into_response()
        }
        Err((c, e)) => (c, Json(json!({ "error": e }))).into_response(),
    }
}

/// `GET /api/files/archive?token=<token>` or `?path=<folder or file>[&names=<JSON array>]`: the tar, streamed (nothing is copied on the drive).
pub async fn files_archive(State(st): State<AppState>, Query(q): Query<ListQuery>) -> Response {
    let bad = |c: StatusCode, e: String| (c, Json(json!({ "error": e }))).into_response();
    let plan = if !q.token.is_empty() {
        match take_plan(&q.token, PLAN_TTL) {
            Some(p) => p,
            None => return bad(StatusCode::NOT_FOUND, "this download has expired: choose the items again".into()),
        }
    } else {
        let names = if q.names.is_empty() {
            None
        } else {
            match serde_json::from_str::<Vec<String>>(&q.names) {
                Ok(v) => Some(v),
                Err(e) => return bad(StatusCode::BAD_REQUEST, format!("names must be a JSON array of names: {e}")),
            }
        };
        let device = match crate::transferapi::root_for(&st, q.device.as_deref()).await {
            Ok(r) => r,
            Err(r) => return r,
        };
        match plan_archive(&st, device, &q.path, names).await {
            Ok(p) => p,
            Err((c, e)) => return bad(c, e),
        }
    };
    let length = plan.length();
    let (items, top) = (plan.items, plan.top);
    // state: next item, open file with bytes left, pending zero padding, finished
    struct S {
        items: std::vec::IntoIter<Item>,
        cur: Option<(tokio::fs::File, u64, String, u64)>,
        pad: u64,
        end: bool,
    }
    let state = S { items: items.into_iter(), cur: None, pad: 0, end: false };
    let stream = futures_util::stream::unfold(state, |mut s| async move {
        if s.pad > 0 {
            let p = vec![0u8; s.pad as usize];
            s.pad = 0;
            return Some((Ok::<_, std::io::Error>(p), s));
        }
        if let Some((f, left, name, total)) = s.cur.as_mut() {
            if *left > 0 {
                let mut buf = vec![0u8; (*left).min(256 * 1024) as usize];
                return match f.read(&mut buf).await {
                    Ok(0) => {
                        let e = std::io::Error::new(std::io::ErrorKind::UnexpectedEof, format!("{name} got shorter while it was being downloaded"));
                        s.end = true;
                        s.cur = None;
                        Some((Err(e), s))
                    }
                    Ok(n) => {
                        buf.truncate(n);
                        *left -= n as u64;
                        if *left == 0 {
                            s.pad = padded(*total) - *total;
                        }
                        Some((Ok(buf), s))
                    }
                    Err(e) => {
                        s.end = true;
                        s.cur = None;
                        Some((Err(e), s))
                    }
                };
            }
            s.cur = None;
        }
        if s.end {
            return None;
        }
        match s.items.next() {
            Some(i) => {
                let h = header_block(&i.arc, i.size, i.mtime, i.dir).ok()?;
                if !i.dir && i.size > 0 {
                    match tokio::fs::File::open(&i.path).await {
                        Ok(f) => s.cur = Some((f, i.size, i.arc.clone(), i.size)),
                        Err(e) => {
                            s.end = true;
                            return Some((Err(e), s));
                        }
                    }
                }
                Some((Ok(h.to_vec()), s))
            }
            None => {
                s.end = true;
                Some((Ok(vec![0u8; 1024]), s))
            }
        }
    });
    // the tar waits for its turn and gives way to a capture (downloads.rs)
    let ticket = st.opts.downloads.admit().await;
    let rx = st.engine.status.clone();
    let stream = Body::from_stream(stream);
    let stream = st.opts.downloads.pace(ticket, stream, move || crate::downloads::capture_busy(&rx.borrow()));
    Response::builder()
        .header(header::CONTENT_TYPE, "application/x-tar")
        .header(header::CONTENT_LENGTH, length)
        .header(header::CONTENT_DISPOSITION, format!("attachment; filename=\"{top}.tar\""))
        .body(stream)
        .unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The totals as an exact, immediate count (what the answers were before the memory).
    fn exact(p: &Path) -> Option<(Total, u64)> {
        let (bytes, files, capped) = walk_until(p, &mut WALK_CAP.clone(), &|| false)?;
        Some((Total { bytes, files, capped }, 0))
    }

    fn list(root: &Path, rel: &str) -> Result<Value, String> {
        super::list(root, rel, &Totals { get: &exact, capturing: false })
    }

    fn search(root: &Path, q: &str) -> Result<Value, String> {
        super::search(root, q, &Totals { get: &exact, capturing: false }, &SearchLimit { time: Duration::from_secs(5), scan: 1_000_000 })
    }

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rf-browse-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn only_a_folder_that_is_not_there_is_said_to_be_gone() {
        let d = tmp("gone");
        assert!(list(&d, "stacks/2026-12-10").unwrap_err().starts_with(GONE));
        assert_eq!(answer_response(Some(list(&d, "nothing"))).status(), StatusCode::NOT_FOUND);
        assert_eq!(answer_response(None).status(), StatusCode::SERVICE_UNAVAILABLE);
    }

    #[test]
    fn a_part_file_is_never_listed() {
        assert!(hidden("frame_000001.fits.part") && hidden("stack_x.fits.part") && !hidden("frame_000001.fits"));
    }

    #[test]
    fn a_folders_stacks_are_graded_against_each_other_and_unmeasured_ones_say_so() {
        use skyctl_stack::measure::Measure;
        let d = tmp("grades");
        std::fs::create_dir_all(d.join("stacks/2026-12-08")).unwrap();
        let m = |level: f64| Measure { level, sharp: 0.05, noise: 0.02, gradient: 0.02, masked: false, kept_brightness_rel: None, quilt: None, quilt_raw: None, quilt_img: None, border: None, grid: None, border_img: None };
        let mut manifest = vec![];
        for (i, level) in [Some(1000.0), Some(1050.0), Some(980.0), Some(1020.0), Some(300.0), None].into_iter().enumerate() {
            let name = format!("stack_{i}.fits");
            std::fs::write(d.join("stacks/2026-12-08").join(&name), b"x").unwrap();
            let mut e = json!({ "source": format!("2026-12-08/seq_{i}.ser"), "output": format!("2026-12-08/{name}"), "frames": 100, "kept": 10, "exposure_us": 500.0, "gain": 100.0 });
            if let Some(l) = level {
                e["measure"] = serde_json::to_value(m(l)).unwrap();
            }
            manifest.push(e);
        }
        std::fs::write(d.join("stacks/manifest.json"), serde_json::to_vec(&manifest).unwrap()).unwrap();
        let v = list(&d, "stacks/2026-12-08").unwrap();
        let by = |n: &str| v["entries"].as_array().unwrap().iter().find(|e| e["name"] == n).unwrap().clone();
        assert_eq!(by("stack_0.fits")["grade"], "good");
        assert_eq!(by("stack_4.fits")["grade"], "dark");
        assert!(by("stack_4.fits")["reason"].as_str().unwrap().contains("of this folder's median"));
        assert!(by("stack_4.fits")["quality"].as_u64().unwrap() < by("stack_0.fits")["quality"].as_u64().unwrap());
        assert!(by("stack_4.fits")["level_rel"].as_f64().unwrap() < 0.35);
        assert_eq!(by("stack_5.fits")["measured"], false);
        assert!(by("stack_5.fits").get("grade").is_none());
        assert_eq!(by("stack_0.fits")["measured"], true);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_thousand_names_make_one_plan_and_a_token_finds_it_until_it_expires() {
        let d = tmp("token");
        let tops: Vec<(PathBuf, String)> = (0..1200)
            .map(|i| {
                let n = format!("stack_{i:05}.fits");
                std::fs::write(d.join(&n), vec![1u8; 10]).unwrap();
                (d.join(&n), n)
            })
            .collect();
        let items = build_items(&tops).unwrap();
        assert_eq!(items.len(), 1200);
        let plan = Plan { items, top: "selection".into() };
        assert_eq!(plan.length(), 1200 * (512 + 512) + 1024);
        let ttl = std::time::Duration::from_secs(600);
        let t = store_plan(plan.clone(), ttl);
        assert_eq!(t.len(), 32);
        assert_eq!(take_plan(&t, ttl).unwrap().items.len(), 1200);
        assert!(take_plan("nope", ttl).is_none());
        assert!(take_plan(&t, std::time::Duration::ZERO).is_none(), "expired");
        // bounded: the oldest go first
        for _ in 0..PLAN_MAX + 5 {
            store_plan(Plan { items: vec![], top: "x".into() }, ttl);
        }
        assert!(PLANS.lock().unwrap().len() <= PLAN_MAX);
        assert!(take_plan(&t, ttl).is_none());
    }

    #[test]
    fn duplicate_names_and_missing_items_are_refused_with_a_message() {
        let d = tmp("dup");
        std::fs::write(d.join("a.fits"), b"x").unwrap();
        let t = (d.join("a.fits"), "a.fits".to_string());
        assert!(build_items(&[t.clone(), t]).unwrap_err().contains("both called a.fits"));
        assert!(build_items(&[(d.join("gone"), "gone".into())]).is_err());
    }

    #[test]
    fn lists_stacks_inside_nested_folders_and_links_them_to_their_recordings() {
        let d = tmp("list");
        std::fs::create_dir_all(d.join("2026-11-22")).unwrap();
        std::fs::create_dir_all(d.join("stacks/2026-11-22/prominence_1/lane-a")).unwrap();
        std::fs::write(d.join("2026-11-22/burst_1.ser"), vec![0u8; 100]).unwrap();
        std::fs::write(d.join("2026-11-22/burst_1.json"), b"{}").unwrap();
        std::fs::write(d.join("2026-11-22/burst_1.ser.ready"), b"").unwrap();
        std::fs::write(d.join("stacks/2026-11-22/stack_burst_1.fits"), vec![0u8; 50]).unwrap();
        std::fs::write(d.join("stacks/2026-11-22/prominence_1/lane-a/stack_a_c001.fits"), vec![0u8; 20]).unwrap();
        std::fs::create_dir_all(d.join("stacks/.thumbs")).unwrap();
        std::fs::write(
            d.join("stacks/manifest.json"),
            br#"[{"source":"2026-11-22/burst_1.ser","output":"2026-11-22/stack_burst_1.fits","frames":100,"kept":25,"seconds":8.0,"dark_applied":false,"flat_applied":false,"colour":true,"bayer":"RGGB"}]"#,
        )
        .unwrap();
        let top = list(&d, "").unwrap();
        let names: Vec<_> = top["entries"].as_array().unwrap().iter().map(|e| (e["name"].as_str().unwrap().to_string(), e["type"].as_str().unwrap().to_string())).collect();
        assert!(names.contains(&("stacks".into(), "stacks".into())) && names.contains(&("2026-11-22".into(), "day".into())), "{names:?}");
        let day = list(&d, "2026-11-22").unwrap();
        let e = day["entries"].as_array().unwrap();
        assert_eq!(e.len(), 1, "notes and the ready marker travel with the recording: {e:?}");
        assert_eq!(e[0]["stack"]["output"], "stacks/2026-11-22/stack_burst_1.fits");
        let st = list(&d, "stacks/2026-11-22").unwrap();
        let f = st["entries"].as_array().unwrap().iter().find(|e| e["name"] == "stack_burst_1.fits").unwrap();
        assert_eq!((f["type"].as_str(), f["from"]["source"].as_str()), (Some("stack"), Some("2026-11-22/burst_1.ser")));
        assert_eq!((f["from"]["info"]["colour"].as_bool(), f["from"]["info"]["bayer"].as_str()), (Some(true), Some("RGGB")), "a colour stack says so (ADR 0041)");
        let folder = st["entries"].as_array().unwrap().iter().find(|e| e["name"] == "prominence_1").unwrap();
        assert_eq!((folder["type"].as_str(), folder["files"].as_u64(), folder["size"].as_u64()), (Some("prominence"), Some(1), Some(20)));
        assert!(list(&d, "../x").is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn recordings_carry_their_seeing_from_the_manifest_or_the_seeing_store_and_are_compared_in_their_folder() {
        let d = tmp("seeing");
        std::fs::create_dir_all(d.join("2026-12-08/cam")).unwrap();
        std::fs::create_dir_all(d.join("stacks/2026-12-08/cam")).unwrap();
        let sg = |top: f64, jitter: Option<f64>| skyctl_stack::seeing::Seeing { jitter_px: jitter, ..skyctl_stack::seeing::summarise(&[top; 8], None).unwrap() }.with_settings(Some(9000.0), Some(120.0));
        // three bursts with a stack (the summary is in the manifest), one without a stack (in the store), one never looked at
        let mut manifest = vec![];
        for (i, top) in [1.0, 2.0, 4.0].iter().enumerate() {
            std::fs::write(d.join(format!("2026-12-08/cam/seq_{i}.ser")), b"x").unwrap();
            std::fs::write(d.join(format!("stacks/2026-12-08/cam/stack_seq_{i}.fits")), b"x").unwrap();
            manifest.push(json!({ "source": format!("2026-12-08/cam/seq_{i}.ser"), "output": format!("2026-12-08/cam/stack_seq_{i}.fits"), "frames": 8, "kept": 2, "seeing": sg(*top, Some(1.5)) }));
        }
        std::fs::write(d.join("stacks/manifest.json"), serde_json::to_vec(&manifest).unwrap()).unwrap();
        std::fs::write(d.join("2026-12-08/cam/seq_3.ser"), b"x").unwrap();
        std::fs::write(d.join("2026-12-08/cam/seq_4.ser"), b"x").unwrap();
        skyctl_stack::seeing::record(&d.join("stacks"), "2026-12-08/cam/seq_3.ser", &sg(3.0, None)).unwrap();
        let v = list(&d, "2026-12-08/cam").unwrap();
        let by = |n: &str| v["entries"].as_array().unwrap().iter().find(|e| e["name"] == n).unwrap().clone();
        assert_eq!(by("seq_0.ser")["seeing"]["top_mean"], 1.0);
        assert_eq!(by("seq_0.ser")["seeing"]["jitter_px"], 1.5);
        // the median of the four is 2.5
        assert_eq!(by("seq_2.ser")["seeing"]["rel"], 1.6);
        assert_eq!(by("seq_0.ser")["seeing"]["rel"], 0.4);
        assert_eq!(by("seq_3.ser")["seeing"]["top_mean"], 3.0, "from stacks/seeing.json");
        assert!(by("seq_3.ser")["seeing"].get("jitter_px").is_none());
        assert!(by("seq_4.ser").get("seeing").is_none(), "not looked at yet");
        // the stack's own line carries it too
        let st = list(&d, "stacks/2026-12-08/cam").unwrap();
        let f = st["entries"].as_array().unwrap().iter().find(|e| e["name"] == "stack_seq_2.fits").unwrap();
        assert_eq!(f["from"]["info"]["seeing"]["top_mean"], 4.0);
        // fewer than three bursts of one kind: numbers, but nothing to compare with
        std::fs::remove_file(d.join("2026-12-08/cam/seq_2.ser")).unwrap();
        std::fs::remove_file(d.join("2026-12-08/cam/seq_3.ser")).unwrap();
        let v = list(&d, "2026-12-08/cam").unwrap();
        let e = v["entries"].as_array().unwrap().iter().find(|e| e["name"] == "seq_1.ser").unwrap().clone();
        assert_eq!(e["seeing"]["top_mean"], 2.0);
        assert!(e["seeing"].get("rel").is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn tar_headers_are_valid_and_long_names_use_the_prefix_field() {
        let h = header_block("a/b.fits", 1000, 5, false).unwrap();
        assert_eq!(&h[257..262], b"ustar");
        // checksum: the sum of all bytes with the checksum field as spaces
        let mut z = h;
        z[148..156].copy_from_slice(b"        ");
        let sum: u32 = z.iter().map(|b| *b as u32).sum();
        assert_eq!(u32::from_str_radix(std::str::from_utf8(&h[148..154]).unwrap(), 8).unwrap(), sum);
        let long = format!("{}/{}/{}", "d".repeat(60), "e".repeat(60), "f".repeat(40));
        let h = header_block(&long, 1, 0, false).unwrap();
        assert_eq!(&h[345..345 + 121], format!("{}/{}", "d".repeat(60), "e".repeat(60)).as_bytes());
        assert!(header_block(&"x".repeat(300), 1, 0, false).is_err());
    }

    #[test]
    fn a_tar_made_here_is_read_back_by_the_system_tar() {
        // end to end through the same code the endpoint uses
        let d = tmp("tar");
        std::fs::create_dir_all(d.join("day/sub")).unwrap();
        std::fs::write(d.join("day/a.bin"), vec![7u8; 1000]).unwrap();
        std::fs::write(d.join("day/sub/b.bin"), vec![9u8; 512]).unwrap();
        let mut items = vec![];
        collect(&d.join("day"), "day", &mut items).unwrap();
        let mut out = vec![];
        for i in &items {
            out.extend_from_slice(&header_block(&i.arc, i.size, i.mtime, i.dir).unwrap());
            if !i.dir {
                let b = std::fs::read(&i.path).unwrap();
                out.extend_from_slice(&b);
                out.extend(std::iter::repeat(0u8).take((padded(i.size) - i.size) as usize));
            }
        }
        out.extend(std::iter::repeat(0u8).take(1024));
        assert_eq!(out.len() as u64, items.iter().map(|i| 512 + padded(i.size)).sum::<u64>() + 1024);
        let t = d.join("x.tar");
        std::fs::write(&t, &out).unwrap();
        let x = d.join("out");
        std::fs::create_dir_all(&x).unwrap();
        let st = std::process::Command::new("tar").arg("-xf").arg(&t).arg("-C").arg(&x).status();
        if let Ok(st) = st {
            assert!(st.success());
            assert_eq!(std::fs::read(x.join("day/a.bin")).unwrap(), vec![7u8; 1000]);
            assert_eq!(std::fs::read(x.join("day/sub/b.bin")).unwrap(), vec![9u8; 512]);
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn empty_dated_folders_are_not_listed_and_counted_but_nothing_else_is_hidden() {
        let root = tmp("emptydays");
        std::fs::create_dir_all(root.join("2026-12-01/t_cam")).unwrap();
        std::fs::create_dir_all(root.join("2026-12-02")).unwrap();
        std::fs::create_dir_all(root.join("2026-12-03")).unwrap();
        std::fs::write(root.join("2026-12-03/a.ser"), b"x").unwrap();
        std::fs::create_dir_all(root.join("stacks")).unwrap();
        std::fs::create_dir_all(root.join("logs")).unwrap();
        std::fs::create_dir_all(root.join("calibration")).unwrap();
        let v = list(&root, "").unwrap();
        let names: Vec<&str> = v["entries"].as_array().unwrap().iter().map(|e| e["name"].as_str().unwrap()).collect();
        assert_eq!(v["empty_days"], 2);
        for n in ["2026-12-03", "stacks", "logs", "calibration"] {
            assert!(names.contains(&n), "{n} in {names:?}");
        }
        assert!(!names.contains(&"2026-12-01") && !names.contains(&"2026-12-02"), "{names:?}");
    }

    #[test]
    fn search_finds_names_in_every_folder_newest_first_and_refuses_one_letter() {
        let d = std::env::temp_dir().join(format!("skyctl-search-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("2026-11-22/saturn_cam_setup")).unwrap();
        std::fs::create_dir_all(d.join("2026-11-29/moon_cam_setup")).unwrap();
        std::fs::create_dir_all(d.join("stacks/2026-11-29")).unwrap();
        std::fs::write(d.join("2026-11-22/saturn_cam_setup/burst_101010Z_Saturn_b001.ser"), b"x").unwrap();
        std::fs::write(d.join("2026-11-29/moon_cam_setup/burst_141414Z_moon_b001.ser"), b"x").unwrap();
        std::fs::write(d.join("stacks/2026-11-29/stack_burst_141414Z_moon_b001.fits"), b"x").unwrap();
        std::fs::write(d.join("notes.txt"), b"x").unwrap();
        let r = search(&d, "MOON").unwrap();
        let paths: Vec<&str> = r["entries"].as_array().unwrap().iter().map(|e| e["path"].as_str().unwrap()).collect();
        assert!(paths.contains(&"2026-11-29/moon_cam_setup") && paths.contains(&"2026-11-29/moon_cam_setup/burst_141414Z_moon_b001.ser") && paths.contains(&"stacks/2026-11-29/stack_burst_141414Z_moon_b001.fits"), "{paths:?}");
        assert!(!paths.iter().any(|p| p.contains("saturn")) && !paths.contains(&"notes.txt"), "{paths:?}");
        let r = search(&d, "saturn").unwrap();
        assert_eq!(r["entries"].as_array().unwrap().len(), 2, "the folder and the recording");
        assert!(search(&d, "m").is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A walker that blocks until the test lets it go, and counts how many walks ran at the same time.
    fn slow_walker() -> (Arc<Walker>, std::sync::mpsc::Sender<()>, Arc<std::sync::atomic::AtomicUsize>, Arc<std::sync::atomic::AtomicUsize>) {
        let (go, wait) = std::sync::mpsc::channel::<()>();
        let wait = Mutex::new(wait);
        let (now, peak) = (Arc::new(std::sync::atomic::AtomicUsize::new(0)), Arc::new(std::sync::atomic::AtomicUsize::new(0)));
        let (n2, p2) = (now.clone(), peak.clone());
        let w: Arc<Walker> = Arc::new(move |_, stop| {
            let n = n2.fetch_add(1, SeqCst) + 1;
            p2.fetch_max(n, SeqCst);
            // blocked like a saturated drive, until released or told to stop
            let r = loop {
                if wait.lock().unwrap().recv_timeout(Duration::from_millis(5)).is_ok() {
                    break Some((10, 1, false));
                }
                if stop() {
                    break None;
                }
            };
            n2.fetch_sub(1, SeqCst);
            r
        });
        (w, go, now, peak)
    }

    #[tokio::test]
    async fn a_list_answers_in_time_from_its_last_answer_while_the_drive_is_blocked() {
        let b = Browse::new(Arc::new(|_, _| Some((1, 1, false))));
        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let (release, gate) = std::sync::mpsc::channel::<()>();
        // the first answer is made at once
        let c = calls.clone();
        let r = b.answer("k".into(), Duration::ZERO, Duration::from_secs(5), move || { c.fetch_add(1, SeqCst); Ok(json!({ "n": 1 })) }).await.unwrap().unwrap();
        assert_eq!((r["n"].as_i64(), r["stale"].as_bool()), (Some(1), Some(false)));
        // the drive blocks: the next call returns the last answer, stale, at its deadline, and does not start a second computation
        let c = calls.clone();
        let t0 = Instant::now();
        let r = b.answer("k".into(), Duration::ZERO, Duration::from_millis(100), move || { c.fetch_add(1, SeqCst); gate.recv().ok(); Ok(json!({ "n": 2 })) }).await.unwrap().unwrap();
        assert!(t0.elapsed() < Duration::from_secs(3));
        assert_eq!((r["n"].as_i64(), r["stale"].as_bool()), (Some(1), Some(true)));
        assert!(r["age_s"].as_f64().is_some());
        let r = b.answer("k".into(), Duration::ZERO, Duration::from_millis(100), || panic!("one computation per key")).await.unwrap().unwrap();
        assert_eq!(r["stale"], true);
        // a key that was never answered has nothing to give
        assert!(b.answer("other".into(), Duration::ZERO, Duration::from_millis(50), || { std::thread::sleep(Duration::from_millis(300)); Ok(json!({})) }).await.is_none());
        // the drive answers: the next call is fresh again
        release.send(()).unwrap();
        let mut fresh = None;
        for _ in 0..500 {
            let r = b.answer("k".into(), Duration::ZERO, Duration::from_millis(200), || Ok(json!({ "n": 3 }))).await.unwrap().unwrap();
            if r["stale"] == false { fresh = Some(r); break; }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert!(fresh.is_some_and(|r| r["n"].as_i64() >= Some(2)));
        assert_eq!(calls.load(SeqCst), 2);
    }

    #[test]
    fn a_capture_means_no_walk_the_list_shows_names_and_the_last_counts_and_says_the_rest_waits() {
        let root = tmp("capturing");
        std::fs::create_dir_all(root.join("2026-12-03/a")).unwrap();
        std::fs::write(root.join("2026-12-03/a/x.ser"), b"123").unwrap();
        std::fs::create_dir_all(root.join("2026-12-04")).unwrap();
        std::fs::write(root.join("2026-12-04/y.ser"), b"1").unwrap();
        let walks = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let w2 = walks.clone();
        let b = Browse::new(Arc::new(move |_, _| { w2.fetch_add(1, SeqCst); Some((7, 2, false)) }));
        // one folder was counted before the recording began (and is 5 minutes old now)
        b.totals.lock().unwrap().insert(root.join("2026-12-03"), (Instant::now() - Duration::from_secs(300), Total { bytes: 3, files: 1, capped: false }));
        let busy = || true;
        let v = super::list(&root, "", &Totals { get: &|p| b.counted(p, &busy, Instant::now() + Duration::from_secs(5)), capturing: true }).unwrap();
        let by = |n: &str| v["entries"].as_array().unwrap().iter().find(|e| e["name"] == n).unwrap().clone();
        assert_eq!((by("2026-12-03")["counted"].as_bool(), by("2026-12-03")["size"].as_u64(), by("2026-12-03")["size_age_s"].as_u64()), (Some(true), Some(3), Some(300)));
        assert_eq!((by("2026-12-04")["counted"].as_bool(), by("2026-12-04")["size"].as_u64()), (Some(false), Some(0)));
        assert_eq!((v["totals_pending"].as_bool(), v["totals_paused"].as_bool()), (Some(true), Some(true)));
        assert_eq!(walks.load(SeqCst), 0, "nothing was walked while a capture ran");
        // and the background count does not start, and forgets what it was asked
        b.count_in_background(Arc::new(|| true));
        assert!(b.wanted.lock().unwrap().is_empty() && walks.load(SeqCst) == 0 && !b.counting.load(SeqCst));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn when_the_recording_is_over_the_folders_are_counted_one_at_a_time_in_the_background() {
        let root = tmp("background");
        for d in ["2026-12-03", "2026-12-04", "2026-12-05"] {
            std::fs::create_dir_all(root.join(d)).unwrap();
            std::fs::write(root.join(d).join("a.ser"), b"x").unwrap();
        }
        let (w, go, _now, peak) = slow_walker();
        let b = Browse::new(w);
        // an idle list whose inline count has no time left (a slow drive) leaves all three to the thread
        let v = super::list(&root, "", &Totals { get: &|p| b.counted(p, &|| false, Instant::now()), capturing: false }).unwrap();
        assert_eq!((v["totals_pending"].as_bool(), v["totals_paused"].as_bool()), (Some(true), Some(false)));
        assert_eq!(b.wanted.lock().unwrap().len(), 3);
        b.count_in_background(Arc::new(|| false));
        b.count_in_background(Arc::new(|| false)); // a second call starts nothing
        for _ in 0..3 {
            go.send(()).unwrap();
        }
        let until = Instant::now() + Duration::from_secs_f64(20.0 * crate::engine::test_slack());
        while b.totals.lock().unwrap().len() < 3 && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(b.totals.lock().unwrap().len(), 3);
        assert_eq!(peak.load(SeqCst), 1, "one count at a time");
        let v = super::list(&root, "", &Totals { get: &|p| b.counted(p, &|| true, Instant::now()), capturing: false }).unwrap();
        assert_eq!(v["totals_pending"], false);
        assert_eq!(v["entries"][0]["size"], 10);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_count_gives_up_when_a_capture_starts() {
        let root = tmp("giveup");
        std::fs::create_dir_all(root.join("2026-12-03")).unwrap();
        let (w, _go, now, _peak) = slow_walker();
        let b = Browse::new(w);
        b.wanted.lock().unwrap().push_back(root.join("2026-12-03"));
        let capture = Arc::new(AtomicBool::new(false));
        let c2 = capture.clone();
        b.count_in_background(Arc::new(move || c2.load(SeqCst)));
        let until = Instant::now() + Duration::from_secs_f64(20.0 * crate::engine::test_slack());
        while now.load(SeqCst) == 0 && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(now.load(SeqCst), 1, "the walk is running (and blocked)");
        capture.store(true, SeqCst);
        while b.counting.load(SeqCst) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(!b.counting.load(SeqCst) && b.totals.lock().unwrap().is_empty(), "it stopped and kept nothing");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_search_stops_at_its_limit_and_says_so() {
        let d = tmp("searchlimit");
        for i in 0..50 {
            std::fs::write(d.join(format!("moon_{i:03}.ser")), b"x").unwrap();
        }
        let t = Totals { get: &|_| None, capturing: false };
        let r = super::search(&d, "moon", &t, &SearchLimit { time: Duration::from_secs(5), scan: 10 }).unwrap();
        assert_eq!(r["partial"], true);
        assert!(r["entries"].as_array().unwrap().len() <= 10);
        let r = super::search(&d, "moon", &t, &SearchLimit { time: Duration::from_secs(5), scan: 1000 }).unwrap();
        assert_eq!((r["partial"].as_bool(), r["entries"].as_array().unwrap().len()), (Some(false), 50));
        let _ = std::fs::remove_dir_all(&d);
    }
}
