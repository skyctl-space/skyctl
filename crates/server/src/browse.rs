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
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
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

/// (bytes, files, capped) below a folder.
fn walk(p: &Path, budget: &mut usize) -> (u64, usize, bool) {
    let (mut bytes, mut files, mut capped) = (0, 0, false);
    let Ok(rd) = std::fs::read_dir(p) else { return (0, 0, false) };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if hidden(&name) {
            continue;
        }
        if *budget == 0 {
            return (bytes, files, true);
        }
        *budget -= 1;
        // a capture is never a link: nothing here follows one out of the folder (review 2 of #507, N3)
        let Ok(md) = std::fs::symlink_metadata(e.path()) else { continue };
        if md.file_type().is_symlink() {
            continue;
        }
        if md.is_dir() {
            let (b, f, c) = walk(&e.path(), budget);
            bytes += b;
            files += f;
            capped |= c;
        } else {
            bytes += md.len();
            files += 1;
        }
    }
    (bytes, files, capped)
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

fn list(root: &Path, rel: &str) -> Result<Value, String> {
    if !rel_ok(rel) {
        return Err("invalid path".into());
    }
    let dir = if rel.is_empty() { root.to_path_buf() } else { crate::files::resolve(root, rel)? };
    let rd = std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", if rel.is_empty() { "the drive" } else { rel }))?;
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
    let mut budget = WALK_CAP;
    let folder_stacks: Vec<String> = if rel.starts_with("stacks/") { names.iter().filter(|n| n.ends_with(".fits")).map(|n| format!("{rel}/{n}")).collect() } else { vec![] };
    let quality = stack_quality(&links, &folder_stacks);
    let folder_recordings: Vec<String> = names.iter().filter(|n| n.to_lowercase().ends_with(".ser")).map(|n| if rel.is_empty() { n.to_string() } else { format!("{rel}/{n}") }).collect();
    let seeing = seeing_of_folder(&links, &folder_recordings);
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
        let (size, files, capped) = if is_dir { walk(path, &mut budget) } else { (md.len(), 1, false) };
        let mut e = json!({ "name": name, "path": rpath, "dir": is_dir, "type": kind, "size": size, "files": files, "capped": capped, "modified": mtime(md) });
        if let Some(l) = links.by_source.get(&rpath) {
            e["stack"] = l.clone();
        }
        if let Some(l) = links.by_output.get(&rpath) {
            e["from"] = l.clone();
        }
        if let Some(sg) = seeing.get(&rpath) {
            e["seeing"] = sg.clone();
        }
        if let (Some(q), Some(o)) = (quality.get(&rpath), e.as_object_mut()) {
            o.extend(q.as_object().cloned().unwrap_or_default());
        }
        entries.push(e);
    }
    Ok(json!({ "path": rel, "entries": entries, "empty_days": empty_days }))
}

const SEARCH_MAX: usize = 200;
const SEARCH_DEPTH: usize = 6;

/// Every file and folder on the drive whose name holds `q` (any case), at most `SEARCH_MAX`, newest first, in the shape `list` gives.
fn search(root: &Path, q: &str) -> Result<Value, String> {
    let needle = q.trim().to_lowercase();
    if needle.chars().count() < 2 {
        return Err("type at least 2 letters to search".into());
    }
    let links = stack_links(root);
    let mut budget = WALK_CAP;
    let mut out: Vec<Value> = vec![];
    let mut todo: Vec<(PathBuf, String, usize)> = vec![(root.to_path_buf(), String::new(), 0)];
    'all: while let Some((dir, rel, depth)) = todo.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if hidden(&name) { continue; }
            let Ok(md) = std::fs::symlink_metadata(e.path()) else { continue };
            if md.file_type().is_symlink() { continue; }
            let rpath = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
            let is_dir = md.is_dir();
            if is_dir && depth < SEARCH_DEPTH { todo.push((e.path(), rpath.clone(), depth + 1)); }
            if !name.to_lowercase().contains(&needle) { continue; }
            let kind = classify(&rpath, &name, is_dir, depth);
            let (size, files, capped) = if is_dir { walk(&e.path(), &mut budget) } else { (md.len(), 1, false) };
            let mut v = json!({ "name": name, "path": rpath, "dir": is_dir, "type": kind, "size": size, "files": files, "capped": capped, "modified": mtime(&md) });
            if let Some(l) = links.by_source.get(&rpath) { v["stack"] = l.clone(); }
            if let Some(l) = links.by_output.get(&rpath) { v["from"] = l.clone(); }
            out.push(v);
            if out.len() >= SEARCH_MAX { break 'all; }
        }
    }
    out.sort_by(|a, b| b["modified"].as_i64().unwrap_or(0).cmp(&a["modified"].as_i64().unwrap_or(0)));
    Ok(json!({ "query": q.trim(), "entries": out, "capped": out.len() >= SEARCH_MAX }))
}

#[derive(Deserialize)]
pub struct SearchQuery { q: String }

/// `GET /api/files/search?q=<text>`: names containing the text, in every folder of the drive.
pub async fn files_search(State(st): State<AppState>, Query(q): Query<SearchQuery>) -> Response {
    let root = st.storage.dir();
    match tokio::task::spawn_blocking(move || search(&root, &q.q)).await {
        Ok(Ok(v)) => Json(v).into_response(),
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

/// `GET /api/files/list?path=<folder>`: one folder of the drive ("" is the top).
pub async fn files_list(State(st): State<AppState>, Query(q): Query<ListQuery>) -> Response {
    let root = st.storage.dir();
    match tokio::task::spawn_blocking(move || list(&root, q.path.trim_matches('/'))).await {
        Ok(Ok(v)) => Json(v).into_response(),
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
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
async fn plan_archive(st: &AppState, path: &str, names: Option<Vec<String>>) -> Result<Plan, Failure> {
    let bad = |c: StatusCode, e: &str| -> Failure { (c, e.to_string()) };
    let folder = path.trim_matches('/').to_string();
    let rels: Vec<String> = match names {
        None => vec![folder],
        Some(v) if v.iter().all(|n| !n.is_empty() && !n.contains('/')) => v.into_iter().map(|n| if folder.is_empty() { n } else { format!("{folder}/{n}") }).collect(),
        Some(_) => return Err(bad(StatusCode::BAD_REQUEST, "names are file or folder names inside the folder, without a path")),
    };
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
        let p = st.storage.capture_path(r).map_err(|e| bad(StatusCode::BAD_REQUEST, &e))?;
        if std::fs::symlink_metadata(&p).is_ok_and(|m| m.file_type().is_symlink()) {
            return Err(bad(StatusCode::BAD_REQUEST, "invalid path"));
        }
        tops.push((p, r.rsplit('/').next().unwrap_or(r).to_string()));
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
}

/// `POST /api/files/archive {path, names}`: checks everything the download checks, keeps the plan for ten minutes and answers
/// `{token, size, files}`; then `GET /api/files/archive?token=...` streams it. Errors are JSON here, in the page, not in a saved file.
pub async fn files_archive_prepare(State(st): State<AppState>, Json(b): Json<ArchiveBody>) -> Response {
    if b.names.len() > NAMES_MAX {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": format!("too many items selected (at most {NAMES_MAX}): download the folder instead") }))).into_response();
    }
    let names = if b.names.is_empty() { None } else { Some(b.names) };
    match plan_archive(&st, &b.path, names).await {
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
        match plan_archive(&st, &q.path, names).await {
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

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rf-browse-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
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
}
