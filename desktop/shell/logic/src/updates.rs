//! The desktop app's side of Settings > Updates (ADR 0098, decision 11): the shell is the update helper. The server writes a request file in
//! `<state>/updates/desktop/`; the shell reads it, copies the settings, installs through the Tauri updater and writes `progress.json`. Everything that can be
//! decided without Tauri is here, so it is tested on any system: the closed request, the version grammar and the endpoint of a release, the settings copy and
//! its index (the same hashes the server compares), the pin file, the progress file and the way back that the new version asks for.

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};

/// `<state>/updates/desktop`: where the server and the shell meet.
pub fn dir(state: &Path) -> PathBuf {
    state.join("updates").join("desktop")
}

/// The first release with this page: nothing older is offered or installed (ADR 0098, decision 6).
pub const FLOOR: &str = "1.0.0-beta5";

/// The updater endpoint that names one release's signed installer (`latest.json` on Windows, `latest-macos.json` on macOS).
pub fn endpoint(version: &str, macos: bool) -> Option<String> {
    is_version(version).then(|| format!("https://github.com/skyctl-space/skyctl/releases/download/v{version}/{}", if macos { "latest-macos.json" } else { "latest.json" }))
}

/// `1.0.2` or `1.0.0-beta5`: digits, then an optional `-beta<digits>` (or `-rc<digits>`); nothing else reaches a URL or a comparator.
pub fn is_version(v: &str) -> bool {
    let (core, pre) = match v.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (v, None),
    };
    let nums: Vec<&str> = core.split('.').collect();
    let num = |s: &str| !s.is_empty() && s.len() <= 5 && s.bytes().all(|b| b.is_ascii_digit());
    if nums.len() != 3 || !nums.iter().all(|n| num(n)) {
        return false;
    }
    match pre {
        None => true,
        Some(p) => ["beta", "rc"].iter().any(|k| p.strip_prefix(k).is_some_and(num)),
    }
}

/// The versions compared the way semver does (the order tauri-plugin-updater uses), for the floor: `1.0.0-beta5 < 1.0.0`.
fn key(v: &str) -> (u32, u32, u32, u8, u32) {
    let (core, pre) = match v.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (v, None),
    };
    let n: Vec<u32> = core.split('.').map(|x| x.parse().unwrap_or(0)).collect();
    let (rank, num) = match pre {
        None => (3, 0),
        Some(p) => (if p.starts_with("rc") { 2 } else { 1 }, p.trim_start_matches(|c: char| c.is_ascii_alphabetic()).parse().unwrap_or(0)),
    };
    (n[0], n[1], n[2], rank, num)
}

pub fn at_least_floor(v: &str) -> bool {
    key(v) >= key(FLOOR)
}

/// What the server asks of the shell. A closed schema: another key refuses the request.
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub id: String,
    /// `update` or `go_back`
    pub mode: String,
    pub from: String,
    pub version: String,
    /// going back: `copy` or `keep`
    pub restore: Option<String>,
}

pub fn parse_request(text: &str) -> Result<Request, String> {
    if text.len() > 8 * 1024 {
        return Err("the request is too large".into());
    }
    let v: Value = serde_json::from_str(text).map_err(|_| "the request cannot be read".to_string())?;
    let o = v.as_object().ok_or("the request is not an object")?;
    for k in o.keys() {
        if !["v", "verb", "id", "mode", "from", "version", "restore", "good"].contains(&k.as_str()) {
            return Err(format!("unknown key {k}"));
        }
    }
    if v["v"] != 1 || v["verb"] != "install" {
        return Err("not an install request".into());
    }
    let s = |k: &str| v[k].as_str().map(str::to_string);
    let id = s("id").filter(|i| !i.is_empty() && i.len() <= 40 && i.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')).ok_or("not an id")?;
    let mode = s("mode").filter(|m| m == "update" || m == "go_back").ok_or("not a mode")?;
    let version = s("version").filter(|x| is_version(x)).ok_or("not a version")?;
    let from = s("from").filter(|x| is_version(x)).ok_or("not a version")?;
    let restore = match v.get("restore") {
        None | Some(Value::Null) => None,
        Some(r) => Some(r.as_str().filter(|r| *r == "copy" || *r == "keep").ok_or("not a restore choice")?.to_string()),
    };
    if mode == "go_back" && (key(&version) >= key(&from) || !at_least_floor(&version)) {
        return Err("going back goes to an older version from the floor on".into());
    }
    if mode == "update" && key(&version) <= key(&from) {
        return Err("an update goes to a newer version".into());
    }
    Ok(Request { id, mode, from, version, restore })
}

// ---- pin ---------------------------------------------------------------------------------------------------------------------------------------

/// `pin.json` is written by the server (`{"on": true}`) and read by the shell before it installs anything, also its own tray menu's update.
pub fn pinned(dir: &Path) -> bool {
    read_small(&dir.join("pin.json")).is_some_and(|v| v["on"] == true)
}

fn read_small(p: &Path) -> Option<Value> {
    let md = fs::symlink_metadata(p).ok()?;
    if !md.is_file() || md.len() > 64 * 1024 {
        return None;
    }
    serde_json::from_str(&fs::read_to_string(p).ok()?).ok()
}

// ---- progress ----------------------------------------------------------------------------------------------------------------------------------

/// `20261230T030640Z` of a Unix time.
pub fn stamp(unix: i64) -> String {
    let days = unix.div_euclid(86400);
    let rem = unix.rem_euclid(86400);
    // Howard Hinnant's civil-from-days
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}{m:02}{d:02}T{:02}{:02}{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// `progress.json`, the shape the page reads (the same as the Linux helper's).
pub struct Progress {
    pub dir: PathBuf,
    pub id: String,
    pub mode: String,
    pub from: String,
    pub to: String,
    pub started: String,
    pub journal: Vec<String>,
}

impl Progress {
    pub fn new(dir: &Path, r: &Request) -> Progress {
        Progress { dir: dir.to_path_buf(), id: r.id.clone(), mode: r.mode.clone(), from: r.from.clone(), to: r.version.clone(), started: stamp(now()), journal: Vec::new() }
    }

    fn write(&self, mut v: Value) {
        v["v"] = json!(1);
        v["id"] = json!(self.id);
        v["mode"] = json!(self.mode);
        v["from"] = json!(self.from);
        v["to"] = json!(self.to);
        v["started_at"] = json!(self.started);
        v["updated_at"] = json!(stamp(now()));
        v["journal"] = json!(self.journal.iter().rev().take(40).rev().collect::<Vec<_>>());
        let tmp = self.dir.join("progress.json.tmp");
        if fs::write(&tmp, v.to_string()).is_ok() {
            let _ = fs::rename(&tmp, self.dir.join("progress.json"));
        }
    }

    pub fn phase(&mut self, phase: &str) {
        self.journal.push(format!("{} {phase}", stamp(now())));
        self.write(json!({"phase": phase}));
    }

    pub fn note(&mut self, line: &str) {
        self.journal.push(format!("{} {line}", stamp(now())));
    }

    /// `result`: `done`, `went_back` or `failed`; `reason` one of the codes the page knows (`no_answer`, `apt_failed`... here `download_failed`, `install_failed`).
    pub fn end(&mut self, result: &str, reason: Option<&str>) {
        self.journal.push(format!("{} {result}{}", stamp(now()), reason.map(|r| format!(" ({r})")).unwrap_or_default()));
        self.write(json!({"phase": "ended", "result": result, "reason": reason, "ended_at": stamp(now()), "back_ok": result == "went_back"}));
    }
}

// ---- what is waiting for the new version ---------------------------------------------------------------------------------------------------------

/// `pending.json`: written before the installer runs, read by the NEW version's shell when it starts.
pub struct Pending {
    pub request: Request,
    /// when the new version has to answer by (Unix seconds)
    pub deadline: i64,
    /// the settings copy taken before this install (put back if the person goes back)
    pub copy: Option<String>,
    /// the new version did not answer and the person said yes to going back: the old version that starts next ends this install as `went_back`
    pub back: bool,
}

pub const ANSWER_S: i64 = 240;

pub fn write_pending(dir: &Path, p: &Pending) -> std::io::Result<()> {
    let r = &p.request;
    fs::write(dir.join("pending.json"), json!({"v": 1, "id": r.id, "mode": r.mode, "from": r.from, "to": r.version, "restore": r.restore, "deadline": p.deadline, "copy": p.copy, "back": p.back}).to_string())
}

pub fn read_pending(dir: &Path) -> Option<Pending> {
    let v = read_small(&dir.join("pending.json"))?;
    let (id, to, from) = (v["id"].as_str()?, v["to"].as_str()?, v["from"].as_str()?);
    let mode = v["mode"].as_str()?;
    if !is_version(to) || !is_version(from) {
        return None;
    }
    Some(Pending { request: Request { id: id.to_string(), mode: mode.to_string(), from: from.to_string(), version: to.to_string(), restore: v["restore"].as_str().map(str::to_string) }, deadline: v["deadline"].as_i64()?, copy: v["copy"].as_str().map(str::to_string), back: v["back"] == true })
}

pub fn clear_pending(dir: &Path) {
    let _ = fs::remove_file(dir.join("pending.json"));
}

/// What a freshly started shell makes of a pending install, given the version it runs now and the time.
#[derive(Debug, PartialEq, Eq)]
pub enum Resume {
    /// nothing was pending
    Nothing,
    /// the installer did not replace the app: still the old version
    NotInstalled,
    /// the person went back after the new version did not answer, and the old version is running again
    WentBack,
    /// the new version runs: wait for its server to answer until `deadline`, then it is done, or the person is asked to go back
    Watch,
}

pub fn resume(pending: Option<&Pending>, running: &str) -> Resume {
    match pending {
        None => Resume::Nothing,
        Some(p) if p.back && p.request.from == running => Resume::WentBack,
        Some(p) if p.request.version == running => Resume::Watch,
        Some(_) => Resume::NotInstalled,
    }
}

// ---- the settings copy ---------------------------------------------------------------------------------------------------------------------------

const SKIP_DIRS: &[&str] = &["captures", "logs", "updates", "sky", "cache", "tmp", "crash"];
const MAX_FILE: u64 = 8 * 1024 * 1024;
const MAX_TOTAL: u64 = 256 * 1024 * 1024;

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn walk(root: &Path, rel: &Path, out: &mut Vec<(PathBuf, u64)>) {
    let Ok(rd) = fs::read_dir(root.join(rel)) else { return };
    for e in rd.flatten() {
        let name = e.file_name();
        let Some(n) = name.to_str() else { continue };
        let r = rel.join(n);
        let Ok(md) = fs::symlink_metadata(e.path()) else { continue };
        if md.is_dir() {
            if rel.as_os_str().is_empty() && SKIP_DIRS.contains(&n) {
                continue;
            }
            walk(root, &r, out);
        } else if md.is_file() && md.len() <= MAX_FILE && !n.ends_with(".tmp") && !n.ends_with(".sock") && !n.ends_with(".pid") && !n.contains("token") {
            out.push((r, md.len()));
        }
    }
}

fn sections(text: &str) -> Value {
    let Ok(v) = serde_json::from_str::<Value>(text) else { return Value::Null };
    let Some(o) = v.as_object() else { return Value::Null };
    Value::Object(o.iter().map(|(k, v)| (k.clone(), json!(hex(&Sha256::digest(v.to_string().as_bytes()))))).collect())
}

/// Copies the settings (never the recordings, logs, the update history, the sky packs, tokens or anything over 8 MiB) to `<dir>/copies/<version>-<stamp>/files`
/// and adds it to `copies.json` (names, sizes and hashes, no contents; the newest 20 are kept). Returns the copy's name.
pub fn copy_settings(state: &Path, dir: &Path, version: &str, unix: i64) -> Result<String, String> {
    if !is_version(version) {
        return Err("not a version".into());
    }
    let mut files = Vec::new();
    walk(state, Path::new(""), &mut files);
    if files.iter().map(|f| f.1).sum::<u64>() > MAX_TOTAL {
        return Err("the settings folder is larger than expected".into());
    }
    let name = format!("{version}-{}", stamp(unix));
    let base = dir.join("copies").join(&name).join("files");
    let mut manifest = serde_json::Map::new();
    for (rel, size) in &files {
        let bytes = fs::read(state.join(rel)).map_err(|e| e.to_string())?;
        let to = base.join(rel);
        fs::create_dir_all(to.parent().unwrap_or(&base)).map_err(|e| e.to_string())?;
        fs::write(&to, &bytes).map_err(|e| e.to_string())?;
        let mut e = json!({"size": size, "sha256": hex(&Sha256::digest(&bytes))});
        if rel == Path::new("skyctl.json") {
            e["sections"] = sections(&String::from_utf8_lossy(&bytes));
        }
        manifest.insert(rel.to_string_lossy().replace('\\', "/"), e);
    }
    let mut idx = read_small(&dir.join("copies.json")).unwrap_or(json!({"v": 1}));
    let mut copies: Vec<Value> = idx["copies"].as_array().cloned().unwrap_or_default();
    copies.push(json!({"name": name, "version": version, "taken_at": stamp(unix), "files": manifest}));
    while copies.len() > 20 {
        if let Some(old) = copies.remove(0)["name"].as_str() {
            let _ = fs::remove_dir_all(dir.join("copies").join(old));
        }
    }
    idx["v"] = json!(1);
    idx["copies"] = json!(copies);
    if idx.get("kept").is_none() {
        idx["kept"] = json!([]);
    }
    fs::write(dir.join("copies.json"), idx.to_string()).map_err(|e| e.to_string())?;
    Ok(name)
}

/// The newest copy taken when `version` was left.
pub fn copy_of(dir: &Path, version: &str) -> Option<String> {
    let idx = read_small(&dir.join("copies.json"))?;
    let mut c: Vec<&Value> = idx["copies"].as_array()?.iter().filter(|e| e["version"] == version).collect();
    c.sort_by_key(|e| e["taken_at"].as_str().unwrap_or_default().to_string());
    c.last().and_then(|e| e["name"].as_str()).map(str::to_string)
}

/// The newest copy taken when `version` was left, other than `not` (the one just taken before this install, which is of today's settings).
pub fn copy_of_before(dir: &Path, version: &str, not: Option<&str>) -> Option<String> {
    let idx = read_small(&dir.join("copies.json"))?;
    let mut c: Vec<&Value> = idx["copies"].as_array()?.iter().filter(|e| e["version"] == version && e["name"].as_str() != not).collect();
    c.sort_by_key(|e| e["taken_at"].as_str().unwrap_or_default().to_string());
    c.last().and_then(|e| e["name"].as_str()).map(str::to_string)
}

/// Puts a copy back over the settings (with the server stopped): every file of the copy is checked against its hash first, a name with `..` or an absolute
/// path is refused, and nothing else in the state folder is touched.
pub fn restore_settings(state: &Path, dir: &Path, name: &str) -> Result<usize, String> {
    if name.contains(['/', '\\']) || name.contains("..") {
        return Err("not a copy name".into());
    }
    let idx = read_small(&dir.join("copies.json")).ok_or("there is no index of copies")?;
    let entry = idx["copies"].as_array().and_then(|a| a.iter().find(|e| e["name"] == name)).ok_or("that copy is not in the index")?;
    let files = entry["files"].as_object().ok_or("the copy lists no files")?;
    let base = dir.join("copies").join(name).join("files");
    let mut plan = Vec::new();
    for (rel, e) in files {
        let p = Path::new(rel);
        if p.is_absolute() || p.components().any(|c| !matches!(c, std::path::Component::Normal(_))) {
            return Err(format!("refused a path: {rel}"));
        }
        let bytes = fs::read(base.join(p)).map_err(|_| format!("the copy lost {rel}"))?;
        if Some(hex(&Sha256::digest(&bytes)).as_str()) != e["sha256"].as_str() {
            return Err(format!("{rel} does not match its hash"));
        }
        plan.push((p.to_path_buf(), bytes));
    }
    for (rel, bytes) in &plan {
        let to = state.join(rel);
        fs::create_dir_all(to.parent().unwrap_or(state)).map_err(|e| e.to_string())?;
        fs::write(&to, bytes).map_err(|e| e.to_string())?;
    }
    Ok(plan.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("skyctl-shell-upd-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn req(mode: &str, from: &str, version: &str) -> String {
        json!({"v": 1, "verb": "install", "id": "u-1", "mode": mode, "from": from, "version": version, "restore": "copy"}).to_string()
    }

    #[test]
    fn the_version_grammar_and_the_endpoint_of_a_release() {
        for ok in ["1.0.2", "1.0.0-beta5", "0.30.1", "10.20.30-rc2"] {
            assert!(is_version(ok), "{ok}");
        }
        for bad in ["", "1.0", "1.0.2.1", "v1.0.2", "1.0.2-1", "1.0.2-beta", "1.0.2/../x", "1.0.2;x", "1.0.2-beta5 ", "99999999.0.0", "1.0.2-alpha1"] {
            assert!(!is_version(bad), "{bad}");
        }
        assert_eq!(endpoint("1.0.2", false).unwrap(), "https://github.com/skyctl-space/skyctl/releases/download/v1.0.2/latest.json");
        assert_eq!(endpoint("1.0.0-beta5", true).unwrap(), "https://github.com/skyctl-space/skyctl/releases/download/v1.0.0-beta5/latest-macos.json");
        assert!(endpoint("1.0.2/../../x", false).is_none());
    }

    #[test]
    fn the_floor_is_semver_order() {
        assert!(at_least_floor("1.0.0-beta5") && at_least_floor("1.0.0") && at_least_floor("1.0.1"));
        assert!(!at_least_floor("1.0.0-beta4") && !at_least_floor("0.37.0"));
    }

    #[test]
    fn a_request_is_closed_and_goes_the_right_way() {
        assert_eq!(parse_request(&req("update", "1.0.1", "1.0.2")).unwrap().version, "1.0.2");
        assert_eq!(parse_request(&req("go_back", "1.0.2", "1.0.1")).unwrap().restore.as_deref(), Some("copy"));
        assert!(parse_request(&req("update", "1.0.2", "1.0.1")).is_err(), "an update goes forward");
        assert!(parse_request(&req("go_back", "1.0.1", "1.0.2")).is_err(), "going back goes back");
        assert!(parse_request(&req("go_back", "1.0.1", "1.0.0-beta4")).is_err(), "below the floor");
        assert!(parse_request(&req("update", "1.0.1", "1.0.2;rm")).is_err());
        assert!(parse_request(r#"{"v":1,"verb":"install","id":"u","mode":"update","from":"1.0.1","version":"1.0.2","extra":1}"#).is_err());
        assert!(parse_request(r#"{"v":1,"verb":"refresh"}"#).is_err());
        assert!(parse_request("{").is_err());
    }

    #[test]
    fn the_stamp_is_utc() {
        assert_eq!(stamp(0), "19700101T000000Z");
        assert_eq!(stamp(1_798_600_000), "20261230T030640Z");
        assert_eq!(stamp(951_782_400 + 86400), "20000301T000000Z");
    }

    #[test]
    fn the_pin_file_is_read_and_a_missing_or_bad_one_is_not_a_pin() {
        let d = tmp("pin");
        assert!(!pinned(&d));
        fs::write(d.join("pin.json"), r#"{"on":true}"#).unwrap();
        assert!(pinned(&d));
        fs::write(d.join("pin.json"), "{").unwrap();
        assert!(!pinned(&d));
    }

    #[test]
    fn a_settings_copy_leaves_recordings_logs_and_tokens_out_and_puts_back_exactly() {
        let state = tmp("state");
        let dir = tmp("dir");
        fs::create_dir_all(state.join("captures/x")).unwrap();
        fs::create_dir_all(state.join("plans")).unwrap();
        fs::write(state.join("captures/x/a.ser"), "raw").unwrap();
        fs::write(state.join("local-read-token"), "secret").unwrap();
        fs::write(state.join("server.pid"), "1").unwrap();
        fs::write(state.join("skyctl.json"), r#"{"box":{"mode":"solar"},"power":{"a":1}}"#).unwrap();
        fs::write(state.join("plans/p1.json"), "{}").unwrap();
        let name = copy_settings(&state, &dir, "1.0.1", 1_798_600_000).unwrap();
        assert_eq!(name, "1.0.1-20261230T030640Z");
        let idx: Value = serde_json::from_str(&fs::read_to_string(dir.join("copies.json")).unwrap()).unwrap();
        let files = idx["copies"][0]["files"].as_object().unwrap();
        assert_eq!(files.keys().cloned().collect::<Vec<_>>(), ["plans/p1.json", "skyctl.json"]);
        assert!(files["skyctl.json"]["sections"]["box"].is_string());
        assert_eq!(copy_of(&dir, "1.0.1").as_deref(), Some(name.as_str()));
        assert_eq!(copy_of(&dir, "1.0.2"), None);
        assert_eq!(copy_of_before(&dir, "1.0.1", Some(&name)), None, "the copy just taken is not the one to go back to");
        assert_eq!(copy_of_before(&dir, "1.0.1", None).as_deref(), Some(name.as_str()));
        // settings change, then the copy is put back; nothing else is touched
        fs::write(state.join("skyctl.json"), r#"{"box":{"mode":"deepsky"}}"#).unwrap();
        fs::write(state.join("captures/x/a.ser"), "newer").unwrap();
        assert_eq!(restore_settings(&state, &dir, &name).unwrap(), 2);
        assert!(fs::read_to_string(state.join("skyctl.json")).unwrap().contains("solar"));
        assert_eq!(fs::read_to_string(state.join("captures/x/a.ser")).unwrap(), "newer");
        // a copy that was changed on disk, and names that are not names, are refused
        fs::write(dir.join("copies").join(&name).join("files/skyctl.json"), "{}").unwrap();
        assert!(restore_settings(&state, &dir, &name).unwrap_err().contains("hash"));
        assert!(restore_settings(&state, &dir, "../x").is_err());
        assert!(restore_settings(&state, &dir, "nope").is_err());
    }

    #[test]
    fn the_new_version_resumes_what_the_old_one_began() {
        let d = tmp("pending");
        assert_eq!(resume(read_pending(&d).as_ref(), "1.0.2"), Resume::Nothing);
        let r = parse_request(&req("update", "1.0.1", "1.0.2")).unwrap();
        write_pending(&d, &Pending { request: r, deadline: 100, copy: Some("1.0.1-x".into()), back: false }).unwrap();
        let p = read_pending(&d).unwrap();
        assert_eq!((p.deadline, p.copy.as_deref()), (100, Some("1.0.1-x")));
        assert_eq!(resume(Some(&p), "1.0.2"), Resume::Watch);
        assert_eq!(resume(Some(&p), "1.0.1"), Resume::NotInstalled);
        let back = Pending { back: true, ..p };
        write_pending(&d, &back).unwrap();
        let p = read_pending(&d).unwrap();
        assert_eq!(resume(Some(&p), "1.0.1"), Resume::WentBack);
        assert_eq!(resume(Some(&p), "1.0.2"), Resume::Watch, "the old one has not come back yet");
        fs::write(d.join("pending.json"), r#"{"id":"u","mode":"update","from":"1.0.1","to":"1.0.2;x","deadline":1}"#).unwrap();
        assert!(read_pending(&d).is_none());
    }

    #[test]
    fn progress_is_the_shape_the_page_reads() {
        let d = tmp("prog");
        let r = parse_request(&req("update", "1.0.1", "1.0.2")).unwrap();
        let mut p = Progress::new(&d, &r);
        p.phase("installing");
        let v: Value = serde_json::from_str(&fs::read_to_string(d.join("progress.json")).unwrap()).unwrap();
        assert_eq!((v["phase"].as_str(), v["to"].as_str(), v["v"].as_i64()), (Some("installing"), Some("1.0.2"), Some(1)));
        p.end("went_back", Some("no_answer"));
        let v: Value = serde_json::from_str(&fs::read_to_string(d.join("progress.json")).unwrap()).unwrap();
        assert_eq!((v["phase"].as_str(), v["result"].as_str(), v["reason"].as_str()), (Some("ended"), Some("went_back"), Some("no_answer")));
        assert!(v["journal"].as_array().unwrap().len() >= 2);
    }
}
